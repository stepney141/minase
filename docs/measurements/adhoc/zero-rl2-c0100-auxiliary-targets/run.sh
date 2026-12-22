#!/usr/bin/env bash
set -euo pipefail

DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd -- "$DIR/../../../.." && pwd)"
source "$ROOT/tools/train/zero/env.sh"

BUILD_DIR="${AUX_TARGET_BUILD_DIR:-/tmp/zero-rl2-c0100-aux-build}"
BIN="${AUX_TARGET_BIN:-$BUILD_DIR/release/zero-rl2-c0100-auxiliary-targets}"
if [[ ! -x "$BIN" ]]; then
  cargo build --manifest-path "$DIR/Cargo.toml" --target-dir "$BUILD_DIR" --release --offline
fi
CYCLE_DIR="${CYCLE_DIR:-/mnt/synology_nas/minase/alphazero/cycles-rl2-az/cycle-0100/selfplay}"
NET_PATH="${NET_PATH:-/mnt/synology_nas/minase/alphazero/cycles-rl2-az/cycle-0099/train/model.onnx}"
CACHE_ROOT="${CACHE_ROOT:-/tmp/zero-rl2-c0100-aux-trt-cache}"
RAW_DIR="${RAW_DIR:-/tmp/zero-rl2-c0100-aux-raw}"

"$BIN" \
  --cycle-dir "$CYCLE_DIR" \
  --net "$NET_PATH" \
  --cache-root "$CACHE_ROOT" \
  --out-dir "$RAW_DIR"
