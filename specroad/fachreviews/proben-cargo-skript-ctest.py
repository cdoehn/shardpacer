"""Reproduzierbare Referenzläufe für die fachlichen Abnahmen AK-100 bis AK-105.

cargo, ctest und skript verwenden kleine temporäre Linux-Projekte. gross
schreibt auf dem Dateisystem von --tmp eine Datei von 5 GiB plus 37 Byte.
Der Modus prüft Dateipositionen, Fortsetzung und lokale Veröffentlichung.
Die Adapter, der SSH-Datenkanal und die dauerhafte Ergebnisübernahme durch
ShardPacer werden in den R-Schritten am Produkt geprüft.
"""
import argparse
from hashlib import sha256
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import sys
from tempfile import TemporaryDirectory
import xml.etree.ElementTree as ET


def command(argv, cwd, expected=0, **kwargs):
    result = subprocess.run(argv, cwd=cwd, text=True, capture_output=True, **kwargs)
    if result.returncode != expected:
        raise RuntimeError(f"{argv}: {result.returncode} (expected {expected})\n{result.stdout[-3000:]}\n{result.stderr[-3000:]}")
    return result


def package_names(root, env):
    workspace = root / "workspace"
    workspace.mkdir()
    packages = ("review_left", "review_right")
    (workspace / "Cargo.toml").write_text('[workspace]\nmembers=["review_left","review_right"]\nresolver="2"\n')
    for name in packages:
        member = workspace / name
        (member / "src").mkdir(parents=True)
        (member / "tests").mkdir()
        (member / "src/lib.rs").write_text("")
        (member / "Cargo.toml").write_text(f'[package]\nname="{name}"\nversion="0.1.0"\nedition="2021"\n')
        check = "assert!(true)" if name == "review_left" else "assert_eq!(2, 1)"
        (member / "tests/common.rs").write_text(f"#[test]\nfn same() {{ {check}; }}\n")
    command(["cargo","generate-lockfile","--offline"],workspace,env=env)
    metadata=json.loads(command(["cargo","metadata","--format-version=1","--locked","--offline","--no-deps"],workspace,env=env).stdout)
    keys={p["id"]:p["name"] for p in metadata["packages"]}
    build=command(["cargo","test","--workspace","--no-run","--locked","--offline","--message-format=json"],workspace,env=env)
    targets={}
    for line in build.stdout.splitlines():
        row=json.loads(line)
        if row.get("reason")=="compiler-artifact" and row["target"]["name"]=="common" and row.get("executable"):
            targets[keys[row["package_id"]]]=row["executable"]
    observations={}
    for name in packages:
        selected=command([targets[name],"--list"],workspace).stdout.splitlines()
        assert [x for x in selected if x.endswith(": test")]==["same: test"]
        outcome=0 if name=="review_left" else 101
        direct=command(["cargo","test","--locked","--offline","-p",name,"--test","common","--","--exact","same"],workspace,expected=outcome,env=env)
        assert f"test same ... {'ok' if outcome==0 else 'FAILED'}" in direct.stdout
        observations[name]={"ziel":"common","name":"same","cargo_exit":direct.returncode}
    return observations


def cargo_probe(root):
    project, build = root / "repo", root / "build"
    project.mkdir()
    (project / "src").mkdir()
    (project / "tests").mkdir()
    (project / "Cargo.toml").write_text('[package]\nname="review_sample"\nversion="0.1.0"\nedition="2021"\n')
    (project / "src/lib.rs").write_text('#[test]\nfn unit() { assert_eq!(2 + 2, 4); }\n')
    for target, check in [("alpha","assert!(true)"), ("beta","assert_eq!(1, 2)")]:
        (project / f"tests/{target}.rs").write_text(f"#[test]\nfn same() {{ {check}; }}\n")
    (project / "test_python.py").write_text("def test_python():\n    assert True\n")
    env = dict(os.environ, CARGO_TARGET_DIR=str(build), CARGO_NET_OFFLINE="true")
    command(["cargo","generate-lockfile","--offline"], project, env=env)
    def contents():
        return {p.relative_to(project).as_posix():sha256(p.read_bytes()).hexdigest() for p in project.rglob("*") if p.is_file()}
    before = contents()
    prepare = ["cargo","test","--locked","--offline","--no-run","--message-format=json"]
    lines = command(prepare, project, env=env).stdout.splitlines()
    executables = {}
    for line in lines:
        msg = json.loads(line)
        if msg.get("reason") == "compiler-artifact" and msg.get("executable") and msg["profile"]["test"]:
            executables[msg["target"]["name"]] = msg["executable"]
    # Independent labelled listing plus native exact selection for the names shared by two targets.
    observed = {}
    for target, exe in sorted(executables.items()):
        listed = command([exe,"--list"],project).stdout.splitlines()
        names = [row[:-6] for row in listed if row.endswith(": test")]
        assert len(names) == 1
        exact = names[0]
        status = 101 if target == "beta" else 0
        direct = command([exe,"--exact",exact],project,expected=status)
        flag = ["--lib"] if target == "review_sample" else ["--test",target]
        cargo = command(["cargo","test","--locked","--offline",*flag,"--","--exact",exact],project,expected=status,env=env)
        verdict = "FAILED" if status else "ok"
        assert all(f"test {exact} ... {verdict}" in r.stdout for r in [direct,cargo])
        observed[target] = {"namen":names,"cargo_exit":cargo.returncode,"harness_exit":direct.returncode}
    pyenv = dict(os.environ,PYTHONDONTWRITEBYTECODE="1",PYTEST_DISABLE_PLUGIN_AUTOLOAD="1",PYTEST_ADDOPTS="")
    selection = command([sys.executable,"-B","-m","pytest","--collect-only","-q","-p","no:cacheprovider"],project,env=pyenv)
    run_py = command([sys.executable,"-B","-m","pytest","-q","-p","no:cacheprovider"],project,env=pyenv)
    assert "test_python.py::test_python" in selection.stdout and "1 passed" in run_py.stdout
    assert before == contents()
    bad = project / "tests/beta.rs"
    bad.write_text(bad.read_text() + "\ncompile_error!(\"review-build-error\");\n")
    broken = command(prepare,project,expected=101,env=env)
    errors = [json.loads(row) for row in broken.stdout.splitlines()]
    return {"tool":command(["cargo","-V"],project).stdout.strip(),"tests":observed,"pakete":package_names(root,env),"pytest":1,
            "checkout_unveraendert":True,"buildfehler":any(row.get("reason")=="compiler-message" and row["message"].get("message")=="review-build-error" for row in errors)}


