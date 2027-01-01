"""Bind product receipts to original bytes in a private SpecRoad release projection."""

import json
import shutil
import tempfile
from contextlib import redirect_stdout
from copy import deepcopy
from datetime import UTC, datetime
from pathlib import Path
from uuid import uuid4

import abnahme as check
import paket as pkg
from paket import require

GATES = {
    "scope",
    "approval",
    "implementation",
    "verification",
    "coverage",
    "risks",
    "issues",
    "relations",
}
ACTOR = {"actor_type": "tool", "actor_id": "shardpacer-release"}


def evaluation(folder, manifest, cases, runs, cfg, now):
    from specroad.model.identity_tokens import encode128
    from specroad.verification.evaluation import (
        assess_evaluation_binding,
        prepare_verification_evaluation,
    )

    source = check.read(folder / "eingaben.json")
    root = folder / "kandidat"
    roles = dict.fromkeys(manifest["inputs"], "input")
    require(
        source
        == {
            "format_version": "verification-files-v1",
            "root": str(root.resolve()),
            "roles": roles,
        },
        "Candidate directory or roles changed",
    )
    inputs = {path: (root / pkg.safe(path)).read_bytes() for path in roles}
    require(
        pkg.hashes(inputs) == manifest["inputs"] and cfg.sha256 == manifest["configuration"],
        "Candidate inputs or configuration changed",
    )
    choices = [
        {
            "subject_artifact_id": subject,
            "contract_id": item["test"],
            "test_id": item["test"],
            "check_id": "overall",
            "run_ids": [runs[case]["run_id"]],
        }
        for case, item in sorted(cases.items())
        for subject in item["subjects"]
    ]
    result = prepare_verification_evaluation(
        evaluation_id="EVAL-" + encode128(uuid4().bytes),
        subject_id="shardpacer-linux:" + manifest["commit"],
        inputs=inputs,
        configuration=cfg,
        required_runs=choices,
        created_at=now,
        created_by=ACTOR,
    )
    binding = assess_evaluation_binding(result, inputs=inputs, input_roles=roles)
    require(binding.data["input_bytes_verified"] is True, "Unverified product inputs")
    return result


def project_runs(project, records, cases, runs, selection, now):
    """Never change maturity or implementation of any existing spec artifact."""
    from specroad.model.canonical import canonical_json_bytes
    from specroad.model.identity_tokens import encode128
    from specroad.verification._subject_binding import subject_binding

    def write(kind, record):
        target = project / "spec" / kind / (record["id"] + ".json")
        target.write_bytes(canonical_json_bytes(record))

    def revision(record):
        return dict(
            deepcopy(record),
            revision=record["revision"] + 1,
            updated_at=now,
            updated_by=ACTOR,
        )

    release = revision(records[check.RELEASE])
    release["readiness_policy"]["verification_evaluation"] = selection.data
    write("releases", release)
    subject = selection.data["evaluated_subject"]
    audit = {
        "created_by": ACTOR,
        "created_at": now,
        "extensions": {},
        "id_scheme": "random128-v1",
    }
    for case, item in cases.items():
        run = runs[case]
        test = revision(records[item["test"]])
        eid = "SP-EVD-" + encode128(uuid4().bytes)
        test["relations"].append(
            dict(
                audit,
                external_identities=[],
                type="produces",
                target=eid,
                relation_id="REL-" + encode128(uuid4().bytes),
            )
        )
        write("tests", test)
        context = {
            "subject_id": subject["subject_id"],
            "subject_state_sha256": selection.state_sha256,
            "run_id": run["run_id"],
            "test_id": test["id"],
            "check_id": "overall",
        }
        write(
            "evidence",
            dict(
                audit,
                id=eid,
                schema_version=test["schema_version"],
                artifact_type="evidence",
                revision=1,
                title=f"Linux {pkg.TAG} · {case} · {run['run_id']}",
                updated_by=ACTOR,
                updated_at=now,
                produced_at=run["produced_at"],
                relations=[],
                origin="generated_internal",
                maturity="approved",
                evidence_state="recorded",
                configuration_policy="bound",
                configuration_hash=selection.data["configuration_hash"],
                environment={"report_sha256": run["sha256"], "case": case},
                producer={"producer_id": ACTOR["actor_id"], "producer_type": "tool"},
                tool={"name": "ShardPacer", "version": pkg.VERSION},
                result=run["result"],
                run_context=context,
                subjects=[
                    subject_binding(test),
                    *[subject_binding(records[i]) for i in item["subjects"]],
                ],
            ),
        )


def approvals(records, cases):
    subjects = {s for item in cases.values() for s in item["subjects"]}
    scope = subjects | {item["test"] for item in cases.values()} | {check.RELEASE}
    return sorted(i for i in scope if records[i]["maturity"] != "approved")


