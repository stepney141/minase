# 補正版の評価関数に合わせて探索係数83項目をv2.6.0の値に戻す

## ステータス

承認済み。決定日は2026年12月15日。

## コンテキスト

minaseでは通常対局に使う評価関数を第3世代から[旧系列の序中盤の点数を補正した版](archive/use-the-selected-direct-network-for-play-and-search-comparisons.md)に替えた。
[重みの選別中は探索係数を固定する](judge-evaluation-candidates-without-retuning-search-coefficients.md)ため、選別の時点では[第3世代に合わせて調整した係数](../measurements/adhoc/nnue-gen3-search-retune.md)を使っていた。
旧系列の評価関数に補正を加えた当時の探索係数は、v2.6.0の値と同じだった。
補正版の重みを固定して探索係数をその値に戻すと、[同じ局面数で読める深さと選ぶ手](../measurements/adhoc/direct-screlu-human-search.md)が変わる。
深さだけでは棋力を判断できないため、[探索係数を比べる計画](../plans/archived/direct-screlu-search-coefficients.md)で変更前後の版を対戦させた。

## 決定

[短時間での選別](../measurements/direct-screlu-search-coefficients/direct-screlu-search-coefficients-stc.md)と[長時間での判定](../measurements/direct-screlu-search-coefficients/direct-screlu-search-coefficients-ltc.md)に基づき、通常のαβ探索で使う探索係数83項目の既定値をv2.6.0の値に戻す。
時間配分の係数は変えない。

長時間の判定では、係数を戻した版が有効136ペアで182勝75敗15分だった。
対数尤度比は+2.9788で[採用の境界](../guides/sprt.md#統計的手続き)の+2.9444を超えた。
時間切れ、エンジン異常、対局実行器が合法とした相手の手の拒否はいずれも0件だった。

## 検討した代案

基準とした第3世代向けの設定を維持すれば、探索と時間配分の係数を同時に調整したときの組み合わせを保てる。
ただし、今回の補正版を使った長時間の対局では、探索係数を戻した版が優位だった。

後回しにした手を浅く読む手法（late move reductions）の係数だけを戻す案や、探索の開始局面で初めに読む評価値の範囲（aspiration window）を決める3項目だけを残して80項目を戻す案もあった。
[固定12局面](../measurements/adhoc/direct-screlu-parameter-groups.md)と[自己対局の64局面](../measurements/adhoc/direct-screlu-groups-on-recorded-positions.md)の両方で、読む深さにほとんど影響しない群の係数を替えても最善手が変わった。
そこで、今回の対局ではv2.6.0が使った83項目を一組として比較した。
一部の係数だけを戻す効果は今回の対局からは判断できないので、項目ごとの採否は決めなかった。

時間配分の係数をv2.6.0の値に戻す案では、持ち時間の使い方を直接変えることになる。
探索の変更だけを評価するため、今回の比較からは外した。

## 結果

[探索係数の既定値](../../crates/minase/src/search/params.rs)では、v2.6.0の探索係数83項目と変更前からの時間配分の係数を組み合わせる。
既定値はほかの重みを指定した探索や、通常の探索を使う自己対局生成にも共通する。
検定したのは補正版と規則セット`lishogi`を使った対局だけであり、ほかの重みや規則での効果までは保証しない。
