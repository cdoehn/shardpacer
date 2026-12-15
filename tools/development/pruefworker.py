#!/usr/bin/env python3
"""Check frozen development candidates on dev and publish a verified series."""
import argparse
import fcntl
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import threading
from contextlib import contextmanager, ExitStack
from datetime import datetime
from pathlib import Path


BRANCH = "refs/heads/dev"
FMT = ["cargo", "fmt", "--all", "--check"]
CLIPPY = ["cargo", "clippy", "--locked", "--workspace", "--all-targets"]
TEST = ["cargo", "test", "--locked", "--workspace"]
STRICT = ["./specroad/pruefen", "--format", "json"]
BUILD_KEYS = ("program_version", "build_id", "build_sha256")
MODEL_PATHS = ("specroad/specroad.json", "specroad/profiles", "specroad/rules",
               "specroad/mappings", "specroad/pruefen", "tools/validation/validate.py")
FOCUS_PATHS = ("specroad", ".cargo", "Cargo.toml", "Cargo.lock", "rust-toolchain.toml",
               "src", "tests", "crates", "benches", "tools/release", "tools/measurements", ":(glob)**/*.rs")
TRIGGERS = {"model-change", "version-change", "release"}


class CheckFailed(RuntimeError):
    """A completed required check reported an ordinary failure."""


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def now():
    return datetime.now().astimezone().isoformat(timespec="seconds")


def read(path):
    return json.loads(path.read_bytes())


def atomic(path, content):
    temp = path.with_name(f".{path.name}.{os.getpid()}.tmp")
    temp.write_text(content, encoding="utf-8")
    temp.replace(path)


def save(path, data):
    atomic(path, json.dumps(data, ensure_ascii=False, indent=2) + "\n")


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def git(repo, *args):
    return subprocess.check_output(["git", *args], cwd=repo, text=True).strip()


def tree(repo, obj):
    return git(repo, "rev-parse", "--verify", obj + "^{tree}")


def remote(repo):
    fields = git(repo, "ls-remote", "--exit-code", "origin", BRANCH).split()
    require(len(fields) == 2 and fields[1] == BRANCH, "Remote-Ziel dev fehlt")
    return fields[0]


def check_files(folder, hashes):
    for name, value in hashes.items():
        path = (folder / name).resolve()
        require(path.is_relative_to(folder) and digest(path) == value,
                f"Prüfnachweis fehlt oder wurde verändert: {name}")


def installed_build(env):
    cli = shutil.which("specroad", path=env["PATH"])
    require(cli, "SpecRoad fehlt im Suchpfad")
    python = Path(cli).resolve().with_name("python3")
    interpreter = str(python) if python.is_file() else "python3"
    builds = []
    for command in ([cli], [interpreter, "-I", "-B", "-m", "specroad"]):
        report = json.loads(subprocess.check_output([*command, "version", "--format", "json"], env=env))
        require(report["status"] == "success", "SpecRoad-Build nicht feststellbar")
        builds.append({key: report["result"][key] for key in BUILD_KEYS})
    require(builds[0] == builds[1], "CLI und Quellleser nutzen verschiedene SpecRoad-Builds")
    return builds[0]


class Status:
    def __init__(self, folder):
        self.folder = folder
        path = folder / "state.json"
        self.data = read(path) if path.exists() else {"start": now()}
        self.lock = threading.Lock()
        self.stop = threading.Event()

    def update(self, phase=None, note=None, **fields):
        with self.lock:
            stamp = now()
            if phase:
                self.data.update(phase=phase, note=note, progress=stamp, **fields)
                print(stamp, phase, note, flush=True)
                with (self.folder / "Laufprotokoll.txt").open("a") as out:
                    print(stamp, phase, note, file=out)
            self.data["heartbeat"] = stamp
            save(self.folder / "state.json", self.data)
            age = datetime.fromisoformat(stamp) - datetime.fromisoformat(self.data["start"])
            rows = ["# ShardPacer · " + self.folder.name, "", f'**{self.data["phase"]}**',
                    "", self.data["note"], "", f"- Beginn {self.data['start']}",
                    f"- Laufzeit {str(age)}", f"- Letztes Lebenszeichen {stamp}",
                    f"- Letzter beobachteter Fortschritt {self.data['progress']}"]
            rows += [f"- {label} `{self.data[key]}`" for key, label in
                     (("base", "Git-Basis"), ("tree", "Git-Baum"), ("commit", "Commit"))
                     if self.data.get(key)]
            rows += ["", "[Laufprotokoll](Laufprotokoll.txt)"]
            for filename, title in (("worker.log", "Worker-Ausgabe"), ("serie.md", "Kandidaten")):
                if (self.folder / filename).exists():
                    rows.append(f" · [{title}]({filename})")
            atomic(self.folder / "Status.md", "\n".join(rows) + "\n")

    def heartbeat(self):
        while not self.stop.wait(240):
            self.update()


