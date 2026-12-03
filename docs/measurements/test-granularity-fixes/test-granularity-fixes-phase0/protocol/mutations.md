# フェーズ0の変異一覧：プロトコルのセッションと診断

基点は `e473d33598004e6c7a6b712c8da182543a5bf01c`。範囲はGP01、GP02、GH01〜GH14、GS05、GS13、GS14、GS15、GS19、GS24の22候補。
パッチは基点用であり、フェーズ1のコードへは置き換えの意味を保って当て直す。
適用不可の `.patch` には無変更の理由を記録した。差分としては適用しない。
実行方法、判定方法、測定外の事項は [README.md](README.md) を参照。

## 候補別の集計

| 候補 | 組A | 組B | 検出 | 生存 | 適用不可 | 未判定 |
|---|---:|---:|---:|---:|---:|---:|
| GP01 | 4 | 2 | 4 | 2 | 0 | 0 |
| GP02 | 2 | 2 | 2 | 2 | 0 | 0 |
| GH01 | 7 | 1 | 8 | 0 | 0 | 0 |
| GH02 | 4 | 1 | 5 | 0 | 0 | 0 |
| GH03 | 3 | 1 | 4 | 0 | 0 | 0 |
| GH04 | 6 | 3 | 8 | 0 | 1 | 0 |
| GH05 | 4 | 6 | 6 | 1 | 3 | 0 |
| GH06 | 2 | 2 | 3 | 0 | 1 | 0 |
| GH07 | 3 | 1 | 3 | 1 | 0 | 0 |
| GH08 | 4 | 1 | 4 | 1 | 0 | 0 |
| GH09 | 4 | 2 | 6 | 0 | 0 | 0 |
| GH10 | 1 | 3 | 3 | 1 | 0 | 0 |
| GH11 | 1 | 3 | 3 | 1 | 0 | 0 |
| GH12 | 3 | 2 | 3 | 2 | 0 | 0 |
| GH13 | 3 | 2 | 5 | 0 | 0 | 0 |
| GH14 | 1 | 2 | 1 | 2 | 0 | 0 |
| GS05 | 2 | 2 | 4 | 0 | 0 | 0 |
| GS13 | 3 | 1 | 4 | 0 | 0 | 0 |
| GS14 | 2 | 2 | 4 | 0 | 0 | 0 |
| GS15 | 3 | 2 | 4 | 1 | 0 | 0 |
| GS19 | 2 | 2 | 3 | 0 | 1 | 0 |
| GS24 | 2 | 2 | 4 | 0 | 0 | 0 |
| 合計 | 66 | 45 | 91 | 14 | 6 | 0 |

## GP01

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase/src/protocol/usi.rs`：`threads_accepts_boundaries_and_rejects_invalid_values`
- `crates/minase/src/protocol/cecp.rs`：`cores_accepts_boundaries_and_rejects_invalid_values`
- `crates/minase/src/protocol/usi/local/tests.rs`：`local_options_use_configured_declarations_and_reject_undeclared_options`
- `crates/minase/src/search/searcher.rs`：`alpha_beta_options_reject_unknown_names_and_out_of_range_values`、`search_options_reject_wrong_value_kinds_without_panicking`

判断のある段と、配線を確認した段：
- `crates/minase/src/protocol/usi.rs`：`UsiProtocol::handle_setoption`、`parse_spin`
- `crates/minase/src/protocol/cecp.rs`：`parse_cores`
- `crates/minase/src/search/alphabeta/engine.rs`：`Engine::options`、`Engine::set_option`
- `crates/minase/src/search/searcher.rs`：`SearchOption::validate`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GP01-A1 | `crates/minase/src/protocol/usi.rs::parse_spin` | 上限を含む整数範囲を、上限を含まない範囲に換える。 | [GP01-A1.patch](patches/GP01-A1.patch) | `crates/minase/src/protocol/usi.rs::threads_accepts_boundaries_and_rejects_invalid_values` | ネット、置換表、履歴の表、実探索、子プロセス | 検出（`protocol::usi::tests::threads_accepts_boundaries_and_rejects_invalid_values`） | 
 | GP01-A2 | `crates/minase/src/protocol/cecp.rs::parse_cores` | 256を含むCECPの検査を、256で拒否する検査に換える。 | [GP01-A2.patch](patches/GP01-A2.patch) | `crates/minase/src/protocol/cecp.rs::native_cecp_cores_256_reaches_the_searcher` | ネット、置換表、履歴の表、実探索、子プロセス | 検出（`protocol::cecp::tests::cores_accepts_boundaries_and_rejects_invalid_values`） | 
 | GP01-A3 | `crates/minase/src/protocol/usi.rs::UsiProtocol::handle_setoption` | 宣言名をASCIIの大小を無視して照合する代わりに、大小を区別する。 | [GP01-A3.patch](patches/GP01-A3.patch) | `crates/minase/src/protocol/usi.rs::threads_accepts_boundaries_and_rejects_invalid_values` | ネット、置換表、履歴の表、実探索、子プロセス | 検出（`protocol::usi::tests::threads_accepts_boundaries_and_rejects_invalid_values`） | 
 | GP01-A4 | `crates/minase/src/search/alphabeta/engine.rs::Engine::options` | ローカルにハッシュだけを宣言する代わりに、Threadsも宣言する。 | [GP01-A4.patch](patches/GP01-A4.patch) | `crates/minase/src/protocol/usi/local/tests.rs::local_options_use_configured_declarations_and_reject_undeclared_options` | ファイル由来のネット、既定容量の置換表、子プロセス | 検出（`protocol::usi::local::tests::local_options_use_configured_declarations_and_reject_undeclared_options`） | 
 | GP01-B1 | `crates/minase/src/search/alphabeta/engine.rs::Engine::set_option` | 検査済みの256をそのまま保存する代わりに、上限ちょうどのときだけ2を保存する。 | [GP01-B1.patch](patches/GP01-B1.patch) | `crates/minase/src/protocol/usi.rs::native_usi_threads_256_reaches_the_searcher` | ネット、置換表、履歴の表、実探索、子プロセス | 生存 | 
 | GP01-B2 | `crates/minase/src/search/searcher.rs::SearchOption::validate` | 型付きThreadsの上限256を受理する代わりに、値256だけを範囲外にする。 | [GP01-B2.patch](patches/GP01-B2.patch) | `crates/minase/src/search/searcher.rs::threads_declaration_accepts_exact_bounds` | ネット、置換表、履歴の表、実探索、子プロセス | 生存 | 

## GP02

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase/src/protocol/usi/tests/history.rs`：`history_carry_usi_clears_new_games_accepted_settings_and_changed_threads`、`history_carry_usi_preserves_rejected_settings_and_unchanged_threads`
- `crates/minase/src/protocol/cecp.rs`：`cores_accepts_boundaries_and_rejects_invalid_values`

判断のある段と、配線を確認した段：
- `crates/minase/src/search/alphabeta/engine.rs`：`Engine::set_option`
- `crates/minase/src/protocol/cecp.rs`：`CecpProtocol::handle_cores`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GP02-A1 | `crates/minase/src/search/alphabeta/engine.rs::Engine::set_option` | 人数を変更したときに履歴の表を新しい人数で作り直す処理を省く。 | [GP02-A1.patch](patches/GP02-A1.patch) | `crates/minase/src/protocol/usi/tests/history.rs::changed_usi_threads_rebuild_histories_but_keep_tt` | 比較用の履歴一式、既定容量の置換表、実探索、子プロセス | 検出（`protocol::usi::tests::history::history_carry_usi_preserves_rejected_settings_and_unchanged_threads`、`protocol::usi::tests::history::history_carry_usi_clears_new_games_accepted_settings_and_changed_threads`） | 
 | GP02-A2 | `crates/minase/src/search/alphabeta/engine.rs::Engine::set_option` | 同一人数を指定したら履歴を保つ代わりに、表を消す。 | [GP02-A2.patch](patches/GP02-A2.patch) | `crates/minase/src/protocol/usi/tests/history.rs::unchanged_and_rejected_usi_threads_keep_history_and_tt` | 比較用の履歴一式、既定容量の置換表、実探索、子プロセス | 検出（`protocol::usi::tests::history::history_carry_usi_preserves_rejected_settings_and_unchanged_threads`） | 
 | GP02-B1 | `crates/minase/src/protocol/cecp.rs::CecpProtocol::handle_cores` | 人数が変更されたときにCECPの置換表を消す処理を省く。 | [GP02-B1.patch](patches/GP02-B1.patch) | `crates/minase/src/protocol/cecp.rs::changed_cecp_cores_clear_tt_and_rebuild_history` | 比較用の履歴一式、既定容量の置換表、実探索、子プロセス | 生存 | 
 | GP02-B2 | `crates/minase/src/search/alphabeta/engine.rs::Engine::set_option` | USIの人数変更で置換表を保持する代わりに、既存の置換表も消す。 | [GP02-B2.patch](patches/GP02-B2.patch) | `crates/minase/src/protocol/usi/tests/history.rs::changed_usi_threads_rebuild_histories_but_keep_tt` | 比較用の履歴一式、既定容量の置換表、実探索、子プロセス | 生存 | 

