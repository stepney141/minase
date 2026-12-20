from contextlib import redirect_stderr
import csv
import io
import json
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from phase3 import (
    ProbeConfig, control_rows, main, probe_arguments, run_probes, summarize, target_rows,
)

MOVE = "58,45,144,0"


def identity(ply):
    return {"ply": ply, "move": MOVE}


def trial(ply, *, result="unresolved", reason="visit_limit", round=1, prior=0):
    return {
        **identity(ply), "result": result, "reason": reason, "round": round,
        "prior_certificate": prior, "vertices": 44, "visits": {"total": 90},
        "resources": {"counted_peak_bytes": 800, "vm_hwm_kib": 900},
        "visit_limit": 100, "vertex_limit": 55,
    }


def target(ply, group="graph_size"):
    return {
        **identity(ply), "class": group, "vertices": 44,
        "prior_certificate": 9, "visit_limit": 100, "vertex_limit": 55,
    }


def checkpoint(visits=60, counted=100, peak=900):
    return {"visits": {"total": visits}, "counted_bytes": counted, "counted_peak_bytes": peak}


def series(*rows):
    return {(row["ply"], row["move"]): row for row in rows}


def config(candidate="reply-order", kind="targets", out=Path("/output"), **settings):
    return ProbeConfig(
        candidate=candidate, kind=kind, out=out, tool=Path("/tool"), checker=Path("/checker"),
        cert_dir=Path("/certs"), cpu=15,
        **{"visits": 600, "vertices": 200, "final_certificate": 51, **settings},
    )


def cli(*args):
    with patch("sys.argv", ["phase3.py", *map(str, args)]):
        main()


def jsonl(path, *rows):
    path.write_text("\n".join(map(json.dumps, rows)) + "\n", encoding="utf-8")


