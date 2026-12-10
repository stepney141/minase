# フェーズ4：候補C*_full対基準Gen3の短時間対局による逐次検定（GSPRT）

## 目的

本書の目的は、[設計書](../../plans/archived/nnue-loss-and-layerstack-revision.md)のフェーズ4の第2関門として、損失関数をKullback-Leibler情報量（以下`KL`情報量）へ変更し教師勝率尺度`K_t`を1,039.58 cpへ広げた候補ネット`C*_full`を現行の標準ネット`Gen3`と比べ、長時間対局へ進めるかを判定することである。
ここで`cp`は歩兵1枚の100分の1を表すセンチポーンである。
判定には、同じ開始手順で先後を入れ替えた2局を1ペアとして対数尤度比（以下`LLR`）を更新する一般化逐次確率比検定を実施する。
以下ではこの検定方式を`GSPRT`と呼び、短時間対局（以下`STC`）の持ち時間で実施する。
[第1関門の候補配置対局記録](nnue-loss-and-layerstack-revision-phase4-placement-stc.md)では駒配置分布の距離差`ΔM = −0.0048`で関門を通過したため、本測定で対立仮説`H1`または上限到達かつ`LLR >= 0`を得た場合に長時間対局へ進み、帰無仮説`H0`となった場合は後続対局を打ち切ってフェーズ5へ移る。

## コマンドライン

対局の進行と集計を担うコマンド実行ファイルには、`nnue-loss-and-layerstack-revision`ブランチのコミット`4a3bd433c7fed4db9ebc4b3beba7094ced927d99`からビルドした`minase`（版`3.2.0`、SHA-256 `b0048c6b1e10b9b1c0376c074cea1dc2892c6c8f4c0e0487c21dc3afcafff88f`）を用いた。
乱数シードは[基準配置対局記録](nnue-loss-and-layerstack-revision-phase4-placement-ref-stc.md)の`40,000,000`と開始手順が重ならないよう`42,000,000`を指定し、最大手数を4,096手とした。
GSPRTのパラメータは帰無仮説`H0`を0 Elo、対立仮説`H1`を棋力差の尺度である+10 Eloに設定し、第一種および第二種過誤率を各0.05、上限を3,000ペアとした。
なお、`minase match report`は固定ペア数の`elo`形式専用の較正報告であるため、本測定では`minase match run`の標準出力と保存ファイル群を直接集計した。

あわせて、不採用時にコードを戻す前の検証記録を残すため、同一候補コミットでワークスペース全体のテスト、ならびに並列GPU（Graphics Processing Unit）計算基盤`CUDA`の単体検査および数値一致検査も実行した。
実行したコマンドは次のとおりである。

```console
# フェーズ4第2関門 STC GSPRT
data/worktrees/nnue-loss-and-layerstack-revision/target/release/minase match run \
  --run-dir data/matches/nnue-loss-and-layerstack-revision-phase4-gen3-stc \
  --candidate commit:4a3bd433c7fed4db9ebc4b3beba7094ced927d99 \
  --candidate-option EvalFile=/mnt/synology_nas/minase/nnue/nets/f614c7a1eca4a218fc637ca429918adf1a19b825109054166d050d71e687dea9.bin \
  --baseline commit:e29e858ed23d4d4446223877a1ee2c785840f9b7 \
  --baseline-option EvalFile=/mnt/synology_nas/minase/nnue/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin \
  --rules lishogi --seed 42000000 --max-ply 4096 --concurrency 10 \
  --each time=10000+100 gsprt --elo0 0 --elo1 10 --max-pairs 3000

# コード戻し前の候補状態における検証
cargo nextest run --manifest-path data/worktrees/nnue-loss-and-layerstack-revision/Cargo.toml --workspace
cargo test --manifest-path data/worktrees/nnue-loss-and-layerstack-revision/Cargo.toml -p minase-trainer -- --ignored gpu_ --test-threads=1
data/worktrees/nnue-loss-and-layerstack-revision/target/release/minase-trainer nnue check-equivalence layerstack \
  --batch 4096 --seed 71 --teacher-cp-per-logit 1039.58 --fv-scale 11 --loss kl --lambda 1.0
data/worktrees/nnue-loss-and-layerstack-revision/target/release/minase-trainer nnue check-equivalence layerstack \
  --batch 4096 --seed 71 --teacher-cp-per-logit 1039.58 --fv-scale 11 --loss mse --lambda 1.0
```

