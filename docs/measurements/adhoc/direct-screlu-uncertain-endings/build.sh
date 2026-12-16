#!/usr/bin/bash
set -euo pipefail
orig=$(realpath "$1")
dest=$(realpath "$2")
test ! -e "$dest/checking.rs"
cp "$orig"/{Cargo.toml,Cargo.lock,winning.rs} "$dest"
sed -e '/let mut found = Vec::new();/a\    let mut open = Vec::new();' \
    -e '/MateStatus::Unknown => {/a\                    open.push(json!([i+1,format!("{:?}",answer.reason().unwrap())]));' \
    -e 's/"unknown":unknown/"open":open,"unknown":unknown/' \
    "$orig/checking.rs" >"$dest/checking.rs"
test "$(diff -U0 "$orig/checking.rs" "$dest/checking.rs" | grep -c '^@@')" = 3
CARGO_BUILD_JOBS=1 cargo build --bin checking --release --locked --offline --manifest-path "$dest/Cargo.toml"