## GH01

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase/src/harness/engine/probe.rs`：`probe_rejects_declarations_that_cannot_validate_the_requested_value`、`probe_validates_requested_values_against_usi_declarations`
- `crates/minase/tests/match_runner.rs`：`usi_option_probe_rejects_invalid_requests_before_initialization`

判断のある段と、配線を確認した段：
- `crates/minase/src/harness/engine/probe.rs`：`probe_engine_defaults`、`validate_usi_options`、`validate_usi_value`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GH01-A1 | `crates/minase/src/harness/engine/probe.rs::validate_usi_value` | spinの閉区間を、上限を除く半開区間に換える。 | [GH01-A1.patch](patches/GH01-A1.patch) | `crates/minase/src/harness/engine/probe.rs::usi_declaration_values_are_validated_by_type` | ネット、探索用の表、実探索、子プロセス | 検出（`harness::engine::probe::tests::probe_validates_requested_values_against_usi_declarations`） | 
 | GH01-A2 | `crates/minase/src/harness/engine/probe.rs::validate_usi_value` | 候補全体を照合する代わりに、comboの候補の先頭語だけを照合する。 | [GH01-A2.patch](patches/GH01-A2.patch) | `crates/minase/src/harness/engine/probe.rs::usi_declaration_values_are_validated_by_type` | ネット、探索用の表、実探索、子プロセス | 検出（`harness::engine::probe::tests::probe_validates_requested_values_against_usi_declarations`） | 
 | GH01-A3 | `crates/minase/src/harness/engine/probe.rs::validate_usi_value` | checkの真偽をUSIのリテラルで照合する代わりに、大小を区別せず照合する。 | [GH01-A3.patch](patches/GH01-A3.patch) | `crates/minase/src/harness/engine/probe.rs::usi_declaration_values_are_validated_by_type` | ネット、探索用の表、実探索、子プロセス | 検出（`harness::engine::probe::tests::probe_validates_requested_values_against_usi_declarations`） | 
 | GH01-A4 | `crates/minase/src/harness/engine/probe.rs::validate_usi_value` | 未対応型を拒否する代わりに、任意の値を受理する。 | [GH01-A4.patch](patches/GH01-A4.patch) | `crates/minase/src/harness/engine/probe.rs::usi_declaration_values_are_validated_by_type` | ネット、探索用の表、実探索、子プロセス | 検出（`harness::engine::probe::tests::probe_rejects_declarations_that_cannot_validate_the_requested_value`、`harness::engine::probe::tests::probe_validates_requested_values_against_usi_declarations`） | 
 | GH01-A5 | `crates/minase/src/harness/engine/probe.rs::validate_usi_value` | spinの非整数を拒否する代わりに、解析に失敗した値を最小値として受理する。 | [GH01-A5.patch](patches/GH01-A5.patch) | `crates/minase/src/harness/engine/probe.rs::usi_declaration_values_are_validated_by_type` | ネット、探索用の表、実探索、子プロセス | 検出（`harness::engine::probe::tests::probe_validates_requested_values_against_usi_declarations`） | 
 | GH01-A6 | `crates/minase/src/harness/engine/probe.rs::validate_usi_options` | 名前に空白を含む宣言名を全語で照合する代わりに、先頭語だけを照合する。 | [GH01-A6.patch](patches/GH01-A6.patch) | `crates/minase/src/harness/engine/probe.rs::usi_declaration_names_are_exact_and_unique` | ネット、探索用の表、実探索、子プロセス | 検出（`harness::engine::probe::tests::probe_validates_requested_values_against_usi_declarations`） | 
 | GH01-A7 | `crates/minase/src/harness/engine/probe.rs::validate_usi_options` | 同一名の宣言を重複として拒否する代わりに、最初の宣言を採る。 | [GH01-A7.patch](patches/GH01-A7.patch) | `crates/minase/src/harness/engine/probe.rs::usi_declaration_names_are_exact_and_unique` | ネット、探索用の表、実探索、子プロセス | 検出（`harness::engine::probe::tests::probe_rejects_declarations_that_cannot_validate_the_requested_value`） | 
 | GH01-B1 | `crates/minase/src/harness/engine/probe.rs::probe_engine_defaults` | 値の検査が成功してから初期化へ進む代わりに、検査前に設定とisreadyを送る。 | [GH01-B1.patch](patches/GH01-B1.patch) | `crates/minase/src/harness/engine/probe.rs::probe_does_not_initialize_after_invalid_options` | エンジンネット、探索用の表、実探索 | 検出（`usi_option_probe_rejects_invalid_requests_before_initialization`） | 

## GH02

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase/src/harness/engine/network_tests.rs`：`initialization_rejects_duplicate_and_malformed_checksums_including_uppercase`、`only_successful_readyok_can_mean_no_checksum_and_spsa_probe_stops_at_handshake`、`play_game_returns_network_errors_instead_of_forfeits_for_both_sides_and_null_changes`
- `crates/minase/src/bin/minase/match_runner/resume.rs`：`restore_requires_each_network_checksum_to_match_its_saved_value`

判断のある段と、配線を確認した段：
- `crates/minase/src/harness/engine/process.rs`：`EngineProcess::initialize_usi`、`EngineProcess::start`
- `crates/minase/src/bin/minase/match_runner/resume.rs`：`restore_player`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GH02-A1 | `crates/minase/src/harness/engine/process.rs::EngineProcess::initialize_usi` | 同じ値の再報告も重複として拒否する代わりに、最初と同一の報告は無視する。 | [GH02-A1.patch](patches/GH02-A1.patch) | `crates/minase/src/harness/engine/network_tests.rs::checksum_reporting_distinguishes_duplicate_and_invalid` | ネット、探索用の表、実探索、子プロセス | 検出（`harness::engine::network_tests::initialization_rejects_duplicate_and_malformed_checksums_including_uppercase`） | 
 | GH02-A2 | `crates/minase/src/harness/engine/process.rs::EngineProcess::initialize_usi` | 不正な検査和は型付き形式エラーになる代わりに、未報告として読み続ける。 | [GH02-A2.patch](patches/GH02-A2.patch) | `crates/minase/src/harness/engine/network_tests.rs::checksum_reporting_distinguishes_duplicate_and_invalid` | ネット、探索用の表、実探索、子プロセス | 検出（`harness::engine::network_tests::initialization_rejects_duplicate_and_malformed_checksums_including_uppercase`、`harness::engine::network_tests::play_game_returns_network_errors_instead_of_forfeits_for_both_sides_and_null_changes`） | 
 | GH02-A3 | `crates/minase/src/harness/engine/process.rs::EngineProcess::start` | 各局開始で報告値と保存値が一致しなければ拒否する代わりに、報告なしを常に許す。 | [GH02-A3.patch](patches/GH02-A3.patch) | `crates/minase/src/harness/engine/network_tests.rs::game_start_preserves_typed_network_error_and_engine_side` | エンジンネット、探索用の表、実探索 | 検出（`harness::engine::network_tests::play_game_returns_network_errors_instead_of_forfeits_for_both_sides_and_null_changes`） | 
 | GH02-A4 | `crates/minase/src/bin/minase/match_runner/resume.rs::restore_player` | 再開では報告値と保存値が一致しなければ拒否する代わりに、保存値がない場合は報告値を問わない。 | [GH02-A4.patch](patches/GH02-A4.patch) | `crates/minase/src/bin/minase/match_runner/resume.rs::resume_preserves_typed_network_error_and_engine_side` | エンジンネット、探索用の表、実探索 | 検出（`match_runner::resume::tests::restore_requires_each_network_checksum_to_match_its_saved_value`） | 
 | GH02-B1 | `crates/minase/src/harness/engine/process.rs::EngineProcess::initialize_usi` | 重複と形式エラーを区別する代わりに、重複行の値が不正なら形式エラーを優先する。 | [GH02-B1.patch](patches/GH02-B1.patch) | `crates/minase/src/harness/engine/network_tests.rs::checksum_reporting_distinguishes_duplicate_and_invalid` | ネット、探索用の表、実探索、子プロセス | 検出（`harness::engine::network_tests::initialization_rejects_duplicate_and_malformed_checksums_including_uppercase`） | 

## GH03

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase/src/harness/engine/tests.rs`：`cecp_initialization_sends_ruleset_only_when_declared`、`cecp_options_preflight_and_initialization_synchronize_before_returning`

判断のある段と、配線を確認した段：
- `crates/minase/src/harness/engine/cecp.rs`：`EngineProcess::read_cecp_features`
- `crates/minase/src/harness/engine/process.rs`：`EngineProcess::start`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GH03-A1 | `crates/minase/src/harness/engine/cecp.rs::EngineProcess::read_cecp_features` | option名は型指定の前を全語つなぐ代わりに、先頭語だけを採る。 | [GH03-A1.patch](patches/GH03-A1.patch) | `crates/minase/src/harness/engine/cecp.rs::feature_lines_preserve_full_option_names_and_done` | ネット、探索用の表、実探索、子プロセス | 検出（`harness::engine::tests::cecp_options_preflight_and_initialization_synchronize_before_returning`） | 
 | GH03-A2 | `crates/minase/src/harness/engine/process.rs::EngineProcess::start` | RuleSetの宣言があるときだけ送る代わりに、似た名前の宣言でも送る。 | [GH03-A2.patch](patches/GH03-A2.patch) | `crates/minase/src/harness/engine/tests.rs::cecp_initialization_sends_ruleset_only_when_declared` | エンジンネット、探索用の表、実探索 | 検出（`harness::engine::tests::cecp_initialization_sends_ruleset_only_when_declared`） | 
 | GH03-A3 | `crates/minase/src/harness/engine/process.rs::EngineProcess::start` | 宣言されたRuleSetをnewより前に送る代わりに、newの後に送る。 | [GH03-A3.patch](patches/GH03-A3.patch) | `crates/minase/src/harness/engine/tests.rs::cecp_initialization_sends_ruleset_only_when_declared` | エンジンネット、探索用の表、実探索 | 検出（`harness::engine::tests::cecp_initialization_sends_ruleset_only_when_declared`） | 
 | GH03-B1 | `crates/minase/src/harness/engine/cecp.rs::EngineProcess::read_cecp_features` | done=1がある行の末尾まで読む代わりに、done=1の直後で打ち切る。 | [GH03-B1.patch](patches/GH03-B1.patch) | `crates/minase/src/harness/engine/cecp.rs::feature_lines_preserve_full_option_names_and_done` | ネット、探索用の表、実探索、子プロセス | 検出（`harness::engine::tests::cecp_initialization_sends_ruleset_only_when_declared`） | 

## GH04

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase/src/protocol/cecp.rs`：`cecp_white_matches_the_usi_first_player`、`commands_requiring_ruleset_reject_and_allow_later_setup`、`commands_return_the_documented_response`、`illegal_moves_use_the_two_canonical_forms`、`new_without_ruleset_fails_with_typed_source`、`required_feature_rejections_terminate_the_session`、`setboard_takes_two_fields_ignores_extras_and_fails_atomically`
- `crates/minase/tests/network_loading.rs`：`cecp_new_with_valid_network_keeps_the_session_running`、`preparation_rejects_missing_unreadable_and_invalid_networks_with_typed_causes`
- `crates/minase/tests/search_cli.rs`：`cecp_rejects_mcts_at_startup`
- `crates/minase/tests/match_runner.rs`：`minase_cecp_match_is_failure_free_and_matches_usi`

