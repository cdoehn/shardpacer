"""Private acceptance-register controls. The fake bytes only exercise verifier rejection paths."""

import json
import re
import shutil
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import abnahme as check
import paket as pkg
import protokoll
import pruefstand as execution
import standorte
import uebergabe

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "measurements"))
import auswertung
import produktlauf
import vergleich
from kontrollen import check_intervals, profile_guidance
from paarlauf import schedule


def sample_files(run):
    for folder, count in [
        ("lernen", 4),
        ("ssh", 3),
        *((f"vergleich-{name}", 60) for name in ("sqlite", "monitor", "slow", "cargo")),
    ]:
        path = run / folder
        path.mkdir()
        names = ["setup", "summary", *(f"run-{i:03}" for i in range(count))]
        if folder != "lernen":
            names.extend(["groups", "prime"])
        if count == 60:
            names.extend(["limits", "progress"])
        for name in names:
            (path / f"{name}.json").write_text("test data only")


class StartBoundaries(unittest.TestCase):
    def trace(self, *, spare=False):
        def stamp(t):
            return json.dumps({"domain": "clock", "nanos": t})

        def mark(phase, t, key, attempt=None):
            events.append(("scheduler_" + phase, *key, t, t, "clock", attempt))

        events = []
        starts = []
        mark("work_admitted", 100, (None, None))
        keys = [("a", "1"), ("a", "2")] if spare else [("a", "1"), ("b", "1"), ("c", "1")]
        mark("collection_slot_returned", 110, keys[0])
        if not spare:
            for i, key in enumerate(keys[1:], 1):
                mark("profile_slot_returned", 110 + i, key)
        for i in range(6):
            key = keys[i % len(keys)]
            ready = 100 if spare and i == 1 else 110 + i
            sent = 200 + 100 * i
            if i >= len(keys):
                ready = sent - 10
                mark("slot_returned", ready, key)
            starts.append((*key, str(i), stamp(ready), stamp(sent)))
            mark("grant_sent", sent + 1, key, str(i))
        return events, starts

    def test_collection_probe_idle_and_regular_releases_are_distinct(self):
        for spare in (False, True):
            marks = check_intervals(*self.trace(spare=spare), 90, "clock", spare)
            self.assertEqual(len(marks), 6)
            self.assertTrue(all(m["joint_check_ns"] == 0 for m in marks))
            self.assertEqual(sum(m["first"] == "slot_first" for m in marks), int(spare))

    def test_missing_probe_or_reused_slot_is_rejected(self):
        events, starts = self.trace()
        with self.assertRaisesRegex(ValueError, "batch profile"):
            check_intervals(events[:2] + events[3:], starts, 90, "clock", False)
        events[2] = events[3]
        with self.assertRaisesRegex(ValueError, "slot release"):
            check_intervals(events, starts, 90, "clock", False)

    def test_foreign_or_duplicate_grant_is_rejected(self):
        events, starts = self.trace(spare=True)
        wire = next(e for e in events if e[0] == "scheduler_grant_sent")
        with self.assertRaisesRegex(ValueError, "duplicate grant event"):
            check_intervals([*events, wire], starts, 90, "clock", True)
        for key in [("foreign", "1"), ("a", "2")]:
            changed = [(e[0], *key, *e[3:]) if e == wire else e for e in events]
            with self.assertRaisesRegex(ValueError, "wrong or ambiguous grant event"):
                check_intervals(changed, starts, 90, "clock", True)

    def test_a_single_nanosecond_and_wrong_clock_are_detected(self):
        for offset in (-1, 1):
            events, starts = self.trace()
            events[2] = (*events[2][:4], 111 + offset, *events[2][5:])
            with self.assertRaisesRegex(ValueError, "wrong start interval"):
                check_intervals(events, starts, 90, "clock", False)
        events[2] = (*events[2][:5], "other", None)
        with self.assertRaisesRegex(ValueError, "missing slot release"):
            check_intervals(events, starts, 90, "clock", False)


