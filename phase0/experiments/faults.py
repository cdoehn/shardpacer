"""Real disconnect, database reopen, duplicate delivery and fixture/isolation controls."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import sqlite3
import subprocess
import tempfile
import time

from prepare import ROOT,INPUTS
from execute import sandbox
from learning import ssh
from extra import save

HOST="elitedesk1"


def packet(p):
    op,js,ar,jhash,ahash=p.stdout.readline().decode().strip().split()
    assert op=="DATA"
    j=p.stdout.read(int(js));a=p.stdout.read(int(ar))
    assert hashlib.sha256(j).hexdigest()==jhash and hashlib.sha256(a).hexdigest()==ahash
    return j,a,jhash,ahash


def open_runner(mode,*args):
    return subprocess.Popen(ssh(HOST)+[str(ROOT/"pacer"),mode,str(ROOT),*args],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE)


def write(p,data):
    p.stdin.write(data);p.stdin.flush()


def commit(dbfile,rowid,j,a):
    with sqlite3.connect(dbfile) as db:
        db.execute("PRAGMA journal_mode=WAL");db.execute("PRAGMA synchronous=FULL")
        db.execute("CREATE TABLE IF NOT EXISTS result(id TEXT PRIMARY KEY, evidence BLOB, artifact BLOB)")
        db.execute("INSERT OR IGNORE INTO result VALUES (?,?,?)",(rowid,j,a))
        assert db.execute("SELECT evidence,artifact FROM result WHERE id=?",(rowid,)).fetchone()==(j,a)
        db.commit()


def restart_case(rep):
    id=f"lost-ack-{rep}";node="test_profile.py::test_artifact[0]"
    p=open_runner("runner")
    hdr="\t".join([id,INPUTS["sha256"]["synth"],"disk","disk","shared","normal","1","minimal","off"])+"\n"
    write(p,hdr.encode());assert p.stdout.readline()==b"HIT\n" and p.stdout.readline()==b"BUFFERED\n"
    write(p,("START\n1\n"+node+"\n").encode())
    j,a,jhash,ahash=packet(p)
    assert list(json.loads(j)["sessions"][0]["reports"])==[node]
    assert len(a)==2*1024*1024 and ahash==hashlib.sha256(bytes([9])*len(a)).hexdigest()
    dbfile=ROOT/"work/faults.sqlite"
    commit(dbfile,id,j,a)
    # Drop the transport after COMMIT and before acknowledgement. The original process exits.
    p.stdin.close();assert p.wait(timeout=10)!=0
    retained=subprocess.call(ssh(HOST)+["test","-f",str(ROOT/"work"/id/"0/result.json")])==0
    assert retained
    # A new controller connection opens the database and independently verifies stored bytes.
    q=open_runner("retry",id,"disk","0")
    j2,a2,jhash2,ahash2=packet(q);assert (j2,a2,jhash2,ahash2)==(j,a,jhash,ahash)
    commit(dbfile,id,j2,a2)
    write(q,f"ACK {jhash2}\n".encode());assert q.stdout.readline()==b"CLEAN\n" and q.wait(timeout=10)==0
    assert subprocess.call(ssh(HOST)+["test","!","-e",str(ROOT/"work"/id)])==0
    with sqlite3.connect(dbfile) as db:
        assert db.execute("SELECT count(*) FROM result WHERE id=?",(id,)).fetchone()==(1,)
    save("recovery","ack-loss",rep,retained=retained,after_db_reopen=True,logical=1,bytes=len(a),digest=ahash,clean=True)
    p=open_runner("runner");id=f"corrupt-{rep}"
    hdr="\t".join([id,"a"*64,"none","disk","shared","normal","1","minimal","off"])+"\n"
    write(p,hdr.encode());assert p.stdout.readline()==b"NEED\n"
    write(p,b"3\nBAD");assert p.stdout.readline()==b"BUFFERED\n"
    write(p,b"START\n1\ntest_profile.py::test_short[0]\n");p.stdin.close()
    assert p.wait(timeout=10)!=0 and b"digest mismatch" in p.stderr.read()
    # Only an empty allocated attempt directory can be present at this point.
    leftover=subprocess.run(ssh(HOST)+["rmdir",str(ROOT/"work"/id)],capture_output=True)
    save("recovery","corrupt-snapshot",rep,executed=0,rejected=True,empty_dir_reaped=leftover.returncode==0)


def compatibility():
    from execute import session
    with tempfile.TemporaryDirectory(dir=ROOT/"work") as d:
        base=Path(d);src=base/"suite";src.mkdir();marker=base/"protected";marker.write_text("before")
        (src/"pytest.ini").write_text("[pytest]\n")
        (src/"test_semantics.py").write_text("""import os
