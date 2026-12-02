"""Pinned source substitutions and exact baseline witnesses, grouped by candidate."""
DATA = []
S = 'crates/minase/src/'
B = S + 'bin/minase/'
I = 'crates/minase/tests/'
P = 'scripts/lishogi/'


def tests(target, module, names):
    return {target: [module + name for name in names.split()]}


def combine(*sets):
    merged = {}
    for items in sets:
        for key, values in items.items():
            merged[key] = sorted(set(merged.get(key, ())) | set(values))
    return merged


def entry(id, file, function, description, witnesses, future_file, future_name, excluded, *changes):
    DATA.append(dict(id=id, file=file, function=function, description=description,
                     tests=witnesses, future=(future_file, future_name), excluded=excluded, changes=changes))


VALUE = '実対局、探索器、ネット、子プロセス、実ファイル'
FILES = '実対局、探索器、ネット、子プロセス'
WORKER = '既定容量の置換表、外部エンジン、実寸の対局'
CLI = '実エンジン、探索用の表、実対局'
SOUT = B + 'selfplay_gen/output.rs'
STEST = B + 'selfplay_gen/output/tests.rs'
SGEN = B + 'selfplay_gen/generate.rs'
NFILE = S + 'eval/nnue/file.rs'
NFORMAT = S + 'eval/nnue/network/tests/format.rs'


def selfplay(names): return tests('bin', 'selfplay_gen::output::tests::', names)


conditions = selfplay('config_mismatch_names_every_changed_field dirty_state_rejects_committed_resume_and_rewrites_without_chunks resume_compares_entire_external_network_files')
entry('GH17-A1', SOUT, 'Config::differences', '開始局面一覧の検査和の不一致を比較から除く。', conditions, STEST,
      'config_differences_report_every_changed_field', VALUE,
      ('self.openings_sha256 != saved.openings_sha256,', 'false,'))
entry('GH17-A2', SOUT, 'Config::differences', 'ネットの検査和の不一致を比較から除く。', conditions, STEST,
      'resume_rejects_changed_network_digest_without_writing', FILES,
      ('self.network_checksum != saved.network_checksum,', 'false,'))
entry('GH17-A3', SOUT, 'open_output', '保存・現在のいずれかがdirtyなら検査する代わりに、両方がdirtyのときだけ検査する。', conditions, STEST,
      'resume_rejects_dirty_committed_chunks_and_rewrites_empty_output', FILES,
      ('(saved.dirty || conditions.config.dirty)', '(saved.dirty && conditions.config.dirty)'))
entry('GH17-A4', SOUT, 'open_output', '確定塊がないdirty再開で、現在のconfigへの書き直しを省く。', conditions, STEST,
      'resume_rejects_dirty_committed_chunks_and_rewrites_empty_output', FILES,
      ('        if completed.is_empty() {\n            atomic_json(directory, "config.json", &conditions.config)?;\n        } else {\n            return Err(OutputError::DirtyResume);\n        }', '        if !completed.is_empty() {\n            return Err(OutputError::DirtyResume);\n        }'))
entry('GH17-B1', SOUT, 'open_output', '確定塊があるdirty再開で、エラーを返す前に既存configを書き換える。', conditions, STEST,
      'resume_rejects_dirty_committed_chunks_and_rewrites_empty_output', FILES,
      ('            return Err(OutputError::DirtyResume);', '            atomic_json(directory, "config.json", &conditions.config)?;\n            return Err(OutputError::DirtyResume);'))

assembly = selfplay('reassembled_teacher_matches_direct_writer_bytes reassembly_statistics_match_hand_counted_records resume_regenerates_only_the_missing_chunk completed_chunks_skip_transposition_table_construction short_and_empty_chunks_resume_across_parallelism reassembly_rejects_header_range_and_count_errors rejected_openings_resume_and_concurrency_preserve_bytes_and_statistics')
entry('GH18-A1', SOUT, 'write_teacher', '塊をファイル番号の昇順で連結する代わりに、降順で連結する。', assembly, STEST,
      'fixed_chunks_match_single_writer_bytes_including_empty_and_short_chunks', FILES,
      ('    for chunk in 0..conditions.config.chunk_count() {\n        let mut source', '    for chunk in (0..conditions.config.chunk_count()).rev() {\n        let mut source'))
