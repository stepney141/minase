#!/usr/bin/env python3
"""無人改善ループ（フェーズ3：速度の積んでまとめて採否、整理の積んでレビュー、CPU固定）を検証する。

根拠:
- docs/plans/unattended-improvement-loop.md（「改善の種別」「速度の種別の進め方」「整理の種別の進め方」「実装フェーズ」フェーズ3、「検証」）
"""

from __future__ import annotations

import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))

import kinds
import ledger
import loop
import runner
from test_loop_phase1 import SAMPLE_PARAMS_RS, SAMPLE_SEARCH_RS, _git


def _commit_file(repo: Path, parent: str, rel_path: str, content: str, subject: str) -> str:
    with tempfile.TemporaryDirectory() as wt_tmp:
        wt = Path(wt_tmp) / "wt"
        _git(repo, "worktree", "add", "--detach", str(wt), parent)
        try:
            target = wt / rel_path
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_text(content, encoding="utf-8")
            _git(wt, "add", rel_path)
            _git(wt, "commit", "-m", subject)
            return _git(wt, "rev-parse", "HEAD")
        finally:
            _git(repo, "worktree", "remove", "--force", str(wt))


def _bench_json(
    *,
    baseline: str = "0" * 40,
    parent: str = "0" * 40,
    mismatches: list[dict] | None = None,
    parent_width: float = 0.004,
    inc_vs_parent: float = 0.015,
    vs_baseline_nps: float = 1.015,
) -> str:
    return (
        json.dumps(
            {
                "reference_commit": baseline,
                "baseline_commit": baseline,
                "parent_commit": parent,
                "depth": 5,
                "threads": 1,
                "repetitions": 3,
                "rounds": 5,
                "mismatches": mismatches or [],
                "positions": [{"name": "start", "depth": 5, "nodes": 100, "best": "7g7f", "score": 10}],
                "rounds_by_label": {},
                "speed": {
                    "baseline": {"depth": 5, "nodes": 100, "elapsed": 0.1, "nps": 1000, "nps_width": 0.004},
                    "reference": {"depth": 5, "nodes": 100, "elapsed": 0.1, "nps": 1000, "nps_width": 0.004},
                    "parent": {"depth": 5, "nodes": 100, "elapsed": 0.1, "nps": 1000, "nps_width": parent_width},
                    "candidate": {
                        "depth": 5,
                        "nodes": 100,
                        "elapsed": 0.1,
                        "nps": 1000 * (1.0 + inc_vs_parent),
                        "nps_width": 0.004,
                    },
                },
                "candidate_vs_baseline": {"nps": vs_baseline_nps, "nodes": 1.0, "elapsed": 1.0 / vs_baseline_nps},
                "candidate_vs_reference": {"nps": vs_baseline_nps, "nodes": 1.0, "elapsed": 1.0 / vs_baseline_nps},
                "candidate_vs_parent": {
                    "nps": 1.0 + inc_vs_parent,
                    "nodes": 1.0,
                    "elapsed": 1.0 / (1.0 + inc_vs_parent),
                },
                "parent_nps_width": parent_width,
                "candidate_nps_increment_vs_parent": inc_vs_parent,
                "increment_exceeds_parent_width": inc_vs_parent > parent_width,
            },
            indent=2,
        )
        + "\n"
    )


