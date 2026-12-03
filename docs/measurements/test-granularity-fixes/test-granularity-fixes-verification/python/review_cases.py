"""Semantic mutants for the follow-up review, separate from the fixed 95 cases."""

from dataclasses import dataclass

from z_cases import COMMON, RUNNER, TRAIN, ZERO, t

MEASURE = "docs/measurements/alphazero-inference-transfer/measure-generation.py"
CLI = ZERO + "__main__.py"


def measurement(name):
    return f"test_measure_generation.MeasurementTests.test_{name}"


@dataclass(frozen=True)
class ReviewCase:
    id: str
    item: str
    path: str
    description: str
    old: str
    new: str
    owners: tuple[tuple[str | None, str], ...]
    after_old: str | None = None
    before_result: str = "survived"


seed_mismatch = t("train", "ResumeTests", "resume_recomputes_and_rejects_changed_sampling_without_rewriting_checkpoint")
file_mismatch = t("train", "ResumeTests", "resume_rejects_mismatched_file_metadata_without_writing")
summary_diag = t("train", "TrainingCycleTests", "summary_contains_three_final_diagnostics_and_loading_rss")
selection_diag = t("train", "TrainingRecordsTests", "final_diagnostic_sets_use_the_selected_game_occurrences")
compile_diag = t("compile", "CompileTests", "final_diagnostics_distinguish_latest_from_replay_history")
rate = t("lr_schedule", "LearningRateUpdateTests", "each_optimizer_group_has_scheduled_lr_at_step")
other_weights = t("fixture", "FixtureTests", "other_weights_are_rejected_before_output")
generator_exit = measurement("complete_nonzero_exit_records_generator_argv_in_odd_round_order")
missing_report = measurement("missing_summary_preserves_log_and_games_for_nonzero_exit")
append = measurement("round_parity_uses_absolute_round_numbers")
completed = t("train", "ResumeTests", "final_checkpoint_recreates_outputs_without_updates")
carry = t("train", "TrainingCycleTests", "init_carries_momentum_and_optimizer_steps_with_new_settings")
elapsed = t("runner", "CycleTests", "two_cycles_record_provenance_checks_cost_and_immutable_networks")
external_arguments = t("external", "ExternalArgumentTests", "external_eval_requires_its_arguments")
finished = t("train", "TrainValidationTests", "summary_marks_a_finished_run")
world_size = t("fabric", "FabricArgumentTests", "microbatch_count_is_divisible_by_world_size")
provenance = t("fabric", "FabricTests", "only_rank_zero_computes_provenance")
resume_list = t("train", "ResumeTests", "resume_reads_saved_paths_without_the_original_data_list")
resume_one = t("train", "ResumeTests", "resume_reads_a_single_replay_file_from_the_checkpoint")
propagate = "test_common.CommonTests.test_timeout_terminates_child_and_descendant_before_propagating"
strict = t("replay_buffer", "ReplayBufferTrainTests", "sigkill_resume_matches_uninterrupted_training")
malformed = t("train", "ResumeTests", "resume_reports_missing_provenance_path_before_missing_config_data")
launch = '            code, stdout = _generate(args, variant, output, args.games, args.chunk_games)\n'
resume_finishes = '        data, network = _resume(state, out_dir, fabric, replay_threads)\n    if fabric.global_rank == 0:\n'