class Phase3Test(unittest.TestCase):
    def test_targets_keep_the_last_unresolved_attempt_and_classify_its_stop(self):
        rounds = [
            [trial(9), trial(1, reason="vertex_limit"), trial(3, reason="memory_budget"),
             trial(5, reason="edge_limit"), trial(7, reason="missing_reply")],
            [trial(1, reason="visit_limit", round=2, prior=15),
             trial(9, result="verified", reason="closed", round=2)],
        ]
        rows = target_rows(rounds)
        self.assertEqual([(r["ply"], r["class"], r["reason"]) for r in rows], [
            (1, "visits_only", "visit_limit"), (3, "graph_size", "memory_budget"),
            (5, "graph_size", "edge_limit"), (7, "other", "missing_reply"),
        ])
        self.assertEqual(rows[0], {
            **identity(1), "class": "visits_only", "reason": "visit_limit", "round": 2,
            "vertices": 44, "visits": 90, "prior_certificate": 15,
            "counted_peak_bytes": 800, "visit_limit": 100, "vertex_limit": 55,
        })
        self.assertEqual(target_rows([[trial(11, reason="vertex_limit")]])[0]["class"], "graph_size")

    def test_controls_use_the_verified_attempt_in_sample_order(self):
        attempts = [[trial(1), trial(2, result="verified", prior=5)], [
            {**trial(1, result="verified", round=2, prior=17), "visit_limit": 600, "vertex_limit": 90},
            trial(2, round=2),
        ]]
        rows, excluded = control_rows(attempts, [identity(2), identity(1)])
        self.assertEqual(excluded, [])
        self.assertEqual([
            (r["ply"], r["round"], r["prior_certificate"], r["visit_limit"], r["vertex_limit"])
            for r in rows
        ], [(2, 1, 5, 100, 55), (1, 2, 17, 600, 90)])

    def test_unverified_controls_are_reported_and_not_counted_as_missing_probes(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            round1, round2 = root / "r1.jsonl", root / "r2.jsonl"
            sample, controls = root / "sample.csv", root / "controls.csv"
            targets, summary = root / "targets.csv", root / "summary.json"
            jsonl(round1, trial(1), trial(3, result="verified"))
            jsonl(round2, trial(1, reason="vertex_limit", round=2))
            sample.write_text(f'ply,move\n1,"{MOVE}"\n3,"{MOVE}"\n5,"{MOVE}"\n', encoding="utf-8")
            targets.write_text(f'ply,move,class\n1,"{MOVE}",graph_size\n', encoding="utf-8")
            stderr = io.StringIO()
            with redirect_stderr(stderr):
                cli("controls", "--rounds", round1, round2, "--sample", sample, "--out", controls)
            with controls.open(newline="") as stream:
                self.assertEqual([r["ply"] for r in csv.DictReader(stream)], ["3"])
            excluded = root / "controls.csv.excluded.csv"
            with excluded.open(newline="") as stream:
                self.assertEqual(list(csv.DictReader(stream)), [
                    {"ply": "1", "move": MOVE, "last_reason": "vertex_limit"},
                    {"ply": "5", "move": MOVE, "last_reason": "not_attempted"},
                ])
            self.assertIn(f"1 {MOVE}: vertex_limit", stderr.getvalue())
            self.assertIn(f"5 {MOVE}: not_attempted", stderr.getvalue())

            cli("summarize", "--out-dir", root, "--targets", targets, "--controls", controls,
                "--controls-excluded", excluded, "--out", summary)
            data = json.loads(summary.read_text())
            self.assertEqual((data["controls"], data["controls_excluded"]), (1, 2))
            self.assertEqual(data["candidates"]["reply-order"]["missing_controls"], 1)

    def test_probe_selects_snapshot_budget_and_one_candidate(self):
        for name, kind, upto, budget, extra in [
            ("reply-order", "targets", "9", ["600", "200"], ["--pn-reply-order", "closing"]),
            ("line-reach", "targets", "51", ["600", "200"], ["--witness-rule", "line-reach"]),
            ("line-reach", "controls", "51", ["100", "55"],
             ["--witness-rule", "line-reach", "--exclude-dependents"]),
            ("line-reach-baseline", "controls", "51", ["100", "55"],
             ["--witness-rule", "ply", "--exclude-dependents"]),
            ("baseline", "targets", "9", ["600", "200"], ["--checkpoint-vertices", "44"]),
            ("packed", "targets", "9", ["600", "200"],
             ["--keys", "packed", "--checkpoint-vertices", "44"]),
            ("segmented", "targets", "9", ["600", "200"],
             ["--arrays", "segmented", "--checkpoint-vertices", "44"]),
            ("regenerate", "targets", "9", ["600", "200"],
             ["--untried-replies", "regenerate", "--checkpoint-vertices", "44"]),
            ("packed", "controls", "9", ["100", "55"], ["--keys", "packed"]),
        ]:
            with self.subTest(name=name, kind=kind):
                command = probe_arguments(config(name, kind), target(3))
                self.assertEqual(command[command.index("--upto") + 1], upto)
                self.assertEqual(command[-2:], budget)
                options = command[command.index("14336") + 1:-2]
                self.assertEqual(options, extra)
        with self.assertRaisesRegex(ValueError, "final-certificate"):
            config("line-reach", final_certificate=None)
        with self.assertRaisesRegex(ValueError, "visits.*vertices"):
            config(visits=None, vertices=None)

    def test_checkpoint_override_changes_only_baseline_and_memory_targets(self):
        for candidate in ("baseline", "segmented", "packed", "regenerate"):
            with self.subTest(candidate=candidate):
                args = probe_arguments(config(candidate, checkpoint_vertices=14), target(3))
                self.assertEqual(args[args.index("--checkpoint-vertices") + 1], "14")
        for candidate, kind in (("packed", "controls"), ("reply-order", "targets")):
            with self.subTest(candidate=candidate, kind=kind):
                args = probe_arguments(config(candidate, kind, checkpoint_vertices=14), target(3))
                self.assertNotIn("--checkpoint-vertices", args)
        with self.assertRaisesRegex(ValueError, "checkpoint-vertices"):
            config("baseline", checkpoint_vertices=0)

    def test_run_checkpoint_override_does_not_need_a_vertex_count_in_the_list(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            targets = root / "targets.csv"
            targets.write_text(f'ply,move,prior_certificate,visit_limit,vertex_limit\n'
                               f'1,"{MOVE}",9,100,55\n', encoding="utf-8")
            calls = []

            def launch(command, **_):
                calls.append(command)
                Path(command[command.index("-o") + 1]).write_text(
                    "Elapsed (wall clock) time (h:mm:ss or m:ss): 0:01.25\n"
                    "Maximum resident set size (kbytes): 1024\n", encoding="utf-8",
                )
                return subprocess.CompletedProcess(command, 0, json.dumps(trial(1)), "")

            with patch("phase3.subprocess.run", side_effect=launch):
                cli("run", "--candidate", "packed", "--kind", "targets", "--list", targets,
                    "--cert-dir", root, "--tool", root / "tool", "--checker", root / "checker",
                    "--out", root / "probes", "--cpu", 15, "--visits", 600, "--vertices", 200,
                    "--checkpoint-vertices", 14)
            [command] = calls
            self.assertEqual(command[command.index("--checkpoint-vertices") + 1], "14")
            self.assertEqual(command[-2:], ["600", "200"])

    def test_import_baseline_keeps_only_listed_rows_and_refuses_to_replace_them(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            source, targets = root / "r3.jsonl", root / "targets.csv"
            first = {**trial(1, round=3, prior=9), "checkpoint": checkpoint(),
                     "generation_seconds": 1.25, "verification_seconds": 0.25}
            second = {**trial(3, round=3, prior=11), "checkpoint": None,
                      "generation_seconds": 2.5, "verification_seconds": 0.0}
            jsonl(source, second, trial(5, round=3), first)
            targets.write_text(f'ply,move,class,prior_certificate\n1,"{MOVE}",graph_size,9\n'
                               f'3,"{MOVE}",graph_size,11\n', encoding="utf-8")
            output = root / "probes"
            args = ("import-baseline", "--round", source, "--targets", targets, "--out-dir", output)
            cli(*args)
            baseline = output / "baseline.targets.jsonl"
            self.assertEqual(list(map(json.loads, baseline.read_text().splitlines())), [first, second])

            controls = root / "controls.csv"
            controls.write_text("ply,move\n")
            cli("summarize", "--out-dir", output, "--targets", targets, "--controls", controls,
                "--out", output / "summary.json")
            with (output / "branches.csv").open(newline="") as stream:
                self.assertEqual([row["baseline_elapsed_seconds"] for row in csv.DictReader(stream)],
                                 ["1.5", "2.5"])

            jsonl(source, second, {**first, "checkpoint": None})
            with redirect_stderr(io.StringIO()) as stderr, self.assertRaises(SystemExit):
                cli(*args)
            self.assertIn("File exists", stderr.getvalue())
            self.assertEqual(list(map(json.loads, baseline.read_text().splitlines())), [first, second])

    def test_import_baseline_rejects_absent_or_different_snapshot_without_partial_output(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            source, targets = root / "r3.jsonl", root / "targets.csv"
            jsonl(source, trial(1, round=3, prior=9), trial(3, round=3, prior=11))
            output = root / "probes"
            for ply, prior, message in ((5, 11, "no baseline"), (3, 8, "prior_certificate")):
                with self.subTest(ply=ply), redirect_stderr(io.StringIO()) as stderr:
                    targets.write_text(f'ply,move,prior_certificate\n1,"{MOVE}",9\n'
                                       f'{ply},"{MOVE}",{prior}\n', encoding="utf-8")
                    with self.assertRaises(SystemExit):
                        cli("import-baseline", "--round", source, "--targets", targets,
                            "--out-dir", output)
                    self.assertIn(message, stderr.getvalue())
                    self.assertFalse((output / "baseline.targets.jsonl").exists())

    def test_run_resumes_after_a_completed_unresolved_branch(self):
        with TemporaryDirectory() as tmp:
            cfg = config(out=Path(tmp))
            calls = []

            def launch(command):
                ply = int(command[command.index("--ply") + 1])
                calls.append(ply)
                Path(command[command.index("-o") + 1]).write_text(
                    "\tElapsed (wall clock) time (h:mm:ss or m:ss): 1:02.25\n"
                    "\tMaximum resident set size (kbytes): 1024\n", encoding="utf-8",
                )
                row = {**trial(ply, prior=9), "visit_limit": 600, "vertex_limit": 200}
                return subprocess.CompletedProcess(command, 0, json.dumps(row), "")

            run_probes(cfg, [target(1)], launch=launch)
            run_probes(cfg, [target(1), target(3)], launch=launch)
            self.assertEqual(calls, [1, 3])
            rows = [json.loads(line) for line in (cfg.out / "reply-order.targets.jsonl").read_text().splitlines()]
            self.assertEqual([(r["ply"], r["result"], r["elapsed_seconds"]) for r in rows], [
                (1, "unresolved", 62.25), (3, "unresolved", 62.25),
            ])
            log = (cfg.out / "reply-order.targets.commands.jsonl").read_text().splitlines()
            self.assertEqual([(r["returncode"], r["elapsed_seconds"], r["max_rss_kib"])
                              for r in map(json.loads, log)], [(0, 62.25, 1024), (0, 62.25, 1024)])

    def test_probe_failure_is_logged_without_recording_a_result_or_running_the_next(self):
        with TemporaryDirectory() as tmp:
            cfg = config(out=Path(tmp))
            calls = []

            def launch(command):
                calls.append(int(command[command.index("--ply") + 1]))
                return subprocess.CompletedProcess(command, 1, "", "checker rejected the certificate")

            with self.assertRaisesRegex(ValueError, "checker rejected the certificate"):
                run_probes(cfg, [target(1), target(3)], launch=launch)
            self.assertEqual(calls, [1])
            self.assertEqual((cfg.out / "reply-order.targets.jsonl").read_text(), "")
            event = json.loads((cfg.out / "reply-order.targets.commands.jsonl").read_text())
            self.assertEqual((event["ply"], event["returncode"], event["stderr"]),
                             (1, 1, "checker rejected the certificate"))

    def test_reply_order_adopts_only_with_a_new_proof_and_no_lost_controls(self):
        target1, sample = target(1), identity(3)
        for candidate, control, expected, reason in [
            ("verified", "verified", "採用", None),
            ("verified", "unresolved", "不採用", "controls_lost"),
            ("unresolved", "verified", "不採用", "no_new_verified"),
        ]:
            with self.subTest(candidate=candidate, control=control):
                logs = {"reply-order": {
                    "targets": series(trial(1, result=candidate)),
                    "controls": series(trial(3, result=control)),
                }}
                report = summarize([target1], [sample], logs)["candidates"]["reply-order"]
                self.assertEqual((report["decision"], report["decision_reason"]), (expected, reason))
                self.assertEqual(report["lost_verified"]["branches"], [sample] if control == "unresolved" else [])

    def test_line_reach_compares_to_its_own_target_and_control_baseline(self):
        logs = {
            "line-reach": {
                "targets": series(trial(1, result="verified"), trial(3, result="verified")),
                "controls": series(trial(5), trial(7, result="verified")),
            },
            "line-reach-baseline": {
                "targets": series(trial(1), trial(3, result="verified")),
                "controls": series(trial(5), trial(7, result="verified")),
            },
        }
        report = summarize([target(1), target(3)], [identity(5), identity(7)], logs)["candidates"]["line-reach"]
        self.assertEqual(report["decision"], "採用")
        self.assertEqual(report["new_verified"], {"count": 1, "branches": [identity(1)]})
        self.assertEqual(report["lost_verified"], {"count": 0, "branches": []})
        logs["line-reach"]["controls"] = series(trial(5), trial(7))
        report = summarize([target(1), target(3)], [identity(5), identity(7)], logs)["candidates"]["line-reach"]
        self.assertEqual(report["decision"], "不採用")
        self.assertEqual(report["lost_verified"], {"count": 1, "branches": [identity(7)]})

    def test_missing_candidate_or_comparison_rows_hold_search_decisions(self):
        logs = {"line-reach": {"targets": series(trial(1, result="verified"))}}
        report = summarize([target(1)], [identity(3)], logs)["candidates"]["line-reach"]
        self.assertEqual((report["decision"], report["missing_targets"], report["missing_controls"]),
                         ("保留", 1, 1))

    def test_zero_targets_cannot_be_adopted(self):
        report = summarize([], [], {})["candidates"]
        for name in ("reply-order", "line-reach", "segmented", "packed", "regenerate"):
            with self.subTest(name=name):
                self.assertEqual((report[name]["decision"], report[name]["decision_reason"]),
                                 ("不採用", "no_new_verified"))

    def test_memory_requires_matching_checkpoint_visits_and_strictly_less_counted_memory(self):
        baseline = {**trial(1), "checkpoint": checkpoint(60, 100, 150)}
        for cp, result, decision, reason in [
            (checkpoint(60, 99, 700), "verified", "採用", None),
            (checkpoint(61, 99), "verified", "不採用", "visit_mismatch"),
            (checkpoint(60, 100, 101), "verified", "不採用", "counted_bytes_not_reduced"),
            (None, "verified", "不採用", "checkpoint_not_reached"),
            (checkpoint(60, 99), "unresolved", "不採用", "no_new_verified"),
        ]:
            with self.subTest(cp=cp, result=result):
                logs = {
                    "baseline": {"targets": series(baseline)},
                    "packed": {"targets": series({**trial(1, result=result), "checkpoint": cp})},
                }
                report = summarize([target(1)], [], logs)["candidates"]["packed"]
                self.assertEqual((report["decision"], report["decision_reason"]), (decision, reason))
                if reason in ("visit_mismatch", "counted_bytes_not_reduced", "checkpoint_not_reached"):
                    self.assertEqual(report[reason], [identity(1)])

    def test_missing_memory_baseline_holds_even_if_candidate_verifies(self):
        logs = {"regenerate": {"targets": series({**trial(1, result="verified"), "checkpoint": checkpoint()})}}
        report = summarize([target(1)], [], logs)["candidates"]["regenerate"]
        self.assertEqual((report["decision"], report["missing_targets"]), ("保留", 1))

    def test_visits_only_progress_is_counted_separately_from_graph_size(self):
        runs = {"reply-order": {"targets": series(trial(1), trial(3, result="verified"))}}
        report = summarize([target(1), target(3, "visits_only"), target(5, "other")], [], runs)
        self.assertEqual(report["targets"]["visits_only"], {"count": 1, "plies": [3]})
        self.assertEqual(report["candidates"]["reply-order"]["decision"], "不採用")
        self.assertEqual(report["visits_only_comparison"]["reply-order"]["decision"], "採用")