判断のある段と、配線を確認した段：
- `crates/minase/src/protocol/cecp.rs`：`CecpProtocol::handle_idle_line`、`CecpProtocol::handle_new`、`CecpProtocol::handle_setboard`、`CecpProtocol::handle_usermove`
- `crates/minase/src/bin/minase/engine.rs`：`create_searcher`、`run`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GH04-A1 | `crates/minase/src/protocol/cecp.rs::CecpProtocol::handle_idle_line` | 必須のpingの機能拒否でセッションを終了する代わりに、任意機能と同様に無視する。 | [GH04-A1.patch](patches/GH04-A1.patch) | `crates/minase/src/protocol/cecp.rs::required_feature_rejections_terminate_the_session` | ネット、置換表、履歴の表、実探索、子プロセス | 検出（`protocol::cecp::tests::required_feature_rejections_terminate_the_session`） | 
 | GH04-A2 | `crates/minase/src/protocol/cecp.rs::CecpProtocol::handle_idle_line` | 未知コマンドには未知の応答を返す代わりに、未対応の応答へ分類する。 | [GH04-A2.patch](patches/GH04-A2.patch) | `crates/minase/src/protocol/cecp.rs::commands_return_the_documented_response` | ネット、置換表、履歴の表、実探索、子プロセス | 検出（`protocol::cecp::tests::commands_return_the_documented_response`） | 
 | GH04-A3 | `crates/minase/src/protocol/cecp.rs::CecpProtocol::handle_new` | 受理されたnewでネットを準備してから対局を開始する代わりに、準備せず開始する。 | [GH04-A3.patch](patches/GH04-A3.patch) | `crates/minase/tests/network_loading.rs::cecp_new_prepares_before_returning` | 既定容量の置換表、実探索 | 検出（`preparation_rejects_missing_unreadable_and_invalid_networks_with_typed_causes`） | 
 | GH04-A4 | `crates/minase/src/protocol/cecp.rs::CecpProtocol::handle_idle_line` | 規則未設定のnewだけを致命的エラーとして扱う代わりに、goも致命的にする。 | [GH04-A4.patch](patches/GH04-A4.patch) | `crates/minase/src/protocol/cecp.rs::ruleset_rejections_keep_session_alive_except_new` | ネット、置換表、履歴の表、実探索、子プロセス | 検出（`protocol::cecp::tests::commands_requiring_ruleset_reject_and_allow_later_setup`） | 
 | GH04-A5 | `crates/minase/src/protocol/cecp.rs::CecpProtocol::handle_usermove` | 反復禁止と運動規則違反の別の応答を返す代わりに、両方を運動規則違反として報告する。 | [GH04-A5.patch](patches/GH04-A5.patch) | `crates/minase/src/protocol/cecp.rs::illegal_moves_use_the_two_canonical_forms` | ネット、置換表、履歴の表、実探索、子プロセス | 検出（`protocol::cecp::tests::illegal_moves_use_the_two_canonical_forms`） | 
 | GH04-A6 | `crates/minase/src/protocol/cecp.rs::CecpProtocol::handle_setboard` | CECPの手番をSFENと逆に変換する代わりに、受け取った記号をそのまま渡す。 | [GH04-A6.patch](patches/GH04-A6.patch) | `crates/minase/src/protocol/cecp.rs::setboard_takes_two_fields_ignores_extras_and_fails_atomically` | ネット、置換表、履歴の表、実探索、子プロセス | 検出（`protocol::cecp::tests::cecp_white_matches_the_usi_first_player`、`protocol::cecp::tests::setboard_takes_two_fields_ignores_extras_and_fails_atomically`） | 
 | GH04-B1 | `crates/minase/src/bin/minase/engine.rs::create_searcher` | CECPとMCTSの組を開始前に拒否する代わりに、MCTSを作って起動へ進む。 | [GH04-B1.patch](patches/GH04-B1.patch) | `crates/minase/tests/search_cli.rs::cecp_rejects_mcts_at_startup` | ネット、置換表、履歴の表、実探索 | 検出（`cecp_rejects_mcts_at_startup`） | 
 | GH04-B2 | `crates/minase/src/bin/minase/engine.rs::run` | CECPの組をCECPのセッションへ渡す代わりに、USIのセッションへ誤って渡す。 | [GH04-B2.patch](patches/GH04-B2.patch) | `crates/minase/tests/search_cli.rs::cecp_alpha_beta_responds_to_protover` | ネット、置換表、履歴の表、実探索 | 検出（`minase_cecp_match_is_failure_free_and_matches_usi`） | 
 | GH04-B3 | `crates/minase/src/bin/minase/engine.rs::run` | 選んだCECPセッションだけが探索器を作る代わりに、使わないUSI側の探索器も先に作る。 | [GH04-B3.patch](patches/GH04-B3.patch)（理由のみ） | `crates/minase/tests/search_cli.rs::cecp_alpha_beta_responds_to_protover` | ネット、実探索 | 適用不可（基点は既にcreate_searcherとCecpProtocol::newの両方で探索器を作る。変更後の禁止は設計書でコードレビューとしており、握手テストは生成数を数えない。） | 

## GH05

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase/src/protocol/usi.rs`：`article_31_incremental_and_replaced_positions_match_full_replay`、`article_33_invalid_first_ruleset_keeps_the_session_unset`、`article_33_ruleset_values_are_validated_and_pending_survives_rejection`、`diagnostic_sfen_round_trips_all_position_state`、`failed_position_blocks_go_until_a_valid_position_recovers`、`handshake_declares_ruleset_before_variant_and_ends_with_usiok`、`hash_rejects_invalid_sizes_and_resizes_without_changing_the_game`、`independent_options_are_validated_and_applied_before_ruleset`、`isready_allocates_the_default_transposition_table_before_the_first_go`、`ponder_last_move_replacement_matches_replay_and_is_atomic`、`position_tracks_absolute_ply_from_sfen_and_moves`
- `crates/minase/src/protocol/usi/tests/history.rs`：`history_carry_usi_clears_new_games_accepted_settings_and_changed_threads`、`history_carry_usi_preserves_rejected_settings_and_unchanged_threads`

判断のある段と、配線を確認した段：
- `crates/minase/src/protocol/usi.rs`：`UsiProtocol::handle_position`、`UsiProtocol::handle_setoption`、`UsiProtocol::start_go`、`UsiProtocol::write_handshake`、`diagnostic_position`
- `crates/minase/src/search/alphabeta/engine.rs`：`Engine::prepare`、`Engine::set_option`、`Engine::with_evaluation`、`Engine::with_settings`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GH05-A1 | `crates/minase/src/protocol/usi.rs::UsiProtocol::write_handshake` | RuleSetをVariantの直前に宣言する代わりに、直後に宣言する。 | [GH05-A1.patch](patches/GH05-A1.patch) | `crates/minase/src/protocol/usi.rs::handshake_declares_ruleset_before_variant_and_ends_with_usiok` | ネット、置換表、履歴の表、実探索、子プロセス | 検出（`protocol::usi::tests::handshake_declares_ruleset_before_variant_and_ends_with_usiok`） | 
 | GH05-A2 | `crates/minase/src/protocol/usi.rs::diagnostic_position` | 現在の先獅子の位置を拡張SFENへ渡す代わりに、先獅子の位置を欠落させる。 | [GH05-A2.patch](patches/GH05-A2.patch) | `crates/minase/src/protocol/usi.rs::diagnostic_sfen_round_trips_all_position_state` | ネット、置換表、履歴の表、実探索、子プロセス | 検出（`protocol::usi::tests::diagnostic_sfen_round_trips_all_position_state`） | 
 | GH05-A3 | `crates/minase/src/protocol/usi.rs::UsiProtocol::handle_position` | 既存のpositionの末尾に増えた着手を適用する代わりに、最後に増えた着手を落とす。 | [GH05-A3.patch](patches/GH05-A3.patch) | `crates/minase/src/protocol/usi.rs::article_31_incremental_and_replaced_positions_match_full_replay` | ネット、置換表、履歴の表、実探索、子プロセス | 検出（`protocol::usi::tests::article_31_incremental_and_replaced_positions_match_full_replay`） | 
 | GH05-A4 | `crates/minase/src/protocol/usi.rs::UsiProtocol::handle_setoption` | 最初の無効なRuleSetを受けたらセッションを未設定に保つ代わりに、エラーを出してJCSAのセッションを作る。 | [GH05-A4.patch](patches/GH05-A4.patch) | `crates/minase/src/protocol/usi.rs::article_33_invalid_first_ruleset_keeps_the_session_unset` | ネット、置換表、履歴の表、実探索、子プロセス | 検出（`protocol::usi::tests::article_33_invalid_first_ruleset_keeps_the_session_unset`） | 
 | GH05-B1 | `crates/minase/src/search/alphabeta/engine.rs::Engine::with_settings` | ネイティブの履歴を準備時まで作らない代わりに、探索器の構築時に作る。 | [GH05-B1.patch](patches/GH05-B1.patch)（理由のみ） | `crates/minase/src/protocol/usi.rs::unprepared_native_commands_do_not_allocate_tables` | ネット、置換表、履歴の表、実探索、子プロセス | 適用不可（基点のEngine::with_settingsは構築時にHistoryTables::newを呼ぶ。） | 
 | GH05-B2 | `crates/minase/src/search/alphabeta/engine.rs::Engine::prepare` | 履歴を準備時に確保する代わりに、準備の確保を省き最初のgoで初めて確保する。 | [GH05-B2.patch](patches/GH05-B2.patch)（理由のみ） | `crates/minase/src/protocol/usi.rs::isready_allocates_configured_history_before_go` | 既定容量の置換表、実探索、子プロセス | 適用不可（基点は構築済みの表を必ず所有し、prepareとstartに遅延確保処理がない。） | 
 | GH05-B3 | `crates/minase/src/search/alphabeta/engine.rs::Engine::prepare` | 再準備で履歴の内容を保持する代わりに、確保済みの全履歴を消す。 | [GH05-B3.patch](patches/GH05-B3.patch) | `crates/minase/src/protocol/usi/tests/history.rs::repeated_isready_preserves_every_history_sentinel` | 比較用の履歴一式、既定容量の置換表、実探索、子プロセス | 検出（`protocol::usi::tests::history::history_carry_usi_preserves_rejected_settings_and_unchanged_threads`） | 
 | GH05-B4 | `crates/minase/src/search/alphabeta/engine.rs::Engine::with_evaluation` | ローカルの履歴は構築時に用意する代わりに、ネイティブと同様に準備まで持たない。 | [GH05-B4.patch](patches/GH05-B4.patch)（理由のみ） | `crates/minase/src/protocol/usi/local/tests.rs::local_searcher_owns_history_before_ready_or_go` | ファイル由来のネット、置換表、実探索、子プロセス | 適用不可（基点には履歴が未確保の探索器状態も、遅延確保の仕組みもない。） | 
 | GH05-B5 | `crates/minase/src/search/alphabeta/engine.rs::Engine::set_option` | 未準備での明示ハッシュはその場で確保する代わりに、未準備なら成功だけ返して確保しない。 | [GH05-B5.patch](patches/GH05-B5.patch) | `crates/minase/src/protocol/usi.rs::explicit_hash_allocates_tt_before_ready_without_allocating_history` | ネット、履歴の表、実探索、子プロセス | 検出（`protocol::usi::tests::independent_options_are_validated_and_applied_before_ruleset`） | 
 | GH05-B6 | `crates/minase/src/protocol/usi.rs::UsiProtocol::start_go` | 末尾の表記を解析できず以前のトークン履歴が残っていてもgoを拒否する代わりに、その場合だけ以前の局面で探索を受理する。 | [GH05-B6.patch](patches/GH05-B6.patch) | `crates/minase/src/protocol/usi.rs::invalid_position_replacement_leaves_game_but_blocks_search` | ネット、置換表、履歴の表、実探索、子プロセス | 生存 | 

## GH06

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase/src/bin/minase/usi_random.rs`：`commands_without_ruleset_reject_and_keep_the_session_alive`、`go_outside_an_active_game_returns_no_bestmove`、`handshake_declares_ruleset_and_seed_defaults`、`identical_seeds_reproduce_identical_outputs`、`isready_without_ruleset_fails_without_readyok`、`ruleset_delegates_to_the_shared_usi_grammar`、`seed_zero_is_rejected`