def owner_decision(folder, commit):
    """Read the operator's release record only from the private, verified series."""
    path = folder / "owner-decision-v1.5.1.json"
    if not path.exists():
        return None
    require(not path.is_symlink() and path.is_file() and not path.stat().st_mode & 0o077,
            "Expected a private owner decision")
    record = check.read(path)
    when = datetime.strptime(record["date"], "%Y-%m-%d").date()
    require(
        when.isoformat() == record["date"] and "2027-01-01" <= record["date"] <= datetime.now().date().isoformat()
        and record == {
            "date": record["date"], "repository_id": 1478152172, "tag": "v1.5.1", "commit": commit,
            "release_id": "SP-REL-17Q733SMF282T965DZVRZ9MSPD", "decision": "approved",
            "scope": ["formal_drafts", "unreviewed_relations", "SP-R-01", "SP-R-02", "SP-R-03"],
        },
        "Owner decision outside the verified release or scope",
    )
    return record


def authorized(records, cases, pending, decision=None):
    """Allow only an explicit decision for this exact release and its drafts."""
    return (
        decision is not None and decision.get("decision") == "approved"
        and decision.get("tag") == pkg.TAG and decision.get("release_id") == check.RELEASE
        and pkg.TAG == "v1.5.1"
        and check.RELEASE == "SP-REL-17Q733SMF282T965DZVRZ9MSPD"
        and records[check.RELEASE].get("name") == pkg.TAG
        and cases.keys() == check.CASES
        and all(records[i]["maturity"] == "draft" for i in pending)
    )


# A changed risk is outside the scope of any exception.
RISK_DIGESTS = {
    "SP-RISK-22J9RVPHYZ86ADRXAEZJKRND6K": ("SP-R-01", "6bfc0ed480363a9009bc5f54448cfdb32370ee6b82b8b491a96e619d9360c0bb"),
    "SP-RISK-4BC2M0M3WE3W44FNGBWNHBN9CH": ("SP-R-02", "6f6f40542c86a6dcb6d183914923666fccdb2d5feaba998dd2105676b88c9d25"),
    "SP-RISK-1MB89QP3WDF4N4KPRVA5VHHHGM": ("SP-R-03", "7745c6f27b7732a600632bc6e1e8f77107b31d16827c1495c8205ca1b8da25ec"),
}


def exception_scope(project, cases, decision):
    """Derive the allowed findings independently from the projected native graph."""
    root = project / "spec"
    docs = {p.stem: check.read(p) for p in root.glob("*/*.json") if p.parent.name != "evidence"}
    sources = {i for c in cases.values() for i in [*c["subjects"], c["test"]]}
    links = {}
    evidence = set()
    for source in sorted(sources):
        for edge in docs[source]["relations"]:
            target = edge["target"]
            key = edge["relation_id"]
            require(key not in links, "Duplicate relation")
            links[key] = (source, target)
            if edge["type"] == "produces":
                require(target.startswith("SP-EVD-") and target not in evidence, "Duplicate product evidence")
                record = check.read(root / "evidence" / (pkg.safe(target) + ".json"))
                require(
                    record["id"] == target and record["maturity"] == "approved"
                    and record["run_context"]["test_id"] == source,
                    "Unbound product evidence",
                )
                evidence.add(target)
    require(len(evidence) == len(cases), "Incomplete product evidence")
    scope = sources | {check.RELEASE} | {t for s, t in links.values()}
    require({k for k in docs if k.startswith("SP-RISK-")} == RISK_DIGESTS.keys(), "Unexpected risks")
    for key, (label, digest) in RISK_DIGESTS.items():
        require(
            key in scope and docs[key]["display_id"] == label and docs[key]["risk_status"] == "open"
            and pkg.digest((root / "risks" / (key + ".json")).read_bytes()) == digest,
            "Changed risk outside owner decision",
        )
    pending = sorted(i for i in scope - evidence if docs[i]["maturity"] != "approved")
    require(authorized(docs, cases, pending, decision), "Missing release authorization")
    require(len(pending) <= 846 and len(links) <= 6354, "Additional items outside owner decision")
    return {"scope": sorted(scope), "pending": pending, "relations": links}


