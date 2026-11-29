#!/usr/bin/env bash
set -euo pipefail
source /home/stepney141/board-games/minase/tools/train/zero/env.sh
export XDG_CACHE_HOME=/home/stepney141/board-games/minase/data/dupprobe/cache
BIN=/home/stepney141/board-games/minase/data/worktrees/alphazero-rl-gpu-speedup-dupprobe/target/release/minase
NET=/mnt/synology_nas/minase/alphazero/experiments/rl2-c100-extra/run-3/train/model.onnx
for pair in initial:9300000000 shuffled-setup:9310000000; do
  start=${pair%%:*}; seed=${pair##*:}
  mkdir -p trace-$start
  date -Is
  MINASE_EVAL_TRACE_DIR=$PWD/trace-$start $BIN data zero-selfplay --output-dir out-$start --nn-model $NET \
    --nn-backend tensorrt --generation-commit 767e729fbd1626eaefa7d0a729e732c5642ae7bf --seed $seed --start-position $start \
    --games 512 --chunk-games 128 --target-positions 100000000 --simulations 64 --resign-threshold 0.07 \
    --threads 4 --devices 1 --games-per-thread 128 > $start.out 2> $start.err
  date -Is
done
