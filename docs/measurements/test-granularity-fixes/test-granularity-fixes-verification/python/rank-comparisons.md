# zeroのテストが比べるランクと更新回数

対象はコミット `6fc879561133aad616128ef226afe5749b2b34a8` の `tools/train/zero/tests/` のテスト、ワーカー、および比較の補助関数である。
ランク数は1回の分散学習に参加するプロセス数、更新回数は最適化器による重みの更新回数を指す。
表中の「参照」は、比較のために別のランク数で学習した結果ではなく、既知の入力または独立に求めた値である。

| テストと値の出どころ | 比べる値 | 左のランク数／更新回数 | 右のランク数／更新回数 |
|---|---|---|---|
| `test_fabric.FabricTests.test_preclip_gradients_are_independent_of_world_size` → `gradient_worker.main` の各 `rank-*.pt` | クリップ前の勾配、1更新分の損失和。`accumulate_gradients` の直後に保存し、`optimizer.step()` は呼ばない。2ランク内では各ランクとランク0の勾配を照合し、通信が起きた逆伝播の番号を各ランクについて2と照合する。 | 1／更新0、逆伝播は1更新分。内部の照合は2のランク0／更新0。 | 2／更新0、逆伝播は1更新分。内部の照合は同じ2の各ランク／更新0。 |
| `test_fabric.FabricTests.test_both_ranks_clip_the_synchronized_gradient_to_the_same_limit` → `update_worker.record_clipping` | 両ランクそれぞれで、クリップとNesterov SGDの後のパラメータを、同期後かつクリップ前の勾配と共通の上限から手計算した値と照合する。 | 2の各ランク／1 | 同じランクの勾配から求めた参照／1更新の式 |
| `test_batch_assignment.RankAssignmentTests.test_microbatch_membership_and_order_follow_rank_for_every_update` と `test_replay_buffer.ReplayBufferTests.test_ranks_keep_assigned_occurrences_and_rank_zero_diagnostics_without_the_tail` | ランク別の通し番号、順序、端数、診断用の行。ランク数は整数の配分を決める入力であって、学習を起動する設定ではない。 | 数値として1、2、4／0 | 参照／0 |
| `test_batch_assignment.TrainingAssignmentTests.test_updates_and_resume_feed_the_assigned_data_rows` → `update_worker.record_rows` | `accumulate_gradients` に届く更新番号、行番号、ファイル番号、対局番号。新規の1〜3回目と、1回完了した状態から再開する2〜3回目を、手で書いた列と照合する。 | 2／新規3、再開2 | 参照／更新番号と整数の行の列 |
| `test_batch_assignment.TrainingAssignmentTests.test_momentum_and_loss_averages_include_each_update_across_saves` | 既知の勾配に対する保存時の重みとモーメンタム、既知の損失の累計、保存区間ごとの平均。 | 1／3（2回目と3回目で保存） | 参照／3更新の式 |
| `test_replay_buffer.ReplayBufferTrainTests.test_sigkill_resume_matches_uninterrupted_training` の `latest` → `interrupt` → `checkpoint_worker`、`assert_state_equal` | チェックポイントと要約に保存する欄。ただしチェックポイントは `elapsed_seconds` と `loading_peak_rss_bytes`、要約はさらに `positions_per_second` を除く。型と値を厳密に比べ、ONNXはバイト列を比べる。実初期化で作った重みから累計0で始める。 | 2／3（連続） | 2／1 + 2（強制終了後に再開） |
| 同テストの整数15 → 同じ中断と再帰比較 | 同じ欄とONNXのバイト列。既知の保存状態の累計248から始める。 | 1／3（連続） | 1／1 + 2（強制終了後に再開） |
| `test_replay_buffer.ReplayBufferTrainTests.test_resume_can_change_world_size_and_replay_threads` → `interrupt` → `checkpoint_worker` | 中断と再開後で直接照合するのは抽出列のハッシュ `sample_sha256` だけである。開始時のランク数、進捗、局面数、および `data_order_sha256` は既知の値と照合する。 | 1／1（中断時） | 2／残り2（累計3） |
| `test_train.ResumeTests.test_final_checkpoint_recreates_outputs_without_updates` | 与えた完了済みチェックポイントのバイト列、保存した進捗・曲線・順序のハッシュ、累計損失の平均、同じ重みを直接書き出したONNXのバイト列。 | 1／0（完了済み3を与える） | 同じ保存状態、手計算、直接の書き出し／0 |
| `test_train.ResumeTests.test_resume_reads_a_single_replay_file_from_the_checkpoint` | 1ファイルの保存状態から再計算した件数と、手で与えた2件の順序のハッシュ。 | 1／0（完了済み2を与える） | 参照／なし |
| `test_train.TrainingCycleTests.test_init_carries_momentum_and_optimizer_steps_with_new_settings` | 既知のモーメンタムを持つ初期値から、クリップ、重みの減衰、モーメンタム、およびNesterov更新を独立に計算した重み・最適化器・損失。 | 1／1 | 参照／1更新の式 |
| `test_train.TrainingCycleTests` の `test_numeric_sample_count_reaches_checkpoint_and_limits_positions_seen`、`test_legacy_finished_checkpoint_can_initialize_the_next_cycle`、`test_summary_contains_three_final_diagnostics_and_loading_rss` | 件数、累計更新数、最終診断の対局集合と局面数。比較の相手は入力の件数、対局、または保存した初期値である。 | 1／それぞれ1、1、3 | 参照／なし |
| `test_lr_schedule.LearningRateUpdateTests` | 2群の実更新直前の学習率、要約の基準率と最終率。累計249で始める次サイクルでは曲線の率、最後の保存、最適化器の率も照合する。 | 1／各2 | 参照／予定式の値 |
| `test_compile.CompileTests` → `compile_worker.main` | 3更新と診断後のコンパイル数、保存区間と件数・ハッシュ、キーと保存した重みの変化、移動統計の更新数。 | 1／3 | 同じモデルの初期状態／0、または参照 |
| `test_fabric.FabricTests.test_only_rank_zero_computes_provenance` → `provenance_worker` | 同じ実行のランク0が保存した来歴と要約、入力の検査和、生のパス、既知の秒数2・3・15。 | 2／1 | 同じ実行の記録、または入力と時計の値 |
| `test_accumulation.AccumulationTests` | マイクロバッチごとの参照計算から求めたクリップ前の勾配と損失、BatchNormの移動統計。繰り返し呼んでも最適化器の更新は行わない。 | 1／0 | 同じ1の独立した参照／0 |
| `test_compare_validation`、`test_external`、`test_diagnostics`、`test_net`、`test_export`、`test_fixture`、`test_compile.GradientToolTests` | 与えたチェックポイントの診断、初期重みと書き出し、推論時の状態、または初期重みでの勾配。比較する入力を学習させない。 | なし、または単一CPU／0 | なし、または単一CPU／0 |
| `test_fabric.FabricSettingsTests.test_ddp_keeps_bucket_order_and_broadcasts_rank_zero_buffers` → `fabric_cleanup_worker.FabricDDPTests` | 固定値で作ったバッファの順伝播とDDPの設定。`FabricCleanupTests` はプロセス群の有無と例外を比較する。 | 2（終了処理のみは1）／0 | 固定値／0 |
| `test_runner` | 代替物が生成した対局、学習、ネット検査の記録。検査の既知の秒数 `[7, 13]` はシェル終了後、転送前のファイルに与える。 | 代替物のみ／0 | ファイルに与えた値または同じ成果物 |

`ReplayBufferTrainTests.assert_state_equal` は、同じランク数で学習する2組にだけ使う。
この関数は辞書と列を再帰的にたどり、テンソルのdtypeと `torch.equal`、およびスカラーの型と値を検査する。
`checkpoint_worker` 自体は左右の状態を比較せず、最初の途中保存を確定した後で親に通知する。

ランク数の違う実行間の浮動小数点の比較は、最適化器の更新前の勾配と1更新分の損失和だけである。
ランクを変えた再開は保存済みの整数の進捗と順序のハッシュを扱い、複数回更新した後の重み、最適化器、損失、学習曲線は比較しない。
