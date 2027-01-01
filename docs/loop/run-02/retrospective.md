# run-02 の振り返り

開始コミットは `207bb71cc6e6330138de7369fcaa5eb3f5794d11` で、ループのブランチ `loop/run-02` の最終コミットも `207bb71cc6e6330138de7369fcaa5eb3f5794d11` だった。
今回はネットワークの学習設定だけを変えて比較する学習系列の種別だけを実行したため、コードを変える改良案の採用は0件であり、通常の終了となった。

手元の計算機（作業機）の使用時間は、上限34.0時間のうち25.32時間だった。
AIエージェントの起動（セッション）は6件でそのうち2件が失敗し、費用は上限30.0米ドルのうち15.47米ドルだった。
時間単位で借りるGPUつきの計算機（借用機）のうち、Google Colab（以下、Colab）では計算単位（compute unit、以下、CU）を0.00 CU使い、未精算の予約も0.00 CUだった。
もう一方の借用機サービスであるvast.aiでは24.50米ドルを使い、未精算の予約は0.00米ドルだった。

## 終了時の確認

終了時の処理として、新規の改良案と学習分岐の投入を止めた。
借用機について、Colabの割当解除とvast.aiの機械の削除、およびそれぞれの予約の精算を確認した。
ブランチ `loop/run-02` のコミット列が台帳の採用記録と一致することを確認した。
終了時の確認対局である長時間条件の通し対局 `audit-overall-ltc` は採用件数が2件未満のため省略し、開始コミットおよび最終コミットを外部の中将棋エンジンHaChuと対局させる `audit-hachu-start` と `audit-hachu-head` は採用件数が0件のため省略した。

## 改良案

| 種別と番号 | 観点 | 主張 | 基準 | コミット | 状態 | 判定 | 理由 | 作業機の秒数 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |

## 学習分岐