def validate_exception(gates, binding, expected):
    scope = expected["scope"]
    require(
        sorted(binding["release_scope"]["artifact_ids"]) == scope
        and sorted(gates["approval"]["subject_ids"]) == scope,
        "Unexpected native approval scope",
    )
    for name, reason in (("approval", "artifact_not_approved"), ("risks", "risk_status_open"),
                         ("relations", "relation_unreviewed")):
        row = gates[name]
        require(
            row["status"] == "failed" and row["findings"]
            and all(i["gate_id"] == name and i["reason"] == reason and i["blocking"] is True
                    for i in row["findings"]),
            f"Unauthorized {name} finding",
        )
    risks = gates["risks"]
    require(
        sorted(risks["subject_ids"]) == sorted(RISK_DIGESTS)
        and sorted(i["subject_id"] for i in risks["findings"]) == sorted(RISK_DIGESTS),
        "Unexpected open risk",
    )
    links = expected["relations"]
    row = gates["relations"]
    bindings = [r for r in row["evidence_bindings"] if r.get("relation_id")]
    findings = row["findings"]
    require(
        sorted(row["subject_ids"]) == sorted({s for s, t in links.values()})
        and len(links) == len(bindings) == len(findings)
        and all(r["status"] == "unreviewed" and r["selected_review_id"] is None
                and not r["matching_review_ids"] and not r["historical_review_ids"] for r in bindings)
        and {r["relation_id"]: (r["source_id"], r["target_id"]) for r in bindings} == links
        and all(len(f["relation_ids"]) == 1 for f in findings)
        and {f["relation_ids"][0]: f["subject_id"] for f in findings} == {k: v[0] for k, v in links.items()},
        "Unexpected relation or review",
    )


def validate_coverage(gate, binding, cases):
    """Check compact native hashes and references without multiplying the evidence history."""
    from specroad.model.canonical import canonical_json_sha256

    entries = [item for item in gate.get("evidence_bindings", []) if "observation" in item]
    require(len(entries) == 1, "Missing or ambiguous verification coverage")
    entry = entries[0]
    observation = entry["observation"]
    summary = observation["summary"]
    aggregation = observation["aggregation"]
    replaced = aggregation["replacement_assessment"]
    assessment = replaced["assessment"]
    require(
        observation["format_version"] == "verification-coverage-v1"
        and assessment["format_version"] == "verification-run-assessment-v2"
        and summary["verification_input_sha256"] == binding["verification_input_sha256"]
        and summary["configuration_hash"] == binding["configuration_sha256"]
        and summary["evaluation_sha256"] == binding["evaluation_sha256"]
        and entry["sha256"] == canonical_json_sha256(observation)
        and summary["aggregation_sha256"] == canonical_json_sha256(aggregation)
        and aggregation["replacement_assessment_sha256"] == canonical_json_sha256(replaced)
        and replaced["assessment_sha256"] == canonical_json_sha256(assessment),
        "Wrong compact coverage or verification input",
    )
    reasons = {"historical_other_state": "evaluated_subject_mismatch", "unbound": "run_context_missing"}
    groups = assessment["exclusion_groups"]
    require(groups.keys() == reasons.keys(), "Unknown or missing shared exclusions")
    shared = set()
    for name, reason in reasons.items():
        expected = [
            {k: row[k] for k in ("evidence_id", "artifact_sha256", "source_sha256")}
            for row in assessment["evidence_dispositions"]
            if row["disposition"] == name
        ]
        rows = groups[name]
        require(len(expected) == len(rows), "Incomplete shared evidence")
        for item, row in zip(expected, rows, strict=True):
            require(
                row == dict(item, disposition=name, reasons=[reason], missing_subject_ids=[])
                and row["evidence_id"] not in shared,
                "Invalid or duplicated shared evidence",
            )
            shared.add(row["evidence_id"])

    active = [name for name in reasons if groups[name]]
    expected_keys = {
        (subject, case["test"], case["test"], "overall")
        for case in cases.values()
        for subject in case["subjects"]
    }
    for row in assessment["checks"]:
        key = (row["subject_artifact_id"], row["contract_id"], row["test_id"], row["check_id"])
        require(key in expected_keys, "Unexpected or duplicate verification check")
        expected_keys.remove(key)
        require(
            row["exclusion_group_ids"] == active
            and all(
                item["disposition"] == "unselected" and item["evidence_id"] not in shared
                for item in row["excluded_evidence"]
            ),
            "Missing or repeated exclusion group",
        )
    require(not expected_keys, "Missing verification checks")


