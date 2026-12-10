# フェーズ4：標準Gen3ネットの駒配置基準対局（STC 200ペア）

## 目的

本書の目的は、[設計書](../../plans/archived/nnue-loss-and-layerstack-revision.md)のフェーズ4として、[フェーズ4本学習記録](nnue-loss-and-layerstack-revision-phase4-training.md)で学習した候補ネット`C*_full`の駒配置分布が基準群から偏っていないかを測る配置の距離ΔMの対照値を得るため、`master`のエンジンに標準ネット`Gen3`を組み込んだ同一構成どうしで200ペアの短時間対局（以下`STC`）を実行することである。
同一エンジンと同一ネットによる対局から[駒配置の集計](../adhoc/piece-placement-census.md)の定義に従い20〜159手目の配置分布を保存しておけば、同じ開始手順および時間制御のもとで行う候補`C*_full`対`Gen3`の対局と対をなす復元抽出ができ、平均総変動距離`M`の差であるΔMの95%信頼区間を評価できる。

## コマンドライン

対局の進行と集計を担うハーネスには、フェーズ3の実験用変更を戻した後のブランチ`nnue-loss-and-layerstack-revision`から構築した`minase`（版`3.2.0`、SHA-256 `b0048c6b1e10b9b1c0376c074cea1dc2892c6c8f4c0e0487c21dc3afcafff88f`）を使った。
乱数シードは開始手順の重複と隣接シードの衝突を避けるため、フェーズ3選別対局の`30,000,000`から10,000,000離した`40,000,000`とした。
終了後は`minase match report`で保存記録から統計を再計算し、[配置距離算出スクリプト](../nnue-outcome-regression/nnue-outcome-regression-fit/placement_distance.py)の`single`副コマンドで、対局記録の候補側スロットに置いた基準構成の平均総変動距離`M`と特徴的5配置の割合を集計した。
実行したコマンドは次のとおりである。

```console
data/worktrees/nnue-loss-and-layerstack-revision/target/release/minase match run \
  --run-dir data/matches/nnue-loss-and-layerstack-revision-phase4-placement-ref-stc \
  --candidate commit:e29e858ed23d4d4446223877a1ee2c785840f9b7 \
  --candidate-option EvalFile=/mnt/synology_nas/minase/nnue/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin \
  --baseline commit:e29e858ed23d4d4446223877a1ee2c785840f9b7 \
  --baseline-option EvalFile=/mnt/synology_nas/minase/nnue/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin \
  --rules lishogi --seed 40000000 --max-ply 4096 --concurrency 11 \
  --each time=10000+100 elo --pairs 200
data/worktrees/nnue-loss-and-layerstack-revision/target/release/minase match report \
  --run-dir data/matches/nnue-loss-and-layerstack-revision-phase4-placement-ref-stc
python3 -I -u data/worktrees/nnue-loss-and-layerstack-revision/docs/measurements/nnue-outcome-regression/nnue-outcome-regression-fit/placement_distance.py single \
  --data data --run nnue-loss-and-layerstack-revision-phase4-placement-ref-stc
```

## エンジン

候補側と基準側の双方に、`master`のコミット`e29e858ed23d4d4446223877a1ee2c785840f9b7`からビルドした同一のエンジン（実行ファイルSHA-256 `b25e0f42618d84d74fbd4693b2475a304131f3901cc80d1ccc07ed610909c1b0`）および標準`Gen3`ネット`415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9`を指定した。
対局規則には双方とも裸玉負けを含む規則群`lishogi`（[中将棋の競技規則](../../rules/chu-shogi.md)の`L1,L2,P0,P3,R1,E1,E3`）を適用し、1局あたりの手数上限を4,096手に揃えた。

## 環境

対局は作業機（`Intel(R) Core(TM) Ultra 7 265KF`、物理20コアおよび論理20コア、物理メモリ30.9 GiB、Linux）上で2026年12月10日に実行した。
双方のエンジンには将棋エンジン通信手順`USI`の設定項目として探索スレッド数`Threads = 1`および置換表`USI_Hash = 256 MB`を与え、持ち時間10秒に1手あたり0.1秒加算の時間制御のもとで同時対局数`--concurrency 11`を指定した。
測定中は同一計算機で`minase-lishogi-bot`（`Threads = 4`、最大同時2局で最大8スレッド）が常駐していたが、各対局で同時に思考するのは手番側の1スレッドのみであるため、同時対局数11と合わせて使用スレッド数を19以下に抑え、物理コア20個に対して空き1コア以上を保った。
対局中における同時最大常駐メモリの保守的な見積もりは、物理メモリ33,218,797,568バイトの34.1%にあたる10.54 GiB（11,317,391,360バイト）であった。

## 結果

勝敗の集計では200ペアのうち199ペアが有効となり、残る1ペアは4,096手上限による打ち切り（`cutoffs = 1`）として除外された。
なお、打ち切りは4,096手目で生じたため、20〜159手目を対象とする配置の距離の集計には全200ペアを含めた。
クラッシュ、不正着手、拒否着手、時間切れ、および応答タイムアウトはいずれも0件であり、保存記録の`active_wall_time_ns`から秒へ換算した累計稼働時間は2,482.1秒であった。

| 項目 | 値 |
|---|---|
| 有効 / 総ペア数 | 199 / 200 |
| ペンタノミアル度数 | `[37, 29, 81, 27, 25]` |
| Elo点推定と95%信頼区間 | −22.73（`[−52.76, +6.97]`） |
| エンジン異常・時間切れ | すべて0件 |
| 累計稼働時間 | 2,482.1秒 |
| 配置の距離 `M`（全200ペア、候補側スロット） | 0.2906 |

ペア単位の候補側合計得点（`0, 0.5, 1, 1.5, 2`の順）を表すペンタノミアル度数`[37, 29, 81, 27, 25]`に基づくElo点推定は−22.73であったものの、95%信頼区間`[−52.76, +6.97]`に0を含み、同一構成どうしの対局として統計的な偏りは見られなかった。
[駒配置の集計](../adhoc/piece-placement-census.md)の手順に従い、全200ペアの候補側スロットから算出した20〜159手目の平均総変動距離は`M = 0.2906`となった。
あわせて、過去の自己対局学習で偏りが観測された20〜99手目の特徴的5配置（持ち主から見て自陣最下段を1段目、右端を1筋とする成っていない駒の割合）を集計すると、奔王が1〜2段に13.2%、龍馬が1〜2段に8.9%、醉象が3〜5筋に0.8%、金将が3段以上に2.0%、麒麟が右端2筋に0.0%であった。

## 結論

規則`lishogi`のもとでの`master`エンジンと標準`Gen3`ネットの組合せにおける配置の距離の基準値は`M = 0.2906`と定まり、異常0件で対照データが揃ったため、同一シード`40,000,000`および同一時間制御を用いる候補`C*_full`対`Gen3`の200ペア対局との比較に進められる。
