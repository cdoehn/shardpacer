"""Paired host-side controls. These latencies have component, not network-batch scope."""
from collections import OrderedDict, Counter
import ctypes
import hashlib
import json
import mmap
import os
from pathlib import Path
import random
import resource
import shutil
import socket
import statistics
import subprocess
import tempfile
import time

from execute import session
from prepare import ROOT,RAM,INPUTS

NODE=json.loads((ROOT/"inputs/nodes.json").read_text())
HOST=socket.gethostname()
RNG=random.Random(3107+sum(map(ord,HOST)))
OUT=ROOT/"raw/components.jsonl"
STATE=ROOT/"work/components"
STATE.mkdir(mode=0o700,exist_ok=True)
SYN=ROOT/"cache"/INPUTS["sha256"]["synth"]
REAL=ROOT/"cache"/INPUTS["sha256"]["real"]


def record(family,tag,rep,**kw):
    with OUT.open("a") as f:
        f.write(json.dumps(dict(host=HOST,family=family,variant=tag,rep=rep,**kw),separators=(",",":"))+"\n")
        f.flush();os.fsync(f.fileno())


def paired(family,variants,fn):
    order=list(variants);RNG.shuffle(order)
    for rep in range(1,6):
        i=(rep-1)%len(order)
        sweep=order[i:]+order[:i]
        if ((rep-1)//len(order))%2:sweep=sweep[::-1]
        for tag in sweep:
            stats=fn(tag)
            record(family,tag,rep,**stats)
    print(family,flush=True)


def setup_pyc(prefix,src,interpreter):
    prefix.mkdir(exist_ok=True,parents=True)
    with tempfile.TemporaryDirectory(dir=STATE) as t:
        session(ROOT,src,Path(t)/"attempt",NODE["synth"][:1],
                dict(bytecode="warm",plugins="minimal",prefix=prefix,python=interpreter,seed=True))


def bytecode():
    prefix=STATE/"pyc"
    setup_pyc(prefix,SYN,ROOT/"env/bin/python")
    files=list(prefix.rglob("*.pyc"))
    regular=[f for f in files if f.name.startswith("spmod") or f.name.startswith("imports_fixture.")]
    rewritten=[f for f in files if f.name.startswith("test_profile.") and "pytest" in f.name]
    assert len(regular)==49 and len(rewritten)==1,(len(regular),len(rewritten))
    def run(tag,diag=False):
        ordinary,rewrite=map(int,tag)
        hide= ([] if ordinary else regular) + ([] if rewrite else rewritten)
        for f in hide:f.rename(f.with_suffix(".park"))
        try:
            with tempfile.TemporaryDirectory(dir=STATE) as tmp:
                area=Path(tmp)/"run";trace=Path(tmp)/"reads"
                options=dict(plugins="minimal",bytecode="warm",prefix=prefix)
                if diag:options["strace"]=trace
                before=resource.getrusage(resource.RUSAGE_CHILDREN);t=time.monotonic()
                result=session(ROOT,SYN,area,NODE["synth"][:4],options)
                elapsed=time.monotonic()-t;after=resource.getrusage(resource.RUSAGE_CHILDREN)
                stats=dict(seconds=elapsed,cpu_s=after.ru_utime+after.ru_stime-before.ru_utime-before.ru_stime,
                           collect_s=result["collect_end"]-result["adapter_import"],ids=result["collected"],regular_files=len(regular),rewrite_files=len(rewritten))
                if diag:
                    lines=[l for l in trace.read_text().splitlines() if "O_RDONLY" in l and " = -1" not in l]
                    stats["read_pyc"]=sum(any(str(f) in l for l in lines) for f in regular)
                    stats["read_rewritten_pyc"]=sum(any(str(f) in l for l in lines) for f in rewritten)
                return stats
        finally:
            for f in hide:f.with_suffix(".park").rename(f)
    paired("bytecode",["00","01","10","11"],run)
    for tag in ["00","01","10","11"]:
        record("bytecode-trace",tag,1,**run(tag,True))
    # Populate the exact disk and tmpfs source paths and the fixed factorial interpreter path.
    if HOST=="elitedesk2":
        subprocess.run([str(ROOT/"env/bin/python"),"-B",str(ROOT/"scripts/environment.py"),"init"],check=True)
        for src in [SYN,RAM/"cache"/INPUTS["sha256"]["synth"]]:
            setup_pyc(ROOT/"cache/pyc",src,ROOT/"test-env/bin/python")


def residency(file):
    with file.open("rb") as f:
        with mmap.mmap(f.fileno(),0,access=mmap.ACCESS_COPY) as m:
            n=(len(m)+mmap.PAGESIZE-1)//mmap.PAGESIZE
            vec=(ctypes.c_ubyte*n)()
            ptr=ctypes.addressof(ctypes.c_ubyte.from_buffer(m))
            rc=ctypes.CDLL(None,use_errno=True).mincore(ctypes.c_void_p(ptr),ctypes.c_size_t(len(m)),vec)
            if rc:raise OSError(ctypes.get_errno(),"mincore")
            return sum(v&1 for v in vec)/n


def pages():
    disk=STATE/"page.bin";ram=RAM/"work"/"component-page.bin"
    for path in (disk,ram):
        with path.open("wb") as w:
            for _ in range(32):w.write(b"p"*(1<<20))
            w.flush();os.fsync(w.fileno())
    def run(tag):
        file=ram if tag=="ram" else disk
        if tag=="cold":
            with file.open("rb") as f:os.posix_fadvise(f.fileno(),0,0,os.POSIX_FADV_DONTNEED)
        else:
            with file.open("rb") as f:hashlib.file_digest(f,"sha256")
        res=residency(file)
        t=time.monotonic()
        with file.open("rb") as f: digest=hashlib.file_digest(f,"sha256").hexdigest()
        return dict(seconds=time.monotonic()-t,resident_before=res,bytes=file.stat().st_size,sha256=digest)
    paired("page-cache",["cold","warm","ram"],run)
    disk.unlink();ram.unlink()


def eviction():
    folder=STATE/"objects";folder.mkdir(exist_ok=True)
    sizes=[(48+i%4*12)*1024 for i in range(36)]
    for i,sz in enumerate(sizes):(folder/str(i)).write_bytes(bytes([i])*sz)
    budget=560*1024
    for workload in ("scan","rotate"):
        requests=([0,1,2,3]*3+list(range(4,36))+[0,1,2,3]*5)*12 if workload=="scan" else list(range(36))*15
        def run(tag):
            resident=OrderedDict();hot=OrderedDict();ghost=OrderedDict()
            bytes_in=hits=evictions=used=0;checksum=0;t=time.monotonic();cpu=time.process_time()
            for k in requests:
                if k in hot:
                    data=hot[k];hot.move_to_end(k);hits+=1
                elif k in resident:
                    data=resident.pop(k);hits+=1
                    (hot if tag=="2q" else resident)[k]=data
                else:
                    data=(folder/str(k)).read_bytes();bytes_in+=len(data);used+=len(data)
                    dst=hot if tag=="2q" and k in ghost else resident
                    ghost.pop(k,None);dst[k]=data
                    while used>budget:
                        pool=resident if resident else hot
                        old,value=pool.popitem(last=False);used-=len(value);evictions+=1
                        if tag=="2q" and pool is resident:
                            ghost[old]=None
                            if len(ghost)>24:ghost.popitem(last=False)
                checksum+=data[0]
            return dict(seconds=time.monotonic()-t,cpu_s=time.process_time()-cpu,hits=hits,requests=len(requests),
                        bytes_read=bytes_in,evictions=evictions,budget=budget,checksum=checksum)
        paired("eviction-"+workload,["lru","2q"],run)


def reference():
    nodes=NODE["real"]
    def run(tag):
        with tempfile.TemporaryDirectory(dir=STATE) as tmp:
            t=time.monotonic()
            opt=dict(bytecode="off",plugins="minimal")
            if tag=="xdist2":opt["xdist"]=2
            result=session(ROOT,REAL,Path(tmp)/"run",nodes,opt)
            return dict(seconds=time.monotonic()-t,nodes=len(result["reports"]),
                        digest=hashlib.sha256(json.dumps(sorted(result["reports"])).encode()).hexdigest())
    paired("pytest-reference",["pytest","xdist2"],run)


if __name__=="__main__":
    import sys
    for name in sys.argv[1:] or ["bytecode","pages","eviction","reference"]:
        globals()[name]()
