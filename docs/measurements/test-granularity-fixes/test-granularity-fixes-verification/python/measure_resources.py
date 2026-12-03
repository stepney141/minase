"""Measure named unittest cases in fresh processes, tracing the actual resource boundaries."""

from collections import Counter
import csv
import os
from pathlib import Path
import re
import subprocess
import sys

from after_cases import OWNERS
from run_mutations import HERE, MEASURE, ROOT, ZERO
from z_cases import COMMON, t


FORBIDDEN = set("learning initialization onnx_export fabric_launch teacher_opens torchrun".split())
# Counters in addition to the phase 5 exclusions, used to distinguish phase entry
# from an actual update, a Fabric object from its launch, and model construction.
COUNTERS = ("learning", "loop_entries", "initialization", "onnx_export", "fabric_launch", "fabric_created", "network",
            "teacher_opens", "torchrun", "children", "openat_creations", "interpreter")


def targets():
    def group(module, cls, *names, allow=()):
        for name in names:
            tests[t(module, cls, name)] = FORBIDDEN.difference(allow)

    tests = {}
    group("batch_assignment", "RankAssignmentTests", "microbatch_membership_and_order_follow_rank_for_every_update")
    tests[next(iter(tests))] |= {"network", "fabric_created", "children", "loop_entries"}
    group("train", "TrainValidationTests", "cpu_bf16_is_rejected", "summary_marks_a_finished_run",
          "unfinished_training_cannot_initialize_the_next_cycle", "nonempty_training_output_is_preserved",
          "missing_checkpoint_does_not_create_output", "training_cli_reports_one_error_line_and_exits_one")
    group("train", "TrainValidationTests", "invalid_commit_is_rejected_before_output", allow=("initialization",))
    tests[OWNERS["GC16-A1"]].add("network")
    group("train", "TrainValidationTests", "empty_training_diagnostic_sample_is_rejected_before_updates",
          allow=("teacher_opens",))
    group("train", "DataListTests", "invalid_data_lists_report_filename_and_one_error_line")
    group("train", "TrainingRecordsTests", "sampling_digest_preserves_seed_and_selection_order",
          "counts_exclude_the_tail_and_old_validation", "final_diagnostic_sets_use_the_selected_game_occurrences",
          "file_provenance_preserves_argument_path_and_source_metadata", allow=("teacher_opens",))
    group("train", "TrainingRecordsTests", "cpu_environment_records_the_actual_versions_and_machine",
          "data_order_digest_preserves_each_global_batch_in_order")
    group("train", "ResumeTests", "resume_compares_original_path_strings", "resume_checks_both_saved_sampling_records",
          "resume_rejects_changed_base_learning_rate_before_loading", "legacy_checkpoint_without_samples_cannot_resume",
          "resume_checks_each_file_size_and_position_counts", "resume_reports_missing_provenance_path_before_missing_config_data")
    group("train", "ResumeTests", "resume_recomputes_and_rejects_changed_sampling_without_rewriting_checkpoint",
          "resume_rejects_mismatched_file_metadata_without_writing", allow=("teacher_opens",))
    group("train", "ResumeTests", "resume_reads_saved_paths_without_the_original_data_list",
          "resume_keeps_the_recorded_content_hash", "final_checkpoint_recreates_outputs_without_updates",
          "resume_reads_a_single_replay_file_from_the_checkpoint", allow=("teacher_opens", "onnx_export"))
    group("cli", "SamplesArgumentTests", "samples_parses_latest_and_positive_integers",
          "samples_is_required_and_rejects_invalid_values", "resume_rejects_samples")
    group("replay_buffer", "ReplayBufferArgumentTests", "new_training_requires_latest_data")
    group("replay_buffer", "SamplingTests", "sparse_sampling_matches_the_exchange_contract_and_preserves_random_state",
          "sampling_rejects_count_above_total")
    group("replay_buffer", "ReplayBufferTests", "latest_paths_must_match_the_suffix_as_strings_in_order",
          "sample_count_includes_exact_replay_size", "latest_size_equal_to_batch_size_makes_one_full_update",
          "samples_outside_training_bounds_fail_before_replay", "same_seed_reproduces_selection_and_other_seed_changes_it",
          "ranks_keep_assigned_occurrences_and_rank_zero_diagnostics_without_the_tail",
          "integer_samples_selects_requested_count_without_replacement_and_drops_tail",
          "selected_positions_exclude_validation_and_keep_only_latest_validation", allow=("teacher_opens",))
    group("fabric", "FabricArgumentTests", "new_and_resumed_training_require_replay_threads",
          "new_training_requires_microbatch_size", "batch_is_divisible_by_microbatch_before_loading",
          "microbatch_count_is_divisible_by_world_size", "train_outside_torchrun_and_missing_environment_variables_fail")
    group("fabric", "FabricTests", "two_rank_cli_rejects_indivisible_microbatch_count_before_loading",
          allow=("fabric_launch", "torchrun"))
    group("lr_schedule", "LearningRateBoundaryTests", "learning_rate_before_at_and_after_warmup",
          "resume_requires_an_explicit_base_learning_rate")
    group("lr_schedule", "LearningRateUpdateTests", "each_optimizer_group_has_scheduled_lr_at_step",
          "next_cycle_uses_saved_optimizer_step_at_warmup_boundary", allow=("learning", "teacher_opens", "onnx_export"))
    group("external", "ExternalArgumentTests", "external_eval_requires_its_arguments",
          "external_eval_accepts_only_cpu_and_cuda_device_names", "existing_output_and_dangling_symlink_are_rejected_immediately")
    group("external", "ExternalArgumentTests", "external_eval_reports_cuda_unavailable_after_parsing", allow=("teacher_opens",))
    group("export", "ExportArgumentTests", "export_checkpoint_and_output_are_required",
          "existing_output_is_preserved_without_a_checkpoint")
    group("fixture", "FixtureTests", "other_weights_are_rejected_before_output", allow=("initialization", "onnx_export"))
    group("compare_validation", "ComparisonOutputTests", "existing_output_is_preserved")
    group("compile", "GradientToolTests", "gradient_tool_writes_cpu_results_from_init_and_an_external_directory",
          allow=("initialization", "onnx_export", "teacher_opens"))
    report = "test_measure_generation.MeasurementTests.test_"
    for name in ("report_rejects_non_integer_summary_counts", "report_rejects_duplicate_stdout_fields",
                 "report_requires_strictly_positive_elapsed_seconds", "report_requires_a_sha256_checksum",
                 "round_parity_uses_absolute_round_numbers", "duplicate_run_is_rejected_from_existing_records",
                 "duplicate_in_later_round_prevents_all_generation"):
        tests[report + name] = FORBIDDEN | {"children"}
    tests[report + "missing_summary_preserves_log_and_games_for_nonzero_exit"] = (FORBIDDEN - {"teacher_opens"}) | {"children"}
    tests["test_common.CommonTests.test_timeout_terminates_child_and_descendant_before_propagating"] = FORBIDDEN
    return tests