判断のある段と、配線を確認した段：
- `crates/minase/src/bin/minase/usi_random.rs`：`RandomUsi::handle_line`、`RandomUsi::handle_setoption`
- `crates/minase/src/search/alphabeta/engine.rs`：`Engine::with_settings`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GH06-A1 | `crates/minase/src/bin/minase/usi_random.rs::RandomUsi::handle_setoption` | ゼロを不正なシードとする代わりに、既定シードと同一視して成功させる。 | [GH06-A1.patch](patches/GH06-A1.patch) | `crates/minase/src/bin/minase/usi_random.rs::seed_zero_is_rejected` | ネット、置換表、履歴の表、実探索、子プロセス | 検出（`usi_random::tests::seed_zero_is_rejected`） | 
 | GH06-A2 | `crates/minase/src/bin/minase/usi_random.rs::RandomUsi::handle_setoption` | 指定したSeedで乱数生成器を作り直す代わりに、現在の乱数生成器を保持する。 | [GH06-A2.patch](patches/GH06-A2.patch) | `crates/minase/src/bin/minase/usi_random.rs::identical_seeds_reproduce_identical_outputs` | ネット、置換表、履歴の表、実探索、子プロセス | 検出（`usi_random::tests::identical_seeds_reproduce_identical_outputs`） | 
 | GH06-B1 | `crates/minase/src/bin/minase/usi_random.rs::RandomUsi::handle_line` | 規則指定済みのrandomのisreadyは探索器を準備しない代わりに、αβのisreadyに委譲する。 | [GH06-B1.patch](patches/GH06-B1.patch) | `crates/minase/src/bin/minase/usi_random.rs::random_isready_leaves_search_resources_unprepared` | ネット、置換表、履歴の表、実探索、子プロセス | 検出（`usi_random::tests::commands_without_ruleset_reject_and_keep_the_session_alive`、`usi_random::tests::handshake_declares_ruleset_and_seed_defaults`） | 
 | GH06-B2 | `crates/minase/src/search/alphabeta/engine.rs::Engine::with_settings` | randomが持つ未準備αβ探索器に履歴を確保しない代わりに、構築時に履歴を作る。 | [GH06-B2.patch](patches/GH06-B2.patch)（理由のみ） | `crates/minase/src/bin/minase/usi_random.rs::random_isready_leaves_search_resources_unprepared` | ネット、置換表、履歴の表、実探索、子プロセス | 適用不可（基点のRandomUsi::newは構築時に履歴を確保するαβ探索器を持つ。共通の復帰変異はGH05-B1。） | 

## GH07

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase/src/protocol/usi/tests/history.rs`：`history_carry_usi_clears_new_games_accepted_settings_and_changed_threads`、`history_carry_usi_preserves_rejected_settings_and_unchanged_threads`
- `crates/minase/src/protocol/usi.rs`：`draw_value_r1_clears_tables_only_when_an_accepted_value_changes`
- `crates/minase/src/search/alphabeta/tests/capture_history.rs`：`history_tables_new_and_clear_use_stockfish_initial_values`
- `crates/minase/src/protocol/cecp.rs`：`cores_accepts_boundaries_and_rejects_invalid_values`

判断のある段と、配線を確認した段：
- `crates/minase/src/protocol/usi.rs`：`UsiProtocol::handle_setoption`
- `crates/minase/src/search/alphabeta/history.rs`：`HistoryTables::clear`
- `crates/minase/src/protocol/cecp.rs`：`CecpProtocol::handle_cores`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GH07-A1 | `crates/minase/src/protocol/usi.rs::UsiProtocol::handle_setoption` | 受理済みDrawValueの変更時だけ表を消す代わりに、同じ値の指定でも消す。 | [GH07-A1.patch](patches/GH07-A1.patch) | `crates/minase/src/protocol/usi.rs::draw_values_clear_tables_only_on_a_change` | 比較用の履歴一式、既定容量の置換表、実探索、子プロセス | 検出（`protocol::usi::tests::draw_value_r1_clears_tables_only_when_an_accepted_value_changes`、`protocol::usi::tests::history::history_carry_usi_preserves_rejected_settings_and_unchanged_threads`） | 
 | GH07-A2 | `crates/minase/src/search/alphabeta/history.rs::HistoryTables::clear` | 位置補正の共有表も初期化する代わりに、その表だけ古い値を残す。 | [GH07-A2.patch](patches/GH07-A2.patch) | `crates/minase/src/search/alphabeta/tests/capture_history.rs::history_tables_new_and_clear_use_stockfish_initial_values` | ネット、置換表、実探索、子プロセス | 検出（`protocol::usi::tests::history::history_carry_usi_clears_new_games_accepted_settings_and_changed_threads`、`search::alphabeta::tests::capture_history::history_tables_new_and_clear_use_stockfish_initial_values`） | 
 | GH07-A3 | `crates/minase/src/search/alphabeta/history.rs::HistoryTables::clear` | 全ワーカーの補正表を消す代わりに、2人目のワーカーだけ古い補正値を残す。 | [GH07-A3.patch](patches/GH07-A3.patch) | `crates/minase/src/search/alphabeta/tests/capture_history.rs::history_tables_new_and_clear_use_stockfish_initial_values` | ネット、置換表、実探索、子プロセス | 検出（`search::alphabeta::tests::capture_history::history_tables_new_and_clear_use_stockfish_initial_values`、`protocol::usi::tests::history::history_carry_usi_clears_new_games_accepted_settings_and_changed_threads`） | 
 | GH07-B1 | `crates/minase/src/protocol/cecp.rs::CecpProtocol::handle_cores` | 同じ人数の指定で表を保持する代わりに、その場合も表を消す。 | [GH07-B1.patch](patches/GH07-B1.patch) | `crates/minase/src/protocol/cecp.rs::unchanged_and_rejected_cecp_cores_keep_history_and_tt` | 比較用の履歴一式、既定容量の置換表、実探索、子プロセス | 生存 | 

## GH08

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase/src/protocol/usi/tests/multipv.rs`：`multipv_accepts_bounds_and_restores_single_pv_output`、`multipv_changes_preserve_tables_and_take_effect_after_the_current_search`、`multipv_finished_prints_all_lines_only_when_the_selected_worker_is_deeper`、`multipv_lines_are_ranked_and_share_statistics_even_without_a_score`、`multipv_natural_stop_and_ponderhit_emit_complete_legal_groups`、`multipv_rejects_bad_values_and_preserves_the_previous_setting`

