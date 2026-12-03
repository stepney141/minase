"""Use phase 0's GNU time and syscall accounting for the pinned Python tests."""

from collections import Counter, defaultdict
import csv
import os
from pathlib import Path
import re
import runpy
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
MUTATIONS = runpy.run_path(str(HERE / "run-final-mutations.py"))
ROOT, SOURCE, PHASE0, PHASE5 = (MUTATIONS[name] for name in ("ROOT", "SOURCE", "PHASE0", "PHASE5"))
sys.path.insert(0, str(PHASE5))
from cases import CASES as GC_CASES
from measure_resources import syscalls, targets
from review_cases import CASES as EXTRA_CASES
from z_cases import CASES as Z_CASES, t

BASE = runpy.run_path(str(PHASE0.parent / "resources/measure.py"))
TRACE = Path(os.environ["STRACE"])
CHECKS = ("learning", "loop_entries", "initialization", "onnx_export", "fabric_launch", "fabric_created", "network",
          "teacher_opens", "torchrun")


def pairs():
    fixed = {case.id: case for case in MUTATIONS["all_cases"]()}
    associations = defaultdict(set)
    for case in GC_CASES:
        for final in fixed[case.id].owners:
            associations[case.id.split("-")[0], final].update(case.tests)
    for case in Z_CASES:
        final, = fixed[case.id].owners
        previous = (case.test,) if case.test else ()
        associations[case.id.split("-")[0], final].update(previous)
    extra_candidates = {
        "1": ["GC17"], "2": ["GC21", "Z2", "Z7"], "3": ["GC19"], "4": ["Z5"],
        "5a": ["GC22"], "5b": ["GC22"], "5c": ["GC23"], "6a": ["Z3"], "6b": ["Z3"], "7": ["Z8"],
        "9a": ["GC20"], "9b": ["GC16"], "9c": ["GC18"], "9d": ["Z2"], "9e": ["Z4"], "9f": ["Z9"], "9g": ["Z4"],
    }
    extra_baselines = {
        "1": t("train", "TrainTests", "resume_checks_raw_paths_sizes_and_training_validation_counts"),
        "2": t("train", "TrainTests", "summary_contains_three_final_diagnostics_and_loading_measurements"),
        "3": t("lr_schedule", "DistributedLearningRateTests", "learning_rate_contract_in_torchrun"),
        "4": t("fixture", "FixtureTests", "other_weights_are_rejected_before_output"),
        "5a": "test_measure_generation.MeasurementTests.test_complete_nonzero_exit_is_recorded_and_next_variant_runs",
        "5b": "test_measure_generation.MeasurementTests.test_incomplete_nonzero_exit_stops_without_recording_or_deleting_games",
        "5c": "test_measure_generation.MeasurementTests.test_round_start_appends_new_round_without_regenerating_previous_round",
        "6a": t("train", "TrainTests", "final_checkpoint_recreates_outputs_without_updates"),
        "6b": t("train", "TrainTests", "init_carries_momentum_and_optimizer_steps_with_new_settings"),
        "7": t("runner", "CycleTests", "two_cycles_record_provenance_checks_cost_and_immutable_networks"),
        "9a": t("external", "ExternalEvaluationTests", "every_cli_argument_is_required_and_device_is_restricted"),
        "9b": t("train", "TrainTests", "finished_nonempty_unfinished_init_and_cpu_bf16_are_rejected"),
        "9c": t("fabric", "FabricTests", "invalid_batch_conditions_fail_before_loading"),
        "9d": t("train", "TrainTests", "provenance_preserves_argument_paths_header_and_environment"),
        "9e": t("train", "TrainTests", "data_list_stores_only_paths_and_resume_does_not_read_the_list"),
        "9f": "test_common.CommonTests.test_timeout_terminates_child",
        "9g": t("train", "TrainTests", "sigkill_resume_matches_uninterrupted_training"),
    }
    for case in EXTRA_CASES:
        if case.id in fixed:
            for candidate in extra_candidates[case.item]:
                for _, final in case.owners:
                    associations[candidate, final].add(extra_baselines[case.item])
    for candidate, before, finals in (
        ("Z1", t("train", "TrainTests", "one_and_two_ranks_have_the_same_updates"), (
            t("batch_assignment", "RankAssignmentTests", "microbatch_membership_and_order_follow_rank_for_every_update"),
            t("batch_assignment", "TrainingAssignmentTests", "updates_and_resume_feed_the_assigned_data_rows"),
            t("fabric", "FabricTests", "preclip_gradients_are_independent_of_world_size"),
        )),
        ("Z1", t("fabric", "FabricSettingsTests", "ddp_keeps_bucket_order_and_broadcasts_rank_zero_buffers"), (
            t("fabric", "FabricSettingsTests", "ddp_keeps_bucket_order_and_broadcasts_rank_zero_buffers"),
        )),
        ("Z3", t("train", "TrainTests", "sigkill_resume_matches_uninterrupted_training"), (
            t("replay_buffer", "ReplayBufferTrainTests", "sigkill_resume_matches_uninterrupted_training"),
        )),
        ("GC21", t("compile", "CompileTests", "gradient_tool_writes_cpu_results_from_init_and_an_external_directory"), (
            t("compile", "GradientToolTests", "gradient_tool_writes_cpu_results_from_init_and_an_external_directory"),
        )),
        ("Z5", t("compare_validation", "ComparisonFileTests", "existing_output_is_preserved"), (
            t("compare_validation", "ComparisonOutputTests", "existing_output_is_preserved"),
        )),
        ("Z5", t("compare_validation", "ComparisonFileTests", "cpu_cli_with_two_initialized_networks_writes_means_matching_diagnostics"), (
            t("compare_validation", "ComparisonFileTests", "cpu_cli_with_two_checkpoints_writes_means_matching_diagnostics"),
        )),
        ("Z5", t("fabric", "FabricTests", "process_group_cleanup_on_success_and_exception_in_torchrun"), (
            t("fabric", "FabricTests", "process_group_cleanup_on_success_and_exception_in_torchrun"),
        )),
        ("Z5", t("fabric", "FabricTests", "train_outside_torchrun_and_missing_environment_variables_fail"), (
            t("fabric", "FabricArgumentTests", "train_outside_torchrun_and_missing_environment_variables_fail"),
        )),
        ("GC20", t("export", "ExportTests", "export_matches_init_bytes_and_reports_written_checksum"), (
            t("export", "ExportTests", "export_matches_init_bytes_and_reports_written_checksum"),
        )),
        ("GC22", "test_measure_generation.MeasurementTests.test_run_records_counts_arguments_environment_and_deletes_only_games", (
            "test_measure_generation.MeasurementTests.test_run_records_counts_arguments_environment_and_deletes_only_games",
        )),
    ):
        for test in finals:
            associations[candidate, test].add(before)
    exclusions = targets()
    associated = {test for _, test in associations}
    for test in exclusions.keys() - associated:
        associations["準備しない資源", test]
    return associations, exclusions


