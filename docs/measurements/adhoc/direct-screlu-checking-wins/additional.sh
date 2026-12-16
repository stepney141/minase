#!/usr/bin/bash
set -euo pipefail
src=$(dirname "$0")
d=$1
short=$2
o=$d/counter
mkdir "$o"
sed '/^\[\[bin\]\]$/,$d' "$short/Cargo.toml" >"$o/Cargo.toml"
cp "$short/Cargo.lock" "$o/"
for prog in seven reply; do
    printf '[[bin]]\nname="%s"\npath="%s.rs"\n' "$prog" "$prog" >>"$o/Cargo.toml"
    sed -e 's/{env, fs::File/{fs::File/' -e '/^fn main()/,$d' "$short/defend.rs" >"$o/$prog.rs"
    cat "$src/$prog.rs" >>"$o/$prog.rs"
done
cargo build --release --locked --offline --manifest-path "$o/Cargo.toml"
"$o/target/release/seven" <"$d/choices.jsonl" >"$o/seven.jsonl"
jq -sc '[length, map(select(.avoids_seven==null)), (map(.visited)|add)]' "$o/seven.jsonl"
"$o/target/release/reply" >"$o/replies.jsonl"
jq -sc '[length, map(select(.avoids==[])), (map(.visited)|add)]' "$o/replies.jsonl"
python3 -I "$src/exception.py" "$3" "$src" \
    data/direct-screlu-evaluation/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin \
    target/match-cache/9275575114332847564f57fbd2fe643dfe6b61b5/minase \
    target/match-cache/c4dda0b3881d2a7209dc012a8327ee20cb7dd662/minase >"$o/values.jsonl"
