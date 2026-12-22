"""GitHub draft transport. Only the local, verified handoff can publish the release."""

from __future__ import annotations

import http.client
import json
import os
import subprocess
import sys
import time
import urllib.parse
from pathlib import Path

import paket as pkg
from paket import require

REPO = "cdoehn/shardpacer"
REPO_ID = 1478152172
BASE = "repos/" + REPO


def api(endpoint, *, method="GET", body=None, raw=False, pages=False):
    args = ["gh", "api", "--hostname", "github.com", "--method", method, endpoint]
    if pages:
        args += ["--paginate"]
    if body is not None:
        args += ["--input", "-", "-H", "Content-Type: application/json"]
        body = pkg.encode(body)
    if raw:
        args += ["-H", "Accept: application/octet-stream"]
    result = subprocess.run(args, input=body, stdout=subprocess.PIPE, check=True).stdout
    if pages:
        # gh versions before --slurp concatenate complete JSON pages.
        items = []
        pages_json = result.decode().strip()
        while pages_json:
            page, end = json.JSONDecoder().raw_decode(pages_json)
            require(isinstance(page, list), "Expected a list of releases or attachments")
            items.extend(page)
            pages_json = pages_json[end:].lstrip()
        return items
    return result if raw or not result else json.loads(result)


def verify_release_repository():
    """Only the public original can receive the product tag or its assets."""
    repo = api(BASE)
    require(
        repo.get("full_name") == REPO
        and repo.get("id") == REPO_ID
        and repo.get("visibility") == "public"
        and repo.get("private") is False
        and repo.get("fork") is False
        and repo.get("archived") is False,
        "Expected the public ShardPacer release repository",
    )


class GitHub:
    def __init__(self, commit):
        self.commit = commit
        self.tag = pkg.TAG
        self.marker = f"ShardPacer {self.tag}\n\nLinux x86-64 · {commit}"
        notes = pkg.ROOT / ".github/releases" / f"{self.tag}.md"
        if notes.is_file():
            self.marker += "\n\n" + notes.read_text(encoding="utf-8").strip()

    def check_target(self):
        verify_release_repository()
        ref = api(BASE + "/git/ref/tags/" + self.tag)["object"]
        if ref["type"] == "tag":
            ref = api(BASE + "/git/tags/" + ref["sha"])["object"]
        require(ref["type"] == "commit" and ref["sha"] == self.commit, "Tag target mismatch")

    def find(self):
        items = [r for r in api(BASE + "/releases?per_page=100", pages=True) if r["tag_name"] == self.tag]
        require(len(items) <= 1, "Duplicate releases")
        if not items:
            return None
        release = items[0]
        require(
            release["body"] == self.marker and not release["prerelease"], "Unexpected release or draft owner"
        )
        return release

    def start(self):
        self.check_target()
        existing = self.find()
        if existing:
            return existing
        return api(
            BASE + "/releases",
            method="POST",
            body={
                "tag_name": self.tag,
                "target_commitish": self.commit,
                "draft": True,
                "name": f"ShardPacer {self.tag}",
                "body": self.marker,
            },
        )

    def assets(self, release):
        entries = api(f"{BASE}/releases/{release['id']}/assets?per_page=100", pages=True)
        require(len({x["name"] for x in entries}) == len(entries), "Duplicate attachments")
        return {x["name"]: x for x in entries}

    def download(self, asset):
        require(asset["state"] == "uploaded", "Interrupted upload")
        raw = api(f"{BASE}/releases/assets/{asset['id']}", raw=True)
        require(len(raw) == asset["size"], "Incomplete download")
        return raw

    def fetch(self, release):
        return {name: self.download(a) for name, a in self.assets(release).items()}

    def put(self, release, name, data):
        current = self.find()
        require(current["id"] == release["id"] and current["draft"], "Draft changed")
        # GitHub requires a fixed byte count. Streaming stdin via gh can send chunked data.
        path = f"/{BASE}/releases/{release['id']}/assets?" + urllib.parse.urlencode({"name": name})
        headers = {
            "Authorization": "Bearer " + os.environ["GH_TOKEN"],
            "Content-Type": "application/octet-stream",
            "Content-Length": str(len(data)),
            "User-Agent": "ShardPacer-release",
        }
        connection = http.client.HTTPSConnection("uploads.github.com", timeout=120)
        try:
            connection.request("POST", path, body=data, headers=headers)
            response = connection.getresponse()
            response.read()
            require(response.status == 201, f"Upload failed for {name} with HTTP {response.status}")
        finally:
            connection.close()

    def discard_partial(self, release, asset):
        current = self.find()
        require(
            current["id"] == release["id"] and current["draft"] and asset["state"] == "starter",
            "Only failed uploads in our draft may be removed",
        )
        api(f"{BASE}/releases/assets/{asset['id']}", method="DELETE")

    def publish(self, release):
        return api(f"{BASE}/releases/{release['id']}", method="PATCH", body={"draft": False})


def upload(remote, files):
    pkg.verify(files, remote.commit)
    release = remote.start()
    current = remote.assets(release)
    require(current.keys() <= files.keys(), "Unrecognized attachment")
    missing = []
    for name, raw in files.items():
        asset = current.get(name)
        if asset and asset["state"] == "starter":
            remote.discard_partial(release, asset)
            asset = None
        if asset:
            require(remote.download(asset) == raw, f"Conflicting attachment {name}")
        else:
            missing.append(name)
    require(release["draft"] or not missing, "Incomplete published release")
    for name in sorted(missing, key=lambda n: (n == pkg.CHECKSUMS, n)):
        remote.put(release, name, files[name])
    remote.check_target()
    require(remote.fetch(release) == files, "Draft differs from Linux build")


def workflow(action, directory):
    commit = os.environ["GITHUB_SHA"]
    require(
        os.environ["GITHUB_REPOSITORY"] == REPO
        and os.environ.get("GITHUB_REPOSITORY_ID") == str(REPO_ID)
        and os.environ.get("GITHUB_EVENT_NAME") == "push"
        and os.environ["GITHUB_REF"] == "refs/tags/" + pkg.TAG
        and pkg.output("git", "rev-parse", "HEAD") == commit,
        "Unexpected workflow context",
    )
    remote = GitHub(commit)
    if action == "draft":
        require(remote.start()["draft"], "Published releases are immutable")
    elif action == "build":
        directory.mkdir(mode=0o700)
        started = time.monotonic()
        files = pkg.build(commit)
        print(f"Linux-Paket mit Lizenzprüfung in {time.monotonic() - started:.2f} s erstellt")
        for name, data in files.items():
            (directory / name).write_bytes(data)
        print(json.dumps(pkg.hashes(files), sort_keys=True))
    elif action == "upload":
        upload(remote, {p.name: p.read_bytes() for p in directory.iterdir()})
    else:
        raise ValueError(action)


if __name__ == "__main__":
    workflow(sys.argv[1], Path(sys.argv[2]))