entry('GH18-A2', SOUT, 'generate_chunks', '欠番だけを生成するための確定塊の除外を外す。', assembly, STEST,
      'resume_regenerates_only_the_missing_chunk', '欠番以外の実対局、既定容量の置換表、外部エンジン',
      ('        .filter(|chunk| !completed.contains_key(chunk))\n', ''))
entry('GH18-A3', SOUT, 'decode_chunk', '塊の範囲の上限を含め、次の塊の初局を現在の塊でも受理する。', assembly, STEST,
      'reassembly_rejects_header_range_and_count_errors', FILES,
      ('if !range.contains(&u64::from(game_number)) {', 'if !(range.start..=range.end).contains(&u64::from(game_number)) {'))
entry('GH18-A4', SOUT, 'decode_chunk', '塊の記録数が不足していても受理する。', assembly, STEST,
      'reassembly_rejects_header_range_and_count_errors', FILES,
      ('if actual_games != expected_games {', 'if actual_games > expected_games {'))
entry('GH18-A5', SOUT, 'decode_chunk', '塊のヘッダが生成条件と一致するか確かめない。', assembly, STEST,
      'reassembly_rejects_header_range_and_count_errors', FILES,
      ('    if header.encode_with_counts(0, 0) != expected_header.encode_with_counts(0, 0) {\n        return Err(OutputError::HeaderMismatch { chunk });\n    }', '    let _ = expected_header;'))
entry('GH18-B1', SOUT, 'generate_chunks', '並列再開では、絶対対局番号の代わりに欠番内の作業番号で開始局面を選ぶ。', assembly, STEST,
      'real_workers_reproduce_missing_chunk_across_parallelism', WORKER,
      ('                                    .and_then(|index| items.get(index))', '                                    .and_then(|game_index| items.get(if !completed_had_chunks || concurrency.get() == 1 { game_index } else { index }))'),
      ('    let next = AtomicUsize::new(0);\n    let stop = AtomicBool::new(false);', '    let completed_had_chunks = !completed.is_empty();\n    let next = AtomicUsize::new(0);\n    let stop = AtomicBool::new(false);'))

network = tests('bin', 'selfplay_gen::generate::tests::', 'generation_records_entire_network_file_checksum generation_preserves_network_file_errors_without_output')
network_decode = tests('lib', 'eval::nnue::file::tests::', 'decode_network_file_identifies_the_entire_fixture decode_network_file_preserves_format_errors')
network_format = tests('lib', 'eval::nnue::network::tests::format::', 'roundtrips_and_dispatch_for_both_structures')
entry('GH19-A1', NFILE, 'decode_network_file', '全ファイルではなく先頭4バイトだけをSHA-256の入力にする。', combine(network, network_decode), NFILE,
      'decode_network_file_hashes_both_structures_in_full', '実探索、外部ネットファイル、探索器、子プロセス',
      ('sha256: Sha256::digest(bytes).into(),', 'sha256: Sha256::digest(&bytes[..4]).into(),'))
entry('GH19-A2', S + 'eval/nnue/network/mod.rs', 'Network::decode', 'LayerStackの版をSimpleの復号器へ送る。', combine(network, network_decode, network_format), NFORMAT,
      'roundtrips_and_dispatch_for_both_structures', '実探索、外部ネットファイル、探索器、子プロセス',
      ('0x7AF3_2F21 => LayerStackNetwork::decode(bytes).map(Self::LayerStack),', '0x7AF3_2F21 => SimpleNetwork::decode(bytes).map(Self::Simple),'))
entry('GH19-B1', SGEN, 'generate', 'ロード時に求めたネットの検査和を生成条件へ渡さず、全ゼロを渡す。', network, SGEN,
      'generation_carries_external_digest_into_config_and_header', '2種類目の実ネット、複数局、既定容量の置換表',
      ('        *network.sha256(),', '        [0; 32],'))
entry('GH19-B2', SOUT, 'GenerationConditions::new', 'configでは正しい検査和を保つが、MNSDヘッダだけ全ゼロにする。', network, SGEN,
      'generation_carries_external_digest_into_config_and_header', '2種類目の実ネット、複数局、既定容量の置換表',
      ('            network_checksum,\n            TeacherKind::AlphaBeta,', '            [0; 32],\n            TeacherKind::AlphaBeta,'))

