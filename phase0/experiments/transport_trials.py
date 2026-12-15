"""SSH file paths and server-side SQLite commit policies with verified required artifacts."""
import concurrent.futures
import hashlib
import json
import os
from pathlib import Path
import queue
import resource
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time

ROOT=Path(__file__).resolve().parents[1]
RAM=Path("/dev/shm")/ROOT.name


def receive(mode,n):
    t=time.monotonic();h=hashlib.sha256()
    with tempfile.TemporaryDirectory(dir=RAM/"work") as tmp, tempfile.TemporaryDirectory(dir=ROOT/"work") as stage:
        final=Path(tmp)/"data";dest=Path(stage)/"staging" if mode=="staged" else final
        with dest.open("wb") as w:
            remaining=n
            while remaining:
                b=sys.stdin.buffer.read(min(131072,remaining))
                if not b: raise EOFError()
                w.write(b);remaining-=len(b)
        if mode=="staged":shutil.copyfile(dest,final)
        with final.open("rb") as f: digest=hashlib.file_digest(f,"sha256").hexdigest()
        ru=resource.getrusage(resource.RUSAGE_SELF)
        print(json.dumps(dict(digest=digest,peer_s=time.monotonic()-t,in_blocks=ru.ru_inblock,out_blocks=ru.ru_oublock)),flush=True)
        assert sys.stdin.buffer.readline()==b"ACK\n"


def produce(cap,n,size):
    slots=threading.Semaphore(cap)
    pipe=queue.Queue(maxsize=cap)
    def writer():
        for _ in range(n):
            i,blob,digest=pipe.get()
            sys.stdout.buffer.write(f"{i} {len(blob)} {digest}\n".encode())
            sys.stdout.buffer.write(blob);sys.stdout.buffer.flush()
    def reader():
        for _ in range(n):
            assert sys.stdin.buffer.readline()==b"ACK\n"
            slots.release()
    wt=threading.Thread(target=writer);rt=threading.Thread(target=reader)
    wt.start();rt.start()
    for i in range(n):
        slots.acquire()
        seed=hashlib.pbkdf2_hmac("sha256",bytes([i]),b"result-work",34000)
        blob=(seed*((size+31)//32))[:size]
        pipe.put((i,blob,hashlib.sha256(blob).hexdigest()))
    wt.join();rt.join()


def run():
    from extra import save
    from learning import ssh
    data={n:hashlib.shake_256(b"input").digest(n) for n in (256*1024,8*1024*1024)}
    for size,blob in data.items():
        expected=hashlib.sha256(blob).hexdigest()
        for rep in range(1,6):
            for mode in (["direct","staged"] if rep%2 else ["staged","direct"]):
                t=time.monotonic()
                cmd=ssh("elitedesk1")+[str(ROOT/"env/bin/python"),"-B",str(ROOT/"scripts/transport_trials.py"),"receive",mode,str(size)]
                p=subprocess.Popen(cmd,stdin=subprocess.PIPE,stdout=subprocess.PIPE)
                p.stdin.write(blob);p.stdin.flush()
                row=json.loads(p.stdout.readline());assert row["digest"]==expected
                done=time.monotonic()-t
                p.stdin.write(b"ACK\n");p.stdin.close();assert p.wait()==0
                save("stream-"+str(size),mode,rep,seconds=done,cleanup_end_s=time.monotonic()-t,bytes=size,**row)
    for size in (4096,2*1024*1024):
        modes=["serial","async","bundle","earlymeta"]
        for rep in range(1,6):
            order=modes[(rep-1)%4:]+modes[:(rep-1)%4]
            for mode in order:
                cap=1 if mode=="serial" else 3
                n=9
                expected=[hashlib.sha256((hashlib.pbkdf2_hmac("sha256",bytes([i]),b"result-work",34000)*((size+31)//32))[:size]).hexdigest() for i in range(n)]
                with tempfile.TemporaryDirectory(dir=ROOT/"work") as tmp:
                    path=Path(tmp)/"result.sqlite";db=sqlite3.connect(path)
                    db.execute("PRAGMA journal_mode=WAL");db.execute("PRAGMA synchronous=FULL")
                    db.execute("CREATE TABLE result (id INTEGER PRIMARY KEY,digest TEXT,payload BLOB)")
                    db.execute("CREATE TABLE meta (id INTEGER PRIMARY KEY,digest TEXT)");db.commit()
                    cmd=ssh("elitedesk2")+[str(ROOT/"env/bin/python"),"-B",str(ROOT/"scripts/transport_trials.py"),"produce",str(cap),str(n),str(size)]
                    t=time.monotonic();p=subprocess.Popen(cmd,stdin=subprocess.PIPE,stdout=subprocess.PIPE)
                    count=0;lat=[];first_meta=None;commit_s=0.
                    for idx in range(n):
                        name,amount,digest=p.stdout.readline().decode().split()
                        assert int(name)==idx and int(amount)==size and digest==expected[idx]
                        if mode=="earlymeta":
                            db.execute("INSERT INTO meta VALUES (?,?)",(idx,digest));db.commit()
                            if first_meta is None:first_meta=time.monotonic()-t
                        blob=p.stdout.read(size);assert len(blob)==size and hashlib.sha256(blob).hexdigest()==digest
                        db.execute("INSERT INTO result VALUES (?,?,?)",(idx,digest,blob));count+=1
                        if mode!="bundle" or count==cap or idx+1==n:
                            tick=time.monotonic();db.commit();commit_s+=time.monotonic()-tick
                            checkpoint=time.monotonic()-t
                            lat.extend([checkpoint]*count)
                            if first_meta is None:first_meta=checkpoint
                            p.stdin.write(b"ACK\n"*count);p.stdin.flush();count=0
                    p.stdin.close();assert p.wait()==0
                    complete=time.monotonic()-t
                    db.close()
                    with sqlite3.connect(path) as check:
                        recovered=[hashlib.sha256(payload).hexdigest() for _,payload in check.execute("SELECT id,payload FROM result ORDER BY id")]
                    assert recovered==expected
                    save("results-"+str(size),mode,rep,seconds=lat[-1],cleanup_end_s=complete,first_meta_s=first_meta,
                         first_artifact_s=lat[0],commits_s=commit_s,acks=lat,bytes=size*n,results=n)


if __name__=="__main__":
    if len(sys.argv)==1:run()
    elif sys.argv[1]=="receive":receive(sys.argv[2],int(sys.argv[3]))
    else:produce(*map(int,sys.argv[2:]))
