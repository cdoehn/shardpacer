# Finding a stalled batch

Follow the identifiers returned by each command. Replace the uppercase arguments with the actual IDs.

```sh
shardpacer batch show BATCH
shardpacer batch attempts BATCH
shardpacer attempt show ATTEMPT
shardpacer runner check HOST
```

- **No attempt started.** Check runner eligibility, free slots and batch priority. Confirm that SSH can reach the registered host without a prompt.
- **An attempt exited but the batch is still open.** Check the result and mandatory artifact transfers. The controller must durably record them before it acknowledges the attempt.
- **The runner fails its isolation check.** Verify overlay support, unprivileged user namespaces and the disk reserve on that runner. Check the [Bubblewrap probe](../../README.md#requirements) as the runner account.
- **Only the installed copy fails.** Verify [the executable and Python extension](../installation/) came from the same package and share the same prefix.

See [more symptoms](../../README.md#troubleshooting) and the [CLI reference](../../README.md#commands).
