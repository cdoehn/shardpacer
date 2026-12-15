"""Reopen the archived receipts and generate the comparative tables from three host archives."""
import argparse
import collections
import csv
import hashlib
import json
import math
from pathlib import Path
import sqlite3
import statistics as st
import tarfile
import tempfile

HOSTS=("elitedesk","elitedesk1","elitedesk2")
REF={"real-session":"g1","short-session":"g1","wide-session":"g1","wide-reference":"pytest","snapshot":"none",
     "material":"copy","plugins":"auto","block":"b1","connection":"fresh","prefetch":"d0","topology":"one",
     "factorial":"c0w0p0e0","placement":"fastest","planning":"round","bytecode":"00","page-cache":"cold",
     "pytest-reference":"pytest","profiling-overhead":"plain","learning":"single","replica-tier":"disk",
     "replica-early":"regular","remove-one":"all","revision":"A-cold","guest-quota":"disk","capacity":"round",
     "tier-gib":"disk","solver-budget":"0","pyc-validity":"hit","environment-switch":"A"}
UNITS={"ack_s":"s","seconds":"s","clean_s":"s","child_cpu_s":"s","cpu_s":"s","peak_child_kib":"KiB",
       "sum_idle_s":"Slot-s","ack_spread_s":"s","tests_per_s":"Tests/s","weighted_rate":"Referenz-s/s",
       "peak_count_250ms":"Bestätigungen","peak_bytes_250ms":"Bytes","first_new_start_s":"s",
       "slot_s":"Slot-s","all_s":"s","first_meta_s":"s","first_artifact_s":"s","cleanup_end_s":"s",
       "peak_bytes":"Bytes","bytes":"Bytes","bytes_read":"Bytes","budget":"Bytes","input_bytes":"Bytes",
       "artifact_bytes":"Bytes","json_bytes":"Bytes","in_blocks":"512-Byte-Blöcke","out_blocks":"512-Byte-Blöcke",
       "hits":"Treffer","evictions":"Verdrängungen","coverage":"Hosts","eta_error_s":"s","predicted":"s",
       "python_start":"Prozess-s","collect":"Prozess-s","setup":"Prozess-s","call":"Prozess-s","teardown":"Prozess-s",
       "cleanup_s":"Prozess-s","material_s":"Prozess-s","buffer_s":"Verbindungs-s","decision_ns":"ns",
       "build_s":"s","check_s":"s","regular_files":"Dateien","rewrite_files":"Dateien","resident_before":"Anteil",
       "minor_faults":"Ereignisse","major_faults":"Ereignisse","wall_p95_ns":"ns","wall_p99_ns":"ns",
       "allocations":"Aufrufe","requested_bytes":"Bytes","locks":"Sperren","lock_wait_ns":"ns","populate_s":"s",
       "copy_bytes":"Bytes","reads":"Zugriffe","compiled":"Kompilierungen","read_pyc":"Treffer",
       "read_rewritten_pyc":"Treffer","subtests":"Subtests","requests":"Zugriffe","user_s":"s","system_s":"s",
       "files":"Dateien","budget_us":"µs","commits_s":"s","collect_s":"s","tests":"Tests"}


def pct(values,p):
    ordered=sorted(values)
    i=(len(ordered)-1)*p
    return ordered[math.floor(i)]+(i%1)*(ordered[math.ceil(i)]-ordered[math.floor(i)])


def log(path):
    if path.exists():
        with path.open() as f:
            yield from map(json.loads,f)


def table(path,headers,rows):
    with path.open("w",newline="") as file:
        w=csv.writer(file)
        w.writerow(headers)
        w.writerows([[round(x,9) if isinstance(x,float) else x for x in row] for row in rows])


def batch_label(row):
    if "label" in row:
        return row["label"]
    family,v,rep=row["family"],row["variant"],row["rep"]
    if family in ("planning","placement","wide-session"):
        return {"planning":"plan","placement":"place","wide-session":"wide"}[family]+"-"+v+f"-r{rep}"
    if family=="calibration":return f"matrix-{v}-{rep}"
    if family=="wide-integrity":return f"wide-integrity-r{rep}"
    if family in ("heavy-sync","heavy-long"):return f"heavy-{family[6:]}-{v}-{rep}"
    if family=="revision":return f"version-{rep}-"+str(["A-cold","B-cold","A-hit"].index(v))
    return None


