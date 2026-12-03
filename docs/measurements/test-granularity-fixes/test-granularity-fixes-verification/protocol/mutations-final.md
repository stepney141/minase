# プロトコルのセッションと診断の変異検査

対象はコミット `6fc879561133aad616128ef226afe5749b2b34a8` の22候補である。
フェーズ0で固定した111件と、人数の変更時の共有表の大きさを検査する追加の組B（GP02-B3）を当てた。
組Aは基点のテストが検出した変異であり、組Bはテストの検出の弱さと新しい契約を検査する変異である。

| 組 | 検出 | 生存 | 差分のレビューで判定 | 適用不可 |
|---|---:|---:|---:|---:|
| A | 66 | 0 | 0 | 0 |
| B | 45 | 0 | 1 | 0 |

## 実行方法

変異なしで担当のテストを実行し、重複を除いた78件のうち78件が通ることを確認した。
下表のCargo対象とテストの完全名を指定した。GP02-B3だけは同じ実行で二つの担当テストを指定した。
変異は1件ずつ適用し、テスト後に戻して `git status --short` が空であることを確かめた。
担当のテストの失敗だけを検出に数え、コンパイルの失敗、期限超過、テスト名が一致せず対象を実行しない場合は数えない。
フェーズ0のパッチと、フェーズ1のソースに合わせたパッチを使用した。最終のソースに合わせて作り直したパッチは0件であり、基点では適用できなかった6件も最終のソースには適用できた。

```bash
unset XDG_CACHE_HOME RUSTUP_TOOLCHAIN
export CARGO_BUILD_JOBS=3 RUST_TEST_THREADS=3
# 下表で指定する例: cargo_target=(--lib); tests=(protocol::usi::tests::unprepared_native_commands_do_not_allocate_tables)
nice -n 10 cargo test --locked -p minase "${cargo_target[@]}" \
  --config profile.dev.package.minase.opt-level=0 \
  --config profile.dev.package.minase.debug=0 \
  -- --exact --test-threads=3 "${tests[@]}"
# 各変異の実行の前に git apply、実行後に git apply -R と git status --short を行う。
```

GH04-B3の握手テストは、CECPで使わない探索器が作られたかを観測しない。
`crates/minase/src/bin/minase/engine.rs` の `run` はCECPとαβ探索の組に `CecpProtocol::new` だけを選び、そのコンストラクタに探索器の構築が一つあることを差分で確認した。

## 変異別の結果

