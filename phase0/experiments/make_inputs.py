"""Build the two immutable benchmark snapshots. No SpecRoad checkout is modified."""
import argparse
import hashlib
import io
import json
from pathlib import Path
import subprocess
import tarfile

HERE = Path(__file__).resolve().parent
REV = "ff304e1e402502dbbbe2dc60125b613b3812cacd"
REAL = ["tests/test_canonical.py", "tests/test_json_reader.py"]
FILES = ["src", "tests/support", "tools", "conftest.py", "pyproject.toml", *REAL]


def synth(dest, revision=0):
    with tarfile.open(dest, "w") as archive:
        def add(name, data):
            item = tarfile.TarInfo(name)
            item.size = len(data)
            item.mode = 0o644
            archive.addfile(item, io.BytesIO(data))
        add("test_profile.py", (HERE/"fixture_suite.py").read_bytes())
        add("pytest.ini", b"[pytest]\n")
        add("imports_fixture.py", ("\n".join(f"import spmod{i:03}" for i in range(48))
                                  + "\ndef value(i): return i + spmod047.N + 96\n").encode())
        for i in range(48):
            lines = [f"N = {i}", *(f"def f{j}(x): return x + {j}" for j in range(80))]
            add(f"spmod{i:03}.py", ("\n".join(lines)+"\n").encode())
        add("fixture.data", hashlib.shake_256(b"shardpacer-test-payload").digest(2*1024*1024))
        add("revision.txt", f"{revision}\n".encode())


def main():
    p = argparse.ArgumentParser()
    p.add_argument("project", type=Path)
    p.add_argument("dest", type=Path)
    a = p.parse_args()
    a.dest.mkdir(parents=True, exist_ok=True)
    for i, key in enumerate(("synth", "revision")):
        synth(a.dest/(key+".tar"), i)
    # Use only Git objects from the supplied Apply1 commit. Narrow the tools tree
    # to the support packages imported by the original pytest plugin.
    paths = [f for f in FILES if f != "tools"] + ["tools/verification_support", "tools/dev"]
    with (a.dest/"real.tar").open("wb") as stream:
        subprocess.run(["git","-C",str(a.project),"archive","--format=tar",REV,"--",*paths],stdout=stream,check=True)
    digests = {key:hashlib.sha256((a.dest/(key+".tar")).read_bytes()).hexdigest() for key in ("synth","revision","real")}
    (a.dest/"inputs.json").write_text(json.dumps({"specroad":REV,"paths":paths,"sha256":digests},indent=2)+"\n")


if __name__ == "__main__":
    main()