def evidence(path,row,weights,manifest):
    with (path/"blocks.tsv").open() as f:
        blocks=list(csv.DictReader(f,delimiter="\t"))
    events=[]
    ids={}
    last={}
    totals=collections.Counter()
    for b in blocks:
        slot=b["slot"]
        last[slot]=max(last.get(slot,0),float(b["ack"]))
        totals["sum_idle_s"]+=max(0.,float(b["start"])-float(b["idle_since"]))
        totals["cleanup_s"]+=float(b["cleanup_s"])
        totals["material_s"]+=float(b["material_s"])
        totals["buffer_s"]+=float(b["buffered"])-float(b["stage_start"])
        with (path/("receipts-"+b["block"]+".tsv")).open() as file:
            for name,ack,clean,byte_count,json_hash,art_hash in csv.reader(file,delimiter="\t"):
                blob=(path/(name+".json")).read_bytes()
                assert hashlib.sha256(blob).hexdigest()==json_hash,path
                obj=json.loads(blob)
                totals["json_bytes"]+=len(blob)
                for key in ("in_blocks","out_blocks","minor_faults","major_faults"):
                    totals[key]+=obj[key]
                events.append((float(ack),int(byte_count)))
                artifacts=[]
                for session in obj["sessions"]:
                    for node,reports in session["reports"].items():
                        assert node not in ids and set(reports)=={"setup","call","teardown"} and all(x[0]=="passed" for x in reports.values()),path
                        ids[node]="passed"
                    artifacts+=session["artifacts"]
                if int(byte_count):
                    artifact=(path/(name+".bin")).read_bytes()
                    assert len(artifact)==int(byte_count) and hashlib.sha256(artifact).hexdigest()==art_hash,path
                    offset=0
                    for _,size,digest in artifacts:
                        assert hashlib.sha256(artifact[offset:offset+size]).hexdigest()==digest,path
                        offset+=size
                    assert offset==len(artifact),path
    assert len(ids)==row["tests"],path
    if manifest is not None:assert set(ids)==set(manifest),path
    assert hashlib.sha256(json.dumps(sorted(ids.items())).encode()).hexdigest()==row["useful_outcomes"],path
    assert abs(max(last.values())-row["ack_s"])<1e-8,path
    assert sum(n for _,n in events)==row["artifact_bytes"],path
    ends={s:max(float(b["end"]) for b in blocks if b["slot"]==s) for s in last}
    totals["sum_idle_s"]+=sum(max(0,row["ack_s"]-t) for t in ends.values())
    totals["ack_spread_s"]=max(last.values())-min(last.values())
    totals["tests_per_s"]=row["tests"]/row["ack_s"]
    totals["peak_count_250ms"]=max(sum(t-.25<a<=t for a,_ in events) for t,_ in events)
    totals["peak_bytes_250ms"]=max(sum(count for a,count in events if t-.25<a<=t) for t,_ in events)
    if ids.keys()<=weights.keys():
        totals["weighted_rate"]=sum(weights[n] for n in ids)/row["ack_s"]
    return totals


def reference(family,options):
    if family in REF:return REF[family]
    for prefix,v in [("workspace-","disk"),("heavy-","disk"),("memory-budget","disk"),("workers-","w1"),("real-workers","w1"),
                     ("results-","serial"),("stream-","staged"),("copies-","no"),("eviction-","lru"),("dispatch-","replan")]:
        if family.startswith(prefix):return v
    return None


def sign_p(diffs):
    count=sum(x!=0 for x in diffs)
    if not count:return 1.
    k=min(sum(x>0 for x in diffs),sum(x<0 for x in diffs))
    return min(1.,2.*sum(math.comb(count,i) for i in range(k+1))/2**count)