## エンジン

本測定では、比較対象の探索条件を揃えて評価関数ネットのみを差し替えた対局構成を用いた。
候補側には作業ブランチのコミット`4a3bd433c7fed4db9ebc4b3beba7094ced927d99`からビルドした実行ファイルSHA-256 `35e90f10a8536965e787762f6941e538043be802e87d4bc6c16e8f7c6e94d253`のエンジンを指定し、評価関数には[フェーズ4本学習記録](nnue-loss-and-layerstack-revision-phase4-training.md)で得た候補ネット`C*_full`（ファイルSHA-256 `f614c7a1eca4a218fc637ca429918adf1a19b825109054166d050d71e687dea9`）を用いた。
基準側には`master`のコミット`e29e858ed23d4d4446223877a1ee2c785840f9b7`からビルドした実行ファイルSHA-256 `b25e0f42618d84d74fbd4693b2475a304131f3901cc80d1ccc07ed610909c1b0`のエンジンを指定し、評価関数には標準ネット`Gen3`（ファイルSHA-256 `415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9`）を用いた。
なお、`crates/minase`配下のエンジン探索および推論コードは両コミット間で同一であるため、対局結果の差は評価関数ネットの違いのみに起因する。
対局規則には双方とも裸玉負けを含む規則群`lishogi`（[中将棋の競技規則](../../rules/chu-shogi.md)の`L1,L2,P0,P3,R1,E1,E3`）を適用した。

## 環境

対局は作業機（Intel Core Ultra 7 265KF、物理20コアおよび論理20コア、物理メモリ30.9 GiB、Linux）上で2026年12月10日に実行した。
双方のエンジンには将棋エンジン通信手順`USI`の共通設定として探索スレッド数`Threads = 1`および置換表`USI_Hash = 256 MB`を与え、持ち時間10秒に1手あたり0.1秒を加算する時間制御のもとで同時対局数を10とした。
測定中は同一計算機でオンライン対局ボット`minase-lishogi-bot`（`Threads = 4`、最大同時2局）が稼働していたため、[候補配置対局記録](nnue-loss-and-layerstack-revision-phase4-placement-stc.md)の同時対局数11から1下げて10とし、外部の計算負荷が増しても物理20コアに対して2コア以上の余裕を保つ構成にした。
記録された1プロセスあたりの最大常駐メモリは候補側515,854,336バイト、基準側516,943,872バイトであり、それぞれ約492.0 MiBおよび約493.0 MiBにとどまり、作業機の物理メモリ30.9 GiB（33,218,797,568バイト）に対して十分な余裕を保った。

## 結果

### 短時間対局（STC）GSPRTの結果

対局は計1,325ペアを数えた時点で対数尤度比`LLR = −2.9690586981`に達し、帰無仮説`H0`（+10 Eloの改善があるとは言えない）で停止した。
表と結論ではこの値を小数第4位に丸めて`−2.9691`と記す。
1,325ペアのうち4,096手の上限打ち切りとなった9ペア（ペア番号112、369、781、857、921、951、1075、1087、および1260）が除外され、統計に算入された有効ペア数は1,316ペアである。
なお、`H0`決定の時点で並行実行中だった2ペア（ペア番号1326および1329）も記録ファイルとして保存されたが、GSPRTの最終統計には含まれていない。
不正着手、クラッシュ、応答タイムアウト、着手受理の拒否、および時間切れはいずれも0件であり、同時対局数を10へ下げたことで時間管理の安定性が確かめられた。
下表のペンタノミアル度数は、有効1,316ペアについて候補側のペア合計得点0、0.5、1、1.5、2点ごとの出現数を順に並べたものである。

