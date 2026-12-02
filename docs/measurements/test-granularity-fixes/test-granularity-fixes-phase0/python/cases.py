"""One semantic mutation per row; names in `owner` are Phase 5 proposals."""
from dataclasses import dataclass

Z = 'tools/train/zero/minase_zero/'
CLI, TRAIN, DATA = (Z + name + '.py' for name in ('__main__', 'train', 'data'))
MEASURE = 'docs/measurements/alphazero-inference-transfer/measure-generation.py'
NO_LEARN = '学習、ONNX書き出し、torchrun'
SMALL_RUN = '長い学習、GPU'
REPORT = '生成器の子プロセス、棋譜の書き込み'
FAKE_GEN = '本物のエンジン、GPU'


def tests(module, cls, *names):
    return tuple(f'{module}.{cls}.test_{name}' for name in names)


def zero(module, cls, *names):
    return tests(f'tests.test_{module}', cls, *names)


INVALID, REJECT, EMPTY, RAW, NO_REHASH = zero('train', 'TrainTests',
    'invalid_arguments_and_missing_files_return_one_error_line',
    'finished_nonempty_unfinished_init_and_cpu_bf16_are_rejected',
    'empty_training_diagnostic_sample_is_rejected_before_updates',
    'resume_checks_raw_paths_sizes_and_training_validation_counts',
    'resume_uses_recorded_provenance_without_rechecking_content_hash')
DATA_LIST, = zero('train', 'DataListTests', 'invalid_data_lists_report_filename_and_one_error_line')
SAMPLING, RECORDED, LATEST, LARGER, INTEGER_RESUME, LATEST_RESUME = zero('replay_buffer', 'ReplayBufferTrainTests',
    'resume_rejects_changed_sampling_conditions', 'summary_and_checkpoint_record_sampling_contract_and_global_update_ordinals',
    'cli_requires_latest_data_and_rejects_non_suffix_order',
    'larger_replay_buffer_trains_one_latest_cycle_worth_without_duplicates',
    'integer_samples_resume_preserves_selection_and_finishes',
    'replay_buffer_resume_preserves_order_learning_curve_and_onnx_bytes')
DIAGNOSTICS, = zero('replay_buffer', 'ReplayBufferTrainTests', 'diagnostics_use_sampled_games_and_latest_cycle_only')
SUFFIX, OUTSIDE, EQUAL, COUNT = zero('replay_buffer', 'ReplayBufferTests',
    'latest_paths_must_match_the_suffix_as_strings_in_order', 'samples_outside_training_bounds_fail_before_replay',
    'latest_size_equal_to_batch_size_makes_one_full_update',
    'integer_samples_selects_requested_count_without_replacement_and_drops_tail')
SAMPLES, SAMPLES_BAD, RESUME_SAMPLES = zero('cli', 'SamplesArgumentTests',
    'samples_accepts_latest_or_positive_integer', 'samples_is_required_and_rejects_invalid_values', 'resume_rejects_samples')
BATCH, FABRIC_ARGS, GRAD_RANKS = zero('fabric', 'FabricTests',
    'invalid_batch_conditions_fail_before_loading', 'microbatch_and_replay_threads_are_required_in_their_respective_commands',
    'preclip_gradients_are_independent_of_world_size')
LR_FORMULA, = zero('lr_schedule', 'LearningRateBoundaryTests', 'initial_update_and_warmup_boundary')
LR_WORKER, = zero('lr_schedule', 'DistributedLearningRateTests', 'learning_rate_contract_in_torchrun')
EXTERNAL_ARGS, EXTERNAL_OK = zero('external', 'ExternalEvaluationTests', 'every_cli_argument_is_required_and_device_is_restricted',
    'cli_records_provenance_and_does_not_modify_checkpoint')
EXPORT_ARGS, EXPORT_OK = zero('export', 'ExportTests', 'checkpoint_and_output_are_required',
    'export_matches_init_bytes_and_reports_written_checksum')
COMPILE, WEIGHTS, TOOL = zero('compile', 'CompileTests', 'one_graph_serves_a_complete_cycle_and_diagnostics',
    'checkpoint_uses_the_original_network_keys_and_updated_weights',
    'gradient_tool_writes_cpu_results_from_init_and_an_external_directory')
