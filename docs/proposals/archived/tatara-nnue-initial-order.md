# 将棋のNNUE学習器tataraからminaseへ移す技法の初期優先順位と費用試算

本提案は、2026年11月3日時点のminaseのNNUE（王駒の位置で条件付けないA型入力、幅128、隠れ層なしの直接内積、教師約8,000万局面）に対して、将棋のNNUE学習器tataraのアーキテクチャと学習技法を移す優先順位と推論費用を試算したものである。
NNUEは差分更新可能なニューラルネットワーク評価関数を指す。
同日に開発者が隠れ層の追加を前提にアーキテクチャを見直すと決めたため、第1段階のPairwise、第2段階のうち第1層の初期値の縮小、および第3段階の幅256と隠れ層は、2026年11月4日の[NNUEに隠れ層を加えて第1層を広げ、整数化の精度を上げる設計書](../../plans/archived/nnue-architecture-revision.md)で世代反復の構成として確定した。
第2段階の一定のλ=0.75は2026年11月5日に[世代反復やり直しの設計書](../../plans/archived/nnue-generation-reset.md)で対象から外れ、残る未決の6候補は2026年11月14日に[NNUEの構成と学習方法の残りの候補](../nnue-architecture-and-training-candidates.md)へ引き継がれて本提案は決着した。
tatara、rshogi、tanuki-、およびStockfishに関する一次資料の調査は[将棋のNNUE学習器tataraのアーキテクチャと学習技法](../../research/tatara-nnue-transfer.md)と付録の[数値と出典](../../research/tatara-nnue-transfer/sources.md)にある。

## 初期候補の一覧と同日の見直し

2026年11月3日の初稿で、棋力と駒配置の偏り（[駒配置の集計](../../measurements/adhoc/piece-placement-census.md)）への見込みから並べた7候補は次の表のとおりである。

| 順 | 候補 | 出典の対局記録 | 当時のminaseでの費用見込み | 棋力の見込み | 偏りの見込み |
|---:|---|---|---|---|---|
| 1 | Pairwise（第1層出力の要素積）を直接内積へ入れる | SCReLUに+29.5 ±13.2 nElo（隠れ層つき、2,677局） | 推論側と学習器を合わせて1日から2日、推論費用は現行以下 | 正、隠れ層なしでの効果は未知 | 見込まない |
| 2 | 対局結果を教師へ混ぜる（λ<1） | 単独の記録なし、Stockfishは1から0.7を経て1 | 一定値ならコード変更なし | 不明、対局結果の記憶の危険あり | 効く可能性あり、向きは駒で割れる |
| 3 | 非線形の経路の倍率（FV_SCALE相当）をSPSA（同時摂動確率近似）で調整する | tataraに記録なし、minaseの因子分解機（FM）では−8 Eloから約+120 Elo | SPSA約8時間 | 正 | 選好を一様に弱める可能性あり |
| 4 | 第1層の初期値をfan-in則まで小さくする | +31.17 ±13.79 nElo（1,220ペア） | 定数1つ | 不明、SCReLUでは勾配消失の懸念あり | 見込まない |
| 5 | 既存の隠れ層と幅256を固定ノードで診断し対局で測る | Stockfishの第2層拡大は長時間で+2.97 Elo、将棋の幅2048は−39.99 ±16.97 Elo | コード変更はほぼなし、速度損失は−27から−54 Elo相当 | データの規模に左右される | 見込まない |
| 6 | 局面進行度でbucketを切り替える | 王の位置のbucketに+30.72 ±12.10 Elo | 3日から5日、直接内積なら推論費用はほぼ不変 | 正の可能性 | 序盤の重みを分けることで効く可能性あり |
| 7 | RangerとMSE型の損失 | 単独の比較なし、SGDで−188.75 Elo、交差エントロピー型で−56.52 Elo | 学習器だけで各1日から2日 | 不明 | 見込まない |

同日の再調査で、初稿の前提には次の7点の修正が要ると判明し、[構成の見直しの設計書](../../plans/archived/nnue-architecture-revision.md)へ反映された。

