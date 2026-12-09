#!/usr/bin/env bash
set -eu
cd /tmp/minase-plans/b0-clock/tree
D=/tmp/minase-plans/b0-clock
export CARGO_TARGET_DIR="$D/target" PYTHONPATH="$D/parser"
py=$(uv python find 3.13)
n=$1
run() {
    local code=0
    "$@" || code=$?
    printf '%s\t%s\n' "$n" "$code" >> "$D/$stage.status.log"
}
git diff > "$D/$n.patch"
for stage in plain force; do
    flags=(-D unfulfilled_lint_expectations)
    if [[ $stage == force ]]; then flags+=(--force-warn clippy::disallowed_methods); fi
    run nice -n 19 cargo clippy -j 4 -p minase --lib --message-format=json -- "${flags[@]}" > "$D/$n-$stage.jsonl" 2> "$D/$n-$stage.stderr"
done
stage=shape1
run "$py" "$D/check_shape1.py" "$PWD" "$D/shape1.json" "$D/$n-force.jsonl" > "$D/$n-shape1.log" 2>&1
stage=shape2
run "$py" "$D/check_shape2.py" "$PWD" "$D/shape2.json" > "$D/$n-shape2.log" 2>&1
