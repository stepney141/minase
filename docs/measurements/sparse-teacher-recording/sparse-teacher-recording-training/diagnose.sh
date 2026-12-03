#!/usr/bin/env bash
# 記録する局面の間引きの候補のネットを、作業機で診断する。
# 使い方: diagnose.sh
# 世代反復の第1世代の付随ディレクトリの diagnose-generation.sh と同じ評価値の分布と合法手の評価差の診断を、
# 候補のネット、基準のネット（第3世代）、および教師を生成した第2世代のネットについて行う。
# 評価値の分布は全部の本をメモリに開くので、番号が8の倍数の候補の教師46本だけを渡す。
# 交差診断は、data/sparse-teacher-recording/cross-diag の集計器で、基準の教師129本と候補の教師363本の検証対局を集計する。
# 結果は data/sparse-teacher-recording/chain/gen-1/diag/ に書く。
set -euo pipefail
R=/home/stepney141/board-games/minase
D=$R/data/sparse-teacher-recording
G=$D/chain/gen-1
T=$R/data/nnue-decay-to-end/minase-trainer-afdc36fb
PST=$R/data/worktrees/sparse-teacher-recording-iteration/crates/minase/nets/pst.bin
NETS=/mnt/synology_nas/minase/nnue/nets
GEN2=$NETS/736227caec4d391a73595b47be877dccb06a570baae18e0ca0030b2c0dba0129.bin
BASE=$NETS/cbbccf6f5ee7097fd890086d2cf4bca72ed969da28353cb0c4a2f4d781acc244.bin
CAND=$(python3 -c "import json; print(json.load(open('$G/generation.json'))['network_path'])")
SCALE=$(python3 -c "import json; print(json.load(open('$G/generation.json'))['teacher_cp_per_logit'])")
mkdir -p "$G/diag"
books=()
for ((i = 0; i <= 362; i += 8)); do books+=("$G/teacher/book-$i.mnsd"); done
"$T" diag nnue-distribution --pair gen2 "$PST" "$GEN2" --pair base "$PST" "$BASE" --pair cand "$PST" "$CAND" \
  --data "${books[@]}" --sample 10000 --seed 1 --output "$G/diag/distribution.json"
"$T" diag nnue-moves --net "$CAND" --base "$PST" \
  --positions "$R/data/nnue-generation-iteration/diag-positions/human-1000/teacher.mnsd" --output "$G/diag/moves.json"
python3 -I "$R/docs/measurements/nnue-generation-iteration/nnue-generation-iteration-gen1-training/moves_summary.py" \
  "$G/diag/moves.json" > "$G/diag/moves_summary.out"
base_books=()
for book in "$R"/data/nnue-generation-iteration/gen-3/teacher/book-*.mnsd; do base_books+=(--data "base=$book"); done
cand_books=()
for book in "$G"/teacher/book-*.mnsd; do cand_books+=(--data "cand=$book"); done
"$D/cross-diag/target/release/cross-diag" "$G/diag/cross.csv" --scale "$SCALE" --net "base=$BASE" --net "cand=$CAND" \
  "${base_books[@]}" "${cand_books[@]}"
python3 -I "$D/cross-diag/report.py" "$G/diag/cross.csv" --bootstrap 1000 --seed 1 > "$G/diag/cross_report.out"
echo "診断完了"
