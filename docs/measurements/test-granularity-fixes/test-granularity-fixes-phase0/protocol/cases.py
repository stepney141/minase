DATA = []


def entry(id, file, function, description, tests, future, excluded, *changes, na=None, selector=None):
    d = dict(id=id, file=file, function=function, description=description, tests=tests,
             future=future, excluded=excluded, changes=changes)
    if na:
        d['na'] = na
    if selector:
        d['selector'] = selector
    DATA.append(d)


def lib(module, names):
    return {'lib': [module + '::' + name for name in names.split()]}


def bin_(module, names):
    return {'bin': [module + '::' + name for name in names.split()]}


U = 'protocol/usi.rs'
C = 'protocol/cecp.rs'
AB = 'search/alphabeta/engine.rs'
SE = 'search/searcher.rs'
MC = 'search/mcts/engine.rs'
PR = 'harness/engine/probe.rs'
PX = 'harness/engine/process.rs'
PD = 'protocol/usi/diagnostics.rs'
BE = 'diagnostics/bench.rs'
H = 'protocol/usi/tests/history.rs'
MV = 'protocol/usi/tests/multipv.rs'
MO = 'protocol/usi/tests/mcts_options.rs'
ND = 'protocol/usi/tests/nn_diagnostics.rs'
BD = 'protocol/usi/tests/diagnostics.rs'
FREE = 'ネット、置換表、履歴の表、実探索、子プロセス'
TABLE = '比較用の履歴一式、既定容量の置換表、実探索、子プロセス'
VALUE = 'ネット、探索用の表、実探索、子プロセス'
CHILD = 'エンジンネット、探索用の表、実探索'


def future(file, name):
    return (file, name)


def usi(names): return lib('protocol::usi::tests', names)
def cecp(names): return lib('protocol::cecp::tests', names)
def history():
    return lib('protocol::usi::tests::history', 'history_carry_usi_preserves_rejected_settings_and_unchanged_threads history_carry_usi_clears_new_games_accepted_settings_and_changed_threads')

threads = usi('threads_accepts_boundaries_and_rejects_invalid_values')
cores = cecp('cores_accepts_boundaries_and_rejects_invalid_values')
local_threads = lib('protocol::usi::local::tests', 'local_options_use_configured_declarations_and_reject_undeclared_options')
searchopts = lib('search::searcher::tests', 'alpha_beta_options_reject_unknown_names_and_out_of_range_values search_options_reject_wrong_value_kinds_without_panicking')

entry('GP01-A1', U, 'parse_spin', '上限を含む整数範囲を、上限を含まない範囲に換える。', threads,
      future(U, 'threads_accepts_boundaries_and_rejects_invalid_values'), FREE,
      ('    value\n        .parse::<usize>()\n        .ok()\n        .filter(|value| (min..=max).contains(value))', '    value\n        .parse::<usize>()\n        .ok()\n        .filter(|value| (min..max).contains(value))'))
entry('GP01-A2', C, 'parse_cores', '256を含むCECPの検査を、256で拒否する検査に換える。', cores,
      future(C, 'native_cecp_cores_256_reaches_the_searcher'), FREE,
      ('.filter(|threads| threads.get() <= 256)', '.filter(|threads| threads.get() < 256)'))
entry('GP01-A3', U, 'UsiProtocol::handle_setoption', '宣言名をASCIIの大小を無視して照合する代わりに、大小を区別する。', threads,
      future(U, 'threads_accepts_boundaries_and_rejects_invalid_values'), FREE,
      ('.find(|option| name.eq_ignore_ascii_case(option.name))', '.find(|option| name == option.name)'))
entry('GP01-A4', AB, 'Engine::options', 'ローカルにハッシュだけを宣言する代わりに、Threadsも宣言する。', local_threads,
      future('protocol/usi/local/tests.rs', 'local_options_use_configured_declarations_and_reject_undeclared_options'), 'ファイル由来のネット、既定容量の置換表、子プロセス',
      ('Settings::Local { .. } => vec![hash],', 'Settings::Local { .. } => vec![hash, SearchOption { name: "Threads", kind: SearchOptionKind::Spin { default: 1, min: 1, max: 1 } }],'))
entry('GP01-B1', AB, 'Engine::set_option', '検査済みの256をそのまま保存する代わりに、上限ちょうどのときだけ2を保存する。',
      {'lib': threads['lib'] + cores['lib'] + searchopts['lib']}, future(U, 'native_usi_threads_256_reaches_the_searcher'), FREE,
      ('NonZeroUsize::new(value).ok_or_else(|| SetOptionError::InvalidValue {', 'NonZeroUsize::new(if value == 256 { 2 } else { value }).ok_or_else(|| SetOptionError::InvalidValue {'))
entry('GP01-B2', SE, 'SearchOption::validate', '型付きThreadsの上限256を受理する代わりに、値256だけを範囲外にする。',
      {'lib': threads['lib'] + cores['lib'] + searchopts['lib']}, future(SE, 'threads_declaration_accepts_exact_bounds'), FREE,
      ('if !(min..=max).contains(&value) {', 'if !(min..=max).contains(&value) || (self.name == "Threads" && *value == 256) {'))

entry('GP02-A1', AB, 'Engine::set_option', '人数を変更したときに履歴の表を新しい人数で作り直す処理を省く。', history(),
      future(H, 'changed_usi_threads_rebuild_histories_but_keep_tt'), TABLE,
      ('                    self.histories = HistoryTables::new(threads);\n', ''))
entry('GP02-A2', AB, 'Engine::set_option', '同一人数を指定したら履歴を保つ代わりに、表を消す。', history(),
      future(H, 'unchanged_and_rejected_usi_threads_keep_history_and_tt'), TABLE,
      ('                    self.threads = threads;\n                }', '                    self.threads = threads;\n                } else {\n                    self.histories.clear();\n                }'))
entry('GP02-B1', C, 'CecpProtocol::handle_cores', '人数が変更されたときにCECPの置換表を消す処理を省く。', cores,
      future(C, 'changed_cecp_cores_clear_tt_and_rebuild_history'), TABLE,
      ('                return writeln!(output, "Error (invalid command): cores");\n            }\n            searcher.clear();', '                return writeln!(output, "Error (invalid command): cores");\n            }'))
entry('GP02-B2', AB, 'Engine::set_option', 'USIの人数変更で置換表を保持する代わりに、既存の置換表も消す。', history(),
      future(H, 'changed_usi_threads_rebuild_histories_but_keep_tt'), TABLE,
      ('                    self.histories = HistoryTables::new(threads);', '                    self.clear();\n                    self.histories = HistoryTables::new(threads);'))

probe = lib('harness::engine::probe::tests', 'probe_validates_requested_values_against_usi_declarations probe_rejects_declarations_that_cannot_validate_the_requested_value')
probe_cli = {'match_runner': ['usi_option_probe_rejects_invalid_requests_before_initialization']}
for id, desc, old, new in [
    ('A1', 'spinの閉区間を、上限を除く半開区間に換える。', 'if !(min..=max).contains(&number) {', 'if !(min..max).contains(&number) {'),
    ('A2', '候補全体を照合する代わりに、comboの候補の先頭語だけを照合する。', '.take_while(|token| *token != "default")', '.take(1)'),
    ('A3', 'checkの真偽をUSIのリテラルで照合する代わりに、大小を区別せず照合する。', 'Some("check") if matches!(value, "true" | "false") => {}', 'Some("check") if matches!(value.to_ascii_lowercase().as_str(), "true" | "false") => {}'),
    ('A4', '未対応型を拒否する代わりに、任意の値を受理する。', 'Some(kind) => return Err(format!("unsupported option type \'{kind}\'")),', 'Some(_) => {}'),
    ('A5', 'spinの非整数を拒否する代わりに、解析に失敗した値を最小値として受理する。', 'let number = value\n                .parse::<i128>()\n                .map_err(|_| format!("spin value \'{value}\' must be an integer"))?;', 'let number = value.parse::<i128>().unwrap_or(min);'),
]:
    entry('GH01-' + id, PR, 'validate_usi_value', desc, probe, future(PR, 'usi_declaration_values_are_validated_by_type'), VALUE, (old, new))
