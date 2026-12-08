"""Short-lived, ordinary-user sshd with a pinned host key and an exclusive study key."""
import json
import os
from pathlib import Path
import shutil
import signal
import socket
import subprocess
import sys
import time


def check(root):
    if (root.parent != Path("/var/tmp") or not root.name.startswith("shardpacer-p0-")
            or root.is_symlink() or root.stat().st_uid != os.getuid()
            or (root / "host").read_text().strip() != socket.gethostname()):
        raise RuntimeError("unrecognized study directory")


def auth_dir(root):
    return Path.home() / ".local" / "state" / root.name


def stop_server(root):
    pidfile = root / "transport" / "sshd.pid"
    if pidfile.exists():
        pid = int(pidfile.read_text())
        cmdline = Path(f"/proc/{pid}/cmdline")
        if cmdline.exists() and str(root / "transport" / "sshd.conf").encode() in cmdline.read_bytes():
            os.kill(pid, signal.SIGTERM)
            for _ in range(50):
                if not pidfile.exists():
                    break
                time.sleep(.02)


def start(root, address, key):
    check(root)
    os.umask(0o077)
    user = __import__("pwd").getpwuid(os.getuid()).pw_name
    auth = auth_dir(root)
    auth.mkdir(mode=0o700, exist_ok=True)
    assert auth.resolve() == auth and auth.stat().st_uid == os.getuid() and auth.stat().st_mode & 0o077 == 0
    (auth / "authorized_keys").write_text(key)
    tr = root / "transport"
    stop_server(root)
    with socket.socket() as sock:
        sock.bind((address, 0))
        port = sock.getsockname()[1]
    conf = tr / "sshd.conf"
    conf.write_text(f"""ListenAddress {address}
Port {port}
HostKey {tr}/hostkey
PidFile {tr}/sshd.pid
AuthorizedKeysFile {auth}/authorized_keys
StrictModes yes
AuthenticationMethods publickey
PasswordAuthentication no
KbdInteractiveAuthentication no
UsePAM no
PermitRootLogin no
AllowUsers {user}
DisableForwarding yes
PermitTTY no
X11Forwarding no
PermitUserEnvironment no
PermitUserRC no
LogLevel ERROR
""")
    subprocess.run(["/usr/sbin/sshd", "-f", str(conf), "-E", str(tr / "sshd.log")], check=True)
    print(json.dumps({"port":port, "public":" ".join((tr / "hostkey.pub").read_text().split()[:2])}))


if sys.argv[1] == "--remove":
    root = Path(sys.argv[2])
    check(root)
    assert socket.gethostname() == sys.argv[3]
    stop_server(root)
    a = auth_dir(root)
    if a.exists():
        (a / "authorized_keys").unlink(missing_ok=True)
        a.rmdir()
    shared = Path("/dev/shm") / root.name
    if shared.exists() and not shared.is_symlink() and shared.stat().st_uid == os.getuid():
        shutil.rmtree(shared)
    shutil.rmtree(root)
else:
    start(Path(sys.argv[1]), sys.argv[2], sys.argv[3])
