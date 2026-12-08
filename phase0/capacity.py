"""Measure eight CPU jobs on three actual runner CPUs with separate delegated quotas."""
import concurrent.futures
import hashlib
import json
import os
from pathlib import Path
import sqlite3
import statistics
import subprocess
import sys
import tempfile
import time

ROOT=Path(__file__).resolve().parents[1]
HOSTS=("elitedesk","elitedesk1","elitedesk2")
QUOTAS=(100,55,25)
ITERATIONS=(420000,220000,700000,170000,580000,320000,650000,240000)


def workload(i):
    return hashlib.pbkdf2_hmac("sha256",bytes([i]),b"capacity",ITERATIONS[i]).hex()


def peer(i):
    cg=Path("/sys/fs/cgroup")/Path("/proc/self/cgroup").read_text().split("::")[1].strip().lstrip("/")
    quota,period=map(int,(cg/"cpu.max").read_text().split())
    start=time.monotonic()
    print(json.dumps(dict(digest=workload(i),cpu_fraction=quota/period,peer_s=time.monotonic()-start)))


def execute(h,i):
    from learning import ssh
    t=time.monotonic()
    runtime=f"/run/user/{os.getuid()}"
    cmd=ssh(h)+["env","XDG_RUNTIME_DIR="+runtime,"DBUS_SESSION_BUS_ADDRESS=unix:path="+runtime+"/bus",
                "systemd-run","--user","--quiet","--pipe","--wait","--collect","-p",
                f"CPUQuota={QUOTAS[HOSTS.index(h)]}%",str(ROOT/"env/bin/python"),"-B",__file__,"peer",str(i)]
    data=json.loads(subprocess.check_output(cmd,text=True))
    assert abs(data["cpu_fraction"]-QUOTAS[HOSTS.index(h)]/100)<.001
    return dict(host=h,id=i,seconds=time.monotonic()-t,**data)


def run():
    from extra import save
    expected=[workload(i) for i in range(len(ITERATIONS))]
    rows={h:[[] for i in ITERATIONS] for h in HOSTS}
    with concurrent.futures.ThreadPoolExecutor(3) as pool:
        for rep in range(1,6):
            def measure(h):
                order=list(range(len(ITERATIONS)))
                return [execute(h,i) for i in order[rep:]+order[:rep]]
            for samples in pool.map(measure,HOSTS):
                for r in samples:
                    assert r["digest"]==expected[r["id"]]
                    rows[r["host"]][r["id"]].append(r["seconds"])
                save("quota-calibration",samples[0]["host"],rep,samples=samples)
        matrix=ROOT/"raw/capacity-matrix.tsv"
        matrix.write_text("".join(str(i)+"\t"+"\t".join(str(statistics.median(rows[h][i])) for h in HOSTS)+"\t0\n" for i in range(len(ITERATIONS))))
        for rep in range(1,6):
            modes=["round","greedy","local","solver"]
            for mode in modes[rep%4:]+modes[:rep%4]:
                with tempfile.TemporaryDirectory(dir=ROOT/"work") as d:
                    area=Path(d);db=sqlite3.connect(area/"data.sqlite")
                    db.execute("PRAGMA journal_mode=WAL");db.execute("PRAGMA synchronous=FULL")
                    db.execute("CREATE TABLE result(id INTEGER PRIMARY KEY,digest TEXT)");db.commit()
                    started=time.monotonic()
                    pred,_,_=subprocess.check_output([ROOT/"policies",mode,matrix,area/"plan"],text=True).split()
                    queues={h:[] for h in HOSTS}
                    for line in (area/"plan").read_text().splitlines():
                        h,i=line.split();queues[h].append(int(i))
                    from queue import Queue
                    events=Queue()
                    def jobs(h):
                        try:
                            for i in queues[h]:events.put(execute(h,i))
                        except BaseException as e:events.put(e);raise
                    workers=[pool.submit(jobs,h) for h in HOSTS]
                    for _ in ITERATIONS:
                        r=events.get(timeout=30)
                        if isinstance(r,BaseException):raise r
                        assert r["digest"]==expected[r["id"]]
                        db.execute("INSERT INTO result VALUES (?,?)",(r["id"],r["digest"]));db.commit()
                    elapsed=time.monotonic()-started
                    for future in workers:future.result()
                    db.close()
                    with sqlite3.connect(area/"data.sqlite") as db:
                        assert [x[0] for x in db.execute("SELECT digest FROM result ORDER BY id")]==expected
                    save("capacity",mode,rep,seconds=elapsed,predicted=float(pred),eta_error_s=elapsed-float(pred),
                         assignments=queues,quota_percent=QUOTAS,complete=len(ITERATIONS))


if __name__=="__main__":
    if len(sys.argv)>1:peer(int(sys.argv[2]))
    else:run()
