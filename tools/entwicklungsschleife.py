#!/usr/bin/env python3
"""ShardPacers lokale Entwicklung nach dem Ende einer Prüfserie im selben Codex-Thread fortsetzen."""
import argparse
import fcntl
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
PROMPT = "setze fort."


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

    def start(self, sandbox):
        thread = str(UUID(os.environ["CODEX_THREAD_ID"]))
        codex = shutil.which("codex")
        if not codex:
            raise RuntimeError("Die Codex-CLI fehlt im Suchpfad.")
        with self.lock():
            state = self.state()
            if state["aktiv"]:
                if state["thread"] != thread:
                    raise RuntimeError("Die Schleife ist an einen anderen Thread gebunden.")
                return
            self.publish({"aktiv": True, "thread": thread, "codex": codex, "sandbox": sandbox,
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

    def after_worker(self, folder, token, returncode):
        ended = time.time()
        deadline = time.monotonic() + WAIT_SECONDS
        outcome = read(folder / "pruefausgang.json")
        if outcome.get("lauf") != token:
            raise RuntimeError("Der Prüfausgang gehört zu einem anderen Aufruf.")
        success = (returncode == 0 and outcome["ausgang"] == "gruen"
                   and (folder / "serienabschluss.json").is_file())
        repair = returncode > 0 and outcome["ausgang"] == "korrigieren"
        if not (success or repair):
            raise RuntimeError(outcome.get("grund", "Der Worker lieferte keinen gültigen Serienabschluss."))
        due = datetime.fromtimestamp(ended + WAIT_SECONDS).astimezone().isoformat(timespec="seconds")
        with self.lock():
            state = self.state()
            if not state["aktiv"] or state.get("lauf") != token or state["phase"] != "Prüfung":
                return
            message = "Serie auf dev bestätigt." if success else "Pflichtprüfung fehlgeschlagen. " + outcome["grund"]
            self.publish(state, "Wartezeit", message, faellig=due)
        time.sleep(max(0, deadline - time.monotonic()))
        self.resume(folder, token)

    def resume(self, folder, token):
        # A previous automatic turn may still be closing its handoff to this worker.
        with self.lock("codex.lock"):
            with self.lock():
                state = self.state()
                if not state["aktiv"] or state.get("lauf") != token or state["phase"] != "Wartezeit":
                    return
                receipt = read(folder / "fortsetzung.json")
                if receipt["lauf"] != token or receipt["phase"] != "reserviert":
                    raise RuntimeError("Die einmalige Fortsetzung ist bereits verbraucht oder ungültig.")
                command = [state["codex"], "exec"]
                if state["sandbox"]:
                    command += ["--sandbox", state["sandbox"]]
                command += ["resume", state["thread"], PROMPT]
                log = folder / "fortsetzung.log"
                # Reserve before spawning. An ambiguous crash must never send the prompt twice.
                save(folder / "fortsetzung.json", {"lauf": token, "thread": state["thread"],
                                                    "phase": "ausgeloest", "zeit": now()})
                with log.open("ab") as output:
                    proc = subprocess.Popen(command, cwd=self.repo, stdin=subprocess.DEVNULL,
                                            stdout=output, stderr=subprocess.STDOUT)
                self.publish(state, "Entwicklung", "Der Dev-Thread wurde mit „setze fort.“ aufgerufen.",
                             codex_pid=proc.pid)
            code = proc.wait()
            if code:
                raise RuntimeError(f"Codex endete mit Exitcode {code}. Siehe fortsetzung.log.")
            self.halt_run(token, "Der Dev-Turn ist ohne Übergabe einer neuen Prüfserie beendet.")

    def run(self, folder):
        folder = folder.resolve(strict=True)
        if not (folder / "serie.json").is_file():
            raise ValueError(f"Serienmanifest fehlt in {folder}")
        token = self.claim(folder)
        try:
            proc = subprocess.run([sys.executable, "-B", str(Path(__file__).with_name("pruefworker.py")),
                                   str(folder), "--repo", str(self.repo)],
                                  env={**os.environ, "SHARDPACER_LOOP_RUN": token})
            self.after_worker(folder, token, proc.returncode)
            return proc.returncode
        except Exception as error:
            self.halt_run(token, str(error))
            raise


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", type=Path, default=Path(__file__).resolve().parents[1])
    commands = parser.add_subparsers(dest="command", required=True)
    start = commands.add_parser("start", help="Diesen Thread nach ausdrücklicher Freigabe binden")
    start.add_argument("--sandbox", choices=("read-only", "workspace-write", "danger-full-access"),
                       help="Für den Folgeaufruf ausdrücklich gewähltes Codex-Zugriffsprofil")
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
        loop.start(args.sandbox)
    elif args.command == "stop":
        loop.stop(args.grund)
    state = loop.state()
    print(state["phase"] + " · " + state.get("meldung", "Keine Freigabe erteilt."))
    print(loop.root / "Status.md")
    return 0


if __name__ == "__main__":
    sys.exit(main())
