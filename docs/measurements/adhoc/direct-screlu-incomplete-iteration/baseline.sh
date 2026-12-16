#!/usr/bin/bash
set -euo pipefail
d=$1
base=c4dda0b3881d2a7209dc012a8327ee20cb7dd662
new=9275575114332847564f57fbd2fe643dfe6b61b5
p=crates/minase/src/search/params.rs
git diff --name-only "$base" "$new" |cmp - <(printf '%s\n' "$p")
cmp "$d/src/$p" <(git show "$new:$p")
cp "$d/src/target/release/minase" "$d/candidate"
git show "$base:$p" > "$d/src/$p"
(
    cd "$d/src"
    cargo build --release --locked --offline -p minase --bin minase
)
cp "$d/src/target/release/minase" "$d/baseline"
sha256sum "$d"/{candidate,baseline}