| 番号とパッチ | 組 | 置き換え | Cargo対象 | 担当テスト | 結果 |
|---|---|---|---|---|---|
| [GH01-A1](patches/GH01-A1.patch) | A | spinの閉区間を、上限を除く半開区間に換える。 | `--lib` | `harness::engine::probe::tests::usi_declaration_values_are_validated_by_type` | 検出 |
| [GH01-A2](patches/GH01-A2.patch) | A | 候補全体を照合する代わりに、comboの候補の先頭語だけを照合する。 | `--lib` | `harness::engine::probe::tests::usi_declaration_values_are_validated_by_type` | 検出 |
| [GH01-A3](patches/GH01-A3.patch) | A | checkの真偽をUSIのリテラルで照合する代わりに、大小を区別せず照合する。 | `--lib` | `harness::engine::probe::tests::usi_declaration_values_are_validated_by_type` | 検出 |
| [GH01-A4](patches/GH01-A4.patch) | A | 未対応型を拒否する代わりに、任意の値を受理する。 | `--lib` | `harness::engine::probe::tests::usi_declaration_values_are_validated_by_type` | 検出 |
| [GH01-A5](patches/GH01-A5.patch) | A | spinの非整数を拒否する代わりに、解析に失敗した値を最小値として受理する。 | `--lib` | `harness::engine::probe::tests::usi_declaration_values_are_validated_by_type` | 検出 |
| [GH01-A6](patches/GH01-A6.patch) | A | 名前に空白を含む宣言名を全語で照合する代わりに、先頭語だけを照合する。 | `--lib` | `harness::engine::probe::tests::usi_declaration_names_are_exact_and_unique` | 検出 |
| [GH01-A7](patches/GH01-A7.patch) | A | 同一名の宣言を重複として拒否する代わりに、最初の宣言を採る。 | `--lib` | `harness::engine::probe::tests::usi_declaration_names_are_exact_and_unique` | 検出 |
| [GH01-B1](patches/GH01-B1.patch) | B | 値の検査が成功してから初期化へ進む代わりに、検査前に設定とisreadyを送る。 | `--lib` | `harness::engine::probe::tests::probe_does_not_initialize_after_invalid_options` | 検出 |
| [GH02-A1](patches/GH02-A1.patch) | A | 同じ値の再報告も重複として拒否する代わりに、最初と同一の報告は無視する。 | `--lib` | `harness::engine::process::tests::checksum_reporting_distinguishes_duplicate_and_invalid` | 検出 |
| [GH02-A2](patches/GH02-A2.patch) | A | 不正な検査和は型付き形式エラーになる代わりに、未報告として読み続ける。 | `--lib` | `harness::engine::process::tests::checksum_reporting_distinguishes_duplicate_and_invalid` | 検出 |
| [GH02-A3](patches/GH02-A3.patch) | A | 各局開始で報告値と保存値が一致しなければ拒否する代わりに、報告なしを常に許す。 | `--lib` | `harness::engine::network_tests::game_start_preserves_typed_network_error_and_engine_side` | 検出 |
| [GH02-A4](patches/GH02-A4.patch) | A | 再開では報告値と保存値が一致しなければ拒否する代わりに、保存値がない場合は報告値を問わない。 | `--bin minase` | `match_runner::resume::tests::resume_preserves_typed_network_error_and_engine_side` | 検出 |
| [GH02-B1](patches/GH02-B1.patch) | B | 重複と形式エラーを区別する代わりに、重複行の値が不正なら形式エラーを優先する。 | `--lib` | `harness::engine::process::tests::checksum_reporting_distinguishes_duplicate_and_invalid` | 検出 |
| [GH03-A1](patches/GH03-A1.patch) | A | option名は型指定の前を全語つなぐ代わりに、先頭語だけを採る。 | `--lib` | `harness::engine::cecp::tests::feature_lines_preserve_full_option_names_and_done` | 検出 |
| [GH03-A2](patches/GH03-A2.patch) | A | RuleSetの宣言があるときだけ送る代わりに、似た名前の宣言でも送る。 | `--lib` | `harness::engine::tests::cecp_initialization_sends_ruleset_only_when_declared` | 検出 |
| [GH03-A3](patches/GH03-A3.patch) | A | 宣言されたRuleSetをnewより前に送る代わりに、newの後に送る。 | `--lib` | `harness::engine::tests::cecp_initialization_sends_ruleset_only_when_declared` | 検出 |
| [GH03-B1](patches/GH03-B1.patch) | B | done=1がある行の末尾まで読む代わりに、done=1の直後で打ち切る。 | `--lib` | `harness::engine::cecp::tests::feature_lines_preserve_full_option_names_and_done` | 検出 |
| [GH04-A1](patches/GH04-A1.patch) | A | 必須のpingの機能拒否でセッションを終了する代わりに、任意機能と同様に無視する。 | `--lib` | `protocol::cecp::tests::required_feature_rejections_terminate_the_session` | 検出 |
| [GH04-A2](patches/GH04-A2.patch) | A | 未知コマンドには未知の応答を返す代わりに、未対応の応答へ分類する。 | `--lib` | `protocol::cecp::tests::commands_return_the_documented_response` | 検出 |
| [GH04-A3](patches/GH04-A3.patch) | A | 受理されたnewでネットを準備してから対局を開始する代わりに、準備せず開始する。 | `--test network_loading` | `cecp_new_prepares_before_returning` | 検出 |
| [GH04-A4](patches/GH04-A4.patch) | A | 規則未設定のnewだけを致命的エラーとして扱う代わりに、goも致命的にする。 | `--lib` | `protocol::cecp::tests::ruleset_rejections_keep_session_alive_except_new` | 検出 |
| [GH04-A5](patches/GH04-A5.patch) | A | 反復禁止と運動規則違反の別の応答を返す代わりに、両方を運動規則違反として報告する。 | `--lib` | `protocol::cecp::tests::illegal_moves_use_the_two_canonical_forms` | 検出 |
| [GH04-A6](patches/GH04-A6.patch) | A | CECPの手番をSFENと逆に変換する代わりに、受け取った記号をそのまま渡す。 | `--lib` | `protocol::cecp::tests::setboard_takes_two_fields_ignores_extras_and_fails_atomically` | 検出 |
| [GH04-B1](patches/GH04-B1.patch) | B | CECPとMCTSの組を開始前に拒否する代わりに、MCTSを作って起動へ進む。 | `--test search_cli` | `cecp_rejects_mcts_at_startup` | 検出 |
| [GH04-B2](patches/GH04-B2.patch) | B | CECPの組をCECPのセッションへ渡す代わりに、USIのセッションへ誤って渡す。 | `--test search_cli` | `cecp_alpha_beta_responds_to_protover` | 検出 |
| [GH04-B3](patches/GH04-B3.patch) | B | 選んだCECPセッションだけが探索器を作る代わりに、使わないUSI側の探索器も先に作る。 | `--test search_cli` | `cecp_alpha_beta_responds_to_protover` | 差分のレビューで判定（握手は成功） |
| [GH05-A1](patches/GH05-A1.patch) | A | RuleSetをVariantの直前に宣言する代わりに、直後に宣言する。 | `--lib` | `protocol::usi::tests::handshake_declares_ruleset_before_variant_and_ends_with_usiok` | 検出 |
| [GH05-A2](patches/GH05-A2.patch) | A | 現在の先獅子の位置を拡張SFENへ渡す代わりに、先獅子の位置を欠落させる。 | `--lib` | `protocol::usi::tests::diagnostic_sfen_round_trips_all_position_state` | 検出 |
| [GH05-A3](patches/GH05-A3.patch) | A | 既存のpositionの末尾に増えた着手を適用する代わりに、最後に増えた着手を落とす。 | `--lib` | `protocol::usi::tests::article_31_incremental_and_replaced_positions_match_full_replay` | 検出 |
| [GH05-A4](patches/GH05-A4.patch) | A | 最初の無効なRuleSetを受けたらセッションを未設定に保つ代わりに、エラーを出してJCSAのセッションを作る。 | `--lib` | `protocol::usi::tests::article_33_invalid_first_ruleset_keeps_the_session_unset` | 検出 |
| [GH05-B1](patches/GH05-B1.patch) | B | ネイティブの履歴を準備時まで作らない代わりに、探索器の構築時に作る。 | `--lib` | `protocol::usi::tests::unprepared_native_commands_do_not_allocate_tables` | 検出 |
| [GH05-B2](patches/GH05-B2.patch) | B | 履歴を準備時に確保する代わりに、準備の確保を省き最初のgoで初めて確保する。 | `--lib` | `protocol::usi::tests::isready_allocates_configured_history_before_go` | 検出 |
| [GH05-B3](patches/GH05-B3.patch) | B | 再準備で履歴の内容を保持する代わりに、確保済みの全履歴を消す。 | `--lib` | `protocol::usi::tests::history::repeated_isready_preserves_every_history_sentinel` | 検出 |
| [GH05-B4](patches/GH05-B4.patch) | B | ローカルの履歴は構築時に用意する代わりに、ネイティブと同様に準備まで持たない。 | `--lib` | `protocol::usi::local::tests::local_searcher_owns_history_before_ready_or_go` | 検出 |
| [GH05-B5](patches/GH05-B5.patch) | B | 未準備での明示ハッシュはその場で確保する代わりに、未準備なら成功だけ返して確保しない。 | `--lib` | `protocol::usi::tests::explicit_hash_allocates_tt_before_ready_without_allocating_history` | 検出 |
| [GH05-B6](patches/GH05-B6.patch) | B | 末尾の表記を解析できず以前のトークン履歴が残っていてもgoを拒否する代わりに、その場合だけ以前の局面で探索を受理する。 | `--lib` | `protocol::usi::tests::invalid_position_replacement_leaves_game_but_blocks_search` | 検出 |
| [GH06-A1](patches/GH06-A1.patch) | A | ゼロを不正なシードとする代わりに、既定シードと同一視して成功させる。 | `--bin minase` | `usi_random::tests::seed_zero_is_rejected` | 検出 |
| [GH06-A2](patches/GH06-A2.patch) | A | 指定したSeedで乱数生成器を作り直す代わりに、現在の乱数生成器を保持する。 | `--bin minase` | `usi_random::tests::identical_seeds_reproduce_identical_outputs` | 検出 |
| [GH06-B1](patches/GH06-B1.patch) | B | 規則指定済みのrandomのisreadyは探索器を準備しない代わりに、αβのisreadyに委譲する。 | `--bin minase` | `usi_random::tests::random_isready_leaves_search_resources_unprepared` | 検出 |
| [GH06-B2](patches/GH06-B2.patch) | B | randomが持つ未準備αβ探索器に履歴を確保しない代わりに、構築時に履歴を作る。 | `--bin minase` | `usi_random::tests::random_isready_leaves_search_resources_unprepared` | 検出 |
| [GH07-A1](patches/GH07-A1.patch) | A | 受理済みDrawValueの変更時だけ表を消す代わりに、同じ値の指定でも消す。 | `--lib` | `protocol::usi::tests::draw_values_clear_tables_only_on_a_change` | 検出 |
| [GH07-A2](patches/GH07-A2.patch) | A | 位置補正の共有表も初期化する代わりに、その表だけ古い値を残す。 | `--lib` | `search::alphabeta::tests::capture_history::history_tables_reset_both_workers_and_shared_tables` | 検出 |
| [GH07-A3](patches/GH07-A3.patch) | A | 全ワーカーの補正表を消す代わりに、2人目のワーカーだけ古い補正値を残す。 | `--lib` | `search::alphabeta::tests::capture_history::history_tables_reset_both_workers_and_shared_tables` | 検出 |
| [GH07-B1](patches/GH07-B1.patch) | B | 同じ人数の指定で表を保持する代わりに、その場合も表を消す。 | `--lib` | `protocol::cecp::tests::unchanged_and_rejected_cecp_cores_keep_history_and_tt` | 検出 |
| [GH08-A1](patches/GH08-A1.patch) | A | MultiPVの最小値1を受理する代わりに、2を最小値とする。 | `--lib` | `protocol::usi::tests::multipv::multipv_setting_reaches_the_request_at_both_bounds` | 検出 |
| [GH08-A2](patches/GH08-A2.patch) | A | MultiPVが2以上のときrankを表示する代わりに、3以上のときだけ表示する。 | `--lib` | `protocol::usi::tests::multipv::fixed_pv_events_display_rank_only_for_multi_pv` | 検出 |
| [GH08-A3](patches/GH08-A3.patch) | A | 記録したMultiPVを実ワーカーの要求へ渡す代わりに、常に1を渡す。 | `--lib` | `protocol::usi::tests::multipv::real_worker_produces_a_distinct_second_pv` | 検出 |
| [GH08-A4](patches/GH08-A4.patch) | A | 範囲外のMultiPVを拒否して以前の設定を保つ代わりに、拒否時に1へ戻す。 | `--lib` | `protocol::usi::tests::multipv::rejected_multipv_keeps_the_previous_request_value` | 検出 |
| [GH08-B1](patches/GH08-B1.patch) | B | 受理した35856をそのまま保持する代わりに、35856だけ2へ丸める。 | `--lib` | `protocol::usi::tests::multipv::multipv_setting_reaches_the_request_at_both_bounds` | 検出 |
| [GH09-A1](patches/GH09-A1.patch) | A | 投了閾値の上限99999を含む範囲を、上限を除く範囲に換える。 | `--lib` | `protocol::usi::tests::resign_value_validates_bounds_and_keeps_previous_value` | 検出 |
| [GH09-A2](patches/GH09-A2.patch) | A | 負の閾値と等しい場合に投了する代わりに、負の閾値未満だけで投了する。 | `--lib` | `protocol::usi::tests::fixed_scores_resign_at_signed_threshold_only` | 検出 |
| [GH09-A3](patches/GH09-A3.patch) | A | 反復帯を投了から除く代わりに、他の評価値と同じように扱う。 | `--lib` | `protocol::usi::tests::fixed_scores_resign_at_signed_threshold_only` | 検出 |
| [GH09-A4](patches/GH09-A4.patch) | A | 深さ1以上の完了だけで投了する代わりに、深さ0も許す。 | `--lib` | `protocol::usi::tests::fixed_scores_resign_at_signed_threshold_only` | 検出 |
| [GH09-B1](patches/GH09-B1.patch) | B | 採用した完了値を投了の判断へ渡す代わりに、途中結果の下界があればそちらを渡す。 | `--lib` | `protocol::usi::tests::fixed_completion_resigns_on_completed_score_not_partial_bound` | 検出 |
| [GH09-B2](patches/GH09-B2.patch) | B | 負側だけを閾値と照合する代わりに、勝ち側の大きな絶対値でも投了する。 | `--lib` | `protocol::usi::tests::fixed_scores_resign_at_signed_threshold_only` | 検出 |
| [GH10-A1](patches/GH10-A1.patch) | A | 受理したVerboseMoveStatsを保存する代わりに、その真偽を反転して保存する。 | `--lib` | `protocol::usi::tests::mcts_options::verbose_movestats_setting_accepts_checks_and_preserves_rejected_value` | 検出 |
| [GH10-B1](patches/GH10-B1.patch) | B | 完了した先読みでも返却された探索器の統計を出す代わりに、先読みの間は統計を省く。 | `--lib` | `protocol::usi::tests::mcts_options::verbose_movestats_completed_ponder_emits_before_release_once` | 検出 |
| [GH10-B2](patches/GH10-B2.patch) | B | 自然終了した先読みではPVと統計だけを出して結果を保留する代わりに、完了と同時に結果を解放する。 | `--lib` | `protocol::usi::tests::multipv::fixed_multipv_completion_holds_until_release_and_keeps_ranks` | 検出 |
| [GH10-B3](patches/GH10-B3.patch) | B | 破棄した終了イベントを無出力にする代わりに、その統計も出力する。 | `--lib` | `protocol::usi::tests::mcts_options::discarded_mcts_search_does_not_emit_returned_move_stats` | 検出 |
| [GH11-A1](patches/GH11-A1.patch) | A | 有効なL4を他の規則コードと同様に受理する代わりに、L4を含む規則集合を拒否する。 | `--lib` | `protocol::usi::tests::mcts_options::every_rule_code_reaches_the_go_request` | 検出 |
| [GH11-B1](patches/GH11-B1.patch) | B | 探索の局面の写しを現在の着手規則で作る代わりに、着手規則をJCSAに固定する。 | `--lib` | `protocol::usi::tests::mcts_options::every_rule_code_reaches_the_go_request` | 検出 |
| [GH11-B2](patches/GH11-B2.patch) | B | 現在の規則で合法な手を問い合わせへ渡す代わりに、同じ盤をJCSAで解釈して手を選ぶ。 | `--lib` | `protocol::usi::tests::mcts_options::eval_reports_moves_present_and_absent_under_two_rules` | 検出 |
| [GH11-B3](patches/GH11-B3.patch) | B | MCTSへ渡す対局の写しには実際の規則を保つ代わりに、非JCSAの対局をJCSAの対局として載せる。 | `--lib` | `protocol::usi::tests::mcts_options::every_rule_code_reaches_the_go_request` | 検出 |
| [GH12-A1](patches/GH12-A1.patch) | A | 各行を書いた直後にフラッシュする代わりに、書き込むだけにする。 | `--lib` | `protocol::usi::diagnostics::tests::diagnostics_flush_every_line` | 検出 |
| [GH12-A2](patches/GH12-A2.patch) | A | 反復のrun番号を1から始める代わりに、0から始める。 | `--lib` | `diagnostics::bench::tests::measured_bench_runs_report_one_based_numbers` | 検出 |
| [GH12-A3](patches/GH12-A3.patch) | A | 偶数個なら中央の2値の平均を切り捨てる代わりに、上側の中央値を返す。 | `--lib` | `diagnostics::bench::tests::medians_handle_odd_samples_and_truncate_even_integers` | 検出 |
| [GH12-B1](patches/GH12-B1.patch) | B | 計測された各反復のdepthとnodesから中央値を作る代わりに、最初の反復だけを採る。 | `--lib` | `diagnostics::bench::tests::bench_report_uses_distinct_measured_values_for_medians` | 検出 |
| [GH12-B2](patches/GH12-B2.patch) | B | ウォームアップは診断への出力を抑える代わりに、各局面の報告を出す。 | `--lib` | `protocol::usi::tests::diagnostics::bench_command_reports_only_requested_measured_runs` | 検出 |
| [GH13-A1](patches/GH13-A1.patch) | A | 診断の失敗の型付き原因をio::Errorに保持する代わりに、原因を文字列にする。 | `--lib` | `protocol::usi::diagnostics::tests::finish_preserves_runtime_failure_source_without_end` | 検出 |
| [GH13-A2](patches/GH13-A2.patch) | A | 診断の実行が失敗したら終端を出さない代わりに、エラーの直後に成功と同じ終端を出す。 | `--lib` | `protocol::usi::diagnostics::tests::finish_preserves_runtime_failure_source_without_end` | 検出 |
| [GH13-A3](patches/GH13-A3.patch) | A | benchの実行結果をfinishに渡して原因付きで終了する代わりに、失敗を引数エラーと同じ非致命的な応答にする。 | `--lib` | `protocol::usi::diagnostics::tests::bench_allocation_failure_retains_its_cause_and_stops_the_session` | 検出 |
| [GH13-B1](patches/GH13-B1.patch) | B | セッションの実行時エラーを終了コード1へ写す代わりに、診断と同じ報告を出して終了コード0で終える。 | `--test debugging_tools` | `diagnostic_write_failure_ends_the_process` | 検出 |
| [GH13-B2](patches/GH13-B2.patch) | B | 出力先作成の失敗をfinishへ渡して終了する代わりに、エラー行を出して次のコマンドへ進む。 | `--test debugging_tools` | `diagnostic_write_failure_ends_the_process` | 検出 |
| [GH14-A1](patches/GH14-A1.patch) | A | 1から指定局数まで昇順に実行する代わりに、降順に実行する。 | `--lib` | `protocol::usi::tests::nn_diagnostics::random_play_batch_and_single_share_distinct_seeded_move_sequences` | 検出 |
| [GH14-B1](patches/GH14-B1.patch) | B | 局番号をシード派生へ渡す代わりに、どの局にも初局のシードを使う。 | `--lib` | `protocol::usi::tests::nn_diagnostics::random_play_batch_and_single_share_distinct_seeded_move_sequences` | 検出 |
| [GH14-B2](patches/GH14-B2.patch) | B | verboseなら全着手を番号付きで報告する代わりに、局の見出しだけを報告する。 | `--lib` | `protocol::usi::tests::nn_diagnostics::random_play_batch_and_single_share_distinct_seeded_move_sequences` | 検出 |
| [GP01-A1](patches/GP01-A1.patch) | A | 上限を含む整数範囲を、上限を含まない範囲に換える。 | `--lib` | `protocol::usi::tests::native_usi_threads_256_reaches_the_searcher` | 検出 |
| [GP01-A2](patches/GP01-A2.patch) | A | 256を含むCECPの検査を、256で拒否する検査に換える。 | `--lib` | `protocol::cecp::tests::native_cecp_cores_256_reaches_the_searcher` | 検出 |
| [GP01-A3](patches/GP01-A3.patch) | A | 宣言名をASCIIの大小を無視して照合する代わりに、大小を区別する。 | `--lib` | `protocol::usi::tests::threads_accepts_boundaries_and_rejects_invalid_values` | 検出 |
| [GP01-A4](patches/GP01-A4.patch) | A | ローカルにハッシュだけを宣言する代わりに、Threadsも宣言する。 | `--lib` | `protocol::usi::local::tests::local_options_use_configured_declarations_and_reject_undeclared_options` | 検出 |
| [GP01-B1](patches/GP01-B1.patch) | B | 検査済みの256をそのまま保存する代わりに、上限ちょうどのときだけ2を保存する。 | `--lib` | `protocol::usi::tests::native_usi_threads_256_reaches_the_searcher` | 検出 |
| [GP01-B2](patches/GP01-B2.patch) | B | 型付きThreadsの上限256を受理する代わりに、値256だけを範囲外にする。 | `--lib` | `search::searcher::tests::threads_declaration_accepts_exact_bounds` | 検出 |
| [GP02-A1](patches/GP02-A1.patch) | A | 人数を変更したときに履歴の表を新しい人数で作り直す処理を省く。 | `--lib` | `protocol::usi::tests::history::changed_usi_threads_rebuild_histories_but_keep_tt` | 検出 |
| [GP02-A2](patches/GP02-A2.patch) | A | 同一人数を指定したら履歴を保つ代わりに、表を消す。 | `--lib` | `protocol::usi::tests::history::unchanged_and_rejected_usi_threads_keep_history_and_tt` | 検出 |
| [GP02-B1](patches/GP02-B1.patch) | B | 人数が変更されたときにCECPの置換表を消す処理を省く。 | `--lib` | `protocol::cecp::tests::changed_cecp_cores_clear_tt_and_rebuild_history` | 検出 |
| [GP02-B2](patches/GP02-B2.patch) | B | USIの人数変更で置換表を保持する代わりに、既存の置換表も消す。 | `--lib` | `protocol::usi::tests::history::changed_usi_threads_rebuild_histories_but_keep_tt` | 検出 |
| [GP02-B3](patches/GP02-B3.patch) | B | 探索人数を変更したとき、ワーカー別の表は新人数で作るが、共有の局面補正とpawnの表は旧人数で作る。 | `--lib` | `protocol::usi::tests::history::changed_usi_threads_rebuild_histories_but_keep_tt`、`protocol::cecp::tests::changed_cecp_cores_clear_tt_and_rebuild_history` | 検出（両テストが失敗） |
| [GS05-A1](patches/GS05-A1.patch) | A | ワーカーが終わるときそのスレッドの計数を回収する代わりに、破棄する。 | `--lib` | `eval::nnue::stats::tests::joined_workers_add_distinct_accumulator_counts` | 検出 |
| [GS05-A2](patches/GS05-A2.patch) | A | 集約済みの計数を取り出して0に戻す代わりに、返すだけにする。 | `--lib` | `eval::nnue::stats::tests::joined_workers_add_distinct_accumulator_counts` | 検出 |
| [GS05-B1](patches/GS05-B1.patch) | B | ベンチ開始前に前の計数を捨てる代わりに、今回の回収に混ぜる。 | `--lib` | `diagnostics::bench::tests::small_bench_discards_previous_counts_and_collects_joined_workers` | 検出 |
| [GS05-B2](patches/GS05-B2.patch) | B | 各局面のワーカー終了後に値を回収する代わりに、探索を始める前に回収する。 | `--lib` | `diagnostics::bench::tests::small_bench_discards_previous_counts_and_collects_joined_workers` | 検出 |
| [GS13-A1](patches/GS13-A1.patch) | A | 範囲外の値をOutOfRangeに分類する代わりに、型が違うInvalidValueへ分類する。 | `--lib` | `search::searcher::tests::declared_options_distinguish_wrong_type_from_out_of_range` | 検出 |
| [GS13-A2](patches/GS13-A2.patch) | A | 宣言と異なる値の型をInvalidValueに分類する代わりに、未知の名前へ分類する。 | `--lib` | `search::searcher::tests::declared_options_distinguish_wrong_type_from_out_of_range` | 検出 |
| [GS13-A3](patches/GS13-A3.patch) | A | 未宣言の名前をUnknownOptionに分類する代わりに、不正な値へ分類する。 | `--lib` | `search::searcher::tests::undeclared_option_preserves_the_supplied_name` | 検出 |
| [GS13-B1](patches/GS13-B1.patch) | B | 値を検査で拒否した場合に表を保持する代わりに、設定を拒否する前に履歴を消す。 | `--lib` | `search::searcher::tests::rejected_alpha_beta_setting_keeps_previous_value_and_history` | 検出 |
| [GS14-A1](patches/GS14-A1.patch) | A | NnBatchSizeの上限1024を含む代わりに、1023までにする。 | `--lib` | `search::mcts::engine::tests::batch_size_bounds_and_rejection_preserve_configuration` | 検出 |
| [GS14-A2](patches/GS14-A2.patch) | A | cudaの設定をCUDAに写す代わりに、CPUのプロバイダを返す。 | `--lib` | `search::mcts::engine::tests::backend_option_maps_to_the_selected_execution_provider` | 検出 |
| [GS14-B1](patches/GS14-B1.patch) | B | 設定値を分割の幅に使う代わりに、毎回1件ずつ渡す。 | `--lib` | `search::mcts::engine::tests::inference_boundary_batches_queries_and_preserves_raw_logits_and_query_order` | 検出 |
| [GS14-B2](patches/GS14-B2.patch) | B | 拒否したNnBatchSizeで前の幅を保持する代わりに、拒否前に既定の幅へ戻す。 | `--lib` | `search::mcts::engine::tests::batch_size_bounds_and_rejection_preserve_configuration` | 検出 |
| [GS15-A1](patches/GS15-A1.patch) | A | 百分率を浮動小数点の除算で温度にする代わりに、整数除算で丸めてから温度にする。 | `--lib` | `search::mcts::engine::tests::configured_policy_temperature_controls_fixed_logit_ratios` | 検出 |
| [GS15-A2](patches/GS15-A2.patch) | A | 温度を変更したら古い木を捨てる代わりに、前の温度で作った木を保持する。 | `--lib` | `search::mcts::engine::tests::policy_temperature_change_discards_tree_and_rebuilds_priors` | 検出 |
| [GS15-A3](patches/GS15-A3.patch) | A | 温度の下限10を受理する代わりに、最小値を11とする。 | `--lib` | `search::mcts::engine::tests::policy_temperature_bounds_and_rejection_preserve_configuration` | 検出 |
| [GS15-B1](patches/GS15-B1.patch) | B | 固定logitを設定された温度で変換する代わりに、診断の方策だけ既定の温度で変換する。 | `--lib` | `search::mcts::engine::tests::configured_policy_temperature_controls_fixed_logit_ratios` | 検出 |
| [GS15-B2](patches/GS15-B2.patch) | B | 根と葉の両方で設定温度を使う代わりに、根の処理後からは温度1.0を使う。 | `--lib` | `search::mcts::engine::tests::policy_temperature_scales_priors_in_root_and_batched_leaves` | 検出 |
| [GS19-A1](patches/GS19-A1.patch) | A | 評価ファイル切替で準備済みのネットを無効にする代わりに、古いネットを保持する。 | `--lib` | `search::alphabeta::tests::network::eval_file_reprepare_uses_the_replacement_network_score` | 検出 |
| [GS19-A2](patches/GS19-A2.patch) | A | 評価ファイル切替で履歴と置換表の内容を消す代わりに、古い内容を保持する。 | `--lib` | `search::alphabeta::tests::network::eval_file_switch_empties_history_and_tt_but_keeps_their_allocations` | 検出 |
| [GS19-B1](patches/GS19-B1.patch) | B | 評価ファイル切替で置換表を消すが確保は保つ代わりに、置換表を解放する。 | `--lib` | `search::alphabeta::tests::network::eval_file_switch_empties_history_and_tt_but_keeps_their_allocations` | 検出 |
| [GS19-B2](patches/GS19-B2.patch) | B | 評価ファイル切替で履歴の内容を消すが確保は保つ代わりに、履歴を解放する。 | `--lib` | `search::alphabeta::tests::network::eval_file_switch_empties_history_and_tt_but_keeps_their_allocations` | 検出 |
| [GS24-A1](patches/GS24-A1.patch) | A | 固定データをシード2026で生成する代わりに、2027で生成する。 | `--lib` | `diagnostics::nn_fixture::tests::generated_jsonl_matches_checked_in_fixture` | 検出 |
| [GS24-A2](patches/GS24-A2.patch) | A | 方策ラベルを現在の手番で向き付ける代わりに、常に先手で向き付ける。 | `--lib` | `diagnostics::nn_fixture::tests::generated_jsonl_matches_checked_in_fixture` | 検出 |
| [GS24-B1](patches/GS24-B1.patch) | B | 未準備のセッションでも出力を作る代わりに、ネットが準備済みのときだけ許す。 | `--lib` | `protocol::usi::tests::nn_diagnostics::nn_fixture_works_with_mcts_without_rules_or_preparation_and_overwrites` | 検出 |
| [GS24-B2](patches/GS24-B2.patch) | B | 生成したバイト列を書いてから件数を報告する代わりに、空のファイルを書いて同じ件数を報告する。 | `--lib` | `protocol::usi::tests::nn_diagnostics::nn_fixture_works_with_mcts_without_rules_or_preparation_and_overwrites` | 検出 |

## フェーズ1の検査との比較

判定が変わった変異はない。
GH07-A2とGH07-A3は、履歴表の初期化と消去の検査を引き継いだ `search::alphabeta::tests::capture_history::history_tables_reset_both_workers_and_shared_tables` で検出した。