判断のある段と、配線を確認した段：
- `crates/minase/src/protocol/usi.rs`：`UsiProtocol::handle_setoption`、`UsiProtocol::prepare_search`、`UsiProtocol::start_go`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GH08-A1 | `crates/minase/src/protocol/usi.rs::UsiProtocol::handle_setoption` | MultiPVの最小値1を受理する代わりに、2を最小値とする。 | [GH08-A1.patch](patches/GH08-A1.patch) | `crates/minase/src/protocol/usi/tests/multipv.rs::multipv_setting_reaches_the_request_at_both_bounds` | ネット、置換表、履歴の表、実探索、子プロセス | 検出（`protocol::usi::tests::multipv::multipv_accepts_bounds_and_restores_single_pv_output`） | 
 | GH08-A2 | `crates/minase/src/protocol/usi.rs::UsiProtocol::prepare_search` | MultiPVが2以上のときrankを表示する代わりに、3以上のときだけ表示する。 | [GH08-A2.patch](patches/GH08-A2.patch) | `crates/minase/src/protocol/usi/tests/multipv.rs::fixed_pv_events_display_rank_only_for_multi_pv` | ネット、置換表、履歴の表、実探索、子プロセス | 検出（`protocol::usi::tests::multipv::multipv_changes_preserve_tables_and_take_effect_after_the_current_search`、`protocol::usi::tests::multipv::multipv_accepts_bounds_and_restores_single_pv_output`、`protocol::usi::tests::multipv::multipv_rejects_bad_values_and_preserves_the_previous_setting`） | 
 | GH08-A3 | `crates/minase/src/protocol/usi.rs::UsiProtocol::start_go` | 記録したMultiPVを実ワーカーの要求へ渡す代わりに、常に1を渡す。 | [GH08-A3.patch](patches/GH08-A3.patch) | `crates/minase/src/protocol/usi/tests/multipv.rs::real_worker_produces_a_distinct_second_pv` | 既定容量の置換表、子プロセス | 検出（`protocol::usi::tests::multipv::multipv_natural_stop_and_ponderhit_emit_complete_legal_groups`） | 
 | GH08-A4 | `crates/minase/src/protocol/usi.rs::UsiProtocol::handle_setoption` | 範囲外のMultiPVを拒否して以前の設定を保つ代わりに、拒否時に1へ戻す。 | [GH08-A4.patch](patches/GH08-A4.patch) | `crates/minase/src/protocol/usi/tests/multipv.rs::rejected_multipv_keeps_the_previous_request_value` | ネット、置換表、履歴の表、実探索、子プロセス | 検出（`protocol::usi::tests::multipv::multipv_rejects_bad_values_and_preserves_the_previous_setting`） | 
 | GH08-B1 | `crates/minase/src/protocol/usi.rs::UsiProtocol::handle_setoption` | 受理した35856をそのまま保持する代わりに、35856だけ2へ丸める。 | [GH08-B1.patch](patches/GH08-B1.patch) | `crates/minase/src/protocol/usi/tests/multipv.rs::multipv_setting_reaches_the_request_at_both_bounds` | ネット、置換表、履歴の表、実探索、子プロセス | 生存 | 

## GH09

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase/src/protocol/usi.rs`：`partial_info_uses_lowerbound_and_resignation_uses_completed_score`、`resignation_default_emits_mate_info_then_stop_then_resign_once`、`resignation_held_depth_zero_does_not_resign_on_stop_or_ponderhit`、`resignation_mate_thresholds_and_winning_scores_use_signed_comparison`、`resignation_material_threshold_includes_equality`、`resignation_option_accepts_bounds_and_rejects_invalid_values_without_changing_it`、`resignation_repetition_band_is_excluded_at_every_threshold`

判断のある段と、配線を確認した段：
- `crates/minase/src/protocol/usi.rs`：`UsiProtocol::handle_search_event`、`UsiProtocol::handle_setoption`、`UsiProtocol::should_resign`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GH09-A1 | `crates/minase/src/protocol/usi.rs::UsiProtocol::handle_setoption` | 投了閾値の上限99999を含む範囲を、上限を除く範囲に換える。 | [GH09-A1.patch](patches/GH09-A1.patch) | `crates/minase/src/protocol/usi.rs::resign_value_validates_bounds_and_keeps_previous_value` | ネット、置換表、履歴の表、実探索、子プロセス | 検出（`protocol::usi::tests::resignation_material_threshold_includes_equality`、`protocol::usi::tests::resignation_mate_thresholds_and_winning_scores_use_signed_comparison`、`protocol::usi::tests::resignation_option_accepts_bounds_and_rejects_invalid_values_without_changing_it`、`protocol::usi::tests::resignation_repetition_band_is_excluded_at_every_threshold`） | 
 | GH09-A2 | `crates/minase/src/protocol/usi.rs::UsiProtocol::should_resign` | 負の閾値と等しい場合に投了する代わりに、負の閾値未満だけで投了する。 | [GH09-A2.patch](patches/GH09-A2.patch) | `crates/minase/src/protocol/usi.rs::fixed_scores_resign_at_signed_threshold_only` | ネット、置換表、履歴の表、実探索、子プロセス | 検出（`protocol::usi::tests::resignation_mate_thresholds_and_winning_scores_use_signed_comparison`、`protocol::usi::tests::resignation_material_threshold_includes_equality`、`protocol::usi::tests::resignation_repetition_band_is_excluded_at_every_threshold`） | 
 | GH09-A3 | `crates/minase/src/protocol/usi.rs::UsiProtocol::should_resign` | 反復帯を投了から除く代わりに、他の評価値と同じように扱う。 | [GH09-A3.patch](patches/GH09-A3.patch) | `crates/minase/src/protocol/usi.rs::fixed_scores_resign_at_signed_threshold_only` | ネット、置換表、履歴の表、実探索、子プロセス | 検出（`protocol::usi::tests::resignation_repetition_band_is_excluded_at_every_threshold`） | 
 | GH09-A4 | `crates/minase/src/protocol/usi.rs::UsiProtocol::should_resign` | 深さ1以上の完了だけで投了する代わりに、深さ0も許す。 | [GH09-A4.patch](patches/GH09-A4.patch) | `crates/minase/src/protocol/usi.rs::fixed_scores_resign_at_signed_threshold_only` | ネット、置換表、履歴の表、実探索、子プロセス | 検出（`protocol::usi::tests::resignation_held_depth_zero_does_not_resign_on_stop_or_ponderhit`、`protocol::usi::tests::resignation_repetition_band_is_excluded_at_every_threshold`） | 
 | GH09-B1 | `crates/minase/src/protocol/usi.rs::UsiProtocol::handle_search_event` | 採用した完了値を投了の判断へ渡す代わりに、途中結果の下界があればそちらを渡す。 | [GH09-B1.patch](patches/GH09-B1.patch) | `crates/minase/src/protocol/usi.rs::fixed_completion_resigns_on_completed_score_not_partial_bound` | ネット、置換表、履歴の表、実探索、子プロセス | 検出（`protocol::usi::tests::partial_info_uses_lowerbound_and_resignation_uses_completed_score`） | 
 | GH09-B2 | `crates/minase/src/protocol/usi.rs::UsiProtocol::should_resign` | 負側だけを閾値と照合する代わりに、勝ち側の大きな絶対値でも投了する。 | [GH09-B2.patch](patches/GH09-B2.patch) | `crates/minase/src/protocol/usi.rs::fixed_scores_resign_at_signed_threshold_only` | ネット、置換表、履歴の表、実探索、子プロセス | 検出（`protocol::usi::tests::partial_info_uses_lowerbound_and_resignation_uses_completed_score`、`protocol::usi::tests::resignation_mate_thresholds_and_winning_scores_use_signed_comparison`） | 

## GH10

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase/src/protocol/usi/tests/mcts_options.rs`：`mcts_multipv_natural_stop_and_both_ponderhit_paths_emit_legal_lines`、`verbose_movestats_completed_ponder_emits_before_release_once`、`verbose_movestats_discard_running_search_emits_nothing`、`verbose_movestats_handshake_and_check_values`、`verbose_movestats_natural_finish_and_default_disabled`、`verbose_movestats_running_stop_and_infinite_stop_emit_once`
- `crates/minase/src/protocol/usi/tests/multipv.rs`：`multipv_natural_stop_and_ponderhit_emit_complete_legal_groups`

判断のある段と、配線を確認した段：
- `crates/minase/src/search/mcts/engine.rs`：`Engine::set_option`
- `crates/minase/src/protocol/usi.rs`：`UsiProtocol::handle_search_event`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GH10-A1 | `crates/minase/src/search/mcts/engine.rs::Engine::set_option` | 受理したVerboseMoveStatsを保存する代わりに、その真偽を反転して保存する。 | [GH10-A1.patch](patches/GH10-A1.patch) | `crates/minase/src/protocol/usi/tests/mcts_options.rs::verbose_movestats_setting_accepts_checks_and_preserves_rejected_value` | ネット、置換表、履歴の表、実探索、子プロセス | 検出（`protocol::usi::tests::mcts_options::verbose_movestats_completed_ponder_emits_before_release_once`、`protocol::usi::tests::mcts_options::verbose_movestats_handshake_and_check_values`、`protocol::usi::tests::mcts_options::verbose_movestats_running_stop_and_infinite_stop_emit_once`、`protocol::usi::tests::mcts_options::verbose_movestats_natural_finish_and_default_disabled`） | 
 | GH10-B1 | `crates/minase/src/protocol/usi.rs::UsiProtocol::handle_search_event` | 完了した先読みでも返却された探索器の統計を出す代わりに、先読みの間は統計を省く。 | [GH10-B1.patch](patches/GH10-B1.patch) | `crates/minase/src/protocol/usi/tests/mcts_options.rs::verbose_movestats_completed_ponder_emits_before_release_once` | 既定容量の表、子プロセス | 検出（`protocol::usi::tests::mcts_options::verbose_movestats_completed_ponder_emits_before_release_once`） | 
 | GH10-B2 | `crates/minase/src/protocol/usi.rs::UsiProtocol::handle_search_event` | 自然終了した先読みではPVと統計だけを出して結果を保留する代わりに、完了と同時に結果を解放する。 | [GH10-B2.patch](patches/GH10-B2.patch) | `crates/minase/src/protocol/usi/tests/multipv.rs::fixed_multipv_completion_holds_until_release_and_keeps_ranks` | ネット、置換表、履歴の表、実探索、子プロセス | 検出（`protocol::usi::tests::mcts_options::verbose_movestats_completed_ponder_emits_before_release_once`、`protocol::usi::tests::mcts_options::mcts_multipv_natural_stop_and_both_ponderhit_paths_emit_legal_lines`） | 
 | GH10-B3 | `crates/minase/src/protocol/usi.rs::UsiProtocol::handle_search_event` | 破棄した終了イベントを無出力にする代わりに、その統計も出力する。 | [GH10-B3.patch](patches/GH10-B3.patch) | `crates/minase/src/protocol/usi/tests/mcts_options.rs::discarded_mcts_search_does_not_emit_returned_move_stats` | 既定容量の表、子プロセス | 生存 | 