ZOUT = B + 'zero_selfplay/output.rs'
ZGAME = B + 'zero_selfplay/game.rs'
ZTEST = B + 'zero_selfplay/tests.rs'
ZGTEST = B + 'zero_selfplay/game/tests.rs'
zsave = tests('bin', 'zero_selfplay::tests::', 'article_33_6_lishogi_rules_are_saved_in_mnsd_headers_and_config start_position_is_saved_in_config_and_summary_with_cli_spelling changed_or_missing_start_position_rejects_resume_without_rewriting_files')
entry('GH20-A1', ZOUT, 'Config::differences', '開始局面の不一致を比較から除く。', zsave, ZTEST,
      'resume_rejects_changed_or_missing_start_position_without_writes', FILES,
      ('self.start_position != saved.start_position,', 'false,'))
entry('GH20-A2', ZOUT, 'open_directory', '開始局面の必須欄がない場合に、要求された開始局面を補って読み込む。', zsave, ZTEST,
      'resume_rejects_changed_or_missing_start_position_without_writes', FILES,
      ('        let saved: Config = serde_json::from_reader(BufReader::new(File::open(config_path)?))?;', '        let mut value: serde_json::Value = serde_json::from_reader(BufReader::new(File::open(config_path)?))?;\n        if value.get("start_position").is_none() {\n            value["start_position"] = serde_json::to_value(config.start_position)?;\n        }\n        let saved: Config = serde_json::from_value(value)?;'))
entry('GH20-B1', ZOUT, 'generate', '確定塊を集計するとき、開始局面をconfigからsummaryへ渡さず初期配置に固定する。', zsave, ZTEST,
      'saved_start_position_matches_cli_spelling_in_config_and_summary', FILES,
      ('summarize(&chunks, target_positions, config.start_position)', 'summarize(&chunks, target_positions, super::cli::StartPosition::Initial)'))
entry('GH20-B2', ZOUT, 'generate', 'configの規則は変えず、MNSDヘッダへJCSAの規則を渡す。', zsave, ZTEST,
      'chunk_header_and_config_preserve_rules', '実ネット、外部エンジン、複数局',
      ('        config.rules.clone(),\n        config.generation_commit.clone(),', '        minase_core::Rules::JCSA.to_string(),\n        config.generation_commit.clone(),'))
entry('GH20-B3', ZOUT, 'open_directory', '設定の不一致を拒否する前に、要求された設定でconfigを書き換える。', zsave, ZTEST,
      'resume_rejects_changed_or_missing_start_position_without_writes', FILES,
      ('            return Err(Error::ConfigMismatch(differences));', '            atomic_json(directory, "config.json", config)?;\n            return Err(Error::ConfigMismatch(differences));'))

zrecord = tests('bin', 'zero_selfplay::tests::', 'all_searches_and_resignations_are_recorded_in_one_training_file_per_chunk')
zlocal = tests('bin', 'zero_selfplay::game::tests::', 'resignation_obeys_ply_threshold_and_approximation_boundaries every_tenth_game_disables_resignation_and_other_games_resign_at_ply_ten calibration_uses_each_sides_minimum_including_the_first_ten_positions missing_side_in_calibration_is_a_typed_error')
zresign = combine(zrecord, zlocal)
entry('GH21-A1', ZGAME, 'PlayingGame::new', '校正局の周期を1、11、21から10、20へずらす。', zresign, ZGTEST,
      'resignation_calibration_is_selected_by_game_number', VALUE,
      ('number.checked_sub(1).ok_or(Error::UnexpectedGame(number))? % 10 == 0', 'number.checked_sub(1).ok_or(Error::UnexpectedGame(number))? % 10 == 9'))
entry('GH21-A2', ZGAME, 'should_resign', '10手に達した直後はまだ投了しない境界に変える。', zresign, ZGTEST,
      'resignation_obeys_ply_threshold_and_approximation_boundaries', VALUE,
      ('ply >= 10 && f64::from(value) < threshold', 'ply > 10 && f64::from(value) < threshold'))
entry('GH21-A3', ZGAME, 'should_resign', '評価値と閾値が同じときも投了する。', zresign, ZGTEST,
      'resignation_obeys_ply_threshold_and_approximation_boundaries', VALUE,
      ('f64::from(value) < threshold && !root.has_approximate_result()', 'f64::from(value) <= threshold && !root.has_approximate_result()'))
entry('GH21-A4', ZGAME, 'PlayingGame::advance', '校正で色ごとの最小値ではなく最大値を保存する。', zresign, ZGTEST,
      'calibration_uses_each_sides_minimum_including_the_first_ten_positions', VALUE,
      ('previous.min(decision.raw_value)', 'previous.max(decision.raw_value)'))
