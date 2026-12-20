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


def timed_success(command, stdout, *, code=0, stderr=""):
    Path(command[command.index("-o") + 1]).write_text(
        "Elapsed (wall clock) time (h:mm:ss or m:ss): 0:01.25\n"
        "Maximum resident set size (kbytes): 1024\n", encoding="utf-8",
    )
    return subprocess.CompletedProcess(command, code, stdout, stderr)


def collation_cli(root):
    return [
        "--dump-dir", root / "dump", "--collator", root / "collator",
        "--public", root / "public.cert", "--public-sha256", "a" * 64,
        "--puzzle", root / "puzzle.usi",
    ]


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

    def test_combined_runs_all_three_memory_changes_at_the_requested_checkpoint(self):
        args = probe_arguments(config("combined", checkpoint_vertices=14), target(3))
        self.assertEqual(args[args.index("14336") + 1:-2], [
            "--arrays", "segmented", "--keys", "packed", "--untried-replies", "regenerate",
            "--checkpoint-vertices", "14",
        ])

    def test_stage_one_uses_the_same_options_as_the_full_candidate(self):
        for candidate in ("segmented", "packed", "regenerate"):
            with self.subTest(candidate=candidate):
                full = probe_arguments(config(candidate, checkpoint_vertices=14), target(3))
                short = probe_arguments(config(candidate + "-stage1", checkpoint_vertices=14), target(3))
                self.assertEqual(short, full)

    def test_stage_one_and_full_runs_do_not_share_a_resume_log(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            listing, out = root / "targets.csv", root / "probes"
            listing.write_text(f'ply,move,prior_certificate,visit_limit,vertex_limit\n'
                               f'1,"{MOVE}",9,100,55\n', encoding="utf-8")
            args = ("run", "--kind", "targets", "--list", listing, "--cert-dir", root,
                    "--tool", root / "tool", "--checker", root / "checker",
                    "--out", out, "--cpu", 15, "--visits", 600, "--checkpoint-vertices", 14)
            budgets = []

            def launch(command, **_):
                budget = int(command[-1])
                budgets.append(budget)
                return timed_success(command, json.dumps({**trial(1), "vertex_limit": budget}))

            with patch("phase3.subprocess.run", side_effect=launch):
                cli(*args, "--candidate", "packed-stage1", "--vertices", 15)
                cli(*args, "--candidate", "packed", "--vertices", 100)
            self.assertEqual(budgets, [15, 100])
            self.assertEqual([
                json.loads((out / filename).read_text())["vertex_limit"]
                for filename in ("packed-stage1.targets.jsonl", "packed.targets.jsonl")
            ], [15, 100])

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

    def test_dump_and_collation_run_separately_and_resume_does_not_rerun_completed_branches(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            listing, out = root / "targets.csv", root / "probes"
            listing.write_text(f'ply,move,prior_certificate,visit_limit,vertex_limit\n'
                               f'1,"{MOVE}",9,100,55\n3,"{MOVE}",9,100,55\n', encoding="utf-8")
            args = ("run", "--candidate", "combined", "--kind", "targets", "--list", listing,
                    "--cert-dir", root, "--tool", root / "tool", "--checker", root / "checker",
                    "--out", out, "--cpu", 15, "--visits", 600, "--vertices", 200,
                    "--checkpoint-vertices", 14, *collation_cli(root))
            calls = []

            def launch(command, **_):
                ply = int(command[command.index("--ply") + 1])
                dump = Path(command[command.index("--dump") + 1])
                calls.append((ply, command))
                if str(root / "tool") in command:
                    dump.write_bytes(b"graph")
                    return timed_success(command, json.dumps(trial(
                        ply, result="verified" if ply == 3 else "unresolved",
                    )))
                self.assertEqual(dump.read_bytes(), b"graph")
                self.assertTrue((out / "combined.targets.jsonl").read_text())
                return timed_success(command, json.dumps({"branch": identity(ply)}))

            with patch("phase3.subprocess.run", side_effect=launch):
                cli(*args)
                cli(*args)
            self.assertEqual([ply for ply, _ in calls], [1, 1, 3])
            probe, collator = calls[0][1], calls[1][1]
            self.assertTrue(any(arg.startswith("InaccessiblePaths=") for arg in probe))
            self.assertFalse(any(arg.startswith("InaccessiblePaths=") for arg in collator))
            self.assertNotIn("--public", probe)
            self.assertIn("MemoryMax=16G", collator)
            self.assertEqual(collator[collator.index(str(root / "collator")) + 1:], [
                "--puzzle", str(root / "puzzle.usi"), "--public", str(root / "public.cert"),
                "--public-sha256", "a" * 64, "--dump", str(root / "dump/1-58_45_144_0.dump"),
                "--ply", "1", "--move", MOVE,
            ])
            self.assertEqual(list((root / "dump").iterdir()), [])
            report = out / "combined.collation/1-58_45_144_0.json"
            self.assertEqual(json.loads(report.read_text()), {"branch": identity(1)})
            log = list(map(json.loads, (out / "combined.targets.commands.jsonl").read_text().splitlines()))
            self.assertEqual([event["dump_bytes"] for event in log], [5, 5])
            event = json.loads((out / "combined.collation.commands.jsonl").read_text())
            self.assertEqual((event["returncode"], event["elapsed_seconds"], event["max_rss_kib"]),
                             (0, 1.25, 1024))

            report.unlink()
            with redirect_stderr(io.StringIO()) as stderr, self.assertRaises(SystemExit):
                cli(*args)
            self.assertIn("missing collation", stderr.getvalue())

    def test_collator_failure_keeps_its_output_and_stops_before_the_next_probe(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            targets, out = root / "targets.csv", root / "probes"
            targets.write_text(f'ply,move,prior_certificate,visit_limit,vertex_limit\n'
                               f'1,"{MOVE}",9,100,55\n3,"{MOVE}",9,100,55\n', encoding="utf-8")
            args = ("run", "--candidate", "reply-order", "--kind", "targets", "--list", targets,
                    "--cert-dir", root, "--tool", root / "tool", "--checker", root / "checker",
                    "--out", out, "--cpu", 15, "--visits", 600, "--vertices", 200,
                    *collation_cli(root))
            calls = []

            def launch(command, **_):
                ply = int(command[command.index("--ply") + 1])
                calls.append(ply)
                if str(root / "tool") in command:
                    Path(command[command.index("--dump") + 1]).write_bytes(b"graph")
                    return timed_success(command, json.dumps(trial(ply)))
                return timed_success(command, "diagnostic output", code=2, stderr="collator failed")

            with patch("phase3.subprocess.run", side_effect=launch):
                for _ in range(2):
                    with redirect_stderr(io.StringIO()) as stderr, self.assertRaises(SystemExit):
                        cli(*args)
                    self.assertIn("collation", stderr.getvalue())
            self.assertEqual(calls, [1, 1])
            report = out / "reply-order.collation/1-58_45_144_0.json"
            self.assertEqual(report.read_text(), "diagnostic output")
            event = json.loads((out / "reply-order.collation.commands.jsonl").read_text())
            self.assertEqual((event["returncode"], event["stderr"]), (2, "collator failed"))
            self.assertEqual(list((root / "dump").iterdir()), [])

    def test_collation_options_are_all_required_and_only_for_targets(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            args = ("run", "--candidate", "reply-order", "--list", root / "unused.csv",
                    "--cert-dir", root, "--tool", root / "tool", "--checker", root / "checker",
                    "--out", root / "out", "--cpu", 15, "--visits", 600, "--vertices", 200)
            for kind, flags, message in [
                ("targets", ["--dump-dir", root / "dump"], "must be specified together"),
                ("controls", collation_cli(root), "only for targets"),
            ]:
                with self.subTest(kind=kind), redirect_stderr(io.StringIO()) as stderr:
                    with self.assertRaises(SystemExit):
                        cli(*args, "--kind", kind, *flags)
                    self.assertIn(message, stderr.getvalue())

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

    def test_memory_stage_two_uses_single_results_before_inference_and_marks_missing_work(self):
        targets = [target(ply) for ply in (1, 3, 5, 7, 9, 11, 13, 15)]
        better = checkpoint(counted=80)
        single = series(
            {**trial(1, result="verified"), "checkpoint": better},
            {**trial(3, reason="visit_limit"), "checkpoint": better},
            {**trial(5, reason="memory_budget"), "checkpoint": better},
        )
        stage1 = series(
            *({**trial(ply, reason="vertex_limit"), "checkpoint": better} for ply in (7, 9, 11))
        )
        baseline = series(*({**trial(row["ply"]), "checkpoint": checkpoint()} for row in targets))
        joined = series(
            trial(1), trial(3, result="verified"), trial(5, result="verified"),
            {**trial(7, reason="edge_limit"), "vertices": 70},
            trial(9, result="verified"), trial(13), trial(15, result="verified"),
        )
        logs = {"packed": {"targets": single}, "packed-stage1": {"targets": stage1},
                "baseline": {"targets": baseline}, "combined": {"targets": joined}}
        data = summarize(targets, [], logs)
        report = data["candidates"]["packed"]
        self.assertEqual(report["decision"], "保留")
        self.assertEqual(report["new_verified"], {"count": 1, "branches": [identity(1)]})
        self.assertEqual(report["stage2"], {
            "single": 3, "inferred_from_combined": 2,
            "needs_single": {"count": 2, "branches": [identity(9), identity(15)]},
            "missing_runs": {"count": 1, "branches": [identity(11)]},
        })
        self.assertEqual(data["combined"], {
            "verified": 4, "stop_reasons": {"visit_limit": 2, "edge_limit": 1},
            "min_vertices": 44, "max_vertices": 70,
        })

    def test_short_memory_candidate_can_be_rejected_without_a_long_single_run(self):
        logs = {
            "baseline": {"targets": series({**trial(1), "checkpoint": checkpoint()})},
            "packed-stage1": {"targets": series(
                {**trial(1, reason="vertex_limit"), "checkpoint": checkpoint(counted=80)}
            )},
            "combined": {"targets": series(trial(1))},
        }
        report = summarize([target(1)], [], logs)["candidates"]["packed"]
        self.assertEqual((report["decision"], report["decision_reason"]), ("不採用", "no_new_verified"))
        self.assertEqual(report["stage2"]["inferred_from_combined"], 1)

    def test_stage_one_checkpoint_takes_precedence_without_changing_stage_two(self):
        logs = {
            "baseline": {"targets": series({**trial(1), "checkpoint": checkpoint()})},
            "packed": {"targets": series({**trial(1, result="verified"), "checkpoint": checkpoint(counted=80)})},
            "packed-stage1": {"targets": series(
                {**trial(1, reason="vertex_limit"), "checkpoint": checkpoint(visits=61, counted=80)}
            )},
        }
        report = summarize([target(1)], [], logs)["candidates"]["packed"]
        self.assertEqual((report["decision"], report["decision_reason"]), ("不採用", "visit_mismatch"))
        self.assertEqual(report["new_verified"]["count"], 1)
        self.assertEqual(report["stage2"]["single"], 1)

    def test_verified_combined_probe_requires_a_full_single_run_after_stage_one(self):
        logs = {
            "baseline": {"targets": series({**trial(1), "checkpoint": checkpoint()})},
            "packed-stage1": {"targets": series(
                {**trial(1, reason="vertex_limit"), "checkpoint": checkpoint(counted=80)}
            )},
            "combined": {"targets": series(trial(1, result="verified"))},
        }
        report = summarize([target(1)], [], logs)["candidates"]["packed"]
        self.assertEqual((report["decision"], report["decision_reason"]), ("保留", "needs_single"))
        self.assertEqual(report["stage2"]["needs_single"], {"count": 1, "branches": [identity(1)]})
        self.assertEqual(report["new_verified"]["count"], 0)

    def test_completed_full_probe_stopped_at_vertex_limit_is_not_a_pending_single_run(self):
        logs = {
            "baseline": {"targets": series({**trial(1), "checkpoint": checkpoint()})},
            "packed": {"targets": series({**trial(1, reason="vertex_limit"), "checkpoint": checkpoint(counted=80)})},
            "combined": {"targets": series(trial(1, result="verified"))},
        }
        report = summarize([target(1)], [], logs)["candidates"]["packed"]
        self.assertEqual((report["decision"], report["decision_reason"]), ("不採用", "no_new_verified"))
        self.assertEqual(report["stage2"]["single"], 1)

    def test_collation_csv_flattens_nested_values_and_leaves_absent_fields_empty(self):
        with TemporaryDirectory() as tmp:
            out = Path(tmp)
            targets, controls = out / "targets.csv", out / "controls.csv"
            targets.write_text("ply,move,class\n", encoding="utf-8")
            controls.write_text("ply,move\n", encoding="utf-8")
            collation = out / "combined.collation"
            collation.mkdir()
            (collation / "1-58_45_144_0.json").write_text(json.dumps({
                "branch": identity(1), "comparison_established": False,
                "reason": {"code": "insufficient_public_horizon"},
                "public": {"vertices": 97, "replies": 53, "horizon_after_departure": 15,
                           "required_horizon_after_departure": 17, "checksum_matched": True,
                           "legal_replies": True, "all_attacks_covered": False},
                "opened_replies": {"comparable": 8, "opened": 4, "fraction": 0.5,
                                   "first_unopened": {"public_ply": 5, "generated_ply": 3}},
                "vertices": {"generated": 50, "outside_public_set": 12, "behind_losing_replies": 7},
                "exits": {"both": 3, "generated_only": 2, "public_only": 1},
                "earliest_arrival": {"same": 25, "earlier": 5, "later": 8},
                "closed_set": {"public_policy": False, "any_policy": True},
                "observations": ["resource_limit", "public_reply_not_opened"],
            }))
            (collation / "3-58_45_144_0.json").write_text(json.dumps({
                "branch": identity(3), "comparison_established": False,
                "reason": {"code": "unavailable"}, "opened_replies": {"first_unopened": None},
            }))
            cli("summarize", "--out-dir", out, "--targets", targets, "--controls", controls,
                "--out", out / "summary.json")
            with (out / "collation.csv").open(newline="") as stream:
                first, second = csv.DictReader(stream)
            self.assertEqual(first, {
                "ply": "1", "move": MOVE, "comparison_established": "False",
                "reason_code": "insufficient_public_horizon", "public_vertices": "97",
                "public_replies": "53", "public_horizon": "15", "required_horizon": "17",
                "checksum_matched": "True", "legal_replies": "True", "all_attacks_covered": "False",
                "opened_comparable": "8", "opened": "4", "opened_fraction": "0.5",
                "first_unopened_ply": "5", "generated": "50", "outside_public_set": "12",
                "behind_losing_replies": "7", "exits_both": "3", "exits_generated_only": "2",
                "exits_public_only": "1", "arrival_same": "25", "arrival_earlier": "5",
                "arrival_later": "8", "closed_public_policy": "False", "closed_any_policy": "True",
                "observations": '["resource_limit", "public_reply_not_opened"]',
            })
            self.assertEqual({key: val for key, val in second.items() if val}, {
                "ply": "3", "move": MOVE, "comparison_established": "False", "reason_code": "unavailable",
            })

    def test_visits_only_progress_is_counted_separately_from_graph_size(self):
        runs = {"reply-order": {"targets": series(trial(1), trial(3, result="verified"))}}
        report = summarize([target(1), target(3, "visits_only"), target(5, "other")], [], runs)
        self.assertEqual(report["targets"]["visits_only"], {"count": 1, "plies": [3]})
        self.assertEqual(report["candidates"]["reply-order"]["decision"], "不採用")
        self.assertEqual(report["visits_only_comparison"]["reply-order"]["decision"], "採用")
