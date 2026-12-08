"""Profiling, suite-level reference, scoped memory pressure and source revision controls."""
import collections
import hashlib
import json
import os
from pathlib import Path
import re
import resource
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
import tarfile
import io

from execute import sandbox,session

ROOT=Path(__file__).resolve().parents[1]
RAM=Path("/dev/shm")/ROOT.name


def build_tar(key, files):
    dest=ROOT/"inputs"/(key+".tar")
    with tarfile.open(dest,"w") as archive:
        for name,value in files.items():
            b=value.encode();item=tarfile.TarInfo(name);item.size=len(b);item.mode=0o644
            archive.addfile(item,io.BytesIO(b))
    return hashlib.sha256(dest.read_bytes()).hexdigest()


def pressure(mode):
    # All charges and all disposable files are confined to the systemd user unit.
    parent=(RAM if mode=="ram" else ROOT)/"work"
    with tempfile.TemporaryDirectory(dir=parent) as tmp:
        path=Path(tmp)/"source";block=b"s"*(1024*1024)
        with path.open("wb") as w:
            for _ in range(72):w.write(block)
            w.flush();os.fsync(w.fileno())
        cg=Path("/sys/fs/cgroup")/Path("/proc/self/cgroup").read_text().strip().split("::")[1].lstrip("/")
        assert (cg/"memory.max").read_text().strip()==str(192*1024*1024)
        t=time.monotonic();buf=bytearray(88*1024*1024)
        with path.open("rb") as f:dig=hashlib.file_digest(f,"sha256").hexdigest()
        assert len(buf)==88*1024*1024
        print(json.dumps(dict(seconds=time.monotonic()-t,digest=dig,peak_bytes=int((cg/"memory.peak").read_text()),
                              events=(cg/"memory.events").read_text(),limit=192*1024*1024,swap=(cg/"memory.swap.current").read_text().strip())))


def run_pressure():
    from extra import save
    for rep in range(1,6):
        for mode in (["disk","ram"] if rep%2 else ["ram","disk"]):
            cmd=["systemd-run","--user","--pipe","--wait","--quiet","--collect","-p","MemoryMax=192M","-p","MemorySwapMax=0",
                 str(ROOT/"env/bin/python"),"-B",__file__,"pressure",mode]
            p=subprocess.run(cmd,capture_output=True,text=True)
            if p.returncode:
                save("memory-budget",mode,rep,available=False,returncode=p.returncode,error=p.stderr[-300:])
                return
            save("memory-budget",mode,rep,available=True,**json.loads(p.stdout))


def variants():
    from extra import save
    tests="""import os
import hashlib
import pytest
from pathlib import Path
from version import VERSION
@pytest.mark.parametrize("version",[VERSION])
def test_revision(version):
    assert (Path(__file__).with_name("revision")).read_text().strip() == str(version)
@pytest.mark.parametrize("i", range(6))
def test_sync(i,tmp_path):
    payload=bytes([i])*4096
    for j in range(64):
        with (tmp_path/str(j)).open("wb") as f:
            f.write(payload)
            f.flush()
            os.fsync(f.fileno())
    assert sum(p.stat().st_size for p in tmp_path.iterdir())==len(payload)*64
@pytest.mark.parametrize("i", range(6))
def test_long(i):
    data=hashlib.pbkdf2_hmac("sha256",bytes([i]),b"cpu",1400000+i*80000)
    assert len(data)==32
"""
    versions={}
    for v in (1,2):
        versions[v]=build_tar(f"heavy{v}",{"pytest.ini":"[pytest]\n","test_heavy.py":tests,"version.py":f"VERSION={v}\n","revision":str(v)})
    from campaign import read_run,BASE
    def run(label,nodes,snap,ws,hosts,block=1):
        m=ROOT/"inputs"/(label+".list");m.write_text("\n".join(nodes)+"\n")
        cmd=[str(ROOT/"pacer"),"server",str(ROOT),label,f"heavy{snap}",str(m),",".join(hosts),str(block),str(block),"disk",ws,"shared","0","normal","mux","minimal","off"]
        subprocess.run(cmd,check=True,stdout=subprocess.DEVNULL)
        return read_run(label,BASE,nodes)
    for rep in range(1,6):
        # Use a unique logical version pair per repetition, then return to the first.
        for v in (1,2):
            versions[v]=build_tar(f"heavy{v}",{"pytest.ini":"[pytest]\n","test_heavy.py":tests,"version.py":f"VERSION={v}\n","revision":str(v),"repeat":str(rep)})
        for stage,v in enumerate((1,2,1)):
            data=run(f"version-{rep}-{stage}",[f"test_heavy.py::test_revision[{v}]"],v,"disk",["elitedesk1"])
            save("revision",["A-cold","B-cold","A-hit"][stage],rep,digest=versions[v],**data)
            assert bool(data["input_bytes"])==(stage<2)
    for tag in ("sync","long"):
        nodes=[f"test_heavy.py::test_{tag}[{i}]" for i in range(6)]
        # Warm the three target caches before measuring the two filesystem modes.
        for idx,h in enumerate(("elitedesk","elitedesk1","elitedesk2")):
            run(f"heavywarm-{tag}-{idx}",nodes[:1],1,"disk",[h])
        for rep in range(1,6):
            for ws in (["disk","ram"] if rep%2 else ["ram","disk"]):
                data=run(f"heavy-{tag}-{ws}-{rep}",nodes,1,ws,["elitedesk","elitedesk1","elitedesk2"],2)
                save("heavy-"+tag,ws,rep,**data)