CASES = [
    ReviewCase("P5R-B01a", "1", TRAIN, "再開の入口が保存パスの照合だけを呼ばない。",
               '    _validate_resume_paths(config["data"], records)\n', "", ((seed_mismatch, file_mismatch),),
               after_old="    _validate_resume_paths(config, records)\n"),
    ReviewCase("P5R-B01b", "1", TRAIN, "再開の入口がファイル情報の照合だけを呼ばない。",
               "    _validate_resume_file_info(records, infos)\n", "", ((seed_mismatch, file_mismatch),)),
    ReviewCase("P5R-B02", "2", TRAIN, "診断の局面数に対局数を書く。",
               '"game_count": len(games), "position_count": len(indices),',
               '"game_count": len(games), "position_count": len(games),',
               ((selection_diag, selection_diag), (compile_diag, compile_diag), (summary_diag, summary_diag))),
    ReviewCase("P5R-B03", "3", TRAIN, "要約の基準学習率の欄に最後の更新の学習率を書く。",
               '        "lr": config["lr"],\n        "training_count":',
               '        "lr": state["learning_curve"][-1]["lr"],\n        "training_count":', ((rate, rate),)),
    ReviewCase("P5R-B04", "4", TRAIN, "同じグラフとテンソル形状ならONNXと重みの値を照合しない。",
               '        if path.read_bytes() != onnx_bytes:\n',
               '        import onnx as onnx_format\n'
               '        graph = onnx_format.load_model_from_string(path.read_bytes()).graph\n'
               '        expected = onnx_format.load_model_from_string(onnx_bytes).graph\n'
               '        if ([node.op_type for node in graph.node], [tuple(x.dims) for x in graph.initializer]) != (\n'
               '            [node.op_type for node in expected.node], [tuple(x.dims) for x in expected.initializer],\n'
               '        ):\n', ((other_weights, other_weights),)),
    ReviewCase("P5R-B05a", "5a", MEASURE, "完全な報告があっても正の終了コードで中止する。",
               launch, launch + '            if code > 0:\n                _check_exit(code, output)\n',
               ((generator_exit, generator_exit),)),
    ReviewCase("P5R-B05b", "5b", MEASURE, "要約がないとき、生成器の終了コードとログを診断に添えない。",
               '            except (OSError, ValueError) as error:\n',
               '            except ValueError as error:\n',
               ((measurement("incomplete_nonzero_exit_preserves_game_files"), missing_report),)),
    ReviewCase("P5R-B05c", "5c", MEASURE, "追記の前に前の周の出力まで衝突として検査する。",
               '    for number in rounds:\n        for variant in variants:\n            _check_output',
               '    for number in range(max(0, args.round_start - 1), rounds.stop):\n'
               '        for variant in variants:\n            _check_output', ((append, append),)),
    ReviewCase("P5R-B06a", "6a", TRAIN, "全更新済みから出力を再生成するときだけ累計の損失を捨てる。",
               '        data, network = _resume(state, out_dir, fabric, replay_threads)\n',
               '        if state["completed_steps"] == state["total_steps"]:\n'
               '            state["loss_sums"] = _zero_losses()\n'
               '        data, network = _resume(state, out_dir, fabric, replay_threads)\n', ((completed, completed),)),
    ReviewCase("P5R-B06b", "6b", TRAIN, "次サイクルで最初のBatchNormの重みとバイアスのモーメンタムを取り違える。",
               '        optimizer.load_state_dict(state["optimizer"])\n',
               '        optimizer.load_state_dict(state["optimizer"])\n'
               '        if state["completed_steps"] == 0:\n'
               '            weight = optimizer.state[network.trunk[1].weight]\n'
               '            bias = optimizer.state[network.trunk[1].bias]\n'
               '            weight["momentum_buffer"], bias["momentum_buffer"] = bias["momentum_buffer"], weight["momentum_buffer"]\n',
               ((carry, carry),)),
    ReviewCase("Z8-B2", "7", RUNNER, "最初のサイクル以外では、前のサイクルの検査秒数を使い回す。",
               '        elapsed = float((self.root / out / "elapsed-seconds").read_text(encoding="utf-8"))',
               '        elapsed_source = out if cycle == self.options.first_cycle else self.options.cycle_path(cycle - 1) + "/check"\n'
               '        elapsed = float((self.root / elapsed_source / "elapsed-seconds").read_text(encoding="utf-8"))',
               ((elapsed, elapsed),), before_result="detected"),
    ReviewCase("P5R-B09a", "9a", CLI, "外部評価の拒否で一行のエラーの前に余分な警告を出す。",
               '        print("minase_zero: " + " ".join(str(error).split()), file=sys.stderr)',
               '        if sys.argv[1:2] == ["external-eval"]:\n'
               '            print("warning: external evaluation failed", file=sys.stderr)\n'
               '        print("minase_zero: " + " ".join(str(error).split()), file=sys.stderr)',
               ((external_arguments, external_arguments),)),
    ReviewCase("P5R-B09b", "9b", TRAIN, "完了済みの再開を拒否する前に既存のONNXを消す。",
               '        raise ValueError(f"training is already complete: {out_dir}")',
               '        (out_dir / "model.onnx").unlink(missing_ok=True)\n'
               '        raise ValueError(f"training is already complete: {out_dir}")', ((finished, finished),)),
    ReviewCase("P5R-B09c", "9c", TRAIN, "latest指定のときだけランク数に対する整除性の検査を飛ばす。",
               '    if (batch_size // micro_batch_size) % world_size:',
               '    if config["samples"] != "latest" and (batch_size // micro_batch_size) % world_size:',
               ((world_size, world_size),)),
    ReviewCase("P5R-B09d", "9d", TRAIN, "新規学習の来歴の生成へ、引数でなく正規化したパスを渡す。",
               '_file_provenance(path, info) for path, info in zip(config["data"], infos)',
               '_file_provenance(str(info.path), info) for info in infos', ((provenance, provenance),)),
    ReviewCase("P5R-B09e", "9e", TRAIN, "保存済みの教師が1ファイルだけの場合に限って再開を拒否する。",
               '    started = time.perf_counter()\n    data, infos, selected, retained = _read_training_data(config, fabric, replay_threads)',
               '    if len(config["data"]) == 1:\n        raise ValueError("resume requires several data files")\n'
               '    started = time.perf_counter()\n    data, infos, selected, retained = _read_training_data(config, fabric, replay_threads)',
               ((resume_list, resume_one),)),
    ReviewCase("P5R-B09f", "9f", COMMON, "最初のcommunicateに期限の値を渡さない。",
               'output, errors = process.communicate(timeout=seconds)', 'output, errors = process.communicate()',
               ((propagate, propagate),)),
    ReviewCase("P5R-B09g", "9g", TRAIN, "再開からの要約だけ、累計の更新回数を浮動小数にする。",
               resume_finishes, resume_finishes + '        state["optimizer_steps"] = float(state["optimizer_steps"])\n',
               ((strict, strict),)),
    ReviewCase("P5R-check-negative", "5a", MEASURE, "完全な報告があっても負の終了コードで中止する。",
               launch, launch + '            if code < 0:\n                _check_exit(code, output)\n',
               ((generator_exit, generator_exit),), before_result="detected"),
    ReviewCase("P5R-check-order", "A", TRAIN, "両欄が欠ける場合に `config[\"data\"]` を来歴の `path` より先に読む。",
               '    paths = [record["path"] for record in records]\n    if config["data"] != paths:',
               '    if config["data"] != [record["path"] for record in records]:', ((None, malformed),)),
]
