"""Verify snapshots, materialize warm states and collect authoritative pytest node IDs."""
import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import socket
import subprocess
import sys
import tarfile
import tempfile
import time

from execute import sandbox

ROOT = Path(__file__).resolve().parents[1]
RAM = Path("/dev/shm") / ROOT.name
INPUTS = json.loads((ROOT/"inputs/inputs.json").read_text())


def sha(file):
    with file.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def prepare():
    RAM.mkdir(mode=0o700,exist_ok=True)
    (RAM/"cache").mkdir(exist_ok=True)
    (RAM/"work").mkdir(exist_ok=True)
    nodes={}
    envbin=ROOT/"env/bin/python"
    for name,digest in INPUTS["sha256"].items():
        file=ROOT/"inputs"/(name+".tar")
        assert sha(file)==digest
        for parent in (ROOT/"cache",RAM/"cache"):
            dest=parent/digest
            if (dest/".verified").exists():
                continue
            with tempfile.TemporaryDirectory(dir=parent) as temp:
                staging=Path(temp)/"unpacked"
                staging.mkdir()
                with tarfile.open(file) as archive:
                    archive.extractall(staging,filter="data")
                (staging/".verified").write_text(digest)
                staging.rename(dest)
        src=ROOT/"cache"/digest
        if name=="revision":
            continue
        tests=["tests/test_canonical.py","tests/test_json_reader.py"] if name=="real" else ["test_profile.py"]
        with tempfile.TemporaryDirectory(dir=ROOT/"work") as tmp:
            w=Path(tmp); trace=w/"collection.json"
            env={"PATH":"/usr/bin:/bin","HOME":tmp,"TMPDIR":tmp,"PYTHONHASHSEED":"0","LC_ALL":"C.UTF-8",
                 "PYTHONDONTWRITEBYTECODE":"1","PYTEST_DISABLE_PLUGIN_AUTOLOAD":"1","SP_TRACE":str(trace),
                 "PYTHONPATH":os.pathsep.join(map(str,[ROOT/"scripts",src,src/"src",src/"tests",src/"tools"]))}
            cmd=[*sandbox(w),str(envbin),"-m","pytest","-o","addopts=","-p","no:cacheprovider","-p","adapter","--collect-only","-q",*tests]
            if name == "real":
                cmd[cmd.index("-m")+2:cmd.index("-m")+2] = ["-p","no:verification_support.pytest_backend"]
            proc=subprocess.run(cmd,cwd=src,env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT)
            if proc.returncode:
                raise RuntimeError(proc.stdout.decode()[-4000:])
            nodes[name]=json.loads(trace.read_text())["collected"]
            assert len(nodes[name])==len(set(nodes[name]))>0
    (ROOT/"inputs/nodes.json").write_text(json.dumps(nodes,indent=2))
    host={"host":socket.gethostname(),"utc":time.strftime("%FT%TZ",time.gmtime()),"uid":os.getuid(),
          "kernel":platform.release(),"python":sys.version,"cpuinfo":subprocess.check_output(["lscpu","-J"],text=True),
          "mounts":subprocess.check_output(["df","-T",str(ROOT),str(RAM)],text=True),
          "memory":Path("/proc/meminfo").read_text(),"load":os.getloadavg(),"packages":(ROOT/"packages.txt").read_text().splitlines(),
          "wheel_sha256":(ROOT/"wheels.sha256").read_text().splitlines(),"inputs":INPUTS,"nodes":nodes}
    (ROOT/"raw/host.json").write_text(json.dumps(host,indent=2)+"\n")
    print(socket.gethostname(),{k:len(v) for k,v in nodes.items()})


if __name__=="__main__":
    prepare()
