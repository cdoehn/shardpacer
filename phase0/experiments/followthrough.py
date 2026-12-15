"""Focus demotion during real work, and two pinned Pytest environments with a revision return."""
import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import subprocess
import sys
import sysconfig
import tempfile
import time

from campaign import ROOT,HOSTS,selection
from execute import session
from extra import durable,save
from learning import Attempt


def demote():
    for rep in range(1,6):
        cmd=subprocess.Popen([ROOT/"policies","focus"],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True,bufsize=1)
        events=[]
        def ask(request,expected):
            t=time.monotonic_ns();cmd.stdin.write(request+"\n");cmd.stdin.flush()
            answer=cmd.stdout.readline().strip();assert answer==expected,(request,answer,expected)
            events.append(dict(request=request,response=answer,elapsed_ns=time.monotonic_ns()-t))
        ask("add A A1","A1 1");ask("add A A2","A1 1");ask("add B B1","A1 1")
        ask("priority B 2","B1 2")
        old=Attempt(HOSTS[1],.35)
        started=time.monotonic()
        ask("priority B -1","A1 3");ask("check B1 2","false");ask("check A1 3","true")
        current=Attempt(HOSTS[0],.05);first=time.monotonic()-started
        assert current.finish()["result"]=="passed";durable(f"demote-A1-{rep}","passed")
        ask("done A1","A2 4")
        assert old.finish()["result"]=="passed";durable(f"demote-B1-{rep}","passed")
        ask("done B1","A2 4");ask("done A2","- 5")
        cmd.stdin.close();assert cmd.wait()==0
        save("focus","demotion",rep,first_new_start_s=first,events=events)


def environments():
    baseinfo=json.loads((ROOT/"inputs/inputs.json").read_text())
    source=ROOT/"cache"/baseinfo["sha256"]["real"]
    with tempfile.TemporaryDirectory(dir=ROOT/"work") as d:
        area=Path(d);envs={}
        for rep in range(1,6):
            with tempfile.TemporaryDirectory(dir=area) as downloads:
                t=time.monotonic()
                subprocess.run([ROOT/"env/bin/python","-m","pip","--disable-pip-version-check","--no-cache-dir","download",
                                "--only-binary=:all:","-d",downloads,"--require-hashes","-r",ROOT/"scripts/requirements-measurement.txt"],check=True,stdout=subprocess.DEVNULL)
                elapsed=time.monotonic()-t
                files=sorted(Path(downloads).glob("*.whl"));digests=[hashlib.sha256(p.read_bytes()).hexdigest() for p in files]
                expected={line.split()[0] for line in (ROOT/"wheels.sha256").read_text().splitlines()}
                assert set(digests)==expected
                save("package-download","online",rep,seconds=elapsed,bytes=sum(p.stat().st_size for p in files),files=len(files))
        for version in ("9.0.0","9.2.0"):
            wheel_dir=area/("wheels-"+version);wheel_dir.mkdir()
            subprocess.run([ROOT/"env/bin/python","-m","pip","--disable-pip-version-check","download","--only-binary=:all:","-d",wheel_dir,
                            "pytest=="+version,"pytest-xdist==3.8.0"],check=True,stdout=subprocess.DEVNULL)
            key={"python":sys.version,"abi":sysconfig.get_config_var("SOABI"),"platform":platform.machine(),
                 "packages":{p.name:hashlib.sha256(p.read_bytes()).hexdigest() for p in sorted(wheel_dir.glob("*.whl"))},
                 "plugins":["adapter","no:cacheprovider","no:verification_support.pytest_backend"]}
            digest=hashlib.sha256(json.dumps(key,sort_keys=True).encode()).hexdigest()
            target=area/digest
            subprocess.run(["python3","-m","venv","--without-pip",target],check=True)
            subprocess.run([ROOT/"env/bin/python","-m","pip","--disable-pip-version-check","--python",target,"install",
                            "--no-index","--find-links",wheel_dir,"pytest=="+version,"pytest-xdist==3.8.0"],check=True,stdout=subprocess.DEVNULL)
            envs[version]=(digest,target)
        for rep in range(1,6):
            for phase,version in enumerate(("9.2.0","9.0.0","9.2.0")):
                digest,env=envs[version];t=time.monotonic()
                assert subprocess.check_output([env/"bin/python","-Ic","import pytest;print(pytest.__version__)"],text=True).strip()==version
                nodes=selection("real")[:3]
                record=session(ROOT,source,area/f"run-{rep}-{phase}",nodes,dict(python=env/"bin/python",plugins="minimal",bytecode="off"))
                assert set(record["reports"])==set(nodes)
                save("environment-switch",("A","B","A-return")[phase],rep,seconds=time.monotonic()-t,env_key=digest,tests=len(nodes),version=version)

if __name__=="__main__":
    demote()
    environments()
