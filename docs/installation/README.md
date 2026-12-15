# Installing a matching runner

Use the [published package](../../README.md#install) or [build the workspace](../../README.md#build). Install the same build on the controller and every runner. Keep these two files under one prefix.

```text
bin/shardpacer
lib/shardpacer/_shardpacer_pytest.so
```

Check the remote account through a non-interactive SSH session. This uses the environment that will start the runner. Replace `runner-name` with your SSH destination.

```sh
ssh -o BatchMode=yes -o StrictHostKeyChecking=yes runner-name 'command -v shardpacer && shardpacer --version'
```

Verify the [runtime requirements](../../README.md#requirements), register the runner and run `shardpacer runner check HOST` before the [first batch](../../README.md#first-batch). The installed program runs independently of the source tree and SpecRoad.