entry('GH01-A6', PR, 'validate_usi_options', '名前に空白を含む宣言名を全語で照合する代わりに、先頭語だけを照合する。', probe,
      future(PR, 'usi_declaration_names_are_exact_and_unique'), VALUE,
      ('tokens[2..type_index].join(" ") == *name', 'tokens.get(2).is_some_and(|token| *token == name)'))
entry('GH01-A7', PR, 'validate_usi_options', '同一名の宣言を重複として拒否する代わりに、最初の宣言を採る。', probe,
      future(PR, 'usi_declaration_names_are_exact_and_unique'), VALUE,
      ('        if matching.next().is_some() {\n            return Err(format!("USI option \'{name}\' has multiple declarations"));\n        }\n', ''))
entry('GH01-B1', PR, 'probe_engine_defaults', '値の検査が成功してから初期化へ進む代わりに、検査前に設定とisreadyを送る。', {**probe, **probe_cli},
      future(PR, 'probe_does_not_initialize_after_invalid_options'), CHILD,
      ('    if validate_options {\n        validate_usi_options', '    if validate_options {\n        process.initialize_usi(player, 0).map_err(io::Error::other)?;\n        validate_usi_options'))

network_tests = lib('harness::engine::network_tests', 'initialization_rejects_duplicate_and_malformed_checksums_including_uppercase only_successful_readyok_can_mean_no_checksum_and_spsa_probe_stops_at_handshake play_game_returns_network_errors_instead_of_forfeits_for_both_sides_and_null_changes')
resume = bin_('match_runner::resume::tests', 'restore_requires_each_network_checksum_to_match_its_saved_value')
entry('GH02-A1', PX, 'EngineProcess::initialize_usi', '同じ値の再報告も重複として拒否する代わりに、最初と同一の報告は無視する。', network_tests,
      future('harness/engine/network_tests.rs', 'checksum_reporting_distinguishes_duplicate_and_invalid'), VALUE,
      ('                if let Some(first) = checksum.take() {', '                if let Some(first) = checksum.take() {\n                    if NetworkSha256::try_from(received.clone()).ok().as_ref() == Some(&first) {\n                        checksum = Some(first);\n                        return false;\n                    }'))
entry('GH02-A2', PX, 'EngineProcess::initialize_usi', '不正な検査和は型付き形式エラーになる代わりに、未報告として読み続ける。', network_tests,
      future('harness/engine/network_tests.rs', 'checksum_reporting_distinguishes_duplicate_and_invalid'), VALUE,
      ('                        Err(source) => {\n                            error = Some(NetworkError::Invalid {\n                                recorded: config.network_sha256.clone(),\n                                source,\n                            })\n                        }', '                        Err(_) => {}'))
entry('GH02-A3', PX, 'EngineProcess::start', '各局開始で報告値と保存値が一致しなければ拒否する代わりに、報告なしを常に許す。', network_tests,
      future('harness/engine/network_tests.rs', 'game_start_preserves_typed_network_error_and_engine_side'), CHILD,
      ('if received != config.network_sha256 {', 'if received.is_some() && received != config.network_sha256 {'))
entry('GH02-A4', 'bin/minase/match_runner/resume.rs', 'restore_player', '再開では報告値と保存値が一致しなければ拒否する代わりに、保存値がない場合は報告値を問わない。', resume,
      future('bin/minase/match_runner/resume.rs', 'resume_preserves_typed_network_error_and_engine_side'), CHILD,
      ('if defaults.network_sha256 != record.network_sha256 {', 'if record.network_sha256.is_some() && defaults.network_sha256 != record.network_sha256 {'))
entry('GH02-B1', PX, 'EngineProcess::initialize_usi', '重複と形式エラーを区別する代わりに、重複行の値が不正なら形式エラーを優先する。', network_tests,
      future('harness/engine/network_tests.rs', 'checksum_reporting_distinguishes_duplicate_and_invalid'), VALUE,
      ('                if let Some(first) = checksum.take() {', '                if let Some(first) = checksum.take() {\n                    if let Err(source) = NetworkSha256::try_from(received.clone()) {\n                        error = Some(NetworkError::Invalid { recorded: config.network_sha256.clone(), source });\n                        return true;\n                    }'))

cecp_init = lib('harness::engine::tests', 'cecp_initialization_sends_ruleset_only_when_declared cecp_options_preflight_and_initialization_synchronize_before_returning')
entry('GH03-A1', 'harness/engine/cecp.rs', 'EngineProcess::read_cecp_features', 'option名は型指定の前を全語つなぐ代わりに、先頭語だけを採る。', cecp_init,
      future('harness/engine/cecp.rs', 'feature_lines_preserve_full_option_names_and_done'), VALUE,
      ('options.insert(words[..index].join(" "));', 'options.insert(words[0].to_owned());'))
entry('GH03-A2', PX, 'EngineProcess::start', 'RuleSetの宣言があるときだけ送る代わりに、似た名前の宣言でも送る。', cecp_init,
      future('harness/engine/tests.rs', 'cecp_initialization_sends_ruleset_only_when_declared'), CHILD,
      ('if declarations.contains("RuleSet") {', 'if declarations.iter().any(|name| name.starts_with("RuleSet")) {'))
entry('GH03-B1', 'harness/engine/cecp.rs', 'EngineProcess::read_cecp_features', 'done=1がある行の末尾まで読む代わりに、done=1の直後で打ち切る。', cecp_init,
      future('harness/engine/cecp.rs', 'feature_lines_preserve_full_option_names_and_done'), VALUE,
      ('                done |= name == "done" && value == "1";\n                rest = tail;', '                done |= name == "done" && value == "1";\n                if done { break; }\n                rest = tail;'))

entry('GH04-A1', C, 'CecpProtocol::handle_idle_line', '必須のpingの機能拒否でセッションを終了する代わりに、任意機能と同様に無視する。', cecp('required_feature_rejections_terminate_the_session'),
      future(C, 'required_feature_rejections_terminate_the_session'), FREE,
      ('matches!(feature, "setboard" | "usermove" | "ping")', 'matches!(feature, "setboard" | "usermove")'))
entry('GH04-A2', C, 'CecpProtocol::handle_idle_line', '未知コマンドには未知の応答を返す代わりに、未対応の応答へ分類する。', cecp('commands_return_the_documented_response'),
      future(C, 'commands_return_the_documented_response'), FREE,
      ('_ => writeln!(output, "Error (unknown command): {command}")?,', '_ => writeln!(output, "Error (command not supported): {command}")?,'))
