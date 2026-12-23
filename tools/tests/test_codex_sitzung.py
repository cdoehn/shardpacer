"""Integration with an idle, open Codex thread. Only model responses are synthesized."""
import json
import os
import shutil
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "development"))
import entwicklungsschleife as dev

try:
    from websockets.sync.client import unix_connect
except ImportError:
    unix_connect = None


class LocalModel(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_POST(self):
        self.rfile.read(int(self.headers["Content-Length"]))
        self.server.calls += 1
        self.server.ready.wait(timeout=20)
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.send_header("Connection", "close")
        self.end_headers()
        item = {"type": "message", "id": "msg_probe", "role": "assistant", "status": "completed",
                "content": [{"type": "output_text", "text": "OK"}]}
        reply = {"id": "resp_probe", "model": "gpt-5.3-codex"}
        events = [
            ("response.created", {"response": {**reply, "status": "in_progress", "output": []}}),
            ("response.output_item.added", {"output_index": 0, "item": {**item, "status": "in_progress", "content": []}}),
            ("response.output_text.delta", {"item_id": item["id"], "output_index": 0, "content_index": 0, "delta": "OK"}),
            ("response.output_item.done", {"output_index": 0, "item": item}),
            ("response.completed", {"response": {**reply, "status": "completed", "output": [item]}})]
        for kind, fields in events:
            self.wfile.write(("data: " + json.dumps({"type": kind, **fields}) + "\n\n").encode())
        self.wfile.flush()


def rpc(ws, seq, method, params):
    ws.send(json.dumps({"id": seq, "method": method, "params": params}))
    while True:
        response = json.loads(ws.recv(timeout=10))
        if response.get("id") == seq:
            if "error" in response:
                raise RuntimeError(response["error"])
            return response["result"]


def finished_turn(ws, thread):
    while True:
        event = json.loads(ws.recv(timeout=10))
        if event.get("method") == "turn/completed" and event["params"]["threadId"] == thread:
            return event["params"]["turn"]


@unittest.skipUnless(shutil.which("codex") and unix_connect, "benötigt codex und das Python-Testpaket websockets")
class OwnerTest(unittest.TestCase):
    def test_idle_writer_accepts_one_continuation_from_the_real_cli(self):
        self.exercise(False)

    def test_real_cli_retries_a_refused_dispatch_only_after_the_active_turn_closes(self):
        self.exercise(True)

    def exercise(self, busy):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        root = Path(tmp.name)
        repo, home = root / "repo", root / "codex"
        subprocess.run(["git", "init", "--quiet", str(repo)], check=True)
        home.mkdir()
        http = ThreadingHTTPServer(("127.0.0.1", 0), LocalModel)
        http.calls = 0
        http.ready = threading.Event()
        if not busy:
            http.ready.set()
        self.addCleanup(http.server_close)
        self.addCleanup(http.shutdown)
        threading.Thread(target=http.serve_forever, daemon=True).start()
        (home / "config.toml").write_text(
            'model="gpt-5.3-codex"\nmodel_provider="probe"\n[model_providers.probe]\n'
            f'name="Probe"\nbase_url="http://127.0.0.1:{http.server_port}/v1"\n'
            'wire_api="responses"\nsupports_websockets=false\n')
        version = json.loads(subprocess.check_output(["codex", "app-server", "daemon", "version"]))
        installed = version.get("managedCodexPath")
        binary = installed if installed and Path(installed).is_file() else "codex"
        with mock.patch.dict(os.environ, {"CODEX_HOME": str(home)}), (root / "server.log").open("w") as log:
            server = subprocess.Popen([binary, "app-server", "--listen", "unix://"], cwd=repo, stdout=log, stderr=log)
            try:
                address = home / "app-server-control/app-server-control.sock"
                deadline = time.monotonic() + 10
                while not address.is_socket():
                    self.assertIsNone(server.poll())
                    self.assertLess(time.monotonic(), deadline)
                    time.sleep(.025)
                with unix_connect(path=str(address.resolve()), uri="ws://localhost", close_timeout=1) as owner:
                    rpc(owner, 1, "initialize", {"clientInfo": {"name": "shardpacer_test", "version": "1"}})
                    owner.send(json.dumps({"method": "initialized"}))
                    thread = rpc(owner, 2, "thread/start", {"cwd": str(repo), "sandbox": "read-only",
                                 "approvalPolicy": "never", "modelProvider": "probe"})["thread"]["id"]
                    rpc(owner, 3, "turn/start", {"threadId": thread, "input": [{"type": "text", "text": "Start"}]})
                    first = None

                    def release_thread():
                        nonlocal first
                        self.assertIsNone(first)
                        http.ready.set()
                        first = finished_turn(owner, thread)
                        self.assertEqual(first["status"], "completed")

                    def retry_delay(seconds):
                        if seconds == dev.BUSY_SECONDS:
                            self.assertTrue(busy)
                            release_thread()

                    if not busy:
                        release_thread()
                        old = subprocess.run(["codex", "exec", "resume", thread, dev.PROMPT], cwd=repo,
                                             capture_output=True, timeout=15, check=False)
                        self.assertNotEqual(old.returncode, 0)
                        self.assertIn(b"active writer", old.stderr)
                    folder = root / "serie"
                    folder.mkdir()
                    loop = dev.Loop(repo)
                    with mock.patch.dict(os.environ, {"CODEX_THREAD_ID": thread}), mock.patch.object(dev, "WAIT_SECONDS", 0):
                        loop.start()
                        token = loop.claim(folder)
                        dev.save(folder / "serie.json", {"steps": [{"step": "15.W"}]})
                        dev.save(folder / "serienabschluss.json", {})
                        dev.save(folder / "pruefausgang.json", {"lauf": token, "ausgang": "gruen"})
                        with mock.patch.object(dev, "time", wraps=time) as clock:
                            clock.sleep.side_effect = retry_delay
                            loop.after_worker(folder, token, 0)
                            loop.after_worker(folder, token, 0)
                        receipt = dev.read(folder / "fortsetzung.json")
                        self.assertEqual(receipt.get("belegt", 0), int(busy))
                    second = finished_turn(owner, thread)
                    self.assertEqual(second["status"], "completed")
                    self.assertNotEqual(second["id"], first["id"])
                    self.assertEqual(dev.read(folder / "fortsetzung.json")["phase"], "angenommen")
                    self.assertEqual(http.calls, 2)
            finally:
                http.ready.set()
                server.terminate()
                server.wait(timeout=10)
