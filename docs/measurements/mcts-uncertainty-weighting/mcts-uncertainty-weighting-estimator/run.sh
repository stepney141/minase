#!/usr/bin/env bash
set -euo pipefail

STEP="${1:-all}"
DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd -- "$(git -C "$DIR" rev-parse --path-format=absolute --git-common-dir)/.." && pwd)"
source "$ROOT/tools/train/zero/env.sh"

COMMIT_BASE="${COMMIT_BASE:-2d59496e6975820a6cc0b29fa2a93838bda89c99}"
RUN_DIR="${RUN_DIR:-$ROOT/data/matches/mcts-puct-spsa-stc-nodes}"
NET_PATH="${NET_PATH:-/mnt/synology_nas/minase/alphazero/experiments/rl2-c100-extra/run-3/train/model.onnx}"
ESTIMATOR_PATH="${ESTIMATOR_PATH:-$ROOT/data/experiments/mcts-uncertainty-weighting/phase1-estimator/estimator.onnx}"

WORK="${WORK_DIR:-/tmp/mcts-uw-probe-work}"

if [[ "$STEP" == "all" || "$STEP" == "--prepare-only" ]]; then
  rm -rf "$WORK/repo" "$WORK/tool"
  mkdir -p "$WORK/repo" "$WORK/tool" "$WORK/trt-cache"

  git -C "$ROOT" archive "$COMMIT_BASE" | tar -x -C "$WORK/repo"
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

if [[ "$STEP" == "--exec-criterion3" ]]; then
  shift
  OUT_JSON="${OUT_JSON:-$WORK/criterion3_and_stage1.json}"
  "$WORK/target/release/mcts-uncertainty-weighting-probe" \
    --mode criterion3 \
    --run-dir "$RUN_DIR" \
    --net "$NET_PATH" \
    --estimator "$ESTIMATOR_PATH" \
    --cache-dir "$WORK/trt-cache" \
    --commit-base "$COMMIT_BASE" \
    --out "$OUT_JSON" \
    "$@"
elif [[ "$STEP" == "--exec-stage2" ]]; then
  shift
  STAGE1_JSON="${STAGE1_JSON:-$WORK/criterion3_and_stage1.json}"
  OUT_JSON="${OUT_JSON:-$WORK/stage2_raw.json}"
  "$WORK/target/release/mcts-uncertainty-weighting-probe" \
    --mode stage2 \
    --run-dir "$RUN_DIR" \
    --net "$NET_PATH" \
    --estimator "$ESTIMATOR_PATH" \
    --cache-dir "$WORK/trt-cache" \
    --commit-base "$COMMIT_BASE" \
    --stage1-json "$STAGE1_JSON" \
    --out "$OUT_JSON" \
    "$@"
elif [[ "$STEP" == "all" ]]; then
  "$WORK/target/release/mcts-uncertainty-weighting-probe" \
    --mode criterion3 \
    --run-dir "$RUN_DIR" \
    --net "$NET_PATH" \
    --estimator "$ESTIMATOR_PATH" \
    --cache-dir "$WORK/trt-cache" \
    --commit-base "$COMMIT_BASE" \
    --out "$WORK/criterion3_and_stage1.json"
fi