def manifest(row,inputs,wide):
    profile=row.get("profile")
    family=row.get("family")
    if profile=="real":return inputs["real"]
    if profile=="mixed":return inputs["synth"]
    def select(group):
        return [n for n in inputs["synth"] if "::test_"+group+"[" in n]
    if profile=="factor":return [n for g in ("short","files","cpu","memory") for n in select(g)[:2]]
    if profile:return select(profile)
    if family in ("wide-session","wide-integrity"):return wide
    if family in ("planning","calibration"):return select("short")[:3]+select("cpu")[:3]+select("files")[:2]+select("artifact")[:2]
    if family=="placement":return select("short")[:1]
    if family in ("heavy-sync","heavy-long"):return [f"test_heavy.py::test_{family[6:]}[{i}]" for i in range(6)]
    if family=="revision":return ["test_heavy.py::test_revision["+("2" if row["variant"]=="B-cold" else "1")+"]"]
    return None


def verify_controls(head):
    rows=list(log(head/"extra.jsonl"))
    def group(family,tag,n=5):
        found=[r for r in rows if r["family"]==family and r["variant"]==tag]
        assert sorted(r["rep"] for r in found)==list(range(1,n+1)),(family,tag)
        return found
    recovered=group("recovery","ack-loss")
    assert all(r["logical"]==1 and r["clean"] and r["retained"] and r["after_db_reopen"] for r in recovered)
    dbfile=head/"provenance/faults.sqlite"
    with sqlite3.connect(dbfile.as_uri()+"?mode=ro",uri=True) as db:
        assert db.execute("PRAGMA integrity_check").fetchone()==("ok",)
        assert db.execute("SELECT COUNT(*) FROM result").fetchone()==(len(recovered),)
        for r in recovered:
            name="lost-ack-"+str(r["rep"])
            body,artifact=db.execute("SELECT evidence,artifact FROM result WHERE id=?",(name,)).fetchone()
            assert len(artifact)==r["bytes"] and hashlib.sha256(artifact).hexdigest()==r["digest"]
            assert json.loads(body)["sessions"][0]["reports"]["test_profile.py::test_artifact[0]"]["call"][0]=="passed"
    assert all(r["rejected"] and r["executed"]==0 for r in group("recovery","corrupt-snapshot"))
    for size in (1,7):
        stored=group("outcomes",f"g{size}",1)[0]
        found={}
        for file in (head/"batches"/f"outcomes-g{size}").glob("*.json"):
            for entry in json.loads(file.read_text())["sessions"]:
                for node,p in entry["reports"].items():
                    assert node not in found
                    found[node]={"phases":{k:x[0] for k,x in p.items()}}
                    if node in entry.get("xfail",{}):found[node]["xfail"]=entry["xfail"][node]
        assert found==stored["observed"] and len(found)==stored["verified_ids"]==7
    for mode in ("ram128","ram512","disk"):
        assert all(r["errno"]==(28 if mode=="ram128" else 0) and r["bytes"]==144*1024**2 for r in group("guest-quota",mode))
    reference=json.loads((head/"wide-subtests.json").read_text())
    assert sum(map(len,reference.values()))==236
    for r in group("wide-integrity","g24"):
        details={}
        for file in (head/"batches"/("wide-integrity-r"+str(r["rep"]))).glob("*.json"):
            for entry in json.loads(file.read_text())["sessions"]:
                for node,values in entry.get("subtests",{}).items():
                    assert node not in details
                    details[node]=values
        assert details==reference
    assert all(r["tests"]==282 and r["subtests"]==236 and len(r["identity_reconciliation"])==1 for r in group("wide-native","specroad-xdist2"))
    long=json.loads((head/"learning-default.json").read_text())
    assert long["threshold"]==1800 and long["logical_results"]==1 and long["censored"]["quality"]=="incomplete/censored"
    assert long["censored"]["elapsed"]>=1800+long["reference"]["elapsed"] and long["estimate_quality"]=="estimated"
    return ["SHA-256 und Node-IDs","vollständige Pflichtartefakte","Wiederanlieferung nach verlorenem ACK",
            "beschädigter Snapshot","sieben Pytest-Ergebnistypen","282 native Tests und 236 Subtests",
            "128/512 MiB und Disk-Neustart im Gast","1.800 Sekunden Lernschwelle"]


