"""Frozen semantic mutations for Z1 to Z9; strings select one production statement."""

from dataclasses import dataclass

ZERO = "tools/train/zero/minase_zero/"
TRAIN, DATA, EXTERNAL, RUNNER = (ZERO + module + ".py" for module in ("train", "data", "external", "runner"))
COMMON = "scripts/vast/common/common.py"
NONE = "学習、初期化、ONNX書き出し、Fabric起動、教師ファイル、torchrun"
READ = "学習、初期化、ONNX書き出し、Fabric起動、torchrun"
SHORT = "長い学習、GPU"
CPU = "GPU"


def t(module, cls, name):
    return f"tests.test_{module}.{cls}.test_{name}"


@dataclass(frozen=True)
class ZCase:
    id: str
    path: str
    symbol: str
    description: str
    old: str
    new: str
    test: str
    owner: str
    resources: str
    baseline: tuple[str, str] | None = None


replay = lambda name: t("replay_buffer", "ReplayBufferTests", name)
replay_train = lambda name: t("replay_buffer", "ReplayBufferTrainTests", name)
training = lambda name: t("train", "TrainTests", name)
records = lambda name: t("train", "TrainingRecordsTests", name)
resume = lambda name: t("train", "ResumeTests", name)
fabric = lambda name: t("fabric", "FabricTests", name)
assignment = t("batch_assignment", "RankAssignmentTests", "microbatch_membership_and_order_follow_rank_for_every_update")
rows = t("batch_assignment", "TrainingAssignmentTests", "updates_and_resume_feed_the_assigned_data_rows")
short_cycle = replay_train("replay_buffer_resume_preserves_order_learning_curve_and_onnx_bytes")
gradients = fabric("preclip_gradients_are_independent_of_world_size")
accumulation = t("accumulation", "AccumulationTests", "gradients_are_the_mean_and_statistics_update_for_every_microbatch")
lr = t("lr_schedule", "DistributedLearningRateTests", "learning_rate_contract_in_torchrun")
external = t("external", "ExternalEvaluationTests", "cli_records_provenance_and_does_not_modify_checkpoint")
runner = t("runner", "CycleTests", "two_cycles_record_provenance_checks_cost_and_immutable_networks")
timeout = "test_common.CommonTests.test_timeout_terminates_child"
new_timeout = "test_common.CommonTests.test_timeout_terminates_child_and_descendant_before_propagating"
rank_slice = "[:, rank::world_size]"
rank_tail = "    used = selected[:len(selected) // batch_size * batch_size]\n    return used.reshape(-1, batch_size // micro_batch_size, micro_batch_size)"
legacy = '    if "samples" not in config:\n        raise ValueError("resume requires samples in checkpoint config")'
write_summary = '        "elapsed_seconds": {**state["elapsed_seconds"], "diagnostics": diagnostic_seconds},'