def script_probe(root):
    code, inputs = root/"code", root/"inputs"
    code.mkdir()
    inputs.mkdir()
    (inputs/"name mit Leerzeichen").write_bytes(b"input")
    source = code/"task.py"
    source.write_text('''from pathlib import Path
import json, os, sys
inputs, results, mode, literal = sys.argv[1:]
work=Path.cwd()
assert literal == "zwei Woerter, [1]" and Path(inputs,"name mit Leerzeichen").read_bytes()==b"input"
assert list(Path(results).iterdir()) == [] and list(work.iterdir()) == []
(work/"private").write_bytes(b"private")
Path(results,"part").write_bytes(b"present")
if mode == "ok":
    Path(results,"other").write_bytes(b"other")
print(json.dumps([Path(inputs).is_absolute(),Path(results).is_absolute(),literal]),flush=True)
print(mode,file=sys.stderr,flush=True)
if mode=="stop":
    import signal
    os.kill(os.getpid(),signal.SIGTERM)
sys.exit(7 if mode=="seven" else 0)
''')
    before = sha256(source.read_bytes()).hexdigest()
    outputs = {}
    for mode in ["ok","missing","seven","stop"]:
        work, results = root/("work-"+mode),root/("results-"+mode)
        work.mkdir()
        results.mkdir()
        argv=[sys.executable,"-B",str(source),str(inputs),str(results),mode,"zwei Woerter, [1]"]
        result = command(argv,work,expected={"ok":0,"missing":0,"seven":7,"stop":-signal.SIGTERM}[mode])
        files = {f.name:sha256(f.read_bytes()).hexdigest() for f in results.iterdir()}
        outputs[mode]={"exit":result.returncode,"stdout":json.loads(result.stdout),"stderr":result.stderr.strip(),
                       "ausgaben":files,"fehlend":sorted({"part","other"}-files.keys())}
    return {"laeufe":outputs,"unveraendert":before==sha256(source.read_bytes()).hexdigest() and (inputs/"name mit Leerzeichen").read_bytes()==b"input"}