entry('GH21-A5', ZOUT, 'Counts::add', '塊の件数は足すが、校正局の記録を全体集計へ渡さない。', zresign, ZTEST,
      'calibration_and_regular_chunk_counts_are_combined', FILES,
      ('        self.resign_calibration_games\n            .extend_from_slice(&other.resign_calibration_games);\n', ''))
entry('GH21-B1', ZGAME, 'PlayingGame::advance', '投了時のエントリにも探索で選んだ着手を書き込む。', zresign, ZTEST,
      'generated_resignation_does_not_record_a_played_move', '実ネット、外部エンジン、複数局',
      ('                    if self.resigned {\n                        None\n                    } else {\n                        Some(decision.mv)\n                    },', '                    Some(decision.mv),'))
entry('GH21-B2', ZGAME, 'PlayingGame::finish', '投了ではない終局から着手も探索値もない終端エントリを落とす。', combine(zresign, tests('bin', 'zero_selfplay::game::tests::', 'a_searched_move_can_end_in_a_mate_in_three_win_for_the_next_side proven_root_stops_before_budget_and_terminal_move_has_an_unsearched_last_entry')), ZTEST,
      'generated_calibration_continues_then_records_a_terminal_entry', '実ネット、外部エンジン、複数局',
      ('        if !self.resigned {\n            self.entries.push(', '        if self.resigned {\n            self.entries.push('))

LV = B + 'lishogi_import/validation.rs'
LVT = B + 'lishogi_import/validation/tests.rs'
LI = I + 'lishogi_validation.rs'
lvin = tests('bin', 'lishogi_import::validation::tests::', 'invalid_input_has_the_specific_cause_and_line_number failed_report_creation_removes_the_new_mnsd')
lvcli = tests('lishogi_validation', '', 'replay_exclusions_keep_input_order_and_accepted_numbers_have_no_gaps real_games_round_trip_with_lishogi_headers_moves_and_terminal_entries invalid_input_contract_reports_line_and_removes_output existing_output_or_report_is_preserved_without_creating_the_other')
lv = combine(lvin, lvcli)
entry('GH23-A1', LV, 'recorded_result', 'initialSfenが存在する行の拒否を省略する。', lv, LVT,
      'input_contract_reports_the_specific_field_and_line', VALUE,
      ('    if input.initial_sfen.is_some() {\n        return Err(data_error(ContractError::InitialSfen { line }));\n    }\n', ''))
entry('GH23-A2', LV, 'recorded_result', '不明な終局理由をStatusとして拒否せず、Winnerに分類する。', lv, LVT,
      'input_contract_reports_the_specific_field_and_line', VALUE,
      ('_ => return Err(data_error(ContractError::Status { line })),', '_ => return Err(data_error(ContractError::Winner { line })),'))
entry('GH23-A3', LV, 'replay', '投了以外の終局は勝者と理由を照合する代わりに、終局していれば受理する。', lv, LVT,
      'replayed_result_matches_winner_reason_and_resignation', FILES,
      ('        game.result() == Some(expected)', '        game.result().is_some()'))
entry('GH23-A4', LV, 'run', '重複IDを検出しても拒否せず、2行目を続けて処理する。', lv, LVT,
      'duplicate_id_in_two_rows_reports_the_second_line', '実探索、ネット、実寸の棋譜',
      ('            if !seen.insert(input.id.clone()) {', '            if !seen.insert(input.id.clone()) && false {'))
entry('GH23-A5', LV, 'recorded_result', '勝者の欠落または不正値をWinnerではなくStatusに分類する。', lv, LVT,
      'input_contract_reports_the_specific_field_and_line', VALUE,
      ('winner(input).ok_or_else(|| data_error(ContractError::Winner { line }))?', 'winner(input).ok_or_else(|| data_error(ContractError::Status { line }))?'))
entry('GH23-B1', LV, 'run', '受理した件数から連番を作る代わりに、入力行番号を使って除外後に欠番を作る。', lv, LI,
      'two_accepted_games_keep_order_and_have_no_gap_after_exclusion', '実探索、ネット、実寸の棋譜',
      ('u32::try_from(report.accepted + 1)', 'u32::try_from(line_number)'))
