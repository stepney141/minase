# 棋譜と測定記録の生成と再開の基点変異

基点は `e473d33598004e6c7a6b712c8da182543a5bf01c`。対象はGH17〜GH21、GH23〜GH27、GC24の11候補である。
パッチは基点用であり、フェーズ3のコードへは置き換えの意味を保って当て直す。
組Aは基点で検出した判断の変異、組Bは基点の成否を問わず改修後に検出する変異である。
実行方法と検出を保つ条件は [README.md](README.md) を参照。

## 候補別の集計

| 候補 | 組A | 組B | 検出 | 生存 | 適用不可 | 未判定 |
|---|---:|---:|---:|---:|---:|---:|
| GH17 | 4 | 1 | 4 | 1 | 0 | 0 |
| GH18 | 5 | 1 | 6 | 0 | 0 | 0 |
| GH19 | 2 | 2 | 4 | 0 | 0 | 0 |
| GH20 | 2 | 3 | 5 | 0 | 0 | 0 |
| GH21 | 5 | 2 | 7 | 0 | 0 | 0 |
| GH23 | 5 | 3 | 8 | 0 | 0 | 0 |
| GH24 | 5 | 2 | 7 | 0 | 0 | 0 |
| GH25 | 3 | 2 | 4 | 1 | 0 | 0 |
| GH26 | 3 | 3 | 6 | 0 | 0 | 0 |
| GH27 | 4 | 2 | 6 | 0 | 0 | 0 |
| GC24 | 4 | 3 | 7 | 0 | 0 | 0 |
| 合計 | 42 | 24 | 64 | 2 | 0 | 0 |

## GH17

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase/src/bin/minase/selfplay_gen/output/tests.rs`：`config_mismatch_names_every_changed_field`、`dirty_state_rejects_committed_resume_and_rewrites_without_chunks`、`resume_compares_entire_external_network_files`

判断のある段と、配線を確認した段：
- `crates/minase/src/bin/minase/selfplay_gen/output.rs`：`Config::differences`、`open_output`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GH17-A1 | `crates/minase/src/bin/minase/selfplay_gen/output.rs::Config::differences` | 開始局面一覧の検査和の不一致を比較から除く。 | [GH17-A1.patch](patches/GH17-A1.patch) | `crates/minase/src/bin/minase/selfplay_gen/output/tests.rs::config_differences_report_every_changed_field` | 実対局、探索器、ネット、子プロセス、実ファイル | 検出（`selfplay_gen::output::tests::config_mismatch_names_every_changed_field`） | 
 | GH17-A2 | `crates/minase/src/bin/minase/selfplay_gen/output.rs::Config::differences` | ネットの検査和の不一致を比較から除く。 | [GH17-A2.patch](patches/GH17-A2.patch) | `crates/minase/src/bin/minase/selfplay_gen/output/tests.rs::resume_rejects_changed_network_digest_without_writing` | 実対局、探索器、ネット、子プロセス | 検出（`selfplay_gen::output::tests::resume_compares_entire_external_network_files`） | 
 | GH17-A3 | `crates/minase/src/bin/minase/selfplay_gen/output.rs::open_output` | 保存・現在のいずれかがdirtyなら検査する代わりに、両方がdirtyのときだけ検査する。 | [GH17-A3.patch](patches/GH17-A3.patch) | `crates/minase/src/bin/minase/selfplay_gen/output/tests.rs::resume_rejects_dirty_committed_chunks_and_rewrites_empty_output` | 実対局、探索器、ネット、子プロセス | 検出（`selfplay_gen::output::tests::dirty_state_rejects_committed_resume_and_rewrites_without_chunks`） | 
 | GH17-A4 | `crates/minase/src/bin/minase/selfplay_gen/output.rs::open_output` | 確定塊がないdirty再開で、現在のconfigへの書き直しを省く。 | [GH17-A4.patch](patches/GH17-A4.patch) | `crates/minase/src/bin/minase/selfplay_gen/output/tests.rs::resume_rejects_dirty_committed_chunks_and_rewrites_empty_output` | 実対局、探索器、ネット、子プロセス | 検出（`selfplay_gen::output::tests::dirty_state_rejects_committed_resume_and_rewrites_without_chunks`） | 
 | GH17-B1 | `crates/minase/src/bin/minase/selfplay_gen/output.rs::open_output` | 確定塊があるdirty再開で、エラーを返す前に既存configを書き換える。 | [GH17-B1.patch](patches/GH17-B1.patch) | `crates/minase/src/bin/minase/selfplay_gen/output/tests.rs::resume_rejects_dirty_committed_chunks_and_rewrites_empty_output` | 実対局、探索器、ネット、子プロセス | 生存 | 

## GH18

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase/src/bin/minase/selfplay_gen/output/tests.rs`：`completed_chunks_skip_transposition_table_construction`、`reassembled_teacher_matches_direct_writer_bytes`、`reassembly_rejects_header_range_and_count_errors`、`reassembly_statistics_match_hand_counted_records`、`rejected_openings_resume_and_concurrency_preserve_bytes_and_statistics`、`resume_regenerates_only_the_missing_chunk`、`short_and_empty_chunks_resume_across_parallelism`

