"""Isolated test tags. No GitHub writes and no product approval."""

import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import abnahme
import github_release as gh
import paket as pkg
import uebergabe as transfer

COMMIT = "4" * 40


class Remote:
    def __init__(self):
        self.commit = COMMIT
        self.release = {"draft": True, "id": 73, "tag_name": "isolated-test"}
        self.contents = {}
        self.starter = None
        self.published = 0

    def start(self):
        return self.release

    def find(self):
        return self.release.copy()

    def assets(self, release):
        items = {name: {"state": "uploaded", "name": name} for name in self.contents}
        if self.starter:
            items[self.starter] = {"state": "starter", "name": self.starter}
        return items

    def download(self, asset):
        return self.contents[asset["name"]]

    def discard_partial(self, release, asset):
        self.starter = None

    def fetch(self, release):
        return self.contents.copy()

    def put(self, release, name, data):
        if self.starter is False and self.contents:
            self.starter = name
            raise ConnectionError("interrupted upload")
        self.contents[name] = data

    def check_target(self):
        pass

    def publish(self, release):
        self.published += 1
        self.release["draft"] = False
        raise ConnectionError("publication response lost")


class ReleaseTest(unittest.TestCase):
    def test_workflow_uses_runner_directory_in_steps(self):
        workflow = (pkg.ROOT / ".github/workflows/release.yml").read_text()
        self.assertIn(f"tags: ['{pkg.TAG}']", workflow)
        self.assertNotIn("runner.temp", workflow)
        self.assertIn(f"github.repository == '{gh.REPO}'", workflow)
        self.assertIn(f"github.event.repository.id == {gh.REPO_ID}", workflow)
        self.assertIn("github.event.repository.private == false", workflow)
        self.assertIn("github.event.repository.fork == false", workflow)
        self.assertIn("!github.event.deleted", workflow)
        for action in ("draft", "build", "upload"):
            self.assertIn(f'"$WORKER" {action} "$RUNNER_TEMP/shardpacer-release"', workflow)

    def test_public_release_requires_original_repository(self):
        repo = {
            "id": 1478152172,
            "full_name": "cdoehn/shardpacer",
            "visibility": "public",
            "private": False,
            "archived": False,
            "fork": False,
        }
        with patch.object(gh, "api", return_value=repo) as api:
            gh.verify_release_repository()
            api.assert_called_once_with(gh.BASE)
        for key, value in (
            ("id", 1), ("full_name", "copy/shardpacer"), ("visibility", "private"),
            ("private", True), ("archived", True), ("fork", True), ("id", None),
        ):
            with self.subTest(key=key, value=value), patch.object(
                gh, "api", return_value={**repo, key: value}
            ) as api:
                with self.assertRaisesRegex(ValueError, "release repository"):
                    gh.GitHub(COMMIT).start()
                api.assert_called_once_with(gh.BASE)

    def test_workflow_binds_repository_event_tag_and_checkout_before_any_write(self):
        ctx = {
            "GITHUB_REPOSITORY": gh.REPO,
            "GITHUB_REPOSITORY_ID": str(gh.REPO_ID),
            "GITHUB_EVENT_NAME": "push",
            "GITHUB_REF": "refs/tags/" + pkg.TAG,
            "GITHUB_SHA": COMMIT,
        }
        with patch.dict(gh.os.environ, ctx), patch.object(pkg, "output", return_value=COMMIT):
            with patch.object(gh.GitHub, "start", return_value={"draft": True}) as start:
                gh.workflow("draft", Path("."))
                start.assert_called_once()
            for key, value in (
                ("GITHUB_REPOSITORY", "copy/shardpacer"), ("GITHUB_REPOSITORY_ID", "1"),
                ("GITHUB_EVENT_NAME", "pull_request"), ("GITHUB_REF", "refs/tags/v1.0.8"),
                ("GITHUB_REF", "refs/tags/v1.2.0"),
                ("GITHUB_REF", "refs/tags/v1.2.1"),
                ("GITHUB_REF", "refs/tags/v1.3.0"),
                ("GITHUB_REF", "refs/tags/v1.4.0"),
                ("GITHUB_REF", "refs/tags/v1.5.0"),
                ("GITHUB_SHA", "a" * 40),
            ):
                with self.subTest(key=key), patch.dict(gh.os.environ, {key: value}), patch.object(gh, "api") as api:
                    with self.assertRaisesRegex(ValueError, "workflow context"):
                        gh.workflow("draft", Path("."))
                    api.assert_not_called()

    def test_upload_exact_bytes_and_reject_failed_request(self):
        remote = gh.GitHub(COMMIT)
        release = {"draft": True, "id": 13}
        data = b"\x00\xff\r\n"
        with (
            patch.object(remote, "find", return_value=release),
            patch.dict(gh.os.environ, GH_TOKEN="isolated"),
            patch.object(gh.http.client, "HTTPSConnection") as https,
        ):
            connection = https.return_value
            response = connection.getresponse.return_value
            response.status = 201
            remote.put(release, "demo+pkg.tar.gz", data)
            https.assert_called_once_with("uploads.github.com", timeout=120)
            args, kwargs = connection.request.call_args
            self.assertEqual(args, ("POST", f"/{gh.BASE}/releases/13/assets?name=demo%2Bpkg.tar.gz"))
            self.assertEqual(kwargs["body"], data)
            self.assertEqual(kwargs["headers"]["Content-Length"], str(len(data)))
            self.assertEqual(kwargs["headers"]["Content-Type"], "application/octet-stream")
            connection.close.assert_called_once()
            response.status = 411
            with self.assertRaisesRegex(ValueError, "HTTP 411"):
                remote.put(release, "test", data)
            self.assertEqual(connection.close.call_count, 2)

    def test_previous_draft_is_ignored_when_resuming_a_patch_release(self):
        remote = gh.GitHub(COMMIT)
        prior = {"tag_name": "v1.2.0", "prerelease": False, "draft": True, "body": "old candidate"}
        current = {"tag_name": pkg.TAG, "prerelease": False, "draft": True, "body": remote.marker}
        published = {"tag_name": "v1.2.1", "prerelease": False, "draft": False, "body": "old release"}
        previous = {"tag_name": "v1.3.0", "prerelease": False, "draft": True, "body": "earlier draft"}
        last = {"tag_name": "v1.5.0", "prerelease": False, "draft": False, "body": "last release"}
        old = [prior, published, previous, last]
        pages = [old, [*old, current], [current, *reversed(old)]]
        with patch.object(gh, "api", side_effect=pages) as api:
            self.assertIsNone(remote.find())
            self.assertIs(remote.find(), current)
            self.assertIs(remote.find(), current)
            for call in api.call_args_list:
                self.assertEqual(call.args, (gh.BASE + "/releases?per_page=100",))
                self.assertEqual(call.kwargs, {"pages": True})

    def test_resume_rejects_relabelled_draft_and_duplicate_target(self):
        remote = gh.GitHub(COMMIT)
        current = {"tag_name": pkg.TAG, "prerelease": False, "draft": True, "body": remote.marker}
        previous = dict(current, body=remote.marker.replace(pkg.TAG, "v1.5.0"))
        for values, reason in (([previous], "Unexpected release"), ([current, current], "Duplicate releases")):
            with self.subTest(reason=reason), patch.object(gh, "api", return_value=values) as api:
                with self.assertRaisesRegex(ValueError, reason):
                    remote.find()
                api.assert_called_once_with(gh.BASE + "/releases?per_page=100", pages=True)

    def test_resume_requires_exact_release_notes(self):
        remote = gh.GitHub(COMMIT)
        notes = (pkg.ROOT / ".github/releases" / f"{pkg.TAG}.md").read_text().strip()
        self.assertIn(notes, remote.marker)
        release = {"tag_name": pkg.TAG, "prerelease": False, "draft": False, "body": remote.marker}
        with patch.object(gh, "api", return_value=[release]):
            self.assertEqual(remote.find(), release)
            release["body"] += " changed"
            with self.assertRaisesRegex(ValueError, "Unexpected release"):
                remote.find()

    def setUp(self):
        self.remote = Remote()
        self.build = {"commit": COMMIT, "tag": pkg.TAG, "target": pkg.TARGET, "profile": "release"}
        self.products = {pkg.BINARY: b"app", pkg.PLUGIN: b"lib"}
        self.docs = {"a/LICENSE": b"full text", "b/LICENSE": b"full text 2", "b/NOTICE": b"notice"}
        self.parts = [
            {
                "name": "a",
                "version": "1",
                "kind": "direct",
                "license": "MIT",
                "documents": ["a/LICENSE"],
                "sources": [],
            },
            {
                "name": "b",
                "version": "2",
                "kind": "transitive",
                "license": "Apache-2.0",
                "documents": ["b/LICENSE", "b/NOTICE"],
                "sources": [],
            },
        ]
        self.sources = {}

    def files(self):
        return pkg.distribution(self.products, self.build, self.parts, self.docs, self.sources)

    def test_bundled_sqlite_version_is_checked_at_the_patch_boundary(self):
        for version in ("3.51.3", "3.51.10", "3.55.0"):
            src = f'#define SQLITE_VERSION        "{version}"'.encode()
            self.assertEqual(pkg.sqlite_version(src), version)
        for version in ("3.9.9", "3.51.2", "3.51.2.1"):
            with self.assertRaisesRegex(ValueError, "or later required"):
                pkg.sqlite_version(f'#define SQLITE_VERSION "{version}"'.encode())
        with self.assertRaisesRegex(ValueError, "Missing SQLite version"):
            pkg.sqlite_version(b"#define SQLITE_VERSION_NUMBER 3055000")

    def test_license_inventory_requires_bundled_sqlite(self):
        with (
            patch.object(pkg, "runtime_graph", return_value=[]),
            self.assertRaisesRegex(ValueError, "Bundled SQLite missing"),
        ):
            pkg.licenses()

    def test_exact_license_annex_without_unrelated_sources(self):
        files = self.files()
        gh.upload(self.remote, files)
        pkg.verify(self.remote.contents, COMMIT)
        self.assertNotIn(pkg.SOURCES, files)
        self.assertNotIn("development-only", str(json.loads(files[pkg.INVENTORY])))
        for name, raw in self.docs.items():
            self.assertEqual(pkg.read_archive(files[pkg.NOTICES])[name], raw)
            self.assertEqual(pkg.read_archive(files[pkg.PACKAGE])[pkg.LICENSE_DIR + name], raw)
        del self.docs["b/NOTICE"]
        with self.assertRaises(ValueError):
            self.files()
        with self.assertRaises(ValueError):
            pkg.select_license({"name": "unknown", "license": None})

    def test_scoped_sources_required_and_recoverable_partial_upload(self):
        self.products["bin/fixture"] = b"modified program"
        self.parts.append(
            {
                "name": "fixture",
                "version": "3",
                "kind": "separate",
                "license": "LicenseRef-Example",
                "documents": ["fixture/LICENSE"],
                "sources": ["fixture/main.c", "fixture/Makefile"],
            }
        )
        self.docs["fixture/LICENSE"] = b"test license requiring sources and a build file"
        self.sources["fixture/main.c"] = b"/* local edit */ int main(void) { return 0; }"
        with self.assertRaisesRegex(ValueError, "Missing source"):
            self.files()
        self.sources["fixture/Makefile"] = b"all:\n\tcc main.c\n"
        self.sources["unrelated/test.py"] = b"not part of fixture"
        with self.assertRaisesRegex(ValueError, "Unmapped sources"):
            self.files()
        del self.sources["unrelated/test.py"]
        files = self.files()
        self.remote.starter = False
        with self.assertRaises(ConnectionError):
            gh.upload(self.remote, files)
        self.assertTrue(self.remote.release["draft"])
        self.assertEqual(len(self.remote.contents), 1)
        gh.upload(self.remote, files)
        gh.upload(self.remote, files)
        self.assertEqual(self.remote.contents, files)
        self.assertEqual(pkg.read_archive(files[pkg.SOURCES]), self.sources)

    def test_corruption_stale_build_wrong_identity_and_unexpected_files(self):
        files = self.files()
        with self.assertRaises(ValueError):
            pkg.verify(files, "3" * 40)
        contents = pkg.read_archive(files[pkg.PACKAGE])
        contents[pkg.BINARY] = b"other binary"
        files[pkg.PACKAGE] = pkg.archive(contents)
        files[pkg.CHECKSUMS] = pkg.checksums(files)
        with self.assertRaises(ValueError):
            gh.upload(self.remote, files)
        self.remote.contents["obsolete"] = b"old"
        with self.assertRaises(ValueError):
            gh.upload(self.remote, self.files())
        self.assertTrue(self.remote.release["draft"])
        with self.assertRaises(ValueError):
            pkg.archive({"../../bad": b"ignored"})

    def test_never_publish_on_unverified_gate_or_changed_bytes(self):
        files = self.files()
        gh.upload(self.remote, files)
        for proof in ("", "ready"):
            with self.assertRaises(ValueError):
                transfer.finish(self.remote, self.remote.find(), files, lambda proof=proof: proof)
        self.remote.contents[pkg.PACKAGE] = b"stale"
        with self.assertRaises(ValueError):
            transfer.finish(self.remote, self.remote.find(), files, lambda: "1" * 64)
        self.assertEqual(self.remote.published, 0)

    def test_resume_after_publish_does_not_duplicate(self):
        files = self.files()
        gh.upload(self.remote, files)
        with self.assertRaises(ConnectionError):
            transfer.finish(self.remote, self.remote.find(), files, lambda: "1" * 64)
        result = transfer.finish(self.remote, self.remote.find(), files, lambda: "1" * 64)
        self.assertEqual(result["sha256"], pkg.hashes(files))
        self.assertEqual(self.remote.published, 1)

    def test_lost_publish_reply_cannot_rebind_identical_files_to_another_release(self):
        files = self.files()
        gh.upload(self.remote, files)
        original = self.remote.find()
        with self.assertRaises(ConnectionError):
            transfer.finish(self.remote, original, files, lambda: "1" * 64)
        self.remote.release["id"] += 1
        with self.assertRaisesRegex(ValueError, "Release changed during acceptance"):
            transfer.finish(self.remote, original, files, lambda: "1" * 64)
        self.assertEqual(self.remote.published, 1)
        self.remote.release["id"] = original["id"]
        result = transfer.finish(self.remote, original, files, lambda: "1" * 64)
        self.assertEqual((result["tag"], result["commit"]), (pkg.TAG, COMMIT))
        self.assertEqual(result["release"], original["id"])
        self.assertEqual(self.remote.published, 1)

    def test_tag_target_and_interrupted_push_in_isolated_git(self):
        with tempfile.TemporaryDirectory() as name:
            path = Path(name)
            origin = path / "origin"
            subprocess.run(["git", "init", "-q", "--bare", origin], check=True)

            def git(*args):
                return subprocess.check_output(["git", *args], cwd=path, text=True).strip()

            git("init", "-q")
            git("remote", "add", "origin", str(origin))
            with patch.object(transfer, "git", git), patch.object(pkg, "TAG", "v1-isolated"):
                git(
                    "-c",
                    "user.email=fixture@localhost",
                    "-c",
                    "user.name=fixture",
                    "commit",
                    "-qm",
                    "test",
                    "--allow-empty",
                )
                commit = git("rev-parse", "HEAD")
                transfer.ensure_tag(commit)
                transfer.ensure_tag(commit)
                with self.assertRaises(ValueError):
                    transfer.ensure_tag(COMMIT)
                self.assertEqual(git("ls-remote", "origin").split(), [commit, "refs/tags/v1-isolated"])

    def test_both_effective_profiles_and_cpu_baseline(self):
        pkg.check_profiles((pkg.ROOT / "Cargo.toml").read_text())
        args = " -C opt-level=3 -C lto=thin -C codegen-units=16"
        log = "\n".join(
            "Running " + chr(96) + "rustc --crate-name " + target + args + chr(96)
            for target in ["shardpacer --crate-type bin", "shardpacer_pytest --crate-type cdylib"]
        )
        self.assertEqual(pkg.effective(log)[pkg.PLUGIN], abnahme.STANDARD)
        for changed in (
            log.replace("units=16", "units=1", 1),
            log.replace("lto=thin", "lto=fat"),
            log.replace(args, args + " -Ctarget-cpu=native"),
            log.splitlines()[0],
        ):
            with self.assertRaises(ValueError):
                pkg.effective(changed)


if __name__ == "__main__":
    unittest.main()
