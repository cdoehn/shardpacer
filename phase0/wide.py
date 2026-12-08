"""Check the broader suite against ordinary pytest, xdist and SpecRoad's own backend."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tarfile
import tempfile
import time
from campaign import ROOT,HOSTS,BASE,read_run
from execute import sandbox,session
from extra import save

info=json.loads((ROOT/"inputs/wide-source.json").read_text())
dest=ROOT/"cache"/info["sha256"]["wide.tar"]
mods=info["modules"]


def source():
    if not dest.exists():
        dest.mkdir()
        with tarfile.open(ROOT/"inputs/wide.tar") as arch:arch.extractall(dest,filter="data")
        (dest/".verified").write_text(info["sha256"]["wide.tar"])
    with tempfile.TemporaryDirectory(dir=ROOT/"work") as d:
        area=Path(d);trace=area/"events"
        env={"PATH":"/usr/bin:/bin","LC_ALL":"C.UTF-8","HOME":d,"TMPDIR":d,
             "PYTHONPATH":os.pathsep.join(map(str,[ROOT/"scripts",dest,dest/"src",dest/"tests",dest/"tools"])),
             "SP_TRACE":str(trace),"SP_IDENTITY_DIR":d,"PYTHONDONTWRITEBYTECODE":"1","PYTEST_DISABLE_PLUGIN_AUTOLOAD":"1"}
        cmd=[*sandbox(area),str(ROOT/"env/bin/python"),"-m","pytest","-o","addopts=","-p","no:verification_support.pytest_backend",
             "-p","no:cacheprovider","-p","adapter","--collect-only","-q",*mods]
        r=subprocess.run(cmd,cwd=dest,env=env,capture_output=True,text=True);assert r.returncode==0,r.stdout[-1800:]+r.stderr[-400:]
        nodes=json.loads(trace.read_text())["collected"]
        aliases=json.loads((area/"identity-local.json").read_text())
    (ROOT/"raw/wide-inputs.json").write_text(json.dumps(dict(**info,nodes=nodes,identities=aliases),indent=2)+"\n")
    return nodes


def wide_run(nodes):
    f=ROOT/"inputs/wide.list";f.write_text("\n".join(nodes)+"\n")
    for idx,host in enumerate(HOSTS):
        one=ROOT/"inputs/wide-one.list";one.write_text(nodes[0]+"\n")
        subprocess.run([ROOT/"pacer","server",ROOT,f"widewarm-{idx}","wide",one,host,"1","1","disk","disk","shared","0","normal","mux","minimal","off"],check=True,stdout=subprocess.DEVNULL)
    for rep in range(1,6):
        order=[1,8,24];i=(rep-1)%3
        for group in order[i:]+order[:i]:
            label=f"wide-g{group}-r{rep}"
            if recorded("wide-session","g"+str(group),rep):continue
            cmd=[ROOT/"pacer","server",ROOT,label,"wide",f,",".join(HOSTS),"24",str(group),"disk","disk","shared","0","normal","mux","minimal","off"]
            subprocess.run(cmd,check=True,stdout=subprocess.DEVNULL,timeout=300)
            save("wide-session","g"+str(group),rep,**read_run(label,BASE,nodes))
        for mode in (["pytest","xdist2"] if rep%2 else ["xdist2","pytest"]):
            if recorded("wide-reference",mode,rep):continue
            with tempfile.TemporaryDirectory(dir=ROOT/"work") as d:
                opts=dict(plugins="minimal",bytecode="off")
                if mode=="xdist2":opts["xdist"]=2
                t=time.monotonic();rec=session(ROOT,dest,Path(d)/"attempt",nodes,opts)
                save("wide-reference",mode,rep,seconds=time.monotonic()-t,tests=len(rec["reports"]),passed=True)


def native(nodes):
    with tempfile.TemporaryDirectory(dir=ROOT/"work") as d:
        area=Path(d);src=area/"source";src.mkdir();envdir=area/"native-env"
        with tarfile.open(ROOT/"inputs/native.tar.gz") as arch:arch.extractall(src,filter="data")
        subprocess.run(["python3","-m","venv","--without-pip",str(envdir)],check=True)
        subprocess.run([str(ROOT/"env/bin/python"),"-m","pip","--disable-pip-version-check","--python",str(envdir),"install",
                        "pytest==9.0.2","pytest-xdist==3.8.0"],check=True,stdout=subprocess.DEVNULL)
        for rep in range(1,6):
            if recorded("wide-native","specroad-xdist2",rep):continue
            with tempfile.TemporaryDirectory(dir=area) as td:
                trace=Path(td)/"trace";env={"PATH":str(envdir/"bin")+":/usr/bin:/bin","HOME":td,"TMPDIR":td,
                    "LC_ALL":"C.UTF-8","SP_TRACE":str(trace),"SP_IDENTITY_DIR":td,"PYTHONDONTWRITEBYTECODE":"1","PYTHONPATH":str(ROOT/"scripts")}
                cmd=[*sandbox(area),str(envdir/"bin/python"),"-m","pytest","--worker-limit=2","-p","adapter","-q",*mods]
                t=time.monotonic();r=subprocess.run(cmd,cwd=src,env=env,capture_output=True,text=True,timeout=180);elapsed=time.monotonic()-t
                assert r.returncode==0,r.stdout[-2200:]+r.stderr[-1000:]
                captured=json.loads(trace.read_text())
                reference=json.loads((ROOT/"raw/wide-inputs.json").read_text())["identities"]
                by_key={tuple(value):node for node,value in reference.items()}
                bindings={}
                for worker in Path(td).glob("identity-*.json"):
                    raw=json.loads(worker.read_text())
                    assert set(map(tuple,raw.values()))==set(by_key)
                    bindings.update({node:by_key[tuple(value)] for node,value in raw.items()})
                changes={n:m for n,m in bindings.items() if n!=m}
                assert len(changes)==1
                reports={bindings.get(n,n):phases for n,phases in captured["reports"].items()}
                expected=set(nodes)
                unexpected={n:x for n,x in reports.items() if set(x)!={"setup","call","teardown"} or any(a[0]!="passed" for a in x.values())}
                if set(reports)!=expected or unexpected:
                    raise RuntimeError(f"Native reference differs, {len(expected-set(reports))} missing, {len(set(reports)-expected)} additional, {len(unexpected)} unexpected outcomes")
                sub={bindings.get(n,n):outcomes for n,outcomes in captured.get("subtests",{}).items()}
                assert sum(map(len,sub.values()))==236 and all(x=="passed" for ls in sub.values() for x in ls)
                proof=ROOT/"raw/wide-subtests.json"
                if proof.exists():assert sub==json.loads(proof.read_text())
                else:proof.write_text(json.dumps(sub,indent=2)+"\n")
                reconciliation=[dict(sha256_native_nodeid=hashlib.sha256(n.encode()).hexdigest(),
                                      reference_nodeid=m,parameter_index=reference[m][0],parameter_sha256=reference[m][1]) for n,m in changes.items()]
                save("wide-native","specroad-xdist2",rep,seconds=elapsed,tests=len(reports),subtests=236,
                     identity_reconciliation=reconciliation,passed=True,pytest="9.0.2",xdist="3.8.0")
        assert (src/"build/test-runtime-history.sqlite3").is_file()


def integrity(nodes):
    expected=json.loads((ROOT/"raw/wide-subtests.json").read_text())
    manifest=ROOT/"inputs/wide.list"
    manifest.write_text("\n".join(nodes)+"\n")
    for rep in range(1,6):
        label=f"wide-integrity-r{rep}"
        cmd=[ROOT/"pacer","server",ROOT,label,"wide",manifest,",".join(HOSTS),"24","24","disk","disk","shared","0","normal","mux","minimal","off"]
        subprocess.run(cmd,check=True)
        measured=read_run(label,BASE,nodes)
        sub={}
        for receipt in (ROOT/"raw/batches"/label).glob("*.json"):
            for session_info in json.loads(receipt.read_text())["sessions"]:
                for n,outcomes in session_info.get("subtests",{}).items():
                    assert n not in sub
                    sub[n]=outcomes
        assert sub==expected
        save("wide-integrity","g24",rep,subtests=sum(map(len,sub.values())),**measured)


def recorded(family,variant,rep):
    record_file=ROOT/"raw/extra.jsonl"
    if not record_file.exists():return False
    with record_file.open() as rows:
        return any((r["family"],r["variant"],r["rep"])==(family,variant,rep) for r in map(json.loads,rows))


if __name__=="__main__":
    import sys
    ids=source()
    print(len(ids),flush=True)
    for name in sys.argv[1:] or ["wide_run","native"]:
        globals()[name](ids);print(name,flush=True)