def strict_result(path, count):
    report = read(path)
    result = report.get("result") or {}
    summary = result.get("summary") or {}
    require(report.get("command") == "validate" and report.get("status") == "success"
            and report.get("diagnostics") == [] and result.get("strict_requested") is True
            and result.get("checks_complete") is True and result.get("exit_code") == 0
            and result.get("status") == "success" and result.get("diagnostics") == []
            and summary.get("diagnostic_count") == 0 and summary.get("checked_artifacts", 0) > 0
            and len(result.get("checked_ids", [])) == summary["checked_artifacts"]
            and (count is None or summary["checked_artifacts"] == count),
            f"SpecRoad-Vollprüfung fehlerhaft oder unvollständig: {path}")
    return summary


class Worker:
    def __init__(self, repo, folder, status):
        self.repo, self.folder, self.status = repo, folder, status
        self.work = folder / "volltest"
        self.reports = folder / "checked"
        self.reports.mkdir(exist_ok=True)
        self.env = {**os.environ, "CARGO_TARGET_DIR": str(folder / "volltest-target"),
                    "CARGO_BUILD_WARNINGS": "deny", "PYTHONDONTWRITEBYTECODE": "1"}
        self.build = installed_build(self.env)
        common = git(repo, "rev-parse", "--path-format=absolute", "--git-common-dir")
        self.registry = Path(common) / "shardpacer-strict"
        self.registry.mkdir(exist_ok=True)
        self.handoff = False

    def prepare(self, parent, candidate):
        if not self.work.exists():
            git(self.repo, "worktree", "add", "--quiet", "--detach", str(self.work), parent)
        require(git(self.work, "rev-parse", "--abbrev-ref", "HEAD") == "HEAD"
                and git(self.work, "rev-parse", "--path-format=absolute", "--git-common-dir")
                == git(self.repo, "rev-parse", "--path-format=absolute", "--git-common-dir"),
                "Prüfarbeitsbaum gehört nicht abgetrennt zu diesem Repository")
        if git(self.work, "status", "--porcelain"):
            require(git(self.work, "rev-parse", "HEAD") == parent, "Unerwarteter Vorgänger im Prüfbaum")
            self.check_tree(candidate)
        else:
            git(self.work, "checkout", "--quiet", "--detach", parent)
            git(self.work, "read-tree", "--reset", "-u", candidate)
        self.check_tree(candidate)

    def check_tree(self, candidate):
        require(git(self.work, "write-tree") == candidate
                and not git(self.work, "diff-files", "--name-only")
                and not git(self.work, "ls-files", "--others", "--exclude-standard"),
                "Prüfbaum weicht vom eingefrorenen Git-Baum ab")

    def command(self, step, command, report, *, handoff=False, stderr=None):
        label = " ".join(command)
        self.status.update(step, f"`{label}` läuft. [Prüfprotokoll](checked/{report.name})")
        with ExitStack() as stack:
            out = stack.enter_context(report.open("wb"))
            err = stack.enter_context(stderr.open("wb")) if stderr else subprocess.STDOUT
            with subprocess.Popen(command, cwd=self.work, env=self.env, stdout=out, stderr=err) as proc:
                if handoff and not self.handoff:
                    save(self.folder / "uebernommen.json", {
                        "lauf": self.folder.name, "schritt": step, "basis": self.status.data["base"],
                        "baum": self.status.data["tree"], "start": now(), "commands": [command],
                        "pid": proc.pid, "specroad": self.build, "status": str(self.folder / "Status.md"),
                        "log": str(self.folder / "worker.log")})
                    self.handoff = True
                code = proc.wait()
        print(now(), step, label, "Exitcode", code, flush=True)
        if code:
            failure = CheckFailed if code > 0 else RuntimeError
            raise failure(f"{label} endete mit Exitcode {code}. [Bericht](checked/{report.name})")

    def rust(self, step, key):
        receipt = self.folder / f"rust-{step}.json"
        files = [self.reports / f"voll-{tool}-{step}.log" for tool in ("fmt", "clippy", "cargo")]
        commands = [FMT, CLIPPY, TEST]
        paths = {str(f.relative_to(self.folder)) for f in files}
        if receipt.exists():
            prior = read(receipt)
            require(prior["key"] == key and prior["commands"] == commands and set(prior["reports"]) == paths,
                    f"Rust-Nachweis gehört zu einem anderen Stand: {step}")
            check_files(self.folder, prior["reports"])
            return prior
        for command, path in zip(commands, files):
            self.command(step, command, path, handoff=command == TEST)
        tests = [line for line in files[-1].read_text().splitlines() if line.startswith("test result:")]
        self.check_tree(key["tree"])
        result = {"key": key, "commands": commands, "tests": tests,
                  "reports": {str(path.relative_to(self.folder)): digest(path) for path in files}}
        save(receipt, result)
        return result

    def full(self, step, key, reasons, count, *, reuse=True):
        receipt = self.folder / f"strict-{step}.json"
        path = self.reports / f"voll-specroad-{step}.json"
        if reuse and receipt.exists():
            prior = read(receipt)
            require(prior["key"] == key and prior["build"] == self.build
                    and prior["sha256"] == digest(path), "Vollnachweis passt nicht zum Prüfstand")
        else:
            self.status.update(step, "Rust- oder Release-Stand bereit. SpecRoad-Vollprüfung wegen "
                               + ", ".join(reasons) + ".")
            self.command(step, STRICT, path, handoff=True, stderr=path.with_suffix(".stderr"))
        summary = strict_result(path, count)
        self.check_tree(key["tree"])
        require(installed_build(self.env) == self.build, "SpecRoad-Build wechselte während der Prüfung")
        result = {"key": key, "build": self.build, "report": str(path), "sha256": digest(path),
                  "summary": summary, "reasons": reasons}
        save(receipt, result)
        return result

    def registered(self, commit):
        path = self.registry / (commit + ".json")
        if path.exists():
            saved = read(path)
            report = Path(saved["report"])
            if (saved["commit"] == commit and saved["key"]["tree"] == tree(self.repo, commit)
                    and report.is_file() and saved["sha256"] == digest(report)):
                strict_result(report, saved["summary"]["checked_artifacts"])
                return saved
        return None

    def register(self, commit, full):
        save(self.registry / (commit + ".json"), {**full, "commit": commit})

    def release(self, revision):
        commit = git(self.repo, "rev-parse", "--verify", "--end-of-options", revision + "^{commit}")
        candidate = tree(self.repo, commit)
        self.status.update("Releaseprüfung", "Prüfe den Vollnachweis dieses Commits.",
                           base=commit, tree=candidate, commit=commit)
        cached = self.registered(commit)
        if cached and cached["build"] == self.build:
            self.status.update("Abgeschlossen", "Der exakte Release-Commit ist mit diesem SpecRoad-Build voll geprüft.")
            return
        self.prepare(commit, candidate)
        label = f"Release-{commit}-{self.build['build_sha256']}"
        full = self.full(label, {"tree": candidate, "parent": commit}, ["release"], None, reuse=False)
        self.register(commit, full)
        self.status.update("Abgeschlossen", "SpecRoad hat den Release-Commit vollständig geprüft.")

    def candidate(self, record, parent, reasons, base):
        step, candidate = record["step"], record["tree"]
        key = {"parent": parent, "tree": candidate}
        self.status.update(step, "Prüfe Vorgänger und gezielte Nachweise.", tree=candidate, commit=parent)
        require(tree(self.repo, parent) == record["previous_tree"] and tree(self.repo, candidate) == candidate,
                "Falscher Vorgänger oder eingefrorener Baum")
        checks, focused = record["checks"], record["specroad_checks"]
        check_files(self.folder, checks)
        changed = git(self.repo, "diff", "--name-only", parent, candidate, "--", *FOCUS_PATHS)
        require(focused["tree"] == candidate, f"Gezielter SpecRoad-Nachweis gehört zu einem anderen Baum: {step}")
        reports = focused["reports"]
        require(isinstance(reports, list) and all(name in checks for name in reports)
                and (reports or not changed), f"Gezielte SpecRoad-Nachweise fehlen für {step}")
        if git(self.repo, "diff", "--name-only", parent, candidate, "--", *MODEL_PATHS):
            reasons.add("model-change")
        proof = self.folder / f"geprueft-{step}.json"
        if proof.exists():
            recorded = read(proof)
            commit = recorded["commit"]
            self.verify_commit(commit, key, record["commit_message"])
            require(recorded["parent"] == parent and recorded["tree"] == candidate
                    and recorded["build"] == self.build and recorded["checks"] == checks
                    and set(recorded["reasons"]) == reasons, "Commitnachweis passt nicht zur Serie")
            rust_path = self.folder / f"rust-{step}.json"
            require(rust_path.is_file(), f"Rust-Nachweis fehlt für {step}")
            rust = self.rust(step, key)
            require(recorded["reports"] == rust["reports"], "Prüfnachweise des Commits widersprechen sich")
            if reasons:
                stamp = self.registered(commit)
                require(stamp and stamp["build"] == self.build, "Strikter Commitnachweis fehlt")
        else:
            self.destination(parent)
            require(remote(self.repo) == base, "Remote-dev hat sich während der Serie verändert")
            # A crash directly after git commit can leave this exact detached commit ahead.
            tip = git(self.work, "rev-parse", "HEAD") if self.work.is_dir() else None
            orphan = (tip and tip != parent and git(self.work, "rev-parse", "--abbrev-ref", "HEAD") == "HEAD"
                      and git(self.work, "show", "-s", "--format=%P", tip) == parent
                      and tree(self.work, tip) == candidate)
            if orphan:
                self.verify_commit(tip, key, record["commit_message"])
                self.check_tree(candidate)
            else:
                self.prepare(parent, candidate)
            rust = self.rust(step, key)
            full = self.full(step, key, sorted(reasons), record["artifact_count"]) if reasons else None
            self.check_tree(candidate)
            self.destination(parent)
            require(remote(self.repo) == base, "Remote-dev hat sich vor dem lokalen Commit verändert")
            require(installed_build(self.env) == self.build, "SpecRoad-Build wechselte vor dem Commit")
            if not orphan:
                git(self.work, "commit", "--quiet", "-m", record["commit_message"])
            commit = git(self.work, "rev-parse", "HEAD")
            self.verify_commit(commit, key, record["commit_message"])
            if full:
                self.register(commit, full)
            save(proof, {**key, "commit": commit, "build": self.build, "reasons": sorted(reasons),
                         "checks": checks, "reports": rust["reports"], "tests": rust["tests"]})
        if git(self.repo, "rev-parse", "dev") == parent:
            self.destination(parent)
            git(self.repo, "merge", "--quiet", "--ff-only", commit)
        else:
            git(self.repo, "merge-base", "--is-ancestor", commit, "dev")
        self.status.update(step, "Lokaler Commit bestätigt. " +
                           ("SpecRoad vollständig geprüft." if reasons else "Gezielte SpecRoad-Prüfung bestätigt."),
                           tree=candidate, commit=commit)
        return commit

    def verify_commit(self, commit, key, message):
        require(tree(self.repo, commit) == key["tree"]
                and git(self.repo, "show", "-s", "--format=%P", commit) == key["parent"]
                and git(self.repo, "show", "-s", "--format=%B", commit) == message.strip(),
                "Commit hat einen unerwarteten Baum, Vorgänger oder Betreff")

    def destination(self, wanted):
        require(git(self.repo, "symbolic-ref", "HEAD") == BRANCH
                and not git(self.repo, "status", "--porcelain")
                and git(self.repo, "rev-parse", "dev") == wanted, "Lokaler dev oder Arbeitsbaum hat fremde Änderungen")

    def series(self):
        manifest = read(self.folder / "serie.json")
        base, steps = manifest["base"], manifest["steps"]
        ids = [row["step"] for row in steps]
        require(1 <= len(ids) <= 6 and len(set(ids)) == len(ids)
                and all(re.fullmatch(r"[a-zA-Z0-9][a-zA-Z0-9._-]*", step) for step in ids)
                and not set(ids).intersection(manifest.get("blocked", [])), "Ungültige oder gesperrte Serienkandidaten")
        require(self.build == manifest["specroad"], "Installierter SpecRoad-Build weicht vom eingefrorenen Build ab")
        self.status.update("Übernahme", "Prüfe die Serienbasis und den veröffentlichten Stand.", base=base)
        previous = self.registered(base)
        version_change = previous is not None and previous["build"] != self.build
        final_proof = self.folder / f"geprueft-{ids[-1]}.json"
        remote_tip = remote(self.repo)
        require(remote_tip == base or (final_proof.exists() and read(final_proof)["commit"] == remote_tip),
                "origin/dev steht außerhalb dieser Serie")
        expected = base
        for index, record in enumerate(steps):
            require(installed_build(self.env) == self.build, "SpecRoad-Build hat sich seit der Übernahme geändert")
            reasons = set(record.get("strict_reasons", []))
            require(reasons <= TRIGGERS, f"Unbekannter Grund für SpecRoad-Vollprüfung: {reasons - TRIGGERS}")
            if version_change and index == 0:
                reasons.add("version-change")
            if index == len(steps) - 1:
                reasons.add("series-end")
            expected = self.candidate(record, expected, reasons, base)
        self.destination(expected)
        final = self.registered(expected)
        require(final and final["build"] == self.build and installed_build(self.env) == self.build,
                "Vor dem Push fehlt der passende Vollnachweis des Serienendes")
        current = remote(self.repo)
        if current != expected:
            require(current == base, "Remote-dev hat sich vor dem Serien-Push verändert")
            git(self.repo, "merge-base", "--is-ancestor", base, expected)
            git(self.repo, "push", "--force-with-lease=" + BRANCH + ":" + base, "origin", expected + ":" + BRANCH)
        require(remote(self.repo) == expected, "Serien-Push wurde nicht bestätigt")
        save(self.folder / "serienabschluss.json", {"base": base, "commit": expected, "build": self.build,
                                                    "report_sha256": final["sha256"], "finished": now()})
        self.status.update("Abgeschlossen", f"{len(ids)} lokale Seriencommits sind auf origin/dev bestätigt.",
                           commit=expected)


