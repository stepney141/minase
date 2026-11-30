#!/usr/bin/env bash
# フェーズ1の計測: 保存済みのSTCの対局を指し直し、movestats profileを集める。
# 使い方: bash run.sh <minaseのバイナリ> <出力ディレクトリ>
# リポジトリの最上位で実行する。ONNX Runtimeの環境とXDG_CACHE_HOMEを設定してから呼ぶ。
set -euo pipefail
BIN=$1
OUT=$2
HERE=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
NET=/mnt/synology_nas/minase/alphazero/nets/cycles-rl2-az/cycle-0100.onnx
RECORD=data/matches/mcts-royal-capture-temperature-royal-stc
COMMON=(--minase "$BIN" --net "$NET" --cp-per-logit 1072.6529541015625 --rules L0,P0,R1,E0 --record "$RECORD")
mkdir -p "$OUT"
for batch in 16 256; do
  python3 "$HERE/profile_replay.py" "${COMMON[@]}" --batch-size "$batch" \
    --pair 1 --pair 2 --pair 3 --pair 4 --pair 5 --pair 6 --mode clock \
    --out "$OUT/clock-stc-b$batch.jsonl"
done
for batch in 16 128 256; do
  for nodes in 800 3200; do
    python3 "$HERE/profile_replay.py" "${COMMON[@]}" --batch-size "$batch" \
      --pair 1 --pair 2 --pair 3 --pair 4 --pair 5 --mode nodes --nodes "$nodes" --plies 40,120,240 \
      --out "$OUT/nodes$nodes-b$batch.jsonl"
  done
done
python3 "$HERE/summarize.py" "$OUT"/*.jsonl > "$OUT/summary.jsonl"