判断のある段と、配線を確認した段：
- `crates/minase/src/bin/minase/selfplay_gen/output.rs`：`decode_chunk`、`generate_chunks`、`write_teacher`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GH18-A1 | `crates/minase/src/bin/minase/selfplay_gen/output.rs::write_teacher` | 塊をファイル番号の昇順で連結する代わりに、降順で連結する。 | [GH18-A1.patch](patches/GH18-A1.patch) | `crates/minase/src/bin/minase/selfplay_gen/output/tests.rs::fixed_chunks_match_single_writer_bytes_including_empty_and_short_chunks` | 実対局、探索器、ネット、子プロセス | 検出（`selfplay_gen::output::tests::reassembly_statistics_match_hand_counted_records`、`selfplay_gen::output::tests::reassembled_teacher_matches_direct_writer_bytes`） | 
 | GH18-A2 | `crates/minase/src/bin/minase/selfplay_gen/output.rs::generate_chunks` | 欠番だけを生成するための確定塊の除外を外す。 | [GH18-A2.patch](patches/GH18-A2.patch) | `crates/minase/src/bin/minase/selfplay_gen/output/tests.rs::resume_regenerates_only_the_missing_chunk` | 欠番以外の実対局、既定容量の置換表、外部エンジン | 検出（`selfplay_gen::output::tests::resume_regenerates_only_the_missing_chunk`、`selfplay_gen::output::tests::short_and_empty_chunks_resume_across_parallelism`、`selfplay_gen::output::tests::rejected_openings_resume_and_concurrency_preserve_bytes_and_statistics`） | 
 | GH18-A3 | `crates/minase/src/bin/minase/selfplay_gen/output.rs::decode_chunk` | 塊の範囲の上限を含め、次の塊の初局を現在の塊でも受理する。 | [GH18-A3.patch](patches/GH18-A3.patch) | `crates/minase/src/bin/minase/selfplay_gen/output/tests.rs::reassembly_rejects_header_range_and_count_errors` | 実対局、探索器、ネット、子プロセス | 検出（`selfplay_gen::output::tests::reassembly_rejects_header_range_and_count_errors`） | 
 | GH18-A4 | `crates/minase/src/bin/minase/selfplay_gen/output.rs::decode_chunk` | 塊の記録数が不足していても受理する。 | [GH18-A4.patch](patches/GH18-A4.patch) | `crates/minase/src/bin/minase/selfplay_gen/output/tests.rs::reassembly_rejects_header_range_and_count_errors` | 実対局、探索器、ネット、子プロセス | 検出（`selfplay_gen::output::tests::reassembly_rejects_header_range_and_count_errors`） | 
 | GH18-A5 | `crates/minase/src/bin/minase/selfplay_gen/output.rs::decode_chunk` | 塊のヘッダが生成条件と一致するか確かめない。 | [GH18-A5.patch](patches/GH18-A5.patch) | `crates/minase/src/bin/minase/selfplay_gen/output/tests.rs::reassembly_rejects_header_range_and_count_errors` | 実対局、探索器、ネット、子プロセス | 検出（`selfplay_gen::output::tests::reassembly_rejects_header_range_and_count_errors`） | 
 | GH18-B1 | `crates/minase/src/bin/minase/selfplay_gen/output.rs::generate_chunks` | 並列再開では、絶対対局番号の代わりに欠番内の作業番号で開始局面を選ぶ。 | [GH18-B1.patch](patches/GH18-B1.patch) | `crates/minase/src/bin/minase/selfplay_gen/output/tests.rs::real_workers_reproduce_missing_chunk_across_parallelism` | 既定容量の置換表、外部エンジン、実寸の対局 | 検出（`selfplay_gen::output::tests::short_and_empty_chunks_resume_across_parallelism`） | 

## GH19

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase/src/bin/minase/selfplay_gen/generate.rs`：`generation_preserves_network_file_errors_without_output`、`generation_records_entire_network_file_checksum`
- `crates/minase/src/eval/nnue/file.rs`：`decode_network_file_identifies_the_entire_fixture`、`decode_network_file_preserves_format_errors`
- `crates/minase/src/eval/nnue/network/tests/format.rs`：`roundtrips_and_dispatch_for_both_structures`

判断のある段と、配線を確認した段：
- `crates/minase/src/bin/minase/selfplay_gen/generate.rs`：`generate`
- `crates/minase/src/bin/minase/selfplay_gen/output.rs`：`GenerationConditions::new`
- `crates/minase/src/eval/nnue/file.rs`：`decode_network_file`
- `crates/minase/src/eval/nnue/network/mod.rs`：`Network::decode`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GH19-A1 | `crates/minase/src/eval/nnue/file.rs::decode_network_file` | 全ファイルではなく先頭4バイトだけをSHA-256の入力にする。 | [GH19-A1.patch](patches/GH19-A1.patch) | `crates/minase/src/eval/nnue/file.rs::decode_network_file_hashes_both_structures_in_full` | 実探索、外部ネットファイル、探索器、子プロセス | 検出（`selfplay_gen::generate::tests::generation_records_entire_network_file_checksum`、`eval::nnue::file::tests::decode_network_file_identifies_the_entire_fixture`） | 
 | GH19-A2 | `crates/minase/src/eval/nnue/network/mod.rs::Network::decode` | LayerStackの版をSimpleの復号器へ送る。 | [GH19-A2.patch](patches/GH19-A2.patch) | `crates/minase/src/eval/nnue/network/tests/format.rs::roundtrips_and_dispatch_for_both_structures` | 実探索、外部ネットファイル、探索器、子プロセス | 検出（`selfplay_gen::generate::tests::generation_records_entire_network_file_checksum`、`eval::nnue::file::tests::decode_network_file_identifies_the_entire_fixture`、`eval::nnue::network::tests::format::roundtrips_and_dispatch_for_both_structures`） | 
 | GH19-B1 | `crates/minase/src/bin/minase/selfplay_gen/generate.rs::generate` | ロード時に求めたネットの検査和を生成条件へ渡さず、全ゼロを渡す。 | [GH19-B1.patch](patches/GH19-B1.patch) | `crates/minase/src/bin/minase/selfplay_gen/generate.rs::generation_carries_external_digest_into_config_and_header` | 2種類目の実ネット、複数局、既定容量の置換表 | 検出（`selfplay_gen::generate::tests::generation_records_entire_network_file_checksum`） | 
 | GH19-B2 | `crates/minase/src/bin/minase/selfplay_gen/output.rs::GenerationConditions::new` | configでは正しい検査和を保つが、MNSDヘッダだけ全ゼロにする。 | [GH19-B2.patch](patches/GH19-B2.patch) | `crates/minase/src/bin/minase/selfplay_gen/generate.rs::generation_carries_external_digest_into_config_and_header` | 2種類目の実ネット、複数局、既定容量の置換表 | 検出（`selfplay_gen::generate::tests::generation_records_entire_network_file_checksum`） | 

## GH20

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase/src/bin/minase/zero_selfplay/tests.rs`：`article_33_6_lishogi_rules_are_saved_in_mnsd_headers_and_config`、`changed_or_missing_start_position_rejects_resume_without_rewriting_files`、`start_position_is_saved_in_config_and_summary_with_cli_spelling`

