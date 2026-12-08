#!/bin/sh
# Called over the existing SSH connection as the ordinary runner user.
set -eu
umask 077
study_dir=$1
case "$study_dir" in /var/tmp/shardpacer-p0-*) ;; *) exit 2 ;; esac
mkdir -m 700 "$study_dir"
cd "$study_dir"
mkdir scripts raw work cache transport wheels
export PIP_CACHE_DIR="$study_dir/toolchain-pip-cache"
printf '%s\n' "$2" > requirements-measurement.txt
hostname > host
date -u +%FT%TZ > started
ssh-keygen -q -t ed25519 -N '' -f transport/hostkey
if [ "$(hostname)" = elitedesk ]; then
    ssh-keygen -q -t ed25519 -N '' -f transport/client
fi
python3 -m venv env
env/bin/python -m pip --disable-pip-version-check download --only-binary=:all: -d wheels --require-hashes -r requirements-measurement.txt
env/bin/python -m pip --disable-pip-version-check install --no-index --find-links wheels --require-hashes -r requirements-measurement.txt
env/bin/python -m pip freeze --all > packages.txt
sha256sum wheels/*.whl > wheels.sha256
if [ "$(hostname)" = elitedesk ]; then
    mkdir toolchain
    curl -fsSL https://static.rust-lang.org/rustup/dist/x86_64-unknown-linux-gnu/rustup-init -o toolchain/rustup-init
    curl -fsSL https://static.rust-lang.org/rustup/dist/x86_64-unknown-linux-gnu/rustup-init.sha256 -o toolchain/rustup-init.sha256
    (cd toolchain && sha256sum -c rustup-init.sha256)
    chmod u+x toolchain/rustup-init
    RUSTUP_HOME="$study_dir/toolchain/rustup" CARGO_HOME="$study_dir/toolchain/cargo" toolchain/rustup-init -y --no-modify-path --profile minimal --default-toolchain 1.97.1 --target x86_64-unknown-linux-musl
fi
