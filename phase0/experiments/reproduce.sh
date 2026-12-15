#!/bin/bash
# Called on the workstation; all experiments (including the controller) run on the EliteDesks.
set -euo pipefail
repo=$(realpath "${1:?SpecRoad Apply1 checkout required}")
cd "$(dirname "$0")"
run=${2:?Give the new run a unique lowercase identifier}
dir=/var/tmp/shardpacer-p0-$run
input=$(mktemp -d)
trap 'rm -rf -- "$input"' EXIT
hosts=(elitedesk elitedesk1 elitedesk2)
head_run() { ssh -o BatchMode=yes elitedesk "cd '$dir' && $1"; }
python3 -B cluster.py bootstrap "$run"
python3 -B cluster.py transport "$run"
python3 -B cluster.py sync "$run"
python3 -B make_inputs.py "$repo" "$input"
python3 -B wide_inputs.py "$repo" "$input"
for host in "${hosts[@]}"; do
    ssh "$host" "mkdir -p '$dir/inputs'"
    rsync -a "$input"/{real.tar,synth.tar,revision.tar,inputs.json} "$host:$dir/inputs/"
    ssh "$host" "cd '$dir' && env/bin/python -B scripts/prepare.py"
done
rsync -a "$input"/{native.tar.gz,wide.tar,wide-source.json} "elitedesk:$dir/inputs/"
head_run "sh scripts/build.sh '$dir'"
head_run "env/bin/python -Bu scripts/learning.py 1800 >learning-default.log 2>&1" &
learning_pid=$!
# Only the sleeping timeout control overlaps with the quantitative campaigns.
head_run "env/bin/python -B scripts/campaign.py --only real-session short-session block connection snapshot material workspace-files workspace-large workspace-cpu workspace-memory prefetch plugins topology workers-cpu workers-files workers-memory real-workers"
for host in "${hosts[@]}"; do
    ssh "$host" "cd '$dir' && env/bin/python -B scripts/components.py && env/bin/python -B scripts/platform_probes.py"
done
head_run "env/bin/python -B scripts/campaign.py --only factorial"
head_run "env/bin/python -B scripts/extra.py hot scheduling focus learning copies"
head_run "env/bin/python -B scripts/transport_trials.py && env/bin/python -B scripts/faults.py"
head_run "if ! env/bin/python -B scripts/fallback.py >fallback.log 2>&1; then grep -q 'Permission denied' fallback.log; fi; env/bin/python -B scripts/platform_probes.py"
head_run "env/bin/python -B scripts/diagnostics.py && env/bin/python -B scripts/wide.py wide_run"
head_run "env/bin/python -B scripts/quota_guest.py && env/bin/python -B scripts/confirmation.py && env/bin/python -B scripts/capacity.py"
head_run "env/bin/python -B scripts/rust_profile.py && env/bin/python -B scripts/wide.py native integrity && env/bin/python -B scripts/limits.py"
head_run "env/bin/python -B scripts/followthrough.py"
wait "$learning_pid"
head_run "mkdir -p raw/provenance && cp work/faults.sqlite pacer policies pacer-counters policies-budget raw/provenance/ && sha256sum pacer policies pacer-counters policies-budget >raw/provenance/compiled.sha256 && cp inputs/inputs.json inputs/wide-source.json raw/provenance/"
python3 -B cluster.py fetch "$run"
python3 -B analyse.py "../results/$run"
ssh elitedesk1 "cd '$dir' && python3 -m venv --without-pip toolchain-plots && env/bin/python -m pip --disable-pip-version-check --python toolchain-plots install matplotlib==3.11.2 && mkdir work/figure"
rsync -a "../results/$run/paarvergleiche.csv" "elitedesk1:$dir/work/figure/"
ssh elitedesk1 "cd '$dir' && MPLCONFIGDIR='$dir/work/mplconfig' toolchain-plots/bin/python -B scripts/abbildung.py work/figure"
rsync -a "elitedesk1:$dir/work/figure/massnahmen.png" "../results/$run/"
python3 -B cluster.py remove "$run"