判断のある段と、配線を確認した段：
- `crates/minase/src/bin/minase/zero_selfplay/output.rs`：`Config::differences`、`generate`、`open_directory`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GH20-A1 | `crates/minase/src/bin/minase/zero_selfplay/output.rs::Config::differences` | 開始局面の不一致を比較から除く。 | [GH20-A1.patch](patches/GH20-A1.patch) | `crates/minase/src/bin/minase/zero_selfplay/tests.rs::resume_rejects_changed_or_missing_start_position_without_writes` | 実対局、探索器、ネット、子プロセス | 検出（`zero_selfplay::tests::changed_or_missing_start_position_rejects_resume_without_rewriting_files`） | 
 | GH20-A2 | `crates/minase/src/bin/minase/zero_selfplay/output.rs::open_directory` | 開始局面の必須欄がない場合に、要求された開始局面を補って読み込む。 | [GH20-A2.patch](patches/GH20-A2.patch) | `crates/minase/src/bin/minase/zero_selfplay/tests.rs::resume_rejects_changed_or_missing_start_position_without_writes` | 実対局、探索器、ネット、子プロセス | 検出（`zero_selfplay::tests::changed_or_missing_start_position_rejects_resume_without_rewriting_files`） | 
 | GH20-B1 | `crates/minase/src/bin/minase/zero_selfplay/output.rs::generate` | 確定塊を集計するとき、開始局面をconfigからsummaryへ渡さず初期配置に固定する。 | [GH20-B1.patch](patches/GH20-B1.patch) | `crates/minase/src/bin/minase/zero_selfplay/tests.rs::saved_start_position_matches_cli_spelling_in_config_and_summary` | 実対局、探索器、ネット、子プロセス | 検出（`zero_selfplay::tests::start_position_is_saved_in_config_and_summary_with_cli_spelling`） | 
 | GH20-B2 | `crates/minase/src/bin/minase/zero_selfplay/output.rs::generate` | configの規則は変えず、MNSDヘッダへJCSAの規則を渡す。 | [GH20-B2.patch](patches/GH20-B2.patch) | `crates/minase/src/bin/minase/zero_selfplay/tests.rs::chunk_header_and_config_preserve_rules` | 実ネット、外部エンジン、複数局 | 検出（`zero_selfplay::tests::article_33_6_lishogi_rules_are_saved_in_mnsd_headers_and_config`） | 
 | GH20-B3 | `crates/minase/src/bin/minase/zero_selfplay/output.rs::open_directory` | 設定の不一致を拒否する前に、要求された設定でconfigを書き換える。 | [GH20-B3.patch](patches/GH20-B3.patch) | `crates/minase/src/bin/minase/zero_selfplay/tests.rs::resume_rejects_changed_or_missing_start_position_without_writes` | 実対局、探索器、ネット、子プロセス | 検出（`zero_selfplay::tests::changed_or_missing_start_position_rejects_resume_without_rewriting_files`） | 

