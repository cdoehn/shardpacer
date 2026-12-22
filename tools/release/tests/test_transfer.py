"""Negative controls for the additional package acceptance cases."""

import json
import sys
import tempfile
import unittest
from copy import deepcopy
from pathlib import Path
from unittest.mock import patch

TOOLS = Path(__file__).resolve().parents[2]
sys.path[:0] = [str(TOOLS / "release"), str(TOOLS / "measurements")]
import abnahme
import paket
import pruefstand
from release_transfer import FULL, PART, check_parts


class TransferChecks(unittest.TestCase):
    def test_interruption_trace_requires_exact_replays_in_both_directions(self):
        requests = []
        for direction in ("input", "output"):
            requests.extend(
                f"1 {direction} {offset} {size}"
                for offset, size in [
                    (0, PART),
                    (PART, PART),
                    (PART, PART),
                    (2 * PART, 17),
                ]
            )
            requests.append(f"1 cut {direction}")
        requests.append("1 cut ack")
        check_parts(requests, 2 * PART + 17, 2 * PART)
        for i in range(len(requests)):
            with self.subTest(i=i), self.assertRaises(AssertionError):
                check_parts(requests[:i] + requests[i + 1 :], 2 * PART + 17, 2 * PART)

    def test_five_gib_and_exact_resume_traffic_are_mandatory(self):
        with tempfile.TemporaryDirectory() as path:
            run = Path(path)
            program = run / paket.BINARY
            hashes = {}
            for name in (paket.BINARY, paket.PLUGIN):
                file = run / name
                file.parent.mkdir(parents=True, exist_ok=True)
                file.write_bytes(name.encode())
                hashes[name] = paket.digest(file.read_bytes())
            row = {
                "mode": "resume",
                "attempt": "a",
                "batch": "b",
                "bytes_sent": FULL + PART,
                "bytes_received": FULL + PART + len("a diagnostic"),
                "controller_cpu_us": 1,
                "runner_cpu_us": 1,
                "server_seconds": 1,
                "peak_bytes": 131072,
                "final_sha256": "a" * 64,
            }
            data = {
                "metrics": [row],
                "host": "runner",
                "length": FULL,
                "cut": 258 * PART,
                "files": hashes,
            }

            def verify(sample):
                (run / "script_resume.json").write_text(json.dumps(sample))
                pruefstand.check_transfer(run, program, "script_resume", "runner")

            verify(data)
            for change in (
                {"length": 49 * 1024**2 + 17},
                {"cut": 2**32},
                {"metrics": [{**row, "bytes_sent": FULL}]},
                {"metrics": [{**row, "runner_cpu_us": 0}]},
                {"files": {**hashes, paket.BINARY: "b" * 64}},
            ):
                with self.subTest(change=change), self.assertRaises(ValueError):
                    verify({**data, **change})

    def test_both_transfer_checks_belong_to_their_own_case(self):
        plan = deepcopy(pruefstand.registration(dict.fromkeys(abnahme.CASES)))
        a, b = plan["AK-103"], plan["AK-104"]
        a["extra"], b["extra"] = b["extra"], a["extra"]
        with (
            patch.object(abnahme, "read", return_value=plan),
            self.assertRaisesRegex(ValueError, "AK-103"),
        ):
            pruefstand.registration(dict.fromkeys(abnahme.CASES))

    def test_test_paths_do_not_replace_the_installed_shardpacer(self):
        with tempfile.TemporaryDirectory() as path:
            root = Path(path)
            values = {
                "SHARDPACER_TEST_BINARY": "some-other-binary",
                "SHARDPACER_TEST_CTEST": "/local/ctest",
                "SHARDPACER_TEST_JDK": "/local/jdk",
                "SHARDPACER_TEST_FLUTTER": "/local/flutter",
                "SHARDPACER_TEST_PYTEST_MIN": "/min/python",
                "SHARDPACER_TEST_PYTEST_REF": "/ref/python",
            }
            with (
                patch.dict(pruefstand.os.environ, values),
                patch.object(
                    pruefstand.subprocess,
                    "check_output",
                    side_effect=["pytest 9.0.0", "pytest 9.2.0"],
                ),
            ):
                env = pruefstand.environment(root)
            self.assertEqual(
                env["SHARDPACER_TEST_BINARY"], str(root / "kandidat" / paket.BINARY)
            )
            for key, value in values.items():
                if key != "SHARDPACER_TEST_BINARY":
                    self.assertEqual(env[key], value)
