#!/usr/bin/env bash
set -euo pipefail

if [[ $# -lt 4 ]]; then
    echo 'Usage: bash measure.sh BENCH_BINARY SFEN "USI_MOVE ..." LENGTH [LENGTH ...]' >&2
    exit 2
fi

binary=$1
sfen=$2
moves=$3
shift 3

printf 'mode,plies,elapsed_ns,estimated_history_bytes,vm_hwm_kib\n'
for length in "$@"; do
    # VmHWM is process-wide: start a fresh process for every method and length.
    "$binary" clone "$sfen" "$moves" "$length"
    "$binary" rewind "$sfen" "$moves" "$length"
done
