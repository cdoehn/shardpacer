"""Replication of marginal effects, removal of individual options, and outcome controls."""
import csv
import hashlib
import json
from pathlib import Path
import subprocess
import sys
from campaign import ROOT, BASE, HOSTS, run_one
from diagnostics import build_tar
from extra import save

TESTS = """import pytest
def test_pass(): pass
def test_fail(): assert False
def test_skip(): pytest.skip("control")
@pytest.mark.xfail(reason="expected control")
def test_xfail(): assert False
@pytest.mark.xfail(reason="expected control")
def test_xpass(): pass
@pytest.fixture
def broken_setup(): raise RuntimeError("setup sentinel")
def test_setup(broken_setup): pass
@pytest.fixture
def broken_teardown():
    yield
    raise RuntimeError("teardown sentinel")
def test_teardown(broken_teardown): pass
"""


def outcomes():
    expected = {}
    for case, change in [("pass", {}), ("fail", {"call":"failed"}), ("skip", {"call":"skipped"}),
                         ("xfail", {"call":"skipped"}), ("xpass", {}), ("setup", {"setup":"failed"}),
                         ("teardown", {"teardown":"failed"})]:
        phases = {"setup":"passed", "call":"passed", "teardown":"passed"} | change
        if case == "setup":
            del phases["call"]
        entry = {"phases":phases}
        if case in ("xfail","xpass"):
            entry["xfail"] = {"call":"expected control"}
        expected["test_outcome.py::test_"+case] = entry
    build_tar("oracle", {"pytest.ini":"[pytest]\n", "test_outcome.py":TESTS, "study-oracle.json":json.dumps(expected)})
    manifest=ROOT/"inputs/oracle.list"
    manifest.write_text("\n".join(expected)+"\n")
    for group in (1,7):
        label=f"outcomes-g{group}"
        args=[ROOT/"pacer","server",ROOT,label,"oracle",manifest,",".join(HOSTS),"7",str(group),
              "disk","disk","shared","0","normal","mux","oracle","off"]
        subprocess.run(args,check=True)
        base=ROOT/"raw/batches"/label
        rows={}
        for rec in base.glob("receipts-*.tsv"):
            for prefix,ack,clean,byte_count,json_hash,art_hash in csv.reader(rec.read_text().splitlines(),delimiter="\t"):
                blob=(base/(prefix+".json")).read_bytes()
                assert hashlib.sha256(blob).hexdigest()==json_hash
                session=json.loads(blob)["sessions"][0]
                for n,p in session["reports"].items():
                    assert n not in rows
                    rows[n]={"phases":{k:x[0] for k,x in p.items()}}
                    if n in session.get("xfail",{}):
                        rows[n]["xfail"]=session["xfail"][n]
        assert rows==expected
        save("outcomes","g"+str(group),1,observed=rows,verified_ids=len(rows))


def comparisons():
    output=ROOT/"raw/batches.jsonl"
    finished={r["label"] for r in map(json.loads,output.read_text().splitlines())}
    base=BASE | dict(snapshot="real",block=20,group=20)
    designs=[
        ("replica-tier","real",12,base|dict(block=12,group=12),[("disk",{}),("ram",dict(cache="ram"))]),
        ("replica-early","short",12,BASE|dict(hosts=[HOSTS[1]],cache="none",block=4,group=4,depth=1),
         [("regular",{}),("early",dict(early="early"))]),
        ("remove-one","real",5,base,[("all",{}),("sessions",dict(group=1)),("cache",dict(cache="none")),
                                   ("mux",dict(ssh="fresh")),("shared",dict(material="copy")),("plugins",dict(plugins="auto"))])]
    for family,profile,reps,defaults,variants in designs:
        for rep in range(1,reps+1):
            i=(rep-1)%len(variants)
            order=variants[i:]+variants[:i]
            for tag,opts in order:
                if f"{family}-{tag}-r{rep}" not in finished:
                    run_one(family,profile,tag,defaults|opts,rep,output)


if __name__=="__main__":
    for arg in sys.argv[1:] or ["outcomes","comparisons"]:
        {"outcomes":outcomes,"comparisons":comparisons}[arg]()