class Phase3KindsAndBenchDecisionUnitTests(unittest.TestCase):
    def test_load_all_workstation_kinds_in_order_strength_speed_cleanup(self):
        kinds_dir = Path(__file__).resolve().parent / "kinds"
        loaded = kinds.load_kinds_dir(kinds_dir)
        by_name = {k.name: k for k in loaded}
        self.assertIn("strength", by_name)
        self.assertIn("speed", by_name)
        self.assertIn("cleanup", by_name)
        workstation_order = [
            k.name
            for k in loaded
            if k.strategy in (kinds.Strategy.SINGLE_GATE, kinds.Strategy.STACKED_GATE, kinds.Strategy.STACKED_REVIEW)
        ]
        self.assertEqual(workstation_order, ["strength", "speed", "cleanup"])

        speed = by_name["speed"]
        self.assertEqual(speed.strategy, kinds.Strategy.STACKED_GATE)
        self.assertEqual(speed.commit_types, ("perf",))
        for required_path in (
            "crates/minase/src/search/alphabeta/",
            "crates/minase/src/search/params.rs",
            "crates/minase-core/src/movegen/",
            "crates/minase-core/src/attacks/",
            "crates/minase-core/src/board/",
            "crates/minase-core/src/piece/",
            "crates/minase-core/src/position/",
        ):
            self.assertIn(required_path, speed.allowed_paths)
        self.assertIn("crates/minase/src/search/alphabeta/time.rs", speed.excluded_paths)
        self.assertIn("crates/minase/src/search/params.rs", speed.forbid_time_params_in)
        self.assertEqual(speed.settings["bench_rounds"], 5)
        self.assertAlmostEqual(float(speed.settings["max_parent_nps_width"]), 0.01)
        self.assertAlmostEqual(float(speed.settings["min_cumulative_nps_gain"]), 0.035)
        self.assertAlmostEqual(float(speed.settings["min_remaining_gate_hours"]), 38.0)

        cleanup = by_name["cleanup"]
        self.assertEqual(cleanup.strategy, kinds.Strategy.STACKED_REVIEW)
        self.assertEqual(cleanup.commit_types, ("refactor",))
        self.assertEqual(cleanup.allowed_paths, speed.allowed_paths)
        self.assertEqual(cleanup.excluded_paths, speed.excluded_paths)
        self.assertEqual(cleanup.forbid_time_params_in, speed.forbid_time_params_in)
        self.assertEqual(cleanup.settings["bench_rounds"], 5)
        self.assertAlmostEqual(float(cleanup.settings["max_parent_nps_width"]), 0.01)
        self.assertAlmostEqual(float(cleanup.settings["min_baseline_nps_ratio"]), 0.99)
        self.assertEqual(cleanup.settings["max_kept_commits"], 5)

    def test_read_bench_compare_json_parses_valid_and_rejects_malformed(self):
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp) / "bench.json"
            p.write_text(_bench_json(parent_width=0.0041, inc_vs_parent=0.018, vs_baseline_nps=1.036))
            parsed = runner.read_bench_compare_json(p)
            self.assertEqual(parsed.mismatches, ())
            self.assertAlmostEqual(parsed.parent_nps_width, 0.0041)
            self.assertAlmostEqual(parsed.candidate_nps_increment_vs_parent, 0.018)
            self.assertAlmostEqual(parsed.candidate_vs_baseline_nps, 1.036)

            for bad_content in (
                "{not json",
                json.dumps({"mismatches": []}),
                json.dumps(
                    {
                        "mismatches": [],
                        "parent_nps_width": -0.01,
                        "candidate_nps_increment_vs_parent": 0.02,
                        "candidate_vs_baseline": {"nps": 1.02},
                    }
                ),
                json.dumps(
                    {
                        "mismatches": [],
                        "parent_nps_width": 0.005,
                        "candidate_nps_increment_vs_parent": 0.02,
                        "candidate_vs_baseline": {"nps": 0.0},
                    }
                ),
            ):
                p.write_text(bad_content)
                with self.assertRaises(ValueError):
                    runner.read_bench_compare_json(p)

    def test_speed_and_cleanup_selection_boundaries(self):
        valid_at_1pct = runner.BenchCompareReport(
            mismatches=(),
            parent_nps_width=0.01,
            candidate_nps_increment_vs_parent=0.0101,
            candidate_vs_baseline_nps=1.0101,
        )
        self.assertEqual(
            runner.decide_speed_bench(valid_at_1pct, max_parent_nps_width=0.01),
            "keep",
        )

        invalid_above_1pct = runner.BenchCompareReport(
            mismatches=(),
            parent_nps_width=0.010001,
            candidate_nps_increment_vs_parent=0.05,
            candidate_vs_baseline_nps=1.05,
        )
        self.assertEqual(
            runner.decide_speed_bench(invalid_above_1pct, max_parent_nps_width=0.01),
            "invalid_width",
        )

        equal_to_width = runner.BenchCompareReport(
            mismatches=(),
            parent_nps_width=0.005,
            candidate_nps_increment_vs_parent=0.005,
            candidate_vs_baseline_nps=1.005,
        )
        self.assertEqual(
            runner.decide_speed_bench(equal_to_width, max_parent_nps_width=0.01),
            "reject",
        )

        with_mismatch = runner.BenchCompareReport(
            mismatches=({"position": "start", "field": "nodes", "reference": 100, "candidate": 101},),
            parent_nps_width=0.004,
            candidate_nps_increment_vs_parent=0.05,
            candidate_vs_baseline_nps=1.05,
        )
        self.assertEqual(
            runner.decide_speed_bench(with_mismatch, max_parent_nps_width=0.01),
            "mismatch",
        )

        # Cumulative staged-gate boundaries (including exact IEEE-754 1.035 == +3.5% boundary!)
        self.assertTrue(
            runner.should_run_speed_staged_gate(
                candidate_vs_baseline_nps=1.035,
                remaining_workstation_hours=38.0,
                remaining_deadline_hours=38.0,
                min_cumulative_nps_gain=0.035,
                min_remaining_gate_hours=38.0,
            )
        )
        self.assertFalse(
            runner.should_run_speed_staged_gate(
                candidate_vs_baseline_nps=1.0349999999999,
                remaining_workstation_hours=50.0,
                remaining_deadline_hours=50.0,
                min_cumulative_nps_gain=0.035,
                min_remaining_gate_hours=38.0,
            )
        )
        self.assertFalse(
            runner.should_run_speed_staged_gate(
                candidate_vs_baseline_nps=1.05,
                remaining_workstation_hours=37.99,
                remaining_deadline_hours=50.0,
                min_cumulative_nps_gain=0.035,
                min_remaining_gate_hours=38.0,
            )
        )
        self.assertFalse(
            runner.should_run_speed_staged_gate(
                candidate_vs_baseline_nps=1.05,
                remaining_workstation_hours=50.0,
                remaining_deadline_hours=37.99,
                min_cumulative_nps_gain=0.035,
                min_remaining_gate_hours=38.0,
            )
        )

        # Cleanup boundaries (including exact 0.99 == -1% baseline boundary and 5th vs 6th commit!)
        self.assertEqual(
            runner.decide_cleanup_bench(
                invalid_above_1pct,
                kept_commits_so_far=0,
                max_parent_nps_width=0.01,
                min_baseline_nps_ratio=0.99,
                max_kept_commits=5,
            ),
            "invalid_width",
        )
        cleanup_exact_boundary = runner.BenchCompareReport(
            mismatches=(),
            parent_nps_width=0.005,
            candidate_nps_increment_vs_parent=-0.005,
            candidate_vs_baseline_nps=0.99,
        )
        self.assertEqual(
            runner.decide_cleanup_bench(
                cleanup_exact_boundary,
                kept_commits_so_far=4,
                max_parent_nps_width=0.01,
                min_baseline_nps_ratio=0.99,
                max_kept_commits=5,
            ),
            "keep",
        )
        self.assertEqual(
            runner.decide_cleanup_bench(
                cleanup_exact_boundary,
                kept_commits_so_far=5,
                max_parent_nps_width=0.01,
                min_baseline_nps_ratio=0.99,
                max_kept_commits=5,
            ),
            "cap_reached",
        )
        cleanup_parent_drop = runner.BenchCompareReport(
            mismatches=(),
            parent_nps_width=0.005,
            candidate_nps_increment_vs_parent=-0.005001,
            candidate_vs_baseline_nps=0.995,
        )
        self.assertEqual(
            runner.decide_cleanup_bench(
                cleanup_parent_drop,
                kept_commits_so_far=0,
                max_parent_nps_width=0.01,
                min_baseline_nps_ratio=0.99,
                max_kept_commits=5,
            ),
            "reject",
        )
        cleanup_baseline_drop = runner.BenchCompareReport(
            mismatches=(),
            parent_nps_width=0.008,
            candidate_nps_increment_vs_parent=-0.002,
            candidate_vs_baseline_nps=0.989999,
        )
        self.assertEqual(
            runner.decide_cleanup_bench(
                cleanup_baseline_drop,
                kept_commits_so_far=0,
                max_parent_nps_width=0.01,
                min_baseline_nps_ratio=0.99,
                max_kept_commits=5,
            ),
            "reject",
        )


