"""Rootless bounded RAM-backed filesystem, actual ENOSPC, cleanup and repeated fallback."""
import errno
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import time

from prepare import ROOT,RAM
from extra import save

MIB=1024**2
CHUNK=b"X"*MIB


def write_check(path):
    with path.open("wb",buffering=0) as f:
        for _ in range(144):f.write(CHUNK)
        os.fsync(f.fileno())
    with path.open("rb") as f:return hashlib.file_digest(f,"sha256").hexdigest()


def main():
    loc=ROOT/"toolchain/fuse"
    exe=loc/"usr/bin/fuse2fs"
    if not exe.exists():
        with tempfile.TemporaryDirectory(dir=ROOT/"work") as d:
            subprocess.run(["apt","download","fuse2fs"],cwd=d,check=True)
            package=next(Path(d).glob("fuse2fs_*.deb"))
            subprocess.run(["dpkg-deb","-x",str(package),str(loc)],check=True)
    (ROOT/"raw/fallback-platform.txt").write_text(subprocess.run([str(exe),"-V"],capture_output=True,text=True).stdout)
    for limit in (128,512):
        with tempfile.TemporaryDirectory(dir=RAM/"work") as d, tempfile.TemporaryDirectory(dir=ROOT/"work") as mounts:
            img=Path(d)/"bounded.img";mount=Path(mounts)/"mount";mount.mkdir()
            with img.open("wb") as f:f.truncate(limit*MIB)
            subprocess.run(["mke2fs","-q","-t","ext4","-m","0","-O","^has_journal","-E",f"root_owner={os.getuid()}:{os.getgid()}",str(img)],check=True)
            log=Path(mounts)/"fuse.log"
            with log.open("w") as f:
                proc=subprocess.Popen([str(exe),str(img),str(mount),"-f","-o","rw,noatime"],stdout=f,stderr=f)
            try:
                for _ in range(100):
                    if os.path.ismount(mount):break
                    if proc.poll() is not None:raise RuntimeError(log.read_text())
                    time.sleep(.025)
                assert os.path.ismount(mount),log.read_text()
                for rep in range(1,6):
                    for tag in (["first","known"] if rep%2 else ["known","first"]):
                        t=time.monotonic();extra=0.;e=None
                        dest=mount/"payload";digest=None
                        if tag=="first" or limit==512:
                            try:digest=write_check(dest)
                            except OSError as err:
                                if err.errno!=errno.ENOSPC:raise
                                e=err.errno
                            finally:dest.unlink(missing_ok=True)
                            extra=time.monotonic()-t
                        if digest is None:
                            with tempfile.TemporaryDirectory(dir=ROOT/"work") as disk:digest=write_check(Path(disk)/"payload")
                        save("space-"+str(limit),tag,rep,seconds=time.monotonic()-t,ram_attempt_s=extra,errno=e,
                             disk_fallback=(limit==128),digest=digest,input_bytes=144*MIB,cleanup=not dest.exists(),
                             fs="ext4/FUSE image on tmpfs",reported_bytes=os.statvfs(mount).f_blocks*os.statvfs(mount).f_frsize)
                        assert (limit!=128 or tag!="first" or e==errno.ENOSPC) and (limit!=512 or e is None)
            finally:
                if os.path.ismount(mount):subprocess.run(["fusermount3","-u",str(mount)],check=True)
                if proc.poll() is None:proc.wait(timeout=10)


if __name__=="__main__":main()