entry('GH04-A3', C, 'CecpProtocol::handle_new', '受理されたnewでネットを準備してから対局を開始する代わりに、準備せず開始する。',
      {'network_loading': ['preparation_rejects_missing_unreadable_and_invalid_networks_with_typed_causes', 'cecp_new_with_valid_network_keeps_the_session_running']},
      future('tests/network_loading.rs', 'cecp_new_prepares_before_returning'), '既定容量の置換表、実探索',
      ('        self.engine()?;\n        self.prepare_network(output)?;\n        if !matches!(', '        self.engine()?;\n        if !matches!('))
entry('GH04-B1', 'bin/minase/engine.rs', 'create_searcher', 'CECPとMCTSの組を開始前に拒否する代わりに、MCTSを作って起動へ進む。', {'search_cli': ['cecp_rejects_mcts_at_startup']},
      future('tests/search_cli.rs', 'cecp_rejects_mcts_at_startup'), 'ネット、置換表、履歴の表、実探索',
      ('if matches!(protocol, ProtocolKind::Cecp) {', 'if matches!(protocol, ProtocolKind::Cecp) && matches!(search, SearchKind::Alphabeta) {'))
entry('GH04-B2', 'bin/minase/engine.rs', 'run', 'CECPの組をCECPのセッションへ渡す代わりに、USIのセッションへ誤って渡す。',
      {'match_runner': ['minase_cecp_match_is_failure_free_and_matches_usi']},
      future('tests/search_cli.rs', 'cecp_alpha_beta_responds_to_protover'), 'ネット、置換表、履歴の表、実探索',
      ('let mut protocol = CecpProtocol::new();', 'let mut protocol = UsiProtocol::new();'))

entry('GH05-A1', U, 'UsiProtocol::write_handshake', 'RuleSetをVariantの直前に宣言する代わりに、直後に宣言する。',
      usi('handshake_declares_ruleset_before_variant_and_ends_with_usiok'), future(U, 'handshake_declares_ruleset_before_variant_and_ends_with_usiok'), FREE,
      ('        writeln!(output, "option name RuleSet type string default <empty>")?;\n        writeln!(\n            output,\n            "option name USI_Variant type string default chushogi"\n        )?;', '        writeln!(\n            output,\n            "option name USI_Variant type string default chushogi"\n        )?;\n        writeln!(output, "option name RuleSet type string default <empty>")?;'))
entry('GH05-A2', U, 'diagnostic_position', '現在の先獅子の位置を拡張SFENへ渡す代わりに、先獅子の位置を欠落させる。',
      usi('diagnostic_sfen_round_trips_all_position_state'), future(U, 'diagnostic_sfen_round_trips_all_position_state'), FREE,
      ('SetupPosition::new(position.clone(), position.lion_capture_square(), next_move)', 'SetupPosition::new(position.clone(), None, next_move)'))
entry('GH05-B6', U, 'UsiProtocol::start_go', '末尾の表記を解析できず以前のトークン履歴が残っていてもgoを拒否する代わりに、その場合だけ以前の局面で探索を受理する。',
      usi('ponder_last_move_replacement_matches_replay_and_is_atomic failed_position_blocks_go_until_a_valid_position_recovers'),
      future(U, 'invalid_position_replacement_leaves_game_but_blocks_search'), FREE, ('        if !self.position_synchronized {\n            write_error(output, &GoError::UnsynchronizedPosition.to_string())?;', '        if !self.position_synchronized && self.accepted_position.is_none() {\n            write_error(output, &GoError::UnsynchronizedPosition.to_string())?;'),
      selector='GH05-A3')
entry('GH05-B1', AB, 'Engine::with_settings', 'ネイティブの履歴を準備時まで作らない代わりに、探索器の構築時に作る。', {},
      future(U, 'unprepared_native_commands_do_not_allocate_tables'), FREE,
      na='基点のEngine::with_settingsは構築時にHistoryTables::newを呼ぶ。')
entry('GH05-B2', AB, 'Engine::prepare', '履歴を準備時に確保する代わりに、準備の確保を省き最初のgoで初めて確保する。', {},
      future(U, 'isready_allocates_configured_history_before_go'), '既定容量の置換表、実探索、子プロセス',
      na='基点は構築済みの表を必ず所有し、prepareとstartに遅延確保処理がない。')
entry('GH05-B3', AB, 'Engine::prepare', '再準備で履歴の内容を保持する代わりに、確保済みの全履歴を消す。', history(),
      future(H, 'repeated_isready_preserves_every_history_sentinel'), TABLE,
      ('        if let Settings::Native { eval_file } = &self.settings {', '        self.histories.clear();\n        if let Settings::Native { eval_file } = &self.settings {'))
entry('GH05-B4', AB, 'Engine::with_evaluation', 'ローカルの履歴は構築時に用意する代わりに、ネイティブと同様に準備まで持たない。', {},
      future('protocol/usi/local/tests.rs', 'local_searcher_owns_history_before_ready_or_go'), 'ファイル由来のネット、置換表、実探索、子プロセス',
      na='基点には履歴が未確保の探索器状態も、遅延確保の仕組みもない。')

random = 'bin/minase/usi_random.rs'
random_tests = bin_('usi_random::tests', 'handshake_declares_ruleset_and_seed_defaults seed_zero_is_rejected isready_without_ruleset_fails_without_readyok commands_without_ruleset_reject_and_keep_the_session_alive identical_seeds_reproduce_identical_outputs ruleset_delegates_to_the_shared_usi_grammar go_outside_an_active_game_returns_no_bestmove')
entry('GH06-A1', random, 'RandomUsi::handle_setoption', 'ゼロを不正なシードとする代わりに、既定シードと同一視して成功させる。', random_tests,
      future(random, 'seed_zero_is_rejected'), FREE,
      ('        let Some(seed) = value.parse::<u64>().ok().and_then(NonZeroU64::new) else {', '        let Some(seed) = value.parse::<u64>().ok().map(|seed| NonZeroU64::new(seed).unwrap_or(DEFAULT_SEED)) else {'))
entry('GH06-A2', random, 'RandomUsi::handle_setoption', '指定したSeedで乱数生成器を作り直す代わりに、現在の乱数生成器を保持する。', random_tests,
      future(random, 'identical_seeds_reproduce_identical_outputs'), FREE,
      ('        self.rng = XorShift64::new(seed);', '        let _ = seed;'))
entry('GH06-B1', random, 'RandomUsi::handle_line', '規則指定済みのrandomのisreadyは探索器を準備しない代わりに、αβのisreadyに委譲する。', random_tests,
      future(random, 'random_isready_leaves_search_resources_unprepared'), FREE,
      ('                writeln!(output, "readyok")?;\n                true', '                self.handle_standard_line(line, output)?;\n                true'))
entry('GH06-B2', AB, 'Engine::with_settings', 'randomが持つ未準備αβ探索器に履歴を確保しない代わりに、構築時に履歴を作る。', {},
      future(random, 'random_isready_leaves_search_resources_unprepared'), FREE,
      na='基点のRandomUsi::newは構築時に履歴を確保するαβ探索器を持つ。共通の復帰変異はGH05-B1。')

entry('GH07-A1', U, 'UsiProtocol::handle_setoption', '受理済みDrawValueの変更時だけ表を消す代わりに、同じ値の指定でも消す。',
      {'lib': history()['lib'] + usi('draw_value_r1_clears_tables_only_when_an_accepted_value_changes')['lib']},
      future(U, 'draw_values_clear_tables_only_on_a_change'), TABLE,
      ('            if *current != value {\n                *current = value;', '            {\n                *current = value;'))
