set -euo pipefail
src=$(realpath "$1")
d=$(realpath "$2")
work=$PWD/data/worktrees/direct-screlu-search-coefficients
prev=$work/docs/measurements/adhoc/direct-screlu-short-wins/tail.rs
# Reuse the exact referee and the all-replies test.
sed '/^\/\/ An alternative that escapes/,$d' "$prev" >"$d/probe.rs"
cp "$work/crates/minase/src/search/mate_in_three.rs" "$d/"
cat "$src/probe-body.rs" >>"$d/probe.rs"
cat >"$d/Cargo.toml" <<EOF
[package]
name = "short-threats"
version = "0.1.0"
edition = "2024"

[[bin]]
name = "probe"
path = "probe.rs"

[dependencies]
minase-core = { path = "$work/crates/minase-core" }
serde_json = "=1.0.157"
[workspace]
EOF
cargo build --offline --release --jobs 1 --manifest-path "$d/Cargo.toml"
