#!/bin/bash
# 照合を実行する。引数: minaseの検討の結果のJSON（省略時は p5-cond-m.json）。出力はこのディレクトリに書く。
set -eu
cd "$(dirname "$0")"
R=/home/stepney141/board-games/minase
python3 compare.py \
  --minase-json "${1:-$R/data/mate-search-examination/out/p5/p5-cond-m.json}" \
  --problems $R/data/go-mate-vs-fmcs-aligned-conditions/problems.csv \
  --fmcs-dir $R/data/fmcs-tsume-collection \
  --graphs work/graphs \
  --engine $R/data/mate-search-examination/bin/minase-p5 \
  --eval-file $R/data/nnue-finny-tables/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin \
  --wineprefix work/wineprefix --work work --out .
python3 trace_judge.py \
  --minase-json "${1:-$R/data/mate-search-examination/out/p5/p5-cond-m.json}" \
  --problems $R/data/go-mate-vs-fmcs-aligned-conditions/problems.csv \
  --fmcs-dir $R/data/fmcs-tsume-collection \
  --graphs work/graphs \
  --engine $R/data/mate-search-examination/bin/minase-p5 \
  --eval-file $R/data/nnue-finny-tables/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin \
  --wineprefix work/wineprefix --work work --out .
python3 root_cause.py --out .