## GH21

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase/src/bin/minase/zero_selfplay/game/tests.rs`：`a_searched_move_can_end_in_a_mate_in_three_win_for_the_next_side`、`calibration_uses_each_sides_minimum_including_the_first_ten_positions`、`every_tenth_game_disables_resignation_and_other_games_resign_at_ply_ten`、`missing_side_in_calibration_is_a_typed_error`、`proven_root_stops_before_budget_and_terminal_move_has_an_unsearched_last_entry`、`resignation_obeys_ply_threshold_and_approximation_boundaries`
- `crates/minase/src/bin/minase/zero_selfplay/tests.rs`：`all_searches_and_resignations_are_recorded_in_one_training_file_per_chunk`

判断のある段と、配線を確認した段：
- `crates/minase/src/bin/minase/zero_selfplay/game.rs`：`PlayingGame::advance`、`PlayingGame::finish`、`PlayingGame::new`、`should_resign`
- `crates/minase/src/bin/minase/zero_selfplay/output.rs`：`Counts::add`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GH21-A1 | `crates/minase/src/bin/minase/zero_selfplay/game.rs::PlayingGame::new` | 校正局の周期を1、11、21から10、20へずらす。 | [GH21-A1.patch](patches/GH21-A1.patch) | `crates/minase/src/bin/minase/zero_selfplay/game/tests.rs::resignation_calibration_is_selected_by_game_number` | 実対局、探索器、ネット、子プロセス、実ファイル | 検出（`zero_selfplay::game::tests::every_tenth_game_disables_resignation_and_other_games_resign_at_ply_ten`、`zero_selfplay::game::tests::missing_side_in_calibration_is_a_typed_error`、`zero_selfplay::game::tests::calibration_uses_each_sides_minimum_including_the_first_ten_positions`、`zero_selfplay::tests::all_searches_and_resignations_are_recorded_in_one_training_file_per_chunk`） | 
 | GH21-A2 | `crates/minase/src/bin/minase/zero_selfplay/game.rs::should_resign` | 10手に達した直後はまだ投了しない境界に変える。 | [GH21-A2.patch](patches/GH21-A2.patch) | `crates/minase/src/bin/minase/zero_selfplay/game/tests.rs::resignation_obeys_ply_threshold_and_approximation_boundaries` | 実対局、探索器、ネット、子プロセス、実ファイル | 検出（`zero_selfplay::game::tests::resignation_obeys_ply_threshold_and_approximation_boundaries`、`zero_selfplay::game::tests::every_tenth_game_disables_resignation_and_other_games_resign_at_ply_ten`、`zero_selfplay::tests::all_searches_and_resignations_are_recorded_in_one_training_file_per_chunk`） | 
 | GH21-A3 | `crates/minase/src/bin/minase/zero_selfplay/game.rs::should_resign` | 評価値と閾値が同じときも投了する。 | [GH21-A3.patch](patches/GH21-A3.patch) | `crates/minase/src/bin/minase/zero_selfplay/game/tests.rs::resignation_obeys_ply_threshold_and_approximation_boundaries` | 実対局、探索器、ネット、子プロセス、実ファイル | 検出（`zero_selfplay::game::tests::resignation_obeys_ply_threshold_and_approximation_boundaries`） | 
 | GH21-A4 | `crates/minase/src/bin/minase/zero_selfplay/game.rs::PlayingGame::advance` | 校正で色ごとの最小値ではなく最大値を保存する。 | [GH21-A4.patch](patches/GH21-A4.patch) | `crates/minase/src/bin/minase/zero_selfplay/game/tests.rs::calibration_uses_each_sides_minimum_including_the_first_ten_positions` | 実対局、探索器、ネット、子プロセス、実ファイル | 検出（`zero_selfplay::game::tests::calibration_uses_each_sides_minimum_including_the_first_ten_positions`） | 
 | GH21-A5 | `crates/minase/src/bin/minase/zero_selfplay/output.rs::Counts::add` | 塊の件数は足すが、校正局の記録を全体集計へ渡さない。 | [GH21-A5.patch](patches/GH21-A5.patch) | `crates/minase/src/bin/minase/zero_selfplay/tests.rs::calibration_and_regular_chunk_counts_are_combined` | 実対局、探索器、ネット、子プロセス | 検出（`zero_selfplay::tests::all_searches_and_resignations_are_recorded_in_one_training_file_per_chunk`） | 
 | GH21-B1 | `crates/minase/src/bin/minase/zero_selfplay/game.rs::PlayingGame::advance` | 投了時のエントリにも探索で選んだ着手を書き込む。 | [GH21-B1.patch](patches/GH21-B1.patch) | `crates/minase/src/bin/minase/zero_selfplay/tests.rs::generated_resignation_does_not_record_a_played_move` | 実ネット、外部エンジン、複数局 | 検出（`zero_selfplay::game::tests::every_tenth_game_disables_resignation_and_other_games_resign_at_ply_ten`、`zero_selfplay::tests::all_searches_and_resignations_are_recorded_in_one_training_file_per_chunk`） | 
 | GH21-B2 | `crates/minase/src/bin/minase/zero_selfplay/game.rs::PlayingGame::finish` | 投了ではない終局から着手も探索値もない終端エントリを落とす。 | [GH21-B2.patch](patches/GH21-B2.patch) | `crates/minase/src/bin/minase/zero_selfplay/tests.rs::generated_calibration_continues_then_records_a_terminal_entry` | 実ネット、外部エンジン、複数局 | 検出（`zero_selfplay::game::tests::a_searched_move_can_end_in_a_mate_in_three_win_for_the_next_side`、`zero_selfplay::game::tests::every_tenth_game_disables_resignation_and_other_games_resign_at_ply_ten`、`zero_selfplay::game::tests::calibration_uses_each_sides_minimum_including_the_first_ten_positions`、`zero_selfplay::game::tests::proven_root_stops_before_budget_and_terminal_move_has_an_unsearched_last_entry`、`zero_selfplay::tests::all_searches_and_resignations_are_recorded_in_one_training_file_per_chunk`） | 

## GH23

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase/src/bin/minase/lishogi_import/validation/tests.rs`：`failed_report_creation_removes_the_new_mnsd`、`invalid_input_has_the_specific_cause_and_line_number`
- `crates/minase/tests/lishogi_validation.rs`：`existing_output_or_report_is_preserved_without_creating_the_other`、`invalid_input_contract_reports_line_and_removes_output`、`real_games_round_trip_with_lishogi_headers_moves_and_terminal_entries`、`replay_exclusions_keep_input_order_and_accepted_numbers_have_no_gaps`

判断のある段と、配線を確認した段：
- `crates/minase/src/bin/minase/lishogi_import/validation.rs`：`recorded_result`、`replay`、`run`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GH23-A1 | `crates/minase/src/bin/minase/lishogi_import/validation.rs::recorded_result` | initialSfenが存在する行の拒否を省略する。 | [GH23-A1.patch](patches/GH23-A1.patch) | `crates/minase/src/bin/minase/lishogi_import/validation/tests.rs::input_contract_reports_the_specific_field_and_line` | 実対局、探索器、ネット、子プロセス、実ファイル | 検出（`lishogi_import::validation::tests::invalid_input_has_the_specific_cause_and_line_number`、`invalid_input_contract_reports_line_and_removes_output`） | 
 | GH23-A2 | `crates/minase/src/bin/minase/lishogi_import/validation.rs::recorded_result` | 不明な終局理由をStatusとして拒否せず、Winnerに分類する。 | [GH23-A2.patch](patches/GH23-A2.patch) | `crates/minase/src/bin/minase/lishogi_import/validation/tests.rs::input_contract_reports_the_specific_field_and_line` | 実対局、探索器、ネット、子プロセス、実ファイル | 検出（`lishogi_import::validation::tests::invalid_input_has_the_specific_cause_and_line_number`） | 
 | GH23-A3 | `crates/minase/src/bin/minase/lishogi_import/validation.rs::replay` | 投了以外の終局は勝者と理由を照合する代わりに、終局していれば受理する。 | [GH23-A3.patch](patches/GH23-A3.patch) | `crates/minase/src/bin/minase/lishogi_import/validation/tests.rs::replayed_result_matches_winner_reason_and_resignation` | 実対局、探索器、ネット、子プロセス | 検出（`replay_exclusions_keep_input_order_and_accepted_numbers_have_no_gaps`） | 
 | GH23-A4 | `crates/minase/src/bin/minase/lishogi_import/validation.rs::run` | 重複IDを検出しても拒否せず、2行目を続けて処理する。 | [GH23-A4.patch](patches/GH23-A4.patch) | `crates/minase/src/bin/minase/lishogi_import/validation/tests.rs::duplicate_id_in_two_rows_reports_the_second_line` | 実探索、ネット、実寸の棋譜 | 検出（`lishogi_import::validation::tests::invalid_input_has_the_specific_cause_and_line_number`） | 
 | GH23-A5 | `crates/minase/src/bin/minase/lishogi_import/validation.rs::recorded_result` | 勝者の欠落または不正値をWinnerではなくStatusに分類する。 | [GH23-A5.patch](patches/GH23-A5.patch) | `crates/minase/src/bin/minase/lishogi_import/validation/tests.rs::input_contract_reports_the_specific_field_and_line` | 実対局、探索器、ネット、子プロセス、実ファイル | 検出（`lishogi_import::validation::tests::invalid_input_has_the_specific_cause_and_line_number`） | 
 | GH23-B1 | `crates/minase/src/bin/minase/lishogi_import/validation.rs::run` | 受理した件数から連番を作る代わりに、入力行番号を使って除外後に欠番を作る。 | [GH23-B1.patch](patches/GH23-B1.patch) | `crates/minase/tests/lishogi_validation.rs::two_accepted_games_keep_order_and_have_no_gap_after_exclusion` | 実探索、ネット、実寸の棋譜 | 検出（`replay_exclusions_keep_input_order_and_accepted_numbers_have_no_gaps`） | 
 | GH23-B2 | `crates/minase/src/bin/minase/lishogi_import/validation.rs::replay` | 終局を越えて残った手を専用の理由に分類せず、違法手として報告する。 | [GH23-B2.patch](patches/GH23-B2.patch) | `crates/minase/tests/lishogi_validation.rs::actual_replay_distinguishes_illegal_moves_from_moves_after_game_end` | 実探索、ネット、同じ棋譜の繰り返し再生 | 検出（`replay_exclusions_keep_input_order_and_accepted_numbers_have_no_gaps`） | 
 | GH23-B3 | `crates/minase/src/bin/minase/lishogi_import/validation.rs::run` | 入力拒否または報告失敗後に作成済みMNSDを削除しない。 | [GH23-B3.patch](patches/GH23-B3.patch) | `crates/minase/tests/lishogi_validation.rs::invalid_input_contract_reports_line_and_removes_output` | 実探索、ネット、実寸の棋譜 | 検出（`lishogi_import::validation::tests::invalid_input_has_the_specific_cause_and_line_number`、`lishogi_import::validation::tests::failed_report_creation_removes_the_new_mnsd`、`invalid_input_contract_reports_line_and_removes_output`） | 

