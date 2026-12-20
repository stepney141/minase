# 幅128の直接出力に幅16の隠れ層を加えたときの棋力差

## 目的

[同じ教師30ファイルで学んだ重み](../nnue-hidden-layer/nnue-hidden-layer-training.md)を使い、幅128の直接出力に幅16の隠れ層を1段加えると、1手2万ノードで100 Elo以上の改善が見込めるかを調べた。

## コマンドライン

[重みを組み込んだ実行ファイル](nnue-archive-october-binaries.md)を使い、次のコマンドをリポジトリのルートで実行した。比較する2本と64ペアの上限を開始前に決めた。[以前の比較案](nnue-archive-october-binaries/policy.json)にある6通り各200ペアの対局とは別の予備測定で、乱数の種も変えた。

```bash
set -euo pipefail
run=data/matches/nnue-hidden16-vs-direct-128-nodes20000
old=$PWD/data/strength-20261213/resume-20261214/october-play/build1
runner=data/strength-20261213/runner-3.4.0/minase
test ! -e "$run" && test ! -e "$run.log" || exit 1
(cd "$old" && sha256sum -c binaries.sha256)
compute taskset -c 16-19 "$runner" match run \
  --run-dir "$run" --seed 6820122000000 \
  --candidate "$old/s1 --protocol usi --rules lishogi" \
  --baseline "$old/d0b --protocol usi --rules lishogi" \
  --rules lishogi --each nodes=20000 --concurrency 4 \
  elo --pairs 64 >"$run.log" 2>&1
tail -10 "$run.log"
```

## エンジン

どちらの実行ファイルも、minase 2.4.0のコミット `bfdb9f4eedffb36a84e1fdeaeccd43756a8b697e` から[出力部の型と埋め込む重みを指定してビルド](nnue-archive-october-binaries/build.sh)した。重みは組み込みのため、対局記録の `network_sha256` は両者とも `null` である。[組み込み時の照合](nnue-archive-october-binaries/check.py)と今回の実行ファイルの検査に用いたSHA-256を示す。

| 構造 | 重み | 実行ファイル |
|---|---|---|
| 候補 S1（`$old/s1`） | `46d411cc9bf3f7a81a833443635d086827cde81d3dddcb44f842e9ebfb3b50bf` | `c6387d0c660d3e92210fd9afecc69cac1ec0d700d4a7e5f11e6912f6b68f5522` |
| 基準 D0b（`$old/d0b`） | `046be0e6e21b42e491eec06689e80683daa9b1e2ff639b7af2cdaa0ced706e4d` | `de8a900ee71b0cc6b852686bbaf3f41455f21de25f0d7cd4eaa0449648ed12f9` |

[出力部の計算](direct-screlu-historical-heads.md)では、両者とも第1層の各成分を一定範囲に収め、2乗して重み付きで足す。S1はこれに幅16の隠れ層から得た値を加える。両者とも駒数に応じて序中盤と終盤の駒位置表を補間し、学習後の補正は加えていない。学習時の乱数の種はともに1とした。検証損失が最小になったのは、S1が教師を1周した時点、D0bが2周した時点だった。

## 環境

2026年12月20日にIntel Core Ultra 7 265KF（物理20コア、論理20コア、メモリ約31 GiB）で実行した。使用する論理コアを4個に限り、同時に4ペアまで進めた。別の詰み探索の実験が並行していた。

対局実行器はminase 3.4.0で、実行ファイルのSHA-256は `84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb` だった。規則は `lishogi`、各エンジンは1スレッド、置換表は各256 MiB、先読みなし、手数上限は4,096手とした。

## 結果

対局実行器が出力した乱数の種は `seed: 6820122000000` だった。[先後を入れ替えた2局を1ペアとする集計](../../guides/sprt.md)で、勝ちは1点、引き分けは0.5点、負けは0点とした。以下では候補側から見た値を示す。

| 項目 | 結果 |
|---|---|
| 有効ペアと破棄ペア | 64ペアが有効で、破棄はなかった。 |
| 勝敗と得点率 | 47勝81敗0分で、得点率は36.72%だった。 |
| ペアの合計得点が0、0.5、1、1.5、2点の度数 | `[26, 0, 29, 0, 9]` |
| 棋力差と95%信頼区間 | −94.6 Elo（−161.8〜−33.6 Elo） |
| 異常 | 不正着手、異常終了、応答の時間切れ、持ち時間切れ、拒否着手はすべて0件だった。 |
| 実行時間 | `summary.json` で426.4秒、実行器の出力で429.8秒だった。 |

各ペアの2局では、同じ開始手順の直後にS1とD0bが1回ずつ同じ側の手を選ぶ。この最初の1手が違ったのは64ペア中25ペアだった。勝敗への影響は分からない。

## 結論

検証損失が最小になった重み同士で比べると、隠れ層を加えた側が負け越し、棋力差の95%信頼区間の上端も0を下回った。学習の更新回数をそろえた場合や、学習後に駒位置表を補正した場合は未検証である。
