"""Point the phase 0 mutations at their phase 5 tests and extracted decisions."""

from z_cases import t


def register(module, cls, assignments):
    for ids, name in assignments:
        for ident in ids.split():
            OWNERS[ident] = t(module, cls, name)


OWNERS = {}
register("train", "TrainValidationTests", (
    ("GC16-A1", "invalid_commit_is_rejected_before_output"),
    ("GC16-A2", "cpu_bf16_is_rejected"),
    ("GC16-A3", "summary_marks_a_finished_run"),
    ("GC16-A4", "unfinished_training_cannot_initialize_the_next_cycle"),
    ("GC16-A5", "nonempty_training_output_is_preserved"),
    ("GC16-B1", "training_cli_reports_one_error_line_and_exits_one"),
    ("GC16-B2", "missing_checkpoint_does_not_create_output"),
    ("GC16-B3", "empty_training_diagnostic_sample_is_rejected_before_updates"),
))
register("train", "ResumeTests", (
    ("GC17-A1", "resume_compares_original_path_strings"),
    ("GC17-A2", "resume_checks_each_file_size_and_position_counts"),
    ("GC17-A3 GC17-B1", "resume_checks_both_saved_sampling_records"),
    ("GC17-B2", "resume_recomputes_and_rejects_changed_sampling_without_rewriting_checkpoint"),
))
register("train", "TrainingRecordsTests", (("GC17-B3", "sampling_digest_preserves_seed_and_selection_order"),))
register("cli", "SamplesArgumentTests", (("GC18-A1", "samples_parses_latest_and_positive_integers"),))
register("replay_buffer", "ReplayBufferTests", (
    ("GC18-A2", "latest_paths_must_match_the_suffix_as_strings_in_order"),
    ("GC18-A3", "sample_count_includes_exact_replay_size"),
    ("GC18-A4", "latest_size_equal_to_batch_size_makes_one_full_update"),
))
register("replay_buffer", "SamplingTests", (("Z4-B2", "sparse_sampling_matches_the_exchange_contract_and_preserves_random_state"),))
register("fabric", "FabricArgumentTests", (
    ("GC18-A5", "batch_is_divisible_by_microbatch_before_loading"),
    ("GC18-B1 GC18-B2", "microbatch_count_is_divisible_by_world_size"),
    ("GC20-A3", "new_and_resumed_training_require_replay_threads"),
    ("GC20-A4", "new_training_requires_microbatch_size"),
))
register("fabric", "FabricTests", (("GC18-B3", "two_rank_cli_rejects_indivisible_microbatch_count_before_loading"),))
register("train", "TrainingCycleTests", (
    ("GC18-B4", "numeric_sample_count_reaches_checkpoint_and_limits_positions_seen"),
    ("Z7-A1", "summary_contains_three_final_diagnostics_and_loading_rss"),
))
register("lr_schedule", "LearningRateBoundaryTests", (("GC19-A1 GC19-A2", "learning_rate_before_at_and_after_warmup"),))
register("lr_schedule", "LearningRateUpdateTests", (
    ("GC19-B1 GC19-B2", "each_optimizer_group_has_scheduled_lr_at_step"),
    ("GC19-B3", "next_cycle_uses_saved_optimizer_step_at_warmup_boundary"),
))
register("external", "ExternalArgumentTests", (
    ("GC20-A1", "external_eval_requires_its_arguments"),
    ("GC20-B1", "external_eval_accepts_only_cpu_and_cuda_device_names"),
    ("GC20-B2", "external_eval_reports_cuda_unavailable_after_parsing"),
))
register("export", "ExportArgumentTests", (("GC20-A2", "export_checkpoint_and_output_are_required"),))
register("compile", "CompilationSettingsTests", (("GC21-A1", "compilation_keeps_rounding_and_determinism_enabled_for_later_backward"),))
register("compile", "CompileTests", (
    ("GC21-A2", "checkpoint_uses_original_keys_and_updated_weights_after_multiple_updates"),
    ("GC21-B1", "two_updates_and_all_diagnostics_share_the_compilation_budget"),
    ("GC21-B2", "final_diagnostics_distinguish_latest_from_replay_history"),
))
for ids, name in (
    ("GC22-A1", "report_rejects_non_integer_summary_counts"),
    ("GC22-A2", "report_rejects_duplicate_stdout_fields"),
    ("GC22-A3", "report_requires_strictly_positive_elapsed_seconds"),
    ("GC22-A4", "report_requires_a_sha256_checksum"),
    ("GC22-A5 GC22-B3 GC23-B2", "complete_nonzero_exit_records_generator_argv_in_odd_round_order"),
    ("GC22-B1 GC22-B2", "incomplete_nonzero_exit_preserves_game_files"),
    ("GC23-A1", "round_parity_uses_absolute_round_numbers"),
    ("GC23-A2", "duplicate_run_is_rejected_from_existing_records"),
    ("GC23-B1", "duplicate_in_later_round_prevents_all_generation"),
):
    for ident in ids.split():
        OWNERS[ident] = "test_measure_generation.MeasurementTests.test_" + name

ADAPTATIONS = {
    "GC17-B2": ('    _validate_resume_sampling(state, config, _sampling_metadata(config, infos, selected))\n', ''),
    "Z2-B2": ('ordinals.astype("<i8", copy=False).tobytes()', 'np.sort(ordinals).astype("<i8", copy=False).tobytes()'),
}
