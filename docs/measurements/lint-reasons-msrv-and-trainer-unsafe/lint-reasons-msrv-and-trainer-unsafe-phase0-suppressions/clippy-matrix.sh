#!/usr/bin/env bash
set -eu
cd /tmp/minase-plans/f0/tree
d=/tmp/minase-plans/f0
export CARGO_TARGET_DIR=$d/target
mode=$1
run() {
  local id=$1 rc=0; shift
  printf 'cargo clippy -j 3 --message-format=json -vv %s\n' "$*" > "$d/$mode-$id.command"
  cargo clippy -j 3 --message-format=json -vv "$@" > "$d/$mode-$id.jsonl" 2> "$d/$mode-$id.stderr" || rc=$?
  printf '%s\t%s\n' "$id" "$rc" >> "$d/$mode-results.tsv"
}
run a --workspace --all-targets
if [[ $mode != unsafe && $mode != safety ]]; then
  run b --workspace --lib --bins
  run c -p minase --all-targets --features search-stats,tuning
  run d -p minase --all-targets --features embedded-pst-search
fi
