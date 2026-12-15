"""Verify actual Linux tmpfs ENOSPC and ext4 restart in a private, unprivileged TCG VM."""
import gzip
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import stat
import struct
import subprocess
import tempfile

from extra import ROOT, save

# The guest has no network and sees only its own disposable ext4 image.
INIT = """#!/bin/busybox sh
BB=/bin/busybox
export LC_ALL=C
$BB mount -t devtmpfs devtmpfs /dev
$BB mount -t proc proc /proc
$BB mount -t sysfs sys /sys
run() {
  set -e
  $BB mount -t ext4 /dev/vda /disk
  for rep in 1 2 3 4 5; do
    case "$rep" in 2|4) modes="disk ram128 ram512";; *) modes="ram512 ram128 disk";; esac
    for mode in $modes; do
      start=$($BB cut -d' ' -f1 /proc/uptime)
      fail=0
      area=/disk
      case "$mode" in
        ram*)
          $BB mount -t tmpfs -o size=${mode#ram}m sandbox /ram
          if $BB dd if=/dev/zero of=/ram/blob bs=1M count=144 conv=fsync 2>/dev/failure; then
            [ "$mode" = ram512 ]
            area=/ram
          else
            [ "$mode" = ram128 ]
            $BB grep -q 'No space left on device' /dev/failure
            len=$($BB wc -c </ram/blob)
            [ "$len" = 134217728 ]
            $BB rm /ram/blob
            $BB umount /ram
            fail=28
          fi ;;
      esac
      if [ "$area" = /disk ]; then $BB dd if=/dev/zero of=/disk/blob bs=1M count=144 conv=fsync 2>/dev/null; fi
      length=$($BB wc -c <"$area/blob")
      hash=$($BB sha256sum "$area/blob")
      $BB rm "$area/blob"
      if [ "$area" = /ram ]; then $BB umount /ram; fi
      end=$($BB cut -d' ' -f1 /proc/uptime)
      echo "SPROW $rep $mode $start $end $fail $length ${hash%% *}"
    done
  done
  $BB sync
  $BB umount /disk
  echo SPDONE
}
(run)
echo "SPSTATUS $?"
$BB poweroff -f
"""


def initramfs(target):
    entries = [
        ("bin", stat.S_IFDIR | 0o755, b""), ("dev", stat.S_IFDIR | 0o755, b""),
        ("proc", stat.S_IFDIR | 0o755, b""), ("sys", stat.S_IFDIR | 0o755, b""),
        ("ram", stat.S_IFDIR | 0o700, b""), ("disk", stat.S_IFDIR | 0o700, b""),
        ("dev/console", stat.S_IFCHR | 0o600, b""),
        ("bin/busybox", stat.S_IFREG | 0o755, Path("/usr/bin/busybox").read_bytes()),
        ("init", stat.S_IFREG | 0o755, INIT.encode()), ("TRAILER!!!", 0, b""),
    ]
    content = bytearray()
    for ino, (name, mode, body) in enumerate(entries, 1):
        nums = [ino, mode, 0, 0, 1, 0, len(body), 0, 0,
                5 if name == "dev/console" else 0, 1 if name == "dev/console" else 0, len(name) + 1, 0]
        content.extend(b"070701" + "".join(f"{n:08x}" for n in nums).encode() + name.encode() + b"\x00")
        content.extend(b"\x00" * (-len(content) % 4))
        content.extend(body)
        content.extend(b"\x00" * (-len(content) % 4))
    target.write_bytes(gzip.compress(content, mtime=0))


def tools():
    prefix = ROOT / "toolchain/qemu"
    debs = ROOT / "toolchain/qemu-debs"
    debs.mkdir(exist_ok=True)
    prefix.mkdir(exist_ok=True)
    if not (prefix / "usr/bin/qemu-system-x86_64").exists():
        plan = subprocess.check_output(["apt-get", "-s", "--no-install-recommends", "install", "qemu-system-x86"], text=True)
        packages = set(re.findall(r"^Inst (\S+)", plan, re.MULTILINE))
        packages.update(["qemu-system-x86", "qemu-system-common", "qemu-system-data", "seabios",
                         "linux-image-unsigned-" + platform.release()])
        subprocess.run(["apt", "download", *sorted(packages)], cwd=debs, check=True)
        for file in sorted(debs.glob("*.deb")):
            subprocess.run(["dpkg-deb", "-x", file, prefix], check=True)
    return prefix


def main():
    prefix = tools()
    with tempfile.TemporaryDirectory(dir=ROOT / "work") as tmp:
        stage = Path(tmp)
        disk = stage / "scratch.img"
        with disk.open("wb") as stream:
            stream.truncate(320 * 1024**2)
        subprocess.run(["mke2fs", "-q", "-t", "ext4", "-F", disk], check=True)
        initramfs(stage / "init.cpio.gz")
        env = os.environ | {"LD_LIBRARY_PATH": str(prefix / "usr/lib/x86_64-linux-gnu")}
        args = [prefix / "usr/bin/qemu-system-x86_64", "-machine", "pc,accel=tcg", "-cpu", "max", "-smp", "1",
                "-m", "896", "-nodefaults", "-display", "none", "-serial", "stdio", "-monitor", "none", "-no-reboot",
                "-L", prefix / "usr/share/qemu", "-bios", prefix / "usr/share/seabios/bios-256k.bin",
                "-kernel", prefix / ("boot/vmlinuz-" + platform.release()), "-initrd", stage / "init.cpio.gz",
                "-append", "console=ttyS0 rdinit=/init quiet panic=1 nokaslr mitigations=off",
                "-drive", f"file={disk},format=raw,if=none,id=scratch", "-device", "virtio-blk-pci,drive=scratch"]
        r = subprocess.run(args, env=env, capture_output=True, timeout=540)
        transcript = (r.stdout + r.stderr).decode(errors="replace").replace("\r", "")
        (ROOT / "raw/quota-guest.txt").write_text(transcript)
        assert r.returncode == 0 and "SPDONE" in transcript and "SPSTATUS 0" in transcript, transcript[-1400:]
        rows = [line.split() for line in transcript.splitlines() if line.startswith("SPROW ")]
        assert len(rows) == 15
        h = hashlib.sha256()
        for _ in range(144):
            h.update(bytes(1024**2))
        for _, rep, mode, start, end, fail, length, digest in rows:
            assert h.hexdigest() == digest and int(length) == 144 * 1024**2
            assert int(fail) == (28 if mode == "ram128" else 0)
            save("guest-quota", mode, int(rep), seconds=round(float(end)-float(start), 3),
                 errno=int(fail), digest=digest, bytes=int(length), substrate="Linux tmpfs/ext4, QEMU TCG")
        (ROOT / "raw/quota-packages.txt").write_text("\n".join(sorted(f.name for f in (ROOT / "toolchain/qemu-debs").glob("*.deb"))) + "\n")


if __name__ == "__main__":
    main()
