#!/usr/bin/env bash
set -euo pipefail

features=()
while [[ ${1-} == --arrival-diagnostics || ${1-} == --alloc-diagnostics ]]; do
    features+=(--features "${1#--}")
    shift
done
if (( $# < 3 )); then
    printf 'Usage: bash %s [--arrival-diagnostics] [--alloc-diagnostics] TARGET_DIR CPU COMMAND [ARGS...]\n' "$0" >&2
    printf '       bash %s TARGET_DIR CPU compare AUDIT_DIR OUTPUT_DIR [COMPARE_OPTIONS]\n' "$0" >&2
    printf 'Before building, run product/prepare.sh WORKTREE d84f0d7f5c0c25879e7d0ff572b9ef20f06fb852 WORKTREE/data/mate-search-branch-certificates/product/measure\n' >&2
    printf 'Use --checker TARGET_DIR/release/branch-certificate-checker for certificate generation.\n' >&2
    exit 2
fi

manifest=$(dirname -- "$(realpath -- "$0")")/Cargo.toml
target=$(realpath -m -- "$1")
cpu=$2
if [[ ! $cpu =~ ^[0-9]+$ ]]; then
    printf 'CPU must be a logical CPU number\n' >&2
    exit 2
fi
shift 2
compute taskset -c "$cpu" cargo build --release --locked "${features[@]}" --manifest-path "$manifest" --target-dir "$target" -j 1
binary="$target/release/branch-certificates"
if [[ $1 == compare ]]; then
    shift
    exec taskset -c "$cpu" python3 -B "${manifest%/*}/compare.py" "$binary" --cpu "$cpu" "$@"
fi
exec systemd-run --user --scope --slice=compute.slice -p MemoryMax=16G -p MemorySwapMax=0 -- taskset -c "$cpu" "$binary" "$@"
