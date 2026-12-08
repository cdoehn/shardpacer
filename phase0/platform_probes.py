"""Record capability checks using only this user and short-lived private paths."""
import json
import os
from pathlib import Path
import socket
import subprocess
import tempfile

ROOT=Path(__file__).resolve().parents[1]
def try_command(args):
    p=subprocess.run(args,capture_output=True,text=True,timeout=15)
    return dict(rc=p.returncode,message=(p.stdout+p.stderr).strip()[-600:])

def main():
    with tempfile.TemporaryDirectory(dir=ROOT/"work") as d:
        path=Path(d)/"mount";path.mkdir()
        data={
            "host":socket.gethostname(),"uid":os.getuid(),
            "private_user_mount":try_command(["unshare","-Urnm","--","mount","-t","tmpfs","-o","size=128m","tmpfs",str(path)]),
            "systemd_user_mount":try_command(["systemd-run","--user","--pipe","--wait","--quiet","--collect","-p",
                                               "TemporaryFileSystem="+str(path)+":size=128M","/usr/bin/findmnt","--mountpoint",str(path)]),
            "perf_counters":try_command(["perf","stat","-e","cycles,instructions","--","true"]),
            "filesystems":{str(p):try_command(["findmnt","-no","FSTYPE,SOURCE,TARGET","-T",p])["message"] for p in ("/tmp","/var/tmp","/dev/shm")},
        }
        fail=ROOT/"fallback.log"
        if fail.exists():
            data["fuse_probe"]=[l for l in fail.read_text().splitlines() if "mount failed" in l or "Permission denied" in l][-3:]
        (ROOT/"raw/platform.json").write_text(json.dumps(data,indent=2)+"\n")

if __name__=="__main__":
    main()