entry('GH23-B2', LV, 'replay', '終局を越えて残った手を専用の理由に分類せず、違法手として報告する。', lv, LI,
      'actual_replay_distinguishes_illegal_moves_from_moves_after_game_end', '実探索、ネット、同じ棋譜の繰り返し再生',
      ('return Err(ReplayExclusion::FinishedEarly);', 'return Err(ReplayExclusion::IllegalMove);'))
entry('GH23-B3', LV, 'run', '入力拒否または報告失敗後に作成済みMNSDを削除しない。', lv, LI,
      'invalid_input_contract_reports_line_and_removes_output', '実探索、ネット、実寸の棋譜',
      ('    if result.is_err() {\n        for path in created {\n            fs::remove_file(path)?;\n        }\n    }\n', ''))

ST = B + 'spsa_runner/tests.rs'
SA = B + 'spsa_runner/apply.rs'
SE = B + 'spsa_runner/engine.rs'


def spsa(names): return tests('bin', 'spsa_runner::tests::', names)


apply = spsa('apply_rejects_invalid_tables_without_writing apply_rejects_unrecognized_table_lines_without_writing apply_accepts_a_table_range_containing_the_session_range apply_preserves_source_and_existing_temporary_file_on_write_failure apply_changes_only_default_literals_and_preserves_all_session_files apply_preserves_indentation_trailing_space_and_crlf apply_parses_actual_search_parameter_table_and_valid_defaults apply_rounds_half_values_away_from_zero_including_negative_values apply_reports_and_preserves_parameters_not_in_session')
entry('GH24-A1', SA, 'parse_table', 'parameters!呼び出しの個数の上限を外し、複数あれば最初の表を採る。', apply, SA,
      'table_requires_exactly_one_complete_invocation', VALUE, ('if count != 1 {', 'if count == 0 {'))
entry('GH24-A2', SA, 'parse_table', '同じ係数名が再出現しても拒否しない。', apply, SA,
      'table_rejects_duplicate_parameter_names', VALUE, ('if !names.insert(entry.name.clone()) {', 'if !names.insert(entry.name.clone()) && false {'))
entry('GH24-A3', SA, 'declaration', '宣言の終端のセミコロンより後ろにコメントがあっても無視して受理する。', apply, SA,
      'invalid_table_lines_report_their_line_and_text', VALUE, ('if !tail.trim().is_empty() {', 'if !tail.trim().is_empty() && !tail.trim_start().starts_with("//") {'))
entry('GH24-A4', SA, 'replacements', '表とセッションの下限が等しいときも範囲不一致とする。', apply, SA,
      'table_bounds_may_equal_or_contain_session_bounds', VALUE, ('if entry.min > p.min || entry.max < p.max {', 'if entry.min >= p.min || entry.max < p.max {'))
entry('GH24-A5', SA, 'replacements', '開始値の比較に整数へ丸めたセッションの値を使い、小数の不一致を見落とす。', apply, SA,
      'table_start_matches_session_before_rounding', VALUE, ('if f64::from(entry.default) != p.start {', 'if f64::from(entry.default) != p.start.round() {'))
entry('GH24-B1', SA, 'apply', '表の拒否を返すが、その前にソースの末尾の空白と改行を除いて書き戻す。', apply, ST,
      'rejected_table_leaves_source_bytes_unchanged', '実対局、実エンジン、文法の全例の分の実セッション',
      ('    let entries = parse_table(&text)?;', '    let entries = parse_table(&text).inspect_err(|_| { let _ = fs::write(source, text.trim_end()); })?;'))
entry('GH24-B2', SA, 'replace_source', '既存の一時ファイルとの衝突を拒否する代わりに、そのファイルを切り詰めて書く。', apply, ST,
      'apply_preserves_source_and_existing_temporary_file_on_write_failure', CLI,
      ('.create_new(true)\n        .open(&temporary)', '.create(true)\n        .truncate(true)\n        .open(&temporary)'))

sresume = spsa('resume_accepts_rebuilt_commit_and_notifies_only_on_digest_change resume_commit_identity_includes_hash_arguments_and_working_directory resume_rejects_changed_engine_hash_and_working_directory_without_appending')
entry('GH25-A1', SE, 'check_engine_identity', 'コミット指定でも、開始時とは異なる実体のSHAなら同一のコミットを拒否する。', sresume, ST,
      'restored_commit_identity_does_not_require_the_same_binary_digest', VALUE,
      ('resolved == hash && resolved_args == args && resolved_directory == working_directory)', 'resolved == hash && resolved_args == args && resolved_directory == working_directory && sha256 == manifest.engine_sha256)'))
