#!/usr/bin/env bash
# 候補のネットを、第3世代のネットと同じ診断（評価値の分布と合法手の評価差）にかける。
# 使い方: diagnose.sh <学習の実行ディレクトリの名前> <出力ディレクトリ>
# 世代反復の第1世代の付随ディレクトリの diagnose-generation.sh と同じ学習器、基準のPST、標本の条件、
# および合法手の局面のファイルを使う。評価値の分布は、候補の教師のうち番号が3の倍数の43本から
# 10,000局面を抽出し、第3世代のネット（対照）と候補のネットを同じ標本で比べる。
# 駒除去差分の診断は、連続生成スクリプトが学習機で removal.json として行う。
set -euo pipefail
name=$1
out=$2
R=/home/stepney141/board-games/minase
I=$R/data/nnue-generation-iteration
T=$I/bin/minase-trainer
D=$R/data/nnue-teacher-without-adjudication/train-$name
CANDIDATE=$(python3 -c "import json; print(json.load(open('$D/gen-3/generation.json'))['network_path'])")
CONTROL=/mnt/synology_nas/minase/nnue/nets/cbbccf6f5ee7097fd890086d2cf4bca72ed969da28353cb0c4a2f4d781acc244.bin
PST=$out/pst.bin
mkdir -p "$out"
git -C "$R" show f2eb705febe317229addc561ff8a0838c545e2eb:crates/minase/nets/pst.bin > "$PST"
books=()
for ((i = 0; i < 129; i += 3)); do books+=("$D/gen-3/teacher/book-$i.mnsd"); done
nice -n 19 "$T" diag nnue-distribution --pair control "$PST" "$CONTROL" --pair candidate "$PST" "$CANDIDATE" \
  --data "${books[@]}" --sample 10000 --seed 1 --output "$out/distribution.json"
nice -n 19 "$T" diag nnue-moves --net "$CANDIDATE" --base "$PST" \
  --positions "$I/diag-positions/human-1000/teacher.mnsd" --output "$out/moves.json"
python3 -I "$R/docs/measurements/nnue-generation-iteration/nnue-generation-iteration-gen1-training/moves_summary.py" \
  "$out/moves.json" > "$out/moves_summary.out"
echo "診断完了"
