#!/usr/bin/env python3
"""ShardPacers lokale Entwicklung nach dem Ende einer Prüfserie im selben Codex-Thread fortsetzen."""
import argparse
import fcntl
import json
import os
import shlex
import shutil
import subprocess
import sys
import time
from contextlib import contextmanager
from datetime import datetime
from pathlib import Path
from uuid import UUID, uuid4

sys.dont_write_bytecode = True
from pruefworker import atomic, git, now, read, save

WAIT_SECONDS = 120
BUSY_SECONDS = 30
PROMPT = "setze fort."


class ReleaseCheckFailed(RuntimeError):
    """The release process stopped. Only the development thread may investigate."""


class Loop:
    def __init__(self, repo):
        self.repo = repo.resolve()
        common = git(self.repo, "rev-parse", "--path-format=absolute", "--git-common-dir")
        self.root = Path(common) / "shardpacer-schleife"
        self.root.mkdir(mode=0o700, exist_ok=True)
        self.control = self.root / "zustand.json"

    @contextmanager
    def lock(self, name="zustand.lock"):
        with (self.root / name).open("a") as handle:
            fcntl.flock(handle, fcntl.LOCK_EX)
            yield

    def state(self):
        return read(self.control) if self.control.is_file() else {"aktiv": False, "phase": "Aus"}

    def publish(self, state, phase, message, **fields):
        state.update(phase=phase, meldung=message, aktualisiert=now(), **fields)
        save(self.control, state)
        lines = ["# ShardPacer-Entwicklungsschleife", "", f"**{phase}** · {state['aktualisiert']}", "", message]
        if state.get("skript"):
            stop = shlex.join(["python3", state["skript"], "--repo", str(self.repo), "stop"])
            lines.extend(["", f"[Steuerskript](<{state['skript']}>)", "", "Manueller Stopp", "", "```sh", stop, "```"])
        if state.get("serie"):
            lines.extend(["", f"[Letzter Prüfstatus](<{state['serie']}/Status.md>)"])
        if phase == "Wartezeit":
            lines.extend(["", "Frühester Thread-Aufruf " + state["faellig"]])
        atomic(self.root / "Status.md", "\n".join(lines) + "\n")

    def start(self):
        thread = str(UUID(os.environ["CODEX_THREAD_ID"]))
        codex = shutil.which("codex")
        if not codex:
            raise RuntimeError("Die Codex-CLI fehlt im Suchpfad.")
        version = subprocess.run([codex, "app-server", "daemon", "version"], check=True,
                                 capture_output=True, timeout=10)
        daemon = json.loads(version.stdout)
        socket = Path(daemon.get("socketPath") or "")
        if daemon.get("status") != "running" or not socket.is_absolute() or not socket.is_socket():
            raise RuntimeError("Der laufende lokale Codex-App-Server ist nicht erreichbar.")
        socket = socket.resolve(strict=True)
        with self.lock():
            state = self.state()
            if state["aktiv"]:
                if state["thread"] != thread or state.get("socket") != str(socket):
                    raise RuntimeError("Die aktive Schleife ist an einen anderen Thread oder App-Server gebunden.")
                return
            self.publish({"aktiv": True, "thread": thread, "codex": codex, "socket": str(socket),
                          "skript": str(Path(__file__).resolve())},
                         "Entwicklung", "Freigabe erteilt. Der nächste Prüfworker kann übernehmen.")

    def stop(self, reason):
        with self.lock():
            self.publish(self.state(), "Angehalten", reason, aktiv=False)

    def claim(self, folder):
        with self.lock():
            state = self.state()
            if not state["aktiv"] or state["phase"] != "Entwicklung":
                raise RuntimeError("Für diese Serie ist keine neue Prüfung freigegeben.")
            receipt = folder / "fortsetzung.json"
            if receipt.exists():
                raise RuntimeError("Für dieses Serienverzeichnis wurde bereits eine Fortsetzung reserviert.")
            token = uuid4().hex
            save(receipt, {"lauf": token, "thread": state["thread"], "phase": "reserviert"})
            self.publish(state, "Prüfung", "Der unabhängige Prüfworker bearbeitet die Serie.",
                         serie=str(folder), lauf=token, skript=str(Path(__file__).resolve()))
            return token

    def halt_run(self, token, reason):
        with self.lock():
            state = self.state()
            if state["aktiv"] and state.get("lauf") == token:
                self.publish(state, "Angehalten", reason, aktiv=False)

    def release_v1(self, folder, token):
        series = read(folder / "serie.json")
        steps = series.get("steps", [])
        if not any(step["step"] == "120-13.C" for step in steps):
            return False
        if steps[-1]["step"] != "120-13.C" or "release" not in steps[-1].get("strict_reasons", []):
            raise RuntimeError("120-13.C muss die Serie mit dem Prüfgrund release abschließen.")
        with self.lock():
            state = self.state()
            if not state["aktiv"] or state.get("lauf") != token or state["phase"] != "Prüfung":
                return False
            self.publish(state, "Prüfung", "120-13.C bestätigt. Prüfe den GitHub-Entwurf für das Linux-Release v1.2.0.")
        interpreter = Path(shutil.which("specroad")).resolve().with_name("python3")
        script = self.repo / "tools/release/uebergabe.py"
        with (folder / "release.log").open("ab") as log:
            result = subprocess.run([str(interpreter), "-E", "-B", str(script), str(folder), token],
                                    cwd=self.repo, stdout=log, stderr=subprocess.STDOUT, check=False)
        if result.returncode > 0:
            raise ReleaseCheckFailed(f"Releaseprüfung angehalten. Vor einer Wiederaufnahme den GitHub-Stand und {folder / 'release.log'} prüfen.")
        if result.returncode or not (folder / "release/veroeffentlicht.json").is_file():
            raise RuntimeError(f"Veröffentlichung unbestätigt. Siehe {folder / 'release.log'}.")
        receipt = read(folder / "release/veroeffentlicht.json")
        end = read(folder / "serienabschluss.json")
        if (receipt.get("tag") != "v1.2.0" or receipt.get("commit") != end.get("commit")
                or not end.get("commit") or receipt.get("acceptance_passed") != 173):
            raise RuntimeError("Veröffentlichung passt nicht zum geprüften Commit.")
        return True

    def after_worker(self, folder, token, returncode):
        outcome = read(folder / "pruefausgang.json")
        if outcome.get("lauf") != token:
            raise RuntimeError("Der Prüfausgang gehört zu einem anderen Aufruf.")
        success = (returncode == 0 and outcome["ausgang"] == "gruen"
                   and (folder / "serienabschluss.json").is_file())
        repair = returncode > 0 and outcome["ausgang"] == "korrigieren"
        if not (success or repair):
            raise RuntimeError(outcome.get("grund", "Der Worker lieferte keinen gültigen Serienabschluss."))
        message = "Serie auf dev bestätigt." if success else "Pflichtprüfung fehlgeschlagen. " + outcome["grund"]
        try:
            if success and self.release_v1(folder, token):
                message = "v1.2.0 veröffentlicht und überprüft. Weiter mit Upgrade-Skript und Praxistests."
        except ReleaseCheckFailed as exc:
            message = str(exc)
        # A release may take hours. Count the delay from the final worker exit.
        deadline = time.monotonic() + WAIT_SECONDS
        due = datetime.fromtimestamp(time.time() + WAIT_SECONDS).astimezone().isoformat(timespec="seconds")
        with self.lock():
            state = self.state()
            if not state["aktiv"] or state.get("lauf") != token or state["phase"] != "Prüfung":
                return
            self.publish(state, "Wartezeit", message, faellig=due)
        time.sleep(max(0, deadline - time.monotonic()))
        self.resume(folder, token)

    def resume(self, folder, token):
        # A previous automatic turn may still be closing its handoff to this worker.
        with self.lock("codex.lock"):
            while self.dispatch(folder, token):
                time.sleep(BUSY_SECONDS)

    def dispatch(self, folder, token):
        with self.lock():
            state = self.state()
            if not state["aktiv"] or state.get("lauf") != token or state["phase"] != "Wartezeit":
                return
            receipt = read(folder / "fortsetzung.json")
            if receipt["lauf"] != token or receipt["phase"] != "reserviert" or receipt["thread"] != state["thread"]:
                raise RuntimeError("Die einmalige Fortsetzung ist bereits verbraucht oder ungültig.")
            thread = state["thread"]
            command = [state["codex"], "exec", "--remote", "unix://" + state["socket"],
                       "--json", "resume", thread, PROMPT]
            log = folder / "fortsetzung.log"
            # An ambiguous interruption after dispatch must never send a second prompt.
            receipt.update(phase="angefordert", zeit=now())
            save(folder / "fortsetzung.json", receipt)
            with log.open("ab") as errors:
                offset = errors.tell()
                proc = subprocess.Popen(command, cwd=self.repo, stdin=subprocess.DEVNULL,
                                        stdout=subprocess.PIPE, stderr=errors)
            self.publish(state, "Zustellung", "Warte auf die Startbestätigung des Codex-App-Servers.",
                         codex_pid=proc.pid)
        try:
            busy = self.observe_turn(proc, folder, token, thread, offset)
        finally:
            if proc.poll() is None:
                proc.terminate()
            proc.stdout.close()
            proc.wait()
        if busy:
            with self.lock():
                state = self.state()
                if not state["aktiv"] or state.get("lauf") != token or state["phase"] != "Zustellung":
                    return False
                receipt = read(folder / "fortsetzung.json")
                if receipt["lauf"] != token or receipt["phase"] != "angefordert" or receipt["thread"] != thread:
                    raise RuntimeError("Die Rückmeldung passt nicht zum Zustellversuch.")
                receipt.update(phase="reserviert", belegt=receipt.get("belegt", 0) + 1)
                save(folder / "fortsetzung.json", receipt)
                due = datetime.fromtimestamp(time.time() + BUSY_SECONDS).astimezone().isoformat(timespec="seconds")
                self.publish(state, "Wartezeit", "Der Thread ist belegt. Codex hat den Aufruf abgewiesen.",
                             faellig=due, codex_pid=None)
            return True
        self.halt_run(token, "Der Dev-Turn ist ohne Übergabe einer neuen Prüfserie beendet.")
        return False

    def observe_turn(self, proc, folder, token, thread, offset):
        preflight_only = True
        attached = started = completed = False
        for line in proc.stdout:
            event = json.loads(line)
            kind = event.get("type")
            if kind != "thread.started":
                preflight_only = False
            if kind == "thread.started":
                if event.get("thread_id") != thread:
                    raise RuntimeError("Codex hat einen anderen Thread bestätigt.")
                attached = True
            elif kind == "turn.started" and not started:
                if not attached:
                    raise RuntimeError("Turn-Start ohne Bestätigung des gebundenen Threads.")
                started = True
                with self.lock():
                    receipt = read(folder / "fortsetzung.json")
                    receipt.update(phase="angenommen", angenommen=now())
                    save(folder / "fortsetzung.json", receipt)
                    state = self.state()
                    if state["aktiv"] and state.get("lauf") == token:
                        self.publish(state, "Entwicklung", "Der gebundene Dev-Thread hat „setze fort.“ angenommen.")
            elif kind == "turn.completed" and started:
                completed = True
            elif kind in ("error", "turn.failed"):
                with (folder / "fortsetzung.log").open("a") as log:
                    print(json.dumps(event, ensure_ascii=False), file=log)
        code = proc.wait()
        # This specific CLI refusal precedes turn creation. Never retry
        # an unknown outcome, a stale diagnostic or an accepted turn.
        if code == 1 and preflight_only:
            with (folder / "fortsetzung.log").open("rb") as errors:
                errors.seek(offset)
                lines = errors.read().strip().splitlines()
            busy = b"Error: remote thread already has an active turn"
            notice = b"Reading additional input from stdin. Close stdin to start the turn."
            if lines and lines[-1] == busy and all(line == notice or line.startswith(b"WARNING: ") for line in lines[:-1]):
                return True
        if code:
            raise RuntimeError(f"Codex endete mit Exitcode {code}. Siehe fortsetzung.log.")
        if not completed:
            raise RuntimeError("Codex hat den erwarteten Turn nicht vollständig bestätigt. Siehe fortsetzung.log.")

    def run(self, folder):
        folder = folder.resolve(strict=True)
        if not (folder / "serie.json").is_file():
            raise ValueError(f"Serienmanifest fehlt in {folder}")
        token = self.claim(folder)
        try:
            proc = subprocess.run([sys.executable, "-B", str(Path(__file__).with_name("pruefworker.py")),
                                   str(folder), "--repo", str(self.repo)],
                                  env={**os.environ, "SHARDPACER_LOOP_RUN": token}, check=False)
            self.after_worker(folder, token, proc.returncode)
            return proc.returncode
        except Exception as error:
            self.halt_run(token, str(error))
            raise


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", type=Path, default=Path(__file__).resolve().parents[2])
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("start", help="Diesen Thread und seinen lokalen Codex-App-Server binden")
    stop = commands.add_parser("stop", help="Neue automatische Aufrufe sperren")
    stop.add_argument("grund", nargs="?", default="Manuell angehalten.")
    commands.add_parser("status", help="Stand der Schleife anzeigen")
    run = commands.add_parser("pruefen", help="Eine eingefrorene Serie im unabhängigen Worker prüfen")
    run.add_argument("serie", type=Path)
    args = parser.parse_args()
    os.umask(0o077)
    loop = Loop(args.repo)
    if args.command == "pruefen":
        return loop.run(args.serie)
    if args.command == "start":
        loop.start()
    elif args.command == "stop":
        loop.stop(args.grund)
    state = loop.state()
    print(state["phase"] + " · " + state.get("meldung", "Keine Freigabe erteilt."))
    print(loop.root / "Status.md")
    return 0


if __name__ == "__main__":
    sys.exit(main())