- 容量より教師の対局数が先に尽きるという読みは、幅16の隠れ層S1の検証損失、間引きの比較、および自玉の位置で条件付けるHalfKP-hm-b8の2回の敗北を根拠にしていたが、いずれも翌日に廃止された先読み教師（後続局面の探索値を幾何加重平均した教師値）での結果である。先読みを外すと最良エポックは2から17へ移るので現行教師での容量の限界を示さず、HalfKP-hm-b8の敗北も入力の細分化の結果であって幅の拡大の反証にならない。
- 累算値が`i16`の範囲に収まらないとした計算は、切り詰めの±8から導いた形式上の上限である。実際の重みの最大は実数で1.37から1.85であり（[第1層量子化の集計](../../measurements/adhoc/nnue-first-layer-quantization.md)）、値域を±220/255へ狭めれば`i16`に収まる。
- 当時のminaseのSCReLUは尺度127と`c²>>7`であったが、tataraのSCReLUは尺度255と`x²>>9`であり、量子化誤差の主因である第1層の丸めは尺度を上げると減る。
- Pairwiseの+29.5 nEloは後段の活性化と第1層の尺度の違いも含み、推論費用が現行以下という見込みは第1層の差分更新の費用を含まない。
- 速度の低下をEloへ換算した値は、単体の時間とPST時代の持ち時間感度からの目安であり、採否の根拠には使えない。
- 先読みなしの幅128の学習の実績は約30分ではなく約2時間である（[記録](../../measurements/nnue-material-linear-init/nnue-material-linear-init-training.md)）。
- 量子化を考慮した学習の対象がないという判定は、隠れ層を持つ構成では当たらない。

## tataraと当時のminaseの前提の差

| 観点 | tataraの標準 | 2026年11月3日時点のminase |
|---|---|---|
| 教師 | 公開データの約80億局面を2周（160億局面） | 訓練79,458,082局面、210,788局（[記録](../../measurements/nnue-early-best-epoch/nnue-train-subsample.md)） |
| 第1層 | 入力73,305、幅1536で約1.1億個の重み | 入力13,680、幅128、鏡映の共有で独立重み889,200個（[考察](nnue-architecture-discussion.md)） |
| 1重みあたりの局面数 | 約71局面 | 約89局面 |
| 後段 | 16と32の隠れ層をbucket別に持つ | 隠れ層なしの直接内積（[ADR](../../adr/archive/compose-the-nnue-of-a-piece-value-initialized-linear-path-and-a-direct-screlu-head.md)） |
| 活性化 | CReLUの後に前半と後半の要素積 | SCReLU（`crates/minase/src/eval/nnue/head.rs`） |
| 累算値の型 | Stockfishは`i16` | `i32`（`crates/minase/src/eval/nnue/accumulator.rs`） |
| 最適化器 | Ranger（β1=0.99、k=6、α=0.5） | AdamW（[options.rs](../../../crates/minase-trainer/src/nnue/options.rs)） |
| 教師の混合 | 公開の標準レシピは対局結果を1/3混合 | 探索値のみ（[ADR](../../adr/archive/train-the-nnue-on-search-value-teachers-without-lookahead.md)） |
| 損失 | 勝率空間の二乗誤差 | 二値交差エントロピー |

1重みあたりの局面数は近いが、minaseは1局あたり約377局面を持ち、対局数は将棋の公開教師より2桁以上少ないと見積もられる。
同じ約2,000万局面でも多数の対局から疎に採るほうが検証損失が約0.0009低かったため（[記録](../../measurements/nnue-early-best-epoch/nnue-train-subsample.md)）、容量の拡大には固定ノード対局による事前の質の診断を組み合わせる方針とした。

## 項目別のminaseへの当てはめ

### アーキテクチャと入力特徴

