"""Exercise the development worker against a real local Git remote."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

WORKER = Path(__file__).resolve().parents[1] / "development" / "pruefworker.py"


def git(folder, *args):
    return subprocess.check_output(["git", *args], cwd=folder, text=True, stderr=subprocess.PIPE).strip()


def script(path, body):
    path.write_text(f"#!{sys.executable}\n" + body)
    path.chmod(0o755)


def build(number):
    return {"program_version": "0.2." + str(number), "build_id": "test-" + str(number),
            "build_sha256": str(number) * 64}


VERSION = """
import json, os
from pathlib import Path
print(json.dumps({"status":"success", "result":json.loads(Path(os.environ["BUILD"]).read_text())}))
"""
CHECK = """
import json, os, sys
from pathlib import Path
mode = sys.argv[1] if Path(sys.argv[0]).name == "cargo" else "strict"
value = Path("specroad/value").read_text()
state = Path(os.environ["TEST_STATE"])
with (state/"events").open("a") as out:
    print(mode, value, file=out)
flag = (state/"fail").read_text() if (state/"fail").exists() else ""
if flag == mode + " " + value:
    sys.exit(7)
if mode == "strict":
    print(json.dumps({"status": "success", "command": "validate", "diagnostics": [], "result": {
        "status": "success", "diagnostics": [], "strict_requested": True, "exit_code": 0,
        "checks_complete": flag != "incomplete " + value, "checked_ids": ["one"],
        "summary": {"checked_artifacts": 1, "diagnostic_count": 0}}}))
elif mode == "test":
    assert sys.argv[1:] == ["test","--locked","--workspace"]
    print("test result: ok. 1 passed")
elif mode == "clippy":
    assert sys.argv[1:] == ["clippy","--locked","--workspace","--all-targets"]
    assert os.environ["CARGO_BUILD_WARNINGS"] == "deny"
elif mode == "fmt":
    assert sys.argv[1:] == ["fmt","--all","--check"]
