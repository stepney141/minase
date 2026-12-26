# run-01 の振り返り

開始コミットは `f76e0499bb029eedcb69e7ad5e47cd698e7a22a7` で、ループのブランチ `loop/run-01` の最終コミットも `f76e0499bb029eedcb69e7ad5e47cd698e7a22a7` だった。
採用された改良案は0件で、中断した実行を閉じるサブコマンド `finish` により終了した。

手元の計算機（作業機）の使用時間は、上限24.0時間のうち0.00時間だった。
AIエージェントの起動（セッション）は0件で失敗も0件であり、費用は上限30.0米ドルのうち0.00米ドルを使った。
Colabでは計算単位（compute unit、以下CU）を0.00 CU使い、未精算の予約は0.00 CUだった。
vast.aiでは0.51米ドルを使い、未精算の予約は0.00米ドルだった。

## 終了時の確認

終了時の処理として、新規の改良案と学習分岐の投入を止めた。
時間単位で借りるGPUつきの計算機（借用機）について、Colabの割当解除とvast.aiの機械の削除、およびそれぞれの予約の精算を確認した。
ブランチ `loop/run-01` のコミット列が台帳の採用記録と一致することを確認した。
終了時の確認対局である長時間条件の通し対局 `audit-overall-ltc`、ならびに外部の中将棋エンジンHaChuと開始コミットおよび最終コミットを対局させる `audit-hachu-start` と `audit-hachu-head` は、いずれも `finish` による終了のため省略した。

## 改良案

| 種別と番号 | 観点 | 主張 | 基準 | コミット | 状態 | 判定 | 理由 | 作業機の秒数 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |

## 学習分岐

| 番号 | 観点 | 主張 | 設定 | 貸し手 | GPU | 判定 | 理由 | 予備測定 | 順位測定 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| control-1 | なし | なし | lr=0.04、lr_schedule=constant、batch_size=1024、micro_batch_size=256、sample_multiplier=1、momentum=0.9、weight_decay=0.0001、weight_decay_targets=all、clip_grad_norm=10、value_lambda=0.333、precision=bf16、checkpoint_steps=50、replay_buffer_games=1500000、simulations=32、target_positions=1000000、chunks=20、threads_per_gpu=4、games_per_thread=128、start_position=initial、nn_cp_per_logit=1072.653 | vast | RTX 5060 Ti | held | training interrupted | なし | なし |

## 観点ごとの判定

| 観点 | 判定 | 件数 |
| --- | --- | --- |
| なし | held | 1 |

## 種別ごとの作業機の使用時間

| 種別 | 時間 |
| --- | --- |
| strength | 0.00 |
| speed | 0.00 |
| cleanup | 0.00 |
| training | 0.00 |

## 観点が該当なしだった採用項目

| 種別と番号 | 主張 |
| --- | --- |

## 暫定値と実行記録

| 項目 | 対象 | 設定値 | 観測値 |
| --- | --- | --- | --- |
| max_resource_ratio | strength | 1.25 | 記録なし |
| max_resource_ratio | speed | 1.25 | 記録なし |
| max_parent_nps_width | speed | 0.01 | 記録なし |
| min_cumulative_nps_gain | speed | 0.035 | 記録なし |
| min_remaining_gate_hours | speed | 38 | 記録なし |
| max_parent_nps_width | cleanup | 0.01 | 記録なし |
| min_baseline_nps_ratio | cleanup | 0.99 | 記録なし |
| max_kept_commits | cleanup | 5 | 0 |
| estimated_branch_hours | training | 3 | 2.1704 |
| workstation_budget_hours | 全体 | 24 | 0 |
| session_max_time_seconds | 全体 | 1800 | 記録なし |
| session_max_cost_usd | 全体 | 10 | 記録なし |
| kind_limits | strength | 0 | 0 |
| kind_limits | speed | 0 | 0 |
| kind_limits | cleanup | 0 | 0 |
| kind_limits | training | 24 | 0 |

## 棄却と保留および失敗の理由

| 判定 | 理由 | 件数 |
| --- | --- | --- |
| held | training interrupted | 1 |

## 種別に収まらない着想

| 種別 | セッション | 着想 |
| --- | --- | --- |
