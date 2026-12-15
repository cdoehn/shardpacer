"""Measure learning attempts and the real 30-minute threshold on isolated SSH jobs."""
import argparse
import concurrent.futures
import json
import os
from pathlib import Path
import signal
import statistics
import subprocess
import sys
import time

ROOT=Path(__file__).resolve().parents[1]
HOSTS=("elitedesk","elitedesk1","elitedesk2")


def peer(seconds):
    import tempfile
    with tempfile.TemporaryDirectory(dir=ROOT/"work",prefix="learning-"):
        def stop(signum,frame):
            raise InterruptedError()
        signal.signal(signal.SIGTERM,stop)
        started=time.monotonic()
        print(os.getpid(),flush=True)
        try:
            import select
            ready,_,_=select.select([sys.stdin],[],[],seconds)
            if ready and sys.stdin.readline().strip()=="STOP":
                raise InterruptedError()
            print(json.dumps({"quality":"measured","elapsed":time.monotonic()-started,"result":"passed"}),flush=True)
        except InterruptedError:
            print(json.dumps({"quality":"incomplete/censored","elapsed":time.monotonic()-started}),flush=True)


def ssh(host):
    return ["ssh","-F",str(ROOT/"transport/config"),"-S",str(ROOT/"transport"/("mux-"+host)),host]


class Attempt:
    def __init__(self,host,seconds):
        self.host=host
        self.proc=subprocess.Popen(ssh(host)+[str(ROOT/"env/bin/python"),"-B",str(ROOT/"scripts/learning.py"),"peer",str(seconds)],
                                   stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True)
        self.pid=int(self.proc.stdout.readline())
        self.started=time.monotonic()

    def finish(self,cancel=False):
        if cancel:
            try:
                self.proc.stdin.write("STOP\n");self.proc.stdin.flush()
            except BrokenPipeError:
                pass  # The buffered final report decides whether this attempt completed.
        result=json.loads(self.proc.stdout.readline())
        assert self.proc.wait(timeout=10)==0
        return dict(host=self.host,**result)


def threshold(limit):
    fast,slow=HOSTS[1:]
    pairs=[]
    for base in (.045,.082,.135):
        a,b=Attempt(fast,base),Attempt(slow,base*2)
        pairs.append([a.finish()["elapsed"],b.finish()["elapsed"]])
    factor=statistics.median(b/a for a,b in pairs)
    fast_ref=Attempt(fast,.2).finish()
    attempt=Attempt(slow,limit+12)
    trigger=fast_ref["elapsed"]+limit
    time.sleep(max(0,attempt.started+trigger-time.monotonic()))
    ended=attempt.finish(cancel=True)
    assert ended["quality"]=="incomplete/censored" and ended["elapsed"]>=trigger
    return dict(threshold=limit,pairs=pairs,reference=fast_ref,censored=ended,
                factor=factor,estimate=max(ended["elapsed"],fast_ref["elapsed"]*factor),estimate_quality="estimated",
                without_factor="incomplete/censored",logical_results=1,fast_host=fast,slow_host=slow)


def main():
    if sys.argv[1]=="peer":
        peer(float(sys.argv[2]));return
    limit=float(sys.argv[1])
    row=threshold(limit)
    dest=ROOT/"raw"/("learning-default.json" if limit==1800 else "learning-short.jsonl")
    with dest.open("a") as out:
        out.write(json.dumps(row)+"\n");out.flush();os.fsync(out.fileno())
    print(round(row["censored"]["elapsed"],4))


if __name__=="__main__":
    main()
