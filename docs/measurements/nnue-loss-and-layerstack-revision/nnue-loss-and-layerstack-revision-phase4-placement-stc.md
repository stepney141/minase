# フェーズ4：候補C*_full対基準Gen3の駒配置距離比較（STC 200ペア）

## 目的

本書の目的は、[設計書](../../plans/archived/nnue-loss-and-layerstack-revision.md)のフェーズ4の第1関門として、損失関数をKullback-Leibler情報量へ変更し教師勝率尺度を`1,039.58 cp`へ広げた候補ネット`C*_full`が、[基準配置対局記録](nnue-loss-and-layerstack-revision-phase4-placement-ref-stc.md)の`Gen3`ネットより駒配置の偏りを悪化させていないかを判定することである。
具体的には、[フェーズ4本学習記録](nnue-loss-and-layerstack-revision-phase4-training.md)で学習した`C*_full`対基準`Gen3`の200ペアの短時間対局（以下`STC`）を、基準対局と同一の開始手順、規則、および時間制御のもとで実施し、[駒配置の集計](../adhoc/piece-placement-census.md)が定める平均総変動距離`M`の差`ΔM = M(C*_full) − M(Gen3)`の95%信頼区間上限が+0.01以下に収まるかを確かめる。

## コマンドライン

対局の進行と集計を担うハーネスには、フェーズ3の不採用に伴い実験用変更を戻した後のブランチ`nnue-loss-and-layerstack-revision`から構築した`minase`（版`3.2.0`、SHA-256 `b0048c6b1e10b9b1c0376c074cea1dc2892c6c8f4c0e0487c21dc3afcafff88f`）を用い、基準対局と完全に同じ開始手順列を得るためシードを`40,000,000`に揃えた。
終了後は`minase match report`で保存記録から勝敗と異常件数を再計算し、[配置距離算出スクリプト](../nnue-outcome-regression/nnue-outcome-regression-fit/placement_distance.py)の`compare`副コマンドに開始手順単位の対応のあるブートストラップ法（1,000回復元抽出）を実行させて出力を[付随出力ファイル](nnue-loss-and-layerstack-revision-phase4-placement-stc/compare.out)へ保存した。
実行したコマンドは次のとおりである。

```console
data/worktrees/nnue-loss-and-layerstack-revision/target/release/minase match run \
  --run-dir data/matches/nnue-loss-and-layerstack-revision-phase4-placement-stc \
  --candidate commit:02f5c682acc0b77a3f02c2b3eec64f7d876e770e \
  --candidate-option EvalFile=/mnt/synology_nas/minase/nnue/nets/f614c7a1eca4a218fc637ca429918adf1a19b825109054166d050d71e687dea9.bin \
  --baseline commit:e29e858ed23d4d4446223877a1ee2c785840f9b7 \
  --baseline-option EvalFile=/mnt/synology_nas/minase/nnue/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin \
  --rules lishogi --seed 40000000 --max-ply 4096 --concurrency 11 \
  --each time=10000+100 elo --pairs 200
data/worktrees/nnue-loss-and-layerstack-revision/target/release/minase match report \
  --run-dir data/matches/nnue-loss-and-layerstack-revision-phase4-placement-stc
python3 -I -u data/worktrees/nnue-loss-and-layerstack-revision/docs/measurements/nnue-outcome-regression/nnue-outcome-regression-fit/placement_distance.py compare \
  --data data \
  --reference nnue-loss-and-layerstack-revision-phase4-placement-ref-stc \
  --placement nnue-loss-and-layerstack-revision-phase4-placement-stc
```

## エンジン

候補側には作業ブランチのコミット`02f5c682acc0b77a3f02c2b3eec64f7d876e770e`からビルドしたエンジン（実行ファイルSHA-256 `e6662c09e4de3aeb3f8884f1b5db035ab5c515eda187d7654ae7474497400573`）と、全129ファイルの本学習で得たネット`C*_full`のファイル`f614c7a1eca4a218fc637ca429918adf1a19b825109054166d050d71e687dea9`を指定した。
基準側には`master`のコミット`e29e858ed23d4d4446223877a1ee2c785840f9b7`のエンジン（実行ファイルSHA-256 `b25e0f42618d84d74fbd4693b2475a304131f3901cc80d1ccc07ed610909c1b0`）と標準`Gen3`ネット`415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9`を指定した。
なお、`crates/minase`配下のエンジン実装コードは両コミット間で同一である。
対局規則には双方とも裸玉負けを含む規則群`lishogi`（[中将棋の競技規則](../../rules/chu-shogi.md)の`L1,L2,P0,P3,R1,E1,E3`）を適用し、1局あたりの手数上限を4,096手に揃えた。

## 環境

対局は作業機（`Intel(R) Core(TM) Ultra 7 265KF`、物理20コアおよび論理20コア、物理メモリ30.9 GiB、Linux）上で2026年12月10日に実行した。
双方のエンジンには将棋エンジン通信手順`USI`の設定として探索スレッド数`Threads = 1`および置換表`USI_Hash = 256 MB`を与え、持ち時間10秒に1手あたり0.1秒加算の時間制御のもとで同時対局数`--concurrency 11`を指定した。
測定中は同一計算機でオンライン対局ボット`minase-lishogi-bot`（`Threads = 4`、最大同時2局で最大8スレッド）が稼働していたが、各対局で同時に思考するのは手番側の1スレッドのみであるため、同時対局数11と合わせた使用スレッド数の合計は19以下に収まった。
また、対局中における同時最大常駐メモリの保守的な見積もりは10.52 GiB（11,291,529,216バイト）であり、物理メモリ33,218,797,568バイトの34.0%にとどまった。

