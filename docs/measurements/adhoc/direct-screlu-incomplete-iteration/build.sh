#!/usr/bin/bash
set -euo pipefail
src=$(dirname "$0")
d=$1
rev=9275575114332847564f57fbd2fe643dfe6b61b5
mkdir "$d/src"
git archive "$rev" Cargo.lock Cargo.toml .cargo crates | tar -xf - -C "$d/src"
(
    cd "$d/src"
    python3 -I "$2/insert_trace.py"
    python3 -I "$src/branches.py"
    cargo build --release --locked --offline -p minase --bin minase
)
sha256sum "$d/src/target/release/minase"