FLAGS, = zero('compile', 'CompilationSettingsTests', 'compilation_keeps_rounding_and_determinism_enabled_for_later_backward')
(SUMMARY, STDOUT, INCOMPLETE, COMPLETE, STDERR, SUCCESS, WRITE_FAIL, ROUND, DUP, LATE_DUP, APPEND, EXISTING) = tests(
    'test_measure_generation', 'MeasurementTests',
    'invalid_summary_counts_fail_without_recording_or_deleting',
    'stdout_requires_valid_unique_checksum_and_positive_elapsed',
    'incomplete_nonzero_exit_stops_without_recording_or_deleting_games',
    'complete_nonzero_exit_is_recorded_and_next_variant_runs',
    'stderr_cannot_supply_missing_stdout_fields', 'run_records_counts_arguments_environment_and_deletes_only_games',
    'record_write_failure_preserves_games_and_stops', 'round_order_uses_absolute_round_parity_and_keeps_seed',
    'duplicate_run_is_rejected_without_changing_records_or_logs', 'duplicate_in_later_round_is_rejected_before_any_generation',
    'round_start_appends_new_round_without_regenerating_previous_round', 'existing_generator_output_is_rejected_before_any_generation')

CONTROLS = {
    'GC16': (INVALID, REJECT, EMPTY), 'GC17': (RAW, SAMPLING, NO_REHASH, LATEST_RESUME),
    'GC18': (SAMPLES, LATEST, BATCH, GRAD_RANKS, RECORDED, LARGER, LATEST_RESUME),
    'GC19': (LR_FORMULA, LR_WORKER), 'GC20': (EXTERNAL_ARGS, EXPORT_ARGS, FABRIC_ARGS),
    'GC21': (COMPILE, WEIGHTS, TOOL), 'GC22': (SUMMARY, STDOUT, INCOMPLETE), 'GC23': (ROUND, DUP, LATE_DUP),
}


@dataclass(frozen=True)
class Case:
    id: str
    path: str
    symbol: str
    description: str
    old: str
    new: str
    tests: tuple[str, ...]
    owner: str
    resources: str


def case(id, path, symbol, description, old, new, assigned, owner, resources=NO_LEARN):
    return Case(id, path, symbol, description, old, new, assigned, owner, resources)