## GH24

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase/src/bin/minase/spsa_runner/tests.rs`：`apply_accepts_a_table_range_containing_the_session_range`、`apply_changes_only_default_literals_and_preserves_all_session_files`、`apply_parses_actual_search_parameter_table_and_valid_defaults`、`apply_preserves_indentation_trailing_space_and_crlf`、`apply_preserves_source_and_existing_temporary_file_on_write_failure`、`apply_rejects_invalid_tables_without_writing`、`apply_rejects_unrecognized_table_lines_without_writing`、`apply_reports_and_preserves_parameters_not_in_session`、`apply_rounds_half_values_away_from_zero_including_negative_values`

判断のある段と、配線を確認した段：
- `crates/minase/src/bin/minase/spsa_runner/apply.rs`：`apply`、`declaration`、`parse_table`、`replace_source`、`replacements`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GH24-A1 | `crates/minase/src/bin/minase/spsa_runner/apply.rs::parse_table` | parameters!呼び出しの個数の上限を外し、複数あれば最初の表を採る。 | [GH24-A1.patch](patches/GH24-A1.patch) | `crates/minase/src/bin/minase/spsa_runner/apply.rs::table_requires_exactly_one_complete_invocation` | 実対局、探索器、ネット、子プロセス、実ファイル | 検出（`spsa_runner::tests::apply_rejects_invalid_tables_without_writing`） | 
 | GH24-A2 | `crates/minase/src/bin/minase/spsa_runner/apply.rs::parse_table` | 同じ係数名が再出現しても拒否しない。 | [GH24-A2.patch](patches/GH24-A2.patch) | `crates/minase/src/bin/minase/spsa_runner/apply.rs::table_rejects_duplicate_parameter_names` | 実対局、探索器、ネット、子プロセス、実ファイル | 検出（`spsa_runner::tests::apply_rejects_invalid_tables_without_writing`） | 
 | GH24-A3 | `crates/minase/src/bin/minase/spsa_runner/apply.rs::declaration` | 宣言の終端のセミコロンより後ろにコメントがあっても無視して受理する。 | [GH24-A3.patch](patches/GH24-A3.patch) | `crates/minase/src/bin/minase/spsa_runner/apply.rs::invalid_table_lines_report_their_line_and_text` | 実対局、探索器、ネット、子プロセス、実ファイル | 検出（`spsa_runner::tests::apply_rejects_unrecognized_table_lines_without_writing`） | 
 | GH24-A4 | `crates/minase/src/bin/minase/spsa_runner/apply.rs::replacements` | 表とセッションの下限が等しいときも範囲不一致とする。 | [GH24-A4.patch](patches/GH24-A4.patch) | `crates/minase/src/bin/minase/spsa_runner/apply.rs::table_bounds_may_equal_or_contain_session_bounds` | 実対局、探索器、ネット、子プロセス、実ファイル | 検出（`spsa_runner::tests::apply_changes_only_default_literals_and_preserves_all_session_files`、`spsa_runner::tests::apply_preserves_source_and_existing_temporary_file_on_write_failure`、`spsa_runner::tests::apply_preserves_indentation_trailing_space_and_crlf`、`spsa_runner::tests::apply_reports_and_preserves_parameters_not_in_session`、`spsa_runner::tests::apply_rejects_invalid_tables_without_writing`、`spsa_runner::tests::apply_rounds_half_values_away_from_zero_including_negative_values`） | 
 | GH24-A5 | `crates/minase/src/bin/minase/spsa_runner/apply.rs::replacements` | 開始値の比較に整数へ丸めたセッションの値を使い、小数の不一致を見落とす。 | [GH24-A5.patch](patches/GH24-A5.patch) | `crates/minase/src/bin/minase/spsa_runner/apply.rs::table_start_matches_session_before_rounding` | 実対局、探索器、ネット、子プロセス、実ファイル | 検出（`spsa_runner::tests::apply_rejects_invalid_tables_without_writing`） | 
 | GH24-B1 | `crates/minase/src/bin/minase/spsa_runner/apply.rs::apply` | 表の拒否を返すが、その前にソースの末尾の空白と改行を除いて書き戻す。 | [GH24-B1.patch](patches/GH24-B1.patch) | `crates/minase/src/bin/minase/spsa_runner/tests.rs::rejected_table_leaves_source_bytes_unchanged` | 実対局、実エンジン、文法の全例の分の実セッション | 検出（`spsa_runner::tests::apply_rejects_unrecognized_table_lines_without_writing`、`spsa_runner::tests::apply_rejects_invalid_tables_without_writing`） | 
 | GH24-B2 | `crates/minase/src/bin/minase/spsa_runner/apply.rs::replace_source` | 既存の一時ファイルとの衝突を拒否する代わりに、そのファイルを切り詰めて書く。 | [GH24-B2.patch](patches/GH24-B2.patch) | `crates/minase/src/bin/minase/spsa_runner/tests.rs::apply_preserves_source_and_existing_temporary_file_on_write_failure` | 実エンジン、探索用の表、実対局 | 検出（`spsa_runner::tests::apply_preserves_source_and_existing_temporary_file_on_write_failure`） | 

## GH25

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase/src/bin/minase/spsa_runner/tests.rs`：`resume_accepts_rebuilt_commit_and_notifies_only_on_digest_change`、`resume_commit_identity_includes_hash_arguments_and_working_directory`、`resume_rejects_changed_engine_hash_and_working_directory_without_appending`

