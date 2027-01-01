"""Release case assignment, installed test inputs and receipts for the native release gate."""

import json
import re
import subprocess
from collections import defaultdict

import paket as pkg
from paket import require

PROJECT = pkg.ROOT / "specroad"
RELEASE = "SP-REL-17Q733SMF282T965DZVRZ9MSPD"
CONFIG = "SP-CFG-0S8PDFD5HR8QVTDPEPWAWKA7SQ"
BASE_PLAN = "SP-IPLAN-17MFV9QNPAKVNRVN2HM4K2BPG2"
PLAN = "SP-IPLAN-5TZ1TZREZ994PRHDFWN9FCACNS"
PLAN_120 = "SP-IPLAN-4E71X8X5VM8248F0H1Y0PP08MK"
PLAN_130 = "SP-IPLAN-6DKAQAWWV597HAT50TYADZG717"
PLAN_140 = "SP-IPLAN-5P7YEGPPT18B0AEHZ62T3RGM8Q"
CURRENT_PLAN = "SP-IPLAN-5SPGK0XRVR8ZFB4EB3RYT557EF"
FINAL_STEP = "150-05.C"
RELEASE_STEP = "151.C"  # Off-plan follow-up to the completed plan entry.
FINAL_ENTRY = "SP-PENTRY-3680EWQ9G39T8SE6JZB06NW7C5"
BASE_STEPS = {f"{i:02}.{s}" for i in range(1, 22) for s in "WRC"}
PATCH_STEPS = {f"107-{i:02}.{s}" for i in range(1, 17) for s in "WRC"}
STEPS_120 = {f"120-{i:02}.{s}" for i in range(1, 14) for s in "WRC"}
STEPS_130 = {f"130-{i:02}.{s}" for i in range(1, 14) for s in "WRC"}
STEPS_140 = {f"140-{i:02}.{s}" for i in range(1, 14) for s in "WRC"}
CURRENT_STEPS = {f"150-{i:02}.{s}" for i in range(1, 6) for s in "WRC"}
BASE_CASES = {f"AK-{i:02}" for i in range(1, 125)}
PATCH_CASES = {f"AK-{i}" for i in range(125, 157)}
CASES_120 = {f"AK-{i}" for i in range(157, 174)}
CASES_130 = {f"AK-{i}" for i in range(174, 189)}
CASES_140 = {f"AK-{i}" for i in range(189, 208)}
CURRENT_CASES = {f"AK-{i}" for i in range(208, 218)}
# Oldest first. A later plan may repeat a case, but cannot take ownership.
PLANS = (
    (BASE_PLAN, BASE_STEPS, BASE_CASES),
    (PLAN, PATCH_STEPS, PATCH_CASES),
    (PLAN_120, STEPS_120, CASES_120),
    (PLAN_130, STEPS_130, CASES_130),
    (PLAN_140, STEPS_140, CASES_140),
    (CURRENT_PLAN, CURRENT_STEPS, CURRENT_CASES),
)
PLAN_STEPS = {plan: steps for plan, steps, _ in PLANS}
STEP_ORDER = {s: index for index, (_, steps, _) in enumerate(PLANS) for s in steps}
CASE_ORDER = {c: index for index, (_, _, cases) in enumerate(PLANS) for c in cases}
STEPS = set(STEP_ORDER)
CASES = set(CASE_ORDER)
STANDARD = {
    "opt-level": "3",
    "lto": "thin",
    "codegen-units": "16",
    "incremental": False,
    "cpu": "x86-64",
}


def read(path):
    return json.loads(path.read_bytes())


def load(project=PROJECT):
    from specroad.storage.plan_markdown import parse_plan

    directory = project / "spec"
    records = {
        p.stem: read(p)
        for kind in (
            "tests",
            "requirements",
            "capabilities",
            "configurations",
            "releases",
        )
        for p in (directory / kind).glob("*.json")
    }
    entries = []
    for identifier, wanted in PLAN_STEPS.items():
        plan = directory / "implementation-plans" / (identifier + ".md")
        rows = parse_plan(plan.read_bytes(), path=plan.relative_to(project).as_posix(), id_prefix="SP")
        data = [row.data for row in rows.projections]
        require(data[0]["id"] == identifier, "Wrong release plan")
        selected = [s for s in data if s["display_id"] in wanted]
        require(len(selected) == len(wanted), "Incomplete release plan")
        entries.extend(selected)
    return records, entries


