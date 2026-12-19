#!/usr/bin/bash
set -euo pipefail
src=$(dirname "$(realpath "$0")")
work=$PWD/data/worktrees/direct-screlu-evaluation
d=$(realpath "$1")
cp "$src"/checking.rs "$d/"
sed 's/if t\["side"\] != end\["winner"\]/if t["side"] == end["winner"]/' "$d/checking.rs" >"$d/winning.rs"
test "$(diff -U0 "$d"/{checking,winning}.rs | grep -c '^@@')" = 1
cat > "$d"/Cargo.toml <<EOF
[package]
name = "checking"
version = "0.1.0"
edition = "2024"
[[bin]]
name = "checking"
path = "checking.rs"
[[bin]]
name = "winning"
path = "winning.rs"
[dependencies]
minase = { path = "$work/crates/minase", default-features = false }
minase-core = { path = "$work/crates/minase-core" }
serde_json = "=1.0.140"
[workspace]
EOF
CARGO_BUILD_JOBS=1 cargo build --release --offline --manifest-path "$d/Cargo.toml"
