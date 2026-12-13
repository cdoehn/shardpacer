import json
import os
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path
from unittest import mock
from uuid import uuid4

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import entwicklungsschleife as dev


WORKER = """
import json, os, sys, time
from pathlib import Path
folder = Path(sys.argv[1])
case = json.loads((folder / "serie.json").read_text())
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
with Path(os.environ["CALLS"]).open("a") as out:
    print(json.dumps([sys.argv[1:], str(Path.cwd()), time.monotonic()]), file=out)
if next_folder := os.environ.get("NEXT_SERIES"):
    sys.path.insert(0, os.environ["DEV_TOOLS"])
    from entwicklungsschleife import Loop
    Loop(Path.cwd()).claim(Path(next_folder))
sys.exit(int(os.environ.get("TEST_CODEX_EXIT", "0")))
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
        env = mock.patch.dict(os.environ, {"CODEX_THREAD_ID": self.thread,
                              "PATH": str(self.root) + os.pathsep + os.environ["PATH"],
                              "CALLS": str(self.calls), "DEV_TOOLS": str(Path(dev.__file__).parent)})
        env.start()
        self.addCleanup(env.stop)
        self.loop.start("workspace-write")

    def folder(self, name, outcome):
        folder = self.root / name
        folder.mkdir()
        (folder / "serie.json").write_text(json.dumps(outcome))
        return folder

    def test_exact_thread_once_after_worker_exit_for_success_and_repair(self):
        first = self.folder("erste", "gruen")
        second = self.folder("zweite", "korrigieren")
        with mock.patch.object(dev, "WAIT_SECONDS", 0.08), mock.patch.object(dev, "__file__", str(self.root / "loop.py")):
            with mock.patch.dict(os.environ, {"NEXT_SERIES": str(second)}):
                self.assertEqual(self.loop.run(first), 0)
            token = dev.read(second / "fortsetzung.json")["lauf"]
            proc = subprocess.run([sys.executable, str(self.root / "pruefworker.py"), str(second)],
                                  env={**os.environ, "SHARDPACER_LOOP_RUN": token})
            self.loop.after_worker(second, token, proc.returncode)
            self.loop.after_worker(second, token, proc.returncode)
        calls = [json.loads(row) for row in self.calls.read_text().splitlines()]
        self.assertEqual(len(calls), 2)
        for folder, (args, cwd, started) in zip([first, second], calls, strict=True):
            self.assertEqual(args, ["exec", "--sandbox", "workspace-write", "resume", self.thread, "setze fort."])
            self.assertEqual(cwd, str(self.repo))
            self.assertGreaterEqual(started - float((folder / "worker-ende").read_text()), 0.08)
        self.assertFalse(self.loop.state()["aktiv"])
        self.assertEqual(dev.WAIT_SECONDS, 120)

    def test_stop_during_wait_invalidates_old_callback_even_after_new_consent(self):
        folder = self.folder("stopp", "gruen")
        def stop_and_restart(_seconds):
            self.loop.stop("Manuell")
            self.loop.start(None)
        with mock.patch.object(dev.time, "sleep", side_effect=stop_and_restart), mock.patch.object(dev, "__file__", str(self.root / "loop.py")):
            self.loop.run(folder)
        self.assertEqual(self.calls.read_text(), "")
        self.assertTrue(self.loop.state()["aktiv"])
        with self.assertRaises(RuntimeError):
            self.loop.claim(folder)

    def test_critical_stale_and_missing_worker_proof_halt_without_a_call(self):
        for case in ("angehalten", "fremd", "abgestuerzt"):
            with self.subTest(case=case):
                self.loop.start(None)
                with mock.patch.object(dev, "__file__", str(self.root / "loop.py")):
                    with self.assertRaises((RuntimeError, FileNotFoundError)):
                        self.loop.run(self.folder(case, case))
                self.assertFalse(self.loop.state()["aktiv"])
        self.assertEqual(self.calls.read_text(), "")

    def test_failed_codex_dispatch_halts_and_prevents_reuse(self):
        folder = self.folder("codex-fehler", "gruen")
        with mock.patch.object(dev, "WAIT_SECONDS", 0), mock.patch.object(dev, "__file__", str(self.root / "loop.py")):
            with mock.patch.dict(os.environ, {"TEST_CODEX_EXIT": "17"}):
                with self.assertRaisesRegex(RuntimeError, "Exitcode 17"):
                    self.loop.run(folder)
        self.assertFalse(self.loop.state()["aktiv"])
        self.assertEqual(len(self.calls.read_text().splitlines()), 1)
        self.loop.start(None)
        with self.assertRaises(RuntimeError):
            self.loop.claim(folder)

    def test_parallel_claim_and_changed_thread_are_rejected(self):
        first = self.folder("lauf", "gruen")
        second = self.folder("parallel", "gruen")
        self.loop.claim(first)
        with self.assertRaises(RuntimeError):
            self.loop.claim(second)
        with mock.patch.dict(os.environ, {"CODEX_THREAD_ID": str(uuid4())}):
            with self.assertRaises(RuntimeError):
                self.loop.start(None)
        self.assertFalse((second / "fortsetzung.json").exists())
        self.assertEqual(self.loop.state()["serie"], str(first))