@contextmanager
def worker_lock(repo):
    common = git(repo, "rev-parse", "--path-format=absolute", "--git-common-dir")
    with (Path(common) / "shardpacer-development-worker.lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        yield


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("series_directory", type=Path)
    parser.add_argument("--repo", type=Path, default=Path(__file__).resolve().parents[2])
    parser.add_argument("--release", metavar="COMMIT", help="Vollnachweis eines bestehenden Release-Commits prüfen")
    args = parser.parse_args()
    folder, repo = args.series_directory.resolve(), args.repo.resolve()
    os.umask(0o077)
    os.environ.setdefault("GIT_TERMINAL_PROMPT", "0")
    folder.mkdir(parents=True, exist_ok=True)
    with worker_lock(repo):
        status = Status(folder)
        status.update("Start", "Prüfworker gestartet.")
        beat = threading.Thread(target=status.heartbeat, daemon=True)
        beat.start()
        try:
            worker = Worker(repo, folder, status)
            if args.release is None:
                worker.series()
            else:
                worker.release(args.release)
        except Exception as error:
            status.update("Angehalten", f"{error}. [Worker-Protokoll](worker.log)")
            outcome = "korrigieren" if isinstance(error, CheckFailed) else "angehalten"
            save(folder / "pruefausgang.json", {"lauf": os.environ.get("SHARDPACER_LOOP_RUN"),
                                                "ausgang": outcome, "grund": str(error)})
            raise
        else:
            save(folder / "pruefausgang.json", {"lauf": os.environ.get("SHARDPACER_LOOP_RUN"),
                                                "ausgang": "gruen"})
        finally:
            status.stop.set()
            beat.join()


if __name__ == "__main__":
    main()
