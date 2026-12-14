#!/usr/bin/env bash
set -euo pipefail
h=$1
unc=$2
d=$3
work=$PWD/data/worktrees/direct-screlu-search-coefficients
root=$PWD/data/worktrees/direct-screlu-evaluation
src=$(cd "$(dirname "$0")" && pwd)
study=$src/../direct-screlu-human-games
positions=data/audits/gen3-network-against-v2-6-0-2026-12-06/positions.json
engine=target/match-cache/e057548780ba86738fd1c25bcd67ab24b49b7430/minase
none="$d"/d45c5cb256bf20f9aa9c5357154eed5296e88c820f2f96edd00423cfdb505264.bin
two="$d"/a7ad19ecd8f4d0d2798c2719ae0ce80e8574e082960f8275c0b0e02946d81273.bin
other="$d"/11b61aa3a833795f924844be464b80aa26ac35296f5f440174ccda53aa3a7f5c.bin
all="$d"/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin
echo "a712acb3fadc5086c1e3d7aa677853188094c7037d8075a918297fba34ec8e72  $positions" | sha256sum -c
echo "5e302f94d62e58982548bd2dde628c54fa0fbc67844224f9a2c1d796be4ecac3  $h/selected.jsonl" | sha256sum -c
echo "7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d  $engine" | sha256sum -c
python3 -I "$src/split.py" "$work" "$d"
for net in "$none" "$two" "$other" "$all"; do
    echo "$(basename "$net" .bin)  $net" | sha256sum -c
done
cp "$src/lion.rs" "$work/docs/measurements/direct-screlu-evaluation/direct-screlu-evaluation-removal/removal.rs" "$d"
cat > "$d/Cargo.toml" <<EOF
[package]
name = "parts"
version = "0.1.0"
edition = "2024"
[[bin]]
name = "removal"
path = "removal.rs"
[[bin]]
name = "lion"
path = "lion.rs"
[dependencies]
minase = { path = "$root/crates/minase", default-features = false }
minase-core = { path = "$root/crates/minase-core" }
serde_json = "1"
[workspace]
EOF
cargo build --offline --release --manifest-path "$d/Cargo.toml"
bin=$d/target/release
"$bin/removal" "$positions" "$none" "$two" "$other" > "$d/first.csv"
"$bin/removal" "$positions" "$two" "$other" "$all" > "$d/second.csv"
jq -r '.moves' "$h/selected.jsonl" | "$bin/lion" > "$d/lion.txt"
python3 -I "$src/static.py" "$work" "$d" "$h/selected.jsonl" "$engine" "$none" "$two" "$other" "$all" > "$d/exact.json"
for net in "$other" "$two"; do
    python3 -I "$study/measure.py" "$engine" "$h/selected.jsonl" "$net" "${net%.bin}.jsonl"
done
python3 -I "$src/summary.py" "$d" "$h/selected.jsonl" "$unc/$(basename "$none" .bin).jsonl" \
    "${two%.bin}.jsonl" "${other%.bin}.jsonl" "$h/$(basename "$all" .bin).jsonl" > "$d/summary.json"
sha256sum "$d"/{first.csv,second.csv,lion.txt,exact.json,summary.json} "${two%.bin}.jsonl" "${other%.bin}.jsonl"
cat "$d"/{exact,summary}.json
