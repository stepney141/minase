set -euo pipefail
work=$(realpath "$1")
summary=data/nnue-outcome-regression/fit/summary.json
mapfile -t inputs < <(jq -r '.data[] | .path | split("/")[-1]' "$summary")
test "${#inputs[@]}" = 30
binary=$work/selection/target/release/minase-trainer
"$binary" nnue fit-linear --base "$work/selection/crates/minase/nets/nnue.bin" \
    --data "${inputs[@]/#/data/nnue-lr-schedule-gen/}" --tau 80 --seed 20261103 \
    --output-dir "$work/samples" --threads 1 >"$work/inputs.jsonl"
wc -c "$work"/samples/*