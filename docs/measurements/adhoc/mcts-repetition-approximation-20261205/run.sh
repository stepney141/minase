#!/usr/bin/env bash
set -euo pipefail

unset CUDA_VISIBLE_DEVICES
source tools/train/zero/env.sh
export XDG_CACHE_HOME="$PWD/target/rep-approx-probe/xdg-cache"
mkdir -p "$XDG_CACHE_HOME"

BIN="${1:-target/rep-approx-probe/work/target/release/rep_approx_diag}"
OUT="${2:-docs/measurements/adhoc/mcts-repetition-approximation-20261205/results.json}"
NAS=/mnt/synology_nas/minase/alphazero

exec "$BIN" \
  --trt-cache target/rep-approx-probe/trt-cache \
  --out "$OUT" \
  --extra-dir target/rep-approx-probe/extracted/alphazero-rl-2-c100-extra-r3-ab500 \
  --extra-net "$NAS/experiments/rl2-c100-extra/run-3/train/model.onnx" \
  --stc-smoke-dir data/matches/mcts-search-gpu-speedup-bundle-smoke-stc-lishogi \
  --c100-net "$NAS/cycles-rl2-az/cycle-0100/train/model.onnx" \
  --c32-dir data/matches/alphazero-rl-restart-stc-c0032 \
  --c32-net data/nets/rl1-cycle-0032-u8f16.onnx \
  --mnsd "$NAS/cycles-rl2-az/cycle-0100/selfplay/chunk-00000.mnsd" \
  --c99-net "$NAS/cycles-rl2-az/cycle-0099/train/model.onnx" \
  --selfplay-config "$NAS/cycles-rl2-az/cycle-0100/selfplay/config.json"
