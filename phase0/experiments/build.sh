#!/bin/sh
set -eu
cd "$1"
rust="$PWD/toolchain/rustup/toolchains/1.97.1-x86_64-unknown-linux-gnu"
"$rust/bin/rustc" --edition=2021 --target x86_64-unknown-linux-musl -C opt-level=3 -C linker="$rust/lib/rustlib/x86_64-unknown-linux-gnu/bin/rust-lld" -C linker-flavor=ld.lld scripts/pacer.rs -o pacer
if [ -f scripts/policies.rs ]; then
    "$rust/bin/rustc" --edition=2021 --target x86_64-unknown-linux-musl -C opt-level=3 -C linker="$rust/lib/rustlib/x86_64-unknown-linux-gnu/bin/rust-lld" -C linker-flavor=ld.lld scripts/policies.rs -o policies
fi
"$rust/bin/rustc" --version > raw/rust-version.txt
sha256sum pacer > raw/pacer.sha256
for host in elitedesk1 elitedesk2; do
    ssh -F transport/config "$host" "umask 077; cat > $PWD/pacer && chmod 700 $PWD/pacer" < pacer
done
for host in elitedesk elitedesk1 elitedesk2; do
    if ! ssh -F transport/config -S "$PWD/transport/mux-$host" -O check "$host" 2>/dev/null; then
        ssh -F transport/config -MNf -S "$PWD/transport/mux-$host" "$host"
    fi
done