entry('GH07-A2', 'search/alphabeta/history.rs', 'HistoryTables::clear', '位置補正の共有表も初期化する代わりに、その表だけ古い値を残す。',
      {'lib': history()['lib'] + lib('search::alphabeta::tests::capture_history', 'history_tables_new_and_clear_use_stockfish_initial_values')['lib']},
      future('search/alphabeta/tests/capture_history.rs', 'history_tables_new_and_clear_use_stockfish_initial_values'), 'ネット、置換表、実探索、子プロセス',
      ('        self.correction.clear();\n', ''))
entry('GH07-B1', C, 'CecpProtocol::handle_cores', '同じ人数の指定で表を保持する代わりに、その場合も表を消す。', cores,
      future(C, 'unchanged_and_rejected_cecp_cores_keep_history_and_tt'), TABLE,
      ('                return writeln!(output, "Error (invalid command): cores");\n            }\n            searcher.clear();\n        }', '                return writeln!(output, "Error (invalid command): cores");\n            }\n        }\n        searcher.clear();'))

multi = lib('protocol::usi::tests::multipv', 'multipv_accepts_bounds_and_restores_single_pv_output multipv_rejects_bad_values_and_preserves_the_previous_setting multipv_lines_are_ranked_and_share_statistics_even_without_a_score multipv_changes_preserve_tables_and_take_effect_after_the_current_search multipv_natural_stop_and_ponderhit_emit_complete_legal_groups multipv_finished_prints_all_lines_only_when_the_selected_worker_is_deeper')
entry('GH08-A1', U, 'UsiProtocol::handle_setoption', 'MultiPVの最小値1を受理する代わりに、2を最小値とする。', multi,
      future(MV, 'multipv_setting_reaches_the_request_at_both_bounds'), FREE,
      ('parse_spin(value, 1, search::MULTI_PV_LIMIT)', 'parse_spin(value, 2, search::MULTI_PV_LIMIT)'))
entry('GH08-A2', U, 'UsiProtocol::prepare_search', 'MultiPVが2以上のときrankを表示する代わりに、3以上のときだけ表示する。', multi,
      future(MV, 'fixed_pv_events_display_rank_only_for_multi_pv'), FREE,
      ('show_multipv: self.multi_pv >= 2,', 'show_multipv: self.multi_pv > 2,'))
entry('GH08-B1', U, 'UsiProtocol::handle_setoption', '受理した35856をそのまま保持する代わりに、35856だけ2へ丸める。', multi,
      future(MV, 'multipv_setting_reaches_the_request_at_both_bounds'), FREE,
      ('            self.multi_pv = value;', '            self.multi_pv = if value == search::MULTI_PV_LIMIT { 2 } else { value };'))
entry('GH08-A3', U, 'UsiProtocol::start_go', '記録したMultiPVを実ワーカーの要求へ渡す代わりに、常に1を渡す。', multi,
      future(MV, 'real_worker_produces_a_distinct_second_pv'), '既定容量の置換表、子プロセス',
      ('snapshot.with_multi_pv(self.multi_pv)', 'snapshot.with_multi_pv(1)'))

resign = usi('resignation_option_accepts_bounds_and_rejects_invalid_values_without_changing_it resignation_material_threshold_includes_equality resignation_mate_thresholds_and_winning_scores_use_signed_comparison resignation_default_emits_mate_info_then_stop_then_resign_once resignation_repetition_band_is_excluded_at_every_threshold resignation_held_depth_zero_does_not_resign_on_stop_or_ponderhit partial_info_uses_lowerbound_and_resignation_uses_completed_score')
entry('GH09-A1', U, 'UsiProtocol::handle_setoption', '投了閾値の上限99999を含む範囲を、上限を除く範囲に換える。', resign,
      future(U, 'resign_value_validates_bounds_and_keeps_previous_value'), FREE,
      ('.filter(|value| (1..=99_999).contains(value))', '.filter(|value| (1..99_999).contains(value))'))
entry('GH09-A2', U, 'UsiProtocol::should_resign', '負の閾値と等しい場合に投了する代わりに、負の閾値未満だけで投了する。', resign,
      future(U, 'fixed_scores_resign_at_signed_threshold_only'), FREE,
      ('score <= -self.resign_value', 'score < -self.resign_value'))
entry('GH09-A3', U, 'UsiProtocol::should_resign', '反復帯を投了から除く代わりに、他の評価値と同じように扱う。', resign,
      future(U, 'fixed_scores_resign_at_signed_threshold_only'), FREE,
      (' && !search::in_repetition_band(score)', ''))
entry('GH09-A4', U, 'UsiProtocol::should_resign', '深さ1以上の完了だけで投了する代わりに、深さ0も許す。', resign,
      future(U, 'fixed_scores_resign_at_signed_threshold_only'), FREE,
      ('        depth >= 1 && score <= -self.resign_value', '        let _ = depth;\n        score <= -self.resign_value'))
entry('GH09-B1', U, 'UsiProtocol::handle_search_event', '採用した完了値を投了の判断へ渡す代わりに、途中結果の下界があればそちらを渡す。', resign,
      future(U, 'fixed_completion_resigns_on_completed_score_not_partial_bound'), FREE,
      ('                    score,\n                    depth,\n                    stop_reason,\n                };', '                    score: partial_score.unwrap_or(score),\n                    depth,\n                    stop_reason,\n                };'))
entry('GH09-B2', U, 'UsiProtocol::should_resign', '負側だけを閾値と照合する代わりに、勝ち側の大きな絶対値でも投了する。', resign,
      future(U, 'fixed_scores_resign_at_signed_threshold_only'), FREE,
      ('score <= -self.resign_value', 'score.abs() >= self.resign_value'))

verbose = lib('protocol::usi::tests::mcts_options', 'verbose_movestats_handshake_and_check_values verbose_movestats_natural_finish_and_default_disabled verbose_movestats_running_stop_and_infinite_stop_emit_once verbose_movestats_completed_ponder_emits_before_release_once verbose_movestats_discard_running_search_emits_nothing')
mcts_multi = lib('protocol::usi::tests::mcts_options', 'mcts_multipv_natural_stop_and_both_ponderhit_paths_emit_legal_lines')
entry('GH10-A1', MC, 'Engine::set_option', '受理したVerboseMoveStatsを保存する代わりに、その真偽を反転して保存する。', verbose,
      future(MO, 'verbose_movestats_setting_accepts_checks_and_preserves_rejected_value'), FREE,
      ('self.verbose_move_stats = value;', 'self.verbose_move_stats = !value;'))
entry('GH10-B3', U, 'UsiProtocol::handle_search_event', '破棄した終了イベントを無出力にする代わりに、その統計も出力する。', verbose,
      future(MO, 'discarded_mcts_search_does_not_emit_returned_move_stats'), '既定容量の表、子プロセス',
      ('                if end == SearchEnd::Discard {\n                    return Ok(());\n                }', '                if end == SearchEnd::Discard {\n                    #[cfg(feature = \"native\")]\n                    self.write_move_stats(output, &context.position, elapsed)?;\n                    return Ok(());\n                }'),
      selector='GH10-A2')
entry('GH10-B1', U, 'UsiProtocol::handle_search_event', '完了した先読みでも返却された探索器の統計を出す代わりに、先読みの間は統計を省く。', verbose,
      future(MO, 'verbose_movestats_completed_ponder_emits_before_release_once'), '既定容量の表、子プロセス',
      ('                #[cfg(feature = \"native\")]\n                self.write_move_stats(output, &context.position, elapsed)?;', '                #[cfg(feature = \"native\")]\n                if !context.ponder {\n                    self.write_move_stats(output, &context.position, elapsed)?;\n                }'))
