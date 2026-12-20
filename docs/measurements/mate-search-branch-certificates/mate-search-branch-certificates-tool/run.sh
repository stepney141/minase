#!/usr/bin/env bash
set -euo pipefail

features=()
if [[ ${1-} == --arrival-diagnostics ]]; then
    shift
    features=(--features arrival-diagnostics)
fi
if (( $# < 4 )) || { [[ $3 != list ]] && (( $# < 6 )); }; then
    printf 'Usage: bash %s [--arrival-diagnostics] TARGET_DIR CPU {all|single|batch|finite|diagnose} [OPTIONS] PUZZLE VISITS VERTICES [PLY MOVE ...]\n' "$0" >&2
    printf '       bash %s TARGET_DIR CPU list [--input audit|usi] PUZZLE\n' "$0" >&2
    printf '       bash %s [--arrival-diagnostics] TARGET_DIR CPU compare AUDIT_DIR OUTPUT_DIR [COMPARE_OPTIONS]\n' "$0" >&2
    exit 2
fi

manifest=$(dirname -- "$(realpath -- "$0")")/Cargo.toml
target=$(realpath -m -- "$1")
cpu=$2
case "$cpu" in
    6|7) max_mib=3584 ;;
    12|13|14|15) max_mib=1856 ;;
    *) printf 'CPU must be 6, 7, 12, 13, 14, or 15\n' >&2; exit 2 ;;
esac
shift 2
taskset -c "$cpu" cargo build --release --locked "${features[@]}" --manifest-path "$manifest" --target-dir "$target" -j 1
binary="$target/release/mate-search-defence-graphs-phase1"
if [[ $1 == compare ]]; then
    shift
    exec taskset -c "$cpu" python3 -B "${manifest%/*}/compare.py" "$binary" --cpu "$cpu" --max-mib "$max_mib" "$@"
fi
exec compute taskset -c "$cpu" prlimit --as=$((max_mib * 1024**2)) -- "$binary" "$@"
