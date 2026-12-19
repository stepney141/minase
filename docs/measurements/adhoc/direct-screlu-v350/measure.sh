set -euo pipefail
src=$(dirname "$(realpath "$0")")
d=$(realpath "$1")
base=target/match-cache/f4f03a344d6811dc07ab7960f8bb1f944767b31b/minase
direct=target/match-cache/e057548780ba86738fd1c25bcd67ab24b49b7430/minase
driver="$src"/../direct-screlu-bench-rules/verify.py
probe() {
    local name=$1 engine=$2 role=$3
    sha256sum "$engine"
    nice -n 19 taskset -c 19 python3 -I "$src"/probe.py "$driver" "$engine" "$role" 16 100000 >"$d"/"$name".jsonl
    test "$(wc -l <"$d"/"$name".jsonl)" = 192
    sha256sum "$d"/"$name".jsonl
}
probe base "$base" baseline
probe direct3 "$direct" baseline
cmp "$d"/base.jsonl "$d"/direct3.jsonl
probe corrected "$direct" candidate
probe v350 "$d"/source/target/release/minase baseline
cmp "$d"/base.jsonl "$d"/v350.jsonl
probe merged3 "$2" baseline
cmp "$d"/base.jsonl "$d"/merged3.jsonl
probe merged "$2" candidate
cmp "$d"/corrected.jsonl "$d"/merged.jsonl
