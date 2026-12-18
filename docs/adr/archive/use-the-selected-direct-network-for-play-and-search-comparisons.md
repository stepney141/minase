# 通常対局と探索の性能比較に使う標準の重みをA型の補正版に替える

## ステータス

置き換え済み。[通常対局と探索の性能比較に、未成の龍馬の補正量を全升でそろえた重みを使う](../use-the-uniform-dragon-horse-adjustment-for-play-and-search-comparisons.md)によって置き換えられた。

## コンテキスト

[世代反復の第3世代](../../plans/archived/nnue-generation-iteration.md)は、通常対局や探索の改良を測る際の標準として使われてきた。
[旧版との対局の調査](../../audits/gen3-network-against-v2-6-0-2026-12-06.md)では、第3世代を使う版は、同じ数の局面を読んでも旧版のv2.6.0に負け越していた。
この比較には探索自体の違いが含まれるため、[旧系列の評価関数を比べる計画](../../plans/archived/direct-screlu-evaluation.md)では、評価関数と、それを使って同点の手を並べる順序だけを変えた。

候補の1つはv2.6.0が使った重みである。
もう1つは、後に[別の初期値から学び直した重み](../../measurements/nnue-material-linear-init/nnue-material-linear-init-noninferiority-ltc.md)の序中盤の点数を対局結果に合わせた補正版である。
両者とも第3世代に対して短時間の選別を通過した。
[両候補の直接対局](../../measurements/direct-screlu-evaluation/direct-screlu-evaluation-corrected-vs-v260-stc.md)で勝ち越した補正版を、候補間の選別に使わなかった開始手順で第3世代と対局させた。
[長時間での判定](../../measurements/direct-screlu-evaluation/direct-screlu-evaluation-corrected-ltc.md)で補正版が優位となった。

駒の配置には[駒を取り除いたときの評価の歪み](../../measurements/direct-screlu-evaluation/direct-screlu-evaluation-removal.md)が影響しうる。
この懸念を踏まえ、エンジンの開発者は2026年12月13日に、今回は棋力を優先し、[駒配置の偏り](../../measurements/direct-screlu-evaluation/direct-screlu-evaluation-placement.md)も測って報告すると決めた。

## 決定

規則セット`lishogi`での長時間の判定に基づき、通常対局と今後の探索の比較に使う標準を、[A型の直接出力](../select-the-nnue-head-on-load-and-allow-direct-screlu-for-inference.md)を使う補正版の重みに替える。
重みは実行ファイルに埋め込まず、[指定手順](../../guides/evaluation-nnue.md#探索の測定に使う標準のネット)に従って、探索の変更を比べる対局では候補と基準の双方に同じ重みを`EvalFile`で指定する。

## 検討した代案

v2.6.0の重みを使えば、補正版で目立つ[歩兵や仲人を失うと評価が上がる局面](../../measurements/adhoc/direct-screlu-correction-and-piece-removal.md)を減らせるが、短時間の直接対局で補正版に負け越した。
第3世代のままなら、同じ構造を学び直したり、公開済みのファイルを使ったりできるが、長時間の判定を経て強いと分かった重みを通常対局に生かせない。
候補ごとに探索係数まで変えると重みの変更による効果を識別できないため、[既存の決定](../judge-evaluation-candidates-without-retuning-search-coefficients.md)に従って係数を固定した。

## 結果

重みを`EvalFile`で指定するため、標準を更新する前後で、同じコミットでも違う重みを使うことがある。
探索の測定結果を比べる際は、記録の[ファイル全体のSHA-256](../identify-nnue-networks-by-the-sha256-of-the-whole-file.md)を照合する必要がある。
この決定では、学習の出発点や公開済みの重みを変更しない。
他の規則や配備条件で同じ効果を見込めるとは限らない。