entry('GH25-A2', SE, 'check_engine_identity', 'コミットの実体を照合するとき、起動引数を比較しない。', sresume, ST,
      'resume_commit_identity_includes_hash_arguments_and_working_directory', VALUE,
      ('resolved == hash && resolved_args == args && resolved_directory == working_directory)', 'resolved == hash && { let _ = (resolved_args, args); true } && resolved_directory == working_directory)'))
entry('GH25-A3', SE, 'restore_engine', '開始時のSHAではなく保存したコミット識別子のSHAと照合し、通知するかを決める。', sresume, ST,
      'rebuilt_commit_notice_depends_on_session_start_digest', VALUE,
      ('    if matches!(manifest.engine, EngineIdentity::Commit { .. }) && sha256 != manifest.engine_sha256\n    {', '    if matches!(&manifest.engine, EngineIdentity::Commit { sha256: saved, .. } if &sha256 != saved) {'))
entry('GH25-B1', SE, 'restore_engine', '開始時のSHAが一致していても、保存した識別子内のSHAだけが異なれば通知する。', sresume, ST,
      'rebuilt_commit_notice_depends_on_session_start_digest', VALUE,
      ('&& sha256 != manifest.engine_sha256', '&& (sha256 != manifest.engine_sha256 || player.identity != manifest.engine)'))
entry('GH25-B2', SE, 'restore_engine', '再ビルドを受理するが、実復元から通知を出さない。', sresume, ST,
      'cached_rebuilt_commit_emits_notice_on_stderr', 'ビルド、実エンジン、実対局',
      ('        eprintln!(\n            "notice: engine SHA-256 differs from the session start: recorded={}, current={sha256}",\n            manifest.engine_sha256\n        );', '        // No notice after restoring the cached executable.'))

MR = I + 'match_runner.rs'
MST = B + 'match_runner/storage.rs'
MSU = B + 'match_runner/summary.rs'
MRP = B + 'match_runner/replay.rs'
MRE = B + 'match_report/report.rs'
PONDER = S + 'harness/ponder_stats.rs'
mcli = tests('match_runner', '', 'ponder_resume_replays_all_counts resume_records_only_invocations_that_execute_games gsprt_records_hypotheses_and_uses_them_for_each_llr gsprt_resume_checks_only_explicit_hypotheses_without_changing_saved_conditions resume_uses_recorded_hypotheses_and_restores_command_defaults')
mstats = tests('bin', 'match_runner::summary::tests::', 'recorded_gsprt_hypotheses_and_error_rates_control_statistics')
mp = combine(mcli, tests('lib', 'harness::engine::tests::', 'both_engines_ponder_hit_and_stop_on_resignation absent_illegal_and_terminal_predictions_do_not_start_ponder predictions_are_saved_when_ponder_is_disabled'))
entry('GH26-A1', MRP, 'ponder_summary', '保存済み記録を再生するとき先頭の確定ペアを集計から外す。', mcli, B + 'match_runner/replay/tests.rs',
      'ponder_summary_includes_pre_resume_pairs', FILES,
      ('    for record in store.records(target_pairs)?.values() {', '    for record in store.records(target_pairs)?.values().skip(1) {'))
entry('GH26-A2', MSU, 'ManifestMode::llr', '度数と保存済み仮説を使う代わりに、仮説を0と10に固定する。', combine(mcli, mstats), MSU,
      'completed_pairs_use_recorded_hypotheses_for_each_llr', VALUE,
      ('gsprt_llr_with_hypotheses(results, *h0_elo, *h1_elo)', '{ let _ = (h0_elo, h1_elo); gsprt_llr_with_hypotheses(results, 0.0, 10.0) }'))
entry('GH26-A3', B + 'match_runner/mod.rs', 'main', '実行する対局がない場合でも、再開の履歴の記録を始める。', mcli, MR,
      'resume_records_only_invocations_that_execute_games', '実エンジン、探索用の表、既存ペアの再対局',
      ('    if has_new_work && let Err(error) = store.begin_invocation() {', '    if let Err(error) = store.begin_invocation() {'))
entry('GH26-B1', PONDER, 'count_ponder_game', '保存済みの予想手を数えるが的中を加算しない。', mp, B + 'match_runner/replay/tests.rs',
      'saved_ponder_predictions_and_hits_are_counted_for_each_side', FILES,
      ('            counts[1 - index].hits += 1;', '            // The hit is not included in the saved-game totals.'))