| 番号 | 観点 | 主張 | 設定 | 貸し手 | GPU | 判定 | 理由 | 予備測定 | 順位測定 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| control-1 | なし | なし | lr=0.04、lr_schedule=constant、batch_size=1024、micro_batch_size=256、sample_multiplier=1、momentum=0.9、weight_decay=0.0001、weight_decay_targets=all、clip_grad_norm=10、value_lambda=0.333、precision=bf16、checkpoint_steps=50、replay_buffer_games=1500000、simulations=32、target_positions=1000000、chunks=20、threads_per_gpu=4、games_per_thread=128、start_position=initial、nn_cp_per_logit=1072.653 | vast | RTX 5080 | screened | なし | 得点率 11.0% | 得点率 17.3% |
| control-2 | なし | なし | lr=0.04、lr_schedule=constant、batch_size=1024、micro_batch_size=256、sample_multiplier=1、momentum=0.9、weight_decay=0.0001、weight_decay_targets=all、clip_grad_norm=10、value_lambda=0.333、precision=bf16、checkpoint_steps=50、replay_buffer_games=1500000、simulations=32、target_positions=1000000、chunks=20、threads_per_gpu=4、games_per_thread=128、start_position=initial、nn_cp_per_logit=1072.653 | vast | RTX 5070 Ti | screened | なし | 得点率 17.5%。control-1との差 両方が有効なペア: ペア平均 +6.50 ポイント（95%信頼区間 +0.25 ～ +12.75 ポイント）。control-1との差 片側破棄を負けと仮定: ペア平均 +6.50 ポイント（95%信頼区間 +0.25 ～ +12.75 ポイント）。control-1との差 片側破棄を勝ちと仮定: ペア平均 +6.50 ポイント（95%信頼区間 +0.25 ～ +12.75 ポイント） | なし |
| b0001 | 4 | 学習率を各サイクル内で0.04から0.004へコサイン減衰させると、サイクル末のネットは、学習率0.04一定の対照より固定のαβ探索に対して強くなる。 | lr=0.04、lr_schedule=cosine、batch_size=1024、micro_batch_size=256、sample_multiplier=1、momentum=0.9、weight_decay=0.0001、weight_decay_targets=all、clip_grad_norm=10、value_lambda=0.333、precision=bf16、checkpoint_steps=50、replay_buffer_games=1500000、simulations=32、target_positions=1000000、chunks=20、threads_per_gpu=4、games_per_thread=128、start_position=initial、nn_cp_per_logit=1072.653 | vast | RTX 5070 Ti | screened | なし | 得点率 16.5%。control-1との差 両方が有効なペア: ペア平均 +5.50 ポイント（95%信頼区間 -0.25 ～ +11.25 ポイント）。control-1との差 片側破棄を負けと仮定: ペア平均 +5.50 ポイント（95%信頼区間 -0.25 ～ +11.25 ポイント）。control-1との差 片側破棄を勝ちと仮定: ペア平均 +5.50 ポイント（95%信頼区間 -0.25 ～ +11.25 ポイント） | なし |
| b0002 | 1 | リプレイバッファを直近40,000局に縮めると、分岐後に生成した教師が10サイクルの学習に効くようになり、対照より強いネットになる。 | lr=0.04、lr_schedule=constant、batch_size=1024、micro_batch_size=256、sample_multiplier=1、momentum=0.9、weight_decay=0.0001、weight_decay_targets=all、clip_grad_norm=10、value_lambda=0.333、precision=bf16、checkpoint_steps=50、replay_buffer_games=40000、simulations=32、target_positions=1000000、chunks=20、threads_per_gpu=4、games_per_thread=128、start_position=initial、nn_cp_per_logit=1072.653 | vast | RTX 5080 | screened | なし | 得点率 42.4%。control-1との差 両方が有効なペア: ペア平均 +31.31 ポイント（95%信頼区間 +23.74 ～ +38.89 ポイント）。control-1との差 片側破棄を負けと仮定: ペア平均 +31.00 ポイント（95%信頼区間 +23.25 ～ +38.50 ポイント）。control-1との差 片側破棄を勝ちと仮定: ペア平均 +32.00 ポイント（95%信頼区間 +24.25 ～ +39.75 ポイント） | なし |
| b0003 | 1 | 抽出倍率を4にして1サイクルの更新数を4倍にすると、サイクルの所要時間を約4割増やすだけで、対照より強いネットになる。 | lr=0.04、lr_schedule=constant、batch_size=1024、micro_batch_size=256、sample_multiplier=4、momentum=0.9、weight_decay=0.0001、weight_decay_targets=all、clip_grad_norm=10、value_lambda=0.333、precision=bf16、checkpoint_steps=50、replay_buffer_games=1500000、simulations=32、target_positions=1000000、chunks=20、threads_per_gpu=4、games_per_thread=128、start_position=initial、nn_cp_per_logit=1072.653 | vast | RTX 5080 | held | recovered interrupted training rental | なし | なし |
| b0004 | 4 | リプレイバッファを直近24,000局（約1,000万〜1,200万局面）へさらに縮めると、40,000局のb0002（得点率0.424）より強いネットになる。 | lr=0.04、lr_schedule=constant、batch_size=1024、micro_batch_size=256、sample_multiplier=1、momentum=0.9、weight_decay=0.0001、weight_decay_targets=all、clip_grad_norm=10、value_lambda=0.333、precision=bf16、checkpoint_steps=50、replay_buffer_games=24000、simulations=32、target_positions=1000000、chunks=20、threads_per_gpu=4、games_per_thread=128、start_position=initial、nn_cp_per_logit=1072.653 | vast | RTX 4080S | held | Vast instance 68490195: stop unconfirmed: インスタンス 68490195: 10分以内に停止を確認できません | なし | なし |
| b0005 | 1 | リプレイバッファを40,000局にしたうえで抽出倍率を4にすると、分岐後の教師への追従が速まり、倍率1のb0002（得点率0.424）より強いネットになる。 | lr=0.04、lr_schedule=constant、batch_size=1024、micro_batch_size=256、sample_multiplier=4、momentum=0.9、weight_decay=0.0001、weight_decay_targets=all、clip_grad_norm=10、value_lambda=0.333、precision=bf16、checkpoint_steps=50、replay_buffer_games=40000、simulations=32、target_positions=1000000、chunks=20、threads_per_gpu=4、games_per_thread=128、start_position=initial、nn_cp_per_logit=1072.653 | vast | RTX 4080S | held | Vast instance 68495450: salvage failed: Command '['ssh', '-i', '/home/stepney141/.ssh/id_vastai', '-p', '19614', '-o', 'BatchMode=yes', '-o', 'StrictHostKeyChecking=accept-new', '-o', 'ConnectTimeout=20', '-o', 'ServerAliveInterval=30', 'root@175.155.64.174', 'python3 -c \'\nimport json, os, pathlib, re, sys\nroot = pathlib.Path(\'"\'"\'/workspace/az\'"\'"\')\nlabel = sys.argv[1]\nfiles = {}\nfor path in root.rglob(\'"\'"\'*\'"\'"\'):\n relative = path.relative_to(root)\n if path.is_symlink():\n raise ValueError(\'"\'"\'symlink in remote artifacts\'"\'"\')\n if not path.is_file():\n continue\n if path.suffix == \'"\'"\'.pid\'"\'"\' and not path.with_suffix(\'"\'"\'.exit\'"\'"\').exists():\n pid = path.read_text().strip()\n if not re.fullmatch(\'"\'"\'[1-9][0-9]*\'"\'"\', pid):\n raise ValueError(\'"\'"\'invalid PID in \'"\'"\' + str(path))\n try:\n state = pathlib.Path(\'"\'"\'/proc/\'"\'"\' + pid + \'"\'"\'/stat\'"\'"\').read_text().rsplit(\'"\'"\')\'"\'"\', 1)[1].split()[0]\n except FileNotFoundError:\n pass\n else:\n if state not in (\'"\'"\'Z\'"\'"\', \'"\'"\'X\'"\'"\'):\n raise RuntimeError(\'"\'"\'remote job still active: \'"\'"\' + str(path))\n if \'"\'"\'trt-cache\'"\'"\' not in relative.parts and relative.parts[0] in (label, label + \'"\'"\'-precheck\'"\'"\'):\n files[str(relative)] = path.stat().st_size\nprint(json.dumps(files))\n\' minase-loop-run-02-b0005']' returned non-zero exit status 1. | なし | なし |
| b0006 | 5 | リプレイバッファを40,000局にしたうえで価値の教師の探索値の比率λを0.333から0.667へ上げると、対局結果の記憶が減り、λ=0.333のb0002（得点率0.424）より強いネットになる。 | lr=0.04、lr_schedule=constant、batch_size=1024、micro_batch_size=256、sample_multiplier=1、momentum=0.9、weight_decay=0.0001、weight_decay_targets=all、clip_grad_norm=10、value_lambda=0.667、precision=bf16、checkpoint_steps=50、replay_buffer_games=40000、simulations=32、target_positions=1000000、chunks=20、threads_per_gpu=4、games_per_thread=128、start_position=initial、nn_cp_per_logit=1072.653 | vast | RTX 5080 | screened | なし | 得点率 55.1%。control-1との差 両方が有効なペア: ペア平均 +43.94 ポイント（95%信頼区間 +35.86 ～ +51.77 ポイント）。control-1との差 片側破棄を負けと仮定: ペア平均 +43.50 ポイント（95%信頼区間 +35.50 ～ +51.25 ポイント）。control-1との差 片側破棄を勝ちと仮定: ペア平均 +44.50 ポイント（95%信頼区間 +36.50 ～ +52.00 ポイント） | なし |
| b0007 | 1 | 価値の教師の探索値の比率λを0.667にしたうえでリプレイバッファを直近24,000局へ縮めると、分岐後に生成した教師の割合が上がり、40,000局のb0006（得点率0.551）より強いネットになる。 | lr=0.04、lr_schedule=constant、batch_size=1024、micro_batch_size=256、sample_multiplier=1、momentum=0.9、weight_decay=0.0001、weight_decay_targets=all、clip_grad_norm=10、value_lambda=0.667、precision=bf16、checkpoint_steps=50、replay_buffer_games=24000、simulations=32、target_positions=1000000、chunks=20、threads_per_gpu=4、games_per_thread=128、start_position=initial、nn_cp_per_logit=1072.653 | vast | RTX 5080 | held | Command '['compute', 'uv', 'run', '--project', '/home/stepney141/board-games/minase/tools/train/zero', '--frozen', '--no-sync', 'python', '-m', 'scripts.vast.zero.cycle_worker', '--root', '/mnt/synology_nas/minase/alphazero', '--minase', '/home/stepney141/board-games/minase/data/loop/run-02/bin/minase', '--cycles-dir', 'minase-loop-run-02-b0007', '--base-cycles-dir', 'cycles-loop-rl3-base', '--machine', 'vast', '--vast-instance', '68760162', '--generation-commit', '207bb71cc6e6330138de7369fcaa5eb3f5794d11', '--trainer-commit', '207bb71cc6e6330138de7369fcaa5eb3f5794d11', '--deadline', '2026-12-30T07:08:53+00:00', '--branch-from', '100', '--first-cycle', '101', '--last-cycle', '101', '--generation-seed-offset', '12000000', '--train-seed-base', '11000000', '--cycle-minutes', '54.0', '--poll-seconds', '60', '--transfer-journal', '/home/stepney141/board-games/minase/data/loop/run-02/training/b0007/transfers.json', '--lr', '0.04', '--lr-schedule', 'constant', '--batch-size', '1024', '--micro-batch-size', '256', '--sample-multiplier', '1', '--momentum', '0.9', '--weight-decay', '0.0001', '--weight-decay-targets', 'all', '--clip-grad-norm', '10.0', '--value-lambda', '0.667', '--precision', 'bf16', '--checkpoint-steps', '50', '--replay-buffer-games', '24000', '--simulations', '32', '--target-positions', '1000000', '--chunks', '20', '--threads-per-gpu', '4', '--games-per-thread', '128', '--start-position', 'initial', '--nn-cp-per-logit', '1072.6529541015625']' returned non-zero exit status 1. | なし | なし |
| b0008 | 4 | 窓40,000局とλ=0.667の組に抽出倍率4を加えると、1局面あたりの抽出が約1回から約4回に増えても対局結果の記憶はλ=0.333のb0005ほど進まず、倍率1のb0006（得点率0.551）より強いネットになる。 | lr=0.04、lr_schedule=constant、batch_size=1024、micro_batch_size=256、sample_multiplier=4、momentum=0.9、weight_decay=0.0001、weight_decay_targets=all、clip_grad_norm=10、value_lambda=0.667、precision=bf16、checkpoint_steps=50、replay_buffer_games=40000、simulations=32、target_positions=1000000、chunks=20、threads_per_gpu=4、games_per_thread=128、start_position=initial、nn_cp_per_logit=1072.653 | vast | RTX 5080 | ranked | なし | 得点率 63.8%。control-1との差 両方が有効なペア: ペア平均 +52.55 ポイント（95%信頼区間 +44.13 ～ +61.22 ポイント）。control-1との差 片側破棄を負けと仮定: ペア平均 +51.50 ポイント（95%信頼区間 +43.00 ～ +59.75 ポイント）。control-1との差 片側破棄を勝ちと仮定: ペア平均 +53.50 ポイント（95%信頼区間 +45.00 ～ +61.75 ポイント） | 得点率 60.6%。control-1との差 両方が有効なペア: ペア平均 +43.37 ポイント（95%信頼区間 +39.20 ～ +47.47 ポイント）。control-1との差 片側破棄を負けと仮定: ペア平均 +42.94 ポイント（95%信頼区間 +38.81 ～ +46.88 ポイント）。control-1との差 片側破棄を勝ちと仮定: ペア平均 +43.44 ポイント（95%信頼区間 +39.19 ～ +47.44 ポイント） |
| b0009 | 5 | 窓40,000局のままλを0.5にすると、得点率はb0006（λ=0.667、0.551）を下回らず、敗勢側の価値の押し上げと自己対局の長手数化はb0006より小さくなる。 | lr=0.04、lr_schedule=constant、batch_size=1024、micro_batch_size=256、sample_multiplier=1、momentum=0.9、weight_decay=0.0001、weight_decay_targets=all、clip_grad_norm=10、value_lambda=0.5、precision=bf16、checkpoint_steps=50、replay_buffer_games=40000、simulations=32、target_positions=1000000、chunks=20、threads_per_gpu=4、games_per_thread=128、start_position=initial、nn_cp_per_logit=1072.653 | vast | RTX 5070 Ti | screened | なし | 得点率 59.6%。control-1との差 両方が有効なペア: ペア平均 +48.48 ポイント（95%信頼区間 +40.66 ～ +56.06 ポイント）。control-1との差 片側破棄を負けと仮定: ペア平均 +48.00 ポイント（95%信頼区間 +40.00 ～ +55.50 ポイント）。control-1との差 片側破棄を勝ちと仮定: ペア平均 +49.00 ポイント（95%信頼区間 +41.00 ～ +56.75 ポイント） | なし |
| b0010 | 4 | 窓40,000局と抽出倍率4の組でλを0.667から0.5へ下げると、得点率はb0008（λ=0.667、0.638）を下回らず、敗勢側の価値の押し上げと自己対局の長手数化はb0008より小さくなる。 | lr=0.04、lr_schedule=constant、batch_size=1024、micro_batch_size=256、sample_multiplier=4、momentum=0.9、weight_decay=0.0001、weight_decay_targets=all、clip_grad_norm=10、value_lambda=0.5、precision=bf16、checkpoint_steps=50、replay_buffer_games=40000、simulations=32、target_positions=1000000、chunks=20、threads_per_gpu=4、games_per_thread=128、start_position=initial、nn_cp_per_logit=1072.653 | vast | RTX 5070 Ti | screened | なし | 得点率 47.0%。control-1との差 両方が有効なペア: ペア平均 +35.86 ポイント（95%信頼区間 +28.03 ～ +43.43 ポイント）。control-1との差 片側破棄を負けと仮定: ペア平均 +35.50 ポイント（95%信頼区間 +28.00 ～ +43.00 ポイント）。control-1との差 片側破棄を勝ちと仮定: ペア平均 +36.50 ポイント（95%信頼区間 +28.75 ～ +44.25 ポイント） | なし |
| b0011 | 1 | λ=0.667と抽出倍率4の組でリプレイバッファを直近24,000局へ縮めると、分岐後に生成した教師の割合が上がり、40,000局のb0008（得点率0.638）より強いネットになる。 | lr=0.04、lr_schedule=constant、batch_size=1024、micro_batch_size=256、sample_multiplier=4、momentum=0.9、weight_decay=0.0001、weight_decay_targets=all、clip_grad_norm=10、value_lambda=0.667、precision=bf16、checkpoint_steps=50、replay_buffer_games=24000、simulations=32、target_positions=1000000、chunks=20、threads_per_gpu=4、games_per_thread=128、start_position=initial、nn_cp_per_logit=1072.653 | vast | RTX 5070 Ti | ranked | なし | 得点率 66.9%。control-1との差 両方が有効なペア: ペア平均 +55.81 ポイント（95%信頼区間 +47.98 ～ +63.13 ポイント）。control-1との差 片側破棄を負けと仮定: ペア平均 +55.25 ポイント（95%信頼区間 +47.75 ～ +62.50 ポイント）。control-1との差 片側破棄を勝ちと仮定: ペア平均 +56.25 ポイント（95%信頼区間 +48.75 ～ +63.50 ポイント） | 得点率 64.7%。control-1との差 両方が有効なペア: ペア平均 +47.47 ポイント（95%信頼区間 +43.24 ～ +51.58 ポイント）。control-1との差 片側破棄を負けと仮定: ペア平均 +47.00 ポイント（95%信頼区間 +42.75 ～ +51.12 ポイント）。control-1との差 片側破棄を勝ちと仮定: ペア平均 +47.50 ポイント（95%信頼区間 +43.19 ～ +51.69 ポイント） |