| 項目 | 値 |
|---|---|
| 判定と最終`LLR` | `H0`（`LLR = −2.9691`） |
| 停止時総ペア / 有効ペア / 打ち切り除外 | 1,325 / 1,316 / 9 |
| ペンタノミアル度数 | `[245, 95, 656, 98, 222]` |
| エンジン異常・時間切れ | すべて0件 |
| 累計稼働時間（実対局時間） | 17,238.99秒（全経過17,243.95秒） |

表中`17,238.99秒`は記録上の`active_wall_time_ns`を秒へ換算した実対局時間であり、全経過17,243.95秒との差約5.0秒はエンジン準備および終了処理の時間である。
ペンタノミアル度数`[245, 95, 656, 98, 222]`の総得点は1,294.5点で正規化勝率は49.18%となり、参考値の点推定は95%信頼区間`[−17.44, +6.07]`のもとで−5.68 Eloにあたる。
記録された全着手の平均探索深さは候補側が全637,844手で深さ17.11、基準側が全637,853手で深さ16.73であり、候補側の探索深さは基準側を上回った。

### 原因の診断

教師データ43巻分の選別対局（[フェーズ1選別記録](nnue-loss-and-layerstack-revision-phase1-selection.md)）では、候補設定`C1d_43`が基準条件`C1a_43`を+27.05 Elo上回った。
しかし全129巻の教師データを用いた本学習`C*_full`では、`Gen3`に対して`H0`へ転じた。
この反転の主因は、学習更新回数の増加に伴う評価ネットワーク後段の8ビット量子化誤差の拡大と、400ペア固定対局での選別に伴う標本誤差の組合せにある。

[フェーズ4本学習記録](nnue-loss-and-layerstack-revision-phase4-training.md)のとおり、`C*_full`は量子化前の実数評価において`Gen3`と比べて相手玉近傍の攻め駒寄与`near`を+50.32 cpから+68.97 cpへ、終局接近の寄与`10ply`を+55.08 cpから+62.46 cpへ伸ばした。
一方で、更新回数が43巻の25,496回から3倍の76,520回へ増えた結果、第1全結合層の線形活性化飽和率は43巻版`C1d_43`の62.28%（`Gen3`は66.62%）から74.02%へ上昇した。
この飽和率の上昇により、8ビット整数モデルの量子化誤差の平均絶対誤差（以下`MAE`）は43巻版の9.16 cp（符号付き平均+1.44 cp）から15.68 cpへ悪化した。
`C*_full`の符号付き平均は−14.06 cp、`Gen3`の`MAE`は13.18 cpであり、互角付近の長い中盤戦での評価精度低下が優勢局面の改善分を相殺したと考えられる。
加えて、43巻選別の+27.05 Eloは95%信頼区間`[+5.60, +48.70]`（標準誤差約11.0 Elo）の標本上で得た値であり、選別時点から真の差が過大に見積もられていた点も重なった。

### コード戻し前の検証記録

不採用決定に基づきコードを戻す前に、候補コミット`4a3bd433c7fed4db9ebc4b3beba7094ced927d99`の学習器コードに対する単体検査、統合検査、および数値一致検査を実行した。
ワークスペース全体の`cargo nextest run --workspace`は終了コード0で通過し、`minase-trainer`の並列GPU検査（`gpu_`フィルタ対象）はライブラリ23件および統合3件の計26件すべてが成功した。
さらにCPUとCUDAの数値一致検査`check-equivalence layerstack`では全24,691,785要素に対する最大絶対誤差が`KL`損失で`2.58e-8`、平均二乗誤差（以下`MSE`）損失で`4.66e-9`となり、いずれも許容差`1e-6 + 1e-5 × |CPU|`（`|CPU|`はCPU参照値の絶対値）を満たした。
以上により、候補コミット上の実装およびGPU演算に異常がないことを確認したうえで、コード差し戻しへ進める状態とした。

## 結論

候補ネット`C*_full`は対`Gen3`の`STC` GSPRTで`H0`（`LLR = −2.9691`）となって関門を通過できなかった。
そのため、設計書の規則に従い後続の長時間対局、他エンジン`HaChu`との対局、および旧版`v2.6.0`との比較対局を打ち切り、フェーズ5の分岐Bにあたる不採用経路へ進む。