## GH11

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase/src/protocol/usi/tests/mcts_options.rs`：`eval_reports_all_current_legal_moves_with_raw_logits_and_tempered_priors`、`eval_reports_the_legal_moves_of_a_deferred_promotion_position`、`every_rule_code_starts_an_mcts_search`、`hachu_default_rules_search_from_position_to_go`

判断のある段と、配線を確認した段：
- `crates/minase/src/protocol/usi.rs`：`UsiProtocol::handle_mcts_evaluation`、`UsiProtocol::handle_setoption`
- `crates/minase/src/search/snapshot.rs`：`SearchSnapshot::from_game`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GH11-A1 | `crates/minase/src/protocol/usi.rs::UsiProtocol::handle_setoption` | 有効なL4を他の規則コードと同様に受理する代わりに、L4を含む規則集合を拒否する。 | [GH11-A1.patch](patches/GH11-A1.patch) | `crates/minase/src/protocol/usi/tests/mcts_options.rs::every_rule_code_reaches_the_go_request` | ネット、置換表、履歴の表、実探索、子プロセス | 検出（`protocol::usi::tests::mcts_options::every_rule_code_starts_an_mcts_search`） | 
 | GH11-B1 | `crates/minase/src/search/snapshot.rs::SearchSnapshot::from_game` | 探索の局面の写しを現在の着手規則で作る代わりに、着手規則をJCSAに固定する。 | [GH11-B1.patch](patches/GH11-B1.patch) | `crates/minase/src/protocol/usi/tests/mcts_options.rs::every_rule_code_reaches_the_go_request` | ネット、置換表、履歴の表、実探索、子プロセス | 生存 | 
 | GH11-B2 | `crates/minase/src/protocol/usi.rs::UsiProtocol::handle_mcts_evaluation` | 現在の規則で合法な手を問い合わせへ渡す代わりに、同じ盤をJCSAで解釈して手を選ぶ。 | [GH11-B2.patch](patches/GH11-B2.patch) | `crates/minase/src/protocol/usi/tests/mcts_options.rs::eval_reports_moves_present_and_absent_under_two_rules` | αβの表、実探索、子プロセス | 検出（`protocol::usi::tests::mcts_options::hachu_default_rules_search_from_position_to_go`） | 
 | GH11-B3 | `crates/minase/src/search/snapshot.rs::SearchSnapshot::from_game` | MCTSへ渡す対局の写しには実際の規則を保つ代わりに、非JCSAの対局をJCSAの対局として載せる。 | [GH11-B3.patch](patches/GH11-B3.patch) | `crates/minase/src/protocol/usi/tests/mcts_options.rs::every_rule_code_reaches_the_go_request` | ネット、置換表、履歴の表、実探索、子プロセス | 検出（`protocol::usi::tests::mcts_options::hachu_default_rules_search_from_position_to_go`） | 

## GH12

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase/src/protocol/usi/tests/diagnostics.rs`：`bench_needs_no_setup_and_is_reproducible`、`bench_repetitions_report_runs_and_median`、`diagnostics_flush_every_line`
- `crates/minase/src/diagnostics/bench.rs`：`medians_handle_odd_samples_and_truncate_even_integers`

判断のある段と、配線を確認した段：
- `crates/minase/src/protocol/usi/diagnostics.rs`：`write_line`
- `crates/minase/src/diagnostics/bench.rs`：`median_u64`、`run`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GH12-A1 | `crates/minase/src/protocol/usi/diagnostics.rs::write_line` | 各行を書いた直後にフラッシュする代わりに、書き込むだけにする。 | [GH12-A1.patch](patches/GH12-A1.patch) | `crates/minase/src/protocol/usi/diagnostics/tests.rs::diagnostics_flush_every_line` | ネット、置換表、履歴の表、実探索、子プロセス | 検出（`protocol::usi::tests::diagnostics::diagnostics_flush_every_line`） | 
 | GH12-A2 | `crates/minase/src/diagnostics/bench.rs::run` | 反復のrun番号を1から始める代わりに、0から始める。 | [GH12-A2.patch](patches/GH12-A2.patch) | `crates/minase/src/diagnostics/bench.rs::measured_bench_runs_report_one_based_numbers` | ネット、置換表、履歴の表、実探索、子プロセス | 検出（`protocol::usi::tests::diagnostics::bench_repetitions_report_runs_and_median`） | 
 | GH12-A3 | `crates/minase/src/diagnostics/bench.rs::median_u64` | 偶数個なら中央の2値の平均を切り捨てる代わりに、上側の中央値を返す。 | [GH12-A3.patch](patches/GH12-A3.patch) | `crates/minase/src/diagnostics/bench.rs::medians_handle_odd_samples_and_truncate_even_integers` | ネット、置換表、履歴の表、実探索、子プロセス | 検出（`diagnostics::bench::tests::medians_handle_odd_samples_and_truncate_even_integers`） | 
 | GH12-B1 | `crates/minase/src/diagnostics/bench.rs::run` | 計測された各反復のdepthとnodesから中央値を作る代わりに、最初の反復だけを採る。 | [GH12-B1.patch](patches/GH12-B1.patch) | `crates/minase/src/diagnostics/bench.rs::bench_report_uses_distinct_measured_values_for_medians` | ネット、置換表、履歴の表、実探索、子プロセス | 生存 | 
 | GH12-B2 | `crates/minase/src/diagnostics/bench.rs::run` | ウォームアップは診断への出力を抑える代わりに、各局面の報告を出す。 | [GH12-B2.patch](patches/GH12-B2.patch) | `crates/minase/src/protocol/usi/tests/diagnostics.rs::bench_command_reports_only_requested_measured_runs` | 余分なウォームアップ、追加の子プロセス | 生存 | 

## GH13

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase/src/protocol/usi/diagnostics.rs`：`runtime_failure_returns_its_typed_source`
- `crates/minase/src/protocol/usi/tests/nn_diagnostics.rs`：`nn_fixture_write_failure_keeps_path_and_source_and_ends_session`
- `crates/minase/tests/debugging_tools.rs`：`diagnostic_runtime_failure_ends_the_process`

判断のある段と、配線を確認した段：
- `crates/minase/src/protocol/usi/diagnostics.rs`：`UsiProtocol::handle_bench`、`UsiProtocol::handle_nn_fixture`、`finish`
- `crates/minase/src/bin/minase/engine.rs`：`main`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GH13-A1 | `crates/minase/src/protocol/usi/diagnostics.rs::finish` | 診断の失敗の型付き原因をio::Errorに保持する代わりに、原因を文字列にする。 | [GH13-A1.patch](patches/GH13-A1.patch) | `crates/minase/src/protocol/usi/diagnostics/tests.rs::finish_preserves_runtime_failure_source_without_end` | ネット、置換表、履歴の表、実探索、子プロセス | 検出（`protocol::usi::tests::nn_diagnostics::nn_fixture_write_failure_keeps_path_and_source_and_ends_session`、`protocol::usi::diagnostics::tests::runtime_failure_returns_its_typed_source`） | 
 | GH13-A2 | `crates/minase/src/protocol/usi/diagnostics.rs::finish` | 診断の実行が失敗したら終端を出さない代わりに、エラーの直後に成功と同じ終端を出す。 | [GH13-A2.patch](patches/GH13-A2.patch) | `crates/minase/src/protocol/usi/diagnostics/tests.rs::finish_preserves_runtime_failure_source_without_end` | ネット、置換表、履歴の表、実探索、子プロセス | 検出（`protocol::usi::tests::nn_diagnostics::nn_fixture_write_failure_keeps_path_and_source_and_ends_session`、`protocol::usi::diagnostics::tests::runtime_failure_returns_its_typed_source`、`diagnostic_runtime_failure_ends_the_process`） | 
 | GH13-A3 | `crates/minase/src/protocol/usi/diagnostics.rs::UsiProtocol::handle_bench` | benchの実行結果をfinishに渡して原因付きで終了する代わりに、失敗を引数エラーと同じ非致命的な応答にする。 | [GH13-A3.patch](patches/GH13-A3.patch) | `crates/minase/src/protocol/usi/diagnostics/tests.rs::bench_allocation_failure_retains_its_cause_and_stops_the_session` | 既定容量256 MiBの置換表、固定の全局面の探索、子プロセス | 検出（`protocol::usi::diagnostics::tests::runtime_failure_returns_its_typed_source`、`diagnostic_runtime_failure_ends_the_process`） | 
 | GH13-B1 | `crates/minase/src/bin/minase/engine.rs::main` | セッションの実行時エラーを終了コード1へ写す代わりに、診断と同じ報告を出して終了コード0で終える。 | [GH13-B1.patch](patches/GH13-B1.patch) | `crates/minase/tests/debugging_tools.rs::diagnostic_write_failure_ends_the_process` | ネット、探索用の表、実探索 | 検出（`diagnostic_runtime_failure_ends_the_process`） | 
 | GH13-B2 | `crates/minase/src/protocol/usi/diagnostics.rs::UsiProtocol::handle_nn_fixture` | 出力先作成の失敗をfinishへ渡して終了する代わりに、エラー行を出して次のコマンドへ進む。 | [GH13-B2.patch](patches/GH13-B2.patch) | `crates/minase/tests/debugging_tools.rs::diagnostic_write_failure_ends_the_process` | ネット、探索用の表、実探索 | 検出（`protocol::usi::tests::nn_diagnostics::nn_fixture_write_failure_keeps_path_and_source_and_ends_session`） | 

## GH14

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase/src/protocol/usi/tests/nn_diagnostics.rs`：`random_play_reports_three_games_and_reproduces_each_game`