entry('GH10-B2', U, 'UsiProtocol::handle_search_event', '自然終了した先読みではPVと統計だけを出して結果を保留する代わりに、完了と同時に結果を解放する。', 
      {'lib': verbose['lib'] + mcts_multi['lib'] + [multi['lib'][4]]},
      future(MV, 'fixed_multipv_completion_holds_until_release_and_keeps_ranks'), FREE,
      ('if end == SearchEnd::Natural && (context.infinite || context.ponder) {', 'if end == SearchEnd::Natural && context.infinite {'))

rules_mcts = lib('protocol::usi::tests::mcts_options', 'every_rule_code_starts_an_mcts_search hachu_default_rules_search_from_position_to_go eval_reports_all_current_legal_moves_with_raw_logits_and_tempered_priors eval_reports_the_legal_moves_of_a_deferred_promotion_position')
entry('GH11-A1', U, 'UsiProtocol::handle_setoption', '有効なL4を他の規則コードと同様に受理する代わりに、L4を含む規則集合を拒否する。', rules_mcts,
      future(MO, 'every_rule_code_reaches_the_go_request'), FREE,
      ('            if self.engine.is_some() {\n                self.apply_silent(EngineCommand::SetRules(codes), output)', '            if codes.contains(&minase_core::RuleCode::L4) {\n                return write_error(output, "unsupported L4");\n            }\n            if self.engine.is_some() {\n                self.apply_silent(EngineCommand::SetRules(codes), output)'))
entry('GH11-B1', 'search/snapshot.rs', 'SearchSnapshot::from_game', '探索の局面の写しを現在の着手規則で作る代わりに、着手規則をJCSAに固定する。', rules_mcts,
      future(MO, 'every_rule_code_reaches_the_go_request'), FREE,
      ('            rules: game.rules().moves,', '            rules: minase_core::Rules::JCSA.moves,'))
entry('GH11-B2', U, 'UsiProtocol::handle_mcts_evaluation', '現在の規則で合法な手を問い合わせへ渡す代わりに、同じ盤をJCSAで解釈して手を選ぶ。', rules_mcts,
      future(MO, 'eval_reports_moves_present_and_absent_under_two_rules'), 'αβの表、実探索、子プロセス',
      ('        let position = game.position();\n        let moves = game.legal_moves();\n        let mut logits = Vec::new();', '        let position = game.position();\n        let moves = Game::from_position(minase_core::Rules::JCSA, position.clone()).legal_moves();\n        let mut logits = Vec::new();'))
entry('GH11-B3', 'search/snapshot.rs', 'SearchSnapshot::from_game', 'MCTSへ渡す対局の写しには実際の規則を保つ代わりに、非JCSAの対局をJCSAの対局として載せる。', rules_mcts,
      future(MO, 'every_rule_code_reaches_the_go_request'), FREE,
      ('            game: Some(game.clone()),', '            game: Some(if game.rules() == minase_core::Rules::JCSA { game.clone() } else { Game::from_position(minase_core::Rules::JCSA, game.position().clone()) }),'))

bench_usi = lib('protocol::usi::tests::diagnostics', 'bench_needs_no_setup_and_is_reproducible bench_repetitions_report_runs_and_median diagnostics_flush_every_line')
entry('GH12-A1', PD, 'write_line', '各行を書いた直後にフラッシュする代わりに、書き込むだけにする。', bench_usi,
      future('protocol/usi/diagnostics/tests.rs', 'diagnostics_flush_every_line'), FREE,
      ('    writeln!(output, \"info string {line}\")?;\n    output.flush()\n}', '    writeln!(output, \"info string {line}\")\n}'))
entry('GH12-A2', BE, 'run', '反復のrun番号を1から始める代わりに、0から始める。', bench_usi,
      future(BE, 'measured_bench_runs_report_one_based_numbers'), FREE,
      ('    for run in 1..=arguments.repetitions.get() {', '    for run in 0..arguments.repetitions.get() {'))
entry('GH12-A3', BE, 'median_u64', '偶数個なら中央の2値の平均を切り捨てる代わりに、上側の中央値を返す。', 
      {'lib': bench_usi['lib'] + lib('diagnostics::bench::tests', 'medians_handle_odd_samples_and_truncate_even_integers')['lib']},
      future(BE, 'medians_handle_odd_samples_and_truncate_even_integers'), FREE,
      ('        values[middle - 1] + (values[middle] - values[middle - 1]) / 2', '        values[middle]'))
entry('GH12-B1', BE, 'run', '計測された各反復のdepthとnodesから中央値を作る代わりに、最初の反復だけを採る。', bench_usi,
      future(BE, 'bench_report_uses_distinct_measured_values_for_medians'), FREE,
      ('.iter().map(|run| u64::from(run.depth)).collect()', '.iter().take(1).map(|run| u64::from(run.depth)).collect()'),
      ('.iter().map(|run| run.nodes).collect()', '.iter().take(1).map(|run| run.nodes).collect()'))
entry('GH12-B2', BE, 'run', 'ウォームアップは診断への出力を抑える代わりに、各局面の報告を出す。', bench_usi,
      future(BD, 'bench_command_reports_only_requested_measured_runs'), '余分なウォームアップ、追加の子プロセス',
      ('    let _ = run_bench(\n        nnue,\n        rules,\n        &limits,\n        arguments.threads,\n        &mut transposition_table,\n        false,', '    let _ = run_bench(\n        nnue,\n        rules,\n        &limits,\n        arguments.threads,\n        &mut transposition_table,\n        true,'))

fatal = {**lib('protocol::usi::diagnostics::tests', 'runtime_failure_returns_its_typed_source'), 'debugging_tools': ['diagnostic_runtime_failure_ends_the_process']}
fixture_error = lib('protocol::usi::tests::nn_diagnostics', 'nn_fixture_write_failure_keeps_path_and_source_and_ends_session')
entry('GH13-A1', PD, 'finish', '診断の失敗の型付き原因をio::Errorに保持する代わりに、原因を文字列にする。',
      {'lib': fatal['lib'] + fixture_error['lib'], 'debugging_tools': fatal['debugging_tools']},
      future('protocol/usi/diagnostics/tests.rs', 'finish_preserves_runtime_failure_source_without_end'), FREE,
      ('            output.flush()?;\n            Err(io::Error::other(error))\n        }\n    }\n}', '            output.flush()?;\n            Err(io::Error::other(error.to_string()))\n        }\n    }\n}'))
entry('GH13-A2', PD, 'finish', '診断の実行が失敗したら終端を出さない代わりに、エラーの直後に成功と同じ終端を出す。',
      {'lib': fatal['lib'] + fixture_error['lib'], 'debugging_tools': fatal['debugging_tools']},
      future('protocol/usi/diagnostics/tests.rs', 'finish_preserves_runtime_failure_source_without_end'), FREE,
      ('            output.flush()?;\n            Err(io::Error::other(error))\n        }\n    }\n}', '            write_line(output, \"end\")?;\n            Err(io::Error::other(error))\n        }\n    }\n}'))
entry('GH13-B1', 'bin/minase/engine.rs', 'main', 'セッションの実行時エラーを終了コード1へ写す代わりに、診断と同じ報告を出して終了コード0で終える。', 
      {'debugging_tools': fatal['debugging_tools']},
      future('tests/debugging_tools.rs', 'diagnostic_write_failure_ends_the_process'), 'ネット、探索用の表、実探索',
      ('        process::exit(1);', '        process::exit(0);'))
