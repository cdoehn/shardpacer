"""V1 case assignment, installed test inputs and receipts for the native release gate."""

import json
import re
import subprocess
from collections import defaultdict

import paket as pkg
from paket import require

PROJECT = pkg.ROOT / "specroad"
RELEASE = "SP-REL-1N56DRVHWMC3XPQHPPD3BAF5CK"
CONFIG = "SP-CFG-0S8PDFD5HR8QVTDPEPWAWKA7SQ"
PLAN = "SP-IPLAN-17MFV9QNPAKVNRVN2HM4K2BPG2"
STEPS = {f"{i:02}.{s}" for i in range(1, 16) for s in "WRC"}
CASES = {f"AK-{i:02}" for i in [*range(1, 100), *range(108, 125)]}
STANDARD = {"opt-level": "3", "lto": "thin", "codegen-units": "16", "incremental": False, "cpu": "x86-64"}


def read(path):
    return json.loads(path.read_bytes())


def load(project=PROJECT):
    from specroad.storage.plan_markdown import parse_plan

    directory = project / "spec"
    records = {
        p.stem: read(p)
        for kind in ("tests", "requirements", "capabilities", "configurations", "releases")
        for p in (directory / kind).glob("*.json")
    }
    plan = directory / "implementation-plans" / (PLAN + ".md")
    rows = parse_plan(plan.read_bytes(), path=plan.relative_to(project).as_posix(), id_prefix="SP")
    return records, [row.data for row in rows.projections]


def assignment(records, rows, *, finished):
    """Check both directions. Later regression references never enlarge the V1 case set."""
    release = records[RELEASE]
    require(release["scope_descriptor"]["configuration_id"] == CONFIG, "Wrong Linux scope")
    selected = [s for s in rows if s["display_id"] in STEPS]
    require(len(selected) == 45 and {s["display_id"] for s in selected} == STEPS, "V1 steps")
    if finished:
        require(all(s["implemented"] is True for s in selected), "Unfinished V1 step")
    cases = {}
    for step in selected:
        if step["display_id"].endswith(".R"):
            for edge in step["relations"]:
                if edge["type"] != "references" or not edge["target"].startswith("SP-TEST-"):
                    continue
                test = records[edge["target"]]
                case = test["display_id"]
                require(case not in cases, f"Two responsible R steps for {case}")
                cases[case] = {"test": test["id"], "step": step["display_id"]}
    require(cases.keys() == CASES, "Incomplete V1 test coverage")
    reqs = {
        i
        for i, r in records.items()
        if r["artifact_type"] == "requirement"
        and any(e["type"] == "scheduled_for" and e["target"] == RELEASE for e in r["relations"])
    }
    caps = {i for i, r in records.items() if r["artifact_type"] == "capability"}
    require(len(reqs) == 170 and len(caps) == 6, "V1 requirements and capabilities")
    owners = defaultdict(set)
    for subject in sorted(reqs | caps):
        tests = {e["target"] for e in records[subject]["relations"] if e["type"] == "verified_by"}
        require(tests, f"Missing coverage {subject}")
        for test in tests:
            owners[test].add(subject)
    require(set(owners) == {c["test"] for c in cases.values()}, "Plan and verification disagree")
    require(
        sum(len(r & reqs) for r in owners.values()) == 409
        and sum(len(r & caps) for r in owners.values()) == 190,
        "Changed V1 verification graph",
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
    require(build["flags"] == {p: STANDARD for p in (pkg.BINARY, pkg.PLUGIN)}, "Compiler options")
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
            require(not path.is_symlink() and path.read_bytes() == raw, f"Stale candidate {name}")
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
        pkg.encode({"format_version": "verification-files-v1", "root": str(root.resolve()), "roles": roles})
    )
    manifest = {"commit": commit, "configuration": cfg.sha256, "inputs": pkg.hashes(inputs)}
    (folder / "auswahl.json").write_bytes(pkg.encode({"candidate": manifest, "cases": cases}))
    return manifest


def receipts(folder, manifest, cases):
    result = {}
    seen = set()
    directory = folder / "laeufe"
    require(not directory.is_symlink(), "Unexpected linked run directory")
    require({p.stem for p in directory.glob("*.json")} == cases.keys(), "Missing or extra run")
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