判断のある段と、配線を確認した段：
- `crates/minase/src/bin/minase/spsa_runner/engine.rs`：`check_engine_identity`、`restore_engine`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GH25-A1 | `crates/minase/src/bin/minase/spsa_runner/engine.rs::check_engine_identity` | コミット指定でも、開始時とは異なる実体のSHAなら同一のコミットを拒否する。 | [GH25-A1.patch](patches/GH25-A1.patch) | `crates/minase/src/bin/minase/spsa_runner/tests.rs::restored_commit_identity_does_not_require_the_same_binary_digest` | 実対局、探索器、ネット、子プロセス、実ファイル | 検出（`spsa_runner::tests::resume_accepts_rebuilt_commit_and_notifies_only_on_digest_change`） | 
 | GH25-A2 | `crates/minase/src/bin/minase/spsa_runner/engine.rs::check_engine_identity` | コミットの実体を照合するとき、起動引数を比較しない。 | [GH25-A2.patch](patches/GH25-A2.patch) | `crates/minase/src/bin/minase/spsa_runner/tests.rs::resume_commit_identity_includes_hash_arguments_and_working_directory` | 実対局、探索器、ネット、子プロセス、実ファイル | 検出（`spsa_runner::tests::resume_commit_identity_includes_hash_arguments_and_working_directory`） | 
 | GH25-A3 | `crates/minase/src/bin/minase/spsa_runner/engine.rs::restore_engine` | 開始時のSHAではなく保存したコミット識別子のSHAと照合し、通知するかを決める。 | [GH25-A3.patch](patches/GH25-A3.patch) | `crates/minase/src/bin/minase/spsa_runner/tests.rs::rebuilt_commit_notice_depends_on_session_start_digest` | 実対局、探索器、ネット、子プロセス、実ファイル | 検出（`spsa_runner::tests::resume_accepts_rebuilt_commit_and_notifies_only_on_digest_change`） | 
 | GH25-B1 | `crates/minase/src/bin/minase/spsa_runner/engine.rs::restore_engine` | 開始時のSHAが一致していても、保存した識別子内のSHAだけが異なれば通知する。 | [GH25-B1.patch](patches/GH25-B1.patch) | `crates/minase/src/bin/minase/spsa_runner/tests.rs::rebuilt_commit_notice_depends_on_session_start_digest` | 実対局、探索器、ネット、子プロセス、実ファイル | 生存 | 
 | GH25-B2 | `crates/minase/src/bin/minase/spsa_runner/engine.rs::restore_engine` | 再ビルドを受理するが、実復元から通知を出さない。 | [GH25-B2.patch](patches/GH25-B2.patch) | `crates/minase/src/bin/minase/spsa_runner/tests.rs::cached_rebuilt_commit_emits_notice_on_stderr` | ビルド、実エンジン、実対局 | 検出（`spsa_runner::tests::resume_accepts_rebuilt_commit_and_notifies_only_on_digest_change`） | 

