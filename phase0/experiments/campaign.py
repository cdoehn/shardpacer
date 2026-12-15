"""Reproducible, interleaved full-batch comparisons on the EliteDesk cluster."""
import argparse
import csv
import hashlib
import itertools
import json
import os
from pathlib import Path
import random
import resource
import shutil
import statistics
import subprocess
import time

ROOT=Path(__file__).resolve().parents[1]
HOSTS=["elitedesk","elitedesk1","elitedesk2"]
NODES=json.loads((ROOT/"inputs/nodes.json").read_text())
BASE=dict(snapshot="synth",hosts=HOSTS,block=4,group=4,cache="disk",workspace="disk",material="shared",
          depth=0,early="normal",ssh="mux",plugins="minimal",pyc="off",env="default")
SEED=61205


def selection(name):
    if name=="real":return NODES["real"]
    if name=="mixed":return NODES["synth"]
    if name=="factor":
        return [v for k in ("short","files","cpu","memory") for v in selection(k)[:2]]
    return [s for s in NODES["synth"] if "::test_"+name+"[" in s]


def scenarios():
    all_cases=[]
    def case(name,profile,base,variants):
        all_cases.append((name,profile,[(tag,BASE|base|opts) for tag,opts in variants]))
    case("real-session","real",dict(snapshot="real",block=20),[(f"g{i}",dict(group=i)) for i in (1,5,20)])
    case("short-session","short",dict(block=8),[(f"g{i}",dict(group=i)) for i in (1,4,8)])
    case("block","short",dict(group=1),[(f"b{i}",dict(block=i)) for i in (1,4,8,24)])
    case("connection","short",dict(block=1,group=1),[(v,dict(ssh=v)) for v in ("fresh","mux")])
    case("snapshot","real",dict(snapshot="real",block=12,group=12),[(v,dict(cache=v)) for v in ("none","disk","ram")])
    case("material","real",dict(snapshot="real",block=10,group=10),[(v,dict(material=v)) for v in ("copy","shared")])
    for profile in ("files","large","cpu","memory"):
        case("workspace-"+profile,profile,dict(block=2,group=2),[(v,dict(workspace=v)) for v in ("disk","ram")])
    case("prefetch","short",dict(hosts=[HOSTS[1]],cache="none",block=4,group=4),
         [(f"d{v}",dict(depth=v)) for v in (0,1,2,4)]+[("early1",dict(depth=1,early="early"))])
    case("plugins","short",dict(block=4,group=4),[(v,dict(plugins=v)) for v in ("auto","explicit","minimal")])
    case("topology","mixed",dict(block=4,group=4),[("one",dict(hosts=[HOSTS[0]])),("three",dict(hosts=HOSTS))])
    for profile in ("cpu","files","memory"):
        case("workers-"+profile,profile,dict(block=1,group=1),[(f"w{i}",dict(hosts=[HOSTS[1]]*i)) for i in (1,2,4,6,8,12)])
    case("real-workers","real",dict(snapshot="real",block=5,group=5),
         [(f"w{i}",dict(hosts=[HOSTS[1]]*i)) for i in (1,2,4,6,8,12)])
    combos=[]
    for ram,ws,pyc,reuse in itertools.product((0,1),repeat=4):
        tag=f"c{ram}w{ws}p{pyc}e{reuse}"
        opts=dict(cache="ram" if ram else "disk",workspace="ram" if ws else "disk",
                  pyc=("warm" if pyc else "off")+":factor",env="reuse" if reuse else "fresh")
        combos.append((tag,opts))
    case("factorial","factor",dict(hosts=[HOSTS[2]],block=8,group=8),combos)
    return all_cases


