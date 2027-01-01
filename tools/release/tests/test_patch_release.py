"""AK-156. Only the documented release-specific exceptions may pass."""

import json
import os
import sys
import tempfile
import unittest
from copy import deepcopy
from pathlib import Path
from threading import Event
from unittest.mock import patch

from specroad.model.canonical import canonical_json_sha256

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import abnahme as check
import comparisons
import freigabe as gate
import paket as pkg
import uebergabe
from test_freigabe import compact_coverage, envelope


class PatchRelease(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.decision = {"date": "2027-01-01", "tag": "v1.5.1", "release_id": check.RELEASE,
                        "decision": "approved"}
        cls.records, cls.entries = check.load()
        cls.cases = check.assignment(cls.records, cls.entries, finished=False)
        cls.subjects = sorted({s for row in cls.cases.values() for s in row["subjects"]})
        cls.ids = sorted(cls.subjects + [c["test"] for c in cls.cases.values()] + [check.RELEASE])

    def test_patch_cases_and_all_completed_phases_are_required(self):
        self.assertEqual(len(check.PATCH_CASES), 32)
        self.assertEqual(len(check.PATCH_STEPS), 48)
        self.assertEqual(len(check.BASE_STEPS), 63)
        self.assertEqual(len(check.CASES_120), 17)
        self.assertEqual(len(check.STEPS_120), 39)
        self.assertEqual(len(check.CASES_130), 15)
        self.assertEqual(len(check.STEPS_130), 39)
        self.assertEqual(len(check.CASES_140), 19)
        self.assertEqual(len(check.STEPS_140), 39)
        self.assertEqual(len(check.CURRENT_CASES), 10)
        self.assertEqual(len(check.CURRENT_STEPS), 15)
        self.assertEqual(len(self.ids), 511)
        rows = deepcopy(self.entries)
        for row in rows:
            row["implemented"] = True
        self.assertEqual(check.assignment(self.records, rows, finished=True), self.cases)
        for row in rows:
            if row["display_id"] not in check.STEPS:
                continue
            with self.subTest(step=row["display_id"]):
                row["implemented"] = False
                with self.assertRaisesRegex(ValueError, "Unfinished"):
                    check.assignment(self.records, rows, finished=True)
                row["implemented"] = True
        final = next(r for r in rows if r["display_id"] == "107-16.R")
        final["relations"] = [r for r in final["relations"] if r["target"] != self.cases["AK-156"]["test"]]
        with self.assertRaisesRegex(ValueError, "Incomplete"):
            check.assignment(self.records, rows, finished=True)

    def test_no_exception_without_a_recorded_owner_decision(self):
        self.assertFalse(gate.authorized(self.records, self.cases, self.ids))

    def test_private_decision_must_match_exact_commit_tag_and_scope(self):
        commit = "b" * 40
        record = {"date": "2027-01-01", "repository_id": 1478152172, "tag": "v1.5.1", "commit": commit,
                  "release_id": check.RELEASE, "decision": "approved",
                  "scope": ["formal_drafts", "unreviewed_relations", "SP-R-01", "SP-R-02", "SP-R-03"]}
        with tempfile.TemporaryDirectory() as name:
            folder = Path(name)
            path = folder / "owner-decision-v1.5.1.json"
            self.assertIsNone(gate.owner_decision(folder, commit))
            path.write_text(json.dumps(record))
            path.chmod(0o600)
            self.assertEqual(gate.owner_decision(folder, commit), record)
            for key, value in (("commit", "a" * 40), ("tag", "v1.5.0"), ("scope", ["all"]),
                               ("decision", "pending"), ("release_id", "other"), ("repository_id", 1)):
                path.write_text(json.dumps(dict(record, **{key: value})))
                with self.subTest(field=key), self.assertRaises(ValueError):
                    gate.owner_decision(folder, commit)
            path.write_text(json.dumps(record))
            path.chmod(0o644)
            with self.assertRaises(ValueError):
                gate.owner_decision(folder, commit)

    def test_exception_is_bound_to_release_and_to_drafts(self):
        records = {k: dict(self.records[k], maturity="draft") for k in self.ids}
        self.assertTrue(gate.authorized(records, self.cases, self.ids, self.decision))
        with patch.object(pkg, "TAG", "v1.0.8"):
            self.assertFalse(gate.authorized(records, self.cases, self.ids, self.decision))
            with self.assertRaisesRegex(ValueError, "Wrong release version"):
                check.assignment(records, self.entries, finished=False)
        records[self.subjects[0]]["maturity"] = "rejected"
        self.assertFalse(gate.authorized(records, self.cases, self.ids, self.decision))

    def test_neither_previous_draft_nor_previous_release_can_use_current_exception(self):
        records = {k: dict(self.records[k], maturity="draft") for k in self.ids}
        for tag in ("v1.2.0", "v1.2.1", "v1.3.0", "v1.4.0", "v1.5.0"):
            with self.subTest(tag=tag):
                records[check.RELEASE]["name"] = tag
                self.assertFalse(gate.authorized(records, self.cases, self.ids, self.decision))
                with self.assertRaisesRegex(ValueError, "Wrong release version"):
                    check.assignment(records, self.entries, finished=False)
                with patch.object(pkg, "TAG", tag):
                    self.assertFalse(gate.authorized(records, self.cases, self.ids, self.decision))

    def test_missing_or_withdrawn_decision_blocks_the_tag(self):
        rows = [dict(row, implemented=True) for row in self.entries]
        for decisions, message in (([None], "formale SpecRoad-Freigaben"),
                                   ([self.decision, None], "Changed owner decision")):
            with (
                self.subTest(message=message),
                tempfile.TemporaryDirectory() as name,
                patch.object(uebergabe, "verify_series", return_value="b" * 40),
                patch.object(check, "load", return_value=(self.records, rows)),
                patch.object(gate, "owner_decision", side_effect=decisions),
                patch.object(uebergabe.github, "verify_release_repository"),
                patch.object(uebergabe, "ubuntu_tests") as matrix,
                patch.object(uebergabe, "ensure_tag") as tag,
                patch.object(uebergabe.worker, "read", return_value={"aktiv": True, "lauf": "trial"}),
                patch.object(uebergabe, "git", return_value=name),
                self.assertRaisesRegex(ValueError, message),
            ):
                uebergabe.handoff(Path(name), "trial", lambda *_: None)
            self.assertEqual(matrix.call_count, int(len(decisions) == 2))
            tag.assert_not_called()

    def test_ubuntu_failure_or_change_of_dev_prevents_the_tag_even_without_ci_setting(self):
        commit = "b" * 40
        rows = [dict(row, implemented=True) for row in self.entries]
        for failure, reason in ((ValueError("Ubuntu failed"), "Ubuntu failed"), (None, "Series changed")):
            with (
                self.subTest(reason=reason),
                tempfile.TemporaryDirectory() as name,
                patch.dict(os.environ, {"SHARDPACER_RELEASE_CI": "0"}),
                patch.object(gate, "owner_decision", return_value=self.decision),
                patch.object(uebergabe, "verify_series", side_effect=[commit, "c" * 40]),
                patch.object(check, "load", return_value=(self.records, rows)),
                patch.object(uebergabe.github, "verify_release_repository"),
                patch.object(uebergabe, "ubuntu_tests", side_effect=failure) as matrix,
                patch.object(uebergabe, "ensure_tag") as tag,
                self.assertRaisesRegex(ValueError, reason),
            ):
                uebergabe.handoff(Path(name), "trial", lambda *_: None)
            matrix.assert_called_once()
            self.assertEqual(matrix.call_args.args[1], commit)
            tag.assert_not_called()

    def native_report(self):
        binding = {
            "release_id": check.RELEASE,
            "configuration_sha256": "a" * 64,
            "scope_descriptor": {"configuration_id": check.CONFIG},
            "evaluation_sha256": "b" * 64,
            "verification_input_sha256": "c" * 64,
            "release_scope": {"artifact_ids": self.ids},
        }
        gates = [
            {"gate_id": k, "subject_ids": self.subjects, "findings": [], "status": "passed"}
            for k in sorted(gate.GATES)
        ]
        approval = next(g for g in gates if g["gate_id"] == "approval")
        approval.update(
            status="failed",
            subject_ids=self.ids,
            findings=[
                {"gate_id": "approval", "subject_id": s, "reason": "artifact_not_approved"} for s in self.ids
            ],
        )
        compact_coverage(gates, binding, self.cases)
        return envelope(
            {
                "format_version": "release-readiness-v2",
                "ready": False,
                "status": "blocked",
                "provisional": False,
                "release_id": check.RELEASE,
                "binding": binding,
                "input_sha256": canonical_json_sha256(binding),
                "gates": gates,
            },
            diagnostics=[{"code": "CORE_MODEL", "category": "readiness", "severity": "error"}],
        )

    def test_one_unrelated_finding_or_one_wrong_draft_blocks(self):
        def validate(report, pending):
            gate.validate_report(3, report, self.cases, "a" * 64, "b" * 64, pending=pending)

        validate(self.native_report(), self.ids)
        for pending in [[], self.ids[:-1], [*self.ids, "other"]]:
            with self.assertRaises(ValueError):
                validate(self.native_report(), pending)
        for key in sorted(gate.GATES):
            with self.subTest(gate=key):
                report = self.native_report()
                affected = next(g for g in report["result"]["gates"] if g["gate_id"] == key)
                affected.update(status="failed")
                affected["findings"].append(
                    {
                        "gate_id": key,
                        "subject_id": self.subjects[0],
                        "reason": "approval_human_review_rejected",
                    }
                )
                with self.assertRaises(ValueError):
                    validate(report, self.ids)
        report = self.native_report()
        report["complete"] = True  # A misplaced flag cannot override the native summary.
        report["summary"]["complete"] = False
        with self.assertRaises(ValueError):
            validate(report, self.ids)

    def test_draft_exception_never_covers_forced_or_incomplete_input(self):
        for change in ("wrong_command", "wrong_hash", "forced", "no_coverage"):
            report = self.native_report()
            if change == "wrong_command":
                report["command"] = "coverage"
            elif change == "wrong_hash":
                item = next(g for g in report["result"]["gates"] if g["gate_id"] == "coverage")
                item["evidence_bindings"][0]["sha256"] = "0" * 64
            elif change == "no_coverage":
                next(g for g in report["result"]["gates"] if g["gate_id"] == "coverage")["evidence_bindings"] = []
            else:
                report["summary"]["force"]["used"] = True
            with self.subTest(change=change), self.assertRaises(ValueError):
                gate.validate_report(3, report, self.cases, "a" * 64, "b" * 64, pending=self.ids)

    def test_owner_exception_requires_matching_risks_and_unreviewed_edges(self):
        scope = ["source", *gate.RISK_DIGESTS]
        binding = {"release_scope": {"artifact_ids": sorted(scope)}}
        expected = {"scope": sorted(scope), "relations": {"edge": ("source", "target")}}

        def blocked(name, subjects, reason):
            return {
                "status": "failed", "subject_ids": subjects,
                "findings": [{"gate_id": name, "reason": reason, "subject_id": i, "blocking": True} for i in subjects],
            }

        rows = {
            "approval": blocked("approval", scope, "artifact_not_approved"),
            "risks": blocked("risks", list(gate.RISK_DIGESTS), "risk_status_open"),
            "relations": blocked("relations", ["source"], "relation_unreviewed"),
        }
        rows["relations"]["evidence_bindings"] = [
            {"relation_id": "edge", "source_id": "source", "target_id": "target", "status": "unreviewed",
                 "selected_review_id": None, "matching_review_ids": [], "historical_review_ids": []}
        ]
        rows["relations"]["findings"][0]["relation_ids"] = ["edge"]
        gate.validate_exception(rows, binding, expected)
        for key, value in (("source_id", "other"), ("target_id", "other"), ("status", "rejected"),
                           ("selected_review_id", "old"), ("historical_review_ids", ["old"]),
                           ("matching_review_ids", ["other"])):
            changed = deepcopy(rows)
            changed["relations"]["evidence_bindings"][0][key] = value
            with self.subTest(field=key), self.assertRaises(ValueError):
                gate.validate_exception(changed, binding, expected)
        for name, changes in (("risks", {"subject_id": "unseen"}),
                              ("approval", {"reason": "approval_human_review_rejected"}),
                              ("relations", {"relation_ids": ["missing"]}),
                              ("relations", {"relation_ids": ["edge", "other"]})):
            changed = deepcopy(rows)
            changed[name]["findings"][0].update(changes)
            with self.subTest(gate=name, changes=changes), self.assertRaises(ValueError):
                gate.validate_exception(changed, binding, expected)
        with self.assertRaises(ValueError):
            gate.validate_exception(rows, {"release_scope": {"artifact_ids": scope + ["other"]}}, expected)

    def test_paired_runs_only_use_two_authorized_physical_sites(self):
        hosts = ["node-a", "node-b", "node-c"]
        for spec in ("node-a", "node-b node-b", "node-b foreign", "node-a node-b node-c"):
            with patch.dict(os.environ, SHARDPACER_COMPARISON_HOSTS=spec), self.assertRaises(ValueError):
                comparisons.destinations(hosts)
        with patch.dict(os.environ, SHARDPACER_COMPARISON_HOSTS="node-c node-a"):
            self.assertEqual(comparisons.destinations(hosts), ["node-c", "node-a"])

    def test_free_site_takes_remaining_whole_series(self):
        for slower in ("node-a", "node-b"):
            with self.subTest(slower=slower):
                self.check_schedule(slower)

    def check_schedule(self, slower):
        assigned = {"node-a": [], "node-b": []}
        finished = Event()

        def measure(run, python, host, variant, live):
            assigned[host].append(variant)
            if host == slower:
                self.assertTrue(finished.wait(5))
            elif len(assigned[host]) == 3:
                finished.set()

        with patch.object(comparisons, "run_series", side_effect=measure):
            comparisons.distributed(None, list(assigned), None, lambda: None)
        self.assertEqual(len(assigned[slower]), 1)
        self.assertCountEqual(assigned["node-a"] + assigned["node-b"], comparisons.VARIANTS)

    def test_comparison_failure_stops_new_assignments(self):
        with (
            patch.object(comparisons, "run_series", side_effect=ValueError("incomplete")) as measure,
            self.assertRaisesRegex(ValueError, "incomplete"),
        ):
            comparisons.distributed(None, ["node-a", "node-b"], None, lambda: None)
        self.assertLessEqual(measure.call_count, 2)

    def test_recovery_after_missing_release_response_never_moves_the_tag(self):
        expected = "a" * 40
        with patch.object(uebergabe, "git", side_effect=["", "", "ok"]) as git:
            uebergabe.ensure_tag(expected)
            git.assert_called_with("push", "origin", f"{expected}:refs/tags/{pkg.TAG}")
        with patch.object(uebergabe, "git", side_effect=["", f"{expected} refs/tags/{pkg.TAG}"]) as git:
            uebergabe.ensure_tag(expected)
            self.assertEqual(git.call_count, 2)

    def test_manual_ubuntu_dispatch_is_not_repeated_and_both_jobs_are_mandatory(self):
        commit = "b" * 40
        run = {
            "id": 19,
            "head_sha": commit,
            "head_branch": "dev",
            "event": "workflow_dispatch",
            "repository": {"id": uebergabe.github.REPO_ID},
            "status": "completed",
            "conclusion": "success",
        }
        jobs = [
            {"name": f"Rust and SSH integration · Ubuntu {v}", "head_sha": commit, "conclusion": "success"}
            for v in ("24.04", "26.04")
        ]
        calls = []

        def api(endpoint, **kwargs):
            if endpoint.endswith("/dispatches"):
                calls.append(kwargs)
                raise ConnectionError("response lost")
            if "/jobs?" in endpoint:
                return {"total_count": len(jobs), "jobs": jobs}
            return {"workflow_runs": [run] if calls else []}

        with tempfile.TemporaryDirectory() as name, patch.object(uebergabe.github, "api", side_effect=api):
            folder = Path(name)

            def verify():
                uebergabe.ubuntu_tests(folder, commit, lambda: None, lambda *args: None)

            with self.assertRaises(ConnectionError):
                verify()
            with self.assertRaisesRegex(ValueError, "Different Ubuntu test request"):
                uebergabe.ubuntu_tests(folder, "d" * 40, lambda: None, lambda *args: None)
            jobs[1]["conclusion"] = "skipped"
            with self.assertRaisesRegex(ValueError, "both successful"):
                verify()
            self.assertFalse((folder / "ubuntu.json").exists())
            jobs[1]["conclusion"] = "success"
            jobs[0]["head_sha"] = "c" * 40
            with self.assertRaisesRegex(ValueError, "both successful"):
                verify()
            jobs[0]["head_sha"] = commit
            verify()
            self.assertEqual(check.read(folder / "ubuntu.json")["run"], 19)
            self.assertEqual(calls, [{"method": "POST", "body": {"ref": "dev"}}])

    def test_earlier_regression_cannot_take_over_a_missing_current_case(self):
        rows = deepcopy(self.entries)
        current = next(s for s in rows if s["display_id"] == "120-12.R")
        previous = next(s for s in rows if s["display_id"] == "107-16.R")
        edge = next(r for r in current["relations"] if r["target"] == self.cases["AK-173"]["test"])
        current["relations"].remove(edge)
        with self.assertRaisesRegex(ValueError, "Incomplete Release"):
            check.assignment(self.records, rows, finished=False)
        previous["relations"].append(edge)
        with self.assertRaisesRegex(ValueError, "Wrong case owner"):
            check.assignment(self.records, rows, finished=False)

    def test_current_case_requires_its_own_r_step_and_all_six_plans(self):
        rows = {step["display_id"]: step for step in self.entries}
        for label, earlier in (
            ("AK-188", "120-13.R"), ("AK-189", "130-13.R"), ("AK-207", "130-13.R"),
            ("AK-208", "140-13.R"), ("AK-217", "140-13.R"),
        ):
            case = self.cases[label]
            current, previous = deepcopy(rows[case["step"]]), deepcopy(rows[earlier])
            edge = next(r for r in current["relations"] if r["target"] == case["test"])
            current["relations"].remove(edge)
            previous["relations"].append(edge)
            changed = {**rows, case["step"]: current, earlier: previous}
            with self.subTest(label=label), self.assertRaisesRegex(ValueError, "Wrong case owner"):
                check.assignment(self.records, changed.values(), finished=False)
        for missing in check.PLAN_STEPS:
            records = dict(self.records)
            release = deepcopy(self.records[check.RELEASE])
            records[check.RELEASE] = release
            release["readiness_policy"]["planning_coverage"]["plan_ids"].remove(missing)
            with self.subTest(missing=missing), self.assertRaisesRegex(ValueError, "Incomplete planning policy"):
                check.assignment(records, self.entries, finished=False)

    def test_unlisted_case_cannot_default_to_the_original_plan(self):
        records = deepcopy(self.records)
        records[self.cases["AK-01"]["test"]]["display_id"] = "AK-999"
        with self.assertRaisesRegex(ValueError, "Unlisted acceptance case AK-999"):
            check.assignment(records, self.entries, finished=False)

    def test_every_acceptance_has_one_owner_in_its_original_plan(self):
        for labels, steps in (
            (range(1, 125), check.BASE_STEPS),
            (range(125, 157), check.PATCH_STEPS),
            (range(157, 174), check.STEPS_120),
            (range(174, 189), check.STEPS_130),
            (range(189, 208), check.STEPS_140),
            (range(208, 218), check.CURRENT_STEPS),
        ):
            for number in labels:
                case = self.cases[f"AK-{number:02}"]
                self.assertIn(case["step"], steps)
                self.assertTrue(case["step"].endswith(".R"))
        rows = deepcopy(self.entries)
        owner = next(row for row in rows if row["display_id"] == self.cases["AK-173"]["step"])
        edge = next(r for r in owner["relations"] if r["target"] == self.cases["AK-173"]["test"])
        owner["relations"].append(deepcopy(edge))
        with self.assertRaisesRegex(ValueError, "Two responsible R steps for AK-173"):
            check.assignment(self.records, rows, finished=False)

    def test_existing_tag_must_resolve_to_the_same_commit(self):
        ref = "refs/tags/" + pkg.TAG
        for found in ("d" * 40, "e" * 40):
            with patch.object(uebergabe, "git", side_effect=["", f"{found} {ref}"]) as git:
                if found == "d" * 40:
                    uebergabe.ensure_tag("d" * 40)
                else:
                    with self.assertRaisesRegex(ValueError, "Conflicting remote tag"):
                        uebergabe.ensure_tag("d" * 40)
                self.assertEqual(git.call_count, 2)

    def test_unchanged_sources_do_not_license_an_incomplete_inventory(self):
        products = {pkg.BINARY: b"app", pkg.PLUGIN: b"plugin"}
        components = [
            {
                "name": "demo",
                "version": "1",
                "kind": "direct",
                "license": "MIT",
                "documents": ["demo/LICENSE"],
                "sources": [],
            }
        ]
        with self.assertRaisesRegex(ValueError, "Missing notice"):
            pkg.distribution(products, {}, components, {}, {})


if __name__ == "__main__":
    unittest.main()
