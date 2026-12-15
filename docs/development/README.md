# Working on ShardPacer

The [root manifest](../../Cargo.toml) defines both the `shardpacer` package and its workspace. The default members include both support crates, so a normal build also produces the pytest hook. [Unit tests](../../src/) live with the implementation. Cargo discovers integration targets under [tests](../../tests/) and the planning benchmark under [benches](../../benches/).

From the repository root, build and run the installed-layout regression with the runner prerequisites from the [test guide](../../README.md#ci).

```sh
cargo build --locked --workspace
cargo test --locked -p shardpacer --test runners installed_shardpacer_tests_an_unmodified_repo_without_specroad
```

The [installation test](../../tests/integration/install.rs) starts an installed copy in a separate directory and checks file access with `strace`. For module changes also run the affected tests locally and follow [the development procedure](../../AGENTS.md) for the full workspace checks.

Cargo exposes two integration test targets. Use `cargo test --locked --test controller` for [controller tests](../../tests/controller/) and `cargo test --locked --test runners` for the SSH suites. Append a module filter such as `-- recovery::` to the latter to select one area. The [shared harness](../../tests/common/) and [fixtures](../../tests/fixtures/) set up the test environment.

Run `cargo bench --locked --bench planning` to measure [initial scheduling](../../benches/scheduling.rs) and [assignments on slot events](../../benches/throughput.rs) separately.

| Task | Location |
| --- | --- |
| Local series and commit checks | [Development tools](../../tools/development/) |
| CLI documentation and code references | [Validation](../../tools/validation/) |
| Paired experiments | [Measurements](../../tools/measurements/) |
| Package and acceptance checks | [Release](../../tools/release/) |
| Product model and plan | [SpecRoad](../../specroad/) |
| Historical feasibility experiments | [Phase 0](../../phase0/) |
