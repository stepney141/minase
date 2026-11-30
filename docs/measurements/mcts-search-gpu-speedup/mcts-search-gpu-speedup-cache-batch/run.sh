#!/usr/bin/env bash
# フェーズ2の速度の計測: キャッシュなし（基準）とキャッシュありの版を、バッチの上限ごとに交互に時計の測定で比べる。
# 使い方: bash run.sh <基準のminase> <候補のminase> <出力ディレクトリ>
# リポジトリの最上位で実行する。ONNX Runtimeの環境とXDG_CACHE_HOMEを設定してから呼ぶ。
set -euo pipefail
BASE=$1
CAND=$2
OUT=$3
PROFILE=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../mcts-search-gpu-speedup-profile" && pwd)
NET=/mnt/synology_nas/minase/alphazero/nets/cycles-rl2-az/cycle-0100.onnx
RECORD=data/matches/mcts-royal-capture-temperature-royal-stc
COMMON=(--net "$NET" --cp-per-logit 1072.6529541015625 --rules L0,P0,R1,E0 --record "$RECORD"
  --pair 1 --pair 2 --pair 3 --pair 4 --pair 5 --pair 6 --mode clock)
mkdir -p "$OUT"
for batch in 16 32 64 128 256; do
  for side in base cand; do
    bin=$BASE; [ "$side" = cand ] && bin=$CAND
    python3 "$PROFILE/profile_replay.py" --minase "$bin" "${COMMON[@]}" --batch-size "$batch" \
      --out "$OUT/clock-stc-$side-b$batch.jsonl" 2> "$OUT/clock-stc-$side-b$batch.stderr"
  done
done
python3 "$PROFILE/summarize.py" "$OUT"/*.jsonl > "$OUT/summary.jsonl"