def _init_repo_for_phase3(root: Path) -> tuple[Path, str]:
    repo = root / "repo"
    repo.mkdir(parents=True)
    _git(repo, "init", "-b", "master")
    (repo / "crates/minase/src/search/alphabeta").mkdir(parents=True)
    (repo / "crates/minase/src/search/alphabeta/search.rs").write_text(SAMPLE_SEARCH_RS)
    (repo / "crates/minase/src/search/alphabeta/time.rs").write_text("pub fn budget() -> u64 { 100 }\n")
    (repo / "crates/minase/src/search/params.rs").write_text(SAMPLE_PARAMS_RS)
    for core_dir in ("movegen", "attacks", "board", "piece", "position"):
        (repo / f"crates/minase-core/src/{core_dir}").mkdir(parents=True)
        (repo / f"crates/minase-core/src/{core_dir}/mod.rs").write_text(
            f"pub fn {core_dir}_fast() -> u64 {{ 1 }}\n"
        )
    (repo / "crates/minase-core/src/rules").mkdir(parents=True)
    (repo / "crates/minase-core/src/rules/mod.rs").write_text("pub fn check_rule() -> bool { true }\n")
    (repo / "scripts/bench").mkdir(parents=True)
    (repo / "scripts/ci").mkdir(parents=True)
    for py_script in (
        "check_clock_exceptions.py",
        "check_workflow_tests.py",
        "check_engine_launches.py",
        "check_cfg_test.py",
    ):
        p = repo / "scripts/ci" / py_script
        p.write_text("#!/usr/bin/env python3\nimport sys\nsys.exit(0)\n")
        p.chmod(0o755)
    for sh_script in ("run_feature_only_tests.sh", "check_msrv.sh"):
        p = repo / "scripts/ci" / sh_script
        p.write_text("#!/usr/bin/env bash\nexit 0\n")
        p.chmod(0o755)
    loop_dir = Path(__file__).resolve().parent
    (repo / "scripts/loop/kinds").mkdir(parents=True)
    for toml_name in ("strength.toml", "speed.toml", "cleanup.toml"):
        (repo / "scripts/loop/kinds" / toml_name).write_text(
            (loop_dir / "kinds" / toml_name).read_text()
        )
    (repo / "scripts/loop/perspectives.md").write_text(
        (loop_dir / "perspectives.md").read_text()
    )
    (repo / ".cargo").mkdir()
    (repo / ".cargo/config.toml").write_text("[build]\n")
    _git(repo, "add", ".")
    _git(repo, "commit", "-m", "chore: initial phase3 repo")
    return repo, _git(repo, "rev-parse", "HEAD")