entry('GH26-B2', MSU, 'integrate_pair_statistics', '取り込み後のGSPRTの中間行を出さず、最終集計だけ出す。', combine(mcli, mstats), MR,
      'non_default_hypotheses_reach_manifest_and_statistics_output', CLI,
      ('                println!(\n                    "statistics: valid_pairs={valid_pairs} pentanomial={results:?} llr={llr:.10} decision={}",\n                    decision_text(*decision)\n                );', '                let _ = decision_text(*decision);'))
entry('GH26-B3', B + 'match_runner/manifest.rs', 'run_manifest', 'コマンドから渡された仮説をmanifestで既定値0と10に戻す。', combine(mcli, mstats), MR,
      'non_default_hypotheses_reach_manifest_and_statistics_output', CLI,
      ('        mode,\n        seed,', '        mode: match mode {\n            ManifestMode::Gsprt { alpha, beta, .. } => ManifestMode::Gsprt { h0_elo: 0.0, h1_elo: 10.0, alpha, beta },\n            other => other,\n        },\n        seed,'))

manifest = combine(tests('match_runner', '', 'old_manifests_and_missing_engine_fields_are_rejected_without_writes'), tests('bin', 'match_runner::storage::tests::', 'resume_rejects_old_versions_before_decoding_new_fields_without_writes ponder_manifest_and_prediction_fields_are_required'), tests('bin', 'match_report::report::tests::', 'report_rejects_old_versions_before_decoding_new_fields'))
entry('GH27-A1', MST, 'RunStore::resume', '再開側は版7を現行版同様に扱い、新しい欄を調べる前に拒否しない。', manifest, MST,
      'resume_rejects_old_versions_before_decoding_new_fields_without_writes', FILES,
      ('if value["format_version"].as_u64() != Some(u64::from(FORMAT_VERSION)) {', 'if !matches!(value["format_version"].as_u64(), Some(v) if v == 7 || v == u64::from(FORMAT_VERSION)) {'))
entry('GH27-A2', MRE, 'report', '報告側は版7を現行版同様に扱い、新しい欄を調べる前に拒否しない。', manifest, MRE,
      'report_rejects_old_versions_before_decoding_new_fields', FILES,
      ('.is_none_or(|version| version != u64::from(FORMAT_VERSION))', '.is_none_or(|version| version != 7 && version != u64::from(FORMAT_VERSION))'))
entry('GH27-A3', MST, 'RunStore::resume', '現行版で候補のoptionsが欠けていれば、空の配列を補う。', manifest, MST,
      'resume_rejects_missing_required_engine_fields', FILES,
      ('        let value: serde_json::Value = read_json(&path.join(MANIFEST_FILE))?;', '        let mut value: serde_json::Value = read_json(&path.join(MANIFEST_FILE))?;'),
      ('        let manifest: RunManifest = serde_json::from_value(value).map_err(json_error)?;', '        if value["candidate"].get("options").is_none() { value["candidate"]["options"] = serde_json::json!([]); }\n        let manifest: RunManifest = serde_json::from_value(value).map_err(json_error)?;'))
entry('GH27-A4', MRE, 'report', '現行版で基準のnetwork_sha256が欠けていれば、nullを補う。', manifest, MRE,
      'report_rejects_missing_required_engine_fields', FILES,
      ('    let cpu = super::run_dir::measurement_machine(run_dir)?;', '    if comparison_manifest["baseline"].get("network_sha256").is_none() { comparison_manifest["baseline"]["network_sha256"] = serde_json::Value::Null; }\n    let cpu = super::run_dir::measurement_machine(run_dir)?;'))
entry('GH27-B1', MST, 'RunStore::resume', '旧版を拒否するが、拒否前にsummary.jsonを空にする。', manifest, MR,
      'resume_cli_rejects_invalid_manifest_without_writes', CLI,
      ('        if value["format_version"].as_u64() != Some(u64::from(FORMAT_VERSION)) {\n            return Err(invalid_data(format!(', '        if value["format_version"].as_u64() != Some(u64::from(FORMAT_VERSION)) {\n            fs::write(path.join(SUMMARY_FILE), b"")?;\n            return Err(invalid_data(format!('))