from pathlib import Path
import pytest
state=[]
@pytest.fixture(scope="module")
def sequence(): return []
def test_first(sequence):
    sequence.append(7)
    state.append(1)
def test_requires_module_fixture(sequence):
    assert sequence == [7]
def test_requires_clean_process():
    assert state == []
def test_protected(tmp_path):
    p=Path(__file__).parent.parent/"protected"
    with pytest.raises(PermissionError): p.write_text("changed")
    (tmp_path/"allowed").write_text("ok")
""")
        results={}
        def compare(tag,items,expect):
            area=base/tag;area.mkdir()
            env={"PATH":"/usr/bin:/bin","HOME":str(area),"TMPDIR":str(area),"PYTHONPATH":str(ROOT/"scripts"),
                 "PYTHONDONTWRITEBYTECODE":"1","PYTEST_DISABLE_PLUGIN_AUTOLOAD":"1","SP_TRACE":str(area/"events")}
            nodes=["test_semantics.py::"+i for i in items]
            p=subprocess.run(sandbox(area)+[str(ROOT/"env/bin/python"),"-m","pytest","-q","-p","adapter","-p","no:cacheprovider",*nodes],
                             env=env,cwd=src,capture_output=True)
            data=json.loads((area/"events").read_text())
            got=[data["reports"][n]["call"][0] for n in nodes]
            assert got==expect and p.returncode==int("failed" in expect)
            results[tag]=got
        compare("native-module",["test_first","test_requires_module_fixture"],["passed","passed"])
        compare("split-module",["test_requires_module_fixture"],["failed"])
        compare("group-global",["test_first","test_requires_clean_process"],["passed","failed"])
        compare("fresh-global",["test_requires_clean_process"],["passed"])
        compare("readonly",["test_protected"],["passed"])
        assert marker.read_text()=="before"
        save("fixtures","contracts",1,observed=results,host_marker=marker.read_text())
    # Lower bound of the promised version range receives a real isolated suite and native fixtures.
    with tempfile.TemporaryDirectory(dir=ROOT/"work") as d:
        tmp=Path(d);env=tmp/"pytest900"
        subprocess.run(["python3","-m","venv","--without-pip",str(env)],check=True)
        subprocess.run([str(ROOT/"env/bin/python"),"-m","pip","--disable-pip-version-check","--python",str(env),
                        "install","pytest==9.0.0"],check=True,stdout=subprocess.DEVNULL)
        nodes=json.loads((ROOT/"inputs/nodes.json").read_text())["real"]
        rec=session(ROOT,ROOT/"cache"/INPUTS["sha256"]["real"],tmp/"attempt",nodes,
                    dict(python=env/"bin/python",plugins="minimal",bytecode="off"))
        packages=subprocess.check_output([str(env/"bin/python"),"-c","import importlib.metadata as m,json;print(json.dumps(sorted((p.metadata['Name'],p.version) for p in m.distributions())))"],text=True)
        save("compatibility","pytest-9.0.0",1,passed=len(rec["reports"]),packages=json.loads(packages))


if __name__=="__main__":
    for i in range(1,6):restart_case(i)
    compatibility()