## GH26

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase/src/bin/minase/match_runner/summary.rs`：`recorded_gsprt_hypotheses_and_error_rates_control_statistics`
- `crates/minase/src/harness/engine/tests.rs`：`absent_illegal_and_terminal_predictions_do_not_start_ponder`、`both_engines_ponder_hit_and_stop_on_resignation`、`predictions_are_saved_when_ponder_is_disabled`
- `crates/minase/tests/match_runner.rs`：`gsprt_records_hypotheses_and_uses_them_for_each_llr`、`gsprt_resume_checks_only_explicit_hypotheses_without_changing_saved_conditions`、`ponder_resume_replays_all_counts`、`resume_records_only_invocations_that_execute_games`、`resume_uses_recorded_hypotheses_and_restores_command_defaults`

判断のある段と、配線を確認した段：
- `crates/minase/src/bin/minase/match_runner/manifest.rs`：`run_manifest`
- `crates/minase/src/bin/minase/match_runner/mod.rs`：`main`
- `crates/minase/src/bin/minase/match_runner/replay.rs`：`ponder_summary`
- `crates/minase/src/bin/minase/match_runner/summary.rs`：`ManifestMode::llr`、`integrate_pair_statistics`
- `crates/minase/src/harness/ponder_stats.rs`：`count_ponder_game`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GH26-A1 | `crates/minase/src/bin/minase/match_runner/replay.rs::ponder_summary` | 保存済み記録を再生するとき先頭の確定ペアを集計から外す。 | [GH26-A1.patch](patches/GH26-A1.patch) | `crates/minase/src/bin/minase/match_runner/replay/tests.rs::ponder_summary_includes_pre_resume_pairs` | 実対局、探索器、ネット、子プロセス | 検出（`ponder_resume_replays_all_counts`） | 
 | GH26-A2 | `crates/minase/src/bin/minase/match_runner/summary.rs::ManifestMode::llr` | 度数と保存済み仮説を使う代わりに、仮説を0と10に固定する。 | [GH26-A2.patch](patches/GH26-A2.patch) | `crates/minase/src/bin/minase/match_runner/summary.rs::completed_pairs_use_recorded_hypotheses_for_each_llr` | 実対局、探索器、ネット、子プロセス、実ファイル | 検出（`gsprt_records_hypotheses_and_uses_them_for_each_llr`、`resume_uses_recorded_hypotheses_and_restores_command_defaults`、`match_runner::summary::tests::recorded_gsprt_hypotheses_and_error_rates_control_statistics`） | 
 | GH26-A3 | `crates/minase/src/bin/minase/match_runner/mod.rs::main` | 実行する対局がない場合でも、再開の履歴の記録を始める。 | [GH26-A3.patch](patches/GH26-A3.patch) | `crates/minase/tests/match_runner.rs::resume_records_only_invocations_that_execute_games` | 実エンジン、探索用の表、既存ペアの再対局 | 検出（`gsprt_resume_checks_only_explicit_hypotheses_without_changing_saved_conditions`、`resume_records_only_invocations_that_execute_games`、`resume_uses_recorded_hypotheses_and_restores_command_defaults`） | 
 | GH26-B1 | `crates/minase/src/harness/ponder_stats.rs::count_ponder_game` | 保存済みの予想手を数えるが的中を加算しない。 | [GH26-B1.patch](patches/GH26-B1.patch) | `crates/minase/src/bin/minase/match_runner/replay/tests.rs::saved_ponder_predictions_and_hits_are_counted_for_each_side` | 実対局、探索器、ネット、子プロセス | 検出（`harness::engine::tests::both_engines_ponder_hit_and_stop_on_resignation`） | 
 | GH26-B2 | `crates/minase/src/bin/minase/match_runner/summary.rs::integrate_pair_statistics` | 取り込み後のGSPRTの中間行を出さず、最終集計だけ出す。 | [GH26-B2.patch](patches/GH26-B2.patch) | `crates/minase/tests/match_runner.rs::non_default_hypotheses_reach_manifest_and_statistics_output` | 実エンジン、探索用の表、実対局 | 検出（`gsprt_records_hypotheses_and_uses_them_for_each_llr`） | 
 | GH26-B3 | `crates/minase/src/bin/minase/match_runner/manifest.rs::run_manifest` | コマンドから渡された仮説をmanifestで既定値0と10に戻す。 | [GH26-B3.patch](patches/GH26-B3.patch) | `crates/minase/tests/match_runner.rs::non_default_hypotheses_reach_manifest_and_statistics_output` | 実エンジン、探索用の表、実対局 | 検出（`gsprt_records_hypotheses_and_uses_them_for_each_llr`） | 

## GH27

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase/src/bin/minase/match_report/report.rs`：`report_rejects_old_versions_before_decoding_new_fields`
- `crates/minase/src/bin/minase/match_runner/storage.rs`：`ponder_manifest_and_prediction_fields_are_required`、`resume_rejects_old_versions_before_decoding_new_fields_without_writes`
- `crates/minase/tests/match_runner.rs`：`old_manifests_and_missing_engine_fields_are_rejected_without_writes`

判断のある段と、配線を確認した段：
- `crates/minase/src/bin/minase/match_report/report.rs`：`report`
- `crates/minase/src/bin/minase/match_runner/storage.rs`：`RunStore::resume`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GH27-A1 | `crates/minase/src/bin/minase/match_runner/storage.rs::RunStore::resume` | 再開側は版7を現行版同様に扱い、新しい欄を調べる前に拒否しない。 | [GH27-A1.patch](patches/GH27-A1.patch) | `crates/minase/src/bin/minase/match_runner/storage.rs::resume_rejects_old_versions_before_decoding_new_fields_without_writes` | 実対局、探索器、ネット、子プロセス | 検出（`old_manifests_and_missing_engine_fields_are_rejected_without_writes`、`match_runner::storage::tests::resume_rejects_old_versions_before_decoding_new_fields_without_writes`） | 
 | GH27-A2 | `crates/minase/src/bin/minase/match_report/report.rs::report` | 報告側は版7を現行版同様に扱い、新しい欄を調べる前に拒否しない。 | [GH27-A2.patch](patches/GH27-A2.patch) | `crates/minase/src/bin/minase/match_report/report.rs::report_rejects_old_versions_before_decoding_new_fields` | 実対局、探索器、ネット、子プロセス | 検出（`old_manifests_and_missing_engine_fields_are_rejected_without_writes`、`match_report::report::tests::report_rejects_old_versions_before_decoding_new_fields`） | 
 | GH27-A3 | `crates/minase/src/bin/minase/match_runner/storage.rs::RunStore::resume` | 現行版で候補のoptionsが欠けていれば、空の配列を補う。 | [GH27-A3.patch](patches/GH27-A3.patch) | `crates/minase/src/bin/minase/match_runner/storage.rs::resume_rejects_missing_required_engine_fields` | 実対局、探索器、ネット、子プロセス | 検出（`old_manifests_and_missing_engine_fields_are_rejected_without_writes`） | 
 | GH27-A4 | `crates/minase/src/bin/minase/match_report/report.rs::report` | 現行版で基準のnetwork_sha256が欠けていれば、nullを補う。 | [GH27-A4.patch](patches/GH27-A4.patch) | `crates/minase/src/bin/minase/match_report/report.rs::report_rejects_missing_required_engine_fields` | 実対局、探索器、ネット、子プロセス | 検出（`old_manifests_and_missing_engine_fields_are_rejected_without_writes`） | 
 | GH27-B1 | `crates/minase/src/bin/minase/match_runner/storage.rs::RunStore::resume` | 旧版を拒否するが、拒否前にsummary.jsonを空にする。 | [GH27-B1.patch](patches/GH27-B1.patch) | `crates/minase/tests/match_runner.rs::resume_cli_rejects_invalid_manifest_without_writes` | 実エンジン、探索用の表、実対局 | 検出（`old_manifests_and_missing_engine_fields_are_rejected_without_writes`、`match_runner::storage::tests::resume_rejects_old_versions_before_decoding_new_fields_without_writes`） | 
 | GH27-B2 | `crates/minase/src/bin/minase/match_report/report.rs::report` | 報告が旧版を拒否するが、拒否前にsummary.jsonを空にする。 | [GH27-B2.patch](patches/GH27-B2.patch) | `crates/minase/tests/match_runner.rs::report_cli_rejects_invalid_manifest_without_writes` | 実エンジン、探索用の表、実対局 | 検出（`old_manifests_and_missing_engine_fields_are_rejected_without_writes`） | 

