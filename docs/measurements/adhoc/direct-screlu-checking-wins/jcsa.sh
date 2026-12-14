#!/usr/bin/bash
set -euo pipefail
src=$(dirname "$(realpath "$0")")
d=$(realpath "$1")
module=$(realpath "$2")
bin=target/match-cache/e057548780ba86738fd1c25bcd67ab24b49b7430/minase
net=data/direct-screlu-evaluation/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin
run=direct-screlu-evaluation-jcsa-stc
mkdir "$d/jcsa"
j=$d/jcsa
cp "$d/Cargo.toml" "$d/Cargo.lock" "$j"
for name in checking winning; do
    sed -e 's/Rules::LISHOGI/Rules::JCSA/g' \
        -e 's/"L1", "L2", "P0", "P3", "R1", "E1", "E3"/"L0", "P0", "R1", "E0"/' \
        "$d/$name.rs" >"$j/$name.rs"
done
sed 's/RuleSet value lishogi/RuleSet value JCSA/g;s/L1,L2,P0,P3,R1,E1,E3/L0,P0,R1,E0/g' "$module" >"$j/replay.py"
sed 's/L1,L2,P0,P3,R1,E1,E3/L0,P0,R1,E0/g' "$src/verify.py" >"$j/verify.py"
CARGO_BUILD_JOBS=1 cargo build --offline --release --locked --manifest-path "$j/Cargo.toml" --bin checking
for n in 4096 65536; do
    "$j/target/release/checking" "$n" "$run=1-200" >"$j/$n.jsonl"
    test "$(wc -l <"$j/$n.jsonl")" = 400
    python3 -I "$j/verify.py" "$j/replay.py" "$bin" "$net" "$j/$n.jsonl" "$n" >"$j/checked$n.jsonl"
    jq -s -c '[length,(map(.tested)|add),(map(.no_mate)|add),(map(.unknown.NodeBudget//0)|add),(map(.unknown.NoWitness//0)|add),(map(.found|length)|add),([.[]|select(.found|length>0)]|length)]' "$j/$n.jsonl"
    sha256sum "$j"/{"$n","checked$n"}.jsonl
done
