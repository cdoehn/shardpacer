"""Offline venv creation/validation, measured inside server batch admission."""
import json
from pathlib import Path
import shutil
import subprocess
import sys
import time

ROOT=Path(__file__).resolve().parents[1]
env=ROOT/"test-env"
mode=sys.argv[1]
assert mode in ("fresh","reuse","init")
t=time.monotonic()
if mode=="fresh" or not env.exists():
    if env.exists():
        shutil.rmtree(env)
    subprocess.run(["python3","-m","venv","--without-pip",str(env)],check=True,stdout=subprocess.DEVNULL)
    subprocess.run([str(ROOT/"env/bin/python"),"-m","pip","--disable-pip-version-check","--python",str(env),
                    "install","--no-index","--find-links",str(ROOT/"wheels"),"pytest==9.2.0","pytest-xdist==3.8.0"],
                   check=True,stdout=subprocess.DEVNULL)
built=time.monotonic()
probe="import importlib.metadata as m,json;print(json.dumps(sorted((x.metadata['Name'].lower(),x.version) for x in m.distributions())))"
packages=json.loads(subprocess.check_output([str(env/"bin/python"),"-I","-c",probe],text=True))
expected=sorted([p.split("==") for p in (ROOT/"packages.txt").read_text().lower().splitlines() if not p.startswith(("pip==","setuptools=="))])
assert packages==expected,(packages,expected)
row=dict(mode=mode,build_s=built-t,check_s=time.monotonic()-built,packages=packages)
with (ROOT/"raw/env-costs.jsonl").open("a") as f:f.write(json.dumps(row)+"\n")