CASES = [
    case('GC16-A1', TRAIN, '_validate_common', '40文字のコミットを16進数字でなく英数字として受理する。',
         'r"[0-9a-fA-F]{40}"', 'r"[0-9a-zA-Z]{40}"', (INVALID,), 'test_invalid_commit_is_rejected_before_output'),
    case('GC16-A2', TRAIN, '_validate_device', 'CPUで要求されたbf16を拒否しない。',
         '    if precision == "bf16" and device != "cuda":\n        raise ValueError("precision bf16 requires device cuda")\n',
         '', (REJECT,), 'test_cpu_bf16_is_rejected'),
    case('GC16-A3', TRAIN, 'resume', 'summaryがある完了済みの出力先でも再開を試みる。',
         '    if (out_dir / "summary.json").exists():\n        raise ValueError(f"training is already complete: {out_dir}")\n',
         '', (REJECT,), 'test_summary_marks_a_finished_run'),
    case('GC16-A4', TRAIN, 'train_new', '未完チェックポイントを次サイクルの初期値として許す。',
         '        if initial["completed_steps"] != initial["total_steps"]:\n            raise ValueError("init checkpoint has unfinished updates")\n',
         '', (REJECT,), 'test_unfinished_training_cannot_initialize_the_next_cycle'),
    case('GC16-A5', TRAIN, 'train_new', '空でない出力先の検査を飛ばす。',
         '        if fabric.global_rank == 0:\n            _prepare_output(out_dir)\n',
         '        if fabric.global_rank == 0:\n            out_dir.mkdir(parents=True, exist_ok=True)\n', (REJECT,),
         'test_nonempty_training_output_is_preserved'),
    case('GC16-B3', TRAIN, '_counts', '全体の診断標本が空でも、最新の診断標本だけが空の場合と同じ原因を報告する。',
         '    if rank == 0 and not np.any(data.training_sample):\n        raise ValueError("training diagnostic sample must contain positions")\n',
         '', (EMPTY,), 'test_empty_training_diagnostic_sample_is_rejected_before_updates'),
    case('GC16-B1', CLI, 'main', '診断を正しく出すが、失敗をOSに終了コード2として返す。',
         '        return 1\n    return 0', '        return 2\n    return 0', (INVALID, DATA_LIST),
         'test_training_cli_reports_one_error_line_and_exits_one', '学習、実ネット'),
    case('GC16-B2', TRAIN, 'train_new', '存在しない初期チェックポイントの拒否より先に出力先を作る。',
         '        initial = _load_checkpoint(Path(config["init"]))\n',
         '        if fabric.global_rank == 0:\n            out_dir.mkdir(parents=True, exist_ok=True)\n        initial = _load_checkpoint(Path(config["init"]))\n',
         (INVALID, REJECT), 'test_missing_checkpoint_does_not_create_output'),
    case('GC17-A1', TRAIN, '_resume', '生のパス文字列ではなく正規化したパスで比較する。',
         '    if config["data"] != paths:',
         '    if [Path(path).resolve() for path in config["data"]] != [Path(path).resolve() for path in paths]:',
         (RAW,), 'test_resume_compares_original_path_strings'),
    case('GC17-A2', TRAIN, '_resume', 'ファイルのサイズだけを照合し、訓練数と検証数を無視する。',
         '        if (record["size"], record["training_count"], record["validation_count"]) != (\n            info.size, info.training_count, info.validation_count,\n        ):',
         '        if record["size"] != info.size:', (RAW,), 'test_resume_checks_each_file_size_and_position_counts'),
    case('GC17-A3', TRAIN, '_resume', '保存config側だけの不一致を見逃す。',
         'if state[key] != value or config[key] != value:', 'if state[key] != value:',
         (SAMPLING,), 'test_resume_checks_both_saved_sampling_records'),
    case('GC17-B1', TRAIN, '_resume', '保存state側だけの不一致を見逃す。',
         'if state[key] != value or config[key] != value:', 'if config[key] != value:',
         (SAMPLING,), 'test_resume_checks_both_saved_sampling_records'),
    case('GC17-B2', TRAIN, '_resume', '元のMNSDを読むが、保存済みのサンプリングの照合を呼ばない。',
         '    for key, value in _sampling_metadata(config, infos, selected).items():\n        if state[key] != value or config[key] != value:\n            raise ValueError(f"replay buffer sampling condition differs: {key}")\n',
         '', (SAMPLING,), 'test_resume_recomputes_and_rejects_changed_sampling_without_rewriting_checkpoint', SMALL_RUN),
    case('GC17-B3', TRAIN, '_sampling_metadata', '抽出順を捨て、昇順に並べた添字をハッシュする。',
         'hashlib.sha256(selected.astype("<i8").tobytes()).hexdigest()',
         'hashlib.sha256(np.sort(selected).astype("<i8").tobytes()).hexdigest()',
         (SAMPLING, RECORDED, LARGER, INTEGER_RESUME), 'test_sampling_digest_preserves_seed_and_selection_order'),
    case('GC18-A1', CLI, '_samples', '標本の下限1を誤って拒否する。',
         'if count <= 0:', 'if count <= 1:', (SAMPLES, SAMPLES_BAD), 'test_samples_parses_latest_and_positive_integers'),
    case('GC18-A2', DATA, 'read_replay_buffer', '末尾のパスの順を無視する。',
         '[str(path) for path in paths[-len(latest_paths):]] != [str(path) for path in latest_paths]',
         'sorted(str(path) for path in paths[-len(latest_paths):]) != sorted(str(path) for path in latest_paths)',
         (LATEST, SUFFIX), 'test_latest_paths_must_match_the_suffix_as_strings_in_order'),
    case('GC18-A3', DATA, 'read_replay_buffer', '全標本数と等しい要求まで過大と判定する。',
         'if count > total:\n            raise ValueError(f"sample count {count}',
         'if count >= total:\n            raise ValueError(f"sample count {count}',
         (OUTSIDE, COUNT, SAMPLES), 'test_sample_count_includes_exact_replay_size'),
    case('GC18-A4', DATA, 'read_replay_buffer', 'ちょうど1バッチの標本も不足として拒否する。',
         'if count < batch_size:', 'if count <= batch_size:', (EQUAL, COUNT, OUTSIDE, BATCH, SAMPLES),
         'test_latest_size_equal_to_batch_size_makes_one_full_update'),
    case('GC18-A5', TRAIN, '_validate_batches', 'バッチとミクロバッチの整除性の検査を外す。',
         '    if batch_size % micro_batch_size:\n        raise ValueError("batch_size must be a multiple of micro_batch_size")\n',
         '', (BATCH,), 'test_batch_is_divisible_by_microbatch_before_loading'),
    case('GC18-B1', TRAIN, '_validate_batches', 'ミクロバッチ数ではなくbatch_sizeの対ランク整除性を検査する。',
         'if (batch_size // micro_batch_size) % world_size:', 'if batch_size % world_size:',
         (BATCH,), 'test_microbatch_count_is_divisible_by_world_size'),
    case('GC18-B2', TRAIN, '_validate_batches', 'ミクロバッチ数ではなく指定標本数の対ランク整除性を検査し、latestなら飛ばす。',
         'if (batch_size // micro_batch_size) % world_size:',
         'if type(config["samples"]) is int and config["samples"] % world_size:',
         (BATCH,), 'test_microbatch_count_is_divisible_by_world_size'),
    case('GC18-B3', TRAIN, 'train_new', '新規学習の初期検査に実際のランク数の代わりに1を渡す。',
         '_validate_batches(config, fabric.world_size, replay_threads)\n        config["data"]',
         '_validate_batches(config, 1, replay_threads)\n        config["data"]',
         (BATCH,), 'test_two_rank_cli_rejects_indivisible_microbatch_count_before_loading', '学習、実教師ファイル'),
    case('GC18-B4', TRAIN, 'train_new', '解析した標本数を捨ててlatestで読む。',
         '    config = dict(config)\n    replay_threads = config.pop("replay_threads")',
         '    config = {**config, "samples": "latest"}\n    replay_threads = config.pop("replay_threads")',
         (SAMPLES, INTEGER_RESUME), 'test_numeric_sample_count_reaches_checkpoint_and_limits_positions_seen', SMALL_RUN),
    case('GC19-A1', TRAIN, 'learning_rate', 'ウォームアップの初回を0にずらす。',
         '(optimizer_steps + 1) / WARMUP_STEPS', 'optimizer_steps / WARMUP_STEPS',
         (LR_FORMULA, LR_WORKER), 'test_learning_rate_before_at_and_after_warmup'),
    case('GC19-A2', TRAIN, 'learning_rate', 'ウォームアップ後も学習率を線形に増やす。',
         'min(1.0, (optimizer_steps + 1) / WARMUP_STEPS)', '((optimizer_steps + 1) / WARMUP_STEPS)',
         (LR_FORMULA, LR_WORKER), 'test_learning_rate_before_at_and_after_warmup'),
    case('GC19-B1', TRAIN, '_run', '最初の最適化器グループだけに学習率を設定する。',
         '        for group in optimizer.param_groups:\n            group["lr"] = lr',
         '        for group in optimizer.param_groups[:1]:\n            group["lr"] = lr',
         (LR_WORKER,), 'test_each_optimizer_group_has_scheduled_lr_at_step', SMALL_RUN),
    case('GC19-B2', TRAIN, '_run', '現在の更新が終わった後に学習率を反映する。',
         '        for group in optimizer.param_groups:\n            group["lr"] = lr\n        optimizer.step()',
         '        optimizer.step()\n        for group in optimizer.param_groups:\n            group["lr"] = lr',
         (LR_WORKER,), 'test_each_optimizer_group_has_scheduled_lr_at_step', SMALL_RUN),
    case('GC19-B3', TRAIN, 'train_new', '次サイクルで累計更新数を0に戻して学習率の予定を引き継がない。',
         '"optimizer_steps": initial["optimizer_steps"], "optimizer_steps_start": initial["optimizer_steps"]',
         '"optimizer_steps": 0, "optimizer_steps_start": 0',
         (LR_WORKER,), 'test_next_cycle_uses_saved_optimizer_step_at_warmup_boundary', SMALL_RUN),
    case('GC20-A1', CLI, '_parse external-eval', '外部評価の必須3引数を省略できるようにする。',
         'external.add_argument(f"--{name}", type=Path, required=True)',
         'external.add_argument(f"--{name}", type=Path)',
         (EXTERNAL_ARGS,), 'test_external_eval_requires_its_arguments'),
    case('GC20-A2', CLI, '_parse export-onnx', 'ONNX書き出しの必須2引数を省略可能にする。',
         'export.add_argument(f"--{name}", type=Path, required=True)', 'export.add_argument(f"--{name}", type=Path)',
         (EXPORT_ARGS,), 'test_export_checkpoint_and_output_are_required'),
    case('GC20-A3', CLI, '_parse train', '新規学習と再開のreplay-threadsを省略可能にする。',
         'train.add_argument("--replay-threads", type=int, required=True)',
         'train.add_argument("--replay-threads", type=int)',
         (FABRIC_ARGS,), 'test_new_and_resumed_training_require_replay_threads'),
    case('GC20-A4', CLI, '_parse train', '新規学習のmicro-batch-sizeに既定値を与える。',
         'train.add_argument(f"--{name}", type=int, required=True)',
         'train.add_argument(f"--{name}", type=int, required=name != "micro-batch-size", default=4 if name == "micro-batch-size" else None)',
         (FABRIC_ARGS,), 'test_new_training_requires_microbatch_size'),
    case('GC20-B1', CLI, '_parse external-eval', '既存の不正値の表にないcpu:0を構文上の装置の選択肢へ足す。',
         'external.add_argument("--device", choices=("cuda", "cpu"), required=True)',
         'external.add_argument("--device", choices=("cuda", "cpu", "cpu:0"), required=True)',
         (EXTERNAL_ARGS,), 'test_external_eval_accepts_only_cpu_and_cuda_device_names'),
    case('GC20-B2', CLI, 'main external-eval', '構文で受理したcudaを実行時にcpuへ差し替える。',
         '            external_eval(**args)', '            external_eval(**{**args, "device": "cpu"})',
         (EXTERNAL_ARGS, EXTERNAL_OK), 'test_external_eval_reports_cuda_unavailable_after_parsing', 'GPU、実チェックポイント、学習'),
    case('GC21-A1', TRAIN, 'compile_training', '丸めの保存と決定的なコンパイルを無効にする。',
         '    torch._inductor.config.emulate_precision_casts = True\n    # 実行時の計測によるカーネル構成の変動を避け、再開前後の計算をそろえる。\n    torch._inductor.config.deterministic = True',
         '    torch._inductor.config.emulate_precision_casts = False\n    # 実行時の計測によるカーネル構成の変動を避け、再開前後の計算をそろえる。\n    torch._inductor.config.deterministic = False',
         (FLAGS, COMPILE), 'test_compilation_keeps_rounding_and_determinism_enabled_for_later_backward', SMALL_RUN),
    case('GC21-A2', TRAIN, '_run', '更新済みの元のネットでなく、コンパイル済みラッパーのキーを保存する。',
         'state["model"], state["optimizer"] = network.state_dict(), optimizer.state_dict()',
         'state["model"], state["optimizer"] = compiled.state_dict(), optimizer.state_dict()',
         (WEIGHTS, COMPILE), 'test_checkpoint_uses_original_keys_and_updated_weights_after_two_updates', SMALL_RUN),
    case('GC21-B1', TRAIN, 'diagnose', '最終診断の順伝播だけを追加でコンパイルし、診断専用グラフを作る。',
         '    for start in range(0, len(indices), config["batch_size"]):\n        batch = indices[start:start + config["batch_size"]]\n        tensors = _batch(model.forward_logits, data, batch, device, config)',
         '    forward = torch.compile(model.forward_logits, backend="eager", fullgraph=True)\n    for start in range(0, len(indices), config["batch_size"]):\n        batch = indices[start:start + config["batch_size"]]\n        tensors = _batch(forward, data, batch, device, config)',
         (COMPILE, WEIGHTS), 'test_two_updates_and_all_diagnostics_share_the_compilation_budget', SMALL_RUN),
    case('GC21-B2', TRAIN, '_finish', '最新ファイルの診断用集合へ過去サイクルの標本も混ぜる。',
         '("latest_training_sample", data.training_sample & latest, 1)',
         '("latest_training_sample", data.training_sample, 1)',
         (COMPILE, DIAGNOSTICS), 'test_final_diagnostics_distinguish_latest_from_replay_history', SMALL_RUN),
    case('GC22-A1', MEASURE, '_report → _integer', '概要の真偽値を整数として受理する。',
         'if type(value) is not int or value < 0:', 'if not isinstance(value, int) or value < 0:',
         (SUMMARY,), 'test_report_rejects_non_integer_summary_counts', REPORT),
    case('GC22-A2', MEASURE, '_report', '標準出力の重複欄をエラーにせず後の値を採る。',
         '            if name in fields:\n                raise ValueError(f"{source}: duplicate field {name}")\n', '',
         (STDOUT,), 'test_report_rejects_duplicate_stdout_fields', REPORT),
    case('GC22-A3', MEASURE, '_report', '経過秒の0を拒否せず、1秒に置き換えて集計する。',
         '    if elapsed == 0:\n        raise ValueError(f"{source}.elapsed_seconds: must be positive")',
         '    if elapsed == 0:\n        elapsed = 1.0',
         (STDOUT,), 'test_report_requires_strictly_positive_elapsed_seconds', REPORT),
    case('GC22-A4', MEASURE, '_report', '出力の検査和の16進の検証を省く。',
         'checksum = _hex(_field(fields, "network_sha256", source), 64, f"{source}.network_sha256")',
         'checksum = _field(fields, "network_sha256", source)',
         (STDOUT,), 'test_report_requires_a_sha256_checksum', REPORT),
    case('GC22-A5', MEASURE, 'run', '報告が完全でも非ゼロ終了を記録せず中止する。',
         '            code, stdout = _generate(args, variant, output, args.games, args.chunk_games)\n',
         '            code, stdout = _generate(args, variant, output, args.games, args.chunk_games)\n            _check_exit(code, output)\n',
         (COMPLETE, INCOMPLETE), 'test_complete_nonzero_exit_is_recorded_and_incomplete_exit_is_not', FAKE_GEN),
    case('GC22-B1', MEASURE, '_generate', 'stderrをstdoutへ合流させ、診断行を報告の入力にする。',
         'stdout=subprocess.PIPE, stderr=log,', 'stdout=subprocess.PIPE, stderr=subprocess.STDOUT,',
         (STDERR, SUCCESS, STDOUT, INCOMPLETE), 'test_stderr_cannot_supply_missing_stdout_fields', FAKE_GEN),
    case('GC22-B2', MEASURE, 'run', '非ゼロ終了かつ報告が不完全でも棋譜を削除する。',
         '            except (OSError, ValueError) as error:\n                if code != 0:\n',
         '            except (OSError, ValueError) as error:\n                if code != 0:\n                    for path in output.glob("*.mnsd"):\n                        path.unlink()\n',
         (INCOMPLETE, COMPLETE, WRITE_FAIL), 'test_incomplete_nonzero_exit_preserves_game_files', FAKE_GEN),
    case('GC22-B3', MEASURE, 'run → _generate', '奇数周だけ発行するシードを1増やすが、記録の周と順序は変えない。',
         '"--generation-commit", variant["commit"], "--seed", str(args.seed),',
         '"--generation-commit", variant["commit"], "--seed", str(args.seed + (\n            int(output.parent.name.removeprefix("round-")) % 2 if output.parent.name.startswith("round-") else 0)),',
         (ROUND, SUCCESS, APPEND), 'test_recorded_round_order_matches_generator_argv_seed', FAKE_GEN),
    case('GC23-A1', MEASURE, 'run', '絶対の周番号でなく今回の先頭からの相対偶奇で順序を決める。',
         'ordered = variants if number % 2 == 0 else reversed(variants)',
         'ordered = variants if (number - args.round_start) % 2 == 0 else reversed(variants)',
         (ROUND, APPEND), 'test_round_parity_uses_absolute_round_numbers', '本物のエンジン、生成で作る前提データ'),
    case('GC23-A2', MEASURE, 'run', '既存行のキーとの照合を飛ばし、出力先だけを検査する。',
         '    for number in rounds:\n        for variant in variants:\n            if (number, variant["name"]) in existing:\n                raise ValueError(f"{runs}: duplicate measurement: round={number}, name={variant[\'name\']}")\n',
         '', (DUP, LATE_DUP, EXISTING, APPEND), 'test_duplicate_run_is_rejected_from_existing_records', REPORT),
    case('GC23-B1', MEASURE, 'run', '最初の周の重複だけ確認し、後続の周の重複を見逃す。',
         '    for number in rounds:\n        for variant in variants:\n            if (number, variant["name"]) in existing:',
         '    for number in rounds[:1]:\n        for variant in variants:\n            if (number, variant["name"]) in existing:',
         (DUP, LATE_DUP, APPEND), 'test_duplicate_in_later_round_prevents_all_generation', REPORT),
    case('GC23-B2', MEASURE, 'run', '奇数周で発行順は反転するが、記録の順番欄は元の定義順を使う。',
         '"position": position, "name": variant["name"]',
         '"position": variants.index(variant), "name": variant["name"]',
         (ROUND, APPEND, SUCCESS), 'test_record_position_matches_generator_launch_order', FAKE_GEN),
]