def validate_report(code, report, cases, configuration_hash, evaluation_hash, *, pending=(), exception=None):
    from specroad.model.canonical import canonical_json_sha256

    summary = report.get("summary") or {}
    require(
        report.get("command") == "release.readiness"
        and summary.get("complete") is True
        and (summary.get("force") or {}).get("used") is False,
        "Expected a complete, unforced release readiness report",
    )
    if pending:
        diagnostics = report["diagnostics"]
        require(
            pkg.TAG == "v1.5.1"
            and code == 3
            and report["status"] == "failed"
            and len(diagnostics) == 1
            and diagnostics[0]["code"] == "CORE_MODEL"
            and diagnostics[0]["category"] == "readiness"
            and diagnostics[0]["severity"] == "error",
            "Unexpected native approval diagnostics",
        )
    else:
        require(
            code == 0 and report["status"] == "success" and not report["diagnostics"],
            "SpecRoad readiness failed",
        )
    result = report["result"]
    require(
        result["format_version"] == "release-readiness-v2"
        and result["ready"] is (not pending)
        and result["status"] == ("blocked" if pending else "ready")
        and result["provisional"] is False
        and result["release_id"] == check.RELEASE,
        "Wrong format, unexpected decision or provisional report",
    )
    binding = result["binding"]
    require(
        result["input_sha256"] == canonical_json_sha256(binding)
        and binding["release_id"] == check.RELEASE
        and binding["scope_descriptor"]["configuration_id"] == check.CONFIG
        and binding["configuration_sha256"] == configuration_hash
        and binding["evaluation_sha256"] == evaluation_hash
        and binding["verification_input_sha256"],
        "Wrong product or evaluation",
    )
    gates = {row["gate_id"]: row for row in result["gates"]}
    require(
        len(result["gates"]) == len(GATES) and gates.keys() == GATES,
        "Incomplete gate list",
    )
    if exception is not None:
        require(pending and pending == exception["pending"], "Unexpected draft selection")
        validate_exception(gates, binding, exception)
    for row in gates.values():
        if exception is not None and row["gate_id"] in ("relations", "risks"):
            continue
        if pending and row["gate_id"] == "approval":
            findings = row["findings"]
            require(
                row["status"] == "failed"
                and all(
                    item["gate_id"] == "approval" and item["reason"] == "artifact_not_approved"
                    for item in findings
                )
                and sorted(item["subject_id"] for item in findings) == sorted(pending)
                and set(pending) <= set(row["subject_ids"]),
                "Reasons other than the authorized missing formal approvals",
            )
            continue
        require(
            row["status"] == ("passed" if row["subject_ids"] else "not_applicable") and not row["findings"],
            f"Blocked gate {row['gate_id']}",
        )
    validate_coverage(gates["coverage"], binding, cases)
    scope = set(binding["release_scope"]["artifact_ids"])
    subjects = {s for item in cases.values() for s in item["subjects"]}
    tests = {item["test"] for item in cases.values()}
    require(
        {s for s in scope if s.startswith(("SP-REQ-", "SP-CAP-"))} == subjects
        and {s for s in scope if s.startswith("SP-TEST-")} == tests,
        "Native release scope",
    )
    for key in ("approval", "implementation", "coverage", "verification"):
        require(subjects <= set(gates[key]["subject_ids"]), f"Incomplete {key} coverage")


def readiness(folder, records, cases, cfg, manifest, owner=None):
    from specroad.authoring.code_qualification import project_code_services
    from specroad.cli import main
    from specroad.cli.invocation_context import InvocationContextBuilder

    runs = check.receipts(folder, manifest, cases)
    now = datetime.now(UTC).strftime("%Y-%m-%dT%H:%M:%SZ")
    selection = evaluation(folder, manifest, cases, runs, cfg, now)
    (folder / "laufwahl.json").write_bytes(selection.source_bytes)
    report = folder / "freigabe.json"
    with tempfile.TemporaryDirectory(dir=folder) as temp:
        project = Path(temp) / "specroad"
        shutil.copytree(
            check.PROJECT,
            project,
            ignore=shutil.ignore_patterns(".specroad", "__pycache__"),
        )
        project_runs(project, records, cases, runs, selection, now)
        exception = exception_scope(project, cases, owner) if approvals(records, cases) else None
        context = InvocationContextBuilder(restore_services=project_code_services(pkg.ROOT, None))
        with report.open("w") as log, redirect_stdout(log):
            code = main(
                [
                    "release",
                    "readiness",
                    check.RELEASE,
                    "--project",
                    str(project),
                    "--configuration",
                    check.CONFIG,
                    "--evaluation-inputs",
                    str(folder / "eingaben.json"),
                    "--format",
                    "json",
                ],
                context_builder=context,
            )
    pending = exception["pending"] if exception else []
    validate_report(code, check.read(report), cases, cfg.sha256, selection.sha256,
                    pending=pending, exception=exception)
    require(
        check.receipts(folder, manifest, cases) == runs,
        "Proof changed during evaluation",
    )
    digest = pkg.digest(report.read_bytes())
    if exception:
        decision = dict(
            exception, commit=manifest["commit"], tag=pkg.TAG, release_id=check.RELEASE,
            owner_decision_date=owner["date"], native_report_sha256=digest, native_ready=False,
            individual_reviews_granted=False, risks=RISK_DIGESTS, cases=len(cases),
        )
        (folder / "freigabeausnahme.json").write_text(json.dumps(decision, indent=2, sort_keys=True) + "\n")
    return digest