entry('GH13-B2', PD, 'UsiProtocol::handle_nn_fixture', '出力先作成の失敗をfinishへ渡して終了する代わりに、エラー行を出して次のコマンドへ進む。', fixture_error,
      future('tests/debugging_tools.rs', 'diagnostic_write_failure_ends_the_process'), 'ネット、探索用の表、実探索',
      ('        let result = nn_fixture::run(&path, &mut |line| write_line(output, line));\n        finish(result, output)', '        let result = nn_fixture::run(&path, &mut |line| write_line(output, line));\n        if let Err(error) = result {\n            return write_error(output, &error.to_string());\n        }\n        finish(result, output)'))
entry('GH13-A3', PD, 'UsiProtocol::handle_bench', 'benchの実行結果をfinishに渡して原因付きで終了する代わりに、失敗を引数エラーと同じ非致命的な応答にする。', fatal,
      future('protocol/usi/diagnostics/tests.rs', 'bench_allocation_failure_retains_its_cause_and_stops_the_session'),
      '既定容量256 MiBの置換表、固定の全局面の探索、子プロセス',
      ('        let result = bench::run(network, arguments, &mut |line| write_line(output, line));\n        finish(result, output)',
       '        let result = bench::run(network, arguments, &mut |line| write_line(output, line));\n        if let Err(error) = result {\n            return write_error(output, &error.to_string());\n        }\n        finish(result, output)'))

rp = 'diagnostics/random_play/'
rp_tests = lib('protocol::usi::tests::nn_diagnostics', 'random_play_reports_three_games_and_reproduces_each_game')
entry('GH14-A1', rp+'mod.rs', 'run', '1から指定局数まで昇順に実行する代わりに、降順に実行する。', rp_tests,
      future(ND, 'random_play_batch_and_single_share_distinct_seeded_move_sequences'), FREE,
      ('            for game_number in 1..=arguments.games.get() {', '            for game_number in (1..=arguments.games.get()).rev() {'))
entry('GH14-B1', rp+'seed.rs', 'game_seed', '局番号をシード派生へ渡す代わりに、どの局にも初局のシードを使う。', rp_tests,
      future(ND, 'random_play_batch_and_single_share_distinct_seeded_move_sequences'), FREE,
      ('    minase_core::rng::derive_seed(base_seed, game_number)', '    let _ = game_number;\n    minase_core::rng::derive_seed(base_seed, 1)'))

counts = lib('diagnostics::bench::tests', 'accumulator_counts_include_all_workers_and_exclude_previous_runs')
st = 'eval/nnue/stats.rs'
entry('GS05-A1', st, 'Destination::drop', 'ワーカーが終わるときそのスレッドの計数を回収する代わりに、破棄する。', counts,
      future('eval/nnue/stats/tests.rs', 'joined_workers_add_distinct_accumulator_counts'), FREE,
      ('        self.collect();\n', ''))
entry('GS05-A2', st, 'take', '集約済みの計数を取り出して0に戻す代わりに、返すだけにする。', counts,
      future('eval/nnue/stats/tests.rs', 'joined_workers_add_distinct_accumulator_counts'), FREE,
      ('    std::mem::take(\n        &mut *destination\n            .lock()\n            .expect(\"accumulator statistics mutex poisoned\"),\n    )', '    *destination.lock().expect(\"accumulator statistics mutex poisoned\")'))
entry('GS05-B1', BE, 'run_bench', 'ベンチ開始前に前の計数を捨てる代わりに、今回の回収に混ぜる。', counts,
      future(BE, 'small_bench_discards_previous_counts_and_collects_joined_workers'), '固定の全局面、既定容量256 MiBの置換表、子プロセス',
      ('    nnue.take_accumulator_stats();\n    #[cfg(feature = \"search-stats\")]', '    #[cfg(feature = \"search-stats\")]'))
entry('GS05-B2', BE, 'run_bench', '各局面のワーカー終了後に値を回収する代わりに、探索を始める前に回収する。', counts,
      future(BE, 'small_bench_discards_previous_counts_and_collects_joined_workers'), '固定の全局面、既定容量256 MiBの置換表、子プロセス',
      ('        let position_start = Instant::now();', '        accumulators += nnue.take_accumulator_stats();\n        let position_start = Instant::now();'),
      ('        // searchは全補助ワーカーをjoinして戻る。主ワーカー分も計測外で回収する。\n        accumulators += nnue.take_accumulator_stats();\n', ''))

entry('GS13-A1', SE, 'SearchOption::validate', '範囲外の値をOutOfRangeに分類する代わりに、型が違うInvalidValueへ分類する。', searchopts,
      future(SE, 'declared_options_distinguish_wrong_type_from_out_of_range'), FREE,
      ('                    return Err(SetOptionError::OutOfRange {\n                        name: self.name,\n                        value: *value,\n                        min: *min,\n                        max: *max,\n                    });', '                    return Err(SetOptionError::InvalidValue { name: self.name, value: value.to_string() });'))
entry('GS13-A2', SE, 'SearchOption::validate', '宣言と異なる値の型をInvalidValueに分類する代わりに、未知の名前へ分類する。', searchopts,
      future(SE, 'declared_options_distinguish_wrong_type_from_out_of_range'), FREE,
      ('                return Err(SetOptionError::InvalidValue {\n                    name: self.name,\n                    value: value.to_string(),\n                });', '                return Err(SetOptionError::UnknownOption { name: self.name.to_owned() });'))
entry('GS13-A3', AB, 'Engine::set_option', '未宣言の名前をUnknownOptionに分類する代わりに、不正な値へ分類する。', searchopts,
      future(SE, 'undeclared_option_preserves_the_supplied_name'), FREE,
      ('.ok_or_else(|| SetOptionError::UnknownOption {\n                name: name.to_owned(),\n            })?', '.ok_or_else(|| SetOptionError::InvalidValue { name: \"Threads\", value: value.to_string() })?'))
entry('GS13-B1', AB, 'Engine::set_option', '値を検査で拒否した場合に表を保持する代わりに、設定を拒否する前に履歴を消す。', searchopts,
      future(SE, 'rejected_alpha_beta_setting_keeps_previous_value_and_history'), '既定容量の置換表、実探索、子プロセス',
      ('        option.validate(&value)?;\n        match (&mut self.settings, option.name, value) {', '        option.validate(&value).inspect_err(|_| self.histories.clear())?;\n        match (&mut self.settings, option.name, value) {'))

inference = lib('search::mcts::engine::tests', 'inference_options_accept_boundaries_and_map_backends_without_fallback changed_inference_options_require_preparation_again_but_identical_values_do_not inference_boundary_batches_queries_and_preserves_raw_logits_and_query_order')
entry('GS14-A1', MC, 'Engine::options', 'NnBatchSizeの上限1024を含む代わりに、1023までにする。', inference,
      future('search/mcts/engine/tests.rs', 'batch_size_bounds_and_rejection_preserve_configuration'), FREE,
      ('                    max: 1024,', '                    max: 1023,'))
entry('GS14-A2', MC, 'Engine::execution_provider', 'cudaの設定をCUDAに写す代わりに、CPUのプロバイダを返す。', inference,
      future('search/mcts/engine/tests.rs', 'backend_option_maps_to_the_selected_execution_provider'), '実GPU、ネット、探索用の表、実探索、子プロセス',
      ('            \"cuda\" => Ok(ExecutionProvider::Cuda { device_id: 0 }),', '            \"cuda\" => Ok(ExecutionProvider::Cpu),'))
