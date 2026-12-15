"""Export the wider SpecRoad comparison and its native reference from Git objects."""
from pathlib import Path
import hashlib
import json
import subprocess
import sys
from make_inputs import REV,REAL

WIDE=REAL+[f"tests/test_{n}.py" for n in ("core","json_patch","model_root","model_configuration","model_validation","configuration_values","configuration_scope")]
if __name__=="__main__":
    repo,dest=map(Path,sys.argv[1:])
    for name,fmt,paths in [("wide.tar","tar",["src","tests/support","tests/data","tests/test_resource_inventory.py","tools","pyproject.toml","conftest.py","setup.py","MANIFEST.in",*WIDE]),
                            ("native.tar.gz","tar.gz",[])]:
        with (dest/name).open("wb") as w:
            subprocess.run(["git","-C",str(repo),"archive","--format="+fmt,REV,"--",*paths],stdout=w,check=True)
    (dest/"wide-source.json").write_text(json.dumps(dict(commit=REV,modules=WIDE,sha256={p:hashlib.sha256((dest/p).read_bytes()).hexdigest() for p in ("wide.tar","native.tar.gz")}),indent=2))