def profiling():
    from extra import save
    from prepare import INPUTS
    src=ROOT/"cache"/INPUTS["sha256"]["synth"]
    nodes=json.loads((ROOT/"inputs/nodes.json").read_text())["synth"][:4]
    for rep in range(1,6):
        for mode in (["plain","trace"] if rep%2 else ["trace","plain"]):
            with tempfile.TemporaryDirectory(dir=ROOT/"work") as d:
                tmp=Path(d);opts={"plugins":"minimal","bytecode":"off"}
                if mode=="trace":opts["strace"]=tmp/"strace"
                t=time.monotonic();result=session(ROOT,src,tmp/"attempt",nodes,opts)
                elapsed=time.monotonic()-t
                save("profiling-overhead",mode,rep,seconds=elapsed,passed=len(result["reports"]),
                     syscalls=len((tmp/"strace").read_text().splitlines()) if mode=="trace" else None)
    with tempfile.TemporaryDirectory(dir=ROOT/"work") as d:
        area=Path(d);env={"PATH":"/usr/bin:/bin","HOME":d,"TMPDIR":d,"LC_ALL":"C.UTF-8",
                           "PYTHONDONTWRITEBYTECODE":"1","PYTEST_DISABLE_PLUGIN_AUTOLOAD":"1","PYTHONPATH":str(src)}
        cmd=sandbox(area)+[str(ROOT/"env/bin/python"),"-X","importtime","-m","cProfile","-o",str(area/"python.prof"),"-m","pytest","-o","addopts=","-p","no:cacheprovider","-q",*nodes]
        r=subprocess.run(cmd,cwd=src,env=env,capture_output=True,text=True);assert r.returncode==0,r.stderr[-600:]
        imp=[v for v in r.stderr.splitlines() if v.startswith("import time:")]
        (ROOT/"raw/importtime.txt").write_text("\n".join(imp)+"\n")
        import pstats
        with (ROOT/"raw/python-profile.txt").open("w") as f:pstats.Stats(str(area/"python.prof"),stream=f).strip_dirs().sort_stats("cumulative").print_stats(35)
    # Driver resource totals include its SSH children on the controller, runner child CPU is separate.
    with tempfile.TemporaryDirectory(dir=ROOT/"work") as d:
        manifest=Path(d)/"list";manifest.write_text("\n".join(nodes)+"\n")
        args=[str(ROOT/"pacer"),"server",str(ROOT),"resource-profile","synth",str(manifest),"elitedesk,elitedesk1,elitedesk2","1","1","disk","disk","shared","0","normal","mux","minimal","off"]
        before=resource.getrusage(resource.RUSAGE_CHILDREN);t=time.monotonic()
        subprocess.run(args,check=True,stdout=subprocess.DEVNULL)
        after=resource.getrusage(resource.RUSAGE_CHILDREN)
        save("controller","rust-ssh",1,seconds=time.monotonic()-t,user_s=after.ru_utime-before.ru_utime,
             system_s=after.ru_stime-before.ru_stime,minor_faults=after.ru_minflt-before.ru_minflt,major_faults=after.ru_majflt-before.ru_majflt,
             voluntary_ctx=after.ru_nvcsw-before.ru_nvcsw,involuntary_ctx=after.ru_nivcsw-before.ru_nivcsw)


if __name__=="__main__":
    if len(sys.argv)>1 and sys.argv[1]=="pressure":pressure(sys.argv[2])
    else:
        for fn in (variants,profiling,run_pressure):
            fn();print(fn.__name__,flush=True)
