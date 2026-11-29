#!/usr/bin/env bash
# フェーズ1の基準の測定。Botを止めて、bench-step、短い学習、検証の内訳を測る。
set -uo pipefail
ROOT=/home/stepney141/board-games/minase
OUT=$ROOT/data/nnue-trainer-gpu-speedup/phase1
B=$ROOT/data/nnue-trainer-gpu-speedup/bin
BASE=$B/minase-trainer-767e729f P1=$B/minase-trainer-70908127 PROBE=$B/minase-trainer-probe
CK=$ROOT/data/nnue-trainer-gpu-speedup/checkpoints
T=$ROOT/data/nnue-generation-iteration/gen-1/teacher
ALL=$(for i in $(seq 0 42); do printf '%s/book-%d.mnsd ' "$T" "$i"; done)
FOUR="$T/book-0.mnsd $T/book-1.mnsd $T/book-2.mnsd $T/book-3.mnsd"
KT=733.1159421542734
BOT=minase-lishogi-bot-bot-1
PART=$1  # bench か train
if [ "$PART" = train ] && pgrep -af '[m]inase (match run|spsa)|[c]argo (build|test|clippy)|[r]ustc |[m]inase-trainer'; then echo 'other load running; aborting' >&2; exit 1; fi
while pgrep -f '^/opt/minase/minase --protocol usi' >/dev/null; do sleep 30; done
docker stop "$BOT" >/dev/null; echo "bot stopped at $(date -Is)"
status=0
body() {
  set -e
  if [ "$PART" = bench ]; then
  for r in 1 2 3; do
    for t in 8 16; do
      $BASE nnue bench-step layerstack --batch 16384 --steps 50 --seed 1 --teacher-cp-per-logit $KT --lambda 1.0 --threads $t --profile --data $FOUR > $OUT/bench-layerstack-t$t-r$r.json
    done
    for c in early epoch1; do
      $P1 nnue bench-step simple --batch 16384 --steps 20 --seed 1 --teacher-cp-per-logit $KT --lambda 1.0 --threads 16 --profile --checkpoint $CK/simple-$c/latest.npz --data $FOUR > $OUT/bench-simple-$c-r$r.json
    done
  done
  return 0
  fi
  common="--data $ALL --rules lishogi --teacher-cp-per-logit $KT --lambda 1.0 --batch 16384 --superbatches 1 --batches-per-superbatch 2000 --lr-schedule cosine:1:0.027 --validation-superbatches 1 --seed 1 --device cuda"
  for t in 8 16; do
    $BASE nnue train layerstack $common --threads $t --output-dir $OUT/train-layerstack-t$t > $OUT/train-layerstack-t$t.log 2>&1
  done
  $PROBE nnue train layerstack $common --threads 16 --output-dir $OUT/probe-layerstack-t16 > $OUT/probe-layerstack-t16.log 2>&1
  $BASE nnue train simple $common --threads 16 --output-dir $OUT/train-simple-t16 > $OUT/train-simple-t16.log 2>&1
  $PROBE nnue train simple $common --threads 16 --output-dir $OUT/probe-simple-t16 > $OUT/probe-simple-t16.log 2>&1
}
(body) || status=$?
docker start "$BOT" >/dev/null
echo "bot started at $(date -Is); finished with status $status"
exit "$status"