予備測定での control-2 の得点率から control-1 を引くと +6.50 ポイントだった。

## 観点ごとの判定

| 観点 | 判定 | 件数 |
| --- | --- | --- |
| なし | screened | 2 |
| 4 | screened | 2 |
| 1 | screened | 1 |
| 1 | held | 3 |
| 4 | held | 1 |
| 5 | screened | 2 |
| 4 | ranked | 1 |
| 1 | ranked | 1 |

## 種別ごとの作業機の使用時間

| 種別 | 時間 |
| --- | --- |
| strength | 0.00 |
| speed | 0.00 |
| cleanup | 0.00 |
| training | 25.32 |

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
| estimated_branch_hours | training | 9 | 5.5294、6.3212、6.0905、9.7872、2.6421、9.983、7.0278、2.947、8.4774、6.7071、9.3386、10.1356 |
| workstation_budget_hours | 全体 | 34 | 25.318 |
| session_max_time_seconds | 全体 | 1800 | 記録なし |
| session_max_cost_usd | 全体 | 10 | 4.5056、3.8682、0、0、3.8252、3.2691 |
| kind_limits | strength | 0 | 0 |
| kind_limits | speed | 0 | 0 |
| kind_limits | cleanup | 0 | 0 |
| kind_limits | training | 24 | 25.318 |