- **Pairwise活性化**：A型の第1層は成分`j`と`j+H/2`が鏡映の対であり、出力重みも対で共有している（[評価関数の手引き](../../guides/evaluation-nnue.md)）。`j`と`j+H/2`をそのまま掛けると積は左右鏡映で不変になる一方、掛け合わせる2本の行が独立でなくなる。`j`と`j+H/4`、およびその鏡映である`j+H/2`と`j+3H/4`を掛ければ独立な2本の行の積になり、鏡映の不変性は出力重みの共有で保てる。初稿では2本とも学習して短時間条件のSTCまでに1つへ絞る案とした（後に[損失とLayerStackの見直し](../../plans/archived/nnue-loss-and-layerstack-revision.md)で比較された）。
- **隠れ層と幅256**：幅16の隠れ層S1、位相補間つきのS2、および2端点補間のD2は、検証損失で基準を下回らなかったため対局未測定のまま残っていた（[当時のADR](../../adr/archive/keep-the-direct-screlu-head-after-the-hidden-layer-candidates-did-not-lower-validation-loss.md)）。固定ノードの対局で速度を除いた評価の質を先に診断し、速度損失を上回る利得が見えた構成だけを段階ゲートへ出す。
- **局面進行度bucket**：minaseでは自玉が最下段中央の2升に全観測の63.0%、盤上50枚以上では90%集まるため（[13,680入力の考察](nnue-input-features.md)）、王の段によるbucketは機能しない。最初に駒を取るまでの手数の中央値も52手なので（[駒配置の集計](../../measurements/adhoc/piece-placement-census.md)）、駒数bucketも序盤の偏りが出る手数帯では働きにくい。一方、A型の絶対位置の特徴によるロジスティック回帰の進行度bucketなら、線形の経路と同じ形の和を1つ増やすだけで差分更新でき、教師の隣接局面の70.6%が150手目以降にある偏り（[13,680入力の考察](nnue-input-features.md)）から序盤の重みを切り離せる可能性がある。bucketを入れる場合は、学習器側だけの変更である共通項（shared項）を同時に入れる。
- **線形の経路（PSQT）**：開発者は駒価値で初期化する線形の経路を残すと決めており（[ADR](../../adr/archive/compose-the-nnue-of-a-piece-value-initialized-linear-path-and-a-direct-screlu-head.md)）、再提案しない。
- **入力特徴の分解、threat、およびeffect**：A型は王の位置を含まないので特徴分解は意味を持たず、HalfKP-hm-b8はSTCでA型に2回大敗している（[ADR](../../adr/archive/use-p-type-input-features-for-the-nnue.md)）。利き数の表の差分更新は探索速度を0.816倍（1手で平均21.9升が変化、[測定](../../measurements/strength-stage9/strength-stage9-table-bench.md)）に下げ、中将棋でのthreatの次元は将棋の式`(駒種×2)² × 升数 × 平均利き先`に平均利き先20を当てると29駒種で約969万、12駒種にまとめても約166万に達するため、どちらも候補から外す。

### 学習と量子化

- **WDL（対局結果）の混合**：[回帰の記録](../../measurements/adhoc/nnue-placement-outcome-regression.md)では評価値と枚数の差で条件付けても配置が対局結果を予測していたが、醉象の過大評価（−45.4 cp）と龍馬の過小評価（+77.3 cp）で向きが割れており、[対局内で一定な教師成分の記憶](../../lessons/game-constant-target-memorization.md)の過学習リスクもあるため、汎化差を監視しながら測る候補とした。
- **非線形の経路の倍率（FV_SCALE）**：minaseの因子分解機（FM）では同時学習した補正の倍率をSPSAで0.597へ下げて焼き込むことで約−8 Eloから長時間条件のLTCで約+120 Eloへ改善した先例があり（[FM倍率調整の設計書](../../plans/archived/fm-scale-spsa.md)）、学習も形式変更も要らず約8時間のSPSAで試せる。
- **第1層の初期値**：当時の初期値の標準偏差0.05はfan-in則（0.00494）の約10倍であり、fan-in則では初期局面の入力和の標準偏差が約0.05となって[初期値飽和の教訓](../../lessons/nnue-first-layer-init-saturation.md)の下限0.2を下回るため、Pairwiseの導入後に飽和率と勾配を確認しながら試す順序とした。
- **損失の形とRanger**：minaseの教師の36%は探索値2,000 cp以上の決着局面であり（[記録](../../measurements/nnue-early-best-epoch/nnue-teacher-decided-positions.md)）、オフセット0の素のシグモイドの二乗誤差なら新しい係数なしに決着局面の勾配を抑えられる。Rangerと合わせて学習器だけの改修で1本ずつ測る第5段階に置いた。
- **重複除去、目盛り係数、およびチェックポイント平均**：静止探索末端への置換はA型の幅128で不採用の`H0`となって決着済みである（[記録](../../measurements/nnue-qsearch-leaf/nnue-qsearch-leaf-stc.md)、[ADR](../../adr/do-not-replace-nnue-teacher-positions-with-qsearch-leaves.md)）。対局間の重複除去、実数順伝播への`127/128`係数の挿入（当時の直接内積の基準D0の量子化誤差は平均13.61 cp、最大99.7 cp、[記録](../../measurements/nnue-hidden-layer/nnue-hidden-layer-training.md)）、およびチェックポイント平均は第6段階以降の低費用の試行とし、norm loss、リスコア、およびチェス向け係数の勝率モデル損失（WRM）は根拠がないため試さない候補とした。

