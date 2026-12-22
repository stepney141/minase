# A型のNNUEの損失、勝率尺度、およびLayerStack構造の見直し

## 先に読む要約

中将棋エンジンminaseの評価関数であるNNUEは、着手ごとに差分で更新できる小さなニューラルネットである。
本書ではそのうち、王の位置を使わない入力特徴のA型と後段の計算構造LayerStackを組み直し、棋力と優勢になってから詰ますまでの寄せの速度の改善を図る。
第3世代のA型ネットであるGen3は、旧公開版minase v2.6.0が内蔵する評価ネットに対して短時間の比較対局で負け越し、外部の中将棋エンジンHaChuに対しても寄せの手数が伸びている。
先行する監査では大差対局の打ち切り条件を外して学び直しても改善せず、中間世代の重みを分解した結果、原因は学習と構造の3点に絞られた。
1つ目は、予測勝率と教師勝率の平均二乗誤差MSEと小さい教師勝率尺度K_tの組合せにより、大差局面の勾配が互角局面に比べて大きく減衰することである。
2つ目は、A型が盤上の全駒と升を入力して左右反転で重みを共有するため、第1層の前半と後半を掛ける現行の要素積が自分自身と左右反転した自身の積に退化し、全駒を総合する非線形の寄せ感度が失われたことである。
3つ目は、中将棋の初期配置92枚から終盤の25枚以下までを、駒と升の点数表PSQTと後段の重み1組だけで表す表現の競合である。

そこで、作業機のGPUと既存の最大7,500局入りの教師ファイルだけを使い、5段階の検証を順に行う。
まず予備測定のフェーズ0として、Gen3の4エポック学習と129巻教師のどちらが終盤指標の低下に効いたかを切り分けるため、4エポック近くまで学習した旧30巻の`new-25`（3.93エポック）を評価しつつ、同じ旧系列30巻教師から同じ条件で標準レシピv4の4エポック学習を行い、その結果は今後の教師再生成計画の判断材料とする。
次に選別段階であるフェーズ1から3では、作業機のディスク空き容量146 GiBに基づく一時ファイル上限（36.5 GiB）の制約下で学習を回すため、129巻のGen3教師から3巻ごとに選んだ43巻の部分集合を用い、出力をセンチポーンへ戻す整数除数mを11に固定したまま損失関数とK_tを変えるフェーズ1、左右鏡映の内側で別の列どうしを掛けるQuarterPairwiseのフェーズ2、および盤上の駒数による4区分の出力切り替えであるoutput bucketsのフェーズ3を順に検証する。
フェーズ1から3の各段階では同じ43巻で学習した前段階の生存候補（フェーズ1は43巻で再現した現行条件`C1a`）を相手に400ペアの短時間対局を行い、点推定+5.0 Elo超かつ探索速度低下2%以内の通過基準を満たさない構造変更はその場で取り消す。
選別を通った最終候補を確定するフェーズ4では、129巻の全量を用いた本学習を1本だけ行い（外付け領域の接続による一時領域の確保、または利用者の承認を得たうえでの大容量RAM計算機の1回借用のいずれかによる）、現行のGen3に対して統計的検証を行う。

完了条件は、最終候補がGen3に対して逐次確率比検定の対立仮説H1である+10 Eloで勝ち越し、過去の自己対局学習で見られた非人間的な駒配置の偏りが悪化しないことである。
v2.6.0とGen3の教師系列の差までを含めた完全な回復を保証するものではないため、採否自体はGen3への優位で判定し、480局のHaChu対局における寄せの手数とv2.6.0との達成度対局の結果は今後の教師反復計画を決めるための測定記録に残して、本書を凍結状態へ移す。

## 状態

本書は完了時点で凍結した記録であり、以後の変更を反映しない。現行の仕様はコードのコメントに、設計判断は[docs/adr/](../../adr/README.md)にある。
状態は完了（不採用）である。2026年12月7日に起案し、2026年12月10日に着手し、2026年12月10日に完了した。
まず[フェーズ0の切り分け測定](../../measurements/nnue-loss-and-layerstack-revision/nnue-loss-and-layerstack-revision-phase0-jcsa30.md)で課題が教師側ではなく学習の損失、尺度、または構造にあることを確かめたうえで、[フェーズ1の選別測定](../../measurements/nnue-loss-and-layerstack-revision/nnue-loss-and-layerstack-revision-phase1-selection.md)によりKullback-Leibler情報量とより広い教師勝率尺度`K_t`を採る43巻選別の条件`C1d_43`を選んだ。
続く`QuarterPairwise`と補間なしの駒数4区分化（output buckets）は、[フェーズ2の選別記録](../../measurements/nnue-loss-and-layerstack-revision/nnue-loss-and-layerstack-revision-phase2-selection.md)および[フェーズ3の選別記録](../../measurements/nnue-loss-and-layerstack-revision/nnue-loss-and-layerstack-revision-phase3-selection.md)のとおり、いずれも43巻選別の通過基準を満たさなかったため、それぞれの実装を差し戻した。
次に`C1d_43`の条件で[フェーズ4本学習記録](../../measurements/nnue-loss-and-layerstack-revision/nnue-loss-and-layerstack-revision-phase4-training.md)に記した全129巻の本学習で得た候補ネット`C*_full`は、[基準配置対局記録](../../measurements/nnue-loss-and-layerstack-revision/nnue-loss-and-layerstack-revision-phase4-placement-ref-stc.md)および[候補配置対局記録](../../measurements/nnue-loss-and-layerstack-revision/nnue-loss-and-layerstack-revision-phase4-placement-stc.md)に示す第1関門の駒配置距離の比較を通過した。
しかし、[フェーズ4のSTC記録](../../measurements/nnue-loss-and-layerstack-revision/nnue-loss-and-layerstack-revision-phase4-gen3-stc.md)に示す第2関門の短時間対局であるSTCの一般化逐次確率比検定（GSPRT）で改善なしを示す帰無仮説`H0`となり、後続対局を打ち切って不採用を確定した。
最後に、すべての候補コード変更について差し戻す前の単体検査、統合検査、およびCPUとGPUの数値一致検査を通したうえで基準ブランチ`master`相当の状態へ戻し、得られた不採用判断を設計判断の記録（ADR）として[損失と勝率尺度のADR](../../adr/keep-squared-win-rate-loss-and-coupled-fv-scale-for-layerstack.md)と[構造のADR](../../adr/reject-quarter-pairwise-and-uninterpolated-piece-count-buckets-in-layerstack.md)へ記した。

## 目的

本書の目的は、既存の教師データから新しい教師を生成し直すことなく、A型のNNUEの学習目的関数とLayerStackの構造を見直し、v2.6.0からGen3にかけて生じた棋力の後退と寄せの遅さの要因を取り除けるかを検証することである。

発端となった現象は、2つの調査報告と1つの比較実験に記録されている。
minaseの評価関数は、手書きの点数表、2駒関係補正項、および幅128直接内積のNNUEへと受け継いだv2.6.0までの旧30巻教師系列の後、2026年11月19日にA型を将棋NNUE学習器tatara方式のLayerStack（後段16→30→32→1とPSQT）へ載せ替え、手書きの評価関数v0から教師を作り直す世代反復で第3世代Gen3まで進めた経緯がある。
minase 3.0.0以降のv3系はこのGen3のネット（旧称のP型を2026年11月25日にA型へ改称）を搭載している。
[第3世代のネットとv2.6.0の比較監査](../../audits/gen3-network-against-v2-6-0-2026-12-06.md)では、minase 3.0.0以降のv3系が、v2.6.0に対して深さ3固定で−41 Elo、1手20,000ノード固定で−154.1 Elo、短時間の時間制御であるSTCの対局で−70.4 Eloと−143.1 Eloで負け越した。
[HaChu戦の寄せの手数監査](../../audits/mating-speed-against-hachu-2026-11-25.md)では、歩兵1枚を100センチポーン（以下cp）とする駒得差が+1,500 cpに達してから、第5水準かつ持ち時間10秒＋1手1秒加算のHaChuが投了するまでの手数の中央値が、v2.6.0の99手からv3系の131〜140手へ延びていた。
教師の打ち切り、王手の除外、および開始局面の選別を外して学び直した[打ち切りを外した教師の設計書](../../plans/archived/nnue-teacher-without-adjudication.md)は、STCで帰無仮説H0となり、HaChuに対する118の適格開始手順（先行実験で設定した120開始手順のうち、全対局でminaseが+1,500 cpに到達しHaChuの投了で勝った118手順）でも寄せの手数を短縮しなかった。