## 棄却と保留および失敗の理由

| 判定 | 理由 | 件数 |
| --- | --- | --- |
| held | recovered interrupted training rental | 1 |
| held | Vast instance 68490195: stop unconfirmed: インスタンス 68490195: 10分以内に停止を確認できません | 1 |
| held | Vast instance 68495450: salvage failed: Command '['ssh', '-i', '/home/stepney141/.ssh/id_vastai', '-p', '19614', '-o', 'BatchMode=yes', '-o', 'StrictHostKeyChecking=accept-new', '-o', 'ConnectTimeout=20', '-o', 'ServerAliveInterval=30', 'root@175.155.64.174', 'python3 -c \'\nimport json, os, pathlib, re, sys\nroot = pathlib.Path(\'"\'"\'/workspace/az\'"\'"\')\nlabel = sys.argv[1]\nfiles = {}\nfor path in root.rglob(\'"\'"\'*\'"\'"\'):\n relative = path.relative_to(root)\n if path.is_symlink():\n raise ValueError(\'"\'"\'symlink in remote artifacts\'"\'"\')\n if not path.is_file():\n continue\n if path.suffix == \'"\'"\'.pid\'"\'"\' and not path.with_suffix(\'"\'"\'.exit\'"\'"\').exists():\n pid = path.read_text().strip()\n if not re.fullmatch(\'"\'"\'[1-9][0-9]*\'"\'"\', pid):\n raise ValueError(\'"\'"\'invalid PID in \'"\'"\' + str(path))\n try:\n state = pathlib.Path(\'"\'"\'/proc/\'"\'"\' + pid + \'"\'"\'/stat\'"\'"\').read_text().rsplit(\'"\'"\')\'"\'"\', 1)[1].split()[0]\n except FileNotFoundError:\n pass\n else:\n if state not in (\'"\'"\'Z\'"\'"\', \'"\'"\'X\'"\'"\'):\n raise RuntimeError(\'"\'"\'remote job still active: \'"\'"\' + str(path))\n if \'"\'"\'trt-cache\'"\'"\' not in relative.parts and relative.parts[0] in (label, label + \'"\'"\'-precheck\'"\'"\'):\n files[str(relative)] = path.stat().st_size\nprint(json.dumps(files))\n\' minase-loop-run-02-b0005']' returned non-zero exit status 1. | 1 |
| held | Command '['compute', 'uv', 'run', '--project', '/home/stepney141/board-games/minase/tools/train/zero', '--frozen', '--no-sync', 'python', '-m', 'scripts.vast.zero.cycle_worker', '--root', '/mnt/synology_nas/minase/alphazero', '--minase', '/home/stepney141/board-games/minase/data/loop/run-02/bin/minase', '--cycles-dir', 'minase-loop-run-02-b0007', '--base-cycles-dir', 'cycles-loop-rl3-base', '--machine', 'vast', '--vast-instance', '68760162', '--generation-commit', '207bb71cc6e6330138de7369fcaa5eb3f5794d11', '--trainer-commit', '207bb71cc6e6330138de7369fcaa5eb3f5794d11', '--deadline', '2026-12-30T07:08:53+00:00', '--branch-from', '100', '--first-cycle', '101', '--last-cycle', '101', '--generation-seed-offset', '12000000', '--train-seed-base', '11000000', '--cycle-minutes', '54.0', '--poll-seconds', '60', '--transfer-journal', '/home/stepney141/board-games/minase/data/loop/run-02/training/b0007/transfers.json', '--lr', '0.04', '--lr-schedule', 'constant', '--batch-size', '1024', '--micro-batch-size', '256', '--sample-multiplier', '1', '--momentum', '0.9', '--weight-decay', '0.0001', '--weight-decay-targets', 'all', '--clip-grad-norm', '10.0', '--value-lambda', '0.667', '--precision', 'bf16', '--checkpoint-steps', '50', '--replay-buffer-games', '24000', '--simulations', '32', '--target-positions', '1000000', '--chunks', '20', '--threads-per-gpu', '4', '--games-per-thread', '128', '--start-position', 'initial', '--nn-cp-per-logit', '1072.6529541015625']' returned non-zero exit status 1. | 1 |
| セッション失敗 | [Errno 7] Argument list too long: 'systemd-run' | 2 |

