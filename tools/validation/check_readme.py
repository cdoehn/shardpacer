"""Check the English command reference against the public CLI without a controller."""

from pathlib import Path
import os
import re
import subprocess
import sys
from urllib.parse import unquote, urlsplit

ROOT = Path(__file__).resolve().parents[2]
HEADER = re.compile(r"^#### `(shardpacer(?: [a-z-]+)*)`$", re.MULTILINE)
FLAG = re.compile(r"(?<![\w-])(?:--[a-z][a-z-]*|-[hV])\b")


def pages(program, args=()):
    page = subprocess.check_output(
        [program, *args, "--help"], text=True, timeout=15,
        env={**os.environ, "NO_COLOR": "1", "LANG": "C.UTF-8"},
    )
    name = " ".join(("shardpacer", *args))
    if page.splitlines()[0] != name:
        raise ValueError(f"{name} returned another help page")
    options = page.partition("Options  ─")[2].split("\n\n", 1)[0]
    flags = {flag for line in options.splitlines() if line.startswith("-")
             for flag in FLAG.findall(line.split("  ", 1)[0])}
    usage = page.partition("Usage  ─")[2].splitlines()[1].strip()
    if not usage.startswith(name) or "--help" not in flags:
        raise ValueError(f"{name} has incomplete help")
    yield name, usage, flags
    for child in re.findall(r"^[├└]─ ([a-z-]+)  ", page, re.MULTILINE):
        yield from pages(program, (*args, child))


def check(program, text):
    blocks = HEADER.split(text)
    sections = dict(zip(blocks[1::2], blocks[2::2], strict=True))
    if 2 * len(sections) + 1 != len(blocks):
        raise ValueError("Duplicate command headings")
    commands = {name: (usage, flags) for name, usage, flags in pages(program)}
    if commands.keys() != sections.keys():
        raise ValueError(f"Different command sets {commands.keys() ^ sections.keys()}")
    distinct = set()
    for name, (usage, flags) in commands.items():
        page = sections[name].split("\n## ", 1)[0]
        if f"**Usage** `{usage}`" not in page or "```sh\n" not in page:
            raise ValueError(f"{name} needs current usage and an example")
        rows = [line.split("|")[1:3] for line in page.splitlines() if line.startswith("| `-")]
        documented = set()
        for option, description in rows:
            if len(description.strip()) < 12:
                raise ValueError(f"{name} needs an explanation of {option}")
            documented.update(FLAG.findall(option))
        if name != "shardpacer" and "[Global options](#global-options)" in page:
            documented.update(commands["shardpacer"][1] - {"-V", "--version"})
        if documented != flags:
            raise ValueError(f"{name} has different switches {documented ^ flags}")
        distinct.update(flags)
    anchors = re.findall(r'<a id="([^"]+)"></a>', text)
    if len(anchors) != len(set(anchors)):
        raise ValueError("Duplicate anchor")
    for href in re.findall(r"\]\(([^)]+)\)", text):
        url = urlsplit(href)
        if url.scheme or url.netloc:
            continue
        target = ROOT / unquote(url.path)
        if url.path.endswith("/"):
            if not target.is_dir():
                raise ValueError(f"Missing directory {href}")
        elif url.path and not target.is_file():
            raise ValueError(f"Missing file {href}")
        if not url.path and url.fragment and unquote(url.fragment) not in anchors:
            raise ValueError(f"Missing anchor {href}")
    print(f"README matches {len(commands)} help pages and {len(distinct)} switches")


if __name__ == "__main__":
    check(Path(sys.argv[1]).resolve(strict=True), (ROOT / "README.md").read_text())