CASES = [
    ZCase("Z1-A1", DATA, "read_replay_buffer", "0以外のランクにも最新の検証行を保持させる。",
          "rank == 0 and index >= latest_start", "index >= latest_start",
          replay("ranks_keep_assigned_occurrences_and_rank_zero_diagnostics_without_the_tail"),
          replay("ranks_keep_assigned_occurrences_and_rank_zero_diagnostics_without_the_tail"), READ),
    ZCase("Z1-B1", DATA, "rank_microbatches", "要求されたランクを無視して常にランク0を割り当てる。",
          rank_slice, "[:, 0::world_size]", "", assignment, NONE),
    ZCase("Z1-B2", DATA, "rank_microbatches", "2ランクのときランク0とランク1の所属を丸ごと交換する。",
          rank_slice, "[:, (1 - rank if world_size == 2 else rank)::world_size]", "", assignment, NONE),
    ZCase("Z1-B3", DATA, "rank_microbatches", "隣の担当マイクロバッチへ進むときの歩幅を1増やす。",
          rank_slice, "[:, rank::world_size + 1]", "", assignment, NONE),
    ZCase("Z1-B4", DATA, "rank_microbatches", "各マイクロバッチ内の順序を逆にする。",
          rank_slice, "[:, rank::world_size, ::-1]", "", assignment, NONE),
    ZCase("Z1-B5", DATA, "rank_microbatches", "端数を切らず、先頭から補って次の更新に入れる。",
          rank_tail, "    size = (len(selected) + batch_size - 1) // batch_size * batch_size\n"
                     "    used = np.resize(selected, size)\n"
                     "    return used.reshape(-1, batch_size // micro_batch_size, micro_batch_size)",
          "", assignment, NONE),
    ZCase("Z1-B6", TRAIN, "_run", "割り当ては正しくても毎回最初の更新の行の列を渡す。",
          "data, order[step], config, mask, step", "data, order[0], config, mask, step", short_cycle, rows, SHORT),
    ZCase("Z1-B7", TRAIN, "_run", "途中から再開したとき最初に行うべき更新を1回飛ばす。",
          '    for step in range(state["completed_steps"], state["total_steps"]):',
          '    start = state["completed_steps"]\n    for step in range(start + int(start > 0), state["total_steps"]):',
          short_cycle, rows, SHORT),
    ZCase("Z1-B8", TRAIN, "_run", "割り当ての通し番号を保持したデータの行へ変換しない。",
          "order = indices[np.searchsorted(retained, assigned)]", "order = assigned", short_cycle, rows, SHORT),
    ZCase("Z1-B9", TRAIN, "accumulate_gradients", "平均する損失の係数の分子からランク数を落とす。",
          'scale = fabric.world_size / (config["batch_size"] // micro_batch_size)',
          'scale = 1 / (config["batch_size"] // micro_batch_size)', gradients, gradients, CPU),
    ZCase("Z1-B10", TRAIN, "accumulate_gradients", "ランク1の逆伝播を0倍して勾配に寄与させない。",
          "fabric.backward(total_loss(losses) * scale)", "fabric.backward(total_loss(losses) * (scale if fabric.global_rank == 0 else 0))",
          gradients, gradients, CPU),
    ZCase("Z1-B11", TRAIN, "accumulate_gradients", "全ランク共通の損失の係数を2倍する。",
          "fabric.backward(total_loss(losses) * scale)", "fabric.backward(total_loss(losses) * scale * 2)",
          accumulation, accumulation, CPU),
    ZCase("Z1-B12", TRAIN, "accumulate_gradients", "最後以外の逆伝播でもランク間で勾配を同期する。",
          "enabled=index + 1 < len(batches)", "enabled=False", gradients, gradients, CPU),
    ZCase("Z1-B13", TRAIN, "_run", "共通の上限ではなくランク1で2倍の上限を使う。",
          'clip_grad_norm_(model.parameters(), config["clip_grad_norm"],',
          'clip_grad_norm_(model.parameters(), config["clip_grad_norm"] * (1 + fabric.global_rank),',
          gradients, fabric("both_ranks_clip_the_synchronized_gradient_to_the_same_limit"), SHORT),
    ZCase("Z1-B14", TRAIN, "_run", "2回目以降の更新では保存してきたモーメンタムを捨てる。",
          "        optimizer.step()\n", "        if step > 0:\n            for group in optimizer.param_groups:\n"
          "                for parameter in group['params']:\n                    optimizer.state[parameter].pop('momentum_buffer', None)\n"
          "        optimizer.step()\n", lr,
          t("batch_assignment", "TrainingAssignmentTests", "momentum_and_loss_averages_include_each_update_across_saves"), SHORT),
    ZCase("Z1-B15", TRAIN, "_run", "保存区間の損失の和を直前の更新の値で上書きする。",
          "        _accumulate(interval_sums, losses, 1)", "        interval_sums = _zero_losses()\n        _accumulate(interval_sums, losses, 1)", lr,
          t("batch_assignment", "TrainingAssignmentTests", "momentum_and_loss_averages_include_each_update_across_saves"), SHORT),
    ZCase("Z2-A1", TRAIN, "_run", "保存間隔に届かない最後の区間を保存しない。",
          'if (step + 1) % config["checkpoint_steps"] == 0 or step + 1 == state["total_steps"]:',
          'if (step + 1) % config["checkpoint_steps"] == 0:',
          training("order_digest_counts_and_batch_normalization_follow_the_contract"),
          t("compile", "CompileTests", "two_updates_and_all_diagnostics_share_the_compilation_budget"), SHORT),
    ZCase("Z2-B1", TRAIN, "_counts", "端数にある局面も実際に訓練した局面数に数える。",
          "training = len(np.unique(selected[:used]))", "training = len(np.unique(selected))",
          replay_train("summary_and_checkpoint_record_sampling_contract_and_global_update_ordinals"),
          records("counts_exclude_the_tail_and_old_validation"), READ),
    ZCase("Z2-B2", TRAIN, "_run", "順序のハッシュで更新内の抽出順を捨てて通し番号をソートする。",
          "selected[step * batch_size:(step + 1) * batch_size].astype(\"<i8\").tobytes()",
          "np.sort(selected[step * batch_size:(step + 1) * batch_size]).astype(\"<i8\").tobytes()",
          replay_train("summary_and_checkpoint_record_sampling_contract_and_global_update_ordinals"), records("data_order_digest_preserves_each_global_batch_in_order"), NONE,
          ('ordinals.astype("<i8").tobytes()', 'np.sort(ordinals).astype("<i8").tobytes()')),
    ZCase("Z2-B3", TRAIN, "_diagnostic_sets", "最新の診断で最新ファイルの代わりに過去のファイルを選ぶ。",
          'data.training_sample & latest, 1)', 'data.training_sample & ~latest, 1)',
          replay_train("diagnostics_use_sampled_games_and_latest_cycle_only"), records("final_diagnostic_sets_use_the_selected_game_occurrences"), READ),
    ZCase("Z2-B4", TRAIN, "_file_provenance", "引数のパスではなく正規化済みのパスを保存する。",
          '        "path": path,\n        "size": info.size,', '        "path": str(info.path),\n        "size": info.size,',
          training("provenance_preserves_argument_paths_header_and_environment"), records("file_provenance_preserves_argument_path_and_source_metadata"), READ),
    ZCase("Z2-B5", TRAIN, "_environment", "CPUの実行環境には機種名でなく装置の種類だけを記録する。",
          'if device.type == "cuda" else platform.machine()', 'if device.type == "cuda" else device.type',
          training("provenance_preserves_argument_paths_header_and_environment"), records("cpu_environment_records_the_actual_versions_and_machine"), NONE),
    ZCase("Z2-B6", TRAIN, "_sampling_metadata", "保存するファイルごとの抽出前の件数の順序を反転する。",
          '"file_training_counts": [info.training_count for info in infos]',
          '"file_training_counts": [info.training_count for info in reversed(infos)]',
          replay_train("summary_and_checkpoint_record_sampling_contract_and_global_update_ordinals"),
          records("sampling_digest_preserves_seed_and_selection_order"), READ),
    ZCase("Z3-B1", TRAIN, "_resume", "保存済みのパス列を使わず、再開時にもデータ一覧を読み直す。",
          '    records = state["provenance"]["files"]\n',
          '    config["data"] = _read_data_list(out_dir.with_name(out_dir.name + "-data.json"))\n'
          '    records = state["provenance"]["files"]\n',
          training("data_list_stores_only_paths_and_resume_does_not_read_the_list"),
          resume("resume_reads_saved_paths_without_the_original_data_list"), SHORT),
    ZCase("Z3-B2", TRAIN, "resume", "サンプリング記録を欠く未完チェックポイントをlatestとして再開する。",
          legacy, '    if "samples" not in config:\n        config["samples"] = state["samples"] = "latest"',
          replay_train("checkpoint_without_samples_can_initialize_but_cannot_resume"),
          resume("legacy_checkpoint_without_samples_cannot_resume"), NONE),
    ZCase("Z3-B3", TRAIN, "train_new", "サンプリング記録がない完了済みの学習済みチェックポイントを初期値として拒む。",
          '        if initial["completed_steps"] != initial["total_steps"]:',
          '        if initial["optimizer"] is not None and "samples" not in initial["config"]:\n'
          '            raise ValueError("init requires samples in checkpoint config")\n'
          '        if initial["completed_steps"] != initial["total_steps"]:',
          replay_train("checkpoint_without_samples_can_initialize_but_cannot_resume"),
          t("train", "TrainingCycleTests", "legacy_finished_checkpoint_can_initialize_the_next_cycle"), SHORT),
    ZCase("Z3-B4", TRAIN, "resume", "要求された学習率と保存した基準率の違いを拒否しない。",
          '    if lr != config["lr"]:\n        raise ValueError(f"resume lr {lr} differs from checkpoint lr {config[\'lr\']}")\n',
          "", lr, resume("resume_rejects_changed_base_learning_rate_before_loading"), NONE),
    ZCase("Z3-B5", TRAIN, "_resume", "再開時に教師ファイルの来歴のハッシュを計算し直す。",
          "    peak_rss = _peak_rss_bytes()\n", '    peak_rss = _peak_rss_bytes()\n'
          '    for record, info in zip(records, infos):\n        record["sha256"] = _sha256(info.path)\n',
          training("resume_uses_recorded_provenance_without_rechecking_content_hash"),
          resume("resume_keeps_the_recorded_content_hash"), SHORT),
    ZCase("Z3-B6", TRAIN, "_run", "全更新済みからの出力の作り直しでもチェックポイントを書き換える。",
          '    interval_sums, interval_count = _zero_losses(), 0\n    interval_started',
          '    if state["completed_steps"] == state["total_steps"] and fabric.global_rank == 0:\n'
          '        _save_checkpoint(out_dir / "checkpoint.pt", state)\n'
          '    interval_sums, interval_count = _zero_losses(), 0\n    interval_started',
          training("final_checkpoint_recreates_outputs_without_updates"),
          resume("final_checkpoint_recreates_outputs_without_updates"), SHORT),
    ZCase("Z3-B7", TRAIN, "_resume", "開始時のランク数の記録を再開したランク数で上書きする。",
          '    records = state["provenance"]["files"]\n',
          '    state["provenance"]["world_size"] = fabric.world_size\n    records = state["provenance"]["files"]\n',
          training("resume_can_change_world_size_and_replay_threads"),
          t("replay_buffer", "ReplayBufferTrainTests", "resume_can_change_world_size_and_replay_threads"), SHORT),
    ZCase("Z3-B8", TRAIN, "train_new", "次のサイクルで前の最適化器のモーメンタムを引き継がない。",
          '"model": initial["model"], "optimizer": initial["optimizer"]',
          '"model": initial["model"], "optimizer": None',
          training("init_carries_momentum_and_optimizer_steps_with_new_settings"),
          t("train", "TrainingCycleTests", "init_carries_momentum_and_optimizer_steps_with_new_settings"), SHORT),
    ZCase("Z4-A1", DATA, "read_replay_buffer", "整数指定を無視し、最新の訓練局面数だけを選ぶ。",
          'if samples == "latest" else samples', 'if samples == "latest" else sum(info.training_count for info in infos[latest_start:])',
          replay("integer_samples_selects_requested_count_without_replacement_and_drops_tail"),
          replay("integer_samples_selects_requested_count_without_replacement_and_drops_tail"), READ),
    ZCase("Z4-B1", DATA, "read_replay_buffer", "latest件の基準に最新ではなく全ファイルの訓練局面数を使う。",
          'sum(info.training_count for info in infos[latest_start:]) if samples',
          'sum(info.training_count for info in infos) if samples',
          replay("same_seed_reproduces_selection_and_other_seed_changes_it"),
          replay("same_seed_reproduces_selection_and_other_seed_changes_it"), READ),
    ZCase("Z4-B2", DATA, "sample_training_indices", "先に選んだ局面を次の抽出位置でも選べるようにする。",
          "        selected[index] = moved[other] if other in moved else other",
          "        selected[index] = selected[0] if index else other",
          replay("sparse_sampling_matches_the_exchange_contract_and_preserves_random_state"),
          replay("sparse_sampling_matches_the_exchange_contract_and_preserves_random_state"), NONE),
    ZCase("Z4-B3", DATA, "read_replay_buffer", "ランク0では過去サイクルの検証局面も保持する。",
          "rank == 0 and index >= latest_start", "rank == 0", replay("selected_positions_exclude_validation_and_keep_only_latest_validation"),
          replay("selected_positions_exclude_validation_and_keep_only_latest_validation"), READ),
    ZCase("Z4-B4", TRAIN, "_resume", "再開でチェックポイントにある累計損失を破棄する。",
          '    state["elapsed_seconds"]["loading"] += loading_seconds\n',
          '    state["elapsed_seconds"]["loading"] += loading_seconds\n    state["loss_sums"] = _zero_losses()\n',
          short_cycle, replay_train("sigkill_resume_matches_uninterrupted_training"), SHORT),
    ZCase("Z5-A1", TRAIN, "export_checkpoint", "既存の出力先の拒否を省き、ONNXで上書きする。",
          '    if out.exists() or out.is_symlink():\n        raise ValueError(f"output already exists: {out}")\n', "",
          t("export", "ExportTests", "existing_output_raises_and_cli_preserves_its_contents"),
          t("export", "ExportArgumentTests", "existing_output_is_preserved_without_a_checkpoint"), NONE),
    ZCase("Z5-B1", TRAIN, "export_checkpoint", "既存の出力先を確認するより先にチェックポイントを開く。",
          '    if out.exists() or out.is_symlink():\n        raise ValueError(f"output already exists: {out}")\n'
          '    state = _load_checkpoint(checkpoint)\n',
          '    state = _load_checkpoint(checkpoint)\n    if out.exists() or out.is_symlink():\n'
          '        raise ValueError(f"output already exists: {out}")\n',
          t("export", "ExportTests", "existing_output_raises_and_cli_preserves_its_contents"),
          t("export", "ExportArgumentTests", "existing_output_is_preserved_without_a_checkpoint"), NONE),
    ZCase("Z5-B2", TRAIN, "fixture_eval", "重みの不一致を確認する前に固定局面集を開く。",
          '    onnx_bytes = onnx.read_bytes()\n', '    onnx_bytes = onnx.read_bytes()\n    fixture.read_bytes()\n',
          t("fixture", "FixtureTests", "other_weights_are_rejected_before_output"),
          t("fixture", "FixtureTests", "other_weights_are_rejected_before_output"), "学習、Fabric起動、教師ファイル、torchrun"),
    ZCase("Z6-A1", EXTERNAL, "external_eval", "チェックポイントの検査和をデータの検査和で取り違える。",
          '"checkpoint_sha256": checkpoint_sha256', '"checkpoint_sha256": data_sha256', external, external, CPU),
    ZCase("Z6-B1", EXTERNAL, "external_eval", "外部評価の所要時間に結果の直列化を含める。",
          '    text = json.dumps(summary, ensure_ascii=False, allow_nan=False, indent=2) + "\\n"',
          '    json.dumps(summary, ensure_ascii=False, allow_nan=False, indent=2)\n'
          '    summary["elapsed_seconds"] = time.perf_counter() - started\n'
          '    text = json.dumps(summary, ensure_ascii=False, allow_nan=False, indent=2) + "\\n"', external, external, CPU),
    ZCase("Z7-A1", TRAIN, "_finish", "測った読込時の最大常駐メモリを要約に記録しない。",
          '        "loading_peak_rss_bytes": state["loading_peak_rss_bytes"],\n', "",
          fabric("only_rank_zero_computes_provenance"),
          t("compile", "CompileTests", "two_updates_and_all_diagnostics_share_the_compilation_budget"), SHORT),
    ZCase("Z7-B1", TRAIN, "_finish", "読込と学習の経過秒を要約で取り違える。",
          write_summary, '        "elapsed_seconds": {"loading": state["elapsed_seconds"]["training"],\n'
          '                            "training": state["elapsed_seconds"]["loading"], "diagnostics": diagnostic_seconds},',
          fabric("only_rank_zero_computes_provenance"), fabric("only_rank_zero_computes_provenance"), CPU),
    ZCase("Z8-B1", RUNNER, "checking", "ネットの検査の経過秒のファイルを読まず0を記録する。",
          'elapsed = float((self.root / out / "elapsed-seconds").read_text(encoding="utf-8"))', 'elapsed = 0.0', runner, runner, NONE),
    ZCase("Z9-B1", COMMON, "run_timed", "期限切れで集まりではなく直接の子プロセスだけを終了させる。",
          '    with subprocess.Popen(args, text=text, start_new_session=True, **kwargs) as process:\n'
          '        try:\n            output, errors = process.communicate(timeout=seconds)\n'
          '        except BaseException:\n            try:\n                os.killpg(process.pid, signal.SIGTERM)\n'
          '            except ProcessLookupError:\n                pass\n'
          '            try:\n                process.communicate(timeout=5)\n            except subprocess.TimeoutExpired:\n'
          '                try:\n                    os.killpg(process.pid, signal.SIGKILL)\n                except ProcessLookupError:\n'
          '                    pass\n                process.communicate()\n            raise\n',
          '    with subprocess.Popen(args, text=text, start_new_session=True, **kwargs) as process:\n'
          '        try:\n            output, errors = process.communicate(timeout=seconds)\n'
          '        except BaseException:\n            process.terminate()\n            process.wait()\n            raise\n',
          timeout, new_timeout, "実際の期限切れ（実プロセスとpidfdのみ許容）"),
]
