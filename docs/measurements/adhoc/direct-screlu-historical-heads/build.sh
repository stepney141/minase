#!/usr/bin/bash
set -euo pipefail
d=$(realpath "$1")
mkdir "$d/october" "$d/score"
git archive bfdb9f4eedffb36a84e1fdeaeccd43756a8b697e Cargo.toml Cargo.lock crates | tar -xf - -C "$d/october"
cp "$(dirname "$0")/historical.rs" "$d/score/historical.rs"
cat >"$d/score/Cargo.toml" <<'EOF'
[package]
name = "historical"
edition = "2024"
version = "0.1.0"

[[bin]]
name = "historical"
path = "historical.rs"

[dependencies]
minase = {path = "../october/crates/minase"}
minase-core = {path = "../october/crates/minase-core"}
serde_json = "=1.0.140"

[workspace]
EOF
cp "$d/october/Cargo.lock" "$d/score/Cargo.lock"
cargo build --offline --release -j1 --manifest-path "$d/score/Cargo.toml"