比較監査と中間世代の重みを用いた静的評価の回帰分析により、寄せの感度の低下が学習損失と構造に由来することが分かった。
比較監査が抽出した、駒得差+3,000 cp以上の非詰みの4,366局面で、横の筋差と縦の段差の絶対値の大きい方で測る相手玉とのチェビシェフ距離が3以下の自駒数の回帰係数を全体の駒得回帰係数で割った指標`near`と、実戦の棋譜で終局へ10手近づくことの回帰係数を同じく駒得回帰係数で割った指標`10ply`を比べると、次の推移が見える。
下表の`Gen2 2万ノード探索`は第3世代`Gen3`の教師を生成した第2世代ネットの探索値、`PairwiseL16L32`はtatara移行前の幅256要素積構造、`BCE`は二値交差エントロピー（binary cross-entropy）を指し、`near`の括弧内の`L`は線形の経路であるPSQT、`N`は第1層と後段からなる非線形の経路の内訳を表す。
`v2.6.0`は旧来の手書きと結果回帰から作った表である`J75`初期化で線形経路を初期化し、`45d5db54`以降はv0の駒価値のみを使う`v0`駒価値初期化へ切り替えた。
`J75`初期化は序中盤の盤面位置点を線形表側へ持たせていたため`L`の+136.5 cpが大きかったが、`v0`駒価値初期化した`45d5db54`では空間的な寄せの評価が非線形側`N`の+143.6 cpへ移り、`near`合計は+163.7 cpと保たれた。
教師勝率尺度`K_t`は、各系列の教師データから対局結果へのロジスティック回帰で求めた定数であり、旧30巻`JCSA`では全30巻から1,039.58 cp（後の`v0`やり直し時に4巻相当の初期教師から再較正して679.03 cpへ変更）、`lishogi`第1世代では初期教師4本から733.12 cpであった。
旧型2.05エポックの`old-13`と新型2.05エポックの`new-13`は、それぞれ[tatara移行後の修復監査](../../audits/tatara-p-repair-2026-11-19.md)で同じ30巻教師から約2.05エポック学習した移行前後の中間チェックポイントである。

| ネットまたは評価器 | 構造と初期化 | 損失、K_t、および教師 | near（LとN、cp） | 10ply（cp） |
|---|---|---|---|---|
| Gen2 2万ノード探索（教師相当の探索値） | `f2eb705f`、HaChu既定（E2）規則で探索 | Gen2の探索値 | +166.5 | +86.3 |
| v2.6.0（`bac8e2c9`） | 幅128直接内積、`J75`初期化 | BCE、`K_t=1039.58`、30巻（`JCSA`、最良エポック17） | +155.9（L +136.5、N +19.4） | +98.7 |
| 移行前の初期版（`45d5db54`） | 幅128直接内積、`v0`駒価値初期化 | BCE、`K_t=1039.58`、30巻（`JCSA`） | +163.7（L +20.1、N +143.6） | +97.7 |
| 移行前の要素積（`53d26bbd`） | 幅256 `PairwiseL16L32`、`q`と`q+H/4` | BCE、`K_t=1039.58`、30巻（`JCSA`） | +144.1（L +20.6、N +123.5） | +103.8 |
| 旧型2.05エポック（`a48f03aa`、`old-13`） | 幅256 `PairwiseL16L32`、`q`と`q+H/4` | MSE、`K_t=679.03`、30巻（`JCSA`、2.05エポック） | +115.2（L +12.4、N +102.8） | +83.1 |
| 新型2.05エポック（`8b853b66`、`new-13`） | 幅256 `LayerStack`、`j`と`j+H/2` | MSE、`K_t=679.03`、30巻（`JCSA`、2.05エポック） | +53.4（L +38.0、N +15.5） | +77.9 |
| Gen3整数ネット（`41502087…`） | 幅256 `LayerStack`、`j`と`j+H/2` | MSE、`K_t=733.12`、129巻（`lishogi`、4エポック） | +50.3（L +25.0、N +25.3） | +55.1 |
| Gen3実数チェックポイント（`latest.npz`） | 上と同じ学習済みの`f64`参照評価 | 上と同じ | +51.3 | +55.5 |

この表から読み取れる事実が3つある。
第1に、v2.6.0が`45d5db54`へ変わったとき（`J75`初期化から`v0`駒価値初期化への変更）に`near`の合計と`10ply`は落ちておらず、さらに`53d26bbd`で幅256と`PairwiseL16L32`に変えても`near`は+144.1 cp、`10ply`は+103.8 cpを保っていた。
第2に、同じ`PairwiseL16L32`と30巻教師のまま損失をBCEからMSEへ、K_tを1,039.58 cpから679.03 cpへ変えた`old-13`では、[tatara移行後の修復監査](../../audits/tatara-p-repair-2026-11-19.md)によれば`near`が+144.1 cpから+115.2 cpへ、1手3,000ノード対局で−68.5 Elo低下した。
続いて同じ30巻とMSEのまま構造を`j * (j + H/2)`のLayerStackへ替えた`new-13`で、非線形の`near`が+102.8 cpから+15.5 cpへ85%減少した。
第3に、Gen3の実数チェックポイントの`near`は+51.3 cpで、整数書き出し後の+50.3 cpとほぼ同じであり、8ビット整数化ではなく実数での学習の段階で寄せの感度が失われている。

表が示す3点に加えて、終盤における表現の競合も別の監査で観測されている。
[tatara移行の退行監査](../../audits/tatara-p-regression-2026-11-19.md)では、盤上の駒が2〜25枚の終盤で実数評価の時点から検証損失が+80.72 × 10⁻⁶悪化しており、76〜92枚の序盤と2〜25枚の終盤を単一の区分で学ぶ競合が確認されていた。

本書で使う主な用語は次のとおりである。

- **中将棋と先獅子**：中将棋は12×12盤で双方46枚、合計92枚の駒で指すボードゲームであり、王将、玉将、および太子（成った醉象）の王駒をすべて取られるか詰むと負けになる。
  獅子は1手に最大2回の移動や捕獲ができ、元の升へ戻る手は駒を取って戻る居喰いまたは取らずに戻るじっとと呼ばれる。
  獅子以外の駒で相手の獅子を取った直後は、条件により相手がこちらの獅子を取り返せない一時的禁止である先獅子が起き、その升を先獅子の対象升と呼ぶ。
- **規則セット`JCSA`、`lishogi`、および`E2`**：日本中将棋連盟に基づく標準規則が`JCSA`、オンライン対局サイトlishogi相当で裸玉負け（規則E3、王駒以外の全駒喪失で敗北）を含む組が`lishogi`である。
  HaChuとの比較ではHaChu既定の規則（`L1,L3,P0,P5,P6,R2,E1,E2`、各規則コードの細目は[競技規則](../../rules/chu-shogi.md)にある）を使う。
- **A型とHalfKP_vm**：A型は王駒の位置を使わず、視点側の盤上の駒状態と升の組（2視点 × 47駒状態 × 144升＝13,536個）と144升の先獅子の対象升を合わせた13,680個の基底特徴を作る入力表現であり、2026年11月25日にP型から改称した。
  王駒の位置ごとに別行を引く別系統の入力特徴は`HalfKP_vm`であり、構造は`SimpleNetwork`である。
- **LayerStackとPSQT**：第1層（Feature Transformer、以下FT、幅H）の出力から要素積を作り、3層の後段と駒ごとの位置点数表であるPiece-Square Table（以下PSQT）の和を出力する構成である。
  後段は16出力のL1、32出力のL2、および1出力のL3からなり、L1出力のうち先頭15成分は2乗活性`clamp((127/128)*y^2, 0, 1)`と線形活性`clamp(y, 0, 1)`の両方へ展開して30成分とし、残る16番目の成分を出力へ直接足すskip接続とする。
- **要素積（Pairwise multiplication）**：第1層の出力を0〜127相当へ制限した2成分を掛け合わせて次元を減らす非線形演算である。
- **QuarterPairwise**：4の倍数である第1層の幅Hを4等分した幅Q＝H÷4を単位とし、鏡映の前半では成分qとq＋Q、鏡映の後半では成分2Q＋qと3Q＋qを掛け、鏡映対を同じ後段L1重み（入力幅`L1_IN = H / 2`）に畳み込む本書の見直し案である。
- **出力区分（output buckets）**：盤上の駒数に応じてPSQTの列と後段の重みの組を切り替える区分である。
  この区分は学習前処理のメモリ分割に使う`--buckets 16`のシャッフル区分とは別の概念である。
- **静かな手とnull move**：静かな手（quiet move）は駒を取らない手であり、履歴得点が同点の手を並べる際にPSQTの変化幅である`quiet_move_psqt_delta`を参照する。
  この`quiet_move_psqt_delta`は動かす側の視点に対する半減前の`psqt[row][b]`の増分差であり、消滅する先獅子特徴は含まない。
  null moveは探索中に手番だけを渡す仮想の手であり、先獅子の対象升だけを消去する。
- **巻と標準レシピv4**：教師データ1ファイル（最大7,500局の自己対局を収めたファイル）を1巻と数える。
  標準レシピv4は、1エポック末尾の端数バッチを学習せず約4エポック（8回の検証単位`superbatch`、1 superbatchあたり約0.5エポック）を学習し、学習率を終わりまでに0.027倍へ余弦減衰させて最後の重みを書き出す標準条件である。
- **K_t**：教師の探索値（cp）を勝率へ換算する際の1ロジットあたりのセンチポーン尺度である。
  ロジットは勝率pの対数オッズである。
- **`fv_scale`のmとK_o**：推論時に整数出力（第1層出力尺度127 × 後段重み尺度64＝8,128を1.0の基準とする整数値）をセンチポーンへ戻す正の整数除数mと、学習時の実数出力1単位に対応する尺度K_o＝8,128÷mである。
- **MSE**：予測勝率σ(z)と教師勝率τの平均二乗誤差（Mean Squared Error）(σ(z) − τ)²である。
- **Bernoulli KL情報量（KL divergence）**：教師勝率τを真の確率とするベルヌーイ分布から予測勝率σ(z)へのKullback-Leibler情報量であり、二値交差エントロピーから最小値である目標エントロピーH(τ)を引いた非負の損失である。
- **STC、LTC、SPRT、LLR**：[測定の手引き](../../guides/sprt.md)が定める10秒＋0.1秒加算の短時間条件がSTC、60秒＋0.2秒加算の長時間条件がLTCである。
  また、先後2局ペアの5通りの得点度数から`H0: +0 Elo`対`H1: +10 Elo`を判定するペンタノミアル一般化逐次確率比検定（GSPRT、[ADR](../../adr/archive/set-gsprt-h1-to-10-elo.md)）をSPRTと呼び、その対数尤度比をLLRと呼ぶ。