class ReleaseSchedule(unittest.TestCase):
    def test_local_target_matches_ak113(self):
        case = check.read(check.PROJECT / "spec/tests/SP-TEST-4RGGZ89DKSN0GGP07Q5R0KPTRX.json")
        self.assertEqual(auswertung.LOCAL_P99_TARGET_NS, 600_000_000)
        self.assertIn("p99 unter 600 ms", case["oracle"])

    def test_local_target_counts_each_linux_batch_without_rounding(self):
        target = auswertung.LOCAL_P99_TARGET_NS
        rows = [{"build": "linux", "p99_start_ns": target - 1}, {"build": "cargo", "p99_start_ns": target * 2}]
        self.assertTrue(auswertung.local_reference(rows)["met"])
        rows.extend({"build": "linux", "p99_start_ns": value} for value in (target, target + 1))
        self.assertEqual(
            auswertung.local_reference(rows),
            {"target_ns": target, "maximum_ns": target + 1, "runs": 3, "misses": 2, "met": False},
        )

    def test_release_enforces_both_targets_independently(self):
        for paired, ns in ((False, 1), (True, 599_999_999), (True, 600_000_000)):
            local = auswertung.local_reference([{"build": "linux", "p99_start_ns": ns}])
            result = {"local_reference_p99": local, "paired_targets": paired}
            with self.subTest(paired=paired, ns=ns):
                if not paired:
                    for release in (False, True):
                        with self.assertRaisesRegex(ValueError, "paired target"):
                            auswertung.require_targets(result, release=release)
                elif local["met"]:
                    auswertung.require_targets(result, release=True)
                else:
                    auswertung.require_targets(result, release=False)
                    with self.assertRaisesRegex(ValueError, "AK-113"):
                        auswertung.require_targets(result, release=True)

    def test_local_target_needs_valid_linux_samples(self):
        for rows in ([], [{"build": "cargo", "p99_start_ns": 10}], [{"build": "linux", "p99_start_ns": -1}]):
            with self.subTest(rows=rows), self.assertRaisesRegex(ValueError, "local p99"):
                auswertung.local_reference(rows)

    def test_loopback_ssh_uses_configured_bubblewrap_for_both_measurement_arms(self):
        with tempfile.TemporaryDirectory() as path:
            binary = Path(path) / "bwrap"
            binary.write_text("#!/bin/sh\necho --overlay-src\n")
            binary.chmod(0o700)
            env = {"SHARDPACER_RELEASE_BWRAP_DIR": path}
            self.assertEqual(produktlauf.loopback_path(env).split(":")[0], path)
            binary.write_text("#!/bin/sh\necho old\n")
            with self.assertRaisesRegex(ValueError, "overlay-src"):
                produktlauf.loopback_path(env)

    def test_loopback_config_rejects_non_paths_and_handles_missing_optional_tool(self):
        for value in ("relative", "/tmp/../other", "/opt/one:/tmp", "/opt/one\nPort 1000"):
            with self.assertRaisesRegex(ValueError, "Invalid Bubblewrap"):
                produktlauf.loopback_path({"SHARDPACER_RELEASE_BWRAP_DIR": value})
        with (
            patch("produktlauf.shutil.which", return_value="/usr/bin/bwrap"),
            patch("produktlauf.subprocess.check_output", return_value=b"--overlay-src"),
        ):
            self.assertEqual(
                produktlauf.loopback_path({"SHARDPACER_RELEASE_BWRAP_DIR": "/missing/optional"}),
                produktlauf.loopback_path({}),
            )

    def test_fixed_comparison_size_and_order(self):
        order = list(schedule(["monitor"]))
        self.assertEqual(order[:15], [("reference", i, ("ref", "ref")) for i in range(15)])
        self.assertEqual(len(order), 30)
        for i, (name, index, pair) in enumerate(order[15:]):
            self.assertEqual((name, index), ("monitor", i))
            self.assertEqual(pair, ("monitor", "ref") if i % 2 else ("ref", "monitor"))
        with tempfile.TemporaryDirectory() as root:
            run = Path(root)
            sample_files(run)
            self.assertEqual(len(execution.reports(run)["monitor"]), 67)
            (run / "vergleich-monitor/run-059.json").unlink()
            with self.assertRaisesRegex(ValueError, "Missing comparison samples"):
                execution.reports(run)

    def test_exact_samples_required_before_registration(self):
        with tempfile.TemporaryDirectory() as root:
            run = Path(root)
            sample_files(run)
            for name in ("lernen/run-003", "ssh/run-001", "vergleich-slow/run-059", "vergleich-cargo/limits"):
                with self.subTest(sample=name):
                    path = run / (name + ".json")
                    other = path.with_name("run-999.json")
                    path.rename(other)
                    with self.assertRaises(ValueError):
                        execution.reports(run)
                    other.rename(path)