def transfer_probe(root):
    mib = 2**20
    chunk = 64*mib
    size = 5*2**30 + 37
    confirmed = 4*2**30 + chunk
    if shutil.disk_usage(root).free < size + 10_000_000_000:
        raise RuntimeError("Probe benötigt 5 GiB + 37 Byte oberhalb der 10-GB-Reserve")
    partial, final = root/"object.partial",root/"object"
    def pattern(index):
        return sha256(f"chunk-{index}".encode()).digest()*(mib//32)
    def segments(length):
        return range(0,length,mib)
    def block_digest(stream,length):
        digest=sha256()
        for pos in segments(length):
            part=stream.read(min(length-pos,mib))
            if len(part)!=min(length-pos,mib):
                return None
            digest.update(part)
        return digest.hexdigest()
    manifest=[]
    expected=sha256()
    with partial.open("wb") as target:
        for index,pos in enumerate(range(0,size,chunk)):
            length=min(size-pos,chunk)
            stripe=pattern(index)
            digest=sha256()
            for offset in segments(length):
                block=stripe[:min(mib,length-offset)]
                digest.update(block)
                expected.update(block)
                if pos < confirmed:
                    target.write(block)
            manifest.append((pos,length,digest.hexdigest()))
        target.flush()
        os.fsync(target.fileno())
    assert partial.stat().st_size==confirmed and not final.exists()
    with partial.open("r+b") as target:
        target.seek(4*2**30+123)
        original=target.read(1)
        target.seek(-1,os.SEEK_CUR)
        target.write(bytes([original[0]^1]))
    resent=[]
    with partial.open("r+b") as target:
        for index,(pos,length,digest) in enumerate(manifest):
            target.seek(pos)
            if block_digest(target,length)==digest:
                continue
            resent.append(index)
            target.seek(pos)
            stripe=pattern(index)
            for offset in segments(length):
                target.write(stripe[:min(mib,length-offset)])
        target.flush()
        os.fsync(target.fileno())
    assert not final.exists()
    observed=command(["sha256sum",str(partial)],root).stdout.split()[0]
    assert observed==expected.hexdigest() and partial.stat().st_size==size
    os.replace(partial,final)
    return {"bytes":final.stat().st_size,"unterbrechung":confirmed,"beschaedigter_block":64,"erneut_gelieferte_bloecke":resent,
            "erneut_gelieferte_bytes":sum(manifest[i][1] for i in resent),"sha256":observed,"veroeffentlicht_nach_pruefung":final.is_file() and not partial.exists()}


def ctest_probe(root):
    project,build=root/"source",root/"build"
    project.mkdir()
    (project/"helper.c").write_text("int main(void) { return 0; }\n")
    (project/"check.cpp").write_text("int main() { return (2+2==4 && 3*4==12) ? 0 : 1; }\n")
    (project/"CMakeLists.txt").write_text('''cmake_minimum_required(VERSION 3.18)
project(review_fixture LANGUAGES C CXX)
enable_testing()
find_package(Python3 REQUIRED COMPONENTS Interpreter)
add_executable(helper helper.c)
add_executable(check check.cpp)
add_test(NAME only_order COMMAND helper)
add_test(NAME multi COMMAND check)
foreach(item IN ITEMS setup cleanup user_a user_b)
  add_test(NAME ${item} COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/case.py" "${item}")
endforeach()
set_tests_properties(setup PROPERTIES FIXTURES_SETUP shared)
set_tests_properties(cleanup PROPERTIES FIXTURES_CLEANUP shared)
set_tests_properties(user_a user_b PROPERTIES FIXTURES_REQUIRED shared RESOURCE_LOCK slot DEPENDS only_order)
''')
    (project/"case.py").write_text('''from pathlib import Path
import os, sys
name=sys.argv[1]
state=Path(os.environ["PROBE_STATE"])
with (state/"events").open("a") as out:
    print(name+":start",file=out)
if name=="setup":
    if os.environ.get("FAIL_SETUP")=="1":
        sys.exit(1)
    (state/"active").touch()
elif name=="cleanup":
    (state/"active").unlink(missing_ok=True)
else:
    assert (state/"active").exists()
    with (state/"lock").open("x"):
        assert not (state/"inside").exists()
        (state/"inside").touch()
        (state/"inside").unlink()
    (state/"lock").unlink()
with (state/"events").open("a") as out:
    print(name+":end",file=out)
''')
    command(["cmake","-S",str(project),"-B",str(build)],root)
    command(["cmake","--build",str(build)],root)
    declaration=json.loads(command(["ctest","--test-dir",str(build),"--show-only=json-v1"],root).stdout)
    cases={}
    for label,regex,fail in [("einzeln","^user_a$",False),("beide","^user_[ab]$",False),("aufbaufehler","^user_[ab]$",True),("programm","^multi$",False)]:
        state=root/label
        state.mkdir()
        env=dict(os.environ,PROBE_STATE=str(state),FAIL_SETUP="1" if fail else "0")
        junit=state/"results.xml"
        result=command(["ctest","--test-dir",str(build),"-j","4","-R",regex,"--output-junit",str(junit)],root,expected=8 if fail else 0,env=env)
        rows={}
        for case in ET.parse(junit).getroot().iter("testcase"):
            status="failed" if case.find("failure") is not None else "skipped" if case.find("skipped") is not None else "passed"
            rows[case.get("name")]=status
        events=(state/"events").read_text().splitlines() if (state/"events").is_file() else []
        # CTest permits either first user; preserve the observed order's invariants.
        inside=None
        serial=True
        for line in events:
            name,edge=line.split(":")
            if name in ("user_a","user_b"):
                if edge=="start":
                    serial=serial and inside is None
                    inside=name
                else:
                    serial=serial and inside==name
                    inside=None
        cases[label]={"exit":result.returncode,"status":rows,"setup_starts":events.count("setup:start"),
                      "cleanup_ends":events.count("cleanup:end"),"nutzer_serialisiert":serial and inside is None,
                      "fixture_reihenfolge":not events or events[0]=="setup:start" and events[-1]=="cleanup:end"}
    return {"tool":command(["ctest","--version"],root).stdout.splitlines()[0],
            "registriert":sorted(r["name"] for r in declaration["tests"]),"faelle":cases}


if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("modus",choices=("cargo","ctest","skript","gross"))
    parser.add_argument("--tmp",type=Path)
    options=parser.parse_args()
    with TemporaryDirectory(dir=options.tmp) as folder:
        result={"cargo":cargo_probe,"ctest":ctest_probe,"skript":script_probe,"gross":transfer_probe}[options.modus](Path(folder))
    print(json.dumps(result,ensure_ascii=False,indent=2,sort_keys=True))