def assignment(records, rows, *, finished):
    """Each case has one owning R step. Later plans may repeat earlier cases."""
    release = records[RELEASE]
    require(
        release["name"] == pkg.TAG and release["scope_descriptor"]["configuration_id"] == CONFIG,
        "Wrong release version or Linux scope",
    )
    require(
        release["readiness_policy"]["planning_coverage"]
        == {"mode": "implemented_full", "plan_ids": sorted(PLAN_STEPS)},
        "Incomplete planning policy",
    )
    selected = [s for s in rows if s["display_id"] in STEPS]
    require(
        len(selected) == len(STEPS) and {s["display_id"] for s in selected} == STEPS,
        "Release steps",
    )
    last = next(s for s in selected if s["display_id"] == FINAL_STEP)
    require(last["id"] == FINAL_ENTRY, "Wrong final entry")
    if finished:
        require(all(s["implemented"] is True for s in selected), "Unfinished Release step")
    cases = {}
    regressions = []
    for step in selected:
        label = step["display_id"]
        if not label.endswith(".R"):
            continue
        for edge in step["relations"]:
            if edge["type"] != "references" or not edge["target"].startswith("SP-TEST-"):
                continue
            test = records[edge["target"]]
            case = test["display_id"]
            require(case in CASE_ORDER, f"Unlisted acceptance case {case}")
            owner = CASE_ORDER[case]
            phase = STEP_ORDER[label]
            require(phase >= owner, "Wrong case owner")
            if phase > owner:
                regressions.append((case, test["id"]))
                continue
            require(case not in cases, f"Two responsible R steps for {case}")
            cases[case] = {"test": test["id"], "step": label}
    require(cases.keys() == CASES, "Incomplete Release test coverage")
    require(
        all(c in cases and cases[c]["test"] == t for c, t in regressions),
        "Wrong regression case",
    )
    reqs = {
        i
        for i, r in records.items()
        if r["artifact_type"] == "requirement"
        and any(e["type"] == "scheduled_for" and e["target"] == RELEASE for e in r["relations"])
    }
    caps = {i for i, r in records.items() if r["artifact_type"] == "capability"}
    require(len(reqs) == 287 and len(caps) == 6, "Release requirements and capabilities")
    owners = defaultdict(set)
    for subject in sorted(reqs | caps):
        tests = {e["target"] for e in records[subject]["relations"] if e["type"] == "verified_by"}
        require(tests, f"Missing coverage {subject}")
        for test in tests:
            owners[test].add(subject)
    require(
        set(owners) == {c["test"] for c in cases.values()},
        "Plan and verification disagree",
    )
    require(
        sum(len(r & reqs) for r in owners.values()) == 543
        and sum(len(r & caps) for r in owners.values()) == 190,
        "Changed Release verification graph",
    )
    for item in cases.values():
        item["subjects"] = sorted(owners[item["test"]])
    return cases


def configuration(records):
    from specroad.configurations import resolve_configuration
    from specroad.graph.relations import SourceRelations
    from specroad.model.canonical import canonical_json_bytes

    return resolve_configuration([SourceRelations(canonical_json_bytes(records[CONFIG]))], CONFIG)


def package_files(files, commit):
    info = pkg.verify(files, commit)
    build = info["build"]
    require(
        build["flags"] == {p: STANDARD for p in (pkg.BINARY, pkg.PLUGIN)},
        "Compiler options",
    )
    require(
        build["settings"] == pkg.check_profiles((pkg.ROOT / "Cargo.toml").read_text())
        and build["lock"] == pkg.digest((pkg.ROOT / "Cargo.lock").read_bytes()),
        "Build identity",
    )
    require(build["compiler"] == pkg.output("rustc", "-V"), "Rust compiler mismatch")
    components, docs = pkg.licenses()
    require(
        components == info["components"] and pkg.hashes(docs) == info["licenses"],
        "Component inventory differs from the tagged workspace",
    )
    require(set(info["binaries"]) == {pkg.BINARY, pkg.PLUGIN}, "Unexpected Linux program")
    contents = pkg.read_archive(files[pkg.PACKAGE])
    return {
        **{f"release/{name}": data for name, data in files.items()},
        **{name: contents[name] for name in info["binaries"]},
    }


def prepare(folder, files, commit, cases, cfg):
    inputs = package_files(files, commit)
    root = folder / "kandidat"
    for name, raw in inputs.items():
        path = root / pkg.safe(name)
        path.parent.mkdir(parents=True, exist_ok=True)
        if path.exists():
            require(
                not path.is_symlink() and path.read_bytes() == raw,
                f"Stale candidate {name}",
            )
        else:
            path.write_bytes(raw)
            path.chmod(0o755 if name == pkg.BINARY else 0o644)
    require(
        subprocess.check_output([root / pkg.BINARY, "--version"], cwd=folder).strip()
        == f"shardpacer {pkg.VERSION}".encode(),
        "Wrong CLI version",
    )
    roles = dict.fromkeys(inputs, "input")
    (folder / "eingaben.json").write_bytes(
        pkg.encode(
            {
                "format_version": "verification-files-v1",
                "root": str(root.resolve()),
                "roles": roles,
            }
        )
    )
    manifest = {
        "commit": commit,
        "configuration": cfg.sha256,
        "inputs": pkg.hashes(inputs),
    }
    (folder / "auswahl.json").write_bytes(pkg.encode({"candidate": manifest, "cases": cases}))
    return manifest


def receipts(folder, manifest, cases):
    result = {}
    seen = set()
    directory = folder / "laeufe"
    require(not directory.is_symlink(), "Unexpected linked run directory")
    require(
        {p.stem for p in directory.glob("*.json")} == cases.keys(),
        "Missing or extra run",
    )
    for case, assignment in cases.items():
        path = directory / (case + ".json")
        require(not path.is_symlink() and path.is_file(), f"Missing proof {case}")
        row = read(path)
        require(
            row["case"] == case and row["test"] == assignment["test"] and row["candidate"] == manifest,
            f"Wrong test or candidate {case}",
        )
        require(
            row["result"] == "passed"
            and type(row["exit_code"]) is int
            and row["exit_code"] == 0
            and row["run_id"] not in seen
            and re.fullmatch(r"[a-zA-Z0-9._:-]+", row["run_id"]),
            f"Failed run {case}",
        )
        seen.add(row["run_id"])
        report = directory / (case + ".log")
        require(
            not report.is_symlink()
            and report.is_file()
            and report.stat().st_size
            and pkg.digest(report.read_bytes()) == row["sha256"],
            f"Missing proof {case}",
        )
        result[case] = row
    return result