def read_run(label,opt,manifest):
    path=ROOT/"raw/batches"/label
    with (path/"blocks.tsv").open() as f: blocks=list(csv.DictReader(f,delimiter="\t"))
    seen={}; cpu=0.;peak=0;phases={p:0. for p in ("python_start","collect","setup","call","teardown")}
    receipt_times=[]
    for b in blocks:
        receipt_file=path/("receipts-"+b["block"]+".tsv")
        nbytes=0
        for line in receipt_file.read_text().splitlines():
            prefix,ack,clean,byte_count,json_hash,art_hash=line.split("\t")
            receipt_times.append(float(ack))
            result=(path/(prefix+".json")).read_bytes()
            assert hashlib.sha256(result).hexdigest()==json_hash
            obj=json.loads(result)
            cpu+=obj["cpu_s"];peak=max(peak,obj["peak_child_rss_kb"])
            artifacts=[]
            for session in obj["sessions"]:
                phases["python_start"]+=session["adapter_import"]-session["start"]
                phases["collect"]+=session["collect_end"]-session["adapter_import"]
                for node,report in session["reports"].items():
                    assert node not in seen and set(report)=={"setup","call","teardown"} and all(v[0]=="passed" for v in report.values())
                    seen[node]="passed"
                    for phase in report:phases[phase]+=report[phase][1]
                artifacts.extend(session["artifacts"])
            if int(byte_count):
                f=path/(prefix+".bin")
                assert f.stat().st_size==int(byte_count)
                with f.open("rb") as stream:
                    assert hashlib.file_digest(stream,"sha256").hexdigest()==art_hash
                    stream.seek(0)
                    for name,length,digest in artifacts:
                        assert hashlib.sha256(stream.read(length)).hexdigest()==digest
                    assert not stream.read(1)
            nbytes+=int(byte_count)
        assert nbytes==int(b["artifact_bytes"])
    assert sorted(seen)==sorted(manifest) and len(seen)==len(manifest)
    acks=[float(b["ack"]) for b in blocks]
    return dict(ack_s=max(acks),clean_s=max(float(b["end"]) for b in blocks),tests=len(seen),blocks=len(blocks),
                input_bytes=sum(int(b["input_bytes"]) for b in blocks),artifact_bytes=sum(int(b["artifact_bytes"]) for b in blocks),
                child_cpu_s=cpu,peak_child_kib=peak,phases=phases,
                useful_outcomes=hashlib.sha256(json.dumps(sorted(seen.items())).encode()).hexdigest(),
                hosts=sorted({b["host"] for b in blocks}),peak_ack_100ms=max(sum(t-.100<a<=t for a in receipt_times) for t in receipt_times))


def run_one(case,profile,tag,opt,rep,out):
    label=f"{case}-{tag}-r{rep}"
    nodes=selection(profile)
    manifest=ROOT/"inputs"/(profile+".list")
    manifest.write_text("\n".join(nodes)+"\n")
    args=[ROOT/"pacer","server",ROOT,label,opt["snapshot"],manifest,",".join(opt["hosts"]),
          opt["block"],opt["group"],opt["cache"],opt["workspace"],opt["material"],opt["depth"],
          opt["early"],opt["ssh"],opt["plugins"],opt["pyc"]]
    started=time.time()
    cmd=list(map(str,args))
    env=os.environ.copy()
    if opt["env"]!="default":env["SP_STUDY_ENV"]=opt["env"]
    p=subprocess.run(cmd,capture_output=True,text=True,timeout=240,env=env)
    if p.returncode:
        (ROOT/"raw"/(label+".error")).write_text(p.stderr[-6000:])
        raise RuntimeError(f"{label} failed: {p.stderr[-1800:]}")
    data=read_run(label,opt,nodes)
    row=dict(case=case,profile=profile,variant=tag,rep=rep,label=label,options=opt,time_utc=started,
             node_hash=hashlib.sha256(manifest.read_bytes()).hexdigest(),**data)
    with out.open("a") as f: f.write(json.dumps(row,separators=(",",":"))+"\n");f.flush();os.fsync(f.fileno())
    print(label,round(data["ack_s"],3),flush=True)


def main():
    parser=argparse.ArgumentParser()
    parser.add_argument("--reps",type=int,default=5)
    parser.add_argument("--only",nargs="*")
    args=parser.parse_args()
    out=ROOT/"raw/batches.jsonl"
    done={row["label"] for row in map(json.loads,out.read_text().splitlines())} if out.exists() else set()
    for case,profile,variants in scenarios():
        if args.only and case not in args.only:continue
        order=random.Random(str(SEED)+case).sample(variants,len(variants))
        for rep in range(1,args.reps+1):
            # Rotate and reverse in two-repetition blocks; each pair sees both orders.
            i=(rep-1)%len(order)
            trial=order[i:]+order[:i]
            if ((rep-1)//len(order))%2:trial=trial[::-1]
            for tag,opt in trial:
                label=f"{case}-{tag}-r{rep}"
                if label not in done:run_one(case,profile,tag,opt,rep,out)


if __name__=="__main__":
    main()
