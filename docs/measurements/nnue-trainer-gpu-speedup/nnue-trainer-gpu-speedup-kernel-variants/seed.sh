#!/usr/bin/env bash
# 足し算の順序や精度を変えた変種の判定。標準レシピの学習を、変更前の版でシード1と2、変種でシード1の3本走らせ、
# 最後の検証の損失Lで |L(変種,1) − L(前,1)| ≤ |L(前,1) − L(前,2)| を判定する。
#   seed.sh <変更前のバイナリ> <変種のバイナリ> <layerstack|simple> <出力ディレクトリ>
set -euo pipefail
ROOT=/home/stepney141/board-games/minase
PREV=$1 CAND=$2 S=$3 OUT=$4; mkdir -p "$OUT"
T=$ROOT/data/nnue-generation-iteration/gen-1/teacher
ALL=$(for i in $(seq 0 42); do printf '%s/book-%d.mnsd ' "$T" "$i"; done)
common="--data $ALL --rules lishogi --teacher-cp-per-logit 733.1159421542734 --lambda 1.0 --batch 16384 --batches-per-superbatch 2890 --superbatches 8 --lr-schedule cosine:8:0.027 --validation-superbatches 1 --device cuda --threads 16"
run() { local bin=$1 name=$2 seed=$3
  [ -f $OUT/$name/summary.json ] || $bin nnue train $S $common --seed $seed --output-dir $OUT/$name > $OUT/$name.log 2>&1; }
run $PREV prev-s1 1; run $PREV prev-s2 2; run $CAND cand-s1 1
python3 - "$OUT" <<'PY'
import json, sys
out = sys.argv[1]
def last(name):
    rows = [json.loads(l) for l in open(f"{out}/{name}/training.jsonl")]
    return rows[-1]["validation_loss"], rows[-1]["superbatch"]
p1, k1 = last("prev-s1"); p2, k2 = last("prev-s2"); c1, k3 = last("cand-s1")
assert k1 == k2 == k3 == 8, (k1, k2, k3)
d_change, d_seed = abs(c1 - p1), abs(p1 - p2)
print(f"L(prev,1)={p1:.9f} L(prev,2)={p2:.9f} L(cand,1)={c1:.9f}")
print(f"|cand-prev|={d_change:.3e} |seed|={d_seed:.3e} adopt={d_change <= d_seed}")
PY
