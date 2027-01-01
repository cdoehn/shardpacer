"""Run only after the release series was validated, fast-forwarded and pushed."""

import os
import re
import sys
import threading
import time
from pathlib import Path

import abnahme as check
import freigabe
import github_release as github
import paket as pkg
import pruefstand
from paket import require

sys.path.insert(0, str(pkg.ROOT / "tools" / "development"))
import pruefworker as worker


def git(*args):
    return worker.git(pkg.ROOT, *args)


def verify_series(folder, token):
    root = Path(git("rev-parse", "--path-format=absolute", "--git-common-dir"))
    state = worker.read(root / "shardpacer-schleife/zustand.json")
    require(
        state["aktiv"] and state["phase"] == "Prüfung" and state["lauf"] == token,
        "Release run no longer active",
    )
    result = worker.read(folder / "pruefausgang.json")
    require(result["ausgang"] == "gruen" and result["lauf"] == token, "Unverified series")
    end = worker.read(folder / "serienabschluss.json")
    series = worker.read(folder / "serie.json")
    step = series["steps"][-1]
    require(
        step["step"] == check.RELEASE_STEP
        and "release" in step["strict_reasons"]
        and step["plan_id"] == check.CURRENT_PLAN
        and step["entry_id"] == check.FINAL_ENTRY,
        f"Expected {check.RELEASE_STEP} release series",
    )
    commit = end["commit"]
    require(
        re.fullmatch("[0-9a-f]{40}", commit) and end["base"] == series["base"],
        "Wrong commit",
    )
    require(
        git("remote", "get-url", "--push", "origin") == "https://github.com/" + github.REPO + ".git"
        and git("remote", "get-url", "origin") == git("remote", "get-url", "--push", "origin"),
        "Unexpected origin",
    )
    require(
        git("branch", "--show-current") == "dev"
        and not git("status", "--porcelain")
        and git("rev-parse", "HEAD") == worker.remote(pkg.ROOT) == commit,
        "dev and origin/dev must match the validated clean checkout",
    )
    proof = worker.read(root / "shardpacer-strict" / (commit + ".json"))
    require(
        proof["commit"] == commit
        and proof["key"]["tree"] == worker.tree(pkg.ROOT, commit) == step["tree"]
        and proof["key"]["parent"] == git("rev-parse", commit + "^")
        and {"series-end", "release"} <= set(proof["reasons"]),
        "Missing release proof",
    )
    require(
        proof["build"] == end["build"] == series["specroad"] == worker.installed_build(os.environ),
        "SpecRoad build mismatch",
    )
    report = Path(proof["report"])
    require(
        worker.digest(report) == proof["sha256"] == end["report_sha256"],
        "Stale validation",
    )
    worker.strict_result(report, step["artifact_count"])
    return commit


def ensure_tag(commit):
    ref = "refs/tags/" + pkg.TAG
    if git("tag", "--list", pkg.TAG):
        require(git("rev-parse", ref + "^{commit}") == commit, "Conflicting local tag")
    refs = {
        name: sha
        for sha, name in (line.split() for line in git("ls-remote", "origin", ref, ref + "^{}").splitlines())
    }
    if not refs:
        git("push", "origin", f"{commit}:{ref}")
    else:
        require(refs.get(ref + "^{}", refs.get(ref)) == commit, "Conflicting remote tag")