## 種別に収まらない着想

| 種別 | セッション | 着想 |
| --- | --- | --- |
| training | training-85b0a7f6bebd4a53a7a2e4a690fff07f | 1手の探索回数を64回にする変更は、全履歴のリプレイバッファのままでは分岐後の教師が標本の平均5.0%にしかならないので、10サイクルの分岐では測れない。リプレイバッファ40,000局の分岐の結果を見てから、同じ上限と組み合わせて試すのがよい。重み減衰の対象を重みに絞る変更は、10サイクルでの縮小の累積が学習率0.04×重み減衰0.0001×8,947更新で約3.5%にとどまり、100ペアの測定では検出できない見込みである（推論）。開始コミット207bb71cの学習器は更新ごとの勾配ノルムを記録していないので、3回目の強化学習の設計書が定めるクリップの上限の規則は、今回の対照2本の記録には当てられない。対照1本目の得点率0.11は判定保留の下限0.10に近く、親のネットにはループの開始局面での測定がないので、親のネットを同じ100ペアで測れば、対照の10サイクルが親から強くなったかどうかと、下限に対する余裕を確かめられる。 |
| training | training-355161875fa841b3bc8679135e44f695 | 3案とも対照との差には窓を40,000局以下に縮めた効果（b0002で+0.31）が含まれるので、100ペアの選別では各案の追加の効果を直接には測れない。種別の定義の対照設定をreplay_buffer_games=40000へ更新するか、b0002を基準にした対比較を選別に加えると、単独の効果を読めるようになる（定義の変更は利用者の判断）。b0003（全履歴のままの抽出倍率4）は借用機の中断で保留になり測定値がないが、窓の効果が大きいと分かったので再提出していない。 |
| training | training-6f16103a1c7645f1ac54ae2acdd62a11 | b0005（窓40,000局、λ=0.333、倍率4）はサイクル106のネット（minase-loop-run-02-b0005/cycle-0106/train/model.onnx）が共有ストレージに残っているので、新しい学習なしに固定のαβ探索との対局で測れば、倍率4の効果の途中経過が得られる。また、対照2本の得点率が0.110と0.175に分かれたので、b0006とb0002の差+0.126を確かめるには、b0006を400ペアの測定に進めるか同じ設定をもう1本走らせるのがよい。λを上げた分岐では敗者の価値が上がって投了が減るので、投了の閾値の較正に敗者側の値を反映する変更は、設定の範囲の外にある改良の候補である。 |
| training | training-6c004df6806c427795f77dbaef02cf96 | 設定の外にある改善の候補を3点挙げる。第一に、リプレイバッファの上限は局数で数えるので、λを上げて対局が長くなると局面数で見た窓が広がる。上限を局面数で指定できれば、窓の比較が手数の変化と交絡しない。第二に、投了の閾値は勝者の最小の価値だけから較正されるので、敗勢側の価値が押し上げられると投了が働かなくなる。3,000手の上限で引き分けた対局がb0008では教師の約4〜10%を占めており、これらの対局の扱い（抽出の重みや手数の上限）は検討に値する。第三に、b0005（窓40,000局、λ=0.333、倍率4）はサイクル106までのネットが残っているので、固定のαβ探索との対局で測れば、結果の記憶が強さを下げるかどうかを追加の学習なしに確かめられる。 |