## 結果

### 対局経過と時間切れ1件の監査

勝敗の集計では200ペアのうち198ペアが有効となり、残る2ペアのペア番号74および176は4,096手上限到達による打ち切り（`cutoffs = 2`）として除外された。
なお、打ち切りは4,096手目で生じたため、20〜159手目を対象とする配置の距離`M`の集計には後述するとおり全200ペアを含めた。
クラッシュ、不正着手、拒否着手、および応答タイムアウトはいずれも0件であり、保存記録の`active_wall_time_ns`から秒へ換算した累計稼働時間は2,489.2秒であった。

| 項目 | 値 |
|---|---|
| 有効 / 総ペア数 | 198 / 200 |
| ペンタノミアル度数 | `[34, 24, 83, 12, 45]` |
| Elo点推定と95%信頼区間 | +8.78（`[−23.50, +41.21]`） |
| エンジン異常の内訳 | 不正着手0、クラッシュ0、タイムアウト0、拒否着手0、時間切れ1 |
| 累計稼働時間 | 2,489.2秒 |

ペア単位の候補側合計得点（`0, 0.5, 1, 1.5, 2`の順）を表すペンタノミアル度数`[34, 24, 83, 12, 45]`に基づくElo点推定は+8.78であり、95%信頼区間は`[−23.50, +41.21]`となった。
一方、候補側が1件の時間切れ（基準側0件）を記録したため、[測定の手引き](../../guides/sprt.md)の異常時監査手順に従って当該局の時計と計算機ログを確認した。
時間切れはペア22の第2局（候補側が後手、ファイル保存時刻2026年12月10日15時05分51秒）の503手目に生じており、同刻のシステム記録`journalctl`では別セッションにおける外部負荷の上昇が確認された。
具体的には、15時05分41秒に`systemd-journald`がメモリ圧迫によるキャッシュ回収を記録し、続く15時05分47秒には別セッション`session-6.scope`で`pids`上限（83,292個）到達に伴う`fork`拒否が記録されている。
この影響下で候補側は残り時間482.95ミリ秒の501手目に、深さ1の探索だけで保存記録の`think_time_ns`換算で131.23ミリ秒（エンジン完了報告は129ミリ秒）を要した。
続く503手目は残り時間451.72ミリ秒で開始したものの、完了報告を返せないまま483.71ミリ秒経過して時間切れとなった。
この事象は503手目で生じたため20〜159手目の配置分布を欠損させておらず、念のためペア22を除外した199ペアで`ΔM`を再計算しても`−0.0045`（95%信頼区間`[−0.0099, −0.0002]`）と結論は変わらない。

### 配置の距離`M`と5配置の変化

`placement_distance.py compare`による全200ペアの比較結果では、候補`C*_full`の平均総変動距離が基準の0.2906から0.2858へ下がり、`ΔM = −0.0048`（95%信頼区間`[−0.0097, −0.0004]`、半幅0.0047）で区間上限が0未満かつ関門基準+0.01以下を満たした。
下表に配置の距離`M`（20〜159手）および20〜99手目の特徴的5配置の比較を示す。
特徴的5配置は、持ち主から見て自陣最下段を1段目、右端を1筋とする成っていない駒の割合である。

| 項目 | 基準（`Gen3`） | 候補（`C*_full`） | 差（候補 − 基準） |
|---|---:|---:|---:|
| 配置の距離 `M`（20〜159手） | 0.2906 | 0.2858 | −0.0048 |
| 奔王が1〜2段（20〜99手） | 13.2% | 16.4% | +3.2ポイント |
| 龍馬が1〜2段（20〜99手） | 8.9% | 7.6% | −1.3ポイント |
| 醉象が3〜5筋（20〜99手） | 0.8% | 0.8% | 0.0ポイント |
| 金将が3段以上（20〜99手） | 2.0% | 1.3% | −0.7ポイント |
| 麒麟が右端2筋（20〜99手） | 0.0% | 0.2% | +0.2ポイント |

全21駒種ごとの総変動距離を見ると、麒麟が0.502から0.431へ−0.071、飛車が0.299から0.268へ−0.031、獅子が0.489から0.461へ−0.027、角行が0.294から0.274へ−0.020と多くの主要駒種で[駒配置の集計](../adhoc/piece-placement-census.md)の対照分布への接近が見られた一方、仲人は0.137から0.167へ+0.030、龍王は0.226から0.252へ+0.025だけ増加した。
全体として、[フェーズ4本学習記録](nnue-loss-and-layerstack-revision-phase4-training.md)で適用したKullback-Leibler情報量と広い教師勝率尺度への変更は駒配置の偏りを悪化させず、統計的にわずかながら偏りを減らす向きに働いた。

## 結論

候補ネット`C*_full`は`Gen3`に対して配置の距離差`ΔM = −0.0048`（95%信頼区間`[−0.0097, −0.0004]`）となり、関門条件である信頼区間上限+0.01以下を通過して「偏りが減った」と判定された。
続く第2関門では、別セッションの一時的負荷の影響を避ける余裕を持たせて同時対局数を10に落とし、対`Gen3`の短時間対局`STC`による一般化逐次確率比検定（最大3,000ペア）へ進む。
