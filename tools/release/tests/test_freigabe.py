"""V1 configuration and negative controls. Use the interpreter of the installed SpecRoad."""

import sys
import tempfile
import unittest
from copy import deepcopy
from pathlib import Path

from specroad.model.canonical import canonical_json_sha256
from specroad.storage.domain_artifact import DomainArtifact
from specroad.storage.record_artifact import RecordArtifact

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import abnahme as a
import freigabe as f
import paket as pkg


def compact_coverage(gates, binding, cases):
    """Build the same nested observation that SpecRoad 1.1 uses for release readiness."""
    history = {
        "evidence_id": "historical",
        "source_sha256": "1" * 64,
        "artifact_sha256": "2" * 64,
        "disposition": "historical_other_state",
        "reasons": ["evaluated_subject_mismatch"],
        "missing_subject_ids": [],
    }
    assessment = {
        "format_version": "verification-run-assessment-v2",
        "exclusion_groups": {"historical_other_state": [history], "unbound": []},
        "evidence_dispositions": [dict(history, run_context={})],
        "checks": [
            {
                "subject_artifact_id": subject,
                "contract_id": item["test"],
                "test_id": item["test"],
                "check_id": "overall",
                "exclusion_group_ids": ["historical_other_state"],
                "excluded_evidence": [],
            }
            for item in cases.values()
            for subject in item["subjects"]
        ],
    }
    evidence = next(row for row in gates if row["gate_id"] == "coverage")
    evidence["evidence_bindings"] = [coverage_binding(assessment, binding)]
    return assessment


def coverage_binding(assessment, binding):
    replaced = {"assessment": assessment, "assessment_sha256": canonical_json_sha256(assessment)}
    aggregation = {
        "replacement_assessment": replaced,
        "replacement_assessment_sha256": canonical_json_sha256(replaced),
    }
    observation = {
        "format_version": "verification-coverage-v1",
        "summary": {
            "aggregation_sha256": canonical_json_sha256(aggregation),
            "verification_input_sha256": binding["verification_input_sha256"],
            "configuration_hash": binding["configuration_sha256"],
            "evaluation_sha256": binding["evaluation_sha256"],
        },
        "aggregation": aggregation,
    }
    return {"observation": observation, "sha256": canonical_json_sha256(observation)}


def envelope(result, *, diagnostics=None):
    return {
        "command": "release.readiness",
        "summary": {"complete": True, "force": {"used": False}},
        "result": result,
        "status": "failed" if diagnostics else "success",
        "diagnostics": diagnostics or [],
    }


class GateTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.records, cls.rows = a.load()
        cls.cases = a.assignment(cls.records, cls.rows, finished=False)
        cls.cfg = a.configuration(cls.records)

    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        original = self.root / "kandidat"
        original.mkdir()
        (original / "probe").write_bytes(b"synthetic A")
        (self.root / "eingaben.json").write_bytes(
            pkg.encode(
                {
                    "format_version": "verification-files-v1",
                    "root": str(original.resolve()),
                    "roles": {"probe": "input"},
                }
            )
        )
        self.runs = self.root / "laeufe"
        self.runs.mkdir()
        self.manifest = {
            "commit": "0" * 40,
            "configuration": self.cfg.sha256,
            "inputs": {"probe": pkg.digest(b"synthetic A")},
        }
        self.date = "2026-12-14T12:00:00Z"
        for label, item in self.cases.items():
            body = ("Synthetische Kontrollprobe " + label).encode()
            (self.runs / (label + ".log")).write_bytes(body)
            row = {
                "candidate": self.manifest,
                "case": label,
                "test": item["test"],
                "exit_code": 0,
                "result": "passed",
                "sha256": pkg.digest(body),
                "run_id": "probe:" + label,
                "produced_at": self.date,
            }
            (self.runs / (label + ".json")).write_bytes(pkg.encode(row))

    def test_exact_v1_independent_of_future_regressions_and_single_missing_step(self):
        rows = deepcopy(self.rows)
        for row in rows:
            row["implemented"] = row["display_id"] in a.STEPS
        self.assertEqual(len(a.assignment(self.records, rows, finished=True)), 148)
        next(s for s in rows if s["display_id"] == "107-16.C")["implemented"] = False
        with self.assertRaisesRegex(ValueError, "Unfinished"):
            a.assignment(self.records, rows, finished=True)
        with self.assertRaisesRegex(ValueError, "V1 steps"):
            a.assignment(
                self.records,
                [s for s in rows if s["display_id"] != "01.W"],
                finished=False,
            )

    def test_single_failed_missing_stale_or_wrong_build_receipt_blocks(self):
        path = self.runs / "AK-119.json"
        saved = a.read(path)
        for edit in [
            {"result": "failed"},
            {"exit_code": 1},
            {"sha256": "0" * 64},
            {"candidate": dict(self.manifest, configuration="1" * 64)},
            {"candidate": dict(self.manifest, inputs={"probe": pkg.digest(b"synthetic B")})},
        ]:
            path.write_bytes(pkg.encode(dict(saved, **edit)))
            with self.assertRaises(ValueError):
                a.receipts(self.root, self.manifest, self.cases)
        path.unlink()
        with self.assertRaises(ValueError):
            a.receipts(self.root, self.manifest, self.cases)

    def test_original_inputs_and_native_run_bindings(self):
        runs = a.receipts(self.root, self.manifest, self.cases)
        selection = f.evaluation(self.root, self.manifest, self.cases, runs, self.cfg, self.date)
        self.assertEqual(selection.data["configuration_hash"], self.cfg.sha256)
        self.assertEqual(len(selection.data["required_runs"]), 652)
        project = self.root / "isolated"
        for kind in ("tests", "evidence", "releases"):
            (project / "spec" / kind).mkdir(parents=True)
        f.project_runs(project, self.records, self.cases, runs, selection, self.date)
        evidence = list((project / "spec/evidence").glob("*.json"))
        self.assertEqual(len(evidence), 148)
        for path in (project / "spec").glob("*/*.json"):
            data = a.read(path)
            kind = data["artifact_type"]
            reader = DomainArtifact if kind == "release" else RecordArtifact
            reader(
                path.read_bytes(),
                expected_type=kind,
                path=path.relative_to(project).as_posix(),
            )
            if data["artifact_type"] == "evidence":
                self.assertEqual(data["run_context"]["subject_state_sha256"], selection.state_sha256)
                self.assertEqual(data["configuration_hash"], self.cfg.sha256)
        (self.root / "kandidat/probe").write_bytes(b"synthetic B")
        with self.assertRaisesRegex(ValueError, "Candidate inputs"):
            f.evaluation(self.root, self.manifest, self.cases, runs, self.cfg, self.date)

    def test_compact_exclusions_are_bound_once_and_references_are_complete(self):
        cases = {"one": {"test": "test", "subjects": ["req", "cap"]}}
        binding = {
            "verification_input_sha256": "1" * 64,
            "configuration_sha256": "2" * 64,
            "evaluation_sha256": "3" * 64,
        }
        gates = [{"gate_id": "coverage"}]
        assessment = compact_coverage(gates, binding, cases)
        original = deepcopy(gates)
        f.validate_coverage(gates[0], binding, cases)
        self.assertEqual(original, gates)
        for modify in (
            lambda a: a["checks"][0].update(exclusion_group_ids=[]),
            lambda a: a["checks"][0].update(exclusion_group_ids=["unbound"]),
            lambda a: a["checks"][0].update(excluded_evidence=a["exclusion_groups"]["historical_other_state"]),
            lambda a: a["checks"].pop(),
            lambda a: a["checks"].append(a["checks"][0]),
            lambda a: a["exclusion_groups"]["historical_other_state"].clear(),
            lambda a: a["exclusion_groups"]["historical_other_state"][0].update(source_sha256="0" * 64),
        ):
            changed = deepcopy(assessment)
            modify(changed)
            row = {"evidence_bindings": [coverage_binding(changed, binding)]}
            with self.assertRaises(ValueError):
                f.validate_coverage(row, binding, cases)
        gates[0]["evidence_bindings"][0]["sha256"] = "0" * 64
        with self.assertRaises(ValueError):
            f.validate_coverage(gates[0], binding, cases)

    def test_reject_incomplete_provisional_or_unbound_report_even_if_ready(self):
        subjects = sorted({s for row in self.cases.values() for s in row["subjects"]})
        tests = sorted(item["test"] for item in self.cases.values())
        binding = {
            "release_id": a.RELEASE,
            "configuration_sha256": self.cfg.sha256,
            "scope_descriptor": {"configuration_id": a.CONFIG},
            "evaluation_sha256": "7" * 64,
            "verification_input_sha256": "8" * 64,
            "release_scope": {"artifact_ids": subjects + tests},
        }
        gates = [
            {"gate_id": k, "subject_ids": subjects, "findings": [], "status": "passed"}
            for k in sorted(f.GATES)
        ]
        compact_coverage(gates, binding, self.cases)
        data = {
            "format_version": "release-readiness-v2",
            "ready": True,
            "status": "ready",
            "provisional": False,
            "release_id": a.RELEASE,
            "binding": binding,
            "input_sha256": canonical_json_sha256(binding),
            "gates": gates,
        }

        def validate(result, code=0):
            report = envelope(result)
            f.validate_report(code, report, self.cases, self.cfg.sha256, "7" * 64)

        validate(data)
        for edit in [
            {"format_version": "release-readiness-v1"},
            {"provisional": True},
            {"ready": False},
            {"gates": gates[:-1]},
            {"input_sha256": "0" * 64},
            {"gates": [dict(gates[0], status="failed"), *gates[1:]]},
        ]:
            with self.assertRaises(ValueError):
                validate(dict(data, **edit))
        with self.assertRaises(ValueError):
            validate(data, code=1)


if __name__ == "__main__":
    unittest.main()
