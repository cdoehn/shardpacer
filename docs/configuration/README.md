# Inspecting live configuration

Use the same controller socket for the command and the clients that submit batches. Record the current values before a tuning experiment.

```sh
shardpacer config list
shardpacer config get optimizer_time_budget
shardpacer runner list
```

The optimizer budget limits local plan improvement in milliseconds. The default is 10. A runner’s slot limit separately controls parallel work on that machine. Reducing the limit lets already running attempts finish.

To compare budgets, change one setting at a time and keep the snapshot, test selection and available runners constant. Compare completion of the entire batch, including mandatory artifacts. The [settings table](../../README.md#settings) lists units and defaults. The [measurement procedure](../../tools/measurements/) describes paired runs.