## 推論の費用と速度換算

当時の深さ9の`bench`（評価6,400,021回、4.23秒、[速度の記録](../../measurements/nnue-hidden-layer/nnue-hidden-layer-bench.md)）と、PST時代の持ち時間感度（持ち時間2倍で+216 Elo、[感度の記録](../../measurements/evaluation-gen1/sensitivity-time2x.md)、換算式`216 × log2(1/r)`）から求めた目安は次のとおりである。

| 構成または探索速度比 | 根拠 | 出力部1回 | 探索時間または速度比 | Elo相当の目安 |
|---|---|---:|---|---:|
| 当時の直接内積D0（幅128） | 実測 | 17.2 ns | 基準（速度比1.00） | 0 |
| Pairwiseの直接内積 | 見積もり | 17.2 ns以下 | 短縮 | 0以上 |
| D2（2端点の補間） | 実測 | 28.4 ns | +1.7%（速度比約0.98） | 約−5（比0.98で−6.3） |
| 進行度8区分の直接内積 | 見積もり | 約17 ns | +1%程度 | 約−3 |
| 探索速度比0.95 | 換算の目安 | | 速度比0.95 | −16.0 |
| Pairwiseと幅16の隠れ層 | 見積もり | 約78 ns | 約+9%（速度比約0.90から0.92） | 約−27（比0.90で−32.8） |
| 幅256 | 見積もり | 未測定 | +14%から+18%（速度比0.85から0.88） | −39.8から−50.6 |
| S1（幅16の隠れ層） | 実測 | 136.5 ns | +18% | 約−51 |
| S2（S1と補間） | 実測 | 145.1 ns | +19% | 約−54 |
| 利き数の表（effect bucketの前提） | 実測 | 別の費用 | +23%（速度比0.816） | −63.4 |

## 試す順序（2026年11月3日初稿）

採否はすべて[段階ゲート](../../guides/sprt.md)のコミット対コミットで決め、検証損失や符号一致率だけでは見送らない。
各候補のLTCの棋譜から、[駒配置の集計](../../measurements/adhoc/piece-placement-census.md)の5配置と[結果回帰の設計書](../../plans/archived/nnue-outcome-regression.md)の距離を計算して記録する。

1. **第1段階（Pairwise）**：成分の組み方を2通りで学習し、STCまでに1つへ絞ってLTCへ進める。
2. **第2段階（学習と倍率の3件）**：一定のλ=0.75での学習、採用ネットの非線形経路の倍率のSPSA調整、および第1層の初期値のfan-in則への縮小を順に試す。
3. **第3段階（容量の診断）**：S1と幅256を学習し直し、固定ノードの対局で表の速度損失を上回る利得が見えた構成だけを段階ゲートへ出す。利得が見えなければ教師を律速と読み、[教師の間引きの設計書](../../plans/archived/sparse-teacher-recording.md)を優先する。
4. **第4段階（進行度bucket）**：第3段階の結果を見て直接内積か隠れ層つきかを選び、8区分と共通項を同時に入れる。
5. **第5段階（RangerとMSE型損失）**：学習器だけの変更として1本ずつ別に測る。
6. **第6段階以降**：対局間の重複除去、`127/128`の目盛り係数、およびチェックポイント平均を低費用の順で試す。
