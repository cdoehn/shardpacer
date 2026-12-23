"""AK-110/113/116. Drive installed Linux products from outside the tested repository."""

import contextlib
import getpass
import hashlib
import json
import os
import platform
import pty
import re
import select
import shutil
import socket
import sqlite3
import subprocess
import tempfile
import threading
import time
from pathlib import Path


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def save(path, data):
    tmp = path.with_suffix(".tmp")
    tmp.write_text(json.dumps(data, sort_keys=True, ensure_ascii=False) + "\n")
    tmp.replace(path)


def source(root, tests=1500, per_module=25):
    """Fixed order and one real shared module fixture per explicit group."""
    require(tests % per_module == 0 and tests // per_module >= 3, "bad fixture shape")
    repo = root / "repo"
    repo.mkdir()
    (repo / "pytest.ini").write_text("[pytest]\naddopts=-s\n")
    groups = []
    for module in range(tests // per_module):
        name = f"test_{module:04}.py"
        case = repo / name
        case.write_text(f"""import os, pytest

@pytest.fixture(scope="module")
def sequence():
    order = []
    yield order
    assert len(order) == {per_module}

@pytest.mark.parametrize("number", range({per_module}))
def test_item(number, sequence):
    assert len(sequence) == number
    sequence.append(number)
    if {module} == 0 and number == 0:
        os.write(2, b"B" * 1048576)
""")
        groups.append([f"{name}::test_item[{i}]" for i in range(per_module)])
    save(root / "groups.json", groups)
    return repo


def wait(predicate, seconds=15):
    until = time.monotonic() + seconds
    while not predicate():
        if time.monotonic() > until:
            raise TimeoutError("test fixture did not become ready")
        time.sleep(0.01)


@contextlib.contextmanager
def process(args, **opts):
    child = subprocess.Popen(args, **opts)
    try:
        yield child
    finally:
        if child.poll() is None:
            child.terminate()
            try:
                child.wait(timeout=5)
            except subprocess.TimeoutExpired:
                child.kill()
                child.wait()


def bubblewrap_directory(env):
    directory = env.get("SHARDPACER_RELEASE_BWRAP_DIR")
    if directory:
        require(
            re.fullmatch(r"/[a-zA-Z0-9_./-]+", directory) and ".." not in Path(directory).parts,
            "Invalid Bubblewrap directory",
        )
    return directory


def loopback_path(env):
    """The temporary SSH servers do not inherit the measurement process's PATH."""
    path = "/usr/local/bin:/usr/bin:/bin"
    directory = bubblewrap_directory(env)
    if directory and os.access(Path(directory) / "bwrap", os.X_OK):
        path = f"{directory}:{path}"
    binary = shutil.which("bwrap", path=path)
    require(
        binary and b"--overlay-src" in subprocess.check_output([binary, "--help"]),
        "Need Bubblewrap with --overlay-src for local SSH measurements",
    )
    return path


def local_endpoints(stack, root, runtime, env):
    """Three separate sshd instances, pinned test keys and a disposable agent."""

    def key(name):
        dest = root / name
        subprocess.run(["ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-f", dest], check=True)
        return dest

    path = loopback_path(env)
    user = getpass.getuser()
    client = key("client")
    agent = runtime / "agent"
    env["SSH_AUTH_SOCK"] = str(agent)
    stack.enter_context(process(["ssh-agent", "-D", "-a", agent], stdout=subprocess.DEVNULL))
    wait(agent.is_socket)
    subprocess.run(["ssh-add", "-q", client], env=env, check=True)
    for i in range(3):
        folder = root / f"local-{i}"
        folder.mkdir()
        host_key = key(f"server-{i}")
        with socket.socket() as sock:
            sock.bind(("127.0.0.1", 0))
            port = sock.getsockname()[1]
        conf = folder / "sshd.conf"
        conf.write_text(f"""Port {port}
ListenAddress 127.0.0.1
HostKey {host_key}
PidFile {folder}/sshd.pid
AuthorizedKeysFile {client}.pub
PasswordAuthentication no
KbdInteractiveAuthentication no
UsePAM no
SetEnv PATH={path}
AllowTcpForwarding no
X11Forwarding no
""")
        log = stack.enter_context((folder / "sshd.log").open("wb"))
        stack.enter_context(process(["/usr/sbin/sshd", "-D", "-e", "-f", conf], stderr=log))
        wait((folder / "sshd.pid").exists)
        pins = folder / "known_hosts"
        pins.write_text(f"[127.0.0.1]:{port} {host_key.with_suffix('.pub').read_text()}")
        yield f"ssh://{user}@127.0.0.1:{port}", pins


@contextlib.contextmanager
def cluster(directory, binary, hosts=()):
    binary = binary.resolve(strict=True)
    directory.mkdir()
    with contextlib.ExitStack() as stack:
        runtime = Path(stack.enter_context(tempfile.TemporaryDirectory(prefix="sp-r-")))
        controller = directory / "controller"
        control = runtime / "control"
        env = dict(
            os.environ,
            SHARDPACER_STATE_DIR=str(controller),
            SHARDPACER_SERVER=str(control),
        )
        endpoints = (
            [(host, None) for host in hosts]
            if hosts
            else list(local_endpoints(stack, directory, runtime, env))
        )

        def cli(*args):
            r = subprocess.run([binary, *args], env=env, text=True, capture_output=True, check=False)
            if r.returncode:
                raise RuntimeError(f"{args[:2]}: {r.returncode} {r.stderr[-600:]} {r.stdout[-320:]}")
            return r.stdout.strip()

        cli("server", "start")
        stack.callback(cli, "server", "stop")
        for i, (endpoint, pins) in enumerate(endpoints):
            options = ["--known-hosts", pins] if pins else []
            cli(
                "runner",
                "add",
                f"lane-{i}",
                "--ssh",
                endpoint,
                "--slots",
                "1",
                "--binary",
                binary.with_name("launch-runner")
                if hosts and env.get("SHARDPACER_RELEASE_BWRAP_DIR")
                else binary,
                "--state-dir",
                directory / f"runner-{i}",
                *options,
            )
        db = stack.enter_context(
            contextlib.closing(sqlite3.connect(f"file:{controller}/shardpacer.sqlite3?mode=ro", uri=True))
        )
        yield cli, db, control, env


@contextlib.contextmanager
def monitor(mode, binary, control, env):
    stats = {"mode": mode}
    if mode == "closed":
        yield stats
        return
    if mode == "slow":
        with socket.socket(socket.AF_UNIX) as sock:
            sock.settimeout(10)
            sock.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, 2048)
            sock.connect(str(control) + ".status")
            stats["first_bytes"] = len(sock.recv(32))
            require(stats["first_bytes"], "missing first frame")
            yield stats
            poll = select.poll()
            poll.register(sock, select.POLLERR | select.POLLHUP | select.POLLRDHUP)
            require(not poll.poll(0) and sock.recv(1), "slow reader disconnected")
            stats["still_connected"] = True
        return
    require(mode == "monitor", "unknown monitor variant")
    master, slave = pty.openpty()
    try:
        with process(
            [binary, "monitor"],
            env=dict(env, TERM="xterm-256color"),
            stdin=slave,
            stdout=slave,
            stderr=slave,
        ) as child:
            done = threading.Event()
            output = []

            def drain():
                while not done.is_set():
                    if select.select([master], [], [], 0.1)[0]:
                        output.append((time.monotonic_ns(), len(os.read(master, 65536))))

            reader = threading.Thread(target=drain)
            reader.start()
            try:
                wait(lambda: bool(output))
                yield stats
                require(child.poll() is None and len(output) > 1, "inactive terminal")
            finally:
                done.set()
                reader.join()
                stats["terminal_reads"] = output
                os.write(master, b"q")
                child.wait(timeout=5)
    finally:
        os.close(master)
        os.close(slave)


def sample(server, binary, repo, python, mode, size, *, grouped=True, expected_hosts=3):
    cli, db, control, env = server
    root = Path(env["SHARDPACER_STATE_DIR"])
    load = os.getloadavg()
    with monitor(mode, binary, control, env) as observed:
        batch = cli(
            "batch",
            "submit",
            "--repo",
            repo,
            "--snapshot",
            "WORKTREE",
            "--env",
            python,
            "--all",
            *(["--groups-from", repo.parent / "groups.json"] if grouped else []),
        )
        cli("batch", "wait", batch)
        wait(lambda: not db.execute("SELECT COUNT(*) FROM runner_bookings WHERE active").fetchone()[0])
    sql = Path(__file__).with_name("sqlite-paarlauf.sql").read_text()
    raw = json.loads(db.execute(sql, {"batch": batch}).fetchone()[0])
    results = db.execute(
        """SELECT a.test_id,a.attempt_id,r.binding,json_extract(a.start,'$.selector'),
        json_extract(a.start,'$.snapshot_id'),json_extract(a.start,'$.host_id'),
        json_extract(a.start,'$.environment'),json_extract(r.delivery,'$.outcome'),r.durable
        FROM attempts a JOIN winners w USING(attempt_id) JOIN results r USING(attempt_id)
        WHERE a.batch_id=? ORDER BY a.test_id""",
        (batch,),
    ).fetchall()
    require(
        raw["valid_starts"] == size == len(results) == len(raw["starts"])
        and raw["batch_exit_code"] == 0
        and raw["batch_ns"] > 0,
        "missing ACK or timing",
    )
    require(
        len({x[5] for x in results}) == expected_hosts and all(x[7] == "passed" and x[8] for x in results),
        "runner or result missing",
    )
    require(
        len({x[0] for x in results}) == len({x[1] for x in results}) == size,
        "duplicate test",
    )
    artifacts = db.execute(
        """SELECT a.test_id,f.name,f.sha256,f.length FROM attempts a
        JOIN artifact_refs f USING(attempt_id) WHERE a.batch_id=? ORDER BY a.test_id,f.name""",
        (batch,),
    ).fetchall()
    expected = hashlib.sha256(b"B" * 1048576).hexdigest()
    require(
        sum(h == expected and name == "stderr" for _, name, h, _ in artifacts) == 1,
        "stderr mismatch",
    )
    for h, length in {(x[2], x[3]) for x in artifacts}:
        path = root / "objects" / h
        require(path.stat().st_size == length and sha(path) == h, "stored bytes mismatch")
    return {
        "measurement": raw,
        "monitor": observed,
        "receipts": results,
        "artifacts": artifacts,
        "load": [load, os.getloadavg()],
        "machine": platform.node(),
        "binary": sha(binary),
        "plugin": sha(binary.parent.parent / "lib/shardpacer/_shardpacer_pytest.so"),
    }
