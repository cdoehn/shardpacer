"""Distributed scheduling calibration, focus, learning and speculative trial controls."""
import csv
import hashlib
import itertools
import json
import os
from pathlib import Path
import random
import statistics
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor

from campaign import ROOT,BASE,HOSTS,selection,read_run
from learning import Attempt,threshold

OUT=ROOT/"raw/extra.jsonl"
MIX=[*selection("short")[:3],*selection("cpu")[:3],*selection("files")[:2],*selection("artifact")[:2]]


def save(family,tag,rep,**kw):
    with OUT.open("a") as f:
        f.write(json.dumps(dict(family=family,variant=tag,rep=rep,**kw),separators=(",",":"))+"\n")
        f.flush();os.fsync(f.fileno())


def batch(label,nodes,hosts,policy=None,matrix=None):
    f=ROOT/"inputs"/(label+".list");f.write_text("\n".join(nodes)+"\n")
    env=os.environ.copy()
    if policy:env.update(SP_STUDY_POLICY=policy,SP_STUDY_MATRIX=str(matrix))
    cmd=[str(ROOT/"pacer"),"server",str(ROOT),label,"synth",str(f),",".join(hosts),"1","1","disk","disk","shared","0","normal","mux","minimal","off"]
    subprocess.run(cmd,env=env,check=True,stdout=subprocess.DEVNULL,timeout=140)
    return read_run(label,BASE,nodes)


def matrix_file(name,nodes,costs):
    path=ROOT/"inputs"/(name+".costs")
    content="".join("\t".join(map(str,[n,*costs[n],2*1024*1024 if "::test_artifact" in n else 0]))+"\n" for n in nodes)
    path.write_text(content)
    (ROOT/"raw"/(name+"-matrix.tsv")).write_text(content)
    return path


def scheduling():
    hist={n:{h:[] for h in HOSTS} for n in MIX}
    for rep in range(1,6):
        order=HOSTS[rep%3:]+HOSTS[:rep%3]
        for host in order:
            label=f"matrix-{host}-{rep}"
            stats=batch(label,MIX,[host])
            with (ROOT/"raw/batches"/label/"blocks.tsv").open() as f:
                for block in csv.DictReader(f,delimiter="\t"):
                    path=ROOT/"raw/batches"/label/(block["block"]+"-0.json")
                    node=next(iter(json.loads(path.read_text())["sessions"][0]["reports"]))
                    hist[node][host].append(float(block["end"])-float(block["stage_start"]))
            save("calibration",host,rep,**stats)
    costs={n:[statistics.median(hist[n][h]) for h in HOSTS] for n in MIX}
    mat=matrix_file("calibration",MIX,costs)
    modes=["round","greedy","local","solver","longfirst","smooth"]
    for rep in range(1,6):
        order=modes[rep-1:]+modes[:rep-1]
        for mode in order:
            label=f"plan-{mode}-r{rep}"
            stats=batch(label,MIX,HOSTS,mode,mat)
            pred,peak,sz=(ROOT/"raw"/(label+".prediction")).read_text().split()
            save("planning",mode,rep,predicted=float(pred),eta_error_s=stats["ack_s"]-float(pred),predicted_peak_250ms=int(peak),
                 predicted_bytes_250ms=int(sz),**stats)
    # A single queued block fits on any runner. Give all variants the identical initial
    # state (one empty disk cache, two verified hits); stable artificial 2ms CPU advantage.
    n=selection("short")[:1]
    dig=json.loads((ROOT/"inputs/inputs.json").read_text())["sha256"]["synth"]
    from learning import ssh
    h=HOSTS[0];active=ROOT/"cache"/dig
    backup=ROOT/"work"/("cache-placement-backup-"+dig)
    if backup.exists():raise RuntimeError("unrestored cache state")
    active.rename(backup)
    try:
        # Measure actual miss and hit transfer penalties using this same single block.
        deltas=[]
        for i in range(5):
            cold=batch(f"placecal-cold-{i}",n,[h]);shutil_remove_snapshot(active,dig)
            warm=batch(f"placecal-warm-{i}",n,[HOSTS[1]])
            deltas.append(cold["ack_s"]-warm["ack_s"])
        penalty=max(0.,statistics.median(deltas))
        for rep in range(1,6):
            order=["fastest","cached"] if rep%2 else ["cached","fastest"]
            for mode in order:
                row=[.25,.252,.255]
                if mode=="cached":row[0]+=penalty
                mat=matrix_file("placement-"+mode,n,{n[0]:row})
                label=f"place-{mode}-r{rep}"
                stats=batch(label,n,HOSTS,mode,mat)
                save("placement",mode,rep,calibrated_penalty_s=penalty,paired_calibration=deltas,**stats)
                if active.exists():shutil_remove_snapshot(active,dig)
    finally:
        if active.exists():shutil_remove_snapshot(active,dig)
        backup.rename(active)