## GC24

対象のテストと同じ判断を確かめた追加テスト：
- `scripts/lishogi/test_select_validation_games.py`：`SelectionTests.test_all_ten_filters_and_first_reason_priority`、`SelectionTests.test_bot_accounts_apply_before_and_after_titles_without_changing_priority`、`SelectionTests.test_cap_follows_seeded_id_order_for_both_players`、`SelectionTests.test_duplicate_game_id_and_invalid_user_id_are_errors_even_on_excluded_rows`、`SelectionTests.test_empty_game_id_or_game_id_with_whitespace_is_an_input_error`、`SelectionTests.test_empty_input_has_zero_counts_and_a_hash`、`SelectionTests.test_existing_output_or_report_is_unchanged`、`SelectionTests.test_failed_report_creation_removes_created_output`、`SelectionTests.test_final_line_without_lf_is_an_input_error_even_if_excluded`、`SelectionTests.test_game_ids_allow_characters_outside_unicode_white_space`、`SelectionTests.test_i32_rating_boundaries_are_valid_input`、`SelectionTests.test_invalid_json_and_missing_arguments_report_one_line`、`SelectionTests.test_invalid_rating_is_checked_before_exclusion`、`SelectionTests.test_missing_and_null_players_ratings_and_ai_precedence`、`SelectionTests.test_non_integer_and_out_of_i32_range_ratings_are_input_errors`、`SelectionTests.test_original_bytes_sorted_output_and_every_report_field`

判断のある段と、配線を確認した段：
- `scripts/lishogi/select_validation_games.py`：`exclusion`、`read_players`、`select_games`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GC24-A1 | `scripts/lishogi/select_validation_games.py::exclusion` | 1600点ちょうどを合格から除く。 | [GC24-A1.patch](patches/GC24-A1.patch) | `scripts/lishogi/test_select_validation_games.py::test_exclusion_uses_inclusive_minimum_rating_and_plies` | 実対局、探索器、ネット、子プロセス、実ファイル | 検出（`SelectionTests.test_all_ten_filters_and_first_reason_priority`、`SelectionTests.test_bot_accounts_apply_before_and_after_titles_without_changing_priority`、`SelectionTests.test_cap_follows_seeded_id_order_for_both_players`、`SelectionTests.test_game_ids_allow_characters_outside_unicode_white_space`、`SelectionTests.test_original_bytes_sorted_output_and_every_report_field`） | 
 | GC24-A2 | `scripts/lishogi/select_validation_games.py::exclusion` | 40手ちょうどを合格から除く。 | [GC24-A2.patch](patches/GC24-A2.patch) | `scripts/lishogi/test_select_validation_games.py::test_exclusion_uses_inclusive_minimum_rating_and_plies` | 実対局、探索器、ネット、子プロセス、実ファイル | 検出（`SelectionTests.test_bot_accounts_apply_before_and_after_titles_without_changing_priority`、`SelectionTests.test_cap_follows_seeded_id_order_for_both_players`、`SelectionTests.test_game_ids_allow_characters_outside_unicode_white_space`、`SelectionTests.test_i32_rating_boundaries_are_valid_input`、`SelectionTests.test_original_bytes_sorted_output_and_every_report_field`） | 
 | GC24-A3 | `scripts/lishogi/select_validation_games.py::exclusion` | AIと匿名が同時に当てはまる場合に、匿名を先に報告する。 | [GC24-A3.patch](patches/GC24-A3.patch) | `scripts/lishogi/test_select_validation_games.py::test_exclusion_preserves_first_reason_and_null_precedence` | 実対局、探索器、ネット、子プロセス、実ファイル | 検出（`SelectionTests.test_missing_and_null_players_ratings_and_ai_precedence`） | 
 | GC24-A4 | `scripts/lishogi/select_validation_games.py::read_players` | i32の最大値を範囲外とする。 | [GC24-A4.patch](patches/GC24-A4.patch) | `scripts/lishogi/test_select_validation_games.py::test_i32_rating_boundaries_are_valid_input` | 大きなNDJSON、子プロセス | 検出（`SelectionTests.test_i32_rating_boundaries_are_valid_input`） | 
 | GC24-B1 | `scripts/lishogi/select_validation_games.py::select_games` | 各行を選別するとき、その行までに判明したBOTだけを使う。 | [GC24-B1.patch](patches/GC24-B1.patch) | `scripts/lishogi/test_select_validation_games.py::test_cli_reports_first_reason_and_detects_bots_from_later_rows` | 実棋譜、大きなNDJSON、行ごとの子プロセス | 検出（`SelectionTests.test_bot_accounts_apply_before_and_after_titles_without_changing_priority`） | 
 | GC24-B2 | `scripts/lishogi/select_validation_games.py::select_games` | 採用した行の原文を保存せず、JSONに再符号化して保存する。 | [GC24-B2.patch](patches/GC24-B2.patch) | `scripts/lishogi/test_select_validation_games.py::test_original_bytes_sorted_output_and_every_report_field` | 実棋譜、大きなNDJSON、子プロセス | 検出（`SelectionTests.test_game_ids_allow_characters_outside_unicode_white_space`、`SelectionTests.test_original_bytes_sorted_output_and_every_report_field`） | 
 | GC24-B3 | `scripts/lishogi/select_validation_games.py::select_games` | 選別結果の出力先が既にあれば、拒否する前に中身を消す。 | [GC24-B3.patch](patches/GC24-B3.patch) | `scripts/lishogi/test_select_validation_games.py::test_existing_output_or_report_is_unchanged` | 実棋譜、大きなNDJSON | 検出（`SelectionTests.test_existing_output_or_report_is_unchanged`） | 