"""


class WorkerTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.repo = self.root / "repo"
        self.origin = self.root / "origin.git"
        self.folder = self.root / "serie"
        self.bin = self.root / "bin"
        for folder in (self.repo, self.bin):
            folder.mkdir()
        git(self.root, "init", "--bare", "--initial-branch=dev", str(self.origin))
        git(self.repo, "init", "--initial-branch=dev")
        git(self.repo, "config", "user.name", "Worker-Test")
        git(self.repo, "config", "user.email", "worker@example.invalid")
        git(self.repo, "config", "commit.gpgsign", "false")
        git(self.repo, "remote", "add", "origin", str(self.origin))
        for name in ("specroad", "python3"):
            script(self.bin / name, VERSION)
        script(self.bin / "cargo", CHECK)
        project = self.repo / "specroad"
        project.mkdir()
        (project / "value").write_text("base")
        script(project / "pruefen", CHECK)
        git(self.repo, "add", ".")
        git(self.repo, "commit", "-m", "basis")
        git(self.repo, "push", "origin", "dev")
        self.base = git(self.repo, "rev-parse", "HEAD")
        self.events = self.root / "events"
        self.events.touch()
        self.pushes = self.root / "pushes"
        self.pushes.touch()
        script(self.origin / "hooks/post-receive", f"open({str(self.pushes)!r},'a').write('push\\n')\n")
        self.build_file = self.root / "build"
        self.build_file.write_text(json.dumps(build(2)))
        self.env = {**os.environ, "PATH": str(self.bin) + ":" + os.environ["PATH"],
                    "BUILD": str(self.build_file), "TEST_STATE": str(self.root),
                    "GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": os.devnull}

    def candidates(self, names, flags=None, config_at=None):
        self.folder.mkdir()
        checked = self.folder / "checked"
        checked.mkdir()
        base = git(self.repo, "rev-parse", "HEAD")
        previous = git(self.repo, "rev-parse", "HEAD^{tree}")
        steps = []
        for name in names:
            (self.repo / "specroad/value").write_text(name)
            if name == config_at:
                (self.repo / "specroad/specroad.json").write_text("{}")
            git(self.repo, "add", "specroad")
            candidate = git(self.repo, "write-tree")
            path = "checked/focus-" + name
            (self.folder / path).write_text("gezielt geprüft " + candidate)
            steps.append({"step": name, "previous_tree": previous, "tree": candidate, "commit_message": name,
                          "artifact_count": 1, "strict_reasons": (flags or {}).get(name, []),
                          "checks": {path: hashlib.sha256((self.folder / path).read_bytes()).hexdigest()},
                          "specroad_checks": {"tree": candidate, "reports": [path]}})
            previous = candidate
        git(self.repo, "restore", "--source=HEAD", "--staged", "--worktree", ".")
        manifest = {"base": base, "steps": steps, "specroad": json.loads(self.build_file.read_text())}
        (self.folder / "serie.json").write_text(json.dumps(manifest))
        return manifest

    def execute(self, *args, good=True, folder=None):
        result = subprocess.run([sys.executable, "-B", str(WORKER), str(folder or self.folder),
                                 "--repo", str(self.repo), *args], env=self.env, stdout=subprocess.PIPE,
                                stderr=subprocess.STDOUT, text=True, timeout=30)
        self.assertEqual(result.returncode == 0, good, result.stdout)
        return result.stdout

    def events_for(self, tool):
        return [s.split()[1] for s in self.events.read_text().splitlines() if s.split()[0] == tool]

    def test_one_push_full_rust_each_time_and_exact_release(self):
        self.candidates("ABC")
        self.execute()
        self.assertEqual(json.loads((self.folder / "pruefausgang.json").read_bytes())["ausgang"], "gruen")
        for tool in ("fmt", "clippy", "test"):
            self.assertEqual(self.events_for(tool), list("ABC"))
        self.assertEqual(self.events_for("strict"), ["C"])
        (self.folder / "serienabschluss.json").unlink()
        self.execute()
        tip = git(self.repo, "rev-parse", "dev")
        self.execute("--release", tip, folder=self.root / "release")
        self.assertEqual(self.events_for("strict"), ["C"])
        self.assertEqual(self.pushes.read_text().splitlines(), ["push"])
        same_tree = git(self.repo, "commit-tree", tip + "^{tree}", "-p", tip, "-m", "anderer Commit")
        self.execute("--release", same_tree, folder=self.root / "release")
        self.assertEqual(self.events_for("strict"), ["C", "C"])
        self.assertEqual(self.events_for("test"), list("ABC"))

    def test_model_release_and_coincident_triggers(self):
        self.candidates("ABCD", {"A": ["model-change"], "C": ["release"],
                                 "D": ["model-change", "release"]}, config_at="B")
        self.execute()
        self.assertEqual(self.events_for("strict"), list("ABCD"))
        self.assertEqual(self.pushes.read_text().splitlines(), ["push"])

    def test_upgrade_checks_first_affected_candidate_and_last(self):
        self.candidates("A")
        self.execute()
        self.build_file.write_text(json.dumps(build(3)))
        self.folder = self.root / "serie2"
        self.candidates("BCD")
        self.execute()
        self.assertEqual(self.events_for("strict"), list("ABD"))
        self.execute("--release", git(self.repo, "rev-parse", "dev~3"), folder=self.root / "release")
        self.assertEqual(self.events_for("strict"), list("ABDA"))

    def test_failed_rust_stops_before_commit_and_resumes(self):
        self.candidates("ABC")
        (self.root / "fail").write_text("test B")
        self.execute(good=False)
        self.assertEqual(json.loads((self.folder / "pruefausgang.json").read_bytes())["ausgang"], "korrigieren")
        self.assertEqual(git(self.repo, "log", "-1", "--format=%s"), "A")
        self.assertEqual(git(self.origin, "rev-parse", "dev"), self.base)
        self.assertEqual(self.events_for("strict"), [])
        (self.root / "fail").unlink()
        self.execute()
        self.assertEqual(self.events_for("test"), list("ABBC"))
        self.assertEqual(self.events_for("strict"), ["C"])

    def test_incomplete_strict_blocks_push_and_retains_rust_results(self):
        self.candidates("AB")
        (self.root / "fail").write_text("incomplete B")
        self.execute(good=False)
        self.assertEqual(git(self.repo, "log", "-1", "--format=%s"), "A")
        self.assertEqual(self.pushes.read_text(), "")
        (self.root / "fail").unlink()
        self.execute()
        self.assertEqual(self.events_for("test"), list("AB"))
        self.assertEqual(self.events_for("strict"), list("BB"))

    def test_release_failure_does_not_commit_exception(self):
        self.candidates("ABC", {"B": ["release"]})
        (self.root / "fail").write_text("strict B")
        self.execute(good=False)
        self.assertEqual(git(self.repo, "log", "-1", "--format=%s"), "A")
        self.assertEqual(self.events_for("test"), list("AB"))
        self.assertEqual(self.pushes.read_text(), "")

    def test_changed_remote_blocks_retry_after_rejected_push(self):
        self.candidates("AB")
        hook = self.origin / "hooks/pre-receive"
        script(hook, "raise SystemExit(1)")
        self.execute(good=False)
        self.assertEqual(git(self.repo, "log", "-1", "--format=%s"), "B")
        self.assertEqual(self.pushes.read_text(), "")
        hook.unlink()
        race = git(self.origin, "rev-parse", "dev^{tree}")
        other = git(self.repo, "commit-tree", race, "-p", self.base, "-m", "fremder Stand")
        git(self.repo, "push", "origin", other + ":refs/heads/dev")
        self.execute(good=False)
        self.assertEqual(git(self.origin, "rev-parse", "dev"), other)
        self.assertEqual(self.events_for("strict"), ["B"])

    def test_recovers_detached_commit_before_receipt_without_duplicate(self):
        self.candidates("AB")
        hook = self.origin / "hooks/pre-receive"
        script(hook, "raise SystemExit(1)")
        self.execute(good=False)
        tip = git(self.repo, "rev-parse", "dev")
        parent = git(self.repo, "rev-parse", "dev^")
        git(self.repo, "switch", "--detach", parent)
        git(self.repo, "branch", "-f", "dev", parent)
        git(self.repo, "switch", "dev")
        (self.folder / "geprueft-B.json").unlink()
        hook.unlink()
        self.execute()
        self.assertEqual(git(self.origin, "rev-parse", "dev"), tip)
        self.assertEqual(self.events_for("test"), list("AB"))
        self.assertEqual(self.events_for("strict"), ["B"])

    def test_changed_focused_evidence_prevents_any_local_commit(self):
        self.candidates("A")
        (self.folder / "checked/focus-A").write_text("anderer Nachweis")
        self.execute(good=False)
        self.assertEqual(json.loads((self.folder / "pruefausgang.json").read_bytes())["ausgang"], "angehalten")
        self.assertEqual(git(self.repo, "rev-parse", "dev"), self.base)
        self.assertEqual(self.events_for("test"), [])
        self.assertEqual(self.pushes.read_text(), "")

    def test_missing_focus_or_different_tool_prevents_commit(self):
        manifest = self.candidates("A")
        self.build_file.write_text(json.dumps(build(3)))
        self.execute(good=False)
        self.build_file.write_text(json.dumps(build(2)))
        manifest["steps"][0]["specroad_checks"]["reports"] = []
        (self.folder / "serie.json").write_text(json.dumps(manifest))
        self.execute(good=False)
        self.assertEqual(git(self.repo, "rev-parse", "dev"), self.base)
        self.assertEqual(self.events_for("test"), [])


if __name__ == "__main__":
    unittest.main()