def process(directory,roots):
    head=roots[HOSTS[0]]
    inputs=json.loads((head/"host.json").read_text())["nodes"]
    wide=json.loads((head/"wide-inputs.json").read_text())["nodes"]
    with (head/"calibration-matrix.tsv").open() as f:
        weights={n:st.median(map(float,[a,b,c])) for n,a,b,c,_ in csv.reader(f,delimiter="\t")}
    index=collections.defaultdict(dict)
    controls=collections.Counter()
    verified=0
    cases=0
    for host,path in roots.items():
        for filename in ["batches.jsonl","extra.jsonl","components.jsonl","env-costs.jsonl"]:
            for num,r in enumerate(log(path/filename),1):
                if filename=="env-costs.jsonl":
                    r={"family":"environment","variant":r["mode"],"rep":num,**r}
                family=r.get("family",r.get("case"))
                v=r["variant"];rep=r["rep"]
                controls[host,family,v]+=1
                row={k:r[k] for k in UNITS if k in r and isinstance(r[k],(int,float)) and not isinstance(r[k],bool)}
                if "phases" in r:row.update(r["phases"])
                if "events_ns" in r:
                    row["decision_ns"]=st.median(r["events_ns"])
                    row["wall_p95_ns"]=pct(r["events_ns"],.95);row["wall_p99_ns"]=pct(r["events_ns"],.99)
                if "ack_s" in row:
                    row.update(evidence(path/"batches"/batch_label(r),r,weights,manifest(r,inputs,wide)))
                    verified+=1;cases+=r["tests"]
                obs=index[host,family,v]
                assert rep not in obs,(host,family,v,rep)
                obs[rep]=row
    summaries=[];pairs=[]
    for (host,family,v),reps in sorted(index.items()):
        metrics=sorted(set().union(*(row.keys() for row in reps.values())))
        for key in metrics:
            x=[r[key] for r in reps.values() if key in r]
            summaries.append((host,family,v,key,UNITS[key],len(x),min(x),st.median(x),pct(x,.95),max(x)))
        k=next((k for k in ("ack_s","seconds","first_new_start_s") if k in metrics),None)
        baseline=reference(family,None)
        if not k or not baseline or v==baseline:continue
        ref=index[host,family,baseline]
        common=sorted(set(reps)&set(ref))
        diffs=[ref[i][k]-reps[i][k] for i in common]
        fracs=[100*(ref[i][k]-reps[i][k])/ref[i][k] for i in common]
        if common:pairs.append((host,family,baseline,v,k,len(common),st.median(diffs),st.median(fracs),min(diffs),max(diffs),min(fracs),max(fracs),sum(x>0 for x in diffs),sign_p(diffs)))
    table(directory/"varianten.csv",("host","reihe","variante","metrik","einheit","n","min","median","p95_linear","max"),summaries)
    table(directory/"paarvergleiche.csv",("host","reihe","referenz","variante","metrik","n","median_ersparnis_s","median_ersparnis_prozent","min_ersparnis_s","max_ersparnis_s","min_ersparnis_prozent","max_ersparnis_prozent","paare_schneller","p_vorzeichentest_unadjustiert"),pairs)
    table(directory/"versuchsregister.csv",("host","reihe","variante","messzeilen"),[(*k,v) for k,v in sorted(controls.items())])
    count={"batches_mit_wiedergeprueften_quittungen":verified,"logische_testabschluesse_dieser_batches":cases,
           "wiedergepruefte_kontrollen":verify_controls(head),
           "messzeilen_im_register":sum(controls.values()),"definition":"Warmups, separate Kontrollversuche und eigenständige Referenzprozesse zählen nicht als quittierte Vergleichsbatches."}
    (directory/"pruefung.json").write_text(json.dumps(count,indent=2,ensure_ascii=False)+"\n")
    print(json.dumps(count,ensure_ascii=False))


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory",type=Path)
    args=parser.parse_args()
    base=args.directory
    with tempfile.TemporaryDirectory() as work:
        roots={}
        for host in HOSTS:
            dest=Path(work)/host
            with tarfile.open(base/(host+".tar.gz")) as archive:
                archive.extractall(dest,filter="data")
            roots[host]=dest/"raw"
        process(base,roots)


if __name__=="__main__":
    main()