- **Elo、nElo、探索NPS**：対局の勝率差を表すレーティング単位のElo、先後2局ペアの勝率差を分散で正規化した値のnElo、および1秒あたりの探索局面数のNPSである。
- **配置の偏りΔM**：過去の自己対局学習では奔王が自陣1〜2段に留まるなど人間の棋譜や強化学習ネットに見られない配置の偏りが生じるため、全21駒種の配置分布が人間の上位者、HaChu、および強化学習ネットの分布からどれだけ離れているかを平均総変動距離Mで測り、同一開始手順ペアのブートストラップで基準ネット対比の変化量ΔMが95%上限`+0.01`以下に収まるかを監視する（[駒配置の集計](../../measurements/adhoc/piece-placement-census.md)、[結果回帰の設計書](../../plans/archived/nnue-outcome-regression.md#配置の距離)）。

## 適用範囲

本書は次の段階を順に行う。

- **フェーズ0：コーパスと更新長の切り分け**：既存の`JCSA`規則セットの30巻教師（79,458,082訓練局面）を使い、まず既存チェックポイント`new-25`（3.93エポック、`K_t = 679.03 cp`、出力除数`m = 12`）を静的評価する。
  次に同じ30巻、`K_t = 679.03 cp`、および`m = 12`のまま現行の標準レシピv4（4エポック、余弦減衰）で1本学習する。
  これにより、`new-13`（2.05エポック、`10ply = +77.9 cp`）とGen3（4エポック、129巻`lishogi`、`10ply = +55.1 cp`）の差が更新長とコーパスのどちらから来たかを把握する。
  フェーズ0は裸玉負け規則である`lishogi`の是非や今後の教師再生成計画の判断材料を得る予備測定であり、本計画の候補選別はそのままフェーズ1へ進む。
- **フェーズ1：損失と勝率尺度K_tの分離と選別**：現行の学習器は出力除数mを`round(8128 / K_t)`としてK_tに連動させているため、LayerStack系のコマンドに限りm＝`fv_scale`＝11をK_tから独立に固定できるようにする。
  そのうえで、129巻から3巻ごとに選んだ43巻のGen3教師の上で損失（MSE対Bernoulli KL情報量）とK_t（733.12 cp対1,039.58 cp）の2×2＝4条件を学習して比較する。
- **フェーズ2：QuarterPairwiseとL1鏡映共有の実装と選別**：minase本体と学習器の両方で、A型LayerStackの要素積を自己鏡映の`j * (j + H/2)`から`QuarterPairwise`および幅H÷2のL1重みへ改め、43巻教師とフェーズ1の生存条件で学習して選別する。
- **フェーズ3：盤上の駒数による4区分の出力切り替えの実装と選別**：minase本体と学習器の両方で、LayerStackを盤上の駒数4区分（0〜25枚、26〜50枚、51〜75枚、76〜92枚）のPSQTおよび後段の組へ拡張し、43巻教師とフェーズ2の生存条件および要素積で学習して選別する。
- **フェーズ4：129巻の本学習、正式ゲート測定、および到達度診断**：選別を通った最終条件が現行条件`C1a`と異なる場合に129巻の全量で本学習`C*_full`を1本だけ実行し、Gen3に対するSTCとLTCの段階ゲート、配置の偏りΔM、HaChu第5水準に対する120開始手順の対応あり対局（計480局）の寄せの手数、およびv2.6.0に対する到達度対局を測る。
- **フェーズ5：不採用コードの整理、文書とADRの更新、および凍結**：選別で落ちた構造変更や仮のフラグを削除し、生き残った設計判断を設計判断の記録（以下ADR）、手引き、およびコメントへ移して本書を凍結する。
  完了後は本書を`docs/plans/archived/`へ移し、以後の変更を反映しない記録とする。

次の事項は本書の対象外とし、必要な場合は別の設計書として起案する。

- 新しい自己対局による教師データの生成（第4世代以降の教師生成や、v0からの世代反復のやり直し）。
- `HalfKP_vm`（`SimpleNetwork`）の構造や学習条件の変更。
- 学習後の非線形経路の倍率に対する同時摂動確率近似（SPSA）による調整、最適化器のRangerへの変更、予想残り手数に基づく進行度区分、詰み探索（`df-pn`）、およびAlphaZero型モンテカルロ木探索（MCTS）ネットによる教師値の付け直し。

## 依存関係

フェーズ0からフェーズ3までは作業機上の既存資産だけを用いて費用0米ドルで完結する。
フェーズ4で選別を通った最終候補を129巻の全量で1本だけ本学習するときは、利用可能な環境に応じて作業機への外付け一時領域の接続、または利用者の事前承認を得たうえでの大容量RAM計算機の1回借用を選ぶ。

- **`JCSA`規則セットの30巻教師**：`data/tatara-p-repair-20261119/books/book-00.mnsd`から`book-29.mnsd`（222,636局、訓練79,458,082局面）および同ディレクトリの中間チェックポイント`new-25`である。
  フェーズ0の切り分けに使う。
- **`lishogi`規則セットの129巻教師**：`data/nnue-generation-iteration/gen-3/teacher/book-0.mnsd`から`book-128.mnsd`（訓練実測313,327,139局面、検証4,904,132局面）である。
  フェーズ1〜3では作業機上のメモリ上限に収めるため3巻ごとの43巻（`book-0, 3, ..., 126`）を使い、フェーズ4の本学習1本でのみ全129巻を使う。
- **基準ネットGen3**：`data/nnue-generation-iteration/gen-3/train/nnue.bin`（`P`名称版の検査和`cbbccf6f…`）および構造記述を`A`へ改めた公開版の標準ネット（検査和`41502087…`、[評価関数の手引き](../../guides/evaluation-nnue.md)）である。
  両者は同一の重みであり、masterのエンジンには`41502087…`を渡す。
- **対照版と外部エンジン**：v2.6.0（コミット`bac8e2c9`、埋め込みネット`faa5fbe2…`）、`../hachu-debian/hachu`にあるHaChu 0.25、および静的評価診断用の固定局面集`data/audits/gen3-network-against-v2-6-0-2026-12-06/positions.json`である。

本書の結論によって置き換えまたは更新の対象となるADRは次のとおりである。

- フェーズ1でBernoulli KL情報量または分離したK_tを採用する場合は、[勝率の二乗誤差によるNNUE学習のADR](../../adr/train-the-nnue-on-search-value-teachers-with-the-squared-win-rate-difference.md)および[教師勝率尺度と出力尺度の分離のADR](../../adr/separate-the-nnue-teacher-win-rate-scale-from-the-output-scale.md)を更新する。
- フェーズ2またはフェーズ3を採用する場合は、[A型をPSQTつきのtatara LayerStackとするADR](../../adr/compose-p-as-a-tatara-layerstack-with-a-psqt-and-halfkp-vm-as-a-simple-network.md)および[LayerStack後段の16ビットSIMD自動ベクトル化のADR](../../adr/compute-the-layerstack-dense-stage-in-16-bit-lanes-through-autovectorization.md)を置き換える。
- [4エポック学習と末端までの学習率減衰のADR](../../adr/train-the-nnue-for-four-epochs-decaying-the-learning-rate-to-the-end-and-export-the-last-network.md)および[`lishogi`規則での自己対局と判定のADR](../../adr/play-self-play-and-judge-trained-networks-under-the-lishogi-rule-set.md)は維持する。

[NNUEの構成と学習方法の残りの候補](../../proposals/nnue-architecture-and-training-candidates.md)との関係は次のとおりである。
同提案の「局面の進行度に応じて、後段の重みの組を切り替える」候補は、最初の駒取りが起きる前の20〜99手目の配置の偏りを分離するために推定手数に基づく8区分を扱うのに対し、本書のフェーズ3は2〜25枚の終盤での誤差悪化を解消するために盤上の総駒数に基づく4区分を扱う。
したがって同提案の進行度区分の候補は未決のまま残し、本書からは消費しない。

公開APIおよび外部ファイル利用側への影響もあらかじめ確認しておく。
`crates/minase/src/eval/nnue/network/layer_stack.rs`の`LayerStackParameters`および`LayerStackNetwork`はライブラリの公開型である。
フェーズ2またはフェーズ3を採用すると、`LayerStackParameters`の配列寸法や構造記述文字列が変わり、既存の`.bin`ネットを読み込めなくなる互換性のない変更になるため、`crates/minase`の英語rustdocを更新し、外部利用側（`minase-gui`、`minase-chushogi-wasm`、およびHugging Face Hubの標準ネット）には新形式の標準ネットを合わせて用意する。
フェーズ2とフェーズ3の両方が不採用となった場合は、重み形式と公開APIは現行のまま変わらない。

作業中は[教訓索引](../../lessons/README.md)の次の規則に従う。

- [大きいネットの本学習の前に教師1巻でメモリと更新時間を測る](../../lessons/measure-memory-and-update-time-with-one-teacher-file-before-a-large-network-run.md)
- [不採用の候補はマージ前にrevertする](../../lessons/revert-rejected-candidates-before-merge.md)
- [複数候補の選別は親との対局と速度測定で交互に絞る](../../lessons/alternate-speed-rounds-against-parent.md)
- [隣接シードの衝突を避ける](../../lessons/derive-seed-adjacent-collision.md)
- [探索のテストは固定ネットを使う](../../lessons/search-tests-use-a-fixed-net.md)
- [整数除算の後でもテスト用ネットの後段出力が見えるようにする](../../lessons/keep-the-dense-output-of-a-test-network-visible-after-integer-division.md)
- [判断のある段で検査する](../../lessons/test-each-decision-at-the-stage-that-makes-it.md)
- [CPU負荷をかける前に実行中の測定を確かめる](../../lessons/check-running-measurements-before-cpu-load.md)

## 設計判断

| 項目 | 採る方式 | 棄却した代案と理由 |
|---|---|---|
| 実験の進め方 | フェーズ1の損失とK_t、フェーズ2のQuarterPairwise、およびフェーズ3の駒数4区分を順に検証し、改善しない構造変更は次へ進む前に取り消す | 全組合せ4×2×2＝16本を総当たりする案は学習と対局の費用が過大であり、3変更を一括投入する案は効果の切り分けができない |
| 損失関数（`loss`） | 現行の二乗誤差`MSE`に対し、目標エントロピーH(τ)を引いた`Bernoulli KL divergence`を比較する | 生の二値交差エントロピー（BCE）は目標エントロピーH(τ)が下限として残るため、検証損失が最小値から2%超悪化していないかを測る見張り条件`last <= 1.02 * min`の比率が鈍る。重み付きの独自MSEは先行実装に根拠がない |
| K_tと`fv_scale`の分離 | `fv_scale`（m＝11、K_o＝8,128÷11≒738.91 cp）を明示指定して固定し、K_tのみを733.12 cpと1,039.58 cpで比較する | `m = round(8128 / K_t)`のままK_tを1,039.58 cpに変えるとmが11から8へ変わり、量子化刻みと飽和帯の差がK_tの効果と混ざる |
| 第1層の要素積（`QuarterPairwise`） | 鏡映の各半分の中で`q`と`q + H/4`を掛け、鏡映対を幅H÷2の同じL1列へ足し合わせる | A型の鏡映共有を外す案はFTパラメータ数が倍になり厳密な左右対称性も失う。展開幅HのままL1に保持する案はL1の積和計算が倍のまま残る。A型は左右対称なため鏡映対の和を共有しても対称構造上の表現力は減らない |
| 出力区分（`output buckets`） | 盤上の総駒数`(occupied.saturating_sub(1) / 25).min(3)`による4区分（0〜25、26〜50、51〜75、76〜92枚）で`PSQT`と後段を切り替える | 8区分は3億局面では各終盤区分の標本が半減しPSQT累算器も倍になる。隣接区分の線形補間は1評価あたり後段推論が2倍になる。手数進行度区分は対局中の手数に依存し静的な局面に閉じない |
| 初期化と16ビット後段量子化 | `v0`駒価値によるPSQT初期化と8ビット後段量子化を維持する | `J75`初期化の復活は`near` +163.7 cpの`45d5db54`と+144.1 cpの`53d26bbd`で不要と示された。16ビット後段書き出しはGen3の実数評価（`near` +51.3 cp）が量子化前と一致しており原因ではない |
| 作業機上での学習分割 | フェーズ1〜3の候補選別は3巻ごとの43巻（`--buckets 1`、約12 GiB RAM、一時ファイル0 B）で行い、フェーズ4の本学習1本だけ129巻全量を使う（外付け一時領域または大容量RAM環境） | [学習の手引き](../../guides/nnue-training.md)は作業領域への一時ファイル上限を空き容量の4分の1（空き146 GiBに対し36.5 GiB）に制限しており、129巻の`--buckets 16`が要する約86 GBの一時ファイルと`--buckets 1`が要する35.55 GiB RAMの双方が作業機の制約を超えるため |
| 採用基準とベンチマーク | 採用の段階ゲートは同一の129巻`lishogi`教師の上の`Gen3`に対して判定し、`v2.6.0`とHaChu戦480局は到達度と寄せの改善を測る必須診断とする | `v2.6.0`とのLTC `H1`を必須の採用条件にすると、v0から3世代だけの2万ノード教師が持つ強さの上限のせいで、学習器や構造の+60 Elo級の改善まで捨ててしまう（教師再生成を別計画とするかは到達度測定から判断する） |

先行実装の調査として、`tatara`のコミット`87f1955`、`Stockfish`のコミット`17a6c8f1eb`および`5c4cef0b`、ならびに`やねうら王`のコミット`3b8d53fa`の構成と一致点を確かめた。
`tatara`の`layerstack`が`j * (j + H/2)`の要素積を採用できたのは、入力特徴のHalfKP系が第1層の前後半で左右鏡映の回転共有を課さなかったからであり、A型の半幅鏡映回転共有（`ft_biases[j] == ft_biases[j + H/2]`および`ft_weights[mirror(f) * H + j] == ft_weights[f * H + (j + H/2) % H]`）と組み合わせると、左右反転写像$\mu$に対して`h_{j+H/2}(p) == h_j(\mu(p))`となる自己鏡映積だけが残る点に、minase固有の食い違いがあった。
ここで`S_j = (h_j(p) + h_j(\mu(p))) / 2`を左右対称成分、`A_j = (h_j(p) - h_j(\mu(p))) / 2`を左右反対称成分とおくと、`h_j(p) \cdot h_j(\mu(p)) = S_j^2 - A_j^2`となり、同じ1本の線形射影だけで決まる自己共役積に制限される（非負制約下の要素積でも、1列内の非対称特徴の相殺に縮む）。
一方、2乗化クリップ付きReLUである`DirectScrelu`を採った`45d5db54`や、`q`と`q + H/4`を掛ける`PairwiseL16L32`を採った`53d26bbd`は異なる線形射影の組合せを持てるため、相手玉と攻め駒の位置関係を表す非線形の`near`（+123.5〜+143.6 cp）を保っていた。
[tatara技法の初期検討](../../proposals/archived/tatara-nnue-initial-order.md)もこの代数関係と別の組み方`j * (j + H/4)`に言及していたが、実測定を行わずに`j * (j + H/2)`へ移された経緯がある。
さらに`QuarterPairwise`で鏡映の前半`(q, q + H/4)`の積と後半`(2Q + q, 3Q + q)`の積を同じL1重みへ足し合わせる操作は、後段L1が左右鏡映対の間で同じ重みを共有している前提のもとで左右反転により両項がそのまま入れ替わるため、A型の左右対称な評価関数の範囲では表現力を失わずにL1の積和計算量を半分へ減らせる。

出力区分の数と共有重みについても、先行実装と教師規模を照合した。
`Stockfish`および`tatara`の`LayerStack`は、複数区分でFTを共有しつつPSQT列と後段ヘッドを区分ごとに持ち、`tatara`はさらに全区分共通の`L1SharedWeights`および`L1SharedBiases`を学習して書き出し時に各区分へ畳み込む方式を採る（[調査メモ](../../research/tatara-nnue-transfer.md)の`L1とL2、L3のshared項`節）。
一方、`Stockfish`や`tatara`は8〜32区分を使うが、教師規模が約80億局面以上であるのに対し、本書の`Gen3`教師は313,327,139局面であり、先行実装と同数の区分数では2〜25枚の終盤局面の密度が下がる。
したがって本書のフェーズ3では、[tatara移行の退行監査](../../audits/tatara-p-regression-2026-11-19.md)が実測した25枚刻みの4帯と一致する4区分を採る。

## 各論

### 損失関数と勝率尺度の定式化

教師の探索値（cp）を $`s \in \mathbb{R}`$、教師勝率尺度を $`K_t > 0`$、整数出力の除数を $`m = \mathrm{fv\_scale} = 11`$、出力尺度を $`K_o = 8128 / m \approx 738.9091\text{ cp}`$、第1層から後段とPSQT差を足した量子化前の実数出力を $`Y \in \mathbb{R}`$ とおく。
実数出力1単位が $`K_o\text{ cp}`$ に対応するため、評価値の予測値 $`\hat{s} = K_o Y`$ を教師勝率尺度 $`K_t`$ で割った値が、ネットの予測ロジット $`z = (K_o / K_t) Y`$ となる。
教師勝率を $`\tau = \sigma(s / K_t)`$ とし、シグモイド関数 $`\sigma(x) = (1 + e^{-x})^{-1}`$ を用いる。

`MSE`および`Bernoulli KL divergence`の1局面あたりの損失 $`\ell`$ と $`Y`$ に関する勾配は次の式で計算する。

```math
\ell_{\mathrm{MSE}}(z, \tau) = \bigl(\sigma(z) - \tau\bigr)^2, \qquad
\frac{\partial \ell_{\mathrm{MSE}}}{\partial Y} = \frac{2 K_o}{K_t}\bigl(\sigma(z) - \tau\bigr)\sigma(z)\bigl(1 - \sigma(z)\bigr).
```

```math
\ell_{\mathrm{KL}}(z, \tau) = \max(z, 0) - z\tau + \ln\bigl(1 + e^{-|z|}\bigr) - H(\tau), \qquad
\frac{\partial \ell_{\mathrm{KL}}}{\partial Y} = \frac{K_o}{K_t}\bigl(\sigma(z) - \tau\bigr).
```

ここで目標エントロピー $`H(\tau)`$ は $`0 < \tau < 1`$ に対して $`H(\tau) = -\tau\ln\tau - (1 - \tau)\ln(1 - \tau)`$、$`\tau \in \{0, 1\}`$ に対して $`H(\tau) = 0`$ と定義し、$`\max(z, 0) - z\tau + \ln(1 + e^{-|z|})`$ は指数関数のオーバーフローを防ぐ安定化公式である。
$`\ell_{\mathrm{KL}}(z, \tau) \ge 0`$ かつ $`\ell_{\mathrm{KL}}(z, \tau) = 0 \iff \sigma(z) = \tau`$ が成り立つため、検証集合に対する損失が更新開始後の最小値の1.02倍を超えていないかを確かめる現行の検証監視（[学習の長さと書き出すネットのADR](../../adr/train-the-nnue-for-four-epochs-decaying-the-learning-rate-to-the-end-and-export-the-last-network.md)）が原点0の尺度の上でそのまま機能する。

一方、MSEの勾配に掛かる因子 $`2\sigma(z)(1 - \sigma(z))`$ は教師値ではなくネットの予測ロジット $`z`$ で決まるため、互角の予測（同因子 `0.50`）と比べて予測値が大きく開くほど急減する。
実際、比較監査の優勢局面群における`Gen3`の平均予測値は `+7,009 cp` であり、`K_t = 733.12 cp` での予測ロジット $`z \approx +9.56`$ に応じて同因子は `1.4e-4` まで落ち、+$3,000\text{ cp}$ 予測の $`z \approx +4.09`$ では `0.0323`（約15分の1）、+$4,000\text{ cp}$ 予測の $`z \approx +5.46`$ では `0.0085`（約59分の1）へ縮小する。
ミニバッチ内の大半は互角付近から中差の局面が占めるため、勾配の2乗平均の平方根で各更新幅を割るAdamWの第二モーメント $`v_t`$ は互角付近の大きな勾配で押し上げられ、相対的に数十倍から数千倍小さくされた大差局面の更新量だけが共通の重みで押し流されやすくなる。

`minase-trainer`では、`Scale::new(teacher: f64, divisor: i32)`を、教師勝率尺度と出力の整数除数の両方を明示的に受け取る形へ改める。
`crates/minase-trainer/src/main.rs`では`Layerstack`と`Simple`が同じ`nnue::train::Args`を共有しているため、コマンドライン引数（以下CLI）である`--loss {mse|kl}`および必須の`--fv-scale <m>`は`Simple`へ混ぜず`Layerstack`固有の引数（`nnue train layerstack`、`check-equivalence layerstack`、および`bench-step`）に限定して追加する。
加えて、`layerstack/checkpoint.rs`の中断と再開記録には`loss`種別を保存し、再開時に`round(8128 / teacher_scale)`を再計算せず保存済みの`teacher_scale`と`fv_scale`から`Scale::new`を復元する。
既存の学習スクリプトや呼び出し側には明示的に`--fv-scale`を指定させ、省略時の暗黙の自動換算を置かないことで、フェーズ1の$K_t = 1,039.58\text{ cp}$でも`m = 11`（$K_o \approx 738.91\text{ cp}$）が確実に保たれるようにする。
もしフェーズ1の結果として`K_t = 1,039.58\text{ cp}`を採らない場合は、この`--fv-scale`分岐と不要な損失切替をマージ前に戻す。

### QuarterPairwiseとL1の左右鏡映共有

第1層の幅 $`H`$ は4の倍数（$`4 \le H \le 1024`$、標準は $`H = 256`$、$`Q = H / 4 = 64`$、$`\mathrm{HALF} = H / 2 = 128`$）を要求する。
フェーズ2で`QuarterPairwise`が不採用となった場合、フェーズ3以降は従来の2の倍数である`2 <= H <= 1024`およびL1入力幅`L1_IN = H`に戻る。
A型の第1層の左右鏡映共有では、重みファイル上は幅 $`H`$ のバイアス `ft_biases` の前半と後半が等しく（`ft_biases[j] == ft_biases[j + HALF]`）、特徴の重みも鏡映対で半幅回転して等しい（`ft_weights[mirror(f) * H + j] == ft_weights[f * H + (j + HALF) % H]`）。
12×12盤面には中央の筋が存在せず全13,680特徴が6,840個の鏡映対に分かれるため、学習器の配列`Parameters`はこの対称制約を冗長なく保持する形で、バイアスを長さ `HALF` の`FtBiases [H/2]`、特徴の重みを鏡映代表の6,840行とバッチの無効要素用のゼロパディング1行を合わせた`FtWeights [6841, H]`として持つ。
整数書き出し時には13,680特徴 × 幅 `H` へ展開してLEB128圧縮（Little Endian Base 128による符号付き整数の可変長圧縮形式）で保存する。

各視点 $`v \in \{\text{us}, \text{them}\}`$ の第1層出力 `row[0..H]` に対し、実数計算（$`\alpha = 127 / 128`$）と整数計算の`QuarterPairwise`および鏡映畳み込みを次のとおり定める。
ここで係数 $`\alpha = 127 / 128`$ を掛けるのは、整数計算で `clamp(0, 127)` した2値（$`1.0`$ が整数 `127` に対応）の積を128で右シフトして第1層と同じ尺度127に戻すため、$`(127 x \cdot 127 y) / 128 = ((127/128) x y) \cdot 127`$ が実数と整数の目盛りを一致させるからである。

- 実数の順伝播（`reference.rs`およびCUDA前向きカーネル）：各視点について $`0 \le q < Q`$ ごとに、前半の積 $`p_{v, q}^{(0)} = \alpha \cdot \mathrm{clamp}(a_{v, q}, 0, 1)\cdot \mathrm{clamp}(a_{v, q + Q}, 0, 1)`$ と後半の積 $`p_{v, q}^{(1)} = \alpha \cdot \mathrm{clamp}(a_{v, 2Q + q}, 0, 1)\cdot \mathrm{clamp}(a_{v, 3Q + q}, 0, 1)`$ を計算し、L1への鏡映畳み込み後の入力 $`x_{v, q} = p_{v, q}^{(0)} + p_{v, q}^{(1)} \in [0, 2\alpha]`$ を作る。
  $`Q`$ 成分の手番側 $`x_{\text{us}}`$ と相手側 $`x_{\text{them}}`$ を連結し、幅 $`2Q = H / 2 = 128`$ の入力ベクトルとしてL1へ渡す。
- 整数の順伝播（`crates/minase/src/eval/nnue/network/layer_stack.rs`）：`pair(a, b) = (a.clamp(0, 127) * b.clamp(0, 127)) >> 7`（値域 `0..=126`）を用い、`folded[q] = pair(row[q], row[q + Q]) + pair(row[2 * Q + q], row[3 * Q + q])`（値域 `0..=252`の`i16`）を計算する。
  手番側`Q`個と相手側`Q`個を連結した長さ `H / 2`（標準`128`）の`i16`配列と、`16 * (H / 2)`個の`i8`からなるL1重みの内積を`i32`で計算する。
  1積あたりの範囲は `252 * (-128) = -32,256`〜`252 * 127 = 32,004` であり`i16`にも収まり、幅の最大値`H = 1,024`（`H / 2 = 512`）でも形式検証で許すL1バイアス絶対値上限 `2^24` を加えた1行の積和の最大絶対値は `2^24 + 512 * 128 * 252 = 33,292,288` となり `i32`（`2^31 - 1`）を大きく下回る。
- 重みファイル形式の識別：`arch(...)`の記法を `AffineTransform[16<-{half}](QuarterPairwise[{half}<-{combined}])` へ改める。
  ここで `{combined} = 2 * H` は両視点の第1層出力を連結した入力幅、`{half} = H / 2` は鏡映畳み込み後のL1入力幅であり、あわせて後段ハッシュ計算関数を規定の初期種 `0xEC42_E90D ^ (width / 2)` から順畳み込み `[(16, true), (32, true), (1, false)]` とする（標準幅 `width = 256` での `fc_hash` は `0x6333_717a`）。
  これにより旧形式の`.bin`ファイルはヘッダ検査で `FormatError::Architecture`、後段検査で `FormatError::Hash` として直ちに拒否される。

### 盤上の駒数による4区分のLayerStack

盤上の総駒数 `occupied_count = position.occupied().popcount()`（中将棋の標準的な対局では2以上92以下）に対し、区分番号 `b` を次の式で定める。
学習器の前処理および教師読み込み側でも、先獅子の対象升特徴を含み得る特徴数ではなく、同じく `position.occupied().popcount()` で区分を決める。

```rust
pub(crate) const LAYER_STACK_BUCKETS: usize = 4;

pub(crate) fn piece_count_bucket(occupied_count: u32) -> usize {
    (occupied_count.saturating_sub(1) as usize / 25).min(LAYER_STACK_BUCKETS - 1)
}
```

この式は、0〜25枚を区分0、26〜50枚を区分1、51〜75枚を区分2、76枚以上（対局では76〜92枚）を区分3へ写す。
[tatara移行の退行監査](../../audits/tatara-p-regression-2026-11-19.md)が示した終盤の大幅悪化帯である2〜25枚と、序盤帯である76〜92枚の境界に正確に一致する。

学習パラメータおよび推論の配置は次のとおりとする（フェーズ2の`QuarterPairwise`が採択された場合は `L1_IN = H / 2`、不採用で戻された場合は `L1_IN = H` とする）。

- 学習器（`Parameters`）：`FtWeights [6841, H]`、`FtBiases [H/2]`、および全区分共有のL1残差表現 `L1SharedWeights [16, L1_IN]` と `L1SharedBiases [16]` を1組だけ持ち、区分別のパラメータとして `Psqt [6841, 4]`、`L1Weights [4, 16, L1_IN]`、`L1Biases [4, 16]`、`L2Weights [4, 32, 30]`、`L2Biases [4, 32]`、`L3Weights [4, 32]`、`L3Bias [4]` を持つ。
  L1だけに全区分共有の`Shared`項を置くのは、第1層の鏡映畳み込み出力を最初に受けるL1が全区分共通の局所特徴を共有し、L2およびL3が盤上の駒数帯ごとの非線形結合に専念できるようにする`tatara`標準の階層設計に倣ったものである。
  16成分のL1出力のうち先頭15成分は2乗活性と線形活性の両方へ展開して30成分の`L2`入力となり、最終の16番目の成分である`L1[15]`は出力へ直接足すskip接続になる。
  後段の構成は16→30→32→1で現行と変わらない。
  `Psqt`の全4区分はすべて`v0`駒価値を $`K_o`$ で割った同じ値で初期化する。
  `L1Weights`と`L1SharedWeights`は、64倍して丸めた整数である和の量子化値が`i8`範囲の`±127`に収まるよう各上限を`±127/128`に保ち、`L1Biases`と`L1SharedBiases`は各上限`±127/64`を保つ。
  両バイアスの和の上限は`±127/32`であり、バイアスの量子化尺度`8,128`を掛けても`32,258`となって`i32`の形式が許容する上限`2^24`に収まり、重みの整数化時は`L1Weights[b] + L1SharedWeights`を1回だけ64倍して丸める。
- 重みファイル形式：構造記述文字列の`PSQT=1`を`PSQT=4`へ、ヘッダ直後の`buckets`フィールドを`4`（`u32`）へ改める。
  第1層の検査用ハッシュ値`ft_hash`、LEB128圧縮の`ft_biases`と`ft_weights`に続いて、4個の`0_i32`である`psqt_biases`と、13,680特徴 × 4区分の`i32`配列を特徴優先`[feature][bucket]`で配置した`psqt_weights`（着手ごとの差分更新で4要素が連続アクセスになる配置）を置き、その後に区分 `b = 0..4` について `(fc_hash, Dense_b)` を順に並べる。
- エンジンの累算器と差分更新（`LayerStackAccumulator`）：`crates/minase/src/eval/search.rs`は`evaluate_accumulator(&accumulators[ply as usize], side)`を`&Position`なしで呼ぶため、`LayerStackAccumulator`に`bucket: u8`を持たせ、`refresh`と`update_after_move`が`position.occupied().popcount()`から`bucket`を更新し、`update_after_null`は`bucket`をそのまま引き継ぐ。
  あわせて`psqt`を`[[i32; 4]; 2]`（手番側と相手側の2視点 × 4区分）へ拡張し、`refresh`、`update_after_move`、および`update_after_null`は変更された特徴ごとに4区分分の`psqt`要素を加減する。
  `evaluate_accumulator`および`evaluate`は、累算器上の区分`b = acc.bucket as usize`を$O(1)$で参照し、その区分`b`の`Dense`と`psqt`差だけを計算する。
  静かな手の並べ替えに使う`quiet_move_psqt_delta`は、駒の移動と成りが盤上の駒数を変えないため、その局面の`acc.bucket`に対して移動と成りに関わる駒特徴だけの半減前かつ手番視点のPSQT増分差（消滅する先獅子特徴を除く）を返す。

### 選別手順、乱数シード、および計算資源の見積もり

作業機（Intel Core Ultra 7 265KF 20コア、RAM 30 GiB、NVIDIA GeForce RTX 3060 Ti VRAM 8 GiB、空きNVMe容量約146 GiB）の上での実行規約と見積もりは次のとおりである。

- **候補選別用の43巻学習コマンド（フェーズ1〜3）**：129巻のGen3教師から3巻ごとに選んだ`book-0, 3, ..., 126`の43巻を用い、`systemd-run --user --scope -p MemoryMax=20G -p MemorySwapMax=0`の中で`--buckets 1`（全件インメモリ約12 GiB、一時ファイル0 B）により`minase-trainer nnue train layerstack`を実行する。
  学習引数は、`--batch-size 16384`、`--superbatches 8`、読み込んだ43巻の訓練局面数から算出した0.5エポック相当の更新数`--batches-per-superbatch`（`round(訓練局面数 / 32768)`を全43巻学習で固定）、検証頻度`--validation-superbatches 1`、学習率予定`--lr-schedule cosine:8:0.027`、および探索値100%の`--lambda 1.0`を用い、重み減衰引数は標準レシピv4どおり省略して規定値である0を使う。
  訓練シードは`--seed 2026120701`で統一する。
- **129巻の本学習コマンド（フェーズ4の`C*_full` 1本のみ）**：選別を通った最終条件が現行条件`C1a`と異なる場合に限り、全129巻（訓練実測313,327,139局面）で`C*_full`を1本だけ学習する。
  `--batches-per-superbatch 9565`（現行Gen3と同じ8 superbatchで76,520更新）とし、残りの学習率予定、バッチ規模、およびシードは43巻学習と揃える。
  実行環境は、空き380 GB以上の外付け一時領域を作業機に接続できる場合は `--buckets 16 --bucket-positions 25000000 --scratch-dir <外付け領域>` を、そうでない場合は利用者の事前承認を得たうえでRAM 64 GiB以上のクラウドGPU計算機上の `--buckets 1` を選ぶ。
- **1巻の事前計測と速度基準**：学習器やカーネルを改変したフェーズ1〜3の最初の43巻学習の前に、`book-0.mnsd`の1巻だけ（`--superbatches 1 --batches-per-superbatch 150 --buckets 1`）で1バッチ更新時間と最大常駐メモリを測り、現行実装比2.0倍超の遅延またはメモリ枯渇（以下OOM）が起きた場合は設計を見直す。
  フェーズ2および3の推論速度は性能コア固定の交互5回計測`bench_compare.py --rounds 5`で比べ、候補対直前基準の探索NPS中央値比が`0.98`以上であることを合格とする。
- **対局シードの分離（すべて100万以上離す）**：各対局測定では[隣接シードの衝突の教訓](../../lessons/derive-seed-adjacent-collision.md)に従い、異なる`minase match run`のシードを互いに1,000,000以上離す。
  候補シードは、フェーズ1選別の`C1b_43`、`C1c_43`、および`C1d_43`対`C1a_43`（および必要なら決選）に`10,000,000`、`11,000,000`、`12,000,000`、`13,000,000`、`14,000,000`、フェーズ2選別の`C2_43`対`P1*`に`20,000,000`、フェーズ3選別の`C3_43`対`P2*`に`30,000,000`を使う。
  フェーズ4正式測定では、同一の開始手順と時間制御の下で基準ネット`Gen3`どうしの対局から基準側の駒配置分布Mの対照値を得て、候補`C*_full`対`Gen3`の対局で得る候補側の駒配置分布との差ΔMを求めるため、この2実行（各STC 200ペア）に共通シード`40,000,000`を使う。
  続いて、STC vs Gen3に`42,000,000`、LTC vs Gen3に`44,000,000`、HaChu 120開始手順の対応あり対局（`C*_full` 240局および`Gen3` 240局の計480局）に`46,000,000`、v2.6.0戦のSTCとLTCに`48,000,000`と`50,000,000`を使う。
- **段階ごとの選別規則とゲート通過判定**：800局にあたる400ペアのSTC対局では1標準誤差が約9〜10 Elo、95%信頼区間の半幅が約18〜19 Eloになるため、選別段階では小さな改善（真の差が+10〜+15 Elo程度）を過度に落とさず明白な悪化だけを除く目的で点推定 `+5.0 Elo` 超を通過基準とする。
  選別でも95%信頼区間を記録するが、統計的な採用判定はフェーズ4のGSPRTに委ねる。
  また、フェーズ0〜4のすべての学習について`summary.json`の`status == "candidate"`（かつ`last <= 1.02 * min`の検証通過）を満たさない場合は、その場で異常終了とみなして原因を調べる。
  - フェーズ1では、`C1a_43 = MSE/733`、`C1b_43 = MSE/1040`、`C1c_43 = KL/733`、および`C1d_43 = KL/1040`の4条件をすべて43巻で学習し、検証結果と静的評価診断の`near`および`10ply`を確認する。
    対局選別では`C1b_43`、`C1c_43`、および`C1d_43`の各々と同コーパスで再現した現行条件`C1a_43`の400ペア固定STC（`time=10000+100`、`--rules lishogi`）を指す。
    `C1a_43`に対して点推定`+5.0 Elo`超の条件が複数ある場合は上位2条件どうしで400ペアの決勝を行い（勝率が厳密に50.0%の完全同率の場合は変更点が少ない`C1b > C1c > C1d`の優先順で採る）、勝ち越した条件を`P1*`とする。
    `+5.0 Elo`超が1条件だけならその条件を`P1*`とし、いずれも`C1a_43`を点推定で`+5.0 Elo`超えなければ`P1* = C1a_43（MSE/733）`として未使用の損失とCLIの変更を戻す。
  - フェーズ2では、`QuarterPairwise`を`P1*`の条件で43巻で`C2_43`として学習し、`status == "candidate"`と`bench_compare.py --rounds 5`（NPS中央値比`>= 0.98`）を確認してから、400ペア固定STCで`C2_43`対`P1*`を指す。
    `C2_43`が点推定`+5.0 Elo`超なら`P2* = C2_43`として採用し、そうでなければフェーズ2の変更を`git revert`して`P2* = P1*`とする。
  - フェーズ3では、駒数4区分を`P2*`の条件と要素積で43巻学習（`C3_43`）し、同じく`status == "candidate"`、`bench_compare.py`、および400ペア固定STCの`C3_43`対`P2*`を行う。
    `C3_43`が点推定`+5.0 Elo`超なら`C* = C3_43`として採用し、そうでなければフェーズ3の変更を`git revert`して`C* = P2*`とする。
  - フェーズ4では、`C* != C1a_43`のときに129巻で本学習した`C*_full`を`Gen3`と比べ、`STC`が上限3,000ペアで`pending && LLR >= 0`となった場合はそのまま`LTC`へ進み、`LTC`自体が上限到達で`pending`となった場合は`--resume`で再開して`H1`または`H0`の決着を付ける。
    HaChu戦は`C*_full` 240局と`Gen3` 240局の計480局を同一120開始手順で指し、全4局が`+1,500 cp`到達かつ投了勝利となった開始手順だけを適格とし、適格手順数が30未満なら統計判定を留保する。
- **時間と外部費用の見積もり**：43巻学習は1本あたり約6〜8分、400ペアSTC選別（`time=10000+100`、`concurrent-games 16`、threads 1）は1対局列あたり約55〜60分で終わる。
  フェーズ0からフェーズ3までの総見積時間は、GPU学習が延べ約1時間（7本前後）、CPU対局測定が延べ約5〜7時間であり、外部クラウド費用は0米ドルである。
  フェーズ4の129巻本学習1本と正式ゲート（ΔM、STC、LTC、HaChu 480局、v2.6.0比較）にはさらに学習約15〜22分（クラウド借用時は約0.5〜1.0米ドル）およびCPU対局延べ約10〜20時間を要する。

## 実装フェーズ

着手前に、利用者の指示を得て`master`からブランチ`nnue-loss-and-layerstack-revision`を切り、`data/worktrees/nnue-loss-and-layerstack-revision/`にworktreeを作成する。

1. **フェーズ0：30巻教師での標準レシピv4の切り分け測定**
   現行の`master`のまま、まず既存の`data/tatara-p-repair-20261119/`にある`new-25`（3.93エポック、`K_t = 679.03 cp`、`m = 12`）を書き出して`positions.json`の`near`と`10ply`を測る。
   続けて`book-00.mnsd`〜`book-29.mnsd`の同じ30巻教師（訓練79,458,082局面）を、同じ`--rules JCSA --teacher-cp-per-logit 679.0293`および`m = 12`のまま標準レシピv4（`--buckets 1 --batches-per-superbatch 2425 --superbatches 8 --lr-schedule cosine:8:0.027`）で学習し、比較結果を`docs/measurements/nnue-loss-and-layerstack-revision/`に記録する。
   完了条件は、既存`new-25`の評価および新規30巻学習の`status == "candidate"`と回帰値が記録されていることである。

2. **フェーズ1：損失関数と勝率尺度`K_t`の分離および選別**
   `minase-trainer`の`Layerstack`系コマンド限定で`LossKind::{Mse, Kl}`および必須引数`--fv-scale <m>`を実装し、`check-equivalence layerstack`と1巻試走（`<= 2.0x`時間、OOMなし）を通す。
   この実装には`layerstack/checkpoint.rs`への保存と復元、CPU参照、CUDAカーネル、CLI、および単体検査を含める。
   続けて43巻教師で`C1a_43`〜`C1d_43`（いずれも`--fv-scale 11`、`--buckets 1`）を学習し、静的診断と`C1a_43`対400ペア固定STC選別を行って`P1*`を確定し、結果を測定記録へ残す。
   完了条件は、CPUとCUDAの一致検査および単体検査が通り、`P1*`が選別規則に従って確定していることである。

3. **フェーズ2：`QuarterPairwise`とL1鏡映共有の実装と選別**
   `minase`および`minase-trainer`の関連部位（CPU参照、CUDA前後進カーネル、量子化書き出し、`arch`および`fc_hash = 0x6333_717a`、固定テストネット`test_util::fixed_layer_stack()`）に`QuarterPairwise`を実装し、単体検査、CPUとCUDAの一致検査、および1巻試走を通す。
   要素積は`width % 4 == 0`、`q`と`q + H/4`の積、幅`H / 2`の鏡映畳み込みL1とする。
   `P1*`の条件で43巻学習`C2_43`を行い、`bench_compare.py`速度比較と`P1*`との400ペアSTC選別を実施して残すか`git revert`で戻すかを決める。
   完了条件は、選別測定が終わり、`P2*`と作業ツリーのコード（維持またはrevert済み）が一致していることである。

4. **フェーズ3：盤上の駒数4区分のLayerStackの実装と選別**
   `minase`および`minase-trainer`を`occupied().popcount()`基準の駒数4区分へ拡張し、単体検査、差分更新一致検査、CPUとCUDAの一致検査、および1巻試走を通す。
   更新対象は`LayerStackParameters`、`LayerStackNetwork`、`LayerStackAccumulator.bucket: u8`、LEB128後の4区分PSQTと4区分`Dense`、全区分共有の`L1SharedWeights`および`L1SharedBiases`、CPU参照とCUDAカーネル、`bench`、および診断ツールであり、L1入力幅はフェーズ2の結果に応じ`H/2`または`H`とする。
   `P2*`の条件で43巻学習`C3_43`を行い、`bench_compare.py`速度比較と`P2*`との400ペアSTC選別を実施して残すか`git revert`で戻すかを決め、最終条件`C*`を確定する。
   完了条件は、選別測定が終わり、`C*`と作業ツリーのコード（維持またはrevert済み）が一致していることである。

5. **フェーズ4：129巻の本学習、正式ゲート測定、および到達度診断**
   `C* != C1a_43`の場合、`C*`の条件で全129巻の本学習`C*_full`を1本だけ実行する（外付け一時領域の確保、または利用者承認のうえでの大容量RAM計算機の1回借用）。
   次に作業ブランチ先端コミットと`C*_full`ネットの組を、基準側の`master`コミットと標準`Gen3`ネット（検査和`41502087…`）と比べる。
   まず配置の距離ΔMの各200ペア対局と`STC` GSPRT（`10s + 0.1s`、`[0, 10] Elo`、`lishogi`）を[測定の手引き](../../guides/sprt.md)に従って実行する。
   配置の距離ΔMの上限`+0.01`以下を満たし、かつ`STC`が`H1`または上限到達`pending`かつ`LLR >= 0`となった場合は`LTC` GSPRTへ進む。
   `LTC` GSPRT（`60s + 0.2s`、`[0, 10] Elo`、`lishogi`）は上限到達時に`--resume`で決着させ、ここで`H1`を得た場合はHaChu第5水準に対する120開始手順の対応あり対局と`v2.6.0`（コミット`bac8e2c9`）との比較対局へ進む。
   HaChu戦は`C*_full` 240局と`Gen3` 240局の計480局を規則`L1,L3,P0,P5,P6,R2,E1,E2`および持ち時間`10s + 1s`で指し、`v2.6.0`とはSTCとLTCで比べる。
   配置の距離または`STC`もしくは`LTC`のゲートで落ちた場合は、後続の対局を打ち切ってフェーズ5へ進む。
   HaChu戦の寄せの手数は[打ち切りを外した教師の設計書](../../plans/archived/nnue-teacher-without-adjudication.md)と同じく、4局すべてで+1,500 cpに達してHaChuの投了で勝った適格開始手順（30手順以上を要求）ごとに先後2局の平均手数差を取り、10,000回の百分位ブートストラップ法で95%信頼区間を求める。
   すべての結果を`docs/measurements/nnue-loss-and-layerstack-revision/`へ記録する。
   完了条件は、本学習と段階ゲート（およびゲート通過時の診断対局）が判定まで完了し、測定記録が揃っていることである。

6. **フェーズ5：不採用コードの整理、文書とADRの更新、および凍結**
   不採用となった候補のコードとCLI分岐をすべて取り除き、採った設計判断と不採用の根拠を`docs/adr/`へ記録する。
   もし`C* == C1a_43`または`C*_full`が不採用となった場合は、コード変更を`git revert`する前に候補状態での検証完了を記録したうえで、`master`との差分からコード変更をすべて`git revert`する。
   続いて対応する手引き（[評価関数の手引き](../../guides/evaluation-nnue.md)、[学習の手引き](../../guides/nnue-training.md)、[ファイル形式の手引き](../../guides/file-formats.md)）とrustdocおよびソースコメントを更新する。
   最後に最終的なコードの状態（`master`同等のコードか採用コードか）に対する「検証」節第5項の全コマンドを通した後、本設計書を凍結して`docs/plans/archived/`へ移し、`docs/ROADMAP.md`を更新して利用者のマージ許可を待つ。

## 検証

[テストの手引き](../../guides/testing-minase-rules.md)の「判断のある段で検査する」方針に従い、各変更をその判断を下す層で直接検査する。

1. **損失関数、尺度、およびチェックポイントの単体検査（`crates/minase-trainer/src/nnue/layerstack/`）**：
   - `Scale`：非正または非有限の$K_t$と$1$未満の`divisor`を拒否すること、および$K_t = 1039.58$かつ`divisor = 11`のとき出力対教師の比率`ratio() = (8128.0 / divisor) / K_t`が`(8128.0 / 11.0) / 1039.58`を返すことを`Scale`単体で検査する。
   - `LossKind::Kl`：$\sigma(z) = \tau$で損失が数値誤差内（`|\ell_{\mathrm{KL}}| <= 1e-12`）に収まること、$|z| = 50$や$\tau \in \{0, 1\}$でも`NaN`や`inf`を出さず`\ell_{\mathrm{KL}} >= -1e-12`であること、および$s = 0$の均衡局面と$s = +3,000\text{ cp}$の大差局面で解析勾配と中心差分数値微分`(l(Y+ε) - l(Y-ε)) / (2ε)`の差が$10^{-6}$未満であることを損失計算関数単体で検査する。
   - `Checkpoint`：保存した`loss_kind`と`fv_scale`をそのまま読み込み、`round(8128 / teacher_scale)`を再計算せずに`Scale`を復元できることを保存と復元の往復検査で確かめる。
2. **CPU参照実装とGPUカーネルの数値一致（`minase-trainer`）**：
   - 照合コマンド`minase-trainer nnue check-equivalence layerstack`を`--loss kl`、`--fv-scale 11`、`QuarterPairwise`、および4区分のそれぞれを有効にして実行し、順伝播、検証損失（全区分をまたぐ合算、第3帯`51..=75`を含む駒数例として`60`枚を`synthetic_batch`へ含める）、勾配、および3ステップのAdamW＋重み制限更新が許容差`1e-6 + 1e-5 * |CPU|`の範囲で一致することを確かめる。
3. **量子化ネットの形式、鏡映対称、および差分更新の検査（`crates/minase/src/eval/nnue/network/`）**：
   - `piece_count_bucket`関数に対し、境界値`0, 1, 2, 25, 26, 50, 51, 75, 76, 92, 144`が期待どおり`0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 3`へ写ることを確かめる。
   - 最小幅`width = 4`のメモリ内パラメータで4区分ごとに異なる値を手計算した検査を用い、`L1Weights[b] + L1SharedWeights`が1回だけ64倍して丸められることを確かめる。
     同じ枠組みで、`2`や`6`のように4の倍数でない`width`、旧形式の構造記述文字列への`FormatError::Architecture`、幅256時の`0x6333_717a`と不一致の検査和への`FormatError::Hash`、異なる区分数への`FormatError::Buckets`、絶対値`2^22`である区分別PSQT値域上限の超過、ならびに左右鏡映不一致の違反が`LayerStackNetwork::new`および`decode`の段で期待する`FormatError`により拒否されることを確かめる。
   - 最大境界値（`folded[q] = 252`、L1重み`-128`）で桁あふれが起きないことを境界値単体テストで確かめる。
   - 先獅子ありとなしの双方を含む駒数4区分（2〜25枚、26〜50枚、51〜75枚、76〜92枚）それぞれの非対称局面について、`net.evaluate(&pos) == net.evaluate(&mirror_horizontal(&pos))`が成り立つことを確かめる。
   - 静かな手、1枚取り、獅子の2枚取り（26枚から25枚へ跨ぐ駒減りによる区分変化を含む）、成り、居喰い、およびnull moveの連続手列で、増分更新後の`LayerStackAccumulator`の`bucket`、全4区分の`psqt`配列、および評価値が`refresh(&pos_after)`および`evaluate(&pos_after)`と完全に一致すること、さらに`quiet_move_psqt_delta`が`psqt`両視点差の厳密な増分に一致することを確かめる。
   - 探索テスト用の固定ネット生成関数`test_util::fixed_layer_stack()`について、[整数除算の後でもテスト用ネットの後段出力が見えるようにする教訓](../../lessons/keep-the-dense-output-of-a-test-network-visible-after-integer-division.md)が定める、整数除算後も静かな着手の差と後段の非ゼロ寄与が残る不変条件を引き続き満たすことを確かめる。
4. **推論速度と単一命令複数データ（SIMD）自動ベクトル化の検査**：
   - フェーズ2とフェーズ3の前後で同一環境で性能コア固定の`bench_compare.py --rounds 5`を実行し、探索NPS中央値比が`0.98`以上であることを確かめる（[SIMD自動ベクトル化のADR](../../adr/compute-the-layerstack-dense-stage-in-16-bit-lanes-through-autovectorization.md)）。
5. **マージ前のワークスペース全体の最終検査**：
   - [テストの手引き](../../guides/testing-minase-rules.md)が定めるマージ前検査10件（`cargo fmt --all --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、`scripts/ci/run_feature_only_tests.sh`、5通りのfeature組に対する`RUSTDOCFLAGS="-D warnings" cargo doc --no-deps`および`cargo test --doc`）に加えて、CUDA GPU一致検査を含む`cargo test -p minase-trainer --all-targets`および`python3 scripts/ci/check_doc_links.py`を実行する。

## 完了条件

次のすべての条件を満たした時点で完了とし、結果に応じて状態を書き換える。

- フェーズ0の30巻切り分け測定とフェーズ1〜3の選別測定のすべてが、`docs/measurements/nnue-loss-and-layerstack-revision/`へ1測定1ファイルで記録されている。
- **分岐A（採用または一部不採用：`C* != C1a_43`、かつ`C*_full`が`Gen3`との段階ゲートを通過した場合）**：
  1. `C*_full`が検査和`41502087…`の`Gen3`に対して、配置の距離ΔMの95%信頼区間上限が`+0.01`以下であり、`STC`のGSPRTを通過（`H1`、または上限3,000ペア到達の`pending`かつ`LLR >= 0`）したうえで`LTC`のGSPRTで異常0件かつ`H1`を得ている。
  2. HaChu第5水準に対する120開始手順の対応あり対局（`C*_full` 240局および`Gen3` 240局の計480局、適格手順30以上での95%ブートストラップ信頼区間）およびコミット`bac8e2c9`の`v2.6.0`との到達度比較測定が記録されている。
  3. フェーズ1の損失および`K_t`、フェーズ2の`QuarterPairwise`、およびフェーズ3の駒数4区分からなる導入候補3件のすべてが採択された場合は**完了（採用）**、1件または2件が採択され残りが棄却された場合は**完了（一部不採用）**とする。
- **分岐B（不採用：`C* == C1a_43`、または`C*_full`が配置の距離、`STC`、または`LTC`のいずれかのゲートで落ちた場合）**：
  1. 棄却される候補状態についてコード戻し前の単体検査と一致検査の結果を記録したうえで、すべてのコード変更、CLIフラグ、および一時テストを戻し（`git diff master`にコード変更が残らない）、失敗した測定記録と原因の診断が記録されている。
  2. 状態を**完了（不採用）**とする。
- いずれの分岐でも、得られた設計判断（不採用の判断を含む）が`docs/adr/`へ移され、関連する手引きとrustdocおよびコメントが更新されている。
  あわせて、分岐後の最終状態（採用コードまたは`master`へ戻した状態）に対して前節「検証」第5項のワークスペース全体コマンドがすべて成功し、本書に完了時の凍結注記を付けて`docs/plans/archived/nnue-loss-and-layerstack-revision.md`へ移動し、同一コミットで`docs/ROADMAP.md`を更新している。

## 参考資料

- [第3世代のネットとv2.6.0のネットの強さと評価の比較監査](../../audits/gen3-network-against-v2-6-0-2026-12-06.md)
- [HaChu戦で優勢から勝ち切るまでの速さに関するv2.6.0とv3系の比較監査](../../audits/mating-speed-against-hachu-2026-11-25.md)
- [tatara方式のA型評価関数の退行監査](../../audits/tatara-p-regression-2026-11-19.md)と[棋力を回復する実験監査](../../audits/tatara-p-repair-2026-11-19.md)
- [打ち切りを外した教師の設計書](../../plans/archived/nnue-teacher-without-adjudication.md)と[第3世代の学習の記録](../../measurements/nnue-generation-iteration/nnue-generation-iteration-gen3-training.md)
- [NNUEによる評価関数と学習の目的関数の手引き](../../guides/evaluation-nnue.md)、[SPRTによる棋力測定の手引き](../../guides/sprt.md)、および[テストの手引き](../../guides/testing-minase-rules.md)
- [将棋のNNUE学習器tataraからminaseへ移せる技法の調査メモ](../../research/tatara-nnue-transfer.md)
- 現行の実装：`crates/minase/src/eval/nnue/network/mod.rs`、`crates/minase/src/eval/nnue/network/layer_stack.rs`、`crates/minase/src/eval/nnue/network/test_util.rs`、`crates/minase-trainer/src/nnue/layerstack/{model.rs,reference.rs,export.rs,trainer.rs,checkpoint.rs,commands.rs}`、および`crates/minase-trainer/kernels/layerstack/{forward.cu,backward.cu}`
- `../tatara`のコミット`87f1955`にあるtatara：複数PSQTと共有L1を持つ`LayerStack`の構造定義`crates/nnue-format/src/layerstack_weights.rs`、および`Pairwise`と共有L1の学習器`bins/nnue_train/src/trainer_layerstack.rs`
- `https://github.com/official-stockfish/Stockfish`のコミット`17a6c8f1eb0da45c2ca405321919519bf4e211ba`および`5c4cef0b`にあるStockfish：出力区分によるLayerStack切り替えを実装する`src/evaluate.cpp`および`src/nnue/network.cpp`
- `../YaneuraOu`のコミット`3b8d53fa`にあるやねうら王：標準的なNNUEの256幅後段構造を含む`source/eval/nnue/architectures/`