判断のある段と、配線を確認した段：
- `crates/minase/src/diagnostics/random_play/mod.rs`：`run`
- `crates/minase/src/diagnostics/random_play/seed.rs`：`game_seed`
- `crates/minase/src/diagnostics/random_play/summary.rs`：`report_game`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GH14-A1 | `crates/minase/src/diagnostics/random_play/mod.rs::run` | 1から指定局数まで昇順に実行する代わりに、降順に実行する。 | [GH14-A1.patch](patches/GH14-A1.patch) | `crates/minase/src/protocol/usi/tests/nn_diagnostics.rs::random_play_batch_and_single_share_distinct_seeded_move_sequences` | ネット、置換表、履歴の表、実探索、子プロセス | 検出（`protocol::usi::tests::nn_diagnostics::random_play_reports_three_games_and_reproduces_each_game`） | 
 | GH14-B1 | `crates/minase/src/diagnostics/random_play/seed.rs::game_seed` | 局番号をシード派生へ渡す代わりに、どの局にも初局のシードを使う。 | [GH14-B1.patch](patches/GH14-B1.patch) | `crates/minase/src/protocol/usi/tests/nn_diagnostics.rs::random_play_batch_and_single_share_distinct_seeded_move_sequences` | ネット、置換表、履歴の表、実探索、子プロセス | 生存 | 
 | GH14-B2 | `crates/minase/src/diagnostics/random_play/summary.rs::report_game` | verboseなら全着手を番号付きで報告する代わりに、局の見出しだけを報告する。 | [GH14-B2.patch](patches/GH14-B2.patch) | `crates/minase/src/protocol/usi/tests/nn_diagnostics.rs::random_play_batch_and_single_share_distinct_seeded_move_sequences` | ネット、置換表、履歴の表、実探索、子プロセス | 生存 | 

## GS05

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase/src/diagnostics/bench.rs`：`accumulator_counts_include_all_workers_and_exclude_previous_runs`

判断のある段と、配線を確認した段：
- `crates/minase/src/eval/nnue/stats.rs`：`Destination::drop`、`take`
- `crates/minase/src/diagnostics/bench.rs`：`run_bench`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GS05-A1 | `crates/minase/src/eval/nnue/stats.rs::Destination::drop` | ワーカーが終わるときそのスレッドの計数を回収する代わりに、破棄する。 | [GS05-A1.patch](patches/GS05-A1.patch) | `crates/minase/src/eval/nnue/stats/tests.rs::joined_workers_add_distinct_accumulator_counts` | ネット、置換表、履歴の表、実探索、子プロセス | 検出（`diagnostics::bench::tests::accumulator_counts_include_all_workers_and_exclude_previous_runs`） | 
 | GS05-A2 | `crates/minase/src/eval/nnue/stats.rs::take` | 集約済みの計数を取り出して0に戻す代わりに、返すだけにする。 | [GS05-A2.patch](patches/GS05-A2.patch) | `crates/minase/src/eval/nnue/stats/tests.rs::joined_workers_add_distinct_accumulator_counts` | ネット、置換表、履歴の表、実探索、子プロセス | 検出（`diagnostics::bench::tests::accumulator_counts_include_all_workers_and_exclude_previous_runs`） | 
 | GS05-B1 | `crates/minase/src/diagnostics/bench.rs::run_bench` | ベンチ開始前に前の計数を捨てる代わりに、今回の回収に混ぜる。 | [GS05-B1.patch](patches/GS05-B1.patch) | `crates/minase/src/diagnostics/bench.rs::small_bench_discards_previous_counts_and_collects_joined_workers` | 固定の全局面、既定容量256 MiBの置換表、子プロセス | 検出（`diagnostics::bench::tests::accumulator_counts_include_all_workers_and_exclude_previous_runs`） | 
 | GS05-B2 | `crates/minase/src/diagnostics/bench.rs::run_bench` | 各局面のワーカー終了後に値を回収する代わりに、探索を始める前に回収する。 | [GS05-B2.patch](patches/GS05-B2.patch) | `crates/minase/src/diagnostics/bench.rs::small_bench_discards_previous_counts_and_collects_joined_workers` | 固定の全局面、既定容量256 MiBの置換表、子プロセス | 検出（`diagnostics::bench::tests::accumulator_counts_include_all_workers_and_exclude_previous_runs`） | 

## GS13

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase/src/search/searcher.rs`：`alpha_beta_options_reject_unknown_names_and_out_of_range_values`、`search_options_reject_wrong_value_kinds_without_panicking`

判断のある段と、配線を確認した段：
- `crates/minase/src/search/searcher.rs`：`SearchOption::validate`
- `crates/minase/src/search/alphabeta/engine.rs`：`Engine::set_option`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GS13-A1 | `crates/minase/src/search/searcher.rs::SearchOption::validate` | 範囲外の値をOutOfRangeに分類する代わりに、型が違うInvalidValueへ分類する。 | [GS13-A1.patch](patches/GS13-A1.patch) | `crates/minase/src/search/searcher.rs::declared_options_distinguish_wrong_type_from_out_of_range` | ネット、置換表、履歴の表、実探索、子プロセス | 検出（`search::searcher::tests::alpha_beta_options_reject_unknown_names_and_out_of_range_values`） | 
 | GS13-A2 | `crates/minase/src/search/searcher.rs::SearchOption::validate` | 宣言と異なる値の型をInvalidValueに分類する代わりに、未知の名前へ分類する。 | [GS13-A2.patch](patches/GS13-A2.patch) | `crates/minase/src/search/searcher.rs::declared_options_distinguish_wrong_type_from_out_of_range` | ネット、置換表、履歴の表、実探索、子プロセス | 検出（`search::searcher::tests::search_options_reject_wrong_value_kinds_without_panicking`） | 
 | GS13-A3 | `crates/minase/src/search/alphabeta/engine.rs::Engine::set_option` | 未宣言の名前をUnknownOptionに分類する代わりに、不正な値へ分類する。 | [GS13-A3.patch](patches/GS13-A3.patch) | `crates/minase/src/search/searcher.rs::undeclared_option_preserves_the_supplied_name` | ネット、置換表、履歴の表、実探索、子プロセス | 検出（`search::searcher::tests::alpha_beta_options_reject_unknown_names_and_out_of_range_values`） | 
 | GS13-B1 | `crates/minase/src/search/alphabeta/engine.rs::Engine::set_option` | 値を検査で拒否した場合に表を保持する代わりに、設定を拒否する前に履歴を消す。 | [GS13-B1.patch](patches/GS13-B1.patch) | `crates/minase/src/search/searcher.rs::rejected_alpha_beta_setting_keeps_previous_value_and_history` | 既定容量の置換表、実探索、子プロセス | 検出（`search::searcher::tests::alpha_beta_options_reject_unknown_names_and_out_of_range_values`） | 

## GS14

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase/src/search/mcts/engine/tests.rs`：`changed_inference_options_require_preparation_again_but_identical_values_do_not`、`inference_boundary_batches_queries_and_preserves_raw_logits_and_query_order`、`inference_options_accept_boundaries_and_map_backends_without_fallback`

判断のある段と、配線を確認した段：
- `crates/minase/src/search/mcts/engine.rs`：`Engine::evaluate`、`Engine::execution_provider`、`Engine::options`、`Engine::set_option`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GS14-A1 | `crates/minase/src/search/mcts/engine.rs::Engine::options` | NnBatchSizeの上限1024を含む代わりに、1023までにする。 | [GS14-A1.patch](patches/GS14-A1.patch) | `crates/minase/src/search/mcts/engine/tests.rs::batch_size_bounds_and_rejection_preserve_configuration` | ネット、置換表、履歴の表、実探索、子プロセス | 検出（`search::mcts::engine::tests::inference_options_accept_boundaries_and_map_backends_without_fallback`） | 
 | GS14-A2 | `crates/minase/src/search/mcts/engine.rs::Engine::execution_provider` | cudaの設定をCUDAに写す代わりに、CPUのプロバイダを返す。 | [GS14-A2.patch](patches/GS14-A2.patch) | `crates/minase/src/search/mcts/engine/tests.rs::backend_option_maps_to_the_selected_execution_provider` | 実GPU、ネット、探索用の表、実探索、子プロセス | 検出（`search::mcts::engine::tests::inference_options_accept_boundaries_and_map_backends_without_fallback`） | 
 | GS14-B1 | `crates/minase/src/search/mcts/engine.rs::Engine::evaluate` | 設定値を分割の幅に使う代わりに、毎回1件ずつ渡す。 | [GS14-B1.patch](patches/GS14-B1.patch) | `crates/minase/src/search/mcts/engine/tests.rs::inference_boundary_batches_queries_and_preserves_raw_logits_and_query_order` | 実GPU、実ONNXのネット、実探索、子プロセス | 検出（`search::mcts::engine::tests::inference_boundary_batches_queries_and_preserves_raw_logits_and_query_order`、`search::mcts::engine::tests::inference_options_accept_boundaries_and_map_backends_without_fallback`） | 
 | GS14-B2 | `crates/minase/src/search/mcts/engine.rs::Engine::set_option` | 拒否したNnBatchSizeで前の幅を保持する代わりに、拒否前に既定の幅へ戻す。 | [GS14-B2.patch](patches/GS14-B2.patch) | `crates/minase/src/search/mcts/engine/tests.rs::batch_size_bounds_and_rejection_preserve_configuration` | ネット、置換表、履歴の表、実探索、子プロセス | 検出（`search::mcts::engine::tests::inference_options_accept_boundaries_and_map_backends_without_fallback`） | 

## GS15

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase/src/search/mcts/engine/tests.rs`：`policy_temperature_accepts_boundaries_and_rejects_out_of_range_values`、`policy_temperature_change_discards_tree_and_rebuilds_priors`、`policy_temperature_explicit_default_matches_default_priors_and_visits`、`policy_temperature_scales_priors_in_root_and_batched_leaves`

