"""One-GiB disk/RAM tier under turnover and bytecode invalidation at real file paths."""
from collections import OrderedDict
import hashlib
import json
import os
from pathlib import Path
import py_compile
import shutil
import subprocess
import tempfile
import time

from extra import ROOT,save

MIB=1024**2
RAM=Path("/dev/shm")/ROOT.name/"work"


def tier():
    cap=1024*MIB; size=32*MIB
    seq=[*range(32),*range(8),*range(32,40),*range(8)]
    assert shutil.disk_usage(RAM).free>2*cap and shutil.disk_usage(ROOT).free>3*cap
    assert int(next(s.split()[1] for s in Path("/proc/meminfo").read_text().splitlines() if s.startswith("MemAvailable:")))*1024>4*cap
    with tempfile.TemporaryDirectory(dir=ROOT/"work") as d:
        disk=Path(d); hashes=[]
        for i in range(40):
            file=disk/str(i);block=bytes([i])*MIB;h=hashlib.sha256()
            with file.open("wb") as stream:
                for _ in range(32):stream.write(block);h.update(block)
                stream.flush();os.fsync(stream.fileno())
            hashes.append(h.hexdigest())
        # All backing objects already reside in the Linux page cache after the warm-up.
        for i in range(40):
            with (disk/str(i)).open("rb") as f:assert hashlib.file_digest(f,"sha256").hexdigest()==hashes[i]
        for rep in range(1,6):
            for mode in (["disk","ram"] if rep%2 else ["ram","disk"]):
                with tempfile.TemporaryDirectory(dir=RAM) as sh:
                    ram=Path(sh);resident=OrderedDict();hits=copied=evicts=peak=0
                    started=time.monotonic();population=0.
                    for i in seq:
                        file=disk/str(i)
                        if mode=="ram":
                            if i in resident:
                                hits+=1;resident.move_to_end(i)
                            else:
                                if len(resident)*size>=cap:
                                    old,_=resident.popitem(last=False);(ram/str(old)).unlink();evicts+=1
                                t=time.monotonic();shutil.copyfile(file,ram/str(i));population+=time.monotonic()-t
                                copied+=size;resident[i]=True
                            file=ram/str(i);peak=max(peak,len(resident)*size)
                        with file.open("rb") as stream:assert hashlib.file_digest(stream,"sha256").hexdigest()==hashes[i]
                    save("tier-gib",mode,rep,seconds=time.monotonic()-started,hits=hits,evictions=evicts,
                         populate_s=population,copy_bytes=copied,peak_bytes=peak,budget=cap,reads=len(seq),bytes=len(seq)*size)


def invalidation():
    script="""import json,sys
from pathlib import Path
source=Path(sys.argv[1])/'sample.py'
compiled=[]
def observe(event,args):
    if event=='compile' and args[1]==str(source): compiled.append(args[1])
sys.addaudithook(observe)
sys.path.insert(0,str(source.parent))
import sample
assert sample.VALUE==147
print(json.dumps({'compiled':len(compiled),'version':sys.version.split()[0]}))"""
    with tempfile.TemporaryDirectory(dir=ROOT/"work") as temp:
        area=Path(temp);first=area/"a";other=area/"b";first.mkdir();other.mkdir()
        one=first/"sample.py";two=other/"sample.py"
        one.write_text("VALUE=147\n");shutil.copy2(one,two)
        cache=Path(py_compile.compile(str(one),doraise=True));original=cache.read_bytes()
        for rep in range(1,6):
            for tag in ("hit","new-path","invalid-header","optimization"):
                cache.write_bytes(b"bad!"+original[4:] if tag=="invalid-header" else original)
                path=other if tag=="new-path" else first
                command=[str(ROOT/"env/bin/python"),"-I","-B"]
                if tag=="optimization":command.append("-O")
                cmd=command+["-c",script,str(path)]
                t=time.monotonic();r=json.loads(subprocess.check_output(cmd,text=True))
                assert r["compiled"]==int(tag!="hit"),(tag,r)
                save("pyc-validity",tag,rep,seconds=time.monotonic()-t,**r)


if __name__=="__main__":
    invalidation()
    tier()