def log(names):
    body = "".join(f"test {name} ... ok\n" for name in sorted(names))
    return (
        body + f"test result: ok. {len(names)} passed; 0 failed; 0 ignored; 0 measured; 1 filtered out;\n"
    ).encode()


class BuildGuidance(unittest.TestCase):
    def test_checked_in_guidance(self):
        profile_guidance(Path(__file__).resolve().parents[3])

    def test_incomplete_or_disconnected_guidance_is_rejected(self):
        source = Path(__file__).resolve().parents[3]
        spec = "specroad/generated/ShardPacer.md"
        guide = "tools/release/README.md"
        workflow = ".github/workflows/release.yml"
        mutations = {
            "README.md": [
                "cargo build --locked --workspace --release",
                "cargo build --locked --workspace --profile release-max",
                "The optional `release-max` profile is untested.",
                "Its runtime benefit is unknown.",
                f"]({guide})",
                f"]({spec})",
            ],
            spec: [
                "Dieses Profil ist zunächst ungetestet",
                "Ein Laufzeitgewinn am Produkt ist offen",
            ],
            guide: ["Das optionale Eigenbauprofil bleibt ungetestet."],
            workflow: ['"$WORKER" build'],
        }
        with tempfile.TemporaryDirectory() as name:
            root = Path(name)
            for relative in mutations:
                (root / relative).parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(source / relative, root / relative)
            profile_guidance(root)
            for relative, snippets in mutations.items():
                target = root / relative
                original = target.read_text()
                for snippet in snippets:
                    with self.subTest(path=relative, snippet=snippet):
                        self.assertIn(snippet, original)
                        target.write_text(original.replace(snippet, "missing"))
                        with self.assertRaises(ValueError):
                            profile_guidance(root)
                        target.write_text(original)
            with (root / workflow).open("a") as out:
                out.write("cargo build --profile release-max")
            with self.assertRaisesRegex(ValueError, "wrong release job"):
                profile_guidance(root)


