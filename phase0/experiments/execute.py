"""Trusted study driver. Fresh interpreter and private writable area per session."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import resource
import shutil
import signal
import subprocess
import tempfile
import time

WRITE = "write-file,remove-dir,remove-file,make-char,make-dir,make-reg,make-sock,make-fifo,make-block,make-sym,refer,truncate"


def sandbox(writable):
    return ["setpriv", "--no-new-privs", "--landlock-access", "fs:"+WRITE,
            "--landlock-rule", "path-beneath:"+WRITE+":"+str(writable),
            "--landlock-rule", "path-beneath:write-file,truncate:/dev/null"]


def session(root, snapshot, area, nodes, opts):
    area.mkdir(mode=0o700)
    for name in ("tmp","home","artifact"):
        (area/name).mkdir()
    trace = area / "events.json"
    real = (snapshot/"conftest.py").exists()
    env = {"PATH":str(root/"env/bin")+":/usr/bin:/bin", "LC_ALL":"C.UTF-8",
           "HOME":str(area/"home"), "TMPDIR":str(area/"tmp"),"XDG_CACHE_HOME":str(area/"home"),
           "PYTHONPATH":os.pathsep.join(map(str,[root/"scripts",snapshot,snapshot/"src",snapshot/"tests",snapshot/"tools"])),
           "SP_ART":str(area/"artifact"),"SP_TRACE":str(trace),"PYTHONHASHSEED":"0"}
    if opts["plugins"] != "auto":
        env["PYTEST_DISABLE_PLUGIN_AUTOLOAD"] = "1"
    mode=opts["bytecode"].split(":")[0]
    if mode == "off":
        # Fresh snapshot source contains no .pyc. System/stdlib bytecode is held constant.
        env["PYTHONDONTWRITEBYTECODE"]="1"
    elif mode == "cold":
        env["PYTHONPYCACHEPREFIX"]=str(area/"bytecode")
    else:
        env["PYTHONPYCACHEPREFIX"]=str(opts.get("prefix",root/"cache"/"pyc"))
        env["PYTHONDONTWRITEBYTECODE"]="1"
    interpreter=opts.get("python",root/("test-env" if opts["bytecode"].endswith(":factor") else "env")/"bin/python")
    protect=sandbox(area)
    if opts.get("seed"):
        env.pop("PYTHONDONTWRITEBYTECODE",None)
        protect += ["--landlock-rule","path-beneath:"+WRITE+":"+str(opts["prefix"])]
    cmd = protect + [str(interpreter),"-m","pytest","-o","addopts=",
            "-p","no:cacheprovider","-p","adapter","--basetemp",str(area/"tmp"/"pytest"),"-q","--tb=short"]
    if real:
        cmd += ["-p","no:verification_support.pytest_backend"]
    if opts["plugins"] == "explicit":
        cmd += ["-p","xdist.plugin","-p","xdist.looponfail"]
    if opts.get("xdist"):
        cmd += ["-p","xdist.plugin","-n",str(opts["xdist"])]
    cmd += nodes
    if opts.get("strace"):
        cmd=["strace","-f","-qq","-e","trace=openat","-o",str(opts["strace"]),*cmd]
    t=time.monotonic()
    proc=subprocess.Popen(cmd,cwd=snapshot,env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,start_new_session=True)
    try:
        log=proc.communicate(timeout=150)[0]
    finally:
        try:
            os.killpg(proc.pid,signal.SIGKILL)
        except ProcessLookupError:
            pass
    oracle = opts["plugins"] == "oracle"
    if not trace.exists() or proc.returncode not in ((0,1) if oracle else (0,)):
        raise RuntimeError(f"pytest rc={proc.returncode} {log[-3500:].decode(errors='replace')}")
    result=json.loads(trace.read_text())
    actual=result["reports"]
    if oracle:
        expected = json.loads((snapshot/"study-oracle.json").read_text())
        observed = {n:{phase:value[0] for phase,value in phases.items()} for n,phases in actual.items()}
        assert observed == {n:expected[n]["phases"] for n in nodes}
        assert result.get("xfail",{}) == {n:expected[n]["xfail"] for n in nodes if "xfail" in expected[n]}
        assert proc.returncode == int(any("failed" in phases.values() for phases in observed.values()))
    elif len(actual)!=len(nodes) or set(actual)!=set(nodes) or any(set(p)!= {"setup","call","teardown"} or any(v[0]!="passed" for v in p.values()) for p in actual.values()):
        raise RuntimeError(f"unexpected outcomes for {nodes}: {actual}")
    result["start"]=t
    result["process_end"]=time.monotonic()
    return result


def main():
    p=argparse.ArgumentParser()
    p.add_argument("root",type=Path);p.add_argument("snapshot",type=Path);p.add_argument("area",type=Path)
    p.add_argument("group",type=int);p.add_argument("plugins");p.add_argument("bytecode")
    p.add_argument("nodes",nargs="+")
    a=p.parse_args()
    opts={"plugins":a.plugins,"bytecode":a.bytecode}
    for i in range(0,len(a.nodes),a.group):
        t=time.monotonic()
        before=resource.getrusage(resource.RUSAGE_CHILDREN)
        area=a.area/str(i)
        rec=session(a.root,a.snapshot,area,a.nodes[i:i+a.group],opts)
        artifacts=[]
        with (area/"artifact.bin").open("wb") as stream:
            for file in sorted((area/"artifact").iterdir()):
                data=file.read_bytes()
                artifacts.append([file.name,len(data),hashlib.sha256(data).hexdigest()])
                stream.write(data)
        rec["artifacts"]=artifacts
        used=resource.getrusage(resource.RUSAGE_CHILDREN)
        output={"sessions":[rec],"driver_s":time.monotonic()-t,
                "cpu_s":used.ru_utime+used.ru_stime-before.ru_utime-before.ru_stime,
                "peak_child_rss_kb":used.ru_maxrss,"minor_faults":used.ru_minflt-before.ru_minflt,
                "major_faults":used.ru_majflt-before.ru_majflt,"in_blocks":used.ru_inblock-before.ru_inblock,
                "out_blocks":used.ru_oublock-before.ru_oublock}
        (area/"result.json").write_text(json.dumps(output,separators=(",",":")))
        print("DONE",flush=True)
        if __import__("sys").stdin.readline().strip()!="ACK":
            raise RuntimeError("result still pending; retaining workspace")
        t=time.monotonic()
        shutil.rmtree(area)
        print(f"CLEAN {time.monotonic()-t:.9f}",flush=True)


if __name__=="__main__":
    main()