def manifest():
    associations, exclusions = pairs()
    selected = defaultdict(set)
    with (HERE / "resource-targets.tsv").open("w", newline="", encoding="utf-8") as file:
        writer = csv.writer(file, delimiter="\t", lineterminator="\n")
        writer.writerow(("candidate", "baseline_test", "final_test", "zero_required"))
        for (candidate, final), baselines in sorted(associations.items()):
            selected[final].add(candidate)
            for before in sorted(baselines) or ["-"]:
                writer.writerow((candidate, before, final, ",".join(sorted(exclusions.get(final, ()))) or "-"))
    return selected, exclusions


def measure_one(name, required_zero, env, scratch, logs, trace_tool):
    command, cwd = MUTATIONS["command_for"](SOURCE, name)
    nice = ["nice", "-n", "10"]
    clock = scratch / "time"
    trace = scratch / "strace"
    profile = scratch / "profile"
    profile.write_text("")
    profiled = {**env, "MINASE_PHASE5_PROFILE": str(profile),
                "PYTHONPATH": os.pathsep.join(filter(None, (str(PHASE5 / "profile"), env.get("PYTHONPATH"))))}
    timed = BASE["run"]([*nice, "/usr/bin/time", "-v", "-o", str(clock), *command], cwd, env)
    calls = BASE["CALLS"] + ",open,openat2,execve,execveat"
    traced = BASE["run"]([*nice, str(trace_tool), "-f", "-s", "256", "-e", f"trace={calls}", "-o", str(trace), *command],
                        cwd, profiled)
    (logs / f"{name}.log").write_text(timed.stdout + "\n--- strace ---\n" + traced.stdout, encoding="utf-8")
    reasons = []
    for mode, run in (("time", timed), ("strace", traced)):
        if run.returncode or not re.search(BASE["PASS_PYTHON"], run.stdout):
            reasons.append(f"{mode}: 担当の1件が通らない（終了値{run.returncode}）")
    try:
        memory, seconds = BASE["timed_metrics"](clock)
        processes, threads, creates = BASE["trace_counts"](trace)
        counts = syscalls(trace) + Counter(line.split("\t", 1)[1].strip() for line in profile.read_text().splitlines())
        counts["children"] = processes
        if not counts["interpreter"]:
            reasons.append("Pythonの資源観測を開始できない")
        unexpected = {key for key in required_zero if counts[key]}
        if unexpected:
            reasons.append("準備しない資源を観測: " + ", ".join(sorted(unexpected)))
        return (memory, seconds, processes, threads, creates,
                *(counts[key] for key in CHECKS), "失敗" if reasons else "成功", "; ".join(reasons) or "-")
    except (OSError, ValueError) as error:
        return ("NA",) * (5 + len(CHECKS)) + ("失敗", str(error))


def main():
    selected, exclusions = manifest()
    logs = HERE / "resource-logs"
    logs.mkdir(exist_ok=True)
    output = HERE / "resources-final.tsv"
    env = {**os.environ, "LC_ALL": "C"}
    good = True
    with (tempfile.TemporaryDirectory(dir=HERE, prefix="resource-tmp-") as scratch,
          output.open("w", newline="", encoding="utf-8") as file):
        env["TMPDIR"] = scratch
        writer = csv.writer(file, delimiter="\t", lineterminator="\n")
        writer.writerow(("candidate", "test", "zero_required", "max_rss_mb", "elapsed_s", "processes", "threads",
                         "file_creates", *CHECKS, "status", "reason"))
        start = subprocess.check_output(["uptime"], env=env, text=True).strip()
        for name, candidates in sorted(selected.items()):
            required = exclusions.get(name, set())
            with tempfile.TemporaryDirectory(dir=scratch) as inner:
                row = measure_one(name, required, env, Path(inner), logs, TRACE)
            writer.writerow((",".join(sorted(candidates)), name, ",".join(sorted(required)) or "-", *row))
            print(name, row[-2], row[-1], flush=True)
            file.flush()
            good &= row[-2] == "成功"
        end = subprocess.check_output(["uptime"], env=env, text=True).strip()
        output.with_suffix(".uptime").write_text(f"start\t{start}\nend\t{end}\n", encoding="utf-8")
    return int(not good)


if __name__ == "__main__":
    raise SystemExit(main())