def shutil_remove_snapshot(path,digest):
    import shutil
    assert path==ROOT/"cache"/digest and (path/".verified").read_text()==digest
    shutil.rmtree(path)


def hot():
    # Keep event samples for quantiles; repetitions use separate Rust processes.
    for rep in range(1,6):
        for n in (128,512,2048):
            text=subprocess.check_output([ROOT/"policies","hot",str(n)],text=True)
            for line in text.splitlines():
                mode,count,ns,checksum,events=line.split("\t")
                ev=json.loads(events)
                save("dispatch-"+count,mode,rep,seconds=int(ns)/1e9,events_ns=ev,checksum=int(checksum))


def durable(key,value):
    import sqlite3
    with sqlite3.connect(ROOT/"raw/behavior.sqlite") as db:
        db.execute("PRAGMA synchronous=FULL")
        db.execute("CREATE TABLE IF NOT EXISTS logical (id TEXT PRIMARY KEY, outcome TEXT NOT NULL)")
        db.execute("INSERT INTO logical VALUES (?,?) ON CONFLICT(id) DO NOTHING",(key,value))
        assert db.execute("SELECT outcome FROM logical WHERE id=?",(key,)).fetchone()==(value,)
        db.commit()


def learning():
    dur=[.075,.15,.25]
    for rep in range(1,6):
        for mode in (["single","serial","parallel"] if rep%2 else ["parallel","serial","single"]):
            t=time.monotonic();done=[];first=None
            if mode=="parallel":
                jobs=[Attempt(h,d) for h,d in zip(HOSTS,dur)]
                for job in jobs:
                    done.append(job.finish())
                    if first is None:durable(f"learn-{mode}-{rep}","passed");first=time.monotonic()-t
            else:
                for h,d in list(zip(HOSTS,dur))[:1 if mode=="single" else 3]:
                    done.append(Attempt(h,d).finish())
                    if first is None:durable(f"learn-{mode}-{rep}","passed");first=time.monotonic()-t
            save("learning",mode,rep,seconds=first,all_s=time.monotonic()-t,coverage=len(done),
                 slot_s=sum(x["elapsed"] for x in done),logical=1,attempts=done)
        save("timeout","short",rep,**threshold(.25))


def copies():
    done={(x["family"],x["variant"],x["rep"]) for x in map(json.loads,OUT.read_text().splitlines())}
    for profile,original in [("straggler",.70),("even",.24)]:
        modes=["no","copy1","copy2","restart"]
        for rep in range(1,6):
            order=modes[(rep-1)%4:]+modes[:(rep-1)%4]
            for mode in order:
                if ("copies-"+profile,mode,rep) in done:continue
                t=time.monotonic();jobs=[Attempt(HOSTS[1],original)];results=[];first=None
                time.sleep(.075)
                if mode=="restart":results.append(jobs.pop().finish(cancel=True))
                if mode!="no":jobs.append(Attempt(HOSTS[0],.22))
                if mode=="copy2":jobs.append(Attempt(HOSTS[2],.18))
                while first is None:
                    for job in jobs:
                        if job.proc.poll() is not None:
                            r=job.finish();assert r["quality"]=="measured"
                            results.append(r);jobs.remove(job)
                            durable(f"copy-{profile}-{mode}-{rep}","passed")
                            first=time.monotonic()-t
                            break
                    if first is None:time.sleep(.001)
                for job in jobs:
                    results.append(job.finish(cancel=job.proc.poll() is None))
                save("copies-"+profile,mode,rep,seconds=first,all_s=time.monotonic()-t,logical=1,
                     slot_s=sum(x["elapsed"] for x in results),attempts=results)


def focus():
    for rep in range(1,6):
        p=subprocess.Popen([ROOT/"policies","focus"],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True,bufsize=1)
        events=[]
        def ask(cmd):
            t=time.monotonic_ns();p.stdin.write(cmd+"\n");p.stdin.flush();res=p.stdout.readline().strip()
            events.append([cmd,res,time.monotonic_ns()-t]);return res
        assert ask("add A A1")=="A1 1"
        a=Attempt(HOSTS[0],.27)
        assert ask("add A A2")=="A1 1" and ask("add B B1")=="A1 1"
        t=time.monotonic()
        assert ask("priority B 1")=="B1 2" and ask("check A1 1")=="false" and ask("check B1 2")=="true"
        b=Attempt(HOSTS[1],.06);first=time.monotonic()-t
        assert b.finish()["quality"]=="measured";durable(f"focus-B1-{rep}","passed")
        assert ask("done B1")=="A1 3" and ask("check B1 2")=="false"
        assert a.finish()["quality"]=="measured";durable(f"focus-A1-{rep}","passed")
        assert ask("done A1")=="A2 4" and ask("done A2")=="- 5"
        p.stdin.close();assert p.wait()==0
        save("focus","priority",rep,first_new_start_s=first,events=events)


if __name__=="__main__":
    for name in sys.argv[1:]:
        globals()[name]()
        print(name,flush=True)