entry('GS14-B1', MC, 'Engine::evaluate', '設定値を分割の幅に使う代わりに、毎回1件ずつ渡す。', inference,
      future('search/mcts/engine/tests.rs', 'inference_boundary_batches_queries_and_preserves_raw_logits_and_query_order'), '実GPU、実ONNXのネット、実探索、子プロセス',
      ('for batch in queries.chunks(self.config.batch_size.get()) {', 'for batch in queries.chunks(1) {'))
entry('GS14-B2', MC, 'Engine::set_option', '拒否したNnBatchSizeで前の幅を保持する代わりに、拒否前に既定の幅へ戻す。', inference,
      future('search/mcts/engine/tests.rs', 'batch_size_bounds_and_rejection_preserve_configuration'), FREE,
      ('        option.validate(&value)?;\n        match (option.name, value) {', '        option.validate(&value).inspect_err(|_| { if option.name == \"NnBatchSize\" { self.config.batch_size = NonZeroUsize::new(256).unwrap(); } })?;\n        match (option.name, value) {'))

temp = lib('search::mcts::engine::tests', 'policy_temperature_explicit_default_matches_default_priors_and_visits policy_temperature_scales_priors_in_root_and_batched_leaves policy_temperature_accepts_boundaries_and_rejects_out_of_range_values policy_temperature_change_discards_tree_and_rebuilds_priors')
entry('GS15-A1', MC, 'Engine::set_option', '百分率を浮動小数点の除算で温度にする代わりに、整数除算で丸めてから温度にする。', temp,
      future('search/mcts/engine/tests.rs', 'configured_policy_temperature_controls_fixed_logit_ratios'), FREE,
      ('let temperature = value as f32 / 100.0;', 'let temperature = (value / 100) as f32;'))
entry('GS15-A2', MC, 'Engine::set_option', '温度を変更したら古い木を捨てる代わりに、前の温度で作った木を保持する。', temp,
      future('search/mcts/engine/tests.rs', 'policy_temperature_change_discards_tree_and_rebuilds_priors'), '実GPU、実ONNXのネット、子プロセス',
      ('                if self.config.policy_temperature != temperature {\n                    self.clear();', '                if self.config.policy_temperature != temperature {'))
entry('GS15-B1', MC, 'Engine::policy_priors', '固定logitを設定された温度で変換する代わりに、診断の方策だけ既定の温度で変換する。', temp,
      future('search/mcts/engine/tests.rs', 'configured_policy_temperature_controls_fixed_logit_ratios'), FREE,
      ('apply_policy_temperature(&mut priors, self.config.policy_temperature);', 'apply_policy_temperature(&mut priors, SearchConfig::default().policy_temperature);'))

eval_file = lib('search::alphabeta::tests::network', 'eval_file_switch_discards_network_table_and_every_history')
entry('GS19-A1', AB, 'Engine::set_option', '評価ファイル切替で準備済みのネットを無効にする代わりに、古いネットを保持する。', 
      {**eval_file, 'network_loading': ['same_path_reset_discards_network_and_hashes_the_entire_replacement']},
      future('search/alphabeta/tests/network.rs', 'eval_file_reprepare_uses_the_replacement_network_score'), '既定容量の置換表、子プロセス',
      ('                *eval_file = value;\n                self.evaluation = None;', '                *eval_file = value;'))
entry('GS19-A2', AB, 'Engine::set_option', '評価ファイル切替で履歴と置換表の内容を消す代わりに、古い内容を保持する。', eval_file,
      future('search/alphabeta/tests/network.rs', 'eval_file_switch_empties_history_and_tt_but_keeps_their_allocations'), TABLE,
      ('                self.evaluation = None;\n                self.clear();', '                self.evaluation = None;'))
entry('GS19-B1', AB, 'Engine::set_option', '評価ファイル切替で置換表を消すが確保は保つ代わりに、置換表を解放する。', eval_file,
      future('search/alphabeta/tests/network.rs', 'eval_file_switch_empties_history_and_tt_but_keeps_their_allocations'), TABLE,
      ('                self.evaluation = None;\n                self.clear();', '                self.evaluation = None;\n                self.clear();\n                self.transposition_table = None;'))
entry('GS19-B2', AB, 'Engine::set_option', '評価ファイル切替で履歴の内容を消すが確保は保つ代わりに、履歴を解放する。', {},
      future('search/alphabeta/tests/network.rs', 'eval_file_switch_empties_history_and_tt_but_keeps_their_allocations'), TABLE,
      na='基点では履歴の型は常に所有されていて、未確保に戻す状態を表せない。')

nf = 'diagnostics/nn_fixture.rs'
fixture_generation = lib('diagnostics::nn_fixture::tests', 'generated_jsonl_matches_checked_in_fixture')
fixture_usi = lib('protocol::usi::tests::nn_diagnostics', 'nn_fixture_works_with_mcts_without_rules_or_preparation_and_overwrites nn_fixture_write_failure_keeps_path_and_source_and_ends_session')
entry('GS24-A1', nf, 'fixture_positions', '固定データをシード2026で生成する代わりに、2027で生成する。', fixture_generation,
      future(nf, 'generated_jsonl_matches_checked_in_fixture'), '一時出力ファイル、ネット、探索用の表、実探索、子プロセス',
      ('NonZeroU64::new(2026).expect(\"fixture seed is nonzero\")', 'NonZeroU64::new(2027).expect(\"fixture seed is nonzero\")'))
entry('GS24-A2', nf, 'fixture_bytes', '方策ラベルを現在の手番で向き付ける代わりに、常に先手で向き付ける。', fixture_generation,
      future(nf, 'generated_jsonl_matches_checked_in_fixture'), '一時出力ファイル、ネット、探索用の表、実探索、子プロセス',
      ('policy_label(mv, position.side_to_move())', 'policy_label(mv, Color::Black)'))
entry('GS24-B1', PD, 'UsiProtocol::handle_nn_fixture', '未準備のセッションでも出力を作る代わりに、ネットが準備済みのときだけ許す。',
      {'lib': fixture_generation['lib'] + fixture_usi['lib']},
      future(ND, 'nn_fixture_works_with_mcts_without_rules_or_preparation_and_overwrites'), FREE,
      ('        let result = nn_fixture::run(&path, &mut |line| write_line(output, line));', '        if !self.searcher.as_ref().is_some_and(|searcher| searcher.network().is_some()) {\n            return write_error(output, \"nn-fixture requires isready\");\n        }\n        let result = nn_fixture::run(&path, &mut |line| write_line(output, line));'))
entry('GS24-B2', nf, 'run', '生成したバイト列を書いてから件数を報告する代わりに、空のファイルを書いて同じ件数を報告する。',
      {'lib': fixture_generation['lib'] + fixture_usi['lib']},
      future(ND, 'nn_fixture_works_with_mcts_without_rules_or_preparation_and_overwrites'), FREE,
      ('    fs::write(out, bytes).map_err(|source| Error::Write {', '    fs::write(out, b"").map_err(|source| Error::Write {'))

