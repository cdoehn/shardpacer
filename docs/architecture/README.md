# Following a batch through ShardPacer

Start at [main.rs](../../src/main.rs) to trace a CLI command. The controller and the remote runner use the same executable. The [library](../../src/lib.rs) defines the Rust modules shared by the process roles.

1. The CLI submits a snapshot, a test selection and a priority through the controller socket. The controller records an admitted batch in SQLite.
2. The scheduler chooses work for a free slot. It can start the next batch during the tail of the current one. An explicit group stays in one invocation.
3. The [runner](../../src/runner/) receives the assignment over SSH, checks the snapshot and prepares an isolated disk workspace. The adapter starts the selected test framework.
4. The controller commits the result and mandatory artifacts before acknowledging delivery. An acknowledgement allows the runner to remove private files. A group keeps shared state until its last member finishes.
5. The monitor reads a view of the controller state. Terminal rendering runs in the client.

The [pytest hook](../../crates/pytest-hook/) is a Rust extension loaded by the runner’s Python interpreter. The [cache format](../../crates/cache-format/) gives the hook and executable a shared representation. The [implementation plan](../../specroad/generated/ShardPacer-Implementierungsplan.html) tracks current and future adapters.
