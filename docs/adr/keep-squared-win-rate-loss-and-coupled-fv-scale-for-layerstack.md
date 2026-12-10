# A型のNNUEの学習では、Kullback-Leibler情報量と広い教師勝率尺度の比較の後も、勝率差の2乗損失と出力除数m＝round(8,128÷K_t)を続ける

## ステータス

承認済み。決定日は2026年12月10日。

## コンテキスト

A型のNNUEは、2026年11月14日の[損失関数のADR](train-the-nnue-on-search-value-teachers-with-the-squared-win-rate-difference.md)により、予測勝率と教師勝率の差の2乗を最小化して学習する設計となった。
このとき学習器`minase-trainer`は、現在A型で採っているtatara方式のLayerStack構造において、教師の探索値を勝率へ換算する1ロジットあたりの教師勝率尺度`K_t`に、出力の量子化基準値8,128を割って丸めた整数出力除数`m = round(8,128 ÷ K_t)`を連動させている（[勝率尺度分離のADR](separate-the-nnue-teacher-win-rate-scale-from-the-output-scale.md)）。
ここで探索値の単位である`cp`は、歩兵1枚を100とするセンチポーンを指す。
しかし、裸玉負けを含む`lishogi`規則の教師129巻で学んだ第3世代の標準ネット`Gen3`は、旧系列の30巻教師で学んだ旧公開版`v2.6.0`に対してSTCで負け越した（[比較監査](../audits/gen3-network-against-v2-6-0-2026-12-06.md)）。
優勢局面の静的評価回帰でも、`Gen3`は相手王駒近傍の攻め駒1枚あたりの寄与`near`および終局接近10手あたりの寄与`10ply`が`v2.6.0`より小さかった。
この原因を切り分けるため、日本中将棋連盟の標準規則に準じた`JCSA`規則セットで1巻最大7,500局を収めた旧系列の30巻教師を学び直した結果、優勢局面における感度の弱さは教師の違いではなく学習損失、勝率尺度、または`LayerStack`の構造側の問題であると判明した（[フェーズ0記録](../measurements/nnue-loss-and-layerstack-revision/nnue-loss-and-layerstack-revision-phase0-jcsa30.md)）。

そこで[見直しの設計書](../plans/archived/nnue-loss-and-layerstack-revision.md)では、大差局面で勾配が減衰する勝率差の2乗損失である`MSE`に代えて、予測確率差に比例した勾配を与えるベルヌーイ分布のKullback-Leibler情報量（以下`KL`情報量）の導入を検証した。
あわせて、`Gen3`の設定`K_t = 733.12 cp`と`m = 11`に対して、量子化単位を揃えるため`m = 11`に保ったまま`K_t`だけを1,039.58 cpへ広げる案も比べた。
`Gen3`と同じ129巻教師から選んだ43巻の部分集合による選別では、`KL`情報量と`K_t = 1,039.58 cp`を組み合わせた候補が基準条件および他の2候補を400ペアのSTC対局で上回った（[フェーズ1選別記録](../measurements/nnue-loss-and-layerstack-revision/nnue-loss-and-layerstack-revision-phase1-selection.md)）。
しかし同一設定を全129巻の`Gen3`教師で本学習した候補ネット`C*_full`では、後段の第1全結合層における線形活性化飽和率が43巻版の62.28%から74.02%へ上がった。
さらに、量子化前の実数評価と8ビット整数モデルの差の平均絶対誤差である`MAE`も43巻版の9.16 cpから15.68 cpへ広がり、`Gen3`の13.18 cpより悪化した（[フェーズ4本学習記録](../measurements/nnue-loss-and-layerstack-revision/nnue-loss-and-layerstack-revision-phase4-training.md)）。
続いて行った対`Gen3`の判定では、駒配置の偏りを測る第1関門の距離差`ΔM`が上限の+0.01以下を満たした一方、第2関門のSTCのGSPRTでは帰無仮説`H0`となり、関門を通過できなかった（[候補配置対局記録](../measurements/nnue-loss-and-layerstack-revision/nnue-loss-and-layerstack-revision-phase4-placement-stc.md)、[STCの測定記録](../measurements/nnue-loss-and-layerstack-revision/nnue-loss-and-layerstack-revision-phase4-gen3-stc.md)）。

## 決定

A型のNNUEの学習器は、これまでどおり勝率差の2乗損失と出力除数`m = round(8,128 ÷ K_t)`を維持し、学習コマンドに損失関数の切り替え引数および`m`に相当する`fv_scale`の手動指定引数を持たせない。
2026年11月14日の[損失関数のADR](train-the-nnue-on-search-value-teachers-with-the-squared-win-rate-difference.md)および2026年11月19日の[勝率尺度分離のADR](separate-the-nnue-teacher-win-rate-scale-from-the-output-scale.md)は置き換えない。

## 検討した代案

`KL`情報量と広い教師勝率尺度`K_t = 1,039.58 cp`（`m = 11`固定）を本学習へ採る案は、全129巻から学習した候補ネット`C*_full`が`Gen3`に対するSTCのGSPRTで`H0`となったため採らない。
実数評価の段階では`near`と`10ply`の感度が大きく改善したものの、更新回数が43巻の25,496回から76,520回へ増える過程で後段の8ビット量子化誤差が悪化し、43巻選別の標本誤差も重なって実戦での棋力向上につながらなかった。

`MSE`のまま`K_t = 1,039.58 cp`へ広げる案と、`KL`情報量で`K_t = 733.12 cp`を保つ案は、いずれも43巻選別の段階で候補から外れた（[フェーズ1選別記録](../measurements/nnue-loss-and-layerstack-revision/nnue-loss-and-layerstack-revision-phase1-selection.md)）。
前者は400ペアのSTC選別で基準に負け越して通過基準の+5.0 Elo超を満たさず、後者は基準に対して勝ち越したものの、通過候補どうしの決選対局で`K_t = 1,039.58 cp`の併用に及ばなかった。

## 結果

実験用の`--loss`および`--fv-scale`の引数と処理分岐は`minase-trainer`からすべて取り除き、学習コマンドの引数仕様は従来のまま保つ。
今回の検証により、8ビット量子化を伴うtatara方式のLayerStackでは、大差局面の勾配比重を高める変更や教師勝率尺度を広げる変更が、全129巻規模の更新回数で後段第1全結合層の線形活性化飽和と8ビット量子化誤差の悪化を招くおそれがあると分かった。
そのため、損失関数や勝率尺度の見直しを再び検討するときは、量子化前の実数評価における静的評価回帰指標や43巻の部分集合だけで優位を判断せず、全量学習後の8ビット量子化誤差が悪化していないこととSTCのGSPRT通過を前提条件とする必要がある。