# Additional decisions at boundaries carried over to the new tests.
entry('GH03-A3', PX, 'EngineProcess::start', '宣言されたRuleSetをnewより前に送る代わりに、newの後に送る。', cecp_init,
      future('harness/engine/tests.rs', 'cecp_initialization_sends_ruleset_only_when_declared'), CHILD,
      ('                if declarations.contains("RuleSet") {\n                    process.send(&format!("option RuleSet={}", config.rules_source))?;\n                }\n', ''),
      ('                process.send("new")?;', '                process.send("new")?;\n                if declarations.contains("RuleSet") {\n                    process.send(&format!("option RuleSet={}", config.rules_source))?;\n                }'))
entry('GH04-A4', C, 'CecpProtocol::handle_idle_line', '規則未設定のnewだけを致命的エラーとして扱う代わりに、goも致命的にする。',
      cecp('new_without_ruleset_fails_with_typed_source commands_requiring_ruleset_reject_and_allow_later_setup'),
      future(C, 'ruleset_rejections_keep_session_alive_except_new'), FREE,
      ('return if command == "new" {', 'return if matches!(command, "new" | "go") {'))
entry('GH04-A5', C, 'CecpProtocol::handle_usermove', '反復禁止と運動規則違反の別の応答を返す代わりに、両方を運動規則違反として報告する。',
      cecp('illegal_moves_use_the_two_canonical_forms'),
      future(C, 'illegal_moves_use_the_two_canonical_forms'), FREE,
      ('writeln!(output, "Illegal move (repetition): {move_text}")?;', 'writeln!(output, "Illegal move: {move_text}")?;'))
entry('GH04-A6', C, 'CecpProtocol::handle_setboard', 'CECPの手番をSFENと逆に変換する代わりに、受け取った記号をそのまま渡す。',
      cecp('setboard_takes_two_fields_ignores_extras_and_fails_atomically cecp_white_matches_the_usi_first_player'),
      future(C, 'setboard_takes_two_fields_ignores_extras_and_fails_atomically'), FREE,
      ('            "w" => "b",\n            "b" => "w",', '            "w" => "w",\n            "b" => "b",'))
entry('GH04-B3', 'bin/minase/engine.rs', 'run', '選んだCECPセッションだけが探索器を作る代わりに、使わないUSI側の探索器も先に作る。', {},
      future('tests/search_cli.rs', 'cecp_alpha_beta_responds_to_protover'), 'ネット、実探索',
      na='基点は既にcreate_searcherとCecpProtocol::newの両方で探索器を作る。変更後の禁止は設計書でコードレビューとしており、握手テストは生成数を数えない。')
entry('GH05-A3', U, 'UsiProtocol::handle_position', '既存のpositionの末尾に増えた着手を適用する代わりに、最後に増えた着手を落とす。',
      usi('article_31_incremental_and_replaced_positions_match_full_replay position_tracks_absolute_ply_from_sfen_and_moves'),
      future(U, 'article_31_incremental_and_replaced_positions_match_full_replay'), FREE,
      ('parse_moves_from_game(self.engine()?.game(), &move_tokens[extension_start..])', 'parse_moves_from_game(self.engine()?.game(), &move_tokens[extension_start..move_tokens.len().saturating_sub(1).max(extension_start)])'),
      selector='GH05-A4')
entry('GH05-A4', U, 'UsiProtocol::handle_setoption', '最初の無効なRuleSetを受けたらセッションを未設定に保つ代わりに、エラーを出してJCSAのセッションを作る。',
      usi('article_33_invalid_first_ruleset_keeps_the_session_unset article_33_ruleset_values_are_validated_and_pending_survives_rejection'),
      future(U, 'article_33_invalid_first_ruleset_keeps_the_session_unset'), FREE,
      ('            let codes = match parse_rule_set(value) {\n                Ok(codes) => codes,\n                Err(error) => return write_error(output, &error.to_string()),', '            let codes = match parse_rule_set(value) {\n                Ok(codes) => codes,\n                Err(error) => {\n                    if self.engine.is_none() {\n                        self.engine = Engine::new(parse_rule_set("JCSA").unwrap()).ok();\n                    }\n                    return write_error(output, &error.to_string());\n                }'),
      selector='GH05-A5')
entry('GH05-B5', AB, 'Engine::set_option', '未準備での明示ハッシュはその場で確保する代わりに、未準備なら成功だけ返して確保しない。',
      usi('isready_allocates_the_default_transposition_table_before_the_first_go hash_rejects_invalid_sizes_and_resizes_without_changing_the_game independent_options_are_validated_and_applied_before_ruleset'),
      future(U, 'explicit_hash_allocates_tt_before_ready_without_allocating_history'), 'ネット、履歴の表、実探索、子プロセス',
      ('            (_, "USI_Hash", SearchOptionValue::Spin(value)) => {\n                match &mut self.transposition_table {', '            (_, "USI_Hash", SearchOptionValue::Spin(value)) => {\n                if self.evaluation.is_none() {\n                    return Ok(());\n                }\n                match &mut self.transposition_table {'))
entry('GH07-A3', 'search/alphabeta/history.rs', 'HistoryTables::clear', '全ワーカーの補正表を消す代わりに、2人目のワーカーだけ古い補正値を残す。',
      {'lib': history()['lib'] + lib('search::alphabeta::tests::capture_history', 'history_tables_new_and_clear_use_stockfish_initial_values')['lib']},
      future('search/alphabeta/tests/capture_history.rs', 'history_tables_new_and_clear_use_stockfish_initial_values'), 'ネット、置換表、実探索、子プロセス',
      ('        for history in &mut self.continuation_correction {\n            history.clear();\n        }', '        for (index, history) in self.continuation_correction.iter_mut().enumerate() {\n            if index != 1 { history.clear(); }\n        }'))
entry('GH08-A4', U, 'UsiProtocol::handle_setoption', '範囲外のMultiPVを拒否して以前の設定を保つ代わりに、拒否時に1へ戻す。',
      multi, future(MV, 'rejected_multipv_keeps_the_previous_request_value'), FREE,
      ('            let Some(value) = parse_spin(value, 1, search::MULTI_PV_LIMIT) else {\n                return write_error(', '            let Some(value) = parse_spin(value, 1, search::MULTI_PV_LIMIT) else {\n                self.multi_pv = 1;\n                return write_error('))
entry('GH14-B2', rp+'summary.rs', 'report_game', 'verboseなら全着手を番号付きで報告する代わりに、局の見出しだけを報告する。',
      rp_tests,
      future(ND, 'random_play_batch_and_single_share_distinct_seeded_move_sequences'), FREE,
      ('        for (index, &mv) in completed.moves.iter().enumerate() {', '        for (index, &mv) in completed.moves.iter().take(0).enumerate() {'))
entry('GS15-A3', MC, 'Engine::options', '温度の下限10を受理する代わりに、最小値を11とする。', temp,
      future('search/mcts/engine/tests.rs', 'policy_temperature_bounds_and_rejection_preserve_configuration'), FREE,
      ('                    min: 10,\n                    max: 1000,', '                    min: 11,\n                    max: 1000,'))
entry('GS15-B2', MC, 'run_inner', '根と葉の両方で設定温度を使う代わりに、根の処理後からは温度1.0を使う。', temp,
      future('search/mcts/engine/tests.rs', 'policy_temperature_scales_priors_in_root_and_batched_leaves'), '実GPU、実ONNXのネット、子プロセス',
      ('            clock,\n        )?;\n    }\n    loop {\n        if let Some(reason) = stopping_reason', '            clock,\n        )?;\n    }\n    let temperature = 1.0;\n    loop {\n        if let Some(reason) = stopping_reason'))
