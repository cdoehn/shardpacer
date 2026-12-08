"""Stage, pin and remove a private three-host study using the existing SSH aliases."""
import argparse
import concurrent.futures
import hashlib
import json
import os
from pathlib import Path
import re
import shlex
import subprocess
import sys
import tarfile

HERE = Path(__file__).resolve().parent
HOSTS = ("elitedesk", "elitedesk1", "elitedesk2")
SSH = ["ssh", "-o", "BatchMode=yes", "-o", "StrictHostKeyChecking=yes"]


def remote(host, command, data=None):
    if host not in HOSTS:
        raise ValueError(host)
    return subprocess.run([*SSH, host, command], input=data, capture_output=True, check=True).stdout


def parallel(fn):
    with concurrent.futures.ThreadPoolExecutor(3) as pool:
        return list(pool.map(fn, HOSTS))


def setup_transport(root):
    client = remote(HOSTS[0], f"cat {root}/transport/client.pub").decode().split()[:2]
    targets = {}
    for host in HOSTS:
        configured = subprocess.check_output(["ssh", "-G", host], stderr=subprocess.DEVNULL, text=True)
        targets[host] = dict(line.split(" ", 1) for line in configured.splitlines() if " " in line)["hostname"]
    known, config = [], []
    for host in HOSTS:
        source = targets[HOSTS[0]]
        key = f'from="{source},127.0.0.1",restrict {" ".join(client)}\n'
        address = targets[host]
        cmd = shlex.join(["python3", "-", root, address, key])
        info = json.loads(remote(host, cmd, (HERE / "private_sshd.py").read_bytes()))
        known.append(f'[{address}]:{info["port"]} {info["public"]}')
        config.append(f'Host {host}\n HostName {address}\n Port {info["port"]}')
    config.append(f"Host *\n User {os.getlogin() if os.isatty(0) else 'christian'}\n BatchMode yes\n StrictHostKeyChecking yes\n UserKnownHostsFile {root}/transport/known_hosts\n GlobalKnownHostsFile /dev/null\n IdentitiesOnly yes\n IdentityFile {root}/transport/client\n ConnectTimeout 8\n LogLevel ERROR")
    for filename, rows in [("known_hosts", known), ("config", config)]:
        remote(HOSTS[0], f"umask 077; cat > {root}/transport/{filename}", ("\n".join(rows)+"\n").encode())
    for host in HOSTS:
        print(host, remote(HOSTS[0], f"ssh -F {root}/transport/config {host} hostname").decode().strip())


def sync(root):
    def send(host):
        subprocess.run(["rsync", "-ar", "--exclude", "ergebnisse", "--exclude", "__pycache__", "--exclude", ".git",
                        "-e", " ".join(SSH), str(HERE)+"/", f"{host}:{root}/scripts/"], check=True)
    parallel(send)


def fetch(root, run):
    dest = HERE / "ergebnisse" / run
    dest.mkdir(parents=True, exist_ok=True)
    def collect(host):
        relative = "work/evidence.tar.gz"
        line = remote(host, f"cd {root} && tar -czf {relative} raw && sha256sum {relative}").decode()
        expected = line.split()[0]
        target = dest / (host + ".tar.gz")
        temp = target.with_suffix(".partial")
        with temp.open("wb") as stream:
            subprocess.run([*SSH, host, f"cat {root}/{relative}"], stdout=stream, check=True)
        with temp.open("rb") as stream:
            assert hashlib.file_digest(stream, "sha256").hexdigest() == expected
        with tarfile.open(temp) as archive:
            assert json.load(archive.extractfile("raw/host.json"))["host"] == host
        temp.replace(target)
        return f"{expected}  {target.name}"
    hashes = parallel(collect)
    (dest / "SHA256SUMS").write_text("\n".join(hashes) + "\n")


def remove(root, run):
    dest = HERE / "ergebnisse" / run
    subprocess.run(["sha256sum", "--check", "SHA256SUMS"], cwd=dest, check=True)
    for host in HOSTS:
        remote(HOSTS[0], f"ssh -F {root}/transport/config -S {root}/transport/mux-{host} -O exit {host}")
    rows = []
    for host in HOSTS:
        config = remote(host, f"cat {root}/transport/sshd.conf").decode()
        port = int(next(line.split()[1] for line in config.splitlines() if line.startswith("Port ")))
        remote(host, f"python3 {root}/scripts/private_sshd.py --remove {root} {host}")
        name = Path(root).name
        remote(host, f'test ! -e {root} && test ! -e /dev/shm/{name} && test ! -e "$HOME/.local/state/{name}"')
        assert not remote(host, f"ss -Hltn 'sport = :{port}'").strip(), host
        rows.append(dict(host=host, disk_removed=True, ram_removed=True, private_ssh_removed=True,
                         private_listener_closed=True))
    (dest / "bereinigung.json").write_text(json.dumps(rows, indent=2) + "\n")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["bootstrap", "transport", "sync", "fetch", "remove"])
    parser.add_argument("run", help="Unique run name. Refuses an existing bootstrap directory.")
    args = parser.parse_args()
    if not re.fullmatch(r"[a-z0-9][a-z0-9-]{3,48}", args.run):
        parser.error("invalid run name")
    root = "/var/tmp/shardpacer-p0-" + args.run
    if args.action == "bootstrap":
        lock = (HERE / "requirements-measurement.txt").read_text().strip()
        launch = shlex.join(["sh", "-s", "--", root, lock])
        parallel(lambda host: remote(host, launch, (HERE / "bootstrap.sh").read_bytes()))
    elif args.action == "transport":
        setup_transport(root)
    elif args.action == "sync":
        sync(root)
    elif args.action == "fetch":
        fetch(root, args.run)
    elif args.action == "remove":
        remove(root, args.run)


if __name__ == "__main__":
    try:
        main()
    except subprocess.CalledProcessError as e:
        print((e.stderr or b"").decode(errors="replace") if isinstance(e.stderr, bytes) else e.stderr, file=sys.stderr)
        raise
