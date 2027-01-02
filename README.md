<h1 align="center">
  <img src="docs/branding/shardpacer.svg" alt="ShardPacer" width="560">
</h1>

[![Tests on Ubuntu 24.04 and 26.04](https://github.com/cdoehn/shardpacer/actions/workflows/tests.yml/badge.svg?branch=dev&event=workflow_dispatch)](https://github.com/cdoehn/shardpacer/actions/workflows/tests.yml?query=branch%3Adev)
[![Release v1.5.1](https://img.shields.io/badge/release-v1.5.1-236b42)](https://github.com/cdoehn/shardpacer/releases/tag/v1.5.1)
[![Linux x86-64](https://img.shields.io/badge/Linux-x86__64-444444?logo=linux&logoColor=white)](#requirements)
[![Ubuntu CI targets](https://img.shields.io/badge/Ubuntu_CI-24.04_%7C_26.04-E95420?logo=ubuntu&logoColor=white)](#ci)
[![Rust toolchain](https://img.shields.io/badge/Rust-1.97.1-95522b?logo=rust&logoColor=white)](rust-toolchain.toml)
[![pytest 9.x](https://img.shields.io/badge/pytest-9.x-3776AB?logo=pytest&logoColor=white)](#requirements)

ShardPacer distributes a batch of tests across Linux machines over SSH. One controller tracks available workers, learns how long each test takes on each runner, and schedules work to finish the batch as early as possible. Submit a normal pytest repository without adding ShardPacer files to it.

A **batch** is one request to run a selection against one snapshot. If you send the same 500 tests again as a new request, the two runs have independent IDs and priorities. Raise the priority of an urgent batch while the others are running. Already started tests keep their slots until they finish.

ShardPacer v1.5.1 supports pytest, [Rust tests with Cargo](#cargo-preview), [C and C++ tests with CTest](#ctest-preview), [Flutter unit and widget tests](#flutter-preview), [local Android JVM tests](#android-preview) and [external script jobs](#script-jobs). The controller and adapters are written in Rust. Each runner needs the toolchain for the selected workload.

On `dev`, the [Gradle JVM adapter](#gradle-preview) also runs standard Java and Kotlin tests without an Android SDK. The [Go adapter](#go-preview) distributes whole packages from a Go module. The [Vitest](#vitest-preview) and [Jest](#jest-preview) adapters run JavaScript and TypeScript files.

**Source** · [Rust entry point](src/main.rs) · [Library](src/lib.rs) · [Scheduler](src/scheduler/) · [Runner](src/runner/) · [Adapters](src/adapters/) · [Helper crates](crates/) · [Integration tests](tests/) · [Benchmarks](benches/)

**Guides** · [Architecture](docs/architecture/) · [Installation](docs/installation/) · [Configuration](docs/configuration/) · [Development](docs/development/) · [Troubleshooting](docs/troubleshooting/)

<a id="contents"></a>
## Contents

1. [Quickstart](#quickstart) · [Requirements](#requirements) · [Installation](#install) · [First batch](#first-batch)
2. [Operator’s guide](#operations) · [Groups and retries](#groups) · [Scheduling and data](#scheduling) · [Cargo](#cargo-preview) · [CTest](#ctest-preview) · [Flutter](#flutter-preview) · [Go](#go-preview) · [Vitest](#vitest-preview) · [Jest](#jest-preview) · [Gradle JVM](#gradle-preview) · [Android JVM](#android-preview)
3. [Automation](#automation) · [Exit codes](#exit-codes) · [Settings](#settings)
4. [Command reference](#commands) · [Global options](#global-options) · [Internal processes](#internal)
5. [Testing and CI](#ci) · [Troubleshooting](#troubleshooting) · [Project documents and licenses](#documents)

<a id="quickstart"></a>
## 1. Quickstart

<a id="requirements"></a>
### Requirements

| Where | What to prepare |
| --- | --- |
| Controller | Linux x86-64 with glibc, ShardPacer, Git, an OpenSSH client, and a writable local state directory. Start one controller under your own account. |
| Each runner | Linux, the same ShardPacer build, an SSH server accepting your key without a password prompt, and a trusted SSH host key on the controller. A controller can also register its own machine over SSH. |
| Isolation and disk | Bubblewrap with `--overlay-src` and `--overlay`, working unprivileged user and PID namespaces, and a disk-backed state directory. The default free-space reserve is 10,000,000,000 bytes per runner. Leave extra space for the snapshot, build files and outputs. |
| pytest runner | CPython 3.10 or later with `pytest >=9.0.0,<10`, project dependencies and required plugins already available. Use a matching environment on each eligible runner. The compatibility checks use pytest 9.0.0 and 9.2.0. |
| Cargo runner | An installed Linux Rust toolchain with Cargo, rustc, a linker and the dependencies needed by the submitted project. See [Cargo](#cargo-preview). |
| CTest runner | CMake and CTest 3.21 or newer, Make or Ninja, a suitable C/C++ toolchain and the project dependencies. See [CTest](#ctest-preview). |
| Vitest or Jest runner | Node.js, a compatible package manager or prepared modules, and the local [Vitest](#vitest-preview) or [Jest](#jest-preview) package. |
| Go runner | A Linux Go SDK compatible with the module and its dependencies. Use the same toolchain on each runner. See [Go](#go-preview). |
| Gradle JVM runner | A compatible JDK, the project’s Gradle wrapper with test dry-run support, and a [JVM profile](#gradle-preview). |
| Android JVM runner | A Linux JDK, Android platform and Build Tools matching the Gradle project, and a [runner profile](#android-preview). |
| Script runner | The executable, libraries and configuration required by the job. See [external script jobs](#script-jobs). |
| Flutter runner | A prepared Linux Flutter SDK with Dart and the local test engine, plus access to the project dependencies. See [Flutter](#flutter-preview). |

The [manual CI workflow](#ci) targets Ubuntu 24.04 LTS and 26.04 LTS on x86-64. Check Bubblewrap capabilities on each machine. The package shipped by an older distribution may need an upgrade. Test the actual runner with `runner check` before sending a batch.

```sh
bwrap --version
bwrap --help | grep -- --overlay-src
bwrap --unshare-user --unshare-pid --ro-bind / / /usr/bin/true
/usr/bin/python3 -m pytest --version
```

<a id="install"></a>
### Install the release

For Ubuntu on amd64, the [signed APT repository](https://cdoehn.github.io/shardpacer/) lists the available package and setup instructions. Check the candidate version with `apt-cache policy shardpacer` and use the same version on every machine. If you have an older manual installation, check `command -v shardpacer` for a binary earlier in your `PATH`.

To install the v1.5.1 archive directly, sign in with `gh` using an account that can read the repository. Run these commands in a new directory on each machine, or copy the verified installation tree to each runner. The checksum file covers the complete set of downloads.

```sh
gh release download v1.5.1 --repo cdoehn/shardpacer --dir downloads
(cd downloads && sha256sum -c SHA256SUMS)
prefix="$HOME/.local/opt/shardpacer-1.5.1"
mkdir -p "$prefix"
tar -xzf downloads/shardpacer-1.5.1-x86_64-unknown-linux-gnu.tar.gz -C "$prefix"
export PATH="$prefix/bin:$PATH"
shardpacer --version
```

Keep `bin/shardpacer` and `lib/shardpacer/_shardpacer_pytest.so` under the same prefix. The installed pair runs independently of the source checkout and SpecRoad. For a remote account whose non-interactive SSH shell has a different `PATH`, supply the absolute runner path using `runner add --binary`.

<a id="build"></a>
### Build from source

Use the Rust toolchain in [rust-toolchain.toml](rust-toolchain.toml), a C compiler for bundled SQLite and a Python development installation for PyO3. Build the whole workspace so the native extension is present.

```sh
cargo build --locked --workspace --release
prefix="$HOME/.local/opt/shardpacer-dev"
install -Dm755 target/release/shardpacer "$prefix/bin/shardpacer"
install -Dm755 target/release/libshardpacer_pytest.so "$prefix/lib/shardpacer/_shardpacer_pytest.so"
export PATH="$prefix/bin:$PATH"
shardpacer --version
```

The standard release uses optimization level 3, ThinLTO, 16 code generation units and no incremental compilation. `cargo build --locked --workspace --profile release-max` selects an optional local build with FatLTO and one code generation unit. Its output lives in `target/release-max`. The optional `release-max` profile is untested. Its runtime benefit is unknown. This profile has no release performance guarantee. These settings apply to ShardPacer itself.

<a id="first-batch"></a>
### Run your first batch

Start in a pytest repository. Replace the example SSH destination, executable and interpreter with real paths on the runner. Verify its host key independently and record it in your SSH known-hosts file first. The interpreter or virtual environment must be available to the remote account.

```sh
shardpacer server start
shardpacer server status
shardpacer runner add worker-a --ssh ci@worker-a.example.org --slots 2 \
  --binary /home/ci/.local/opt/shardpacer-1.5.1/bin/shardpacer \
  --known-hosts "$HOME/.ssh/known_hosts"
shardpacer runner check worker-a

python_env=/home/ci/venvs/app/bin/python
shardpacer test list --repo . --snapshot HEAD --env "$python_env"
batch=$(shardpacer batch submit --repo . --snapshot HEAD --env "$python_env" --all --priority 5)
shardpacer status --batch "$batch"
shardpacer batch wait "$batch"
shardpacer batch results "$batch"
```

`batch submit` returns as soon as the controller accepts the selection. `batch wait` returns its [terminal exit code](#exit-codes). If the controller is recording the final commit time for this batch, the command waits for that operation to finish. A restart during that interval preserves the outcome and reports the missing time. You can leave the controller running for the next submission. Use `shardpacer server stop` when you want to stop the service.

<a id="operations"></a>
## 2. Operator’s guide

<a id="groups"></a>
### Select tests, keep fixtures together and control retries

Copy selectors exactly from `test list`. Quote parameterized pytest names to protect shell metacharacters. A tests file contains one selector per line. Keep it outside the submitted repository so writing the file leaves the snapshot alone.

```sh
tests=$(mktemp)
shardpacer test list --repo . --snapshot WORKTREE --env "$python_env" > "$tests"
shardpacer batch submit --repo . --snapshot WORKTREE --env "$python_env" \
  --tests-from "$tests" --request-id nightly-42
```

ShardPacer records the root directory and configuration file that pytest selects during discovery, including the absence of a configuration file. Each shard uses the same snapshot-relative settings even if a nested directory contains its own `pytest.ini`. Discovery reports configurations outside the snapshot before the batch starts.

A session with at least 128 full node IDs from one ordinary Python file can pass the file once to pytest. The native hook selects the approved items in order. Missing, repeated or unexpected IDs stop the session before the first test. Plugin deselections stay in effect. ShardPacer never starts a second session to retry a conflicting selection. Smaller sessions and selections across files keep their normal argument list.

For tests that share a fixture, give `--group` the selected node IDs that must run in one pytest process. Repeat it for each additional group. The shared working directory survives through the last group member. `--single-session` runs the whole selection together. A group file is a JSON array of arrays, for example `[["test_api.py::test_create","test_api.py::test_read"]]`.

```sh
shardpacer batch submit --repo . --snapshot HEAD --env "$python_env" --all \
  --group test_api.py::test_create test_api.py::test_read \
  --no-retry-test test_api.py::test_create
```

A retry replaces an interrupted attempt. A parallel copy is an explicit opt-in for independent pytest tests that are safe to run concurrently. Leave copies disabled for tests that share external state. If the submission reply is lost, resend **the same request** with its original `--request-id`. Reusing the ID with a different selection or adapter causes a conflict.

### Diagnose a batch or empty test list

Use the batch ID from `batch submit` as `BATCH`. For a CTest repository with a registered `native` environment, the last command checks discovery before another submission.

```bash
shardpacer batch results "$BATCH"
shardpacer batch attempts "$BATCH"
shardpacer batch diagnose "$BATCH"
shardpacer batch show "$BATCH"
shardpacer batch wait "$BATCH"
shardpacer test list --adapter ctest --repo . --snapshot HEAD --env native
```

Read `reason` on each confirmed result. For a failed attempt, inspect `diagnosis` in `batch attempts` and use `attempt logs` for the full output. Both `batch show` and `batch wait` include batch-wide hints in `diagnosis` when available. An empty CTest registry returns 0 from `test list` with a diagnostic on stderr or in the JSON reply. Check the build definitions and `configure_preset`. Submitting an empty selection returns 2.

<a id="batch-profiles"></a>
### Reuse settings from a successful batch

A controller can remember a working combination of adapter and runner environment. Once `batch wait` has returned zero, save a new name. After switching commits, inspect the profile and collect the current tests before submitting.

```sh
shardpacer batch wait "$BATCH" && shardpacer batch save-profile "$BATCH" local-tests
shardpacer batch profile local-tests
shardpacer test list --repo . --snapshot HEAD --profile local-tests
next=$(shardpacer batch submit --repo . --snapshot HEAD --profile local-tests --all)
shardpacer batch wait "$next"
```

The profile lives in the controller's SQLite database. It records the adapter, environment reference, Git options, `--single-session` and batch-wide `--no-retry`. It can refer to an existing CTest, Android or Flutter runner profile. Tool paths and named environments must still work on the runners. The controller checks them again for each new request. Reuse an existing name with `--profile`, or save a different name for changed settings.

Supply the repository, snapshot, selection and any groups, priority, request ID, per-test rules or permission for parallel copies each time. Script profiles require a fresh `--job-from` on submission. The saved settings exclude test names, parameters, job contents and results. Use an environment name or a local path without credentials.

Choose either `--profile` or explicit `--env`, adapter and Git options. Saved single-session execution rules out explicit groups. A batch-wide retry restriction rules out per-test retry settings. Text output names the selected profile on stderr, keeping stdout suitable for pipelines. With `--json`, read the selected settings in `profile`.

<a id="scheduling"></a>
### Scheduling, measurements and stored results

- **Focus.** Higher priorities win. At equal priority the current batch keeps focus, then arrival order breaks ties. Priority also applies to collecting a submission. A standalone `test list` uses spare capacity. Once the final work of a batch has started, free slots can serve the next batch before the last result arrives.
- **Learning.** ShardPacer can reuse a measured runtime across commits when the repository, adapter and full pytest node ID match. It checks the parameter evidence, Python environment, runner and performance class. For built-in Python dictionaries, it compares keys and values recursively, including types and insertion order. An exact `frozenset` can contribute a reusable time when every member has a complete typed representation. Its iteration order may differ between processes. A mutable `set`, an unsupported member or a subclass leaves that parameter opaque. Cycles, unsupported objects and deeply nested or oversized structures can still run, but their times do not train the scheduler. A relocated but equivalent environment can reuse the same measurements. Each runner contributes its latest valid runtime for the test. When the scheduler can compare runners, it defers automatic learning if a move would extend the remaining batch time by more than both 10% and one second. The gap stays open for a later run. Explicit measurement requests keep their priority. A changed snapshot gets a new execution ID and every batch runs its own tests. A worker slot is shared across batches and includes learning attempts and copies. Use `calibration run` to compare worker counts with a fixed pytest selection.
- **Git revision for builds.** For Cargo, CTest, Flutter, Gradle JVM and local Android JVM tests that read a version from Git, add `--git-revision` to both `test list` and `batch submit`. Use the same commit ID for both calls to pin the source even if the branch moves. `HEAD` resolves independently on each call. `WORKTREE` and folders without a commit cannot supply a revision. The default keeps Git metadata out of the build.
- **Read the commit ID.** With `--git-revision` alone, the runner creates a detached, read-only `HEAD`. Builds can use `git rev-parse HEAD`, `git rev-parse --short HEAD` or `git rev-parse --short=12 HEAD`. The short form is a prefix of the commit ID. It does not account for collisions in the original repository.
- **Read commit metadata.** For a build that needs `git log -1 --format=%s` or `git cat-file -t HEAD`, use `--git-revision --git-commit-object` for both commands. This requires Git on the runner. The single verified commit exposes the author, committer, message, any signature, tree ID and parent IDs. When exactly one local branch points to that commit, `git branch --show-current` returns its name. Otherwise `HEAD` stays detached. Branches are resolved when the snapshot is captured. Renaming a branch can therefore change the next build's view of the same commit.
- **Limits of the Git view.** The source files come from the snapshot. Their Git tree and blob objects, parent commits, tags, hooks, credentials, remotes and local configuration stay outside the view. Commands that need a tree or history, including `git show` and `git describe`, can fail. The extra metadata is opt-in and bound to this snapshot.
- **Python environment.** For a registered virtual environment, the runner sets `VIRTUAL_ENV` and puts its `bin` directory first in `PATH`. Python subprocesses inherit the same environment. Each pytest batch uses one random nonzero `PYTHONHASHSEED` from collection through retries. Worker-count trials in a calibration share one seed. This stabilizes hash-dependent iteration, but cannot stabilize directory order, object addresses or random test names.
- **Timing quality.** The Rust adapter measures test phases with the Linux monotonic clock. If pytest reports an invalid duration, the completed test keeps its actual outcome. The incomplete measurement cannot replace a valid runtime in the scheduler.
- **Automatic pytest sessions.** ShardPacer schedules tests individually. Just before dispatch it groups consecutive measured tests assigned to the same worker, using predicted test time on that host. Inside each automatic session, pytest runs the selected cases in collection order, even when the scheduler ranked a slower test first. Separate workers can still run concurrently. Use `--single-session` if the whole selection needs one process. Fixture use, plugins and parameters are allowed. Unmeasured tests run alone by default. To share startup across new parameter cases of the same function in the same file, enable `bundle_unmeasured_parameters`. Each case still gets its own result, runtime and acknowledgement. The worker checks elapsed test time and batch priority between cases. Use a single-member `--group` for a test that requires its own process. Tests marked `forked` also run separately. The forecast counts shared startup costs once per predicted invocation. Explicit groups and `--single-session` keep their required boundaries.
- **Skipped tests.** On `dev`, `batch tests`, `batch results`, `batch attempts` and the monitor show disabled and intentionally skipped CTest cases and ignored Gradle and Android JVM methods as `skipped`. They add no runtime sample. A missing executable or failed fixture still fails the batch. For the original receipt, inspect `attempt show` and its `adapter_report.ctest` or `adapter_report.android_jvm` fields.
- **Results.** A logical test can have several attempts. Use `batch results` for the confirmed result and `batch attempts` for the history. The controller checks artifact lengths and SHA-256 hashes, then commits the outcome, references and timing in SQLite before confirming delivery. A repeated identical delivery can recover its acknowledgement.
- **Filesystem visibility.** Each attempt gets private directories for `HOME`, `XDG_CACHE_HOME`, `/tmp` and `/var/tmp`. The runner creates them with mode `0700` regardless of the host umask and verifies their permissions before starting the tests. The host’s `/tmp` stays unchanged. Offline service checks can write to a private `/run/systemd` on disk. If `/etc/resolv.conf` links to the systemd resolver stub or its upstream configuration, the sandbox mounts that file read-only. POSIX shared memory at `/dev/shm` is private to the sandbox and disappears when it exits. No host service sockets or shared memory are exposed. Each regular file in the shared checkout has a single directory entry. ShardPacer uses reflinks when available and copies files once per snapshot otherwise. Logical cache size includes both objects and checkout files. Physical disk usage may be lower.
- **Database health.** The controller coalesces requests for live runner metrics. The batch overview refreshes from the controller every 500 ms. Switching to the Runners tab requests live resource probes over SSH. A stalled reader does not keep triggering probes. Each update reads the overview and requested detail pages from one snapshot. The monitor releases its SQLite read transaction before sending the in-memory update, so slow readers allow WAL recycling. The status stream shows SQLite and WAL bytes, free disk space, queue depth, average and maximum write time, lock waits and retries. A runner with a prolonged lock pauses new work until writes resume. Results are staged on disk before the runner commits them. Keep the controller and all runners on the same release. Stop work and back up the databases before upgrading from v1.0.1. The first open upgrades each database. Restore the backup before downgrading.
- **Maintenance.** Preview any cleanup first. Read the protected and unreachable entries. Add `--apply` to submit the operation and use `clean status` with its ID to follow work on each host. Reset requires an idle installation.

<a id="cargo-preview"></a>
### Run a Rust test

Install the same ShardPacer release on the controller and runner. From an ordinary Cargo project with at least one standard Rust test, run the following in a shell. The first selector is passed back as a single quoted argument.

```sh
selectors=$(shardpacer test list --adapter cargo --repo . --snapshot WORKTREE --env cargo)
first=$(printf '%s\n' "$selectors" | head -n 1)
test -n "$first" || exit 2
batch=$(shardpacer batch submit --adapter cargo --repo . --snapshot WORKTREE \
  --env cargo --test "$first")
shardpacer batch wait "$batch"
shardpacer --json batch results "$batch"
```

Each JSON selector includes the Cargo package, target kind, target name and full libtest name. Even when two workspace packages use the same target and test name, each selection belongs to just one package. Pass the entire JSON line back to the CLI. A compilation failure reports the snapshot and the Cargo diagnostic before admission. Replaying a request ID returns the original batch. Changing adapters under that ID is rejected. The runner builds in a private workspace using the submitted project's test profile, checks the toolchain, Linux target and lockfile, then selects the exact harness test. Ignored tests are left out. This first implementation builds again for each attempt. The recorded test duration covers harness execution. Build time still affects batch completion.

The runner prepares the workspace with `cargo test --workspace --no-run`. This also builds ordinary examples that integration tests may need. An example that fails to compile stops collection. Example and benchmark harnesses stay out of the list of selectable tests, even when their manifest sets `test = true`.

If your tests run `rustfmt` or `cargo fmt`, install the `rustfmt` component for the selected toolchain on each eligible runner. ShardPacer exposes `rustfmt` and `cargo-fmt` from that toolchain as read-only executables. Projects that do not use them can run with a minimal toolchain. If the build or a failing test reports a missing formatter, check the selected toolchain on the affected runner. The discovery error or the diagnosis in `batch attempts` names the missing program.

Cargo supports individually selected unit and integration tests using the standard harness. Pytest groups, per-test retry overrides and parallel copies are unavailable for Cargo. Omit `--adapter` to use pytest, including in repositories containing both Python and Rust.

<a id="ctest-preview"></a>
### Select C and C++ tests

Use a normal CMake project that registers its tests with CTest. The repository needs no ShardPacer configuration. Use the same profile on every eligible runner. Run the following in a project with at least one registered test.

```sh
selectors=$(shardpacer test list --adapter ctest --repo . --snapshot HEAD --env ctest)
first=$(printf '%s\n' "$selectors" | head -n 1)
test -n "$first" || exit 2
batch=$(shardpacer batch submit --adapter ctest --repo . --snapshot HEAD \
  --env ctest --test "$first")
shardpacer batch wait "$batch"
shardpacer --json batch results "$batch"
```

Use the exact registration names, one per line. Repeat `--test` to select multiple names or use `--all`. CTest adds required fixture setup and cleanup. A dependency only orders selected tests. Shared fixtures, dependencies and resource locks keep related registrations in one native invocation. Independent registrations can run on separate workers. Discovery and each invocation build from the snapshot in a private directory. ShardPacer uses one build job and one CTest job per slot. Each result includes the native status and duration. The first member also records any helper results.

Use `shardpacer --json attempt show ATTEMPT_ID` to inspect `record.result.adapter_report.ctest`. A disabled test or an intentional skip keeps its native status without supplying a measured runtime. If fixture setup fails, affected tests have status `notrun` and CTest still runs cleanup. A failed cleanup makes `batch wait` exit with code 1 even when every selected program passed. The report marks `invocation_failed` and preserves each program's actual outcome. A build failure during discovery identifies the snapshot, build configuration and compiler diagnostic.

On `dev`, if CTest registers no tests, `test list` returns 0 with an empty list. The hint goes to stderr in text mode or to `diagnosis` alongside `selectors: []` in JSON. Submitting `--all` returns 2 without creating a batch. Check the project's CMake options and configure presets. For example, if it uses CMake's `BUILD_TESTING` flag, set `"definitions": {"BUILD_TESTING": true}` in the runner profile. If the project provides a configure preset that enables tests, use its name for `configure_preset`. Run `test list` again with the same snapshot. ShardPacer never enables an option on its own.

The environment `ctest` selects `/usr/bin/ctest`, Unix Makefiles and `Release`. An absolute path to the native `bin/ctest` executable selects another CMake installation. For a different configuration, place a profile on the runner under `environments/native/ctest.json` within its state directory and select `--env native`.

```json
{
  "version": 1,
  "configuration": "Debug",
  "ctest": "/usr/bin/ctest",
  "ninja": "/usr/bin/ninja",
  "definitions": {"BUILD_TESTING": true},
  "configure_preset": "linux-debug"
}
```

Both `definitions` and `configure_preset` are optional. Use `definitions` for project switches. Each key must be unique and each value a JSON boolean. For example, `BUILD_TESTING` set to `true` passes `-DBUILD_TESTING:BOOL=ON`. Leave out `configure_preset` unless the snapshot defines that project preset in `CMakePresets.json` or an included file. Inherited project settings are supported. Select a preset compatible with the profile's generator, build type, tools and definitions.

ShardPacer uses the same options for discovery and execution. It keeps the build in its own directory even if the preset suggests an in-tree directory. Configuration fails before test execution if settings conflict, files escape the snapshot, a preset replaces the build tools or a requested flag changes. The profile does not accept arbitrary CMake arguments or `CMAKE_` and `CTEST_` definitions.

Omit `ninja` for Unix Makefiles. The optional `compiler_prefix` is an absolute path to an installed compiler tree with `bin/cc` or `bin/c++` and its support files. ShardPacer mounts the tools read-only. Keep the compiler versions, build configuration and test registrations consistent between discovery and execution.

Add `"languages": ["C", "CXX"]` to the external profile to check both compilers before discovery. Specify just the languages the project requires. The check builds a small standalone program in an empty runner sandbox, including assembly and linking. Set `"gcov": true` only if you require the coverage tool. Without these options the project selects its own languages and the runner checks the actual compiler identities from discovery when selecting another host.

For CTest, Cargo, Flutter and Android JVM, ShardPacer checks the runner tools before assigning work. With multiple Python runners it also checks which runners have the selected interpreter. The controller tries another eligible runner if a profile is unavailable. A failed discovery reports the reasons by runner. For an admitted batch, a runner registration or `runner check` refreshes eligibility. A missing start acknowledgment is reconciled with the original runner. A failing test keeps its actual outcome.

<a id="flutter-preview"></a>
### Run Flutter unit and widget tests

Use a normal Flutter package with a `pubspec.yaml`. Each `*_test.dart` file under `test/` is one selectable unit. Paths are relative to the package root. The adapter runs `flutter test --machine --no-pub` once per selected file. This keeps groups and their shared setup and teardown together. Cases with the same name in different files remain distinct. The adapter skips AppleDouble metadata and leaves `integration_test/` to device-based testing.

```sh
shardpacer test list --adapter flutter --repo . --snapshot HEAD --env flutter
batch=$(shardpacer batch submit --adapter flutter --repo . --snapshot HEAD \
  --env flutter --test test/unit_test.dart --test test/nested/widget_test.dart)
shardpacer batch wait "$batch"
```

Substitute paths from the list or use `--all`. The environment `flutter` selects `/opt/flutter/bin/flutter`. You can also pass an absolute path to the SDK's `bin/flutter`. Prepare the local Linux test tools on every eligible runner first. Discovery and execution each resolve dependencies in a private checkout with `flutter pub get`. Execution checks the Flutter framework, engine, Dart version and resolved `pubspec.lock` against discovery. Use compatible SDKs and dependencies on every runner.

For offline use, prepare a dedicated package cache by running `PUB_CACHE=/srv/flutter-pub flutter pub get` in a copy of the package on each runner. Choose `--env mobile` and save this profile under `environments/mobile/flutter.json` in the runner state directory.

```json
{
  "version": 1,
  "flutter": "/opt/flutter/bin/flutter",
  "pub_cache": "/srv/flutter-pub"
}
```

With `pub_cache` set, ShardPacer uses `pub get --offline`. Omit the field to allow normal dependency downloads. Use a dedicated SDK and package cache containing only files that the tests may read. Each attempt writes changes to private layers on disk. Neither the submitted package nor the shared SDK and package cache need to be writable by the tests.

`shardpacer --json attempt show ATTEMPT_ID` includes the exact file and the counts under `record.result.adapter_report.flutter`. The mandatory `stdout` artifact retains the complete machine stream, including individual results, skips and failure diagnostics. A failed case fails its file while the other cases remain visible in that stream.

A file with no runnable VM cases (for example a browser-only suite) is marked `skipped` when the SDK returns 79 with a complete, successful empty report. Other files continue. Check `batch tests` for the reason or `record.result.adapter_report.flutter.no_vm_tests` for the flag. If every selected file is empty, `batch wait` returns 2 with a diagnosis. A visible test skipped by the suite still counts as a case. A file with only such skips returns 0. Neither kind of skip supplies a runtime sample.

<a id="go-preview"></a>
### Go packages

Use a repository with a `go.mod` at its root. ShardPacer runs `go list -test` for the module, checks test-only imports and lists packages with internal or external test files. Discovery does not execute test binaries. Select complete import paths from the list. In the example, replace `example.org/shop/cart` with a listed package.

```sh
shardpacer test list --adapter go --env go --repo . --snapshot HEAD
shardpacer batch submit --adapter go --env go --repo . --snapshot HEAD --all
shardpacer batch submit --adapter go --env go --repo . --snapshot HEAD --test example.org/shop/cart
```

Each selected package runs once per attempt with `go test -json -count=1`. Its `TestMain`, examples, parallel tests and dynamic subtests share the native process. The runner limits build concurrency with `-p=1`. Package selection uses the directory from discovery. It never passes a user-supplied pattern to Go. Selectors do not address individual functions or subtests. The `--single-session` option and pytest groups are unavailable for Go.

Use `--env go` for `/usr/local/go/bin/go` or `/usr/bin/go`, or provide the absolute path to the SDK's `bin/go`. ShardPacer checks the Go version, operating system, architecture and cgo setting. It disables automatic toolchain downloads. Normal dependency resolution and the module's vendor directory follow Go's rules inside the private checkout.

For a named profile such as `--env toolkit`, create `environments/toolkit/go.json` in the runner state directory. Both caches are optional. Use dedicated absolute paths. The runner gives each invocation a private writable layer over the prepared cache. Setting `module_cache` disables module downloads with `GOPROXY=off`.

```json
{
  "version": 1,
  "go": "/usr/bin/go",
  "module_cache": "/srv/shardpacer/go-modules",
  "build_cache": "/srv/shardpacer/go-build"
}
```

Read `record.result.adapter_report.go` in `shardpacer --json attempt show ATTEMPT_ID` for case counts and package duration. The mandatory `stdout` artifact retains Go's individual events. Only the package clock from a successful run supplies a learning sample. Parallel subtest times can overlap.

An unresolved test import can stop discovery. A compiler failure, an interrupted invocation or incomplete package events produce an infrastructure error. A test failure leaves the package available for `batch rerun-failed`, including after a controller restart. Use `batch diagnose` to distinguish these cases and inspect the attempt logs for compiler output. To run one failed subtest again, submit its entire package.

<a id="vitest-preview"></a>
### Vitest files

Use a JavaScript or TypeScript project with a root `package.json` and a project-local Vitest supporting `list --filesOnly --json=FILE` and the JSON reporter. The reference uses Vitest 4.0.18. Keep the project's configuration and setup hooks. A selector is one complete file relative to the snapshot. Cases within that file run together.

```sh
shardpacer test list --adapter vitest --env web --repo . --snapshot HEAD
shardpacer batch submit --adapter vitest --env web --repo . --snapshot HEAD --all
shardpacer batch submit --adapter vitest --env web --repo . --snapshot HEAD --test 'web/cart (1).test.ts'
```

For `--env web`, create `environments/web/node.json` under the runner state directory on every eligible host. Provide absolute paths. For example, prepare the dependencies for the same project and lockfile outside the checkout and point `modules` at that installation's `node_modules` directory.

```json
{
  "version": 1,
  "node": "/usr/bin/node",
  "modules": "/srv/shardpacer/web/node_modules"
}
```

The profile uses schema version 1. Keep tool paths consistent across runners. Use dedicated absolute directories without symlinks for the optional fields.

| Field | Role |
| --- | --- |
| `node` | Required absolute path to the Node.js executable. The reference setup uses Node.js 22.22.1. |
| `modules` | A prepared `node_modules` tree for this project. ShardPacer mounts a separate writable layer for each invocation and skips installation. |
| `npm`, `pnpm`, `yarn` | Package directories containing `bin/npm-cli.js`, `bin/pnpm.cjs` or `bin/yarn.js`. For example, Ubuntu packages npm under `/usr/share/nodejs/npm`. Without a path, the runner looks in `/usr/bin` for the selected manager. |
| `cache` | An existing npm cache, pnpm store or Yarn cache. This requests an offline install with private writes. Populate it with the same package manager and lockfile before submitting a batch. |

For a system installation use `--env node` or an absolute path to Node. Without `modules`, discovery and each file run install dependencies in separate checkouts. ShardPacer uses `npm ci`, pnpm or Yarn Classic with a frozen lockfile, or modern Yarn with an immutable install. Use a layout that provides local `node_modules`. A prepared tree avoids repeated installations.

If `package.json` declares `packageManager`, the installed manager must match its version. Otherwise select one lockfile family per project. A prepared tree also works without a lockfile. Node engine and tool version ranges require the `semver` CLI from npm, the system or the local modules. A missing or incompatible local test tool stops the batch before admission. ShardPacer never substitutes a global Vitest or Jest installation.

A run checks the exact file selection before starting Vitest in run mode with one worker. If the file filter matches additional files, ShardPacer excludes them and checks the resulting list again. A missing, extra or ambiguous file prevents success. Inspect `record.result.adapter_report.node` in `shardpacer --json attempt show ATTEMPT_ID` for individual cases and the file result. Only a successful file with a measured duration contributes a timing sample.

<a id="jest-preview"></a>
### Jest files

Use the [Node.js profile and installation options](#vitest-preview) above with a project-local Jest package. The reference uses Jest 30.2.0. Keep the project's configuration, setup files and TypeScript transforms in the snapshot.

```bash
shardpacer test list --adapter jest --env web --repo . --snapshot HEAD
shardpacer batch submit --adapter jest --env web --repo . --snapshot HEAD --all
shardpacer batch submit --adapter jest --env web --repo . --snapshot HEAD --test 'web/[a] (1)+/same.test.js'
```

ShardPacer checks the resolved Jest configuration and uses `--listTests` to discover files. Give each project in a multi-project configuration a distinct `displayName`. Each file must belong to exactly one project. ShardPacer checks the per-project lists because the combined list can hide duplicates.

Each slot runs one complete file with `--runTestsByPath`, `--runInBand`, watch mode disabled and concurrency limited to one. Check `record.result.adapter_report.node` in `shardpacer --json attempt show ATTEMPT_ID` for the file status, individual cases and failure messages. The status of each case comes from its own reporter. For example, Jest uses `pending` for a skipped case and Vitest uses `skipped`. A file containing only skipped or todo cases contributes no timing sample.

A suite can fail during setup or teardown even if no assertion failed. Jest must use a nonzero `testFailureExitCode` between 1 and 255. If the process stops without a complete report, the attempt records an infrastructure error. Only a successful file with a measured duration contributes a timing sample, even if a runner needs to resend the result.

<a id="gradle-preview"></a>
### Run Java and Kotlin tests with Gradle

Use `--adapter gradle-jvm` for standard JVM projects on Linux. Keep the executable `gradlew`, the wrapper JAR, wrapper properties and build files in the snapshot. The wrapper must support `--test-dry-run` and the selected tasks must produce JUnit XML reports. The adapter needs no Android SDK or ShardPacer files in the submitted project.

Create `environments/plain/gradle-jvm.json` in the state directory of each eligible runner. Point `jdk` at a complete JDK. The default task is `:test`. For a multi-module project, set `tasks` to an array of distinct absolute Gradle task paths such as `[":core:test", ":ui:test"]`.

```json
{
  "version": 1,
  "jdk": "/opt/jdk-17"
}
```

```bash
shardpacer test list --adapter gradle-jvm --env plain --repo . --snapshot HEAD
shardpacer batch submit --adapter gradle-jvm --env plain --repo . --snapshot HEAD --all --single-session
```

Use `--test ':core:test#example.ParserTest.acceptsInput'` in place of `--all` for one listed method. Keep the selector exactly as printed. With `--single-session`, all selected tasks run in one Gradle invocation. A method still has its own result, runtime and acknowledgment. Inspect `record.result.adapter_report.gradle_jvm` in `shardpacer --json attempt show ATTEMPT_ID`. A skipped method contributes no runtime sample.

For example, to run just two methods across modules, use a runner profile with `"tasks": [":core:test", ":ui:test"]`. Copy the exact method names from `test list`.

```bash
shardpacer batch submit --adapter gradle-jvm --env plain --repo . --snapshot HEAD \
  --single-session --test ':core:test#example.ParserTest.acceptsInput' \
  --test ':ui:test#example.ParserTest.acceptsInput'
```

Even when methods have identical names, the task prefix keeps them separate. Explicit selections keep their filters. In a shared session the controller records the invocation duration once, alongside the individual JUnit durations. A missing or mismatched report prevents the session from confirming results.

For offline builds, add an absolute `gradle_user_home` with the wrapper distribution and cached dependencies. An optional `maven_repository` supplies the dedicated local Maven repository. The runner gives each invocation a private writable view of those caches. Android projects continue to use their separate `android-jvm.json` profiles.

<a id="android-preview"></a>
### Run local Android JVM tests

Use a regular Android Gradle project with an executable `gradlew`, its wrapper JAR and properties. The Linux runner uses the project's local unit test tasks. No emulator, connected device or ShardPacer file in the project is needed. The wrapper must support `--test-dry-run`. The adapter has been tested with Gradle 8.10.2, Android Gradle Plugin 8.8.2, JDK 17, Kotlin 2.1.10 and JUnit 4.13.2.

ShardPacer honors the project's Gradle configuration cache setting for both discovery and execution. Each call uses a private workspace, disables the build cache and reruns the selected test task. Supply any required offline artifacts in the runner profile.

Create `environments/mobile/android-jvm.json` under each eligible runner's state directory. Use absolute paths to a matching JDK and Android SDK. The module uses its Gradle path and the variant uses lower camel case. For example, `:app` and `debug` select `:app:testDebugUnitTest`.

```json
{
  "version": 1,
  "module": ":app",
  "variant": "debug",
  "jdk": "/opt/jdk-17",
  "android_sdk": "/opt/android-sdk",
  "platform": 35,
  "build_tools": "35.0.0",
  "gradle_user_home": "/srv/gradle-mobile"
}
```

You can select several module and variant pairs from the same Gradle build. Replace the two top-level fields `module` and `variant` with a single `modules` array. Keep the remaining fields as shown above.

```json
{
  "modules": [
    {"module": ":app", "variant": "debug"},
    {"module": ":lib", "variant": "release"}
  ]
}
```

Each task must be unique and produce a fresh report. Discovery stops before admission if any task or report is missing. Use the full ID from `test list` to distinguish methods with the same name, for example `:lib:testReleaseUnitTest#example.MathTest.add`. Each selected method runs in its own task. Single-module profiles continue to work unchanged.

Use an integer for a whole API level such as `35`. For a minor version, use a string. For example, change the SDK fields above to the following values to select `platforms/android-37.1` and `ndk/29.0.14206865` under the registered SDK.

```json
{
  "platform": "37.1",
  "build_tools": "37.0.0",
  "ndk": "29.0.14206865"
}
```

Omit `ndk` for projects without a native toolchain. Install the exact components on each eligible runner. Both discovery and execution mount only the selected components, read-only. ShardPacer checks the platform JAR, tool revisions and build inputs before invoking Gradle. A missing minor version or NDK stops the run. The adapter disables Gradle SDK downloads.

Use the diagnostic to compare `platform`, `build_tools` or `ndk` in the runner profile with the installed SDK and the version requested by Gradle. Check minor versions carefully. A preferred NDK version is a suggestion. If the required version is unknown, check the build configuration before editing the profile. ShardPacer never switches versions automatically.

To prepare the optional `gradle_user_home`, run the project's wrapper with that `GRADLE_USER_HOME` and the selected local task once on each runner. The adapter exposes private writable views of `wrapper/dists` and `caches/modules-2`, plus existing dependency transforms under `caches/<version>/transforms`. It passes `--offline` to Gradle. Cache the exact wrapper distribution too, as the wrapper starts before Gradle processes this flag. Omit the field for a fresh Gradle home with online dependency resolution.

**Local Maven dependencies.** Some JVM tests also load libraries from the Java user's Maven repository. Add the optional field `"maven_repository": "/srv/mobile-maven/repository"` to the runner profile. Point it at a dedicated, populated package directory with identical relative paths and files on all eligible runners. Leave personal settings and credentials outside this directory. Use regular files without symlinks or hard links. Each invocation gets its own writable view at `/home/test/.m2/repository`. ShardPacer checks the contents against discovery before the build. Omit the field for a fresh Java home without preinstalled Maven packages.

For an offline check, keep `gradle_user_home` in the profile as well. In a separate checkout with a prepared wrapper and Gradle cache, run the same task first with a dedicated Java home. The example assumes its `.m2/repository` already contains the required packages. Copy only those packages to each runner before submitting.

```bash
JAVA_TOOL_OPTIONS="-Duser.home=/srv/java-reference" GRADLE_USER_HOME=/srv/gradle-mobile \
  ./gradlew --offline --no-daemon :app:testDebugUnitTest
mkdir -p /srv/mobile-maven/repository
cp -R /srv/java-reference/.m2/repository/. /srv/mobile-maven/repository/
```

The two caches are independent. Only `gradle_user_home` enables Gradle's offline mode. Test code may use its own download mechanism. The Maven option preserves the existing network policy.

When several tests fail to fetch the same Maven artifact, `batch wait` and `batch show` group the confirmed failures by artifact, version and reported HTTP status. The summary counts distinct tests and runners. Use `batch results` for the individual reasons and check the matching files under `maven_repository`.

A Gradle wrapper download can appear even on a successful batch. The diagnosis shows the distribution filename once, without the URL. Without `gradle_user_home`, each invocation starts in a fresh Gradle home. If you have configured it, check the exact distribution and dependencies on each runner. The diagnostic uses existing output and never downloads anything or shares your private caches.

```bash
shardpacer test list --adapter android-jvm --repo . --snapshot HEAD --env mobile
batch=$(shardpacer batch submit --adapter android-jvm --repo . --snapshot HEAD \
  --env mobile --test ':app:testDebugUnitTest#example.PriceTest.total')
shardpacer batch wait "$batch"
```

Copy the exact selector from the list. ShardPacer first runs methods with unknown durations separately. On later batches it can run measured methods of the same module, variant and Gradle task together. The count and duration limits for automatic bundles apply. Use `shardpacer config set bundle_max_tests 1` to disable automatic bundling. A running Gradle invocation is one cancellation unit.

Use `batch submit --adapter android-jvm --single-session` to run the full selection or a filtered subset in one Gradle invocation, even across tasks in the same build. The controller checks the selected runner profile before admission. The runner checks each task against the methods discovered for this submission. The runner does not split or retry this invocation. The monitor labels the selection as `Single session`. In `--json batch show`, inspect `submission.single_session`.

With `--all --single-session`, ShardPacer uses `--rerun` without method filters for each task whose complete set of methods still matches discovery. This preserves JUnit reports for ignored classes. A saved single-session profile follows the same rule on each new submission. Explicit lists (even a list of every method), automatic bundles and older jobs without that information keep their method filters. A failure never triggers an unfiltered retry.

The following example selects two methods from different tasks in the same build. Both tasks must be part of the `mobile` profile.

```bash
batch=$(shardpacer batch submit --repo . --snapshot HEAD --env mobile \
  --adapter android-jvm --single-session \
  --test ':app:testDebugUnitTest#example.PriceTest.total' \
  --test ':core:testReleaseUnitTest#example.TaxTest.rate')
shardpacer batch wait "$batch"
```

A confirmed Gradle process abort closes the open batch with exit code 4. A prior `batch cancel` stays final even if an already started task sends results later.

Each method retains its own result, acknowledgment and JUnit time. The native `gradle_methods` field gives the invocation size. Only the first method reports `gradle_invocation_nanos`, the shared wrapper duration. A skipped case provides no new timing sample. Gradle can report a zero duration for a fast method.

ShardPacer asks each Gradle test task for its effective JUnit XML directory just before execution. Both discovery and execution honor relocated build directories and task-specific `reports.junitXml.outputLocation` settings. Keep XML reporting enabled and choose a distinct directory inside the project workspace for each selected task. The runner clears stale test XML in its private workspace and rejects linked or ambiguous reports. This requires no changes to the checkout. The adapter checks the task and tool fingerprints again before execution. An extra, missing or different case cannot count as a pass. A JUnit failure still fails the test when Gradle returns zero with `ignoreFailures` enabled. The adapter report preserves the wrapper exit code. Inspect `record.result.adapter_report.android_jvm` in `shardpacer --json attempt show ATTEMPT_ID` for the native name, duration, skip flag and failure message. The `stdout` and `stderr` artifacts retain the Gradle diagnostics.

If a JUnit report is incomplete, contains extra cases or repeats a case, the shared invocation fails with exit code 3 even when Gradle returned zero. Run `shardpacer batch attempts BATCH_ID` to see the affected task, the expected and reported counts and up to three examples per difference. Inspect `record.result.adapter_report.build_failure.junit` with `shardpacer --json attempt show ATTEMPT_ID` for the structured details.

When class setup fails, the diagnosis counts distinct affected classes. A confirmed Maven fetch failure points to `maven_repository` for test artifacts and `gradle_user_home` for Gradle dependencies. Check the exact artifact. A successful metadata request alone cannot confirm a successful JAR download. ShardPacer omits repository URLs and credentials from these summaries.

<a id="script-jobs"></a>
### External script jobs

Submit a Linux process with an external JSON file. The following example assumes that `solve.sh` reads the first argument and writes its result to the second. Save the descriptor as `job.json` next to `data/mesh.dat`, outside the code repository.

```json
{
  "version": 1,
  "argv": ["bash", "{code}/solve.sh", "{inputs}/mesh.dat", "{results}/model.bin"],
  "inputs": {"mesh.dat": {"file": "data/mesh.dat"}},
  "required_results": ["model.bin"]
}
```

```sh
batch=$(shardpacer batch submit --repo ./solver --snapshot HEAD --env /usr/bin/bash \
  --adapter script --job-from job.json --request-id mesh-42)
shardpacer batch wait "$batch"
shardpacer --json batch tests "$batch"
```

Select an executable or a profile directory with `--env`. Use an absolute path or a name under the runner's `environments` directory. If no eligible runner provides that runtime, the batch waits with reason `script_profile_unavailable` and uses no worker slot. Adding a suitable runner lets the batch proceed. The controller binds the job to the selected runtime fingerprint. The runner verifies the binding before each start.

For example, use `--env solver` to select `environments/solver/profile.json` in the runner state directory. A profile can provide programs, libraries and environment variables together.

```json
{
  "version": 1,
  "programs": {"solver-shell": "/usr/bin/bash"},
  "libraries": {"libmodel.so": "libmodel.so"},
  "environment": {"SOLVER_MODE": "accurate"}
}
```

Profile paths are absolute or relative to the profile directory. Programs appear read-only under `/runtime/bin`, first on `PATH`. Libraries appear read-only under `/runtime/lib`, on the child process's library search path. In this example set the first element of `argv` to `solver-shell`. Changing a program, a library or a configuration value changes the job identity.

Set `argv` to the executable and its arguments in order. Each argument stays separate, including empty strings. The adapter expands `{code}` and `{inputs}` to read-only directories. The process starts in a private `{work}` directory and writes outputs to an initially empty `{results}` directory.

Relative input files resolve beside the descriptor, or in the caller's working directory for `--job-from -`. To reuse verified bytes on the controller, replace `{"file": "data/mesh.dat"}` with `{"sha256": "<64 hex digits>"}`. Names and result paths are relative to their own roots. Declare files or directories in `required_results`. The optional booleans `repeat_safe` and `parallel_safe` default to `false`. Set `repeat_safe` only if it is safe to run the job again after the previous attempt has released its slot and its outcome is uncertain. Only jobs with both flags enabled can also receive a parallel end-of-batch copy. Each attempt starts with fresh work and result directories. Use a new request ID when changing either permission.

The runner keeps sealed script results in its disk cache. A new job can use a previous output as an input by its SHA-256 digest. The runner verifies the content before reuse. Every new request still runs the process and waits for its own confirmation.

When an SSH connection drops during a file transfer, ShardPacer can resume from verified 16 MiB parts on the same host. The last part may be shorter. The receiver checks the stored parts again and requests only missing or damaged ranges. It checks the full length and SHA-256 before making the file available. Files up to 16 MiB use a single transfer. Keep both endpoints on the same version for resumption.

A dropped connection while returning an output retries delivery for the original attempt. It never authorizes another process execution. A lost confirmation can be replayed. The runner retains the original result until the controller acknowledges durable storage.

In `--json batch show BATCH`, `completion.server_transfer_buffers` reports the shared payload budget, current and peak reservations, active and waiting streams, and cumulative SSH bytes sent and received by the controller. The counters cover all batches since the controller started. They exclude control frames, cached bytes and client downloads. A budget change resets the peak reservation. The separate prefetch setting covers RAM used for staging future work.

A zero exit and durable delivery of every required output make `batch wait` return 0. A nonzero process exit or a missing output returns 1 after the available required files have arrived. An unrecoverable infrastructure error returns 3. Use `--json attempt show` for the exit code and missing paths, `--json attempt artifacts` for logs and available files under `results/`, and `artifact get` to download a file by digest. A fresh request ID runs the process again.

<a id="automation"></a>
## 3. Automation

The controller runs under the invoking account. `SHARDPACER_STATE_DIR` overrides the default `$XDG_STATE_HOME/shardpacer` or `$HOME/.local/state/shardpacer`. The default socket is `controller.sock` under that directory. An explicit `--server` takes precedence over `SHARDPACER_SERVER`. Use the same socket for all commands addressing one controller.

Use `--json` for structured output. For example, `shardpacer --json status` reports the controller instance, observation time, focus, batches and hosts. Use the plain output of `batch submit` to capture its single ID. An attempt ID identifies one execution. A test ID identifies the same logical test on the same code. A selector is the exact string from discovery.

<a id="exit-codes"></a>
### Exit codes

| Code | Meaning | Suggested action |
| --- | --- | --- |
| 0 | Command succeeded or the batch passed | Read the result or continue. |
| 1 | A test failed | Inspect `batch results` and `attempt logs`. |
| 2 | Invalid input, rejected submission, discovery failure or empty Flutter VM selection | Check the selection, inputs and build diagnostics. |
| 3 | Infrastructure or connection failure | Check the controller and runner. Recover an uncertain submission with the original request ID. |
| 4 | Confirmed cancellation | Inspect the stored terminal decision before starting a new batch. |

<a id="settings"></a>
### Live settings

Read `config list` on the running controller to see its current values. A fresh controller reports the following defaults. The values for runner-specific settings come from registration.

| Key | Default | Meaning |
| --- | --- | --- |
| `optimizer_time_budget` | 10 | Milliseconds available for local plan improvement. |
| `learning_excess_timeout` | 30 | Extra minutes allowed for a slow learning attempt. |
| `prefetch_enabled` | 1 | Enable staging data ahead of dispatch. |
| `prefetch_host_ram_budget` | 33554432 | Bytes available per host for staged data. A smaller budget discards oversize pending buffers. |
| `bundle_unmeasured_parameters` | 0 | Set to `true` to group independent pytest parameter cases before their first measurement. Set to `false` to restore the default. Changes apply to new assignments. |
| `bundle_max_tests` | 1000 | Maximum tests per automatic pytest session, from 1 to 1000. Set to 1 to disable automatic grouping. |
| `bundle_target_seconds` | 30 | Positive target in seconds of predicted test time, excluding setup of the worker, Python startup and collection. A longer first test runs alone. |
| `test_block_max_tests` | 32 | Upper bound on tests in a transfer block. |
| `test_block_max_bytes` | 8388608 | Maximum block size in bytes. |
| `test_block_target_duration` | 0 | Target block duration in milliseconds. Zero disables the time target. |
| `test_block_shared_pytest_session` | 1 | Allow one automatic pytest session to span multiple transport blocks. |
| `transfer_concurrency_limit` | 4 | Maximum concurrent SSH payload streams, shared by both directions. The same limit applies separately to the delivery queue, including local uploads. |
| `transfer_buffer_budget` | 8388608 | Total SSH payload buffer budget in bytes. Each stream reserves 131072 bytes for two 64 KiB buffers. A smaller value than one stream or the current reservation is rejected. |
| `profiling_enabled` | 0 | Enable or disable profiling. |
| `profiling_run_id` | 0 | Read-only recording ID assigned when profiling starts. |
| `slots` | From `--slots` | Runner concurrency limit. Select a host with `--runner`. |
| `min_free_bytes` | 10000000000 | Disk reserve for the selected runner, in bytes. |

<a id="commands"></a>
## 4. Command reference

Every command below includes an example. Use the exact IDs returned by your controller in place of shell variables. Angle brackets denote values to supply, square brackets indicate optional arguments, and a vertical bar separates alternatives.

| Task | Commands |
| --- | --- |
| [`server`](#cmd-server) | [`server start`](#cmd-server-start) · [`server status`](#cmd-server-status) · [`server stop`](#cmd-server-stop) |
| [`runner`](#cmd-runner) | [`runner add`](#cmd-runner-add) · [`runner check`](#cmd-runner-check) · [`runner list`](#cmd-runner-list) · [`runner remove`](#cmd-runner-remove) · [`runner set-performance`](#cmd-runner-set-performance) · [`runner set-slots`](#cmd-runner-set-slots) · [`runner show`](#cmd-runner-show) |
| [`test`](#cmd-test) | [`test list`](#cmd-test-list) |
| [`batch`](#cmd-batch) | [`batch attempts`](#cmd-batch-attempts) · [`batch cancel`](#cmd-batch-cancel) · [`batch diagnose`](#cmd-batch-diagnose) · [`batch list`](#cmd-batch-list) · [`batch rerun-failed`](#cmd-batch-rerun-failed) · [`batch results`](#cmd-batch-results) · [`batch set-priority`](#cmd-batch-set-priority) · [`batch show`](#cmd-batch-show) · [`batch submit`](#cmd-batch-submit) · [`batch tests`](#cmd-batch-tests) · [`batch wait`](#cmd-batch-wait) |
| [`status`](#cmd-status) | Read a snapshot of focus, running batches, estimated completion and occupied slots. |
| [`monitor`](#cmd-monitor) | Open the live terminal. |
| [`attempt`](#cmd-attempt) | [`attempt artifacts`](#cmd-attempt-artifacts) · [`attempt logs`](#cmd-attempt-logs) · [`attempt show`](#cmd-attempt-show) |
| [`artifact`](#cmd-artifact) | [`artifact get`](#cmd-artifact-get) |
| [`timing`](#cmd-timing) | [`timing list`](#cmd-timing-list) · [`timing remeasure`](#cmd-timing-remeasure) |
| [`calibration`](#cmd-calibration) | [`calibration cancel`](#cmd-calibration-cancel) · [`calibration list`](#cmd-calibration-list) · [`calibration run`](#cmd-calibration-run) · [`calibration show`](#cmd-calibration-show) |
| [`config`](#cmd-config) | [`config get`](#cmd-config-get) · [`config list`](#cmd-config-list) · [`config set`](#cmd-config-set) |
| [`clean`](#cmd-clean) | [`clean cache`](#cmd-clean-cache) · [`clean database`](#cmd-clean-database) · [`clean reset`](#cmd-clean-reset) · [`clean status`](#cmd-clean-status) · [`clean tests`](#cmd-clean-tests) · [`clean timings`](#cmd-clean-timings) |

<a id="cmd-root"></a>
<a id="global-options"></a>
#### `shardpacer`

Run `shardpacer help COMMAND [SUBCOMMAND]` or add `--help` at any level to read the matching offline page. The examples below use shell variables for IDs returned by earlier commands.

**Usage** `shardpacer [OPTIONS] <COMMAND>`

**Commands** · [`artifact`](#cmd-artifact) · [`attempt`](#cmd-attempt) · [`batch`](#cmd-batch) · [`calibration`](#cmd-calibration) · [`clean`](#cmd-clean) · [`config`](#cmd-config) · [`monitor`](#cmd-monitor) · [`runner`](#cmd-runner) · [`server`](#cmd-server) · [`status`](#cmd-status) · [`test`](#cmd-test) · [`timing`](#cmd-timing)

```sh
shardpacer --help
```

| Switch | Meaning |
| --- | --- |
| `--no-color` | Disable terminal colors in output and help. |
| `--server <SERVER>` | Select the local Unix socket. A command-line path takes precedence over `SHARDPACER_SERVER`. |
| `--json` | Request machine-readable output. For attempt logs, return hashes instead of writing the streams. For monitor data, use `status --json`. |
| `-h, --help` | Print help at the selected level and exit without contacting the controller. |
| `-V, --version` | Print the program version and exit. Use this at the top level. |

### Server

<a id="cmd-server"></a>
#### `shardpacer server`

Start and stop the background process that owns the queue and SQLite database.

**Usage** `shardpacer server [OPTIONS] <COMMAND>`

**Commands** · [`server start`](#cmd-server-start) · [`server status`](#cmd-server-status) · [`server stop`](#cmd-server-stop)

```sh
shardpacer server --help
```

[Global options](#global-options) apply here.

<a id="cmd-server-start"></a>
#### `shardpacer server start`

Create the local state directory if needed. The command returns after the background controller is ready to accept requests.

**Usage** `shardpacer server start [OPTIONS]`

```sh
shardpacer server start
```

[Global options](#global-options) apply here.

<a id="cmd-server-status"></a>
#### `shardpacer server status`

Check the selected socket. Use `status` to inspect batches and slots.

**Usage** `shardpacer server status [OPTIONS]`

```sh
shardpacer server status
```

[Global options](#global-options) apply here.

<a id="cmd-server-stop"></a>
#### `shardpacer server stop`

Request a clean shutdown and wait for the service to exit. If pending SSH statistics cannot be saved, fix the database write error and retry while the controller remains available. Stored results remain in the state directory.

**Usage** `shardpacer server stop [OPTIONS]`

```sh
shardpacer server stop
```

[Global options](#global-options) apply here.

### Runner

<a id="cmd-runner"></a>
#### `shardpacer runner`

Manage Linux hosts and their concurrency limits while the controller is running.

**Usage** `shardpacer runner [OPTIONS] <COMMAND>`

**Commands** · [`runner add`](#cmd-runner-add) · [`runner check`](#cmd-runner-check) · [`runner list`](#cmd-runner-list) · [`runner remove`](#cmd-runner-remove) · [`runner set-performance`](#cmd-runner-set-performance) · [`runner set-slots`](#cmd-runner-set-slots) · [`runner show`](#cmd-runner-show)

```sh
shardpacer runner --help
```

[Global options](#global-options) apply here.

<a id="cmd-runner-add"></a>
#### `shardpacer runner add`

Register `HOST` as a stable runner name. The controller initiates SSH connections and verifies the host key. Registering a new runner does not require a controller restart.

**Usage** `shardpacer runner add [OPTIONS] --ssh <SSH> --slots <SLOTS> <HOST>`

```sh
shardpacer runner add worker-a --ssh ci@worker-a.example.org --slots 2 --binary /opt/shardpacer/bin/shardpacer
```

[Global options](#global-options) apply here.

| Switch | Meaning |
| --- | --- |
| `--ssh <SSH>` | SSH destination the controller can reach, for example `ci@worker-a.example.org`. |
| `--slots <SLOTS>` | Positive maximum number of concurrent workers on this host. |
| `--known-hosts <KNOWN_HOSTS>` | Use a previously trusted OpenSSH known-hosts file. Defaults to the files in the SSH configuration. |
| `--binary <BINARY>` | Executable on the runner. Defaults to `shardpacer` in its SSH command search path. |
| `--state-dir <STATE_DIR>` | Store runner state at this remote directory instead of the default `runner` directory under the remote state root. |
| `--min-free-bytes <MIN_FREE_BYTES>` | Keep this many bytes available on the runner disk. Defaults to 10000000000. |

<a id="cmd-runner-check"></a>
#### `shardpacer runner check`

Use the configured SSH endpoint for `HOST` and check the remote executable and runner capabilities. The check measures how many SSH sessions can share one connection. It targets twice the worker count plus four. If the measured capacity falls short, the warning suggests a `MaxSessions` setting. The controller leaves the SSH configuration and worker limit unchanged.

Runtime and probe rejections have separate counts and UTC timestamps. A successful fallback login still counts as a rejection of the original session. A pending count means the controller has yet to save the latest observations. If a database problem prevents a clean stop, resolve the write error and retry `server stop`.

**Usage** `shardpacer runner check [OPTIONS] <HOST>`

```sh
shardpacer runner check worker-a
shardpacer runner check worker-a --isolation
shardpacer runner check worker-a --program git --program cmake --library libc.so.6 --python /usr/bin/python3
```

With a preflight option the command checks the runner in an empty, isolated workspace instead of measuring SSH capacity. No tests start. It leaves the worker limit, isolation policy and runner eligibility unchanged. Use `--json` for structured findings. An unavailable or unverified nested user namespace has no bearing on ordinary tests.

| Option | Purpose |
| --- | --- |
| `--isolation` | Verify private storage and read-only controls, then try to create a nested user namespace with a harmless child. |
| `--program <NAME>` | Check an executable name on the sandbox PATH. Repeat for multiple programs. |
| `--library <SONAME>` | Look up an exact name in the sandbox loader cache and check file visibility. Repeat for multiple libraries. |
| `--python <ENV>` | Resolve a registered environment, virtual environment directory or absolute interpreter path and check that its launcher is executable in the sandbox. |

Supply up to 64 program and library names in total, without paths. These are presence checks. They do not execute requested programs, load libraries, import Python packages, verify versions or install anything. Version, ABI and import errors can still surface during discovery. Exit 1 means a required item is missing or could not be verified. Invalid input and communication errors are reported separately.

The optional sandbox probe has an eight-second limit. The controller allows 15 seconds for the diagnostic SSH exchange and only interrupts its own session on timeout. An older runner that does not advertise preflight support returns an explicit upgrade message. Use plain `runner check HOST` for the regular connection and capacity check.

[Global options](#global-options) apply here.

<a id="cmd-runner-list"></a>
#### `shardpacer runner list`

List registered hosts, including those still draining. Check available slots before submitting a large batch.

**Usage** `shardpacer runner list [OPTIONS]`

```sh
shardpacer runner list
```

[Global options](#global-options) apply here.

<a id="cmd-runner-remove"></a>
#### `shardpacer runner remove`

Drain `HOST`. ShardPacer stops assigning new work there and releases the registration after pending work finishes.

**Usage** `shardpacer runner remove [OPTIONS] <HOST>`

```sh
shardpacer runner remove worker-a
```

[Global options](#global-options) apply here.

<a id="cmd-runner-set-performance"></a>
#### `shardpacer runner set-performance`

Set a performance class on `HOST` or on one worker. Omit the profile to clear that override.

**Usage** `shardpacer runner set-performance [OPTIONS] <HOST>`

```sh
shardpacer runner set-performance worker-a --profile desktop
```

[Global options](#global-options) apply here.

| Switch | Meaning |
| --- | --- |
| `--worker <WORKER>` | Narrow the operation to one worker ID on the selected runner. |
| `--profile <PROFILE>` | Assign this performance class. Omitting the flag clears the selected override. |

<a id="cmd-runner-set-slots"></a>
#### `shardpacer runner set-slots`

Set the positive integer limit `SLOTS` on `HOST`. Lowering it lets running attempts finish and delays new starts until capacity is available.

**Usage** `shardpacer runner set-slots [OPTIONS] <HOST> <SLOTS>`

```sh
shardpacer runner set-slots worker-a 4
```

[Global options](#global-options) apply here.

<a id="cmd-runner-show"></a>
#### `shardpacer runner show`

Look up `HOST` by its registered name and inspect slot usage, state and calibration information.

**Usage** `shardpacer runner show [OPTIONS] <HOST>`

```sh
shardpacer runner show worker-a
```

[Global options](#global-options) apply here.

### Test

<a id="cmd-test"></a>
#### `shardpacer test`

Discover the exact selectors accepted by the selected adapter before submitting a batch.

**Usage** `shardpacer test [OPTIONS] <COMMAND>`

**Commands** · [`test list`](#cmd-test-list)

```sh
shardpacer test --help
```

[Global options](#global-options) apply here.

<a id="cmd-test-list"></a>
#### `shardpacer test list`

Collect tests for one snapshot and print one selector per line. Use the same repository, environment, adapter and snapshot when submitting the list. A discovery error identifies the snapshot.

**Usage** `shardpacer test list [OPTIONS] --repo <REPO> --snapshot <SNAPSHOT> <--env <ENV>|--profile <PROFILE>>`

```sh
shardpacer test list --repo . --snapshot HEAD --env "$python_env"
```

[Global options](#global-options) apply here.

| Switch | Meaning |
| --- | --- |
| `--repo <REPO>` | Path to the repository on the submitting computer. A dot means the current directory. |
| `--snapshot <SNAPSHOT>` | Choose a Git revision such as `HEAD` or `WORKTREE` for the working tree. |
| `--env <ENV>` | Select a runner toolchain, interpreter, virtual environment or named profile. |
| `--profile <PROFILE>` | Load saved controller settings instead of specifying the environment, adapter or Git options. The selected tools are checked again. |
| `--adapter <ADAPTER>` | Select `pytest` (default), `cargo`, `ctest`, `flutter`, `go`, `vitest`, `jest`, `gradle-jvm` or `android-jvm`. [Vitest](#vitest-preview) and [Jest](#jest-preview) select complete files. Go selects [whole packages](#go-preview). Gradle JVM requires a [JVM profile](#gradle-preview). Android JVM requires a [module profile](#android-preview). For Flutter see [file selection and SDK profiles](#flutter-preview). For CTest see [runner profiles](#ctest-preview). For Cargo, `--env` accepts `cargo`, an installed Rustup toolchain name or an absolute Cargo path. |
| `--git-revision` | Expose the verified Git commit as a read-only HEAD in Cargo, CTest, Flutter, Go, Vitest, Jest, Gradle JVM or Android JVM builds. Requires a Git snapshot. |
| `--git-commit-object` | With `--git-revision`, also expose the verified Git commit object and a uniquely matching local branch. |

### Batch

<a id="cmd-batch"></a>
#### `shardpacer batch`

Submit work, change its priority, track its tests and retrieve the final outcome.

**Usage** `shardpacer batch [OPTIONS] <COMMAND>`

**Commands** · [`batch attempts`](#cmd-batch-attempts) · [`batch cancel`](#cmd-batch-cancel) · [`batch diagnose`](#cmd-batch-diagnose) · [`batch list`](#cmd-batch-list) · [`batch profile`](#cmd-batch-profile) · [`batch rerun-failed`](#cmd-batch-rerun-failed) · [`batch results`](#cmd-batch-results) · [`batch save-profile`](#cmd-batch-save-profile) · [`batch set-priority`](#cmd-batch-set-priority) · [`batch show`](#cmd-batch-show) · [`batch submit`](#cmd-batch-submit) · [`batch tests`](#cmd-batch-tests) · [`batch wait`](#cmd-batch-wait)

```sh
shardpacer batch --help
```

[Global options](#global-options) apply here.

<a id="cmd-batch-attempts"></a>
#### `shardpacer batch attempts`

Show prepared and actual attempts in `BATCH`. Inspect the selected winner and any decisions about parallel copies.

For failed attempts, `logs` lists the available stdout and stderr objects. Use `shardpacer artifact get SHA256 --output FILE` to retrieve one. The compact `diagnosis` uses known facts from the attempt. The `infrastructure_failures` list groups matching diagnoses and shows how many attempts and which runners were affected. A test filter also limits these counts. Log files can contain sensitive data.

**Usage** `shardpacer batch attempts [OPTIONS] <BATCH>`

```sh
shardpacer batch attempts "$batch" --test "$test_id"
```

[Global options](#global-options) apply here.

| Switch | Meaning |
| --- | --- |
| `--test <TEST>` | Match one exact test ID or adapter selector. |

<a id="cmd-batch-cancel"></a>
#### `shardpacer batch cancel`

Request cancellation of `BATCH` and read its first durable terminal decision. A batch that finished before cancellation keeps its recorded result.

**Usage** `shardpacer batch cancel [OPTIONS] <BATCH>`

```sh
shardpacer batch cancel "$batch"
```

[Global options](#global-options) apply here.

<a id="cmd-batch-diagnose"></a>
#### `shardpacer batch diagnose`

Read a snapshot of confirmed failures in `BATCH`. A successful query returns 0 even if the tests failed. Read `report.exit_code` in JSON for the batch outcome. It stays null while the batch is in progress. A cleaned attempt counts toward `cleaned_attempts` and no longer supplies details.

**Usage** `shardpacer batch diagnose [OPTIONS] <BATCH>`

```sh
shardpacer batch diagnose "$batch"
shardpacer batch diagnose --json "$batch"
```

[Global options](#global-options) apply here.

The CLI and monitor show one example test name per group when a safe name is available. The optional JSON field `report.groups[].example` omits directory names and parameter values. Names are for orientation. Use the test and attempt IDs to identify the exact case. For a possible sandbox restriction the report suggests a command such as `shardpacer runner check worker-a --isolation`. It checks the runner without changing permissions.

For Java and Kotlin, a group can show `ImageTest.tinyImage` as its example and `Test failed · task :core:test · reported UnsupportedOperationException` in its diagnosis. The same fields appear in `report.groups[]` for both JVM adapters. ShardPacer recognizes selected exception types, including an explicit cause inside a wrapper exception, and distinguishes comparisons from other assertions. It omits unverified names and raw messages. Two matching failures can share a group even when their methods differ. If the evidence is incomplete, inspect the recorded attempt.

When a Python test fails to launch a process, ShardPacer names the executable only if the stored pytest traceback confirms the failing launch and the name. A missing input file, an ambiguous working directory or a shortened traceback can leave the cause unknown. A Python `ctypes` loader error can identify a missing shared library. Check its visibility with `shardpacer runner check worker-a --library libexample.so.1`.

Each group shows the outcome, phase, evidence, next check, affected tests and attempts per runner. Each runner counts distinct tests. A test retried elsewhere can appear on both runners. The report includes earlier infrastructure incidents even if a retry succeeded. A matching message or a concentration on one runner does not prove a common cause. Use the attempt IDs with `attempt logs` to investigate. The query reads no log files and starts no tests.

<a id="cmd-batch-list"></a>
#### `shardpacer batch list`

List submissions in acceptance order. Use the repository filter to narrow the output to one code source.

**Usage** `shardpacer batch list [OPTIONS]`

```sh
shardpacer batch list --repo .
```

[Global options](#global-options) apply here.

| Switch | Meaning |
| --- | --- |
| `--repo <REPO>` | Identify the code source using the repository path on the client. |

<a id="cmd-batch-profile"></a>
#### `shardpacer batch profile`

Inspect the [saved settings](#batch-profiles) under a controller-local name before using them on a new snapshot.

**Usage** `shardpacer batch profile [OPTIONS] <NAME>`

```sh
shardpacer batch profile local-tests
```

[Global options](#global-options) apply here.

<a id="cmd-batch-rerun-failed"></a>
#### `shardpacer batch rerun-failed`

Preview confirmed failed tests from a finished batch in collection order. Passing tests, skips and infrastructure incidents do not enter the selection. Preview runs no discovery or tests. It returns 1 for a blocked selection and explains why.

**Usage** `shardpacer batch rerun-failed [OPTIONS] --repo <REPO> <BATCH>`

```sh
shardpacer batch rerun-failed "$batch" --repo .
shardpacer batch rerun-failed "$batch" --repo . --submit --request-id fix-check-1
```

[Global options](#global-options) apply here.

| Switch | Meaning |
| --- | --- |
| `--repo <REPO>` | Check the original repository and revision against the stored snapshot. |
| `--submit` | Request a separate batch with a fresh discovery using the original settings. |
| `--request-id <REQUEST_ID>` | Required with `--submit`. Repeat the same key to recover the accepted batch ID. |

A required group can run again only if every member failed. With `--single-session` this applies to the whole original selection. Automatic scheduler bundles can be split. Use `--json` to read `preview.selection`, `preview.groups`, `preview.single_session` and the nullable `preview.blocked` reason. The text view escapes control characters in test names. The new batch keeps the original priority, adapter, environment reference, mandatory groups and the applicable retry and copy permissions.

Preview uses stored results. ShardPacer checks the runner environment only when you submit. A change to Python, pytest or a plugin such as the ShardPacer adapter can block a rerun even when the source is unchanged. If you see `rerun environment changed`, restore the original environment or use `batch submit` to run a fresh selection in the new environment.

The controller checks the source again before discovery. It compares test identities, execution environment and group membership at admission. A new pytest session receives its own hash seed. Missing or cleaned evidence, a changed source or an empty selection blocks submission. Identity comparisons can also rule out a rerun of tests with opaque parameters. Script jobs require explicit submission with their inputs. Use `batch diagnose` to investigate infrastructure failures.

The submitted command prints the new batch ID. A successful submission confirms acceptance only. Check the outcome with `batch wait`. A request ID is bound to the source batch and selection. Reusing the same key for another source batch produces a conflict.

<a id="cmd-batch-results"></a>
#### `shardpacer batch results`

Read the confirmed logical outcomes of `BATCH` and their artifact hashes. Use `attempt logs` for the output itself.

The JSON response includes a per-test `outcome`, a `reason` when available and `totals` for the returned results. The six counts are `passed`, `skipped`, `xfail`, `xpass`, `xpass_strict` and `failed`. Each test contributes to at most one count. Add `failed` and `xpass_strict` for the number of test failures. An unexpected pass without strict mode leaves the batch successful if no other test fails. Skips and expected failures never supply successful runtimes for scheduling.

**Usage** `shardpacer batch results [OPTIONS] <BATCH>`

```sh
shardpacer batch results "$batch" --test "$selector"
```

[Global options](#global-options) apply here.

| Switch | Meaning |
| --- | --- |
| `--test <TEST>` | Match one exact test ID or adapter selector. |

<a id="cmd-batch-save-profile"></a>
#### `shardpacer batch save-profile`

Save the adapter, environment reference, Git options and batch-wide single-session and retry settings of a successful batch. Names start with an ASCII letter or digit and take up to 64 letters, digits, dots, underscores or hyphens. An existing name is never replaced.

**Usage** `shardpacer batch save-profile [OPTIONS] <BATCH> <NAME>`

```sh
shardpacer batch save-profile "$BATCH" local-tests
```

[Global options](#global-options) apply here.

<a id="cmd-batch-set-priority"></a>
#### `shardpacer batch set-priority`

Apply the signed integer `PRIORITY` to future grants of `BATCH`. Running attempts retain their original assignments.

**Usage** `shardpacer batch set-priority [OPTIONS] <BATCH> <PRIORITY>`

```sh
shardpacer batch set-priority "$batch" 12
```

[Global options](#global-options) apply here.

<a id="cmd-batch-show"></a>
#### `shardpacer batch show`

Read the selection, priority and completion state for `BATCH`, the ID returned by submission.

The timing summary separates initial discovery from cumulative worker time. Pytest reports process preparation up to session start and selection during collection once per invocation. Each measured test contributes its own execution time. Overlapping workers can accumulate more time than the batch takes to finish. Other adapters report native discovery where available. Missing boundaries appear as `Unknown`. These measurements work with profiling switched off.

For CTest and Cargo, `batch show --json` groups completed tool calls under `timing.native_runners` by runner. Compare the number of calls (`measured`) and their cumulative `total_ns`. Use `test list --json` to see the initial calls under `timing.native` without submitting a batch.

| Field under `calls` | CTest | Cargo |
|---|---|---|
| `configure` | CMake configuration | No separate configuration call |
| `build` | CMake build | `cargo test --workspace --no-run` |
| `discovery` | Full and filtered CTest registration queries | Harness listings, including checks for ignored tests |
| `execution` | CTest invocations including fixture helpers | Exact test invocations using libtest |

The totals include the initial discovery once, even when it ran on a different runner. The discovery detail in `timing.discovery.native` is part of these totals. Its enclosing `selection_ns` already includes the build and sandbox setup. A killed process or cleared report can leave gaps. Check `missing_reports` before comparing totals. Use `last_result_ns` for the interval from batch receipt to the latest confirmed winning result on that runner. It stays unknown until a valid receipt and can grow as more results arrive. Parallel calls overlap. Adding their times would overstate elapsed time.

A common build can save work and also expose files written by one test to another. Independent invocations keep private builds. Required CTest groups still run together. One native invocation can produce several individual results. For CTest only the matching JUnit case times can feed runtime learning.

For Cargo, a build script can create inputs outside the target directory. Reusing an executable alone can omit those inputs. Each test keeps its own workspace build. Only the exact harness run supplies its measured test time. With two independent Rust tests on one runner, expect three workspace builds including initial discovery. The separate configuration count is zero and its duration is `null`.

For a batch submitted with `--single-session`, `batch show --json` includes `timing.single_sessions`. Each entry identifies the runner and the leading attempt of one invocation. A retry has a separate entry, even on the same runner.

| Field | What it measures |
|---|---|
| `wait_ns` | Time from batch receipt to the session grant, including discovery and queueing. |
| `elapsed_ns` | Time from the grant to the last required result committed by the controller. An unfinished or interrupted session has no final duration. |
| `execution.total_ns` | Sum of measured test durations. Check `execution.measured` and `execution.unknown` for gaps. A valid measurement can count here even when it cannot be used for learning. |
| `confirmed` and `members` | Required results confirmed for this grant and the total number of members. |

The individual test times fall within the session. Adding them to the session duration would count work twice. Compare repeated runs of the same selection when evaluating runners. Missing or incompatible timestamps give `null` for the affected interval and `Unknown` in the human-readable output. The session report does not change placement or the stored test timings.

The `timing.learning` summary counts each confirmed attempt once, including retries. `marked_attempts` counts those assigned for learning. `new_pairs` counts the first eligible sample for each test and runner in the same environment and performance profile. A regular attempt can supply a first sample. A requested remeasurement can be marked and still add no new pair. A repeated upload adds nothing. Later measurements can replace the planning time without changing an earlier batch's gain.

For example, four confirmed attempts may yield one new pair, an opaque parameter, one skip and one expected failure. The marking count and `junit_reported_zero` overlap these categories. When evidence is incomplete after an upgrade or timing cleanup, the affected totals stay unknown (`null` in JSON). The breakdown includes an unknown count. Inspecting the summary starts no work.

Use `shardpacer batch show --json BATCH` for exact values. Under `timing`, `discovery` reports `preparation_ns` and `selection_ns`. Each of `preparation`, `selection` and `execution` includes a measured subtotal in `total_ns` and counts for `measured` and `unknown`. A missing duration is `null`. A measured zero is `0`.

Once the batch closes, `completion.exit_code` keeps the first durable outcome. A closed batch can still have outstanding results (`outstanding_after_completion`) and occupied slots (`occupied_after_completion`). One slot can run several tests and remain busy during cleanup after the last result. The monitor updates both counts until the last slot is free.

**Usage** `shardpacer batch show [OPTIONS] <BATCH>`

```sh
shardpacer batch show "$batch"
shardpacer batch show --json "$batch"
```

[Global options](#global-options) apply here.

<a id="cmd-batch-submit"></a>
#### `shardpacer batch submit`

Select exactly one input method. Use `--all`, repeat `--test`, supply `--tests-from`, or select `--adapter script --job-from` for an external process. Successful admission prints the batch ID. Save it before waiting.

**Usage** `shardpacer batch submit [OPTIONS] --repo <REPO> --snapshot <SNAPSHOT> <--env <ENV>|--profile <PROFILE>> <--all|--test <TEST>|--tests-from <TESTS_FROM>|--job-from <JOB_FROM>>`

```sh
shardpacer batch submit --repo . --snapshot HEAD --env "$python_env" --all --priority 5
```

[Global options](#global-options) apply here.

| Switch | Meaning |
| --- | --- |
| `--repo <REPO>` | Path to the repository on the submitting computer. A dot means the current directory. |
| `--snapshot <SNAPSHOT>` | Choose a Git revision such as `HEAD` or `WORKTREE` for the working tree. |
| `--env <ENV>` | Select a runner toolchain, interpreter, virtual environment or named profile. |
| `--profile <PROFILE>` | Load saved controller settings instead of specifying the environment, adapter or Git options. The selected tools are checked again. |
| `--adapter <ADAPTER>` | Select `pytest` (default), `cargo`, `ctest`, `flutter`, `gradle-jvm`, `android-jvm` or `script`. Gradle JVM requires a [JVM profile](#gradle-preview). Android JVM requires a [module profile](#android-preview). For Flutter see [file selection and SDK profiles](#flutter-preview). For CTest see [runner profiles](#ctest-preview). For Cargo, `--env` accepts `cargo`, an installed Rustup toolchain name or an absolute Cargo path. |
| `--git-revision` | Expose the verified Git commit as a read-only HEAD in Cargo, CTest, Flutter, Gradle JVM or Android JVM builds. Requires a Git snapshot. |
| `--git-commit-object` | With `--git-revision`, also expose the verified Git commit object and a uniquely matching local branch. |
| `--all` | Select every test discovered for the submitted snapshot. |
| `--test <TEST>` | Supply one exact selector from `test list`. Repeat the option to select several tests. |
| `--job-from <JOB_FROM>` | Read a version 1 script job from a JSON file or from standard input with `-`. Use `--adapter script` and select the runner executable or profile with `--env`. |
| `--tests-from <TESTS_FROM>` | Read one exact selector per line from a file on the client. A single dash reads standard input. |
| `--priority <PRIORITY>` | Supply a signed integer. Higher values take precedence. The default is 0. |
| `--group <GROUP>...` | Run the listed selected pytest node IDs together. Repeat the flag for another group. |
| `--groups-from <GROUPS_FROM>` | Read a JSON array of pytest groups from an external file. Each group is an array of selected node IDs. |
| `--single-session` | Run the whole selection in one pytest process or one Gradle invocation for a Gradle JVM or local Android JVM build. This keeps compatible tasks on one runner. |
| `--no-retry` | Disable automatic replacement attempts for this batch. Use this or individual exclusions. |
| `--no-retry-test <NO_RETRY_TEST>` | Exclude one exact pytest node ID from replacement. Repeat to exclude several tests. |
| `--allow-copies` | Permit an end-of-batch parallel copy for each eligible independent pytest test. Mutually exclusive with per-test opt-in. |
| `--allow-copy-test <ALLOW_COPY_TEST>` | Allow a parallel copy for this exact pytest node ID. Repeat to opt in additional independent tests. |
| `--request-id <REQUEST_ID>` | Use a client-chosen ID for idempotent submission. Replay it with the original inputs to recover the same batch ID. |

<a id="cmd-batch-tests"></a>
#### `shardpacer batch tests`

Show every selected test in `BATCH`, including pending tests and the reasons for any omissions. Each row has a `status`. The `totals` object uses the same categories as [batch results](#cmd-batch-results). The monitor shows omitted tests as **Not run**. Its failure filter includes strict unexpected passes.

**Usage** `shardpacer batch tests [OPTIONS] <BATCH>`

```sh
shardpacer batch tests "$batch"
```

[Global options](#global-options) apply here.

<a id="cmd-batch-wait"></a>
#### `shardpacer batch wait`

Wait for the durable terminal decision of `BATCH`. An empty Flutter VM selection returns 2 and a `diagnosis`. In a script, preserve the exit code before collecting diagnostic output.

An early failure or cancellation can return while other workers finish. Follow the remaining work with `batch show` or the monitor.

**Usage** `shardpacer batch wait [OPTIONS] <BATCH>`

```sh
shardpacer batch wait "$batch"
```

[Global options](#global-options) apply here.

### Status

<a id="cmd-status"></a>
#### `shardpacer status`

Read a snapshot of focus, running batches, estimated completion and occupied slots. Use pagination to inspect a large selection.

**Usage** `shardpacer status [OPTIONS]`

```sh
shardpacer status --batch "$batch" --offset 0 --limit 16
```

[Global options](#global-options) apply here.

| Switch | Meaning |
| --- | --- |
| `--batch <BATCH>` | Select one exact batch ID. |
| `--offset <OFFSET>` | Skip this many tests of the selected batch. Requires `--batch`. Defaults to 0. |
| `--limit <LIMIT>` | Return 1 to 64 tests for the selected batch. Requires `--batch`. Defaults to 16. |

### Monitor

<a id="cmd-monitor"></a>
#### `shardpacer monitor`

Open the live terminal. Press Tab or click a heading to switch between Batches (`b`), Tests (`t`), Runners (`r`) and History (`h`). Select a batch before opening Tests. Use the arrow keys, Home, End, Page Up and Page Down to move. Click a row or press Enter to inspect it. Scroll with the arrows or mouse wheel. Press `x` to toggle exact values and Esc to return to the same selection. Press `p` to edit the selected open batch's priority, Enter to apply or Esc to cancel. Press `?` for shortcuts, `l` to switch between light and dark backgrounds or `q` to quit. Status symbols and text remain visible with `NO_COLOR` or `--no-color`.

In **Batches**, select a batch and press `d` to request a diagnosis. The snapshot lists failure groups, example tests where available, runner counts and next checks in English. A change in the remaining test count or batch outcome marks the snapshot as outdated. Press `d` again to refresh it or Esc to return to the selection. Normal monitor updates never fetch diagnostics.

In Tests, click a column heading or press `s` and use the arrow keys and Enter to sort. Choose a column again to reverse the direction. The initial order is longest measured total first. Missing values appear as `—` at the bottom in both directions. Press `v` to cycle between totals, phases and both. Wide terminals also show local start and end times. Total sums the recorded setup, call and teardown intervals. Elapsed includes gaps between phases. A leading `~` marks a partial measurement. A running timer with `≥` shows the time observed since the controller first saw the test running in this view.

Use `/` to search full names including parameters, `f` for status, `u` for the runner name and `m` for a minimum total in seconds, such as `0.125`. Press Enter to apply or Esc to cancel. Press `1` for Running, `2` for Failed or `0` to clear all filters. Sorting and filtering apply to the entire batch. Each logical test appears once. Inspect a row for its group, attempts, failure reports, artifacts and measurements by runner. Exact counts cover the current snapshot. Reused counts cover tests relying on compatible measurements from other snapshots. The batch details show actual Pytest starts, retries, avoided starts, discovery, required groups and single sessions.

In Runners, click a heading or use the sort menu (`s`) to compare all hosts by name, status, busy and free slots, slot limit, CPU threads, available RAM, free disk, reserve or sample age. Press `a` to include removed hosts. An asterisk marks a runner on the controller. Press Enter for calibration, live attempts, the latest confirmed ACK, cache use, SSH capacity and separate runtime and probe rejection counts. A running timer is a lower bound from the first observation. A missing ACK since controller startup appears as Unknown.

Press `d` in Runners to inspect the controller database even with no registered runners. The main file, physical WAL size and frames pending at the last checkpoint have separate values. A large reusable WAL is normal. A warning indicates stalled progress or low disk space. The monitor observes regular checkpoints without starting one.

Read disk space, database files, caches and transfers in decimal units such as `3.31 GB`. RAM and prefetch buffers use binary units such as `7.56 GiB`. Durations range from nanoseconds to days. Values have at most two decimal places. For example, `59.999 s` displays as `1 min`. A disk warning compares the exact byte counts even if the rounded values look identical.

The monitor shows local time and one estimated finish time with the remaining duration. When an estimate is unavailable, the monitor shows the reason for the wait. Use `shardpacer status --json` to read the original numeric values. A missing measurement differs from a measured zero.

**Usage** `shardpacer monitor [OPTIONS]`

```sh
shardpacer monitor
```

[Global options](#global-options) apply here.

### Attempt

<a id="cmd-attempt"></a>
#### `shardpacer attempt`

Inspect one actual execution using an attempt ID from `batch attempts`.

**Usage** `shardpacer attempt [OPTIONS] <COMMAND>`

**Commands** · [`attempt artifacts`](#cmd-attempt-artifacts) · [`attempt logs`](#cmd-attempt-logs) · [`attempt show`](#cmd-attempt-show)

```sh
shardpacer attempt --help
```

[Global options](#global-options) apply here.

<a id="cmd-attempt-artifacts"></a>
#### `shardpacer attempt artifacts`

List the files and hashes stored durably for `ATTEMPT`. Pass the desired SHA-256 hash to `artifact get`.

**Usage** `shardpacer attempt artifacts [OPTIONS] <ATTEMPT>`

```sh
shardpacer attempt artifacts "$attempt"
```

[Global options](#global-options) apply here.

<a id="cmd-attempt-logs"></a>
#### `shardpacer attempt logs`

Fetch confirmed stdout and stderr for `ATTEMPT`. If both streams are empty, the CLI prints a hint on stderr. Run `shardpacer --json attempt show "$attempt"` to inspect `record.result.reason` and the stored adapter report. A test in a shared pytest session can have a traceback even when its own output is empty. With `--json`, `attempt logs` keeps returning the original hashes and byte counts.

**Usage** `shardpacer attempt logs [OPTIONS] <ATTEMPT>`

```sh
shardpacer attempt logs "$attempt"
```

[Global options](#global-options) apply here.

<a id="cmd-attempt-show"></a>
#### `shardpacer attempt show`

Read the start grant, outcome and acknowledgement for `ATTEMPT`. A logical test may have several attempts.

**Usage** `shardpacer attempt show [OPTIONS] <ATTEMPT>`

```sh
shardpacer attempt show "$attempt"
```

[Global options](#global-options) apply here.

### Artifact

<a id="cmd-artifact"></a>
#### `shardpacer artifact`

Download an output file by its content hash from the controller.

**Usage** `shardpacer artifact [OPTIONS] <COMMAND>`

**Commands** · [`artifact get`](#cmd-artifact-get)

```sh
shardpacer artifact --help
```

[Global options](#global-options) apply here.

<a id="cmd-artifact-get"></a>
#### `shardpacer artifact get`

Use a stored SHA-256 digest as `ARTIFACT` and write the verified bytes to the chosen local path.

**Usage** `shardpacer artifact get [OPTIONS] --output <OUTPUT> <ARTIFACT>`

```sh
shardpacer artifact get "$sha256" --output ./test.log
```

[Global options](#global-options) apply here.

| Switch | Meaning |
| --- | --- |
| `--output <OUTPUT>` | Write the artifact to this local destination file. |

### Timing

**Upgrading from v1.5.0, v1.4.0, v1.3.0, v1.2.1, v1.1.0 or v1.0.8.** Let running batches finish, stop the services and back up controller and runner state. Upgrade the controller, all runners and the pytest extension together. Check the profiles for the adapters you plan to use before submitting a batch.

After upgrading, try [runner preflight](#cmd-runner-check) before submitting work. The probe checks the existing sandbox without changing its permissions. Review [failure groups](#cmd-batch-diagnose) in the CLI or press `d` on a batch in the monitor. To [run failed tests again](#cmd-batch-rerun-failed), preview the selection first. Only an explicit submission starts a new batch. Upgrading the pytest adapter can change the recorded environment. If the check blocks a rerun, use `batch submit` to select tests in the new environment.

When upgrading from v1.3.0, the controller keeps existing results and runtimes. It adds an index for full resets and records the source of each new learning sample. Where older results lack this information, the timing report shows incomplete coverage. You can continue with the same database. A full reset deletes stored state and is unnecessary for the upgrade.

**Upgrading from v1.0.6 or earlier.** The controller starts a new scheduling history once. Earlier results and individual timings remain available for inspection. Old measurements, pending deliveries from previous attempts and prior learning decisions cannot seed the new predictions. Subsequent restarts preserve the new history. No manual database cleanup is needed.


<a id="cmd-timing"></a>
#### `shardpacer timing`

Inspect runtime history and influence the next measurement for a specific test.

**Usage** `shardpacer timing [OPTIONS] <COMMAND>`

**Commands** · [`timing list`](#cmd-timing-list) · [`timing remeasure`](#cmd-timing-remeasure)

```sh
shardpacer timing --help
```

[Global options](#global-options) apply here.

<a id="cmd-timing-list"></a>
#### `shardpacer timing list`

Inspect measured durations, estimates and incomplete observations. A censored observation gives a lower bound on the time the test needed.

Check `measured_series_sample` for eligibility. Where known, `sample_reason` describes the original decision. `first` and `repeat` refer to the order of confirmation within a comparable series. Planning still uses the most recent measurement by measurement time. Skips, expected failures, failed tests, incomplete times, estimates and opaque parameters cannot supply a full sample. A missing reason means the original evidence is unavailable.

As parameter values, the pytest adapter also recognizes the exact built-in **type objects** `bool`, `int`, `float`, `complex`, `str`, `bytes`, `list`, `tuple`, `dict`, `set`, `frozenset`, `range`, `slice`, `object`, `type`, `EOFError`, `IndexError`, `KeyError`, `KeyboardInterrupt`, `RuntimeError`, `TypeError` and `ValueError`. For example, `int`, `"int"` and `1` have three different proofs. A class named `int` in a repository cannot stand in for the built-in type. Only new measurements with a complete proof enter the series. Previously opaque results keep their original identities.

A measured JUnit zero appears as `0 s (JUnit report)` with `junit_reported_zero: true` and zero nanoseconds. It can replace an older positive measurement. A missing or invalid duration cannot supply a zero. Host factor calculations exclude a pair if the denominator is zero.

**Usage** `shardpacer timing list [OPTIONS] --repo <REPO>`

```sh
shardpacer timing list --repo . --runner worker-a
```

[Global options](#global-options) apply here.

| Switch | Meaning |
| --- | --- |
| `--repo <REPO>` | Identify the code source using the repository path on the client. |
| `--test <TEST>` | Match one exact test ID or adapter selector. |
| `--runner <RUNNER>` | Select one registered runner by name. |

<a id="cmd-timing-remeasure"></a>
#### `shardpacer timing remeasure`

Request a measurement for an exact test on a specific performance series the next time it runs. This command does not submit a new batch.

**Usage** `shardpacer timing remeasure [OPTIONS] --repo <REPO> --test-id <TEST_ID> --runner <RUNNER> --env <ENV>`

```sh
shardpacer timing remeasure --repo . --test-id "$test_id" --runner worker-a --env "$python_env"
```

[Global options](#global-options) apply here.

| Switch | Meaning |
| --- | --- |
| `--repo <REPO>` | Identify the code source using the repository path on the client. |
| `--test-id <TEST_ID>` | Use the exact logical test ID, including its code identity. Copy the ID from the batch records. |
| `--runner <RUNNER>` | Select one registered runner by name. |
| `--worker <WORKER>` | Narrow the operation to one worker ID on the selected runner. |
| `--env <ENV>` | Select an absolute remote Python interpreter, virtual environment directory or runner-registered environment name. |

### Calibration

<a id="cmd-calibration"></a>
#### `shardpacer calibration`

Compare worker limits on a reserved runner using a fixed set of pytest tests.

**Usage** `shardpacer calibration [OPTIONS] <COMMAND>`

**Commands** · [`calibration cancel`](#cmd-calibration-cancel) · [`calibration list`](#cmd-calibration-list) · [`calibration run`](#cmd-calibration-run) · [`calibration show`](#cmd-calibration-show)

```sh
shardpacer calibration --help
```

[Global options](#global-options) apply here.

<a id="cmd-calibration-cancel"></a>
#### `shardpacer calibration cancel`

End the reservation for calibration `ID` once already started work has drained.

**Usage** `shardpacer calibration cancel [OPTIONS] <ID>`

```sh
shardpacer calibration cancel "$calibration"
```

[Global options](#global-options) apply here.

<a id="cmd-calibration-list"></a>
#### `shardpacer calibration list`

List calibration runs in submission order, including their IDs.

**Usage** `shardpacer calibration list [OPTIONS]`

```sh
shardpacer calibration list
```

[Global options](#global-options) apply here.

<a id="cmd-calibration-run"></a>
#### `shardpacer calibration run`

Reserve `HOST` and run the fixed pytest selection at several concurrency levels. Use the returned calibration ID to inspect the measurements.

**Usage** `shardpacer calibration run [OPTIONS] --repo <REPO> --snapshot <SNAPSHOT> --env <ENV> --tests-from <TESTS_FROM> --workers <WORKERS> <HOST>`

```sh
shardpacer calibration run worker-a --repo . --snapshot HEAD --env "$python_env" --tests-from "$tests" --workers 1,2,4
```

[Global options](#global-options) apply here.

| Switch | Meaning |
| --- | --- |
| `--repo <REPO>` | Path to the repository on the submitting computer. A dot means the current directory. |
| `--snapshot <SNAPSHOT>` | Choose a Git revision such as `HEAD` or `WORKTREE` for the working tree. |
| `--env <ENV>` | Select an absolute remote Python interpreter, virtual environment directory or runner-registered environment name. |
| `--tests-from <TESTS_FROM>` | Read one exact selector per line from a file on the client. A single dash reads standard input. |
| `--workers <WORKERS>` | Comma-separated positive worker counts to measure, in the intended order. |

<a id="cmd-calibration-show"></a>
#### `shardpacer calibration show`

Use the calibration `ID` to inspect candidate worker counts, measurements and the host reservation.

**Usage** `shardpacer calibration show [OPTIONS] <ID>`

```sh
shardpacer calibration show "$calibration"
```

[Global options](#global-options) apply here.

### Config

<a id="cmd-config"></a>
#### `shardpacer config`

Inspect or change settings without restarting the controller.

**Usage** `shardpacer config [OPTIONS] <COMMAND>`

**Commands** · [`config get`](#cmd-config-get) · [`config list`](#cmd-config-list) · [`config set`](#cmd-config-set)

```sh
shardpacer config --help
```

[Global options](#global-options) apply here.

| Switch | Meaning |
| --- | --- |
| `--runner <RUNNER>` | Select the named runner for host settings. Omit it for controller settings. |

<a id="cmd-config-get"></a>
#### `shardpacer config get`

Read a single `KEY` from the [settings table](#settings). Select a runner for a host-specific key.

**Usage** `shardpacer config get [OPTIONS] <KEY>`

```sh
shardpacer config get slots --runner worker-a
```

[Global options](#global-options) apply here.

| Switch | Meaning |
| --- | --- |
| `--runner <RUNNER>` | Select the named runner for host settings. Omit it for controller settings. |

<a id="cmd-config-list"></a>
#### `shardpacer config list`

Print effective setting names and values. With a runner selected, inspect its slot limit and free-space reserve.

**Usage** `shardpacer config list [OPTIONS]`

```sh
shardpacer config list
```

[Global options](#global-options) apply here.

| Switch | Meaning |
| --- | --- |
| `--runner <RUNNER>` | Select the named runner for host settings. Omit it for controller settings. |

<a id="cmd-config-set"></a>
#### `shardpacer config set`

Apply `VALUE` to `KEY` while the service is running. Use the units shown in the [settings table](#settings) and verify the resulting value with `config get`.

**Usage** `shardpacer config set [OPTIONS] <KEY> <VALUE>`

```sh
shardpacer config set optimizer_time_budget 10
shardpacer config set bundle_unmeasured_parameters true
shardpacer config set bundle_max_tests 175
shardpacer config set bundle_target_seconds 30
```

[Global options](#global-options) apply here.

| Switch | Meaning |
| --- | --- |
| `--runner <RUNNER>` | Select the named runner for host settings. Omit it for controller settings. |

### Clean

<a id="cmd-clean"></a>
#### `shardpacer clean`

Preview a cleanup, apply a reviewed selection and track its progress across machines.

**Usage** `shardpacer clean [OPTIONS] <COMMAND>`

**Commands** · [`clean cache`](#cmd-clean-cache) · [`clean database`](#cmd-clean-database) · [`clean reset`](#cmd-clean-reset) · [`clean status`](#cmd-clean-status) · [`clean tests`](#cmd-clean-tests) · [`clean timings`](#cmd-clean-timings)

```sh
shardpacer clean --help
```

[Global options](#global-options) apply here.

<a id="cmd-clean-cache"></a>
#### `shardpacer clean cache`

Free managed caches and retired workspaces on matching hosts. Review protected and unreachable locations in the preview.

**Usage** `shardpacer clean cache [OPTIONS]`

```sh
shardpacer clean cache --runner worker-a --before 2026-01-01T00:00:00Z
```

[Global options](#global-options) apply here.

| Switch | Meaning |
| --- | --- |
| `--all` | Select all eligible entries of this kind. Omit individual filters when using this switch. |
| `--repo <REPO>` | Identify the code source using the repository path on the client. |
| `--runner <RUNNER>` | Select one registered runner by name. |
| `--before <BEFORE>` | Match observations strictly earlier than this UTC RFC 3339 timestamp, for example `2026-01-01T00:00:00Z`. |
| `--apply` | Submit a durable cleanup order. Omitting this flag produces a read-only preview. |
| `--request-id <REQUEST_ID>` | Identify an applied cleanup so the same request can be retried safely. Requires `--apply`. |

<a id="cmd-clean-database"></a>
#### `shardpacer clean database`

SQLite reuses freed pages automatically. Run this command during an idle period to return unused space to the filesystem. It preserves results, timing history and acknowledgement records. VACUUM can temporarily block writes and needs up to twice the database size in free space in addition to the 10 GB reserve.

**Usage** `shardpacer clean database [OPTIONS]`

```sh
shardpacer clean database --runner worker-a
shardpacer clean database --all --apply --request-id maintenance-01
```

[Global options](#global-options) apply here.

| Switch | Meaning |
| --- | --- |
| `--all` | Include the controller and every registered runner. Choose this or one runner. |
| `--runner <RUNNER>` | Select only the named runner. |
| `--apply` | Submit a durable maintenance order. Omit for a preview. Follow progress with `clean status`. |
| `--request-id <REQUEST_ID>` | Make retries of the applied order idempotent. Requires `--apply`. |

<a id="cmd-clean-reset"></a>
#### `shardpacer clean reset`

Start a fresh generation for an idle controller and its runners. The example only previews the reset. Applying it affects the entire managed installation.

For a full reset, ShardPacer waits for every registered runner to acknowledge cleanup before it clears the controller. A restart resumes the same order and preserves completed acknowledgements. Keep the order ID for `clean status`. After a successful reset the controller starts a new generation, so you may need to reconnect briefly. Personal SSH files and installed programs stay in place.

**Usage** `shardpacer clean reset [OPTIONS] --all`

```sh
shardpacer clean reset --all
```

[Global options](#global-options) apply here.

| Switch | Meaning |
| --- | --- |
| `--all` | Select all managed state. Required for reset. |
| `--apply` | Submit a durable cleanup order. Omitting this flag produces a read-only preview. |
| `--request-id <REQUEST_ID>` | Identify an applied cleanup so the same request can be retried safely. Requires `--apply`. |

<a id="cmd-clean-status"></a>
#### `shardpacer clean status`

Read the saved progress of cleanup order `ID` for each location. An unreachable runner can resume later.

**Usage** `shardpacer clean status [OPTIONS] <ID>`

```sh
shardpacer clean status "$cleanup"
```

[Global options](#global-options) apply here.

<a id="cmd-clean-tests"></a>
#### `shardpacer clean tests`

Remove confirmed test details and unshared artifacts while retaining receipts and timing samples. Choose one or more filters or request all eligible data.

**Usage** `shardpacer clean tests [OPTIONS]`

```sh
shardpacer clean tests --batch "$batch"
```

[Global options](#global-options) apply here.

| Switch | Meaning |
| --- | --- |
| `--all` | Select all eligible entries of this kind. Omit individual filters when using this switch. |
| `--repo <REPO>` | Identify the code source using the repository path on the client. |
| `--runner <RUNNER>` | Select one registered runner by name. |
| `--before <BEFORE>` | Match observations strictly earlier than this UTC RFC 3339 timestamp, for example `2026-01-01T00:00:00Z`. |
| `--apply` | Submit a durable cleanup order. Omitting this flag produces a read-only preview. |
| `--request-id <REQUEST_ID>` | Identify an applied cleanup so the same request can be retried safely. Requires `--apply`. |
| `--batch <BATCH>` | Select one exact batch ID. |
| `--test-id <TEST_ID>` | Use the exact logical test ID, including its code identity. Copy the ID from the batch records. |

<a id="cmd-clean-timings"></a>
#### `shardpacer clean timings`

Forget selected timing samples and learning requests, then rebuild the affected predictions. Choose one or more filters or request all eligible data.

**Usage** `shardpacer clean timings [OPTIONS]`

```sh
shardpacer clean timings --test-id "$test_id" --runner worker-a
```

[Global options](#global-options) apply here.

| Switch | Meaning |
| --- | --- |
| `--all` | Select all eligible entries of this kind. Omit individual filters when using this switch. |
| `--repo <REPO>` | Identify the code source using the repository path on the client. |
| `--runner <RUNNER>` | Select one registered runner by name. |
| `--before <BEFORE>` | Match observations strictly earlier than this UTC RFC 3339 timestamp, for example `2026-01-01T00:00:00Z`. |
| `--apply` | Submit a durable cleanup order. Omitting this flag produces a read-only preview. |
| `--request-id <REQUEST_ID>` | Identify an applied cleanup so the same request can be retried safely. Requires `--apply`. |
| `--batch <BATCH>` | Select one exact batch ID. |
| `--test-id <TEST_ID>` | Use the exact logical test ID, including its code identity. Copy the ID from the batch records. |

<a id="internal"></a>
### Internal processes

These hidden entry points implement the controller and runner protocol. ShardPacer starts them with a bound state directory, file descriptors or an isolated namespace. Use the public commands above for everyday work.

| Entry point | Purpose and arguments |
| --- | --- |
| `shardpacer server serve` | Serve the selected controller socket in the foreground as the child of `server start`. |
| `shardpacer runner-agent [--state STATE]` | Serve the SSH protocol. `--state` selects the runner's state directory. |
| `shardpacer runner-supervise STATE ATTEMPT` | Supervise a granted attempt in the indicated state directory and record its outcome. |
| `shardpacer runner-probe` | Check capabilities from inside the runner's isolation environment. |
| `shardpacer runner-exec -- PYTHON SELECTORS...` | Start the configured interpreter with the bound pytest arguments. The separator `--` ends option parsing. |
| `shardpacer runner-script -- ARGV...` | Run one program inside the isolated workspace and record its original exit code. |
| `shardpacer runner-android-jvm` | Discover local JVM tests or run an exact test through the project wrapper in a private workspace. |
| `shardpacer runner-flutter` | Resolve a Flutter package and discover test files or run a bound file in the private workspace. |
| `shardpacer runner-ctest` | Build and discover registrations or run a bound CTest selection inside the private workspace. |
| `shardpacer runner-cargo [BUILD] [SELECTOR]` | Collect Rust tests without arguments or run the exact selector for the supplied build fingerprint. |

<a id="ci"></a>
## 5. Testing and CI

[Run the Ubuntu test workflow](https://github.com/cdoehn/shardpacer/actions/workflows/tests.yml) by choosing **Run workflow** and selecting `dev`. From a shell with GitHub CLI access, use the following command.

```sh
gh workflow run tests.yml --repo cdoehn/shardpacer --ref dev
```

The [workflow](.github/workflows/tests.yml) accepts manual dispatches only. Independent jobs check Ubuntu 24.04 LTS and 26.04 LTS on x86-64. Each verifies the OS, sets up Bubblewrap, local SSH and the pytest compatibility environments, then runs formatting, Clippy, the README check and the complete locked Rust workspace tests. A failed job leaves the other job running so both results remain visible.

Older images without overlay support build a pinned Bubblewrap version on the disposable VM. If AppArmor blocks the UID mapping on Ubuntu 24.04, the job loads a temporary profile for `/usr/bin/bwrap` and repeats the isolation check. System-wide restrictions stay enabled.

The test badge at the top follows the workflow result for manual runs on `dev`. Open the badge to see the revision and the two job logs. A missing first run or a private repository without an authenticated viewer can leave a badge without a status. Release verification has separate acceptance and licensing checks.

### Test locally

The Node adapter tests need Node.js and npm. On a development host, run the following once in a fresh directory to prepare the local tools and offline caches. The helper downloads fixture dependencies. Each runner test then uses an isolated copy or writable layer.

```sh
export SHARDPACER_TEST_NODE_BIN="$(command -v node)"
export SHARDPACER_TEST_NPM="$(dirname "$(dirname "$(realpath "$(command -v npm)")")")"
export SHARDPACER_TEST_NODE_CACHE="$(mktemp -d)"
tools/validation/prepare-node "$SHARDPACER_TEST_NODE_CACHE"
export SHARDPACER_TEST_NODE_MODULES="$SHARDPACER_TEST_NODE_CACHE/tools/node_modules"
cargo test --locked --test runners adapters::node::
```

For the Android JVM integration tests, set `JAVA_HOME` to JDK 17 and `ANDROID_HOME` to an SDK with platform 35 and Build Tools 35.0.0. Run the following from the repository root with a fresh directory. Preparation downloads Gradle 8.10.2, checks its distribution digest and resolves the dependencies for the sample Android library. It writes the four `SHARDPACER_TEST_` paths for the JDK, SDK, Gradle cache and wrapper to `android.env`.

```bash
tools/validation/prepare-android "$HOME/shardpacer-android-tests"
while IFS= read -r setting; do export "$setting"; done < "$HOME/shardpacer-android-tests/android.env"
cargo test --locked --test runners adapters::android::
```

Flutter integration tests use `SHARDPACER_TEST_FLUTTER` (default `/opt/flutter/bin/flutter`). Set `SHARDPACER_TEST_PUB_CACHE` to a dedicated cache populated with `flutter pub get` for a copy of `tests/fixtures/flutter/pubspec.yaml` to run the fixture offline. The manual workflow uses Flutter 3.50.4 on Linux.

CTest integration tests require CMake and CTest 3.21 or newer, Make and C and C++ compilers. By default the tests use `/usr/bin/ctest` and the system toolchain. Set `SHARDPACER_TEST_CTEST` to an absolute CTest path to use a separate CMake installation. Optionally select a Ninja executable with `SHARDPACER_TEST_NINJA` or a compiler installation directory with `SHARDPACER_TEST_COMPILER_PREFIX`.

The integration tests launch disposable SSH endpoints on the loopback interface. Prepare an OpenSSH server and client, Bubblewrap, Git, rsync, strace and a working `/usr/bin/python3` with pytest 9.x. The tests need a real disk with space above the runner reserve. Set the two interpreter paths below to existing environments, or let the test fixtures use `uv` to create them.

```sh
export SHARDPACER_TEST_PYTEST_MIN=/path/to/pytest-9.0.0/bin/python
export SHARDPACER_TEST_PYTEST_REF=/path/to/pytest-9.2.0/bin/python
cargo fmt --all --check
CARGO_BUILD_WARNINGS=deny cargo clippy --locked --workspace --all-targets
cargo build --locked --workspace
python3 -B tools/validation/check_readme.py target/debug/shardpacer
cargo test --locked --workspace
```

The installed-layout test exercises a controller, SSH runner and ordinary Git checkout without the development repository or SpecRoad on the execution path. It traces file access with `strace`. The [README check](tools/validation/check_readme.py) walks public help pages and checks command headings, usage, switches, examples and local links.

The script transfer tests send data through a real SSH runner. The reuse test checks a transformed result and uses it as input to another job. It uses 1 MiB plus 17 bytes by default. The recovery test uses at least 33 MiB plus 17 bytes. A test-only relay disconnects both directions, the test damages a stored part in each, and the relay drops the final confirmation. The test checks the exact requested ranges and counts process starts. To exercise offsets beyond 4 GiB, use a test filesystem with at least 50 GiB free for the runner, controller, working copies and disk reserve.

    SHARDPACER_TEST_STREAM_MIB=5120 cargo test --release --locked --test runners adapters::script::streams:: -- --nocapture

### Release and measurement checks

The [release workflow](.github/workflows/release.yml) builds the Linux package and its licensing attachments. The [acceptance guide](tools/release/README.md) describes the 217 product checks (207 existing and 10 new), their host requirements and resumption. To test the release tooling with the Python environment of an installed SpecRoad CLI, run the following from the repository root.

```sh
"$(dirname "$(realpath "$(command -v specroad)")")/python3" -B -m unittest discover -s tools/release/tests -v
```

For the optional 1,500-test measurement, set `SHARDPACER_BENCH_V1=1`, set `SHARDPACER_TEST_BINARY` to the absolute path of an unpacked executable, and select a local output file with `SHARDPACER_BENCH_REPORT`. The fixture uses three local SSH endpoints with independent disk workspaces. One sample checks the setup. Use the [measurement guide](tools/measurements/README.md) for paired runs and tolerances.

```sh
cargo test --locked -p shardpacer --test runners -- integration::public_cli_measure:: --test-threads=1
```

<a id="troubleshooting"></a>
### Troubleshooting

| Symptom | Check |
| --- | --- |
| The controller is unreachable | Compare `--server`, `SHARDPACER_SERVER` and the state directory in both shells. Run `server status` under the account that started it. |
| A runner will not become ready | Check non-interactive SSH authentication, the trusted host key, the remote binary path, disk reserve and the Bubblewrap probe. Run `runner check HOST` again after fixing the reported problem. |
| Collection fails before a batch ID appears | Inspect the collection ID, snapshot and diagnostic. Check the interpreter and plugins on the runner or reproduce the Cargo build for that snapshot. |
| Tests need a shared session | Submit a group or the entire pytest selection with `--single-session`. |
| An attempt reports a resource limit | Check the failing operation in `attempt logs`. A runner write can exhaust disk space or inodes. Creating a namespace can hit a kernel limit with the same `ENOSPC` code. A code alone leaves the resource unknown. |
| A test reports a possible sandbox restriction | Run `shardpacer runner check HOST --isolation` on an affected runner. Look for a denied operation or a failed namespace creation in the attempt report. An application can mention its sandbox without identifying a specific policy. This hint changes neither isolation nor the recorded test outcome. |
| A program, shared library or Python module is missing | Check the installation, search paths and selected Python environment on the affected runner. ShardPacer only names components it can extract from a complete, recognized error message. |
| `batch wait` or `batch show` suggests `--single-session` | Two or more tests in the same file failed with the same error in the same phase across separate pytest invocations. Hints about the test environment take priority. If no such hint is present, try a new submission in one session to check whether session boundaries contributed. ShardPacer preserves the original results and never reruns tests based on this hint. |
| A build failed before tests started | Check the first compiler error, file name and line in the discovery diagnostic or `batch attempts`. ShardPacer scans failed build output one line at a time and considers up to 16 KiB per line. Keep the original logs for details. |
| Gradle succeeded but a JUnit XML report is missing | Check the report output for the named local test task. A previous report cannot confirm this run. |
| A dependency download returned HTTP 429 | Use a prepared local cache for the affected component. The diagnostic itself triggers no new request or test attempt. |
| A batch appears to wait after a test exits | Check `batch attempts` and `attempt show` for the outstanding result and required artifacts. The controller confirms completion after durable storage. |
| An installation cannot import the pytest adapter | Check that the executable and native extension share a prefix and that the extension filename starts with an underscore. |

<a id="documents"></a>
### Project documents and licenses

The [native ShardPacer SpecRoad project](specroad/README.md) is the sole source of truth for the product specification. The views below are generated from that project.

- [Markdown specification](specroad/generated/ShardPacer.md) · [HTML specification](specroad/generated/ShardPacer.html) · [v1.5.0 implementation plan](specroad/generated/ShardPacer-Implementierungsplan-v1.5.0.html) · [v1.4.0 implementation plan](specroad/generated/ShardPacer-Implementierungsplan-v1.4.0.html) · [v1.3.0 implementation plan](specroad/generated/ShardPacer-Implementierungsplan-v1.3.0.html) · [v1.2.1 implementation plan](specroad/generated/ShardPacer-Implementierungsplan-v1.2.0.html) · [v1.0.7 implementation plan](specroad/generated/ShardPacer-Implementierungsplan-v1.0.7.html) · [V1–V3 plan](specroad/generated/ShardPacer-Implementierungsplan.html)
- [SpecRoad project, acceptance cases and decisions](specroad/README.md) · [Development instructions](AGENTS.md)
- [Feasibility study](phase0/specroad/generated/Machbarkeitsstudie.html) · [Measurement report](phase0/ShardPacer_Machbarkeitsstudie_Ergebnisse.md)

The project documents are maintained in German. Download the HTML files to view them locally. The [v1.5.1 release](https://github.com/cdoehn/shardpacer/releases/tag/v1.5.1) includes checksums, a component inventory and the applicable third-party license texts. The release tooling verifies these files and checks whether any dependency requires a source attachment.
