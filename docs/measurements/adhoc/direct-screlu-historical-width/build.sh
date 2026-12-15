#!/usr/bin/bash
set -euo pipefail
d=$(realpath "$1")
p="$d/score"
mkdir "$d/november" "$p"
git archive c5910ea55fc0bf928690a730a264c48573aba04f Cargo.toml Cargo.lock crates | tar -xf - -C "$d/november"
cp "$(dirname "$0")/values.rs" "$p/values.rs"
cp "$2/choice.rs" "$p/choice.rs"
cat >"$p/Cargo.toml" <<'EOF'
[package]
name = "widths"
edition = "2024"
version = "0.1.0"

[[bin]]
name = "values"
path = "values.rs"

[[bin]]
name = "choice"
path = "choice.rs"

[dependencies]
minase = {path = "../november/crates/minase"}
minase-core = {path = "../november/crates/minase-core"}
serde_json = "=1.0.140"

[features]
invariants = ["minase/invariants"]

[workspace]
EOF
cp "$d/november/Cargo.lock" "$p/Cargo.lock"
cargo build --offline --release -j1 --manifest-path "$p/Cargo.toml"
cp "$p/target/release/values" "$p/target/release/choice" "$d/"
cargo build --bin choice --features invariants --offline --release --locked -j1 --manifest-path "$p/Cargo.toml"
cp "$p/target/release/choice" "$d/checked"
