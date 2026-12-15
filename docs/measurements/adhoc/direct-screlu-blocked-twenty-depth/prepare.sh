set -euo pipefail
original=$(realpath "$1")
study=$(realpath "$2")
out=$(realpath "$3")
cp "$study/retest.json" "$out/"
check() {
    local name=$1 field=$2
    local digest
    digest=$(jq -er ".$field" "$out/retest.json")
    echo "$digest  $original/$name" | sha256sum -c
}
check design.json source_sha256
check selected.json sample_sha256
check positions.jsonl positions_sha256
jq -e '.nodes == 20000' "$original/design.json" >/dev/null
jq -e '.replay_nodes == 80000' "$out/retest.json" >/dev/null
jq --slurpfile r "$out/retest.json" '.nodes = $r[0].replay_nodes | .play = $r[0].repeat' \
    "$original/design.json" >"$out/design.json"
cp "$original"/{positions.jsonl,selected.json,roots.py,continue.py,report.py} "$out/"
mkdir -p "$out/target/release"
cp "$original/target/release/referee" "$out/target/release/"