判断のある段と、配線を確認した段：
- `crates/minase/src/search/mcts/engine.rs`：`Engine::options`、`Engine::policy_priors`、`Engine::set_option`、`run_inner`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GS15-A1 | `crates/minase/src/search/mcts/engine.rs::Engine::set_option` | 百分率を浮動小数点の除算で温度にする代わりに、整数除算で丸めてから温度にする。 | [GS15-A1.patch](patches/GS15-A1.patch) | `crates/minase/src/search/mcts/engine/tests.rs::configured_policy_temperature_controls_fixed_logit_ratios` | ネット、置換表、履歴の表、実探索、子プロセス | 検出（`search::mcts::engine::tests::policy_temperature_accepts_boundaries_and_rejects_out_of_range_values`、`search::mcts::engine::tests::policy_temperature_explicit_default_matches_default_priors_and_visits`） | 
 | GS15-A2 | `crates/minase/src/search/mcts/engine.rs::Engine::set_option` | 温度を変更したら古い木を捨てる代わりに、前の温度で作った木を保持する。 | [GS15-A2.patch](patches/GS15-A2.patch) | `crates/minase/src/search/mcts/engine/tests.rs::policy_temperature_change_discards_tree_and_rebuilds_priors` | 実GPU、実ONNXのネット、子プロセス | 検出（`search::mcts::engine::tests::policy_temperature_change_discards_tree_and_rebuilds_priors`） | 
 | GS15-A3 | `crates/minase/src/search/mcts/engine.rs::Engine::options` | 温度の下限10を受理する代わりに、最小値を11とする。 | [GS15-A3.patch](patches/GS15-A3.patch) | `crates/minase/src/search/mcts/engine/tests.rs::policy_temperature_bounds_and_rejection_preserve_configuration` | ネット、置換表、履歴の表、実探索、子プロセス | 検出（`search::mcts::engine::tests::policy_temperature_accepts_boundaries_and_rejects_out_of_range_values`） | 
 | GS15-B1 | `crates/minase/src/search/mcts/engine.rs::Engine::policy_priors` | 固定logitを設定された温度で変換する代わりに、診断の方策だけ既定の温度で変換する。 | [GS15-B1.patch](patches/GS15-B1.patch) | `crates/minase/src/search/mcts/engine/tests.rs::configured_policy_temperature_controls_fixed_logit_ratios` | ネット、置換表、履歴の表、実探索、子プロセス | 生存 | 
 | GS15-B2 | `crates/minase/src/search/mcts/engine.rs::run_inner` | 根と葉の両方で設定温度を使う代わりに、根の処理後からは温度1.0を使う。 | [GS15-B2.patch](patches/GS15-B2.patch) | `crates/minase/src/search/mcts/engine/tests.rs::policy_temperature_scales_priors_in_root_and_batched_leaves` | 実GPU、実ONNXのネット、子プロセス | 検出（`search::mcts::engine::tests::policy_temperature_change_discards_tree_and_rebuilds_priors`、`search::mcts::engine::tests::policy_temperature_scales_priors_in_root_and_batched_leaves`） | 

## GS19

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase/src/search/alphabeta/tests/network.rs`：`eval_file_switch_discards_network_table_and_every_history`
- `crates/minase/tests/network_loading.rs`：`same_path_reset_discards_network_and_hashes_the_entire_replacement`

判断のある段と、配線を確認した段：
- `crates/minase/src/search/alphabeta/engine.rs`：`Engine::set_option`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GS19-A1 | `crates/minase/src/search/alphabeta/engine.rs::Engine::set_option` | 評価ファイル切替で準備済みのネットを無効にする代わりに、古いネットを保持する。 | [GS19-A1.patch](patches/GS19-A1.patch) | `crates/minase/src/search/alphabeta/tests/network.rs::eval_file_reprepare_uses_the_replacement_network_score` | 既定容量の置換表、子プロセス | 検出（`search::alphabeta::tests::network::eval_file_switch_discards_network_table_and_every_history`、`same_path_reset_discards_network_and_hashes_the_entire_replacement`） | 
 | GS19-A2 | `crates/minase/src/search/alphabeta/engine.rs::Engine::set_option` | 評価ファイル切替で履歴と置換表の内容を消す代わりに、古い内容を保持する。 | [GS19-A2.patch](patches/GS19-A2.patch) | `crates/minase/src/search/alphabeta/tests/network.rs::eval_file_switch_empties_history_and_tt_but_keeps_their_allocations` | 比較用の履歴一式、既定容量の置換表、実探索、子プロセス | 検出（`search::alphabeta::tests::network::eval_file_switch_discards_network_table_and_every_history`） | 
 | GS19-B1 | `crates/minase/src/search/alphabeta/engine.rs::Engine::set_option` | 評価ファイル切替で置換表を消すが確保は保つ代わりに、置換表を解放する。 | [GS19-B1.patch](patches/GS19-B1.patch) | `crates/minase/src/search/alphabeta/tests/network.rs::eval_file_switch_empties_history_and_tt_but_keeps_their_allocations` | 比較用の履歴一式、既定容量の置換表、実探索、子プロセス | 検出（`search::alphabeta::tests::network::eval_file_switch_discards_network_table_and_every_history`） | 
 | GS19-B2 | `crates/minase/src/search/alphabeta/engine.rs::Engine::set_option` | 評価ファイル切替で履歴の内容を消すが確保は保つ代わりに、履歴を解放する。 | [GS19-B2.patch](patches/GS19-B2.patch)（理由のみ） | `crates/minase/src/search/alphabeta/tests/network.rs::eval_file_switch_empties_history_and_tt_but_keeps_their_allocations` | 比較用の履歴一式、既定容量の置換表、実探索、子プロセス | 適用不可（基点では履歴の型は常に所有されていて、未確保に戻す状態を表せない。） | 

## GS24

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase/src/diagnostics/nn_fixture.rs`：`generated_jsonl_matches_checked_in_fixture`
- `crates/minase/src/protocol/usi/tests/nn_diagnostics.rs`：`nn_fixture_works_with_mcts_without_rules_or_preparation_and_overwrites`、`nn_fixture_write_failure_keeps_path_and_source_and_ends_session`

判断のある段と、配線を確認した段：
- `crates/minase/src/diagnostics/nn_fixture.rs`：`fixture_bytes`、`fixture_positions`、`run`
- `crates/minase/src/protocol/usi/diagnostics.rs`：`UsiProtocol::handle_nn_fixture`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GS24-A1 | `crates/minase/src/diagnostics/nn_fixture.rs::fixture_positions` | 固定データをシード2026で生成する代わりに、2027で生成する。 | [GS24-A1.patch](patches/GS24-A1.patch) | `crates/minase/src/diagnostics/nn_fixture.rs::generated_jsonl_matches_checked_in_fixture` | 一時出力ファイル、ネット、探索用の表、実探索、子プロセス | 検出（`diagnostics::nn_fixture::tests::generated_jsonl_matches_checked_in_fixture`） | 
 | GS24-A2 | `crates/minase/src/diagnostics/nn_fixture.rs::fixture_bytes` | 方策ラベルを現在の手番で向き付ける代わりに、常に先手で向き付ける。 | [GS24-A2.patch](patches/GS24-A2.patch) | `crates/minase/src/diagnostics/nn_fixture.rs::generated_jsonl_matches_checked_in_fixture` | 一時出力ファイル、ネット、探索用の表、実探索、子プロセス | 検出（`diagnostics::nn_fixture::tests::generated_jsonl_matches_checked_in_fixture`） | 
 | GS24-B1 | `crates/minase/src/protocol/usi/diagnostics.rs::UsiProtocol::handle_nn_fixture` | 未準備のセッションでも出力を作る代わりに、ネットが準備済みのときだけ許す。 | [GS24-B1.patch](patches/GS24-B1.patch) | `crates/minase/src/protocol/usi/tests/nn_diagnostics.rs::nn_fixture_works_with_mcts_without_rules_or_preparation_and_overwrites` | ネット、置換表、履歴の表、実探索、子プロセス | 検出（`protocol::usi::tests::nn_diagnostics::nn_fixture_works_with_mcts_without_rules_or_preparation_and_overwrites`、`diagnostics::nn_fixture::tests::generated_jsonl_matches_checked_in_fixture`） | 
 | GS24-B2 | `crates/minase/src/diagnostics/nn_fixture.rs::run` | 生成したバイト列を書いてから件数を報告する代わりに、空のファイルを書いて同じ件数を報告する。 | [GS24-B2.patch](patches/GS24-B2.patch) | `crates/minase/src/protocol/usi/tests/nn_diagnostics.rs::nn_fixture_works_with_mcts_without_rules_or_preparation_and_overwrites` | ネット、置換表、履歴の表、実探索、子プロセス | 検出（`diagnostics::nn_fixture::tests::generated_jsonl_matches_checked_in_fixture`、`protocol::usi::tests::nn_diagnostics::nn_fixture_works_with_mcts_without_rules_or_preparation_and_overwrites`） | 
