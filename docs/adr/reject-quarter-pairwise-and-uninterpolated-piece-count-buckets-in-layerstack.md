# A型のLayerStackにQuarterPairwiseと補間なしの駒数4区分を導入しない

## ステータス

承認済み。決定日は2026年12月10日。

## コンテキスト

A型のNNUEは、2026年11月19日の[構造のADR](compose-p-as-a-tatara-layerstack-with-a-psqt-and-halfkp-vm-as-a-simple-network.md)および[鏡映共有のADR](share-p-type-mirror-weights-in-the-first-layer-and-the-psqt.md)により、第1層（各視点の出力幅`H = 256`）の前半と後半を掛ける要素積`Pairwise`、単一区分の位置点数表`PSQT`、および後段の重みからなる`LayerStack`構造で組まれている。
しかしこの要素積では、A型が第1層の前後半で左右反転した特徴の重みを共有しているため異なる特徴どうしの積にならず、また単一区分では初期配置92枚から終盤25枚以下までを同じ重みで表現するため序盤と終盤の評価が競合する課題があった（[見直しの設計書](../plans/archived/nnue-loss-and-layerstack-revision.md)）。
さらに第1全結合層`L1`以降の計算は16ビットのSIMD（Single Instruction, Multiple Data）自動ベクトル化で高速化されており、後段の変更には探索速度を落とさない制約がある。
この制約は[SIMD自動ベクトル化のADR](compute-the-layerstack-dense-stage-in-16-bit-lanes-through-autovectorization.md)が定めている。

これらの課題を解決するため、第1層の要素積を4等分して盤面鏡映の組を畳み込み`L1`入力幅を半減する`QuarterPairwise`と、盤上総駒数を25枚刻みの4区間（0〜25、26〜50、51〜75、および76〜92枚）へ補間なしで切り替えて全区分共有の`L1`残差項を添える4区分`LayerStack`の2案を、それぞれ43巻の教師データで実装して検証した。
結果はいずれも選別基準（`bench`の毎秒ノード数`nps`中央値比0.98以上、かつ400ペアのSTC対局で点推定+5.0 Elo超）を下回った。
`QuarterPairwise`は`nps`中央値比が基準に届かず400ペアのSTC選別対局でも通過基準を満たさず、4区分`LayerStack`は実対局の平均探索深さで基準を上回ったにもかかわらず`nps`中央値比とSTC選別対局の双方で大きく負け越した（[フェーズ2選別記録](../measurements/nnue-loss-and-layerstack-revision/nnue-loss-and-layerstack-revision-phase2-selection.md)、[フェーズ3選別記録](../measurements/nnue-loss-and-layerstack-revision/nnue-loss-and-layerstack-revision-phase3-selection.md)）。

## 決定

A型の`LayerStack`には`QuarterPairwise`および補間なしで盤上の駒数に応じて4区分へ切り替える構成を導入せず、単一区分の`PSQT`（重み形式`PSQT=1`）と半幅要素積`j * (j + H/2)`を保つ。
2026年11月19日の[構造のADR](compose-p-as-a-tatara-layerstack-with-a-psqt-and-halfkp-vm-as-a-simple-network.md)および2026年11月27日の[SIMD自動ベクトル化のADR](compute-the-layerstack-dense-stage-in-16-bit-lanes-through-autovectorization.md)は置き換えない。

## 検討した代案

`QuarterPairwise`と盤面鏡映の畳み込みへ置き換える案は、`L1`入力次元の半減による表現力の低下を補えず、400ペアのSTC選別対局で基準を下回ったため採らない（[フェーズ2選別記録](../measurements/nnue-loss-and-layerstack-revision/nnue-loss-and-layerstack-revision-phase2-selection.md)）。
固定局面集に対する静的評価の重回帰分析では相手王駒近傍の非線形成分が増えたものの、最終検証損失、量子化誤差、および決定係数`R^2`のいずれも悪化し、時間制御下の対局での強さにつながらなかった。

盤上総駒数による補間なしの4区分切り替えを導入する案も、帯域ごとの標本の希薄化、量子化に伴う飽和の悪化、および区分境界の段差が評価精度を大きく損ねたため採らない（[フェーズ3選別記録](../measurements/nnue-loss-and-layerstack-revision/nnue-loss-and-layerstack-revision-phase3-selection.md)）。
43巻の教師を4つの駒数区分へ分けると、76〜92枚の序盤区分で一度も更新されない`PSQT`特徴が1区分時の28.43%から54.11%へ増え、互角局面が多いため第2全結合層のAdamW二次モーメント平均も26〜50枚区分の約100分の1にとどまって序盤の学習が進みにくくなった。
あわせて第2全結合層の0側クリップ率が45.52%から65.00%へ上昇して量子化による平均絶対誤差を9.16 cp（センチポーン、歩兵1枚の100分の1）から15.11 cpへ押し上げたほか、補間なしの段階的な切り替えにより隣接区分間で1特徴あたり平均20.20〜22.97 cpの`PSQT`差と、50〜51枚境界で−22.87 cpから+77.64 cpへ飛ぶ出力バイアスの段差が生じた。
なお、駒数に応じた評価の切り替え自体を否定するものではなく、tataraの枠組みへ載せ替える以前に用いていた2列の駒数による線形補間は[線形経路補間のADR](interpolate-the-linear-path-by-total-piece-count.md)で検証済みである。

## 結果

両候補の実装と重み形式の変更はすべて差し戻し、エンジンおよび学習器の`LayerStack`構造は単一区分のまま維持する。
今後、中将棋のA型評価関数で局面段階に応じた評価の分離を再検討する場合は、次の3点を条件とする。
すなわち、`PSQT`を補間のない区分で分割せず連続的な駒数による線形補間を用いること、後段の希少な駒数帯でも全区分で共有する重みと差分重みを併用するなどして勾配を共有すること、および第1層の累算器の更新と後段計算における16ビットSIMD自動ベクトル化を保てる形に限ることである。