def syscalls(trace):
    counts = Counter()
    pending = {}
    for line in trace.open():
        pid, _, call = line.partition(" ")
        call = call.strip()
        if call.endswith("<unfinished ...>"):
            pending[pid] = call.removesuffix("<unfinished ...>")
            continue
        if call.startswith("<... ") and " resumed>" in call:
            call = pending.pop(pid, "") + call.split(" resumed>", 1)[1]
        if not re.search(r"\)\s+=\s+(?:[0-9]|0x)", call):
            continue
        name = call.split("(", 1)[0]
        if name in {"clone", "clone3", "fork", "vfork"} and "CLONE_THREAD" not in call:
            counts["children"] += 1
        if name == "openat" and "O_CREAT" in call:
            counts["openat_creations"] += 1
        if name in {"open", "openat", "openat2"} and '.mnsd"' in call and ("O_RDONLY" in call or "O_RDWR" in call):
            counts["teacher_opens"] += 1
        if name in {"execve", "execveat"} and ("/torchrun\"" in call or '"torch.distributed.run"' in call):
            counts["torchrun"] += 1
    return counts


def measure(strace, names, destination, *, logs=HERE / "resources"):
    logs.mkdir(exist_ok=True)
    with (HERE / destination).open("w", newline="") as output:
        writer = csv.writer(output, delimiter="\t", lineterminator="\n")
        writer.writerow(("test", "verdict", "zero_required", *COUNTERS, "wall_seconds", "max_rss_MiB"))
        for test, forbidden in names.items():
            if test.startswith("test_measure_generation."):
                python, cwd = "python3", ROOT / MEASURE
            elif test.startswith("test_common."):
                python, cwd = "python3", ROOT / Path(COMMON).parent
            else:
                python, cwd = sys.executable, ROOT / ZERO
            path = logs / test
            notes = path.with_name(path.name + ".time")
            trace = path.with_name(path.name + ".strace")
            profile = path.with_name(path.name + ".profile")
            profile.write_text("")
            command = [python, "-m", "unittest", "-v", test]
            env = {**os.environ, "MINASE_PHASE5_PROFILE": str(profile),
                   "PYTHONPATH": os.pathsep.join(filter(None, (str(HERE / "profile"), os.environ.get("PYTHONPATH"))))}
            with path.with_name(path.name + ".log").open("w") as log:
                timed = subprocess.run(["/usr/bin/time", "-v", "-o", str(notes), *command], cwd=cwd,
                                       stdout=log, stderr=subprocess.STDOUT, check=False)
                traced = subprocess.run([strace, "-f", "-s", "256", "-o", str(trace), "-e",
                                        "trace=clone,clone3,fork,vfork,open,openat,openat2,execve,execveat", *command],
                                        cwd=cwd, env=env, stdout=log, stderr=subprocess.STDOUT, check=False)
            counts = syscalls(trace) + Counter(line.rstrip().split("\t", 1)[1] for line in profile.open())
            timing = notes.read_text()
            rss = int(re.search(r"Maximum resident set size \(kbytes\): (\d+)", timing)[1]) / 1024
            clock = re.search(r"Elapsed \(wall clock\) time .*: ([0-9:.]+)", timing)[1]
            wall = sum(float(unit) * 60 ** i for i, unit in enumerate(reversed(clock.split(":"))))
            violation = forbidden & counts.keys()
            status = ("test-failed" if timed.returncode or traced.returncode else
                      "missing-profile" if not counts["interpreter"] else "unexpected-resource" if violation else "pass")
            writer.writerow((test, status, ",".join(sorted(forbidden)), *(counts[name] for name in COUNTERS),
                             f"{wall:.2f}", f"{rss:.3f}"))
            print(test, status, sorted(violation), flush=True)
            output.flush()


if __name__ == "__main__":
    names = targets()
    if len(sys.argv) > 2:
        names = {test: forbidden for test, forbidden in names.items() if any(i in test for i in sys.argv[2:])}
    measure(sys.argv[1], names, "resources-recheck.tsv" if len(sys.argv) > 2 else "resources-after.tsv")
