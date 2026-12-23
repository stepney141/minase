#!/usr/bin/env bash
set -euo pipefail

MODE="${1:-all}"
DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd -- "$(git -C "$DIR" rev-parse --path-format=absolute --git-common-dir)/.." && pwd)"
source "$ROOT/tools/train/zero/env.sh"

COMMIT_M="${COMMIT_M:-46f0f331}"
RUN_DIR="${RUN_DIR:-$ROOT/data/matches/mcts-puct-spsa-stc-nodes}"
NET_PATH="${NET_PATH:-/mnt/synology_nas/minase/alphazero/experiments/rl2-c100-extra/run-3/train/model.onnx}"

WORK="${WORK_DIR:-/tmp/mcts-puct-spsa-activation-work}"
RAW_JSON="$WORK/raw.json"

if [[ "$MODE" == "all" || "$MODE" == "--prepare-only" ]]; then
  rm -rf "$WORK"
  mkdir -p "$WORK/repo" "$WORK/tool" "$WORK/trt-cache"

  git -C "$ROOT" archive "$COMMIT_M" | tar -x -C "$WORK/repo"
  patch -d "$WORK/repo" -p1 < "$DIR/probe.patch"
  cp "$DIR/Cargo.toml" "$WORK/tool/"
  if [[ -f "$DIR/Cargo.lock" ]]; then
    cp "$DIR/Cargo.lock" "$WORK/tool/Cargo.lock"
  else
    cp "$ROOT/Cargo.lock" "$WORK/tool/Cargo.lock"
  fi
  cp -r "$DIR/src" "$WORK/tool/"

  cargo build --manifest-path "$WORK/tool/Cargo.toml" --target-dir "$WORK/target" --release --offline
  if [[ ! -f "$DIR/Cargo.lock" ]]; then
    cp "$WORK/tool/Cargo.lock" "$DIR/Cargo.lock"
  fi
fi

if [[ "$MODE" == "all" || "$MODE" == "--exec-only" ]]; then
  if [[ "$MODE" == "--exec-only" && $# -ge 3 ]]; then
    N_STC="$2"
    N_LTC="$3"
  fi
  N_STC="${N_STC:?N_STC must be set}"
  N_LTC="${N_LTC:?N_LTC must be set}"
  "$WORK/target/release/mcts-puct-spsa-activation" \
    --run-dir "$RUN_DIR" \
    --net "$NET_PATH" \
    --cache-dir "$WORK/trt-cache" \
    --commit-m "$COMMIT_M" \
    --n-stc "$N_STC" \
    --n-ltc "$N_LTC" \
    --out "$RAW_JSON"
fi
