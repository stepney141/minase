#!/usr/bin/env bash
# フェーズ4の変種の採否の測定。直前の版（PREV）と変種（CAND）のbench-step --profileを交互に3組測る。
#   variant.sh <PREVのバイナリ> <CANDのバイナリ> <layerstack|simple> <出力ディレクトリ>
# Simpleは1エポック後のチェックポイントから測る。Botを止めて測る。
set -uo pipefail
ROOT=/home/stepney141/board-games/minase
PREV=$1 CAND=$2 S=$3 OUT=$4; mkdir -p "$OUT"
T=$ROOT/data/nnue-generation-iteration/gen-1/teacher
FOUR="$T/book-0.mnsd $T/book-1.mnsd $T/book-2.mnsd $T/book-3.mnsd"
BOT=minase-lishogi-bot-bot-1
args="--batch 16384 --steps 30 --seed 1 --teacher-cp-per-logit 733.1159421542734 --lambda 1.0 --threads 16 --profile --data $FOUR"
[ "$S" = simple ] && args="$args --checkpoint $ROOT/data/nnue-trainer-gpu-speedup/checkpoints/simple-epoch1/latest.npz"
if pgrep -af '[c]argo (build|test|clippy)|[r]ustc |[m]inase-trainer nnue'; then echo 'other load running; aborting' >&2; exit 1; fi
while pgrep -f '^/opt/minase/minase --protocol usi' >/dev/null; do sleep 30; done
docker stop "$BOT" >/dev/null; echo "bot stopped at $(date -Is)"
body() {
  set -e
  for r in 1 2 3; do
    if [ $((r % 2)) = 1 ]; then order="prev cand"; else order="cand prev"; fi
    for tag in $order; do
      bin=$PREV; [ $tag = cand ] && bin=$CAND
      $bin nnue bench-step $S $args > $OUT/$tag-r$r.json
    done
  done
}
status=0
(body) || status=$?
docker start "$BOT" >/dev/null
echo "bot started at $(date -Is); finished with status $status"
python3 - "$OUT" <<'PY'
import json, sys, glob, statistics as st
out = sys.argv[1]
for key in ["compute_ms", "forward_ms", "backward_ms", "optimizer_ms"]:
    row = []
    for tag in ["prev", "cand"]:
        vals = []
        for f in sorted(glob.glob(f"{out}/{tag}-r*.json")):
            j = json.load(open(f))
            vals.append(j[key] if key in j else j["profile"][key])
        row.append((tag, st.median(vals), max(vals) - min(vals), vals))
    (_, mp, rp, _), (_, mc, rc, _) = row
    print(f"{key}: prev median {mp:.3f} range {rp:.3f}; cand median {mc:.3f} range {rc:.3f}; diff {mp-mc:+.3f}; adopt_rule {abs(mp-mc) > max(rp, rc)}")
PY
exit "$status"