class Phase3StackedSpeedAndCleanupIntegrationTests(unittest.TestCase):
    def _setup_env(self, root: Path) -> tuple[Path, str, Path, dict[str, str]]:
        repo, base = _init_repo_for_phase3(root)
        bin_dir = root / "fake-bin"
        bin_dir.mkdir()
        eval_file = root / "eval.bin"
        eval_file.write_bytes(b"phase3-eval-weights")
        eval_sha = hashlib.sha256(eval_file.read_bytes()).hexdigest()
        sysfs_cpus = root / "cpu_core_cpus"
        sysfs_cpus.write_text("0-15\n")
        state_file = root / "fake_state.json"
        state_file.write_text(
            json.dumps(
                {
                    "bench_calls": [],
                    "bench_queue": [],
                    "unchanged_calls": [],
                    "unchanged_exit_code": 0,
                    "match_calls": [],
                    "match_decisions": ["H1", "H1"],
                    "omp_queue": [],
                    "omp_heads": [],
                }
            )
        )

        bench_compare = repo / "scripts/bench/bench_compare.py"
        bench_compare.write_text(
            f"#!{sys.executable}\n"
            "import json, os, pathlib, subprocess, sys\n"
            f"st_path = pathlib.Path({str(state_file)!r})\n"
            "args = sys.argv[1:]\n"
            "head = subprocess.check_output(['git', 'rev-parse', 'HEAD'], text=True).strip()\n"
            "cwd = str(pathlib.Path.cwd())\n"
            "data = json.loads(st_path.read_text())\n"
            "data['bench_calls'].append({'cwd': cwd, 'head': head, 'args': args})\n"
            "step = data['bench_queue'].pop(0)\n"
            "st_path.write_text(json.dumps(data))\n"
            "if '--json' in args and 'json' in step:\n"
            "    out = pathlib.Path(args[args.index('--json') + 1])\n"
            "    out.write_text(step['json'])\n"
            "sys.stdout.write(step.get('stdout', 'MATCH: 1 positions agree\\n'))\n"
            "sys.stderr.write(step.get('stderr', ''))\n"
            "sys.exit(step.get('code', 0))\n"
        )
        bench_compare.chmod(0o755)

        check_unchanged = repo / "scripts/bench/check_bench_unchanged.py"
        check_unchanged.write_text(
            f"#!{sys.executable}\n"
            "import json, pathlib, sys\n"
            f"st_path = pathlib.Path({str(state_file)!r})\n"
            "data = json.loads(st_path.read_text())\n"
            "data['unchanged_calls'].append(sys.argv[1:])\n"
            "st_path.write_text(json.dumps(data))\n"
            "sys.exit(data.get('unchanged_exit_code', 0))\n"
        )
        check_unchanged.chmod(0o755)

        _git(repo, "add", "scripts/bench/bench_compare.py", "scripts/bench/check_bench_unchanged.py")
        _git(repo, "commit", "-m", "chore: add bench scripts")
        base = _git(repo, "rev-parse", "HEAD")

        compute_bin = bin_dir / "compute"
        compute_bin.write_text(
            f"#!{sys.executable}\n"
            "import os, sys\n"
            "args = sys.argv[1:]\n"
            "if args and args[0] == '--': args = args[1:]\n"
            "os.execvp(args[0], args)\n"
        )
        compute_bin.chmod(0o755)

        systemd_run_bin = bin_dir / "systemd-run"
        systemd_run_bin.write_text(
            f"#!{sys.executable}\n"
            "import subprocess, sys\n"
            "args = sys.argv[1:]\n"
            "cmd = args[args.index('--') + 1:]\n"
            "sys.exit(subprocess.run(cmd).returncode)\n"
        )
        systemd_run_bin.chmod(0o755)

        omp_bin = bin_dir / "omp"
        omp_bin.write_text(
            f"#!{sys.executable}\n"
            "import json, os, pathlib, subprocess, sys\n"
            f"st_path = pathlib.Path({str(state_file)!r})\n"
            "args = sys.argv[1:]\n"
            "def flag_val(name):\n"
            "    for i, a in enumerate(args):\n"
            "        if a == name: return args[i + 1]\n"
            "        if a.startswith(name + '='): return a.split('=', 1)[1]\n"
            "    raise AssertionError(name)\n"
            "cwd = pathlib.Path(flag_val('--cwd'))\n"
            "sdir = pathlib.Path(flag_val('--session-dir'))\n"
            "sdir.mkdir(parents=True, exist_ok=True)\n"
            "head = subprocess.check_output(['git', '-C', str(cwd), 'rev-parse', 'HEAD'], text=True).strip()\n"
            "data = json.loads(st_path.read_text())\n"
            "data['omp_heads'].append(head)\n"
            "step = data['omp_queue'].pop(0)\n"
            "st_path.write_text(json.dumps(data))\n"
            "(sdir / 'session.jsonl').write_text(json.dumps({'type': 'message', 'message': {'role': 'assistant', 'usage': {'cost': {'total': 0.1}}}}) + '\\n')\n"
            "if step.get('make_commit'):\n"
            "    target = cwd / step['file']\n"
            "    target.write_text(step['content'])\n"
            "    env = {**os.environ, 'GIT_CONFIG_GLOBAL': '/dev/null', 'GIT_CONFIG_NOSYSTEM': '1',\n"
            "           'GIT_AUTHOR_NAME': 'Omp', 'GIT_AUTHOR_EMAIL': 'omp@example.com',\n"
            "           'GIT_COMMITTER_NAME': 'Omp', 'GIT_COMMITTER_EMAIL': 'omp@example.com'}\n"
            "    subprocess.run(['git', '-C', str(cwd), 'add', step['file']], check=True, env=env, capture_output=True)\n"
            "    subprocess.run(['git', '-C', str(cwd), 'commit', '-m', step['subject']], check=True, env=env, capture_output=True)\n"
            "sys.stdout.write(step['stdout'])\n"
            "sys.exit(0)\n"
        )
        omp_bin.chmod(0o755)

        fake_minase = root / "fake_minase.py"
        fake_minase.write_text(
            f"#!{sys.executable}\n"
            "import json, os, pathlib, sys\n"
            f"eval_sha = {eval_sha!r}\n"
            f"st_path = pathlib.Path({str(state_file)!r})\n"
            "args = sys.argv[1:]\n"
            "if args == ['--protocol', 'usi']:\n"
            "    _ = sys.stdin.read()\n"
            "    print('option name Threads type spin default 1 min 1 max 256')\n"
            "    print('option name USI_Hash type spin default 256 min 1 max 131072')\n"
            "    print('usiok')\n"
            "    sys.exit(0)\n"
            "data = json.loads(st_path.read_text())\n"
            "data['match_calls'].append(args)\n"
            "decision = data['match_decisions'].pop(0) if data['match_decisions'] else 'H1'\n"
            "st_path.write_text(json.dumps(data))\n"
            "run_dir = pathlib.Path(args[args.index('--run-dir') + 1])\n"
            "(run_dir / 'pairs').mkdir(parents=True, exist_ok=True)\n"
            "seed = int(args[args.index('--seed') + 1])\n"
            "cand = args[args.index('--candidate') + 1].removeprefix('commit:')\n"
            "base = args[args.index('--baseline') + 1].removeprefix('commit:')\n"
            "conc = int(args[args.index('--concurrency') + 1])\n"
            "(run_dir / 'manifest.json').write_text(json.dumps({\n"
            "    'format_version': 8, 'ponder': False,\n"
            "    'candidate': {'identity': {'kind': 'commit', 'hash': cand, 'sha256': 'c'*64, 'args': [], 'working_directory': os.getcwd()},\n"
            "                  'limit': {'kind': 'time', 'base_ms': 10000, 'increment_ms': 100, 'byoyomi_ms': 0},\n"
            "                  'options': [['EvalFile', 'eval.bin']], 'network_sha256': eval_sha},\n"
            "    'baseline': {'identity': {'kind': 'commit', 'hash': base, 'sha256': 'b'*64, 'args': [], 'working_directory': os.getcwd()},\n"
            "                 'limit': {'kind': 'time', 'base_ms': 10000, 'increment_ms': 100, 'byoyomi_ms': 0},\n"
            "                 'options': [['EvalFile', 'eval.bin']], 'network_sha256': eval_sha},\n"
            "    'rules_source': 'JCSA', 'canonical_rules': ['L1'],\n"
            "    'mode': {'kind': 'gsprt', 'h0_elo': 0.0, 'h1_elo': 10.0, 'alpha': 0.05, 'beta': 0.05},\n"
            "    'seed': seed, 'max_ply': 4096, 'response_timeout_secs': 120,\n"
            "    'engine_threads': {'candidate': 1, 'baseline': 1},\n"
            "    'hash_mb': {'candidate': 256, 'baseline': 256}, 'concurrency': conc,\n"
            "}))\n"
            "(run_dir / 'invocations.json').write_text(json.dumps([{'runner': {'version': '0.1.0', 'sha256': 'f'*64},\n"
            "    'cpu': {'model': 'FakeCPU', 'physical_cores': 20, 'logical_cores': 28, 'physical_memory_bytes': 64000000000}, 'target_pairs': 3000}]))\n"
            "cat = 4 if decision == 'H1' else 0\n"
            "pent = '[0, 0, 0, 0, 1]' if decision == 'H1' else '[1, 0, 0, 0, 0]'\n"
            "llr = '2.9800000000' if decision == 'H1' else '-2.9800000000'\n"
            "g = {'candidate_color': 'black', 'candidate_seed': 1, 'baseline_seed': 2, 'wall_time_ns': 1000000,\n"
            "     'candidate_cpu_time_ns': 1000000, 'baseline_cpu_time_ns': 1000000,\n"
            "     'candidate_peak_rss_bytes': 10000000, 'baseline_peak_rss_bytes': 10000000,\n"
            "     'turns': [], 'termination': {'kind': 'adjudicated_win', 'winner': 'black', 'reason': 'RoyalExtinction'}}\n"
            "(run_dir / 'pairs/00000000000000000001.json').write_text(json.dumps({'pair_number': 1, 'pair_seed': 1, 'opening': {'seed': 1, 'moves': []}, 'category': cat, 'games': [g, {**g, 'candidate_color': 'white'}]}))\n"
            "(run_dir / 'summary.json').write_text(json.dumps({'active_wall_time_ns': 1000000000, 'interrupted': False, 'invocation_active': False}))\n"
            "print(f'seed: {seed}')\n"
            "print('summary: mode=gsprt pairs=1 valid_pairs=1 discarded_pairs=0')\n"
            "print(f'pentanomial: {pent}')\n"
            "print(f'llr: {llr}')\n"
            "print(f'decision: {decision}')\n"
            "print('engine_failures: illegal_moves=0 crashes=0 timeouts=0 time_forfeits=0 rejected_moves=0')\n"
            "print('elapsed: 1.000000 s')\n"
        )
        fake_minase.chmod(0o755)

        cargo_bin = bin_dir / "cargo"
        cargo_bin.write_text(
            f"#!{sys.executable}\n"
            "import pathlib, shutil, sys\n"
            f"tpl = pathlib.Path({str(fake_minase)!r})\n"
            "args = sys.argv[1:]\n"
            "if args and args[0] == 'build':\n"
            "    td = pathlib.Path(args[args.index('--target-dir') + 1]) if '--target-dir' in args else pathlib.Path('target')\n"
            "    out = td / ('release' if '--release' in args else 'debug') / 'minase'\n"
            "    out.parent.mkdir(parents=True, exist_ok=True)\n"
            "    shutil.copy2(tpl, out)\n"
            "    out.chmod(0o755)\n"
            "sys.exit(0)\n"
        )
        cargo_bin.chmod(0o755)

        for tool in ("cargo-nextest", "hachu", "clock-python", "systemctl", "taskset"):
            p = bin_dir / tool
            p.write_text(f"#!{sys.executable}\nimport sys\nsys.exit(0)\n")
            p.chmod(0o755)

        ps_bin = bin_dir / "ps"
        ps_bin.write_text(
            f"#!{sys.executable}\n"
            "import os\n"
            "print(f'{os.getpid()} python3 loop.py')\n"
        )
        ps_bin.chmod(0o755)

        lscpu_bin = bin_dir / "lscpu"
        lscpu_bin.write_text(
            f"#!{sys.executable}\n"
            "for i in range(20):\n"
            "    print(f'0,{i}')\n"
        )
        lscpu_bin.chmod(0o755)

        meta = {
            "eval_file": str(eval_file),
            "hachu_bin": str(bin_dir / "hachu"),
            "clock_python": str(bin_dir / "clock-python"),
            "sysfs_cpus": str(sysfs_cpus),
            "state_file": str(state_file),
            "bin_dir": str(bin_dir),
        }
        return repo, base, root / "data-loop", meta

    def test_speed_stacks_kept_commits_runs_staged_gate_above_35pct_and_advances_loop_branch(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            repo, base, data_loop, meta = self._setup_env(root)
            old_path = os.environ["PATH"]
            os.environ["PATH"] = meta["bin_dir"] + os.pathsep + old_path
            try:
                self.assertEqual(
                    loop.main(
                        [
                            "start",
                            "--name",
                            "r-speed",
                            "--deadline",
                            "2099-01-01T00:00:00+00:00",
                            "--workstation-budget-hours",
                            "60",
                            "--kind-limit",
                            "strength=0",
                            "--bench-cpu",
                            "4",
                            "--colab-budget-cu",
                            "0",
                            "--vast-budget-usd",
                            "0",
                            "--external-rl3-spent-usd",
                            "0",
                            "--session-budget-usd",
                            "5",
                            "--eval-file",
                            meta["eval_file"],
                            "--hachu-bin",
                            meta["hachu_bin"],
                            "--repo-root",
                            str(repo),
                            "--data-loop-dir",
                            str(data_loop),
                            "--clock-python",
                            meta["clock_python"],
                            "--sysfs-cpus-path",
                            meta["sysfs_cpus"],
                        ]
                    ),
                    0,
                )

                # s1: transient non-mismatch bench exit 1 -> retried once -> +2.0% vs parent -> kept!
                # s2: built on s1, +0.3% vs parent with width 0.4% -> rejected!
                # s3: built on s1, attempt 1 width 1.5% (> 1%) -> retried once -> width 0.4%, +2.0% vs parent, cumulative 1.041 (+4.1% >= 3.5%) -> kept!
                # Then speed exhausted -> runs check_bench_unchanged.py --direct <base> <s3>, then staged gate (STC H1 + LTC H1) vs <base>, advancing loop/r-speed to s3 and recording constituent_commits [s1, s3]!
                st_path = Path(meta["state_file"])
                data = json.loads(st_path.read_text())
                data["bench_queue"] = [
                    {"code": 2, "stdout": "", "stderr": "transient build lock error\n"},
                    {"code": 0, "json": _bench_json(baseline=base, parent=base, parent_width=0.004, inc_vs_parent=0.020, vs_baseline_nps=1.020)},
                    {"code": 0, "json": _bench_json(baseline=base, parent=base, parent_width=0.004, inc_vs_parent=0.003, vs_baseline_nps=1.023)},
                    {"code": 0, "json": _bench_json(baseline=base, parent=base, parent_width=0.015, inc_vs_parent=0.025, vs_baseline_nps=1.045)},
                    {"code": 0, "json": _bench_json(baseline=base, parent=base, parent_width=0.004, inc_vs_parent=0.020, vs_baseline_nps=1.041)},
                ]
                data["match_decisions"] = ["H1", "H1"]
                st_path.write_text(json.dumps(data))

                created_commits: list[str] = []
                step_counter = 0

                def fake_session(lr_inst: runner.LoopRunner, kind_name: str):
                    nonlocal step_counter
                    if kind_name != "speed":
                        return None
                    step_counter += 1
                    parent = _git(repo, "rev-parse", "refs/heads/loop/r-speed-speed")
                    if step_counter == 1:
                        c = _commit_file(
                            repo,
                            parent,
                            "crates/minase-core/src/movegen/mod.rs",
                            "pub fn movegen_fast() -> u64 { 2 }\n",
                            "perf(movegen): speed step 1",
                        )
                        created_commits.append(c)
                        return {
                            "proposal_commit": c,
                            "perspective": "3",
                            "claim": "speed step 1",
                            "diagnosis": ledger.Diagnosis(condition="bench", observed="100", reason="fast"),
                        }
                    if step_counter == 2:
                        self.assertEqual(parent, created_commits[0])
                        c = _commit_file(
                            repo,
                            parent,
                            "crates/minase-core/src/attacks/mod.rs",
                            "pub fn attacks_fast() -> u64 { 2 }\n",
                            "perf(attacks): noisy small speedup",
                        )
                        created_commits.append(c)
                        return {
                            "proposal_commit": c,
                            "perspective": "3",
                            "claim": "speed step 2",
                            "diagnosis": ledger.Diagnosis(condition="bench", observed="100", reason="fast"),
                        }
                    if step_counter == 3:
                        self.assertEqual(parent, created_commits[0])
                        c = _commit_file(
                            repo,
                            parent,
                            "crates/minase-core/src/board/mod.rs",
                            "pub fn board_fast() -> u64 { 2 }\n",
                            "perf(board): speed step 3",
                        )
                        created_commits.append(c)
                        return {
                            "proposal_commit": c,
                            "perspective": "3",
                            "claim": "speed step 3",
                            "diagnosis": ledger.Diagnosis(condition="bench", observed="100", reason="fast"),
                        }
                    return None

                lr = runner.LoopRunner.load(repo_root=repo, data_loop_dir=data_loop, name="r-speed")
                lr.run(session_runner=fake_session)

                after = json.loads(st_path.read_text())
                self.assertEqual(len(after["bench_calls"]), 5)
                for call in after["bench_calls"]:
                    self.assertIn("--rounds", call["args"])
                    self.assertEqual(call["args"][call["args"].index("--rounds") + 1], "5")
                    self.assertIn("--cpu", call["args"])
                    self.assertEqual(call["args"][call["args"].index("--cpu") + 1], "4")
                    self.assertNotEqual(Path(call["cwd"]).resolve(), repo.resolve())

                self.assertTrue(any("--direct" in c for c in after["unchanged_calls"]))
                self.assertEqual(len(after["match_calls"]), 2)
                self.assertEqual(_git(repo, "rev-parse", "refs/heads/loop/r-speed"), created_commits[2])

                events = lr.run_ledger.read_events()
                self.assertTrue(
                    any(
                        e.get("constituent_commits") == [created_commits[0], created_commits[2]]
                        for e in events
                    )
                )
            finally:
                os.environ["PATH"] = old_path

    def test_speed_below_35pct_skips_staged_gate_keeps_speed_branch_and_omp_uses_stacked_parent(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            repo, base, data_loop, meta = self._setup_env(root)
            old_path = os.environ["PATH"]
            os.environ["PATH"] = meta["bin_dir"] + os.pathsep + old_path
            try:
                self.assertEqual(
                    loop.main(
                        [
                            "start",
                            "--name",
                            "r-sub35",
                            "--deadline",
                            "2099-01-01T00:00:00+00:00",
                            "--workstation-budget-hours",
                            "60",
                            "--kind-limit",
                            "strength=0",
                            "--kind-limit",
                            "cleanup=0",
                            "--bench-cpu",
                            "2",
                            "--colab-budget-cu",
                            "0",
                            "--vast-budget-usd",
                            "0",
                            "--external-rl3-spent-usd",
                            "0",
                            "--session-budget-usd",
                            "5",
                            "--eval-file",
                            meta["eval_file"],
                            "--hachu-bin",
                            meta["hachu_bin"],
                            "--repo-root",
                            str(repo),
                            "--data-loop-dir",
                            str(data_loop),
                            "--clock-python",
                            meta["clock_python"],
                            "--sysfs-cpus-path",
                            meta["sysfs_cpus"],
                        ]
                    ),
                    0,
                )
                st_path = Path(meta["state_file"])
                data = json.loads(st_path.read_text())
                # Speed proposal 1 via real fake-omp: +2.0% (< 3.5%), then session 2 returns exhausted.
                # Session 2 MUST be checked out at speed proposal 1's commit (refs/heads/loop/r-sub35-speed), NOT base!
                data["bench_queue"] = [
                    {"code": 0, "json": _bench_json(baseline=base, parent=base, parent_width=0.004, inc_vs_parent=0.020, vs_baseline_nps=1.020)},
                ]
                data["omp_queue"] = [
                    {
                        "make_commit": True,
                        "file": "crates/minase-core/src/movegen/mod.rs",
                        "content": "pub fn movegen_fast() -> u64 { 9 }\n",
                        "subject": "perf(movegen): +2% speedup",
                        "stdout": json.dumps(
                            {
                                "outcome": "submit",
                                "parent_proposal_id": None,
                                "perspective": "3",
                                "claim": "2% speedup",
                                "diagnosis": {"condition": "bench", "observed": "2%", "reason": "faster"},
                                "reason": None,
                                "out_of_scope_ideas": None,
                            }
                        ),
                    },
                    {
                        "stdout": json.dumps(
                            {
                                "outcome": "exhausted",
                                "parent_proposal_id": None,
                                "perspective": None,
                                "claim": None,
                                "diagnosis": None,
                                "reason": "no more speedups",
                                "out_of_scope_ideas": None,
                            }
                        )
                    },
                ]
                st_path.write_text(json.dumps(data))

                lr = runner.LoopRunner.load(repo_root=repo, data_loop_dir=data_loop, name="r-sub35")
                lr.run()

                after = json.loads(st_path.read_text())
                speed_head = _git(repo, "rev-parse", "refs/heads/loop/r-sub35-speed")
                self.assertNotEqual(speed_head, base)
                # Second omp session was launched from speed_head, while loop/r-sub35 remained at base!
                self.assertEqual(after["omp_heads"], [base, speed_head])
                self.assertEqual(_git(repo, "rev-parse", "refs/heads/loop/r-sub35"), base)
                self.assertEqual(after["match_calls"], [])
                self.assertTrue(any("--direct" in c for c in after["unchanged_calls"]))
            finally:
                os.environ["PATH"] = old_path

    def test_cleanup_rejects_mismatch_caps_at_five_kept_commits_and_never_advances_loop_branch(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            repo, base, data_loop, meta = self._setup_env(root)
            old_path = os.environ["PATH"]
            os.environ["PATH"] = meta["bin_dir"] + os.pathsep + old_path
            try:
                self.assertEqual(
                    loop.main(
                        [
                            "start",
                            "--name",
                            "r-cleanup",
                            "--deadline",
                            "2099-01-01T00:00:00+00:00",
                            "--workstation-budget-hours",
                            "20",
                            "--kind-limit",
                            "strength=0",
                            "--kind-limit",
                            "speed=0",
                            "--bench-cpu",
                            "2",
                            "--colab-budget-cu",
                            "0",
                            "--vast-budget-usd",
                            "0",
                            "--external-rl3-spent-usd",
                            "0",
                            "--session-budget-usd",
                            "5",
                            "--eval-file",
                            meta["eval_file"],
                            "--hachu-bin",
                            meta["hachu_bin"],
                            "--repo-root",
                            str(repo),
                            "--data-loop-dir",
                            str(data_loop),
                            "--clock-python",
                            meta["clock_python"],
                            "--sysfs-cpus-path",
                            meta["sysfs_cpus"],
                        ]
                    ),
                    0,
                )

                st_path = Path(meta["state_file"])
                data = json.loads(st_path.read_text())
                mismatch_json = _bench_json(
                    baseline=base,
                    parent=base,
                    mismatches=[{"position": "start", "field": "best", "reference": "7g7f", "candidate": "2g2f"}],
                )
                ok_json = _bench_json(baseline=base, parent=base, parent_width=0.004, inc_vs_parent=-0.001, vs_baseline_nps=0.997)
                data["bench_queue"] = [
                    {"code": 1, "stdout": "MISMATCH: 1 field(s) differ\n", "json": mismatch_json},
                    *[{"code": 0, "json": ok_json} for _ in range(5)],
                ]
                st_path.write_text(json.dumps(data))

                calls = 0
                kept_commits: list[str] = []

                def fake_cleanup_session(lr_inst: runner.LoopRunner, kind_name: str):
                    nonlocal calls
                    if kind_name != "cleanup":
                        return None
                    calls += 1
                    parent = _git(repo, "rev-parse", "refs/heads/loop/r-cleanup-cleanup")
                    c = _commit_file(
                        repo,
                        parent,
                        "crates/minase-core/src/piece/mod.rs",
                        f"pub fn piece_fast() -> u64 {{ {calls + 10} }}\n",
                        f"refactor(piece): cleanup {calls}",
                    )
                    if calls >= 2:
                        kept_commits.append(c)
                    return {
                        "proposal_commit": c,
                        "perspective": "該当なし",
                        "claim": f"cleanup {calls}",
                        "diagnosis": ledger.Diagnosis(condition="bench", observed="0", reason="refactor"),
                    }

                lr = runner.LoopRunner.load(repo_root=repo, data_loop_dir=data_loop, name="r-cleanup")
                lr.run(session_runner=fake_cleanup_session)

                self.assertEqual(calls, 6)
                self.assertEqual(len(kept_commits), 5)
                self.assertEqual(_git(repo, "rev-parse", "refs/heads/loop/r-cleanup-cleanup"), kept_commits[-1])
                self.assertEqual(_git(repo, "rev-parse", "refs/heads/loop/r-cleanup"), base)
                after = json.loads(st_path.read_text())
                self.assertEqual(after["match_calls"], [])
                self.assertTrue(any("--direct" in c for c in after["unchanged_calls"]))
            finally:
                os.environ["PATH"] = old_path

    def test_two_consecutive_invalid_parent_widths_after_retry_trigger_needs_investigation(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            repo, base, data_loop, meta = self._setup_env(root)
            old_path = os.environ["PATH"]
            os.environ["PATH"] = meta["bin_dir"] + os.pathsep + old_path
            try:
                self.assertEqual(
                    loop.main(
                        [
                            "start",
                            "--name",
                            "r-wide",
                            "--deadline",
                            "2099-01-01T00:00:00+00:00",
                            "--workstation-budget-hours",
                            "20",
                            "--kind-limit",
                            "strength=0",
                            "--bench-cpu",
                            "2",
                            "--colab-budget-cu",
                            "0",
                            "--vast-budget-usd",
                            "0",
                            "--external-rl3-spent-usd",
                            "0",
                            "--session-budget-usd",
                            "5",
                            "--eval-file",
                            meta["eval_file"],
                            "--hachu-bin",
                            meta["hachu_bin"],
                            "--repo-root",
                            str(repo),
                            "--data-loop-dir",
                            str(data_loop),
                            "--clock-python",
                            meta["clock_python"],
                            "--sysfs-cpus-path",
                            meta["sysfs_cpus"],
                        ]
                    ),
                    0,
                )
                st_path = Path(meta["state_file"])
                wide_json = _bench_json(baseline=base, parent=base, parent_width=0.025, inc_vs_parent=0.03, vs_baseline_nps=1.03)
                data = json.loads(st_path.read_text())
                # Proposal 1: 1st attempt transient failure (retried) -> 2nd attempt wide (retried for width!) -> 3rd attempt wide -> 1st invalid width!
                # Proposal 2: mismatch -> rejected AND resets invalid-width streak to 0!
                # Proposal 3: wide + retry wide -> streak is 1 (still running, NOT needs_investigation)!
                # Proposal 4: wide + retry wide -> streak is 2 -> needs_investigation!
                mismatch_json = _bench_json(
                    baseline=base,
                    parent=base,
                    mismatches=[{"position": "start", "field": "nodes", "reference": 100, "candidate": 102}],
                )
                data["bench_queue"] = [
                    {"code": 2, "stdout": "", "stderr": "transient error\n"},
                    {"code": 0, "json": wide_json},
                    {"code": 0, "json": wide_json},
                    {"code": 1, "stdout": "MISMATCH: 1 field(s) differ\n", "json": mismatch_json},
                    {"code": 0, "json": wide_json},
                    {"code": 0, "json": wide_json},
                    {"code": 0, "json": wide_json},
                    {"code": 0, "json": wide_json},
                ]
                st_path.write_text(json.dumps(data))

                idx = 0

                def fake_wide_session(lr_inst: runner.LoopRunner, kind_name: str):
                    nonlocal idx
                    if kind_name != "speed":
                        return None
                    idx += 1
                    parent = _git(repo, "rev-parse", "refs/heads/loop/r-wide-speed")
                    c = _commit_file(
                        repo,
                        parent,
                        "crates/minase-core/src/position/mod.rs",
                        f"pub fn position_fast() -> u64 {{ {idx + 10} }}\n",
                        f"perf(position): wide {idx}",
                    )
                    return {
                        "proposal_commit": c,
                        "perspective": "3",
                        "claim": f"wide {idx}",
                        "diagnosis": ledger.Diagnosis(condition="bench", observed="10", reason="fast"),
                    }

                lr = runner.LoopRunner.load(repo_root=repo, data_loop_dir=data_loop, name="r-wide")
                lr.run(session_runner=fake_wide_session)
                self.assertEqual(idx, 4)
                self.assertEqual(lr.run_ledger.derive_state().run_status, "needs_investigation")
                self.assertEqual(len(json.loads(st_path.read_text())["bench_calls"]), 8)
            finally:
                os.environ["PATH"] = old_path

    def test_duplicate_bench_patch_rejected_single_commit_speed_gate_allowed_and_budget_end_runs_final_unchanged_check(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            repo, base, data_loop, meta = self._setup_env(root)
            old_path = os.environ["PATH"]
            os.environ["PATH"] = meta["bin_dir"] + os.pathsep + old_path
            try:
                # 1. Duplicate speed patch rejected without re-running bench, AND 1-commit speed stack (+4.0%) runs staged gate without patch_id collision!
                self.assertEqual(
                    loop.main(
                        [
                            "start",
                            "--name",
                            "r-dup1",
                            "--deadline",
                            "2099-01-01T00:00:00+00:00",
                            "--workstation-budget-hours",
                            "60",
                            "--kind-limit",
                            "strength=0",
                            "--kind-limit",
                            "cleanup=0",
                            "--bench-cpu",
                            "2",
                            "--colab-budget-cu",
                            "0",
                            "--vast-budget-usd",
                            "0",
                            "--external-rl3-spent-usd",
                            "0",
                            "--session-budget-usd",
                            "5",
                            "--eval-file",
                            meta["eval_file"],
                            "--hachu-bin",
                            meta["hachu_bin"],
                            "--repo-root",
                            str(repo),
                            "--data-loop-dir",
                            str(data_loop),
                            "--clock-python",
                            meta["clock_python"],
                            "--sysfs-cpus-path",
                            meta["sysfs_cpus"],
                        ]
                    ),
                    0,
                )
                st_path = Path(meta["state_file"])
                data = json.loads(st_path.read_text())
                data["bench_queue"] = [
                    # p1: rejected (+0.1% <= width 0.4%)
                    {"code": 0, "json": _bench_json(baseline=base, parent=base, parent_width=0.004, inc_vs_parent=0.001, vs_baseline_nps=1.001)},
                    # p2 has identical diff to p1 -> MUST be rejected before bench!
                    # p3: +4.0% (1-commit stack!) -> kept, then runs staged gate without colliding with its own bench patch_id!
                    {"code": 0, "json": _bench_json(baseline=base, parent=base, parent_width=0.004, inc_vs_parent=0.040, vs_baseline_nps=1.040)},
                ]
                data["match_decisions"] = ["H1", "H1"]
                st_path.write_text(json.dumps(data))

                step = 0
                kept_single = None

                def fake_dup_session(lr_inst: runner.LoopRunner, kind_name: str):
                    nonlocal step, kept_single
                    if kind_name != "speed":
                        return None
                    step += 1
                    parent = _git(repo, "rev-parse", "refs/heads/loop/r-dup1-speed")
                    if step in (1, 2):
                        c = _commit_file(
                            repo,
                            parent,
                            "crates/minase-core/src/movegen/mod.rs",
                            "pub fn movegen_fast() -> u64 { 77 }\n",
                            f"perf(movegen): identical diff attempt {step}",
                        )
                        return {
                            "proposal_commit": c,
                            "perspective": "3",
                            "claim": f"attempt {step}",
                            "diagnosis": ledger.Diagnosis(condition="bench", observed="10", reason="fast"),
                        }
                    if step == 3:
                        c = _commit_file(
                            repo,
                            parent,
                            "crates/minase-core/src/movegen/mod.rs",
                            "pub fn movegen_fast() -> u64 { 888 }\n",
                            "perf(movegen): single commit +4% stack",
                        )
                        kept_single = c
                        return {
                            "proposal_commit": c,
                            "perspective": "3",
                            "claim": "single +4%",
                            "diagnosis": ledger.Diagnosis(condition="bench", observed="4%", reason="fast"),
                        }
                    return None

                lr_dup = runner.LoopRunner.load(repo_root=repo, data_loop_dir=data_loop, name="r-dup1")
                lr_dup.run(session_runner=fake_dup_session)
                after_dup = json.loads(st_path.read_text())
                # Only 2 bench calls (p1 and p3; duplicate p2 was blocked before bench)!
                self.assertEqual(len(after_dup["bench_calls"]), 2)
                self.assertEqual(lr_dup.run_ledger.derive_state().proposals["p0002"].status, "rejected")
                self.assertEqual(_git(repo, "rev-parse", "refs/heads/loop/r-dup1"), kept_single)

                # 2. Cleanup exhausting total workstation_budget_hours right after keeping 1 commit interrupts (does NOT complete without check_bench_unchanged!),
                #    and extending workstation budget runs check_bench_unchanged.py and completes!
                #    Also place data_loop INSIDE repo/data/loop with a rogue .git-less bench-worktree dir and an uncommitted file in repo to prove parent repo is never clobbered!
                in_repo_loop = repo / "data/loop"
                dirty_marker = repo / "UNTRACKED_PARENT_FILE.txt"
                dirty_marker.write_text("must survive\n")
                self.assertEqual(
                    loop.main(
                        [
                            "start",
                            "--name",
                            "r-endchk",
                            "--deadline",
                            "2099-01-01T00:00:00+00:00",
                            "--workstation-budget-hours",
                            "0.0005",
                            "--kind-limit",
                            "strength=0",
                            "--kind-limit",
                            "speed=0",
                            "--bench-cpu",
                            "2",
                            "--colab-budget-cu",
                            "0",
                            "--vast-budget-usd",
                            "0",
                            "--external-rl3-spent-usd",
                            "0",
                            "--session-budget-usd",
                            "5",
                            "--eval-file",
                            meta["eval_file"],
                            "--hachu-bin",
                            meta["hachu_bin"],
                            "--repo-root",
                            str(repo),
                            "--data-loop-dir",
                            str(in_repo_loop),
                            "--clock-python",
                            meta["clock_python"],
                            "--sysfs-cpus-path",
                            meta["sysfs_cpus"],
                        ]
                    ),
                    0,
                )
                rogue_wt = in_repo_loop / "r-endchk" / "bench-worktree"
                rogue_wt.mkdir(parents=True)
                (rogue_wt / "rogue.txt").write_text("no .git file here\n")

                data = json.loads(st_path.read_text())
                data["unchanged_calls"] = []
                data["bench_queue"] = [
                    {"code": 0, "json": _bench_json(baseline=base, parent=base, parent_width=0.004, inc_vs_parent=0.0, vs_baseline_nps=1.0)},
                ]
                st_path.write_text(json.dumps(data))

                # Make bench take ~0.1s while budget is 0.0005h (1.8s), then adjust budget or consume >0.05s with 0.00003h (0.108s)?
                # Better: let bench finish within 1.8s, and have bench_compare sleep 0.05s while setting config budget after or using 0.0001h (0.36s) with 0.4s? No, mid-bench check would stop bench if sleep > budget!
                # Instead, use budget 0.0001h (0.36s) where bench finishes in 0.05s, and check_bench_unchanged sleeps 0.5s -> interrupted mid-check, OR set budget=0.05/3600? Wait: if bench sleeps 0.05s and budget is 0.04s, mid-bench check interrupts bench!
                # To finish bench cleanly and exhaust budget right as bench finishes, have fake bench record 0.01s and have ledger already hold 1.799s of kind_time_recorded!
                lr_ec = runner.LoopRunner.load(repo_root=repo, data_loop_dir=in_repo_loop, name="r-endchk")
                lr_ec.run_ledger.append({"event_type": "kind_time_recorded", "kind": "strength", "workstation_seconds": 1.76})
                orig_bc = (in_repo_loop / "r-endchk" / "bench/bench_compare.py").read_text()
                (in_repo_loop / "r-endchk" / "bench/bench_compare.py").write_text(
                    orig_bc.replace("import json,", "import time; time.sleep(0.05); import json,")
                )

                called_endchk = 0

                def fake_endchk_session(lr_inst: runner.LoopRunner, kind_name: str):
                    nonlocal called_endchk
                    if kind_name != "cleanup" or called_endchk >= 1:
                        return None
                    called_endchk += 1
                    parent = _git(repo, "rev-parse", "refs/heads/loop/r-endchk-cleanup")
                    c = _commit_file(
                        repo,
                        parent,
                        "crates/minase-core/src/board/mod.rs",
                        "pub fn board_fast() -> u64 { 555 }\n",
                        "refactor(board): cleanup before budget exhaustion",
                    )
                    return {
                        "proposal_commit": c,
                        "perspective": "該当なし",
                        "claim": "cleanup 1",
                        "diagnosis": ledger.Diagnosis(condition="bench", observed="0", reason="clean"),
                    }

                lr_ec.run(session_runner=fake_endchk_session)
                # Parent repo's branch HEAD and untracked file MUST survive even though rogue .git-less bench-worktree existed inside repo/data/loop!
                self.assertEqual(_git(repo, "symbolic-ref", "HEAD"), "refs/heads/master")
                self.assertTrue(dirty_marker.is_file())
                # Budget (1.80s) was exhausted right after keeping 1 commit (1.76 + >=0.05 >= 1.80), so run MUST interrupt (not complete unverified)!
                self.assertEqual(lr_ec.run_ledger.derive_state().run_status, "interrupted")
                self.assertEqual(json.loads(st_path.read_text())["unchanged_calls"], [])

                # Extending workstation budget and re-running executes check_bench_unchanged.py and completes cleanup!
                lr_ec.extend(add_workstation_budget_hours=1.0)
                lr_ec.run(session_runner=fake_endchk_session)
                after_ec = json.loads(st_path.read_text())
                self.assertEqual(len(after_ec["unchanged_calls"]), 1)
                self.assertIn("cleanup", lr_ec.run_ledger.derive_state().completed_kinds)
                dirty_marker.unlink()
            finally:
                os.environ["PATH"] = old_path


if __name__ == "__main__":
    unittest.main()