entry('GH27-B2', MRE, 'report', '報告が旧版を拒否するが、拒否前にsummary.jsonを空にする。', manifest, MR,
      'report_cli_rejects_invalid_manifest_without_writes', CLI,
      ('    {\n        return Err(io::Error::new(\n            io::ErrorKind::InvalidData,\n            format!(\n                "match_report requires format version', '    {\n        std::fs::write(run_dir.join("summary.json"), b"")?;\n        return Err(io::Error::new(\n            io::ErrorKind::InvalidData,\n            format!(\n                "match_report requires format version'))

PY = P + 'select_validation_games.py'
PT = P + 'test_select_validation_games.py'
python = tests('python', 'SelectionTests.', 'test_all_ten_filters_and_first_reason_priority test_bot_accounts_apply_before_and_after_titles_without_changing_priority test_missing_and_null_players_ratings_and_ai_precedence test_cap_follows_seeded_id_order_for_both_players test_original_bytes_sorted_output_and_every_report_field test_existing_output_or_report_is_unchanged test_duplicate_game_id_and_invalid_user_id_are_errors_even_on_excluded_rows test_empty_game_id_or_game_id_with_whitespace_is_an_input_error test_game_ids_allow_characters_outside_unicode_white_space test_non_integer_and_out_of_i32_range_ratings_are_input_errors test_invalid_rating_is_checked_before_exclusion test_i32_rating_boundaries_are_valid_input test_final_line_without_lf_is_an_input_error_even_if_excluded test_failed_report_creation_removes_created_output test_invalid_json_and_missing_arguments_report_one_line test_empty_input_has_zero_counts_and_a_hash')
entry('GC24-A1', PY, 'exclusion', '1600点ちょうどを合格から除く。', python, PT,
      'test_exclusion_uses_inclusive_minimum_rating_and_plies', VALUE, ('if rating < MIN_RATING:', 'if rating <= MIN_RATING:'))
entry('GC24-A2', PY, 'exclusion', '40手ちょうどを合格から除く。', python, PT,
      'test_exclusion_uses_inclusive_minimum_rating_and_plies', VALUE, ('if len(game["moves"].split()) < MIN_PLIES:', 'if len(game["moves"].split()) <= MIN_PLIES:'))
entry('GC24-A3', PY, 'exclusion', 'AIと匿名が同時に当てはまる場合に、匿名を先に報告する。', python, PT,
      'test_exclusion_preserves_first_reason_and_null_precedence', VALUE,
      ('    if any(p is not None and p.get("aiLevel") is not None for p in players):\n        return "ai"\n    if any(p is None or p.get("user") is None for p in players):\n        return "anonymous"', '    if any(p is None or p.get("user") is None for p in players):\n        return "anonymous"\n    if any(p is not None and p.get("aiLevel") is not None for p in players):\n        return "ai"'))
entry('GC24-A4', PY, 'read_players', 'i32の最大値を範囲外とする。', python, PT,
      'test_i32_rating_boundaries_are_valid_input', '大きなNDJSON、子プロセス', ('not -(2**31) <= rating < 2**31', 'not -(2**31) <= rating < 2**31 - 1'))
entry('GC24-B1', PY, 'select_games', '各行を選別するとき、その行までに判明したBOTだけを使う。', python, PT,
      'test_cli_reports_first_reason_and_detects_bots_from_later_rows', '実棋譜、大きなNDJSON、行ごとの子プロセス',
      ('rows.append((game, players, raw))', 'rows.append((game, players, raw, bot_accounts.copy()))'),
      ('for line_number, (game, players, raw) in enumerate(rows, 1):', 'for line_number, (game, players, raw, known_bots) in enumerate(rows, 1):'),
      ('reason = exclusion(game, players, bot_accounts)', 'reason = exclusion(game, players, known_bots)'))
entry('GC24-B2', PY, 'select_games', '採用した行の原文を保存せず、JSONに再符号化して保存する。', python, PT,
      'test_original_bytes_sorted_output_and_every_report_field', '実棋譜、大きなNDJSON、子プロセス',
      ('output.write(game.raw)', 'output.write((json.dumps(json.loads(game.raw)) + "\\n").encode())'))
entry('GC24-B3', PY, 'select_games', '選別結果の出力先が既にあれば、拒否する前に中身を消す。', python, PT,
      'test_existing_output_or_report_is_unchanged', '実棋譜、大きなNDJSON',
      ('            raise FileExistsError(f"output already exists: {path}")', '            if path == output_path:\n                Path(path).write_bytes(b"")\n            raise FileExistsError(f"output already exists: {path}")'))
