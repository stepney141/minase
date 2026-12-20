# それぞれの教師で駒位置表を補正した第3世代と現行標準の対局

## 目的

[第3世代の駒位置表を自己対局の勝敗で補正し、未成の龍馬の補正量を全升でそろえた重み](../nnue-fit-correction/nnue-fit-correction-gen3-mean-horse-nodes20000.md)は、補正前の第3世代に対して+250.8 Eloだった。現行の探索係数の下で、この重みが[通常対局の標準](../../guides/evaluation-nnue.md#探索の測定に使う標準のネット)を100 Elo以上上回るかを直接対局で調べた。

## コマンドライン

[第3世代の補正結果](../nnue-fit-correction/nnue-fit-correction-replay.md)と[現行標準の重み](direct-screlu-mean-horse-vs-gen3-stc.md)を使い、次のコマンドをリポジトリのルートで実行した。開始前に比較する重みを選び、[固定ノードの診断](../../guides/sprt.md#探索量をそろえた診断固定ノード数)の予備測定として64ペアに固定した。

```bash
set -euo pipefail
run=data/matches/nnue-gen3-mean-horse-vs-direct-128-nodes20000
root=$PWD/data/strength-20261213/resume-20261214
runner=data/strength-20261213/runner-3.4.0/minase
engine=commit:d934e642fca4ff6d1f3513c5bbc8cb0cf396ca24
a=ad4be07073fe41ebbaf6b9911acf90426fc214b8a048af519c9e7f4d3226e15d
b=546d2085eeadd7bf54f4e2d3dbe777cdbf6e77698ce3187377b17a2cf3f483c7
test ! -e "$run" && test ! -e "$run.log" || exit 1
compute taskset -c 0,1,3,4 "$runner" match run \
  --run-dir "$run" --seed 6820122100000 \
  --candidate "$engine" --candidate-option "EvalFile=$root/fit-correction/matches/$a.bin" \
  --baseline "$engine" --baseline-option "EvalFile=$root/horse/$b.bin" \
  --rules lishogi --each nodes=20000 --concurrency 4 \
  elo --pairs 64 >"$run.log" 2>&1
tail -10 "$run.log"
```

## エンジン

両者にminase 3.6.0のコミット `d934e642fca4ff6d1f3513c5bbc8cb0cf396ca24` の同じ実行ファイルを使った。SHA-256は `f0664ae4d4e19d73e69891ea4587c011712532afaadb9c3b9343c2dc7275b285` である。両者とも[現行標準と同じv2.6.0の探索係数](../../adr/use-the-v260-search-coefficients-with-the-corrected-direct-network.md)を使い、`EvalFile` で重みを指定した。対局記録の `network_sha256` はそれぞれコマンドの `a` と `b` に一致した。

| 条件 | 候補の第3世代 | 基準の現行標準 |
|---|---|---|
| 第1層の幅と出力部 | 幅256から成分の積をとり、幅16と幅32の層を使う。 | 幅128の各成分を一定範囲に収めて2乗し、重み付きで足す。 |
| 学習と補正に使った教師 | 129ファイル | 30ファイル |
| 補正の対象 | 全局面に共通の駒位置表 | 序中盤の駒位置表 |
| 未成の龍馬の1枚あたりの補正量 | +156.182点 | 序中盤に+144.875点 |

両者とも[対象の21駒種を升ごとに補正](../nnue-fit-correction/nnue-fit-correction-replay.md#標準偏差の選択)し、そのうち未成の龍馬だけは補正量を各表の中で全升同じにした。補正前からあった升ごとの点数の差は残る。[現行標準](../../adr/use-the-uniform-dragon-horse-adjustment-for-play-and-search-comparisons.md)では残存駒数に応じて序中盤と終盤の表を補間するので、終盤に向かって補正の効果が小さくなる。

## 環境

2026年12月20日にIntel Core Ultra 7 265KF（物理20コア、論理20コア、メモリ約31 GiB）で実行した。使用する論理コアを4個に限り、同時に4ペアまで進めた。別の詰み探索の実験が並行していた。

対局実行器はminase 3.4.0で、実行ファイルのSHA-256は `84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb` だった。規則は `lishogi`、各エンジンは1スレッド、置換表は各256 MiB、先読みなし、手数上限は4,096手とした。

## 結果

対局実行器が出力した乱数の種は `seed: 6820122100000` だった。開始手順ごとに先後を入れ替えて2局指し、勝ちを1点、引き分けを0.5点、負けを0点とした。以下では候補の第3世代から見た値を示す。

| 項目 | 結果 |
|---|---|
| 有効ペアと破棄ペア | 64ペアが有効で、破棄はなかった。 |
| 勝敗と得点率 | 53勝74敗1分で、得点率は41.80%だった。 |
| ペアの合計得点が0、0.5、1、1.5、2点の度数 | `[18, 1, 37, 0, 8]` |
| 棋力差と95%信頼区間 | −57.5 Elo（−113.6〜−4.3 Elo） |
| 異常 | 不正着手、異常終了、応答の時間切れ、持ち時間切れ、拒否着手はすべて0件だった。 |
| 実行時間 | `summary.json` で353.3秒、実行器の出力で353.5秒だった。 |

各ペアの2局で開始手順が終わった直後の1手を比べた。第3世代と現行標準が同じ側の手番で別の手を選んだのは64ペア中52ペアだった。

## 結論

第3世代は補正後も現行標準に負け越した。補正前の第3世代に対する+250.8 Eloは、第3世代向けの探索係数で測った値である。対戦相手と探索係数の両方が違うので、+250.8 Eloと今回の−57.5 Eloの差から構造の効果は求められない。

今回比較した2つの重みは、構造のほかに教師、学習法、補正量も異なる。構造だけを替えた場合や、同じ持ち時間で対局した場合の差は分からない。