def ubuntu_tests(folder, commit, live, update):
    """Reuse a manual run for this exact revision, even after an interrupted dispatch."""
    workflow = github.BASE + "/actions/workflows/tests.yml"
    path = folder / "ubuntu-dispatch.json"
    expected = {"commit": commit, "ref": "dev", "workflow": workflow}
    if path.exists():
        require(worker.read(path) == expected, "Different Ubuntu test request")
    deadline = time.monotonic() + 7200
    while time.monotonic() < deadline:
        live()
        runs = github.api(
            workflow + f"/runs?event=workflow_dispatch&branch=dev&head_sha={commit}&per_page=100"
        )["workflow_runs"]
        matches = [
            r for r in runs
            if r["head_sha"] == commit and r["head_branch"] == "dev"
            and r["event"] == "workflow_dispatch" and r["repository"]["id"] == github.REPO_ID
        ]
        if matches:
            run = max(matches, key=lambda r: r["id"])
            run_id = int(run["id"])
            if run["status"] == "completed":
                require(run["conclusion"] == "success", f"Ubuntu tests failed in run {run_id}")
                jobs = github.api(f"{github.BASE}/actions/runs/{run_id}/jobs?filter=latest&per_page=100")
                names = {f"Rust and SSH integration · Ubuntu {v}" for v in ("24.04", "26.04")}
                require(
                    jobs["total_count"] == len(jobs["jobs"]) == 2
                    and {j["name"] for j in jobs["jobs"]} == names
                    and all(j["head_sha"] == commit and j["conclusion"] == "success" for j in jobs["jobs"]),
                    "Expected both successful Ubuntu jobs on the verified commit",
                )
                worker.save(folder / "ubuntu.json", {**expected, "run": run_id, "jobs": jobs["jobs"]})
                return
            update("Release · Ubuntu", f"[Lauf für Ubuntu 24.04 und 26.04](https://github.com/{github.REPO}/actions/runs/{run_id})")
        elif not path.exists():
            # Persist the intent before sending. A lost HTTP response must not start a second run.
            worker.save(path, expected)
            github.api(workflow + "/dispatches", method="POST", body={"ref": "dev"})
        time.sleep(20)
    raise TimeoutError("Ubuntu tests did not finish in time")


def wait_for_linux(remote, live):
    """Wait for a successful, tag-bound draft run with a bounded polling interval."""
    deadline = time.monotonic() + 2100
    while time.monotonic() < deadline:
        live()
        runs = github.api(
            github.BASE + "/actions/workflows/release.yml/runs"
            f"?event=push&head_sha={remote.commit}&per_page=100"
        )["workflow_runs"]
        matches = [r for r in runs if r["head_branch"] == pkg.TAG and r["head_sha"] == remote.commit]
        require(len(matches) <= 1, "Ambiguous release workflow")
        if matches and matches[0]["status"] == "completed":
            require(matches[0]["conclusion"] == "success", "Release workflow failed")
            remote.check_target()
            release = remote.find()
            require(release, "Missing GitHub release")
            return release
        time.sleep(10)
    raise TimeoutError("GitHub draft did not finish in time")


def finish(remote, release, originals, check_gate):
    """Revalidate even on restart after an ambiguous publication response."""
    proof = check_gate()
    require(re.fullmatch("[0-9a-f]{64}", proof), "Missing product proof")
    remote.check_target()
    current = remote.find()
    require(
        current["id"] == release["id"] and remote.fetch(current) == originals,
        "Release changed during acceptance",
    )
    if current["draft"]:
        remote.publish(current)
    remote.check_target()
    final = remote.find()
    require(
        final["id"] == release["id"] and final["draft"] is False and remote.fetch(final) == originals,
        "Published release differs",
    )
    return {
        "tag": pkg.TAG,
        "commit": remote.commit,
        "release": final["id"],
        "sha256": pkg.hashes(originals),
        "readiness": proof,
    }


