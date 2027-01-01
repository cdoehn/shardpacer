import json
import os
import socket
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock
from uuid import uuid4

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "development"))
import entwicklungsschleife as dev

WORKER = """
import json, os, sys, time
from pathlib import Path
folder = Path(sys.argv[1])
case = json.loads((folder / "serie.json").read_text())["outcome"]
outcome = {"lauf": os.environ["SHARDPACER_LOOP_RUN"], "ausgang": case, "grund": "Prüfbefund"}
if case == "fremd":
    outcome["lauf"] = "anderer Lauf"
if case == "gruen":
    (folder / "serienabschluss.json").write_text("{}")
if case != "abgestuerzt":
    (folder / "pruefausgang.json").write_text(json.dumps(outcome))
(folder / "worker-ende").write_text(str(time.monotonic()))
sys.exit(0 if case == "gruen" else 1)
"""

CODEX = """
import json, os, sys, time
from pathlib import Path
if sys.argv[1:] == ["app-server", "daemon", "version"]:
    print(json.dumps({"status":"running", "socketPath":os.environ["TEST_SOCKET"]}))
    sys.exit(0)
with Path(os.environ["CALLS"]).open("a") as out:
    print(json.dumps([sys.argv[1:], str(Path.cwd()), time.monotonic()]), file=out)
if os.environ.get("TEST_BUSY"):
    print("Error: remote thread already has an active turn", file=sys.stderr)
    if os.environ.get("TEST_ACCEPTED"):
        print(json.dumps({"type":"thread.started", "thread_id":sys.argv[-2]}))
        print(json.dumps({"type":"turn.started"}))
    sys.exit(1)
if os.environ.get("TEST_CODEX_EXIT"):
    sys.exit(int(os.environ["TEST_CODEX_EXIT"]))
if os.environ.get("TEST_MISSING_ACK"):
    sys.exit(0)
thread = os.environ.get("TEST_WRONG_THREAD", sys.argv[-2])
print(json.dumps({"type":"thread.started", "thread_id":thread}), flush=True)
print(json.dumps({"type":"turn.started"}), flush=True)
if next_folder := os.environ.get("NEXT_SERIES"):
    sys.path.insert(0, os.environ["DEV_TOOLS"])
    from entwicklungsschleife import Loop
    loop=Loop(Path.cwd())
    until=time.monotonic()+3
    while loop.state()["phase"] != "Entwicklung" and time.monotonic()<until:
        time.sleep(.005)
    loop.claim(Path(next_folder))
print(json.dumps({"type":"turn.completed"}), flush=True)
"""


class LoopTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.repo = self.root / "repo"
        subprocess.run(["git", "init", "--quiet", str(self.repo)], check=True)
        self.loop = dev.Loop(self.repo)
        self.thread = str(uuid4())
        self.calls = self.root / "calls"
        self.calls.touch()
        codex = self.root / "codex"
        codex.write_text("#!" + sys.executable + "\n" + CODEX)
        codex.chmod(0o700)
        (self.root / "pruefworker.py").write_text(WORKER)
        self.socket = self.root / "owner.sock"
        listener = socket.socket(socket.AF_UNIX)
        self.addCleanup(listener.close)
        listener.bind(str(self.socket))
        env = mock.patch.dict(os.environ, {"CODEX_THREAD_ID": self.thread, "TEST_SOCKET": str(self.socket),
                              "PATH": str(self.root) + os.pathsep + os.environ["PATH"],
                              "CALLS": str(self.calls), "DEV_TOOLS": str(Path(dev.__file__).parent)})
        env.start()
        self.addCleanup(env.stop)
        self.loop.start()

    def folder(self, name, outcome):
        folder = self.root / name
        folder.mkdir()
        (folder / "serie.json").write_text(json.dumps({"outcome": outcome, "steps": [{"step": "15.W"}]}))
        return folder

    def test_release_required_only_at_series_end_after_140_13c(self):
        folder = self.folder("produkt", "gruen")
        token = self.loop.claim(folder)
        self.assertFalse(self.loop.release_v1(folder, token))
        for old in ("120-13.C", "130-13.C", "140-13.C"):
            dev.save(folder / "serie.json", {"steps": [{"step": old, "strict_reasons": ["release"]}]})
            with self.subTest(step=old), mock.patch.object(dev.subprocess, "run") as run:
                self.assertFalse(self.loop.release_v1(folder, token))
                run.assert_not_called()
        step = {"step": "151.C", "strict_reasons": ["release"]}
        for steps in [[{"step": "151.C"}], [step, {"step": "16.W"}]]:
            dev.save(folder / "serie.json", {"steps": steps})
            with self.assertRaises(RuntimeError):
                self.loop.release_v1(folder, token)
        dev.save(folder / "serie.json", {"steps": [step]})
        with mock.patch.object(dev.shutil, "which", return_value=sys.executable), \
                mock.patch.object(dev.subprocess, "run", return_value=mock.Mock(returncode=0)) as run:
            with self.assertRaisesRegex(RuntimeError, "unbestätigt"):
                self.loop.release_v1(folder, token)
            (folder / "release").mkdir()
            dev.save(folder / "serienabschluss.json", {"commit": "a" * 40})
            dev.save(folder / "release/veroeffentlicht.json", {"tag": "v1.5.1", "commit": "a" * 40, "acceptance_passed": 217})
            self.assertTrue(self.loop.release_v1(folder, token))
            self.assertEqual(run.call_args.args[0][-2:], [str(folder), token])
            self.loop.stop("manuell")
            self.assertFalse(self.loop.release_v1(folder, token))
            self.assertEqual(run.call_count, 2)

    def test_only_a_matching_receipt_resumes_post_release_work(self):
        folder = self.folder("abschluss", "gruen")
        token = self.loop.claim(folder)
        dev.save(folder / "serie.json", {"steps": [{"step": "151.C", "strict_reasons":["release"]}]})
        dev.save(folder / "pruefausgang.json", {"lauf": token, "ausgang": "gruen"})
        dev.save(folder / "serienabschluss.json", {"commit": "a" * 40})
        (folder / "release").mkdir()
        path = folder / "release/veroeffentlicht.json"
        valid = {"tag": "v1.5.1", "commit": "a" * 40, "acceptance_passed": 217}
        with (mock.patch.object(dev.shutil, "which", return_value=sys.executable),
              mock.patch.object(dev.subprocess, "run", return_value=mock.Mock(returncode=0)),
              mock.patch.object(self.loop, "resume") as resume, mock.patch.object(dev.time, "sleep") as sleep):
            for wrong in (
                {"tag": "v1.0.6"}, {"tag": "v1.2.0"}, {"tag": "v1.2.1"},
                {"tag": "v1.3.0"}, {"tag": "v1.4.0"}, {"tag": "v1.5.0"}, {"commit": "b" * 40}, {"acceptance_passed": 172},
                {"acceptance_passed": 173}, {"acceptance_passed": 187},
                {"acceptance_passed": 188}, {"acceptance_passed": 206},
                {"acceptance_passed": 207}, {"acceptance_passed": 216},
            ):
                dev.save(path, {**valid, **wrong})
                with self.assertRaisesRegex(RuntimeError, "geprüften Commit"):
                    self.loop.after_worker(folder,token,0)
            dev.save(path,valid)
            self.loop.after_worker(folder,token,0)
            self.assertTrue(self.loop.state()["aktiv"])
            self.assertEqual(self.loop.state()["phase"], "Wartezeit")
            sleep.assert_called_once()
            self.assertAlmostEqual(sleep.call_args.args[0], dev.WAIT_SECONDS, delta=2)
            resume.assert_called_once_with(folder, token)

    def test_failed_release_returns_to_development_without_retrying_publication(self):
        folder = self.folder("diagnose", "gruen")
        token = self.loop.claim(folder)
        dev.save(folder / "pruefausgang.json", {"lauf": token, "ausgang": "gruen"})
        dev.save(folder / "serienabschluss.json", {"commit": "a" * 40})
        with (
            mock.patch.object(self.loop, "release_v1",
                              side_effect=dev.ReleaseCheckFailed("Diagnose erforderlich")) as release,
            mock.patch.object(self.loop, "resume") as resume,
            mock.patch.object(dev.time, "sleep"),
        ):
            self.loop.after_worker(folder, token, 0)
            self.assertEqual(self.loop.state()["meldung"], "Diagnose erforderlich")
            release.assert_called_once_with(folder, token)
            resume.assert_called_once_with(folder, token)

    def test_exact_thread_once_after_worker_exit_for_success_and_repair(self):
        first = self.folder("erste", "gruen")
        second = self.folder("zweite", "korrigieren")
        with mock.patch.object(dev, "WAIT_SECONDS", 0.08), mock.patch.object(dev, "__file__", str(self.root / "loop.py")):
            with mock.patch.dict(os.environ, {"NEXT_SERIES": str(second)}):
                self.assertEqual(self.loop.run(first), 0)
            token = dev.read(second / "fortsetzung.json")["lauf"]
            proc = subprocess.run([sys.executable, str(self.root / "pruefworker.py"), str(second)],
                                  env={**os.environ, "SHARDPACER_LOOP_RUN": token}, check=False)
            self.loop.after_worker(second, token, proc.returncode)
            self.loop.after_worker(second, token, proc.returncode)
        calls = [json.loads(row) for row in self.calls.read_text().splitlines()]
        self.assertEqual(len(calls), 2)
        for folder, (args, cwd, started) in zip([first, second], calls, strict=True):
            self.assertEqual(args, ["exec", "--remote", "unix://" + str(self.socket), "--json", "resume", self.thread, "setze fort."])
            self.assertEqual(cwd, str(self.repo))
            self.assertEqual(dev.read(folder / "fortsetzung.json")["phase"], "angenommen")
            self.assertGreaterEqual(started - float((folder / "worker-ende").read_text()), 0.08)
        self.assertFalse(self.loop.state()["aktiv"])
        self.assertEqual(dev.WAIT_SECONDS, 120)

    def test_stop_during_wait_invalidates_old_callback_even_after_new_consent(self):
        folder = self.folder("stopp", "gruen")
        def stop_and_restart(_seconds):
            self.loop.stop("Manuell")
            self.loop.start()
        with mock.patch.object(dev.time, "sleep", side_effect=stop_and_restart), mock.patch.object(dev, "__file__", str(self.root / "loop.py")):
            self.loop.run(folder)
        self.assertEqual(self.calls.read_text(), "")
        self.assertTrue(self.loop.state()["aktiv"])
        with self.assertRaises(RuntimeError):
            self.loop.claim(folder)

    def test_critical_stale_and_missing_worker_proof_halt_without_a_call(self):
        for case in ("angehalten", "fremd", "abgestuerzt"):
            with self.subTest(case=case):
                self.loop.start()
                with (mock.patch.object(dev, "__file__", str(self.root / "loop.py")),
                      self.assertRaises((RuntimeError, FileNotFoundError))):
                    self.loop.run(self.folder(case, case))
                self.assertFalse(self.loop.state()["aktiv"])
        self.assertEqual(self.calls.read_text(), "")

    def test_busy_thread_keeps_one_reservation_until_free_or_stopped(self):
        for stop in (False, True):
            with self.subTest(stop=stop):
                self.loop.start()
                self.calls.write_text("")
                folder = self.folder("busy-" + str(stop), "gruen")

                def wait(seconds, folder=folder, stop=stop):
                    if seconds != dev.BUSY_SECONDS:
                        return
                    self.assertEqual(self.loop.state()["phase"], "Wartezeit")
                    if dev.read(folder / "fortsetzung.json")["belegt"] == 2:
                        if stop:
                            self.loop.stop("Manuell")
                        os.environ.pop("TEST_BUSY")

                with (mock.patch.object(dev, "WAIT_SECONDS", 0),
                      mock.patch.object(dev, "__file__", str(self.root / "loop.py")),
                      mock.patch.dict(os.environ, {"TEST_BUSY": "1"}),
                      mock.patch.object(dev.time, "sleep", side_effect=wait)):
                    self.loop.run(folder)
                self.assertEqual(len(self.calls.read_text().splitlines()), 2 if stop else 3)
                receipt = dev.read(folder / "fortsetzung.json")
                self.assertEqual(receipt["phase"], "reserviert" if stop else "angenommen")
                self.assertEqual(receipt["belegt"], 2)

    def test_busy_message_cannot_override_a_started_turn_or_a_later_unrelated_error(self):
        for accepted in (False, True):
            self.loop.start()
            self.calls.write_text("")
            folder = self.folder("late-" + str(accepted), "gruen")
            (folder / "fortsetzung.log").write_text("Error: remote thread already has an active turn\n")
            flags = {"TEST_BUSY": "1", "TEST_ACCEPTED": "1"} if accepted else {"TEST_CODEX_EXIT": "1"}
            with (mock.patch.object(dev, "WAIT_SECONDS", 0),
                  mock.patch.object(dev, "__file__", str(self.root / "loop.py")),
                  mock.patch.dict(os.environ, flags),
                  self.assertRaisesRegex(RuntimeError, "Exitcode 1")):
                self.loop.run(folder)
            self.assertEqual(len(self.calls.read_text().splitlines()), 1)
            self.assertFalse(self.loop.state()["aktiv"])

    def test_failed_codex_dispatch_halts_and_prevents_reuse(self):
        folder = self.folder("codex-fehler", "gruen")
        with (mock.patch.object(dev, "WAIT_SECONDS", 0),
              mock.patch.object(dev, "__file__", str(self.root / "loop.py")),
              mock.patch.dict(os.environ, {"TEST_CODEX_EXIT": "17"}),
              self.assertRaisesRegex(RuntimeError, "Exitcode 17")):
            self.loop.run(folder)
        self.assertFalse(self.loop.state()["aktiv"])
        self.assertEqual(len(self.calls.read_text().splitlines()), 1)
        self.loop.start()
        with self.assertRaises(RuntimeError):
            self.loop.claim(folder)

    def test_missing_ack_and_another_thread_keep_the_dispatch_blocked(self):
        for flag, value in (("TEST_MISSING_ACK", "1"), ("TEST_WRONG_THREAD", str(uuid4()))):
            with self.subTest(flag=flag):
                self.loop.start()
                folder = self.folder(flag, "gruen")
                with (mock.patch.object(dev, "WAIT_SECONDS", 0),
                      mock.patch.object(dev, "__file__", str(self.root / "loop.py")),
                      mock.patch.dict(os.environ, {flag: value}), self.assertRaises(RuntimeError)):
                    self.loop.run(folder)
                self.assertFalse(self.loop.state()["aktiv"])
                self.assertEqual(dev.read(folder / "fortsetzung.json")["phase"], "angefordert")
        self.assertEqual(len(self.calls.read_text().splitlines()), 2)

    def test_parallel_claim_and_changed_thread_are_rejected(self):
        first = self.folder("lauf", "gruen")
        second = self.folder("parallel", "gruen")
        self.loop.claim(first)
        with self.assertRaises(RuntimeError):
            self.loop.claim(second)
        with mock.patch.dict(os.environ, {"CODEX_THREAD_ID": str(uuid4())}), self.assertRaises(RuntimeError):
            self.loop.start()
        self.assertFalse((second / "fortsetzung.json").exists())
        self.assertEqual(self.loop.state()["serie"], str(first))