class RunnerCleanup(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        home = Path(temp.name).resolve()
        self.scratch = home / ("v1-" + "0" * 32)
        self.scratch.mkdir()
        self.process = home / "cmdline"
        self.process.write_bytes(bytes(self.scratch / "linux/bin/shardpacer") + b"\0runner-writer\0")
        for mock in (
            patch.object(Path, "home", return_value=home),
            patch.object(Path, "glob", return_value=[self.process]),
            patch.object(sys, "argv", ["-c", str(self.scratch)]),
        ):
            mock.start()
            self.addCleanup(mock.stop)

    @staticmethod
    def run_cleanup():
        # This is the constant SSH script under test, with mocked process state and a private home.
        exec(standorte.CLEANUP, {})  # noqa: S102

    def test_idle_writer_exits_before_verified_removal(self):
        def finish(_):
            self.assertTrue(self.scratch.is_dir())
            self.process.unlink()

        with patch("time.sleep", side_effect=finish) as wait:
            self.run_cleanup()
        wait.assert_called_once()
        self.assertFalse(self.scratch.exists())

    def test_busy_or_unexpected_state_preserves_the_directory(self):
        with (
            patch("time.monotonic", side_effect=(0, 40)),
            self.assertRaisesRegex(SystemExit, "writer still running"),
        ):
            self.run_cleanup()
        self.process.write_bytes(bytes(self.scratch / "linux/bin/shardpacer"))
        with self.assertRaisesRegex(SystemExit, "measurement still running"):
            self.run_cleanup()
        self.assertTrue(self.scratch.exists())

    def test_unknown_files_appearing_during_wait_are_preserved(self):
        new = self.scratch / "unrelated"
        with (
            patch("time.sleep", side_effect=lambda _: new.touch()),
            self.assertRaisesRegex(SystemExit, "unknown content"),
        ):
            self.run_cleanup()
        self.assertTrue(new.is_file())


class AcceptanceRegister(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        records, rows = check.load()
        cls.cases = check.assignment(records, rows, finished=False)
        cls.plan = execution.registration(cls.cases)

    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve()
        self.run = self.root / ("v1-" + "0" * 32)
        self.run.mkdir()
        (self.root / "kandidat").mkdir()
        (self.root / "kandidat/byte").write_bytes(b"fixture")
        self.manifest = {
            "commit": "0" * 40,
            "configuration": "0" * 64,
            "inputs": {"byte": pkg.digest(b"fixture")},
        }
        for group in execution.PROGRAMS:
            (self.run / f"{group}.log").write_bytes(log(execution.names_in(self.plan, group)))
        subset = {name: self.plan[name] for name in execution.MATRIX}
        (self.run / "minimum.log").write_bytes(log(execution.names_in(subset, "runners")))
        sample_files(self.run)
        self.extra = execution.reports(self.run)
        for paths in self.extra.values():
            for path in paths:
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text("test data only")

    def record(self):
        return execution.record(self.root, self.run, self.manifest, self.cases, self.plan, self.extra)

    def validate(self):
        return execution.validate(self.root, self.manifest, self.cases)

    def test_exact_names_counts_and_visible_failures(self):
        names = {"one", "two"}
        execution.verify_cargo(log(names), names)
        for data in (
            log([]),
            log(["one", "one"]),
            log(["one", "other"]),
            log(names).replace(b"0 ignored", b"1 ignored"),
            log(names).replace(b"one ... ok", b"one ... FAILED"),
        ):
            with self.assertRaises(ValueError):
                execution.verify_cargo(data, names)

    def test_register_needs_a_product_path_and_all_release_checks(self):
        self.assertEqual(len(self.plan), 217)
        with self.assertRaisesRegex(ValueError, "Incomplete"):
            execution.registration({k: v for k, v in self.cases.items() if k != "AK-116"})
        with (
            patch.object(
                check,
                "read",
                return_value={**self.plan, "AK-01": {"lib": ["some_test"]}},
            ),
            self.assertRaisesRegex(ValueError, "installed product"),
        ):
            execution.registration(self.cases)

    def test_all_adapter_cases_require_an_installed_runner_check(self):
        for number in (*range(100, 108), *range(157, 218)):
            case = f"AK-{number}"
            # Keep independent transfer checks intact for AK-103 and AK-104.
            reduced = dict(self.plan[case], controller=["control_only"])
            del reduced["runners"]
            missing = {**self.plan, case: reduced}
            with (
                self.subTest(case=case),
                patch.object(check, "read", return_value=missing),
                self.assertRaisesRegex(ValueError, "Missing adapter checks"),
            ):
                execution.registration(self.cases)

    def test_recovery_receipts_require_the_registered_scenarios(self):
        required = {
            "runner::calibration::abandoned_calibration_grant_keeps_host_exclusive_until_four_slots_are_restored": (
                "AK-09",
                "AK-97",
            ),
            "recovery::handoff::abandoned_end_copy_cannot_start_or_revoke_a_new_occupancy": (
                "AK-66",
            ),
            "runner::bundles::lost_individual_ack_during_an_automatic_bundle_replays_once_and_preserves_a_new_occupancy": (
                "AK-92",
                "AK-110",
            ),
            "recovery::handoff::abandoned_group_withdraws_all_members_before_reentrant_cleanup_and_drain": (
                "AK-95",
                "AK-120",
            ),
            "scheduler::planning::abandoned_admission_is_revoked_before_one_replacement_on_another_host": (
                "AK-120",
            ),
        }
        names = execution.names_in(self.plan, "runners")
        for name, cases in required.items():
            with self.subTest(scenario=name):
                for case in cases:
                    self.assertIn(name, self.plan[case]["runners"])
                # Keep the total and the passing summary intact while replacing one result.
                substituted = (names - {name}) | {"unrelated_passing_test"}
                (self.run / "runners.log").write_bytes(log(substituted))
                with self.assertRaisesRegex(ValueError, "Rust test names differ"):
                    self.record()
                self.assertFalse((self.run / "laeufe").exists())

    def test_unavailable_check_cannot_generate_success(self):
        self.extra.pop("ssh")
        with self.assertRaisesRegex(ValueError, "Missing mandatory"):
            self.record()
        self.assertFalse((self.root / "laeufe").exists())

    def test_partial_group_cannot_generate_success(self):
        self.extra["learning"].remove(self.run / "lernen/run-003.json")
        with self.assertRaisesRegex(ValueError, "Missing mandatory"):
            self.record()
        self.assertFalse((self.root / "laeufe").exists())

    def test_minimum_pytest_evidence_is_required_for_order_parameters_and_diagnostics(self):
        rows = self.record()
        for case in ("AK-189", "AK-203", *(f"AK-{n}" for n in range(208, 218))):
            with self.subTest(case=case):
                path = self.root / "laeufe" / (case + ".log")
                original = path.read_bytes()
                proof = check.read(path)
                self.assertEqual(proof["selection"]["runners"], self.plan[case]["runners"])
                del proof["checks"]["minimum"]
                path.write_bytes(pkg.encode(proof))
                path.with_suffix(".json").write_bytes(
                    pkg.encode(dict(rows[case], sha256=pkg.digest(path.read_bytes())))
                )
                with self.assertRaisesRegex(ValueError, "Wrong tests for " + case):
                    self.validate()
                path.write_bytes(original)
                path.with_suffix(".json").write_bytes(pkg.encode(rows[case]))
        self.assertEqual(rows, self.validate())

    def test_resumed_diagnostics_use_the_original_candidate_and_exact_failed_selection(self):
        rows = self.record()
        case = "AK-217"
        path = self.root / "laeufe" / (case + ".log")
        original = path.read_bytes()
        checks = check.read(path)["checks"]
        profile = "runner::profiles::rerun_failed_identifies_a_changed_pytest_profile_without_creating_a_batch"
        self.assertIn(profile, self.plan[case]["runners"])
        for suite in ("runners", "minimum"):
            self.assertIn(f"test {profile} ... ok", checks[suite])
        # Each substitution still carries a matching receipt hash and successful test counts.
        for key, wrong in (
            ("candidate", dict(self.manifest, commit="9" * 40)),
            ("selection", self.plan["AK-216"]),
            ("step", self.cases["AK-216"]["step"]),
        ):
            with self.subTest(field=key):
                altered = dict(json.loads(original), **{key: wrong})
                path.write_bytes(pkg.encode(altered))
                path.with_suffix(".json").write_bytes(
                    pkg.encode(dict(rows[case], sha256=pkg.digest(path.read_bytes())))
                )
                with self.assertRaisesRegex(ValueError, "Unbound product report AK-217"):
                    self.validate()
        path.write_bytes(original)
        path.with_suffix(".json").write_bytes(pkg.encode(rows[case]))
        self.assertEqual(self.validate(), rows)

    def test_resume_rejects_rehashed_report_with_missing_raw_sample(self):
        rows = self.record()
        case = next(k for k, row in self.plan.items() if "learning" in row.get("extra", ()))
        path = self.root / "laeufe" / (case + ".log")
        proof = check.read(path)
        del proof["logs"]["learning"]["lernen/run-003.json"]
        path.write_bytes(pkg.encode(proof))
        path.with_suffix(".json").write_bytes(
            pkg.encode(dict(rows[case], sha256=pkg.digest(path.read_bytes())))
        )
        with self.assertRaisesRegex(ValueError, "Missing learning log"):
            self.validate()

    def test_registration_is_repeatable_and_bound_to_each_original(self):
        rows = self.record()
        self.assertEqual(len(rows), 217)
        self.assertEqual(len({r["run_id"] for r in rows.values()}), 217)
        self.assertEqual(rows, self.validate())
        self.extra["protocol"][0].write_text("different bytes")
        with self.assertRaisesRegex(ValueError, "Changed raw log"):
            self.validate()
        self.extra["protocol"][0].write_text("test data only")
        (self.root / "kandidat/byte").write_bytes(b"changed")
        with self.assertRaisesRegex(ValueError, "Changed input"):
            self.validate()

    def test_duplicate_run_linked_receipt_and_synthetic_run_are_rejected(self):
        rows = self.record()
        path = self.root / "laeufe/AK-46.json"
        copy = self.root / "moved"
        path.rename(copy)
        path.symlink_to(copy)
        with self.assertRaisesRegex(ValueError, "Missing proof"):
            self.validate()
        path.unlink()
        for identity in (rows["AK-47"]["run_id"], "isolated:AK-46"):
            path.write_bytes(pkg.encode(dict(rows["AK-46"], run_id=identity)))
            with self.assertRaises(ValueError):
                self.validate()

    def test_missing_approval_stops_before_github_and_identifies_the_unapproved_record(
        self,
    ):
        for unapproved in ("req", "cap", "test", check.RELEASE):
            with self.subTest(unapproved=unapproved):
                records = {
                    i: {
                        "display_id": i,
                        "implementation_status": "implemented",
                        "maturity": "draft" if i == unapproved else "approved",
                    }
                    for i in ("req", "cap", "test", check.RELEASE)
                }
                del records["cap"]["display_id"]
                cases = {"AK-01": {"test": "test", "subjects": ["req", "cap"]}}
                with (
                    patch.object(uebergabe, "verify_series", return_value="a" * 40),
                    patch.object(check, "load", return_value=(records, [])),
                    patch.object(check, "assignment", return_value=cases),
                    patch.object(uebergabe.github, "verify_release_repository") as remote,
                    patch.object(uebergabe, "ensure_tag") as tag,
                    self.assertRaisesRegex(ValueError, "1 formale SpecRoad"),
                ):
                    uebergabe.handoff(self.root, "trial", lambda *_: None)
                remote.assert_not_called()
                tag.assert_not_called()
                report = check.read(self.root / "freigabestand.json")
                self.assertEqual(report["missing_approvals"], [unapproved])
                self.assertEqual(report["missing_implementations"], [])

    def test_operational_failure_closes_live_status(self):
        with (
            patch.object(uebergabe, "handoff", side_effect=ValueError("test rejection")),
            self.assertRaisesRegex(ValueError, "test rejection"),
        ):
            uebergabe.main(self.root, "test")
        self.assertIn("Release angehalten", (self.root / "Status.md").read_text())

    def test_invalid_remote_target_or_reused_alias_is_not_a_runner(self):
        self.assertEqual(len(standorte.endpoints("one two three")), 3)
        for bad in ("one two", "one one two", "-v two three", "one two/three four"):
            with self.assertRaises(ValueError):
                standorte.endpoints(bad)


class NativeComparison(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        source = Path("src")
        self.store = self.root / source / "storage/mod.rs"
        self.delivery = self.root / source / "storage/delivery.rs"
        self.delivery.parent.mkdir(parents=True)
        for file in (self.store, self.delivery):
            shutil.copyfile(pkg.ROOT / file.relative_to(self.root), file)

    def test_native_control_retains_delivery_sql_order_and_group_commit_boundaries(
        self,
    ):
        original = self.delivery.read_text()
        vergleich.native_build(self.root)
        native = self.delivery.read_text()
        sql = r'"(?:SELECT|INSERT|DELETE|UPDATE) [^"]+"'
        self.assertEqual(re.findall(sql, original), re.findall(sql, native))
        self.assertIn("native::binding(tx, FIND_BINDING, a)", native)
        self.assertIn("native::execute(tx, INSERT_ARTIFACT_REF,", native)
        self.assertIn("native::execute(tx, INSERT_TIMING, params![a, runtime, evidence])", native)
        self.assertIn("let update = STAMP_RESULT;", native)
        self.assertEqual(native.count("native::binding("), 1)
        self.assertEqual(native.count("native::execute("), 8)
        self.assertNotIn(".prepare_cached", native)
        boundaries = (
            r"(?:db\.transaction|tx\.savepoint|guard\.finish|guard\.commit|tx\.commit|stamps\.commit)\(\)"
        )
        self.assertEqual(re.findall(boundaries, original), re.findall(boundaries, native))
        self.assertEqual(self.store.read_text().count("native::Scope"), 1)
        self.assertTrue(self.delivery.with_name("native.rs").is_file())

    def test_unknown_timing_statement_cannot_silently_leave_a_mixed_sql_control(self):
        original = self.store.read_bytes()
        modified = self.delivery.read_text().replace("prepare_cached(INSERT_TIMING)", "prepare_cached(OTHER)")
        self.delivery.write_text(modified)
        with self.assertRaisesRegex(ValueError, "delivery SQL changed"):
            vergleich.native_build(self.root)
        self.assertEqual(self.store.read_bytes(), original)
        self.assertEqual(self.delivery.read_text(), modified)
        self.assertFalse(self.delivery.with_name("native.rs").exists())

    def test_unrecognized_delivery_prevents_a_partial_control(self):
        original = self.store.read_bytes()
        modified = self.delivery.read_text().replace("tx.savepoint()?", "tx.other_savepoint()?")
        self.delivery.write_text(modified)
        with self.assertRaisesRegex(ValueError, "transaction boundary changed"):
            vergleich.native_build(self.root)
        self.assertEqual(self.store.read_bytes(), original)
        self.assertEqual(self.delivery.read_text(), modified)
        self.assertFalse(self.delivery.with_name("native.rs").exists())


class ProtocolComparison(unittest.TestCase):
    def pairs(self):
        metric = {
            "receipts": [[str(i)] for i in range(24)],
            "grant_ns": list(range(1, 25)),
            "batch_ns": 100,
            "received": {"nanos": 50},
            "last_required_ack_ns": 150,
            "p50_ns": 12.5,
            "p95_ns": 23,
            "p99_ns": 24,
            "artifact": pkg.digest(b"B" * 1024**2),
        }
        order = ["rr"] * 12 + ["cr", "rc"] * 6
        return [
            {
                "phase": "reference" if i < 12 else "comparison",
                "pair": i % 12,
                "runs": [
                    {
                        "build": "candidate" if v == "c" else "reference",
                        "measurement": dict(metric, batch=f"{i}-{j}"),
                    }
                    for j, v in enumerate(letters)
                ],
            }
            for i, letters in enumerate(order)
        ]

    def test_order_and_receipt_integrity(self):
        pairs = self.pairs()
        self.assertTrue(
            all(v["passed"] for v in protokoll.verify(pairs, {"batch_ns": 0, "p99_ns": 0}).values())
        )
        pairs[-1]["runs"].reverse()
        with self.assertRaisesRegex(ValueError, "order"):
            protokoll.verify(pairs, {"batch_ns": 0, "p99_ns": 0})
        pairs = self.pairs()
        pairs[8]["runs"][0]["measurement"]["artifact"] = "wrong"
        with self.assertRaisesRegex(ValueError, "payload"):
            protokoll.verify(pairs, {"batch_ns": 0, "p99_ns": 0})

    def test_one_slow_metric_cannot_be_offset_by_the_other(self):
        pairs = self.pairs()
        for pair in pairs[12:]:
            m = next(r["measurement"] for r in pair["runs"] if r["build"] == "candidate")
            m.update(
                batch_ns=80,
                last_required_ack_ns=130,
                p99_ns=27,
                grant_ns=list(range(1, 24)) + [27],
            )
        result = protokoll.verify(pairs, {"batch_ns": 0, "p99_ns": 0})
        self.assertTrue(result["batch_ns"]["passed"])
        self.assertFalse(result["p99_ns"]["passed"])