def handoff(folder, token, update):
    commit = verify_series(folder, token)
    records, rows = check.load()
    cases = check.assignment(records, rows, finished=True)
    subjects = {s for item in cases.values() for s in item["subjects"]}
    pending = freigabe.approvals(records, cases)
    incomplete = sorted(i for i in subjects if records[i]["implementation_status"] != "implemented")
    owner = freigabe.owner_decision(folder, commit) if pending else None
    exception = bool(pending) and freigabe.authorized(records, cases, pending, owner)

    def verify_decision():
        if exception:
            require(freigabe.owner_decision(folder, commit) == owner, "Changed owner decision")

    worker.save(
        folder / "freigabestand.json",
        {
            "commit": commit,
            "release": check.RELEASE,
            "tag": pkg.TAG,
            "exception": f"Owner decision {owner['date']} for {pkg.TAG} only. Formal draft approvals, unreviewed relations and SP-R-01 through SP-R-03. Technical checks remain mandatory." if exception else None,
            "owner_decision": owner,
            "pending_artifact_ids": pending,
            "missing_approvals": [records[i].get("display_id", i) for i in pending],
            "missing_implementations": [records[i].get("display_id", i) for i in incomplete],
        },
    )
    if incomplete or (pending and not exception):
        raise ValueError(
            f"Vor dem Produkt-Tag fehlen {len(pending)} formale SpecRoad-Freigaben und "
            f"{len(incomplete)} Umsetzungen im Releaseumfang. [Offene IDs](freigabestand.json)"
        )
    cfg = check.configuration(records)
    pruefstand.registration(cases)
    github.verify_release_repository()
    def live():
        state = worker.read(
            Path(git("rev-parse", "--path-format=absolute", "--git-common-dir"))
            / "shardpacer-schleife/zustand.json"
        )
        require(state["aktiv"] and state["lauf"] == token, "Release stopped")

    update("Release · Ubuntu", "Prüfe die Ubuntu-Matrix am bestätigten dev-Commit.")
    ubuntu_tests(folder, commit, live, update)
    require(verify_series(folder, token) == commit, "Series changed during CI")
    github.verify_release_repository()
    live()
    verify_decision()
    ensure_tag(commit)
    remote = github.GitHub(commit)
    destination = folder / "release"
    destination.mkdir(mode=0o700, exist_ok=True)
    update("Release · Linux-Paket", "Warte auf den zum Tag gehörenden GitHub-Actions-Lauf.")
    release = wait_for_linux(remote, live)
    originals = remote.fetch(release)
    manifest = check.prepare(destination, originals, commit, cases, cfg)
    print(f"Originaldateien und {len(cases)} Laufzuordnungen bereit", flush=True)
    update(
        "Release · Produktabnahme",
        f"Prüfe {len(cases)} Produktfälle. [Laufprotokoll](release.log)",
    )
    receipts = pruefstand.product(destination, manifest, cases, live)

    def gate():
        live()
        update(
            "Release · SpecRoad",
            "Prüfe die gespeicherten Läufe gegen die Originaldateien.",
        )
        verify_decision()
        proof = freigabe.readiness(destination, records, cases, cfg, manifest, owner)
        require(
            pruefstand.validate(destination, manifest, cases) == receipts,
            "Changed product receipts",
        )
        require(verify_series(folder, token) == commit, "Series changed")
        live()
        verify_decision()
        return proof

    result = finish(remote, release, originals, gate)
    native = check.read(destination / "freigabe.json")["result"]
    missing = {row["gate_id"]: len(row["findings"]) for row in native["gates"]}
    result.update(
        acceptance_passed=len(receipts),
        formal_approvals_missing=missing["approval"],
        unreviewed_relations=missing["relations"],
        open_risks=missing["risks"],
        native_readiness=native["ready"],
        exception_sha256=worker.digest(destination / "freigabeausnahme.json") if exception else None,
        decision_sha256=worker.digest(folder / "freigabestand.json"),
    )
    worker.save(destination / "veroeffentlicht.json", result)


def main(folder, token):
    status = worker.Status(folder)
    status.update(
        "Release · Abgleich",
        "Prüfe Commit, Git-Baum und Vollnachweis. [Protokoll](release.log)",
    )
    beat = threading.Thread(target=status.heartbeat, daemon=True)
    beat.start()
    try:
        handoff(folder, token, status.update)
    except BaseException as exc:
        status.update("Release angehalten", f"{exc} · [Protokoll](release.log)")
        raise
    else:
        status.update(
            "Release bestätigt",
            f"{pkg.TAG} und alle Anhänge geprüft. [Nachweis](release/veroeffentlicht.json)",
        )
    finally:
        status.stop.set()
        beat.join()


if __name__ == "__main__":
    os.umask(0o077)
    main(Path(sys.argv[1]).resolve(strict=True), sys.argv[2])
