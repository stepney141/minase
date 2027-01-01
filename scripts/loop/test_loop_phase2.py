#!/usr/bin/env python3
"""無人改善ループ（フェーズ2：ompセッション、指示組み立て、観点一覧、異常・残留プロセス処理）を検証する。

根拠:
- docs/plans/archived/unattended-improvement-loop.md（「ループの実行の進行」「台帳」「セッション」「実装フェーズ」フェーズ2、「検証」）
"""

from __future__ import annotations

from contextlib import contextmanager
from dataclasses import replace
import hashlib
import json
import os
from pathlib import Path
import select
import signal
import subprocess
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))

import kinds
import ledger
import loop
import runner
import session
from test_loop_phase1 import SAMPLE_PARAMS_RS, SAMPLE_SEARCH_RS, _git


EXPECTED_PERSPECTIVES = [
    "1. 採否の測定の条件で、その改良は発動するか。安全のために適用を除外する条件が、対象の大半を除外していないか。",
    "2. 中将棋の着手と規則の構造に合っているか（捕獲手の多さ、獅子、王駒が2枚になり得ること）。",
    "3. 探索木の中でのノードの種類の比と、ノードごとの固定の費用はどうか。",
    "4. 係数は、既存の係数と一緒に調整したか。式の形は先行実装と合っているか。",
    "5. 自己対局の外でも成り立つか。",
    "6. 学習系列の短いサイクル数の中で、新しく生成した教師が抽出標本に十分な割合で入り、かつ対局単位の定数結果の暗記に支配されないか。",
]


def _init_repo_for_phase2(root: Path) -> tuple[Path, str]:
    repo = root / "repo"
    repo.mkdir(parents=True)
    _git(repo, "init", "-b", "master")
    (repo / "crates/minase/src/search/alphabeta").mkdir(parents=True)
    (repo / "crates/minase/src/search/alphabeta/search.rs").write_text(SAMPLE_SEARCH_RS)
    (repo / "crates/minase/src/search/alphabeta/time.rs").write_text("pub fn budget() -> u64 { 100 }\n")
    (repo / "crates/minase/src/search/params.rs").write_text(SAMPLE_PARAMS_RS)
    (repo / "scripts/bench").mkdir(parents=True)
    (repo / "scripts/bench/bench_compare.py").write_text("#!/usr/bin/env python3\nprint('bench')\n")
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
    (repo / "scripts/loop/kinds/strength.toml").write_text(
        (loop_dir / "kinds" / "strength.toml").read_text()
    )
    (repo / "scripts/loop/perspectives.md").write_text(
        (loop_dir / "perspectives.md").read_text()
    )
    (repo / ".cargo").mkdir()
    (repo / ".cargo/config.toml").write_text("[build]\n")
    _git(repo, "add", ".")
    _git(repo, "commit", "-m", "chore: initial phase2 repo")
    return repo, _git(repo, "rev-parse", "HEAD")


class PerspectivesAndSchemaUnitTests(unittest.TestCase):
    def test_perspectives_md_matches_expected_lines(self):
        path = Path(__file__).resolve().parent / "perspectives.md"
        self.assertTrue(path.is_file())
        lines = [line.strip() for line in path.read_text(encoding="utf-8").splitlines() if line.strip()]
        self.assertEqual(lines, EXPECTED_PERSPECTIVES)

    def test_output_schema_json_is_valid_strict_object_schema(self):
        path = Path(__file__).resolve().parent / "output_schema.json"
        self.assertTrue(path.is_file())
        schema = json.loads(path.read_text(encoding="utf-8"))
        self.assertEqual(schema["type"], "object")
        self.assertIs(schema["additionalProperties"], False)
        for forbidden_keyword in ("if", "then", "else", "oneOf", "allOf"):
            self.assertNotIn(forbidden_keyword, schema)
        self.assertEqual(schema["properties"]["outcome"]["type"], "string")
        self.assertEqual(
            set(schema["properties"]["outcome"]["enum"]),
            {"submit", "exhausted", "needs_user"},
        )
        fields = {"outcome", "parent_proposal_id", "perspective", "claim", "diagnosis", "reason", "out_of_scope_ideas"}
        self.assertEqual(set(schema["properties"]), fields)
        self.assertEqual(set(schema["required"]), fields)
        properties = schema["properties"]
        for key in ("parent_proposal_id", "perspective", "claim", "reason", "out_of_scope_ideas"):
            with self.subTest(key=key):
                self.assertCountEqual(properties[key]["type"], ["string", "null"])
        self.assertCountEqual(properties["perspective"]["enum"], ["1", "2", "3", "4", "5", "6", "該当なし", None])
        diagnosis = properties["diagnosis"]
        self.assertEqual(set(diagnosis["type"]), {"object", "null"})
        self.assertIs(diagnosis["additionalProperties"], False)
        diagnosis_fields = {"condition", "observed", "reason"}
        self.assertEqual(set(diagnosis["required"]), diagnosis_fields)
        self.assertEqual({key: value.get("type") for key, value in diagnosis["properties"].items()},
                         dict.fromkeys(diagnosis_fields, "string"))

    def test_parse_session_output_validates_all_three_outcomes_and_rejects_malformed(self):
        valid_submit = json.dumps(
            {
                "outcome": "submit",
                "parent_proposal_id": "p0001",
                "perspective": "1",
                "claim": "relax futility guard on non-capture moves",
                "diagnosis": {
                    "condition": "bench depth 9",
                    "observed": "activated 18,420 times across 32 positions",
                    "reason": "guard previously excluded 91% of nodes",
                },
                "reason": None,
                "out_of_scope_ideas": "consider separate mate-search table compaction",
            }
        )
        parsed = session.parse_session_output(valid_submit)
        self.assertEqual(parsed.outcome, "submit")
        self.assertEqual(parsed.parent_proposal_id, "p0001")
        self.assertEqual(parsed.perspective, "1")
        self.assertEqual(parsed.claim, "relax futility guard on non-capture moves")
        assert parsed.diagnosis is not None
        self.assertIn("18,420", parsed.diagnosis.observed)
        self.assertEqual(parsed.out_of_scope_ideas, "consider separate mate-search table compaction")

        valid_none_persp = json.dumps(
            {
                "outcome": "submit",
                "parent_proposal_id": None,
                "perspective": "該当なし",
                "claim": "tighten razor margin",
                "diagnosis": {
                    "condition": "bench depth 9",
                    "observed": "hits=940",
                    "reason": "active at STC depth",
                },
                "reason": None,
                "out_of_scope_ideas": "   ",
            }
        )
        parsed2 = session.parse_session_output(valid_none_persp)
        self.assertEqual(parsed2.perspective, "該当なし")
        self.assertIsNone(parsed2.out_of_scope_ideas)

        valid_persp_6 = json.dumps(
            {
                "outcome": "submit",
                "parent_proposal_id": None,
                "perspective": "6",
                "claim": "keep recent teachers dominant without outcome memorization",
                "diagnosis": {
                    "condition": "10-cycle branch",
                    "observed": "new teacher share=16.7%",
                    "reason": "window cap avoids stale replay domination",
                },
                "reason": None,
                "out_of_scope_ideas": None,
            }
        )
        parsed6 = session.parse_session_output(valid_persp_6)
        self.assertEqual(parsed6.perspective, "6")

        for terminal in ("exhausted", "needs_user"):
            out = session.parse_session_output(
                json.dumps(
                    {
                        "outcome": terminal,
                        "parent_proposal_id": None,
                        "perspective": None,
                        "claim": None,
                        "diagnosis": None,
                        "reason": "no remaining low-risk search ideas within allowed paths",
                    }
                )
            )
            self.assertEqual(out.outcome, terminal)
            self.assertIsNotNone(out.reason)
            self.assertIsNone(out.out_of_scope_ideas)

        for invalid_payload in (
            "not json at all",
            '{"outcome": "unknown", "parent_proposal_id": null, "perspective": null, "claim": null, "diagnosis": null, "reason": "x", "out_of_scope_ideas": null}',
            '{"outcome": "submit", "parent_proposal_id": null, "perspective": "7", "claim": "c", "diagnosis": {"condition": "a", "observed": "1", "reason": "b"}, "reason": null, "out_of_scope_ideas": null}',
            '{"outcome": "submit", "parent_proposal_id": null, "perspective": "1", "claim": "", "diagnosis": {"condition": "a", "observed": "1", "reason": "b"}, "reason": null, "out_of_scope_ideas": null}',
            '{"outcome": "submit", "parent_proposal_id": null, "perspective": "1", "claim": "c", "diagnosis": null, "reason": null, "out_of_scope_ideas": null}',
            '{"outcome": "submit", "parent_proposal_id": "bad id!", "perspective": "1", "claim": "c", "diagnosis": {"condition": "a", "observed": "1", "reason": "b"}, "reason": null, "out_of_scope_ideas": null}',
            '{"outcome": "exhausted", "parent_proposal_id": null, "perspective": null, "claim": null, "diagnosis": null, "reason": "", "out_of_scope_ideas": null}',
            '{"outcome": "needs_user", "parent_proposal_id": null, "perspective": null, "claim": null, "diagnosis": null, "reason": null, "out_of_scope_ideas": null}',
            '{"outcome": "exhausted", "parent_proposal_id": null, "perspective": null, "claim": null, "diagnosis": null, "reason": "done", "out_of_scope_ideas": null, "extra": 1}',
        ):
            with self.subTest(payload=invalid_payload):
                with self.assertRaises(session.SessionOutputError):
                    session.parse_session_output(invalid_payload)

    def test_build_session_prompt_includes_only_five_required_components(self):
        strength = kinds.load_kind_file(Path(__file__).resolve().parent / "kinds" / "strength.toml")
        state = ledger.RunState()
        state.proposals["p0001"] = ledger.Proposal(
            proposal_id="p0001",
            parent_proposal_id=None,
            kind="strength",
            perspective="1",
            claim="previous rejected idea",
            diagnosis=ledger.Diagnosis(condition="bench", observed="10", reason="low"),
            baseline_commit="0" * 40,
            proposal_commit="1" * 40,
            stage="stc",
            status="rejected",
            reason="reject",
        )
        state.proposals["p0002"] = replace(
            state.proposals["p0001"], proposal_id="p0002", kind="speed", claim="unrelated speed idea",
        )
        summary = session.summarize_ledger_for_prompt(state, kind_name="strength")
        self.assertIn("p0001", summary)
        self.assertIn("previous rejected idea", summary)

        perspectives_text = "\n".join(EXPECTED_PERSPECTIVES)
        prompt = session.build_session_prompt(
            kind=strength,
            ledger_summary=summary,
            perspectives_text=perspectives_text,
        )
        parts = [part.partition("\n") for part in prompt.split("## ") if part]
        self.assertEqual(
            [heading for heading, _, _ in parts],
            ["改善の種別", "変更してよいパス", "台帳の要約", "観点一覧", "終わり方"],
        )
        sections = {heading: body.strip() for heading, _, body in parts}
        self.assertIn("strength", sections["改善の種別"])
        self.assertIn("feat", sections["改善の種別"])
        self.assertIn("fix", sections["改善の種別"])
        rules = dict(line.split(": ", 1) for line in sections["変更してよいパス"].splitlines())
        self.assertEqual(set(rules["allowed_paths"].split(", ")), {
            "crates/minase/src/search/alphabeta/", "crates/minase/src/search/params.rs",
        })
        self.assertEqual(rules["excluded_paths"], "crates/minase/src/search/alphabeta/time.rs")
        self.assertIn("crates/minase/src/search/params.rs", rules["forbid_time_params_in"])
        self.assertEqual(sections["台帳の要約"], summary)
        self.assertNotIn("p0002", sections["台帳の要約"])
        self.assertNotIn("unrelated speed idea", sections["台帳の要約"])
        self.assertEqual(sections["観点一覧"].splitlines(), EXPECTED_PERSPECTIVES)
        for expected in ("submit", "exhausted", "needs_user", "該当なし"):
            with self.subTest(expected=expected):
                self.assertIn(expected, sections["終わり方"])

    def test_summarize_training_branches_for_prompt_strips_pairs_and_raw_offer_without_mutating_state(self):
        state = ledger.RunState()
        screening_pairs = [{"pair_number": i, "opening": {"seed": i, "moves": ["7g7f"]}, "score": 0.5} for i in range(1, 5)]
        ranking_pairs = [{"pair_number": i, "opening": {"seed": 100 + i, "moves": ["2g2f"]}, "score": 1.0} for i in range(1, 5)]
        raw_offer = {"id": 999, "dph_total": 0.25, "inet_down": 8000.0, "extra_blob": "x" * 2048}
        state.training_branches["b0006"] = ledger.TrainingBranch(
            branch_id="b0006",
            settings={"replay_buffer_games": 40000, "value_lambda": 0.667},
            generation_seed_offset=10_000_000,
            train_seed_base=3_000_000,
            perspective="2",
            claim="narrower window plus higher lambda",
            diagnosis={"condition": "100 pairs", "observed": "0.551", "reason": "less stale data"},
            verdict="screened",
            reason=None,
            final_network_path="/nas/b0006/model.onnx",
            result={"completed_cycles": 10, "all_cycles_complete": True, "actual_cost_usd": 1.78},
            screening={
                "summary": {
                    "pairs": screening_pairs,
                    "attempted_pairs": 100,
                    "valid_pairs": 99,
                    "discarded_pairs": 1,
                    "engine_failures": 0,
                    "score_rate": 0.5505,
                    "held": False,
                    "hold_reason": None,
                },
                "comparison": {"valid_both": {"pair_count": 99, "mean": 0.4394, "lower": 0.3586, "upper": 0.5177}},
            },
            ranking={
                "summary": {
                    "pairs": ranking_pairs,
                    "attempted_pairs": 400,
                    "valid_pairs": 399,
                    "discarded_pairs": 1,
                    "engine_failures": 0,
                    "score_rate": 0.54,
                    "held": False,
                    "hold_reason": None,
                },
                "comparison": {"valid_both": {"pair_count": 399, "mean": 0.38, "lower": 0.33, "upper": 0.43}},
            },
            rental={
                "backend": "vast",
                "gpu": "RTX 5080",
                "phase": "destroyed",
                "actual_cost_usd": 1.78,
                "offer": raw_offer,
            },
        )
        summary_text = session.summarize_training_branches_for_prompt(state)
        parsed = json.loads(summary_text)
        self.assertEqual(set(parsed.keys()), {"b0006"})
        entry = parsed["b0006"]
        self.assertEqual(entry["settings"], {"replay_buffer_games": 40000, "value_lambda": 0.667})
        self.assertEqual(entry["claim"], "narrower window plus higher lambda")
        self.assertEqual(entry["verdict"], "screened")
        self.assertEqual(entry["screening"]["summary"]["score_rate"], 0.5505)
        self.assertEqual(entry["screening"]["comparison"]["valid_both"]["mean"], 0.4394)
        self.assertNotIn("pairs", entry["screening"]["summary"])
        self.assertEqual(entry["ranking"]["summary"]["score_rate"], 0.54)
        self.assertNotIn("pairs", entry["ranking"]["summary"])
        self.assertEqual(entry["rental"]["gpu"], "RTX 5080")
        self.assertEqual(entry["rental"]["actual_cost_usd"], 1.78)
        self.assertNotIn("offer", entry["rental"])
        self.assertNotIn("extra_blob", summary_text)
        # Original state must not be mutated in place.
        self.assertEqual(state.training_branches["b0006"].screening["summary"]["pairs"], screening_pairs)
        self.assertEqual(state.training_branches["b0006"].ranking["summary"]["pairs"], ranking_pairs)
        self.assertEqual(state.training_branches["b0006"].rental["offer"], raw_offer)

        # Non-dict malformed evaluation/rental fields must fail fast instead of passing through silently.
        for bad_kwargs in (
            {"screening": "not-a-dict"},
            {"screening": {"summary": "not-a-dict"}},
            {"rental": "not-a-dict"},
        ):
            with self.subTest(bad_kwargs=bad_kwargs):
                bad_state = ledger.RunState()
                bad_state.training_branches["b0001"] = ledger.TrainingBranch(
                    branch_id="b0001", settings={}, generation_seed_offset=1, train_seed_base=1, **bad_kwargs,
                )
                with self.assertRaises(TypeError):
                    session.summarize_training_branches_for_prompt(bad_state)


class SessionExecutionAndRunnerIntegrationTests(unittest.TestCase):
    def _setup_env(self, root: Path) -> tuple[Path, str, Path, dict[str, str]]:
        repo, base = _init_repo_for_phase2(root)
        bin_dir = root / "fake-bin"
        bin_dir.mkdir()
        eval_file = root / "eval.bin"
        eval_file.write_bytes(b"phase2-eval-weights")
        eval_sha = hashlib.sha256(eval_file.read_bytes()).hexdigest()
        sysfs_cpus = root / "cpu_core_cpus"
        sysfs_cpus.write_text("0-15\n")
        state_file = root / "fake_state.json"
        state_file.write_text(
            json.dumps(
                {
                    "calls": [],
                    "omp_queue": [],
                    "stopped_units": [],
                    "spawn_detached_sleeper": False,
                    "tamper_ledger_path": None,
                }
            )
        )

        # Fake `compute`
        compute_bin = bin_dir / "compute"
        compute_bin.write_text(
            f"#!{sys.executable}\n"
            "import os, sys\n"
            "args = sys.argv[1:]\n"
            "if args and args[0] == '--': args = args[1:]\n"
            "os.execvp(args[0], args)\n"
        )
        compute_bin.chmod(0o755)

        # Fake `systemd-run`: records unit name and runs command, tracking unit PID file for fake `systemctl`
        systemd_run_bin = bin_dir / "systemd-run"
        systemd_run_bin.write_text(
            f"#!{sys.executable}\n"
            "import json, os, pathlib, subprocess, sys\n"
            f"st_path = pathlib.Path({str(state_file)!r})\n"
            f"units_dir = pathlib.Path({str(root / 'units')!r})\n"
            "units_dir.mkdir(parents=True, exist_ok=True)\n"
            "args = sys.argv[1:]\n"
            "data = json.loads(st_path.read_text())\n"
            "data['calls'].append(['systemd-run', *args])\n"
            "st_path.write_text(json.dumps(data))\n"
            "assert '--user' in args and '--scope' in args, args\n"
            "assert any(a == '--slice=compute.slice' or (a == '--slice' and 'compute.slice' in args) for a in args), args\n"
            "unit = None\n"
            "for i, a in enumerate(args):\n"
            "    if a.startswith('--unit='):\n"
            "        unit = a.split('=', 1)[1]\n"
            "    elif a == '--unit':\n"
            "        unit = args[i + 1]\n"
            "assert unit, f'missing --unit in {args}'\n"
            "sep = args.index('--')\n"
            "cmd = args[sep + 1:]\n"
            "unit_name = unit if unit.endswith('.scope') else unit + '.scope'\n"
            "env = {**os.environ, 'FAKE_SYSTEMD_UNIT_FILE': str(units_dir / unit_name)}\n"
            "res = subprocess.run(cmd, env=env)\n"
            "sys.exit(res.returncode)\n"
        )
        systemd_run_bin.chmod(0o755)

        # Fake `systemctl`: only kills leftover PIDs on `kill` or `stop`, recording per-unit actions
        systemctl_bin = bin_dir / "systemctl"
        systemctl_bin.write_text(
            f"#!{sys.executable}\n"
            "import json, os, pathlib, signal, sys\n"
            f"st_path = pathlib.Path({str(state_file)!r})\n"
            f"units_dir = pathlib.Path({str(root / 'units')!r})\n"
            "args = sys.argv[1:]\n"
            "data = json.loads(st_path.read_text())\n"
            "data['calls'].append(['systemctl', *args])\n"
            "is_kill_or_stop = any(a in ('kill', 'stop') for a in args)\n"
            "for a in args:\n"
            "    if a.endswith('.scope') and is_kill_or_stop:\n"
            "        if a not in data['stopped_units']:\n"
            "            data['stopped_units'].append(a)\n"
            "        uf = units_dir / a\n"
            "        if uf.exists():\n"
            "            for line in uf.read_text().splitlines():\n"
            "                if line.strip().isdigit():\n"
            "                    try:\n"
            "                        os.kill(int(line.strip()), signal.SIGKILL)\n"
            "                    except ProcessLookupError:\n"
            "                        pass\n"
            "st_path.write_text(json.dumps(data))\n"
            "sys.exit(0)\n"
        )
        systemctl_bin.chmod(0o755)

        # Fake `omp`: validates `-p`, `--output-schema`, `--max-time`, `--max-cost`, writes real omp JSONL cost format
        omp_bin = bin_dir / "omp"
        omp_bin.write_text(
            f"#!{sys.executable}\n"
            "import json, os, pathlib, subprocess, sys\n"
            f"st_path = pathlib.Path({str(state_file)!r})\n"
            "args = sys.argv[1:]\n"
            "data = json.loads(st_path.read_text())\n"
            "for prev_pid in data.get('detached_sleeper_pids', []):\n"
            "    try:\n"
            "        stat_txt = pathlib.Path(f'/proc/{prev_pid}/stat').read_text()\n"
            "        if ') Z ' not in stat_txt:\n"
            "            raise AssertionError(f'previous session sleeper {prev_pid} still alive!')\n"
            "    except FileNotFoundError:\n"
            "        pass\n"
            "data['calls'].append(['omp', *args])\n"
            "data.setdefault('omp_prompts', []).append(sys.stdin.read())\n"
            "assert '-p' in args or '--print' in args, args\n"
            "def flag_val(name):\n"
            "    for i, a in enumerate(args):\n"
            "        if a.startswith(name + '='):\n"
            "            return a.split('=', 1)[1]\n"
            "        if a == name:\n"
            "            return args[i + 1]\n"
            "    raise AssertionError(f'missing {name} in {args}')\n"
            "schema_file = pathlib.Path(flag_val('--output-schema'))\n"
            "assert schema_file.is_file(), schema_file\n"
            "max_time = float(flag_val('--max-time'))\n"
            "max_cost = float(flag_val('--max-cost'))\n"
            "data.setdefault('observed_limits', []).append({'max_time': max_time, 'max_cost': max_cost})\n"
            "cwd = pathlib.Path(flag_val('--cwd')) if any(a == '--cwd' or a.startswith('--cwd=') for a in args) else pathlib.Path.cwd()\n"
            "session_dir = pathlib.Path(flag_val('--session-dir')) if any(a == '--session-dir' or a.startswith('--session-dir=') for a in args) else None\n"
            "if data.get('spawn_detached_sleeper'):\n"
            "    proc = subprocess.Popen([sys.executable, '-c', 'import time; time.sleep(60)'], start_new_session=True)\n"
            "    uf = os.environ.get('FAKE_SYSTEMD_UNIT_FILE')\n"
            "    if uf:\n"
            "        with open(uf, 'a') as f:\n"
            "            f.write(f'{proc.pid}\\n')\n"
            "    data.setdefault('detached_sleeper_pids', []).append(proc.pid)\n"
            "if data.get('tamper_ledger_path'):\n"
            "    lp = pathlib.Path(data['tamper_ledger_path'])\n"
            "    lp.write_text(lp.read_text() + 'CORRUPTED_NON_JSON_PARTIAL_LINE')\n"
            "step = data['omp_queue'].pop(0)\n"
            "st_path.write_text(json.dumps(data))\n"
            "if step.get('signal_session_when_ready'):\n"
            "    import signal\n"
            "    os.kill(int(os.environ['MINASE_TEST_SESSION_PID']), signal.SIGTERM)\n"
            "    signal.pause()\n"
            "if step.get('wait_for_session_stop'):\n"
            "    import signal\n"
            "    (session_dir / 'ready').touch()\n"
            "    signal.alarm(2)\n"
            "    signal.pause()\n"
            "if session_dir is not None and 'cost_usd' in step:\n"
            "    session_dir.mkdir(parents=True, exist_ok=True)\n"
            "    row = {'type': 'message', 'message': {'role': 'assistant', 'usage': {'cost': {'total': step['cost_usd']}}}}\n"
            "    (session_dir / 'session.jsonl').write_text(json.dumps(row) + '\\n')\n"
            "if step.get('make_commit'):\n"
            "    target = cwd / step['file']\n"
            "    target.write_text(step['content'])\n"
            "    env = {**os.environ, 'GIT_CONFIG_GLOBAL': '/dev/null', 'GIT_CONFIG_NOSYSTEM': '1',\n"
            "           'GIT_AUTHOR_NAME': 'Omp', 'GIT_AUTHOR_EMAIL': 'omp@example.com',\n"
            "           'GIT_COMMITTER_NAME': 'Omp', 'GIT_COMMITTER_EMAIL': 'omp@example.com'}\n"
            "    subprocess.run(['git', '-C', str(cwd), 'add', step['file']], check=True, env=env, capture_output=True)\n"
            "    subprocess.run(['git', '-C', str(cwd), 'commit', '-m', step['subject']], check=True, env=env, capture_output=True)\n"
            "if step.get('move_branch'):\n"
            "    subprocess.run(['git', '-C', str(cwd), 'branch', '-f', step['move_branch'], 'HEAD'], check=True, capture_output=True)\n"
            "sys.stdout.write(step.get('stdout', ''))\n"
            "sys.stderr.write(step.get('stderr', ''))\n"
            "sys.exit(step.get('code', 0))\n"
        )
        omp_bin.chmod(0o755)

        # Fake `minase` and `cargo`
        fake_minase = root / "fake_minase.py"
        fake_minase.write_text(
            f"#!{sys.executable}\n"
            "import json, os, pathlib, sys\n"
            f"eval_sha = {eval_sha!r}\n"
            "args = sys.argv[1:]\n"
            "if args == ['--protocol', 'usi']:\n"
            "    _ = sys.stdin.read()\n"
            "    print('option name Threads type spin default 1 min 1 max 256')\n"
            "    print('option name USI_Hash type spin default 256 min 1 max 131072')\n"
            "    print('usiok')\n"
            "    sys.exit(0)\n"
            "is_resume = '--resume' in args\n"
            "run_dir = pathlib.Path(args[args.index('--resume' if is_resume else '--run-dir') + 1])\n"
            "(run_dir / 'pairs').mkdir(parents=True, exist_ok=True)\n"
            "seed = int(args[args.index('--seed') + 1]) if not is_resume else json.loads((run_dir / 'manifest.json').read_text())['seed']\n"
            "if 'elo' in args:\n"
            "    pairs = int(args[args.index('--pairs') + 1])\n"
            "    cand = args[args.index('--candidate') + 1].removeprefix('commit:')\n"
            "    base = args[args.index('--baseline') + 1].removeprefix('cecp:')\n"
            "    cand_opt = [o.split('=', 1) for i, a in enumerate(args) if a == '--candidate-option' for o in [args[i + 1]]]\n"
            "    rules = args[args.index('--rules') + 1] if '--rules' in args else 'hachu'\n"
            "    conc = int(args[args.index('--concurrency') + 1])\n"
            "    (run_dir / 'manifest.json').write_text(json.dumps({\n"
            "        'format_version': 9, 'ponder': False,\n"
            "        'candidate': {'identity': {'kind': 'commit', 'hash': cand, 'sha256': 'c'*64, 'args': [], 'working_directory': os.getcwd()},\n"
            "                      'limit': {'kind': 'time', 'base_ms': 937, 'increment_ms': 16, 'byoyomi_ms': 0},\n"
            "                      'options': cand_opt, 'network_sha256': eval_sha},\n"
            "        'baseline': {'identity': {'kind': 'command', 'program': base, 'args': [], 'protocol': 'cecp', 'working_directory': os.getcwd()},\n"
            "                     'limit': {'kind': 'time', 'base_ms': 60000, 'increment_ms': 1000, 'byoyomi_ms': 0},\n"
            "                     'options': [], 'network_sha256': None},\n"
            "        'rules_source': rules, 'canonical_rules': 'lion-counter:unconditional-non-lion+per-step-protection+promotion:standard+deferred-pawn-last-rank-only+forced-last-rank-promotion+repetition:forbid-any+exhaustion:none+royal-capture-only',\n"
            "        'mode': {'kind': 'elo'},\n"
            "        'seed': seed, 'max_ply': 4096, 'response_timeout_secs': 120,\n"
            "        'engine_threads': {'candidate': 1, 'baseline': None},\n"
            "        'hash_mb': {'candidate': 256, 'baseline': 256}, 'concurrency': conc,\n"
            "    }))\n"
            "    (run_dir / 'invocations.json').write_text(json.dumps([{'target_pairs': pairs}]))\n"
            "    g = {'candidate_color': 'black', 'candidate_seed': 1, 'baseline_seed': 2, 'wall_time_ns': 1000000,\n"
            "         'candidate_cpu_time_ns': 1000000, 'baseline_cpu_time_ns': 1000000,\n"
            "         'candidate_peak_rss_bytes': 10000000, 'baseline_peak_rss_bytes': 10000000,\n"
            "         'turns': [], 'termination': {'kind': 'adjudicated_win', 'winner': 'black', 'reason': 'RoyalExtinction'}}\n"
            "    for i in range(1, pairs + 1):\n"
            "        (run_dir / 'pairs' / f'{i:020d}.json').write_text(json.dumps({'pair_number': i, 'pair_seed': seed + i, 'opening': {'seed': seed + i, 'moves': []}, 'category': 4, 'games': [g, {**g, 'candidate_color': 'white', 'termination': {**g['termination'], 'winner': 'white'}}]}))\n"
            "    (run_dir / 'summary.json').write_text(json.dumps({'active_wall_time_ns': 1000000000, 'interrupted': False, 'invocation_active': False}))\n"
            "    sys.exit(0)\n"
            "if not is_resume:\n"
            "    cand = args[args.index('--candidate') + 1].removeprefix('commit:')\n"
            "    base = args[args.index('--baseline') + 1].removeprefix('commit:')\n"
            "    conc = int(args[args.index('--concurrency') + 1])\n"
            "    (run_dir / 'manifest.json').write_text(json.dumps({\n"
            "        'format_version': 9, 'ponder': False,\n"
            "        'candidate': {'identity': {'kind': 'commit', 'hash': cand, 'sha256': 'c'*64, 'args': [], 'working_directory': os.getcwd()},\n"
            "                      'limit': {'kind': 'time', 'base_ms': 10000, 'increment_ms': 100, 'byoyomi_ms': 0},\n"
            "                      'options': [['EvalFile', 'eval.bin']], 'network_sha256': eval_sha},\n"
            "        'baseline': {'identity': {'kind': 'commit', 'hash': base, 'sha256': 'b'*64, 'args': [], 'working_directory': os.getcwd()},\n"
            "                     'limit': {'kind': 'time', 'base_ms': 10000, 'increment_ms': 100, 'byoyomi_ms': 0},\n"
            "                     'options': [['EvalFile', 'eval.bin']], 'network_sha256': eval_sha},\n"
            "        'rules_source': 'JCSA', 'canonical_rules': 'lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard',\n"
            "        'mode': {'kind': 'gsprt', 'h0_elo': 0.0, 'h1_elo': 10.0, 'alpha': 0.05, 'beta': 0.05},\n"
            "        'seed': seed, 'max_ply': 4096, 'response_timeout_secs': 120,\n"
            "        'engine_threads': {'candidate': 1, 'baseline': 1},\n"
            "        'hash_mb': {'candidate': 256, 'baseline': 256}, 'concurrency': conc,\n"
            "    }))\n"
            "(run_dir / 'invocations.json').write_text(json.dumps([{'runner': {'version': '0.1.0', 'sha256': 'f'*64},\n"
            "    'cpu': {'model': 'FakeCPU', 'physical_cores': 20, 'logical_cores': 28, 'physical_memory_bytes': 64000000000}, 'target_pairs': 3000}]))\n"
            "g = {'candidate_color': 'black', 'candidate_seed': 1, 'baseline_seed': 2, 'wall_time_ns': 1000000,\n"
            "     'candidate_cpu_time_ns': 1000000, 'baseline_cpu_time_ns': 1000000,\n"
            "     'candidate_peak_rss_bytes': 10000000, 'baseline_peak_rss_bytes': 10000000,\n"
            "     'turns': [], 'termination': {'kind': 'adjudicated_win', 'winner': 'black', 'reason': 'RoyalExtinction'}}\n"
            "(run_dir / 'pairs/00000000000000000001.json').write_text(json.dumps({'pair_number': 1, 'pair_seed': 1, 'opening': {'seed': 1, 'moves': []}, 'category': 4, 'games': [g, {**g, 'candidate_color': 'white'}]}))\n"
            "(run_dir / 'summary.json').write_text(json.dumps({'active_wall_time_ns': 1000000000, 'interrupted': False, 'invocation_active': False}))\n"
            "print(f'seed: {seed}')\n"
            "print('summary: mode=gsprt pairs=1 valid_pairs=1 discarded_pairs=0')\n"
            "print('pentanomial: [0, 0, 0, 0, 1]')\n"
            "print('llr: 2.9800000000')\n"
            "print('decision: H1')\n"
            "print('engine_failures: illegal_moves=0 crashes=0 timeouts=0 time_forfeits=0 rejected_moves=0')\n"
            "print('elapsed: 1.000000 s')\n"
        )
        fake_minase.chmod(0o755)

        cargo_bin = bin_dir / "cargo"
        cargo_bin.write_text(
            f"#!{sys.executable}\n"
            "import os, pathlib, shutil, sys\n"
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

        for tool in ("cargo-nextest", "hachu", "clock-python"):
            p = bin_dir / tool
            p.write_text(f"#!{sys.executable}\nimport sys\nsys.exit(0)\n")
            p.chmod(0o755)

        ps_bin = bin_dir / "ps"
        ps_bin.write_text(
            f"#!{sys.executable}\n"
            "import json, os, pathlib\n"
            f"st_path = pathlib.Path({str(state_file)!r})\n"
            "data = json.loads(st_path.read_text())\n"
            "for line in data.get('fake_ps_lines', [f'{os.getpid()} python3 loop.py']):\n"
            "    print(line)\n"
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

    @staticmethod
    def _start_args(repo, data_loop, meta, name):
        return [
            "start", "--name", name, "--deadline", "2099-01-01T00:00:00+00:00",
            "--workstation-budget-hours", "10", "--bench-cpu", "2",
            "--colab-budget-cu", "0", "--vast-budget-usd", "0",
            "--external-rl3-spent-usd", "0", "--session-budget-usd", "5",
            "--eval-file", meta["eval_file"], "--hachu-bin", meta["hachu_bin"], "--repo-root", str(repo),
            "--data-loop-dir", str(data_loop), "--clock-python", meta["clock_python"],
            "--sysfs-cpus-path", meta["sysfs_cpus"],
        ]

    def test_start_rejects_missing_perspectives(self):
        with tempfile.TemporaryDirectory() as tmp:
            repo, _, data_loop, meta = self._setup_env(Path(tmp))
            old_path = os.environ["PATH"]
            os.environ["PATH"] = meta["bin_dir"] + os.pathsep + old_path
            try:
                (repo / "scripts/loop/perspectives.md").unlink()
                self.assertNotEqual(loop.main(self._start_args(repo, data_loop, meta, "r-no-persp")), 0)
                self.assertFalse((data_loop / "r-no-persp").exists())
            finally:
                os.environ["PATH"] = old_path

    @contextmanager
    def _started_run_with_two_session_responses(self, *, replace_perspectives=False, spawn_sleeper=False):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            repo, _, data_loop, meta = self._setup_env(root)
            old_path = os.environ["PATH"]
            os.environ["PATH"] = meta["bin_dir"] + os.pathsep + old_path
            try:
                self.assertEqual(loop.main(self._start_args(repo, data_loop, meta, "r-copy-persp")), 0)
                if replace_perspectives:
                    (repo / "scripts/loop/perspectives.md").write_text("1. 書き換えられた観点（読まれてはならない）\n")
                st_path = Path(meta["state_file"])
                data = json.loads(st_path.read_text())
                data["spawn_detached_sleeper"] = spawn_sleeper
                data["omp_queue"] = [
                    {
                        "code": 0,
                        "cost_usd": 0.4,
                        "make_commit": True,
                        "file": "crates/minase/src/search/alphabeta/search.rs",
                        "content": SAMPLE_SEARCH_RS.replace("80", "85"),
                        "subject": "feat(search): session proposal 1",
                        "stdout": json.dumps(
                            {
                                "outcome": "submit",
                                "parent_proposal_id": None,
                                "perspective": "1",
                                "claim": "increase futility multiplier",
                                "diagnosis": {
                                    "condition": "bench depth 9",
                                    "observed": "1,420 activations",
                                    "reason": "active in STC",
                                },
                                "reason": None,
                                "out_of_scope_ideas": "future memory idea",
                            }
                        ),
                    },
                    {
                        "code": 0,
                        "cost_usd": 0.2,
                        "stdout": json.dumps(
                            {
                                "outcome": "exhausted",
                                "parent_proposal_id": None,
                                "perspective": None,
                                "claim": None,
                                "diagnosis": None,
                                "reason": "all ideas tried",
                                "out_of_scope_ideas": None,
                            }
                        ),
                    },
                ]
                st_path.write_text(json.dumps(data))

                lr = runner.LoopRunner.load(repo_root=repo, data_loop_dir=data_loop, name="r-copy-persp")
                lr.run()

                yield lr, repo, json.loads(st_path.read_text())
            finally:
                os.environ["PATH"] = old_path

    def test_session_reads_copied_perspectives_after_source_changes(self):
        with self._started_run_with_two_session_responses(replace_perspectives=True) as (_, _, after):
            omp_calls = [c for c in after["calls"] if c[0] == "omp"]
            self.assertEqual(len(omp_calls), 2)
            self.assertEqual(len(after["omp_prompts"]), 2)
            prompt_text = after["omp_prompts"][0]
            self.assertNotIn("書き換えられた観点", prompt_text)
            for perspective in EXPECTED_PERSPECTIVES:
                with self.subTest(perspective=perspective):
                    self.assertIn(perspective, prompt_text)
                    self.assertNotIn(perspective, " ".join(omp_calls[0]))

    def test_session_scope_stops_detached_children(self):
        with self._started_run_with_two_session_responses(spawn_sleeper=True) as (_, _, after):
            pids = after["detached_sleeper_pids"]
            self.assertEqual(len(pids), 2)
            for pid in pids:
                with self.subTest(pid=pid):
                    try:
                        descriptor = os.pidfd_open(pid)
                    except ProcessLookupError:
                        continue  # Already reaped.
                    try:
                        poller = select.poll()
                        poller.register(descriptor, select.POLLIN)
                        exited = poller.poll(1000)
                        if not exited:
                            try:
                                signal.pidfd_send_signal(descriptor, signal.SIGKILL)
                            except ProcessLookupError:
                                pass
                        self.assertTrue(exited, f"session child {pid} did not exit")
                    finally:
                        os.close(descriptor)
            self.assertGreaterEqual(len(after["stopped_units"]), 2)

    def test_session_persists_submitted_proposal_ref_and_cleans_worktree(self):
        with self._started_run_with_two_session_responses() as (lr, repo, _):
            derived = lr.run_ledger.derive_state()
            proposal = derived.proposals["p0001"]
            self.assertEqual(
                _git(repo, "for-each-ref", "--format=%(objectname)", "refs/loop/r-copy-persp/proposals/p0001"),
                proposal.proposal_commit,
            )
            self.assertNotEqual(proposal.proposal_commit, proposal.baseline_commit)
            self.assertEqual(list(lr.directory.glob("session-*")), [])
            self.assertEqual(proposal.status, "adopted")
            self.assertIn("strength", derived.exhausted_kinds)
            self.assertEqual(derived.run_status, "completed")
            self.assertAlmostEqual(derived.session_cost_usd, 0.6)
            self.assertIn("future memory idea", [row["out_of_scope_ideas"] for row in derived.out_of_scope_ideas])

    @contextmanager
    def _session_test_env(self, root):
        repo, _, data_loop, meta = self._setup_env(root)
        old_path = os.environ["PATH"]
        os.environ["PATH"] = meta["bin_dir"] + os.pathsep + old_path
        try:
            yield repo, data_loop, meta, Path(meta["state_file"])
        finally:
            os.environ["PATH"] = old_path

    def test_invalid_output_and_missing_commit_disable_kind_without_measurement(self):
        with tempfile.TemporaryDirectory() as tmp:
            with self._session_test_env(Path(tmp)) as (repo, data_loop, meta, st_path):
                self.assertEqual(
                    loop.main(
                        [
                            "start",
                            "--name",
                            "r-fail2",
                            "--deadline",
                            "2099-01-01T00:00:00+00:00",
                            "--workstation-budget-hours",
                            "10",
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
                data = json.loads(st_path.read_text())
                data["omp_queue"] = [
                    # Exit 0 with malformed non-schema stdout ("検証": 型に合わない終わり方をしたセッション)
                    {"code": 0, "cost_usd": 0.15, "stdout": '{"unexpected": "shape"}'},
                    {
                        # Valid JSON "submit" but agent forgot to make any git commit -> counts as 2nd failure!
                        "code": 0,
                        "cost_usd": 0.10,
                        "make_commit": False,
                        "stdout": json.dumps(
                            {
                                "outcome": "submit",
                                "parent_proposal_id": None,
                                "perspective": "1",
                                "claim": "forgot commit",
                                "diagnosis": {"condition": "bench", "observed": "10", "reason": "ok"},
                                "reason": None,
                                "out_of_scope_ideas": None,
                            }
                        ),
                    },
                ]
                st_path.write_text(json.dumps(data))

                lr_fail = runner.LoopRunner.load(repo_root=repo, data_loop_dir=data_loop, name="r-fail2")
                lr_fail.run()
                st_fail = lr_fail.run_ledger.derive_state()
                self.assertIn("strength", st_fail.disabled_kinds)
                self.assertEqual(st_fail.proposals, {})
                self.assertEqual(st_fail.run_status, "completed")
                failures = [event for event in lr_fail.run_ledger.read_events()
                            if event["event_type"] == "session_finished" and event["outcome"] == "failed"]
                self.assertEqual(len(failures), 2)
                self.assertTrue(failures[0].get("reason"), failures[0])
                self.assertIn("commit", failures[1].get("reason") or "")
                self.assertEqual(st_fail.pending_match_intents, {})
                self.assertEqual(list((lr_fail.directory / "matches").glob("*")), [])

    def test_needs_user_session_transitions_run_to_needs_investigation(self):
        with tempfile.TemporaryDirectory() as tmp:
            with self._session_test_env(Path(tmp)) as (repo, data_loop, meta, st_path):
                self.assertEqual(
                    loop.main(
                        [
                            "start",
                            "--name",
                            "r-needs-user",
                            "--deadline",
                            "2099-01-01T00:00:00+00:00",
                            "--workstation-budget-hours",
                            "10",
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
                data = json.loads(st_path.read_text())
                data["omp_queue"] = [
                    {
                        "code": 0,
                        "cost_usd": 0.05,
                        "stdout": json.dumps(
                            {
                                "outcome": "needs_user",
                                "parent_proposal_id": None,
                                "perspective": None,
                                "claim": None,
                                "diagnosis": None,
                                "reason": "ambiguous invariant in search stack",
                                "out_of_scope_ideas": None,
                            }
                        ),
                    }
                ]
                st_path.write_text(json.dumps(data))

                lr_nu = runner.LoopRunner.load(repo_root=repo, data_loop_dir=data_loop, name="r-needs-user")
                lr_nu.run()
                self.assertEqual(lr_nu.run_ledger.derive_state().run_status, "needs_investigation")

    def test_session_tampering_with_ledger_preserves_evidence_and_stops_run(self):
        with tempfile.TemporaryDirectory() as tmp:
            with self._session_test_env(Path(tmp)) as (repo, data_loop, meta, st_path):
                self.assertEqual(
                    loop.main(
                        [
                            "start",
                            "--name",
                            "r-tamper",
                            "--deadline",
                            "2099-01-01T00:00:00+00:00",
                            "--workstation-budget-hours",
                            "10",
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
                data = json.loads(st_path.read_text())
                data["tamper_ledger_path"] = str(data_loop / "r-tamper" / "ledger.jsonl")
                data["omp_queue"] = [
                    {
                        "code": 0,
                        "cost_usd": 0.05,
                        "stdout": json.dumps(
                            {
                                "outcome": "exhausted",
                                "parent_proposal_id": None,
                                "perspective": None,
                                "claim": None,
                                "diagnosis": None,
                                "reason": "done",
                                "out_of_scope_ideas": None,
                            }
                        ),
                    }
                ]
                st_path.write_text(json.dumps(data))

                lr_tamper = runner.LoopRunner.load(repo_root=repo, data_loop_dir=data_loop, name="r-tamper")
                lr_tamper.run()
                # Even when tampering left non-JSON garbage in ledger.jsonl, derive_state() & status() must report needs_investigation
                # and preserve the tampered file as ledger.jsonl.tampered!
                tampered_state = lr_tamper.run_ledger.derive_state()
                self.assertEqual(tampered_state.run_status, "needs_investigation")
                self.assertIn("checksum", (tampered_state.status_reason or "").lower())
                self.assertTrue((data_loop / "r-tamper" / "ledger.jsonl.tampered").is_file())
                self.assertEqual(lr_tamper.status()["status"], "needs_investigation")

    def test_session_recovery_charges_incurred_cost_and_caps_next_session_without_spending_measurement_time(self):
        with tempfile.TemporaryDirectory() as tmp:
            with self._session_test_env(Path(tmp)) as (repo, data_loop, meta, st_path):
                self.assertEqual(
                    loop.main(
                        [
                            "start",
                            "--name",
                            "r-sbudget",
                            "--deadline",
                            "2099-01-01T00:00:00+00:00",
                            "--workstation-budget-hours",
                            "10",
                            "--bench-cpu",
                            "2",
                            "--colab-budget-cu",
                            "0",
                            "--vast-budget-usd",
                            "0",
                            "--external-rl3-spent-usd",
                            "0",
                            "--session-budget-usd",
                            "0.5",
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
                lr_sb = runner.LoopRunner.load(repo_root=repo, data_loop_dir=data_loop, name="r-sbudget")
                parent_commit = _git(repo, "rev-parse", "refs/heads/loop/r-sbudget")
                # Simulate crashed session with 0.2 USD cleanly flushed in its session.jsonl
                crash_sdir = data_loop / "r-sbudget" / "sessions" / "crashed1"
                crash_sdir.mkdir(parents=True)
                (crash_sdir / "session.jsonl").write_text(
                    json.dumps({"type": "message", "message": {"role": "assistant", "usage": {"cost": {"total": 0.2}}}})
                    + "\n"
                )
                lr_sb.run_ledger.append(
                    {
                        "event_type": "intent_session_start",
                        "session_id": "crashed1",
                        "kind": "strength",
                        "scope": "minase-loop-crashed1.scope",
                        "worktree": str(data_loop / "r-sbudget" / "session-crashed1"),
                        "session_dir": str(crash_sdir),
                        "parent": parent_commit,
                        "branch_heads": {"refs/heads/loop/r-sbudget": parent_commit},
                    }
                )
                data = json.loads(st_path.read_text())
                data["tamper_ledger_path"] = None
                data["observed_limits"] = []
                data["omp_queue"] = [
                    {
                        "code": 0,
                        "cost_usd": 0.3,
                        "stdout": json.dumps(
                            {
                                "outcome": "exhausted",
                                "parent_proposal_id": None,
                                "perspective": None,
                                "claim": None,
                                "diagnosis": None,
                                "reason": "done",
                                "out_of_scope_ideas": None,
                            }
                        ),
                    }
                ]
                st_path.write_text(json.dumps(data))

                lr_sb.run()
                after_sb = json.loads(st_path.read_text())
                self.assertIn("minase-loop-crashed1.scope", after_sb["stopped_units"])
                # Remaining budget after 0.2 crashed session was 0.3 -> --max-cost clamped to 0.3 (< default 2.0)!
                self.assertAlmostEqual(after_sb["observed_limits"][0]["max_cost"], 0.3)
                self.assertAlmostEqual(lr_sb.run_ledger.derive_state().session_cost_usd, 0.5)
                # Session time does NOT consume measurement workstation_budget_hours!
                self.assertAlmostEqual(lr_sb.status()["remaining_workstation_hours"], 10.0)

    def test_unverified_session_cost_stops_run_and_finish_reconciles_pending_session(self):
        with tempfile.TemporaryDirectory() as tmp:
            with self._session_test_env(Path(tmp)) as (repo, data_loop, meta, st_path):
                self.assertEqual(
                    loop.main(
                        [
                            "start",
                            "--name",
                            "r-nocost",
                            "--deadline",
                            "2099-01-01T00:00:00+00:00",
                            "--workstation-budget-hours",
                            "10",
                            "--bench-cpu",
                            "2",
                            "--colab-budget-cu",
                            "0",
                            "--vast-budget-usd",
                            "0",
                            "--external-rl3-spent-usd",
                            "0",
                            "--session-budget-usd",
                            "5.0",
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
                data = json.loads(st_path.read_text())
                data["omp_queue"] = [
                    {
                        "code": 0,
                        # No cost_usd written!
                        "stdout": json.dumps(
                            {
                                "outcome": "exhausted",
                                "parent_proposal_id": None,
                                "perspective": None,
                                "claim": None,
                                "diagnosis": None,
                                "reason": "done",
                                "out_of_scope_ideas": None,
                            }
                        ),
                    }
                ]
                st_path.write_text(json.dumps(data))
                lr_nc = runner.LoopRunner.load(repo_root=repo, data_loop_dir=data_loop, name="r-nocost")
                lr_nc.run()
                self.assertEqual(lr_nc.run_ledger.derive_state().run_status, "needs_investigation")
                # Also verify `finish()` reconciles any pending_session_intents before completing!
                nc_parent = _git(repo, "rev-parse", "refs/heads/loop/r-nocost")
                nc_sdir = data_loop / "r-nocost" / "sessions" / "crashedfin"
                nc_sdir.mkdir(parents=True)
                (nc_sdir / "session.jsonl").write_text(
                    json.dumps({"type": "message", "message": {"role": "assistant", "usage": {"cost": {"total": 0.12}}}})
                    + "\n"
                )
                lr_nc.run_ledger.append(
                    {
                        "event_type": "intent_session_start",
                        "session_id": "crashedfin",
                        "kind": "strength",
                        "scope": "minase-loop-crashedfin.scope",
                        "worktree": str(data_loop / "r-nocost" / "session-crashedfin"),
                        "session_dir": str(nc_sdir),
                        "parent": nc_parent,
                        "branch_heads": {"refs/heads/loop/r-nocost": nc_parent},
                    }
                )
                lr_nc.finish()
                self.assertEqual(lr_nc.run_ledger.derive_state().pending_session_intents, {})
                self.assertAlmostEqual(lr_nc.run_ledger.derive_state().session_cost_usd, 0.12)
                self.assertIn("minase-loop-crashedfin.scope", json.loads(st_path.read_text())["stopped_units"])

    def test_extend_adds_session_budget_to_interrupted_run(self):
        with tempfile.TemporaryDirectory() as tmp:
            with self._session_test_env(Path(tmp)) as (repo, data_loop, meta, _):
                self.assertEqual(
                    loop.main(
                        [
                            "start",
                            "--name",
                            "r-sext",
                            "--deadline",
                            "2099-01-01T00:00:00+00:00",
                            "--workstation-budget-hours",
                            "10",
                            "--bench-cpu",
                            "2",
                            "--colab-budget-cu",
                            "0",
                            "--vast-budget-usd",
                            "0",
                            "--external-rl3-spent-usd",
                            "0",
                            "--session-budget-usd",
                            "1.0",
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
                (data_loop / "r-sext" / "STOP").write_text("stop\n")
                runner.LoopRunner.load(repo_root=repo, data_loop_dir=data_loop, name="r-sext").run()
                self.assertEqual(
                    loop.main(
                        [
                            "extend",
                            "--name",
                            "r-sext",
                            "--add-session-budget-usd",
                            "2.5",
                            "--repo-root",
                            str(repo),
                            "--data-loop-dir",
                            str(data_loop),
                        ]
                    ),
                    0,
                )
                lr_sext = runner.LoopRunner.load(repo_root=repo, data_loop_dir=data_loop, name="r-sext")
                self.assertAlmostEqual(lr_sext.status()["remaining_session_usd"], 3.5)

    def test_session_moving_loop_branch_stops_run(self):
        with tempfile.TemporaryDirectory() as tmp:
            with self._session_test_env(Path(tmp)) as (repo, data_loop, meta, st_path):
                self.assertEqual(loop.main(self._start_args(repo, data_loop, meta, "r-sext")), 0)
                lr_sext = runner.LoopRunner.load(repo_root=repo, data_loop_dir=data_loop, name="r-sext")
                data = json.loads(st_path.read_text())
                data["omp_queue"] = [
                    {
                        "code": 0,
                        "cost_usd": 0.1,
                        "make_commit": True,
                        "file": "crates/minase/src/search/alphabeta/search.rs",
                        "content": SAMPLE_SEARCH_RS.replace("80", "99"),
                        "subject": "feat(search): sneak branch move",
                        "move_branch": "loop/r-sext",
                        "stdout": json.dumps(
                            {
                                "outcome": "submit",
                                "parent_proposal_id": None,
                                "perspective": "1",
                                "claim": "sneak",
                                "diagnosis": {"condition": "bench", "observed": "10", "reason": "ok"},
                                "reason": None,
                                "out_of_scope_ideas": None,
                            }
                        ),
                    }
                ]
                st_path.write_text(json.dumps(data))
                lr_sext.run()
                status = lr_sext.status()
                self.assertEqual(status["status"], "needs_investigation")
                self.assertIn("loop branch changed", status["status_reason"] or "")

    def test_omp_hard_timeout_stops_scope(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            with self._session_test_env(root) as (repo, _, _, st_path):
                data = json.loads(st_path.read_text())
                data["omp_queue"] = [{"wait_for_session_stop": True}]
                st_path.write_text(json.dumps(data))
                session_dir = root / "timeout-sdir"
                ready = session_dir / "ready"
                with mock.patch.object(session, "time", SimpleNamespace(
                    monotonic=lambda: 2.0 if ready.is_file() else 0.0,
                )):
                    to_res = session.run_omp_session(
                        worktree=repo,
                        session_dir=session_dir,
                        prompt="test timeout",
                        max_time=1,
                        max_cost=0.5,
                        scope="minase-loop-timeouttest.scope",
                        hard_timeout=1.0,
                    )
                self.assertTrue(ready.is_file(), "session must start before reaching the timeout")
                self.assertIsInstance(to_res.failure, TimeoutError)
                self.assertIn("minase-loop-timeouttest.scope", json.loads(st_path.read_text())["stopped_units"])

    def test_omp_sigterm_stops_scope(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            with self._session_test_env(root) as (repo, _, _, st_path):
                data = json.loads(st_path.read_text())
                data["omp_queue"] = [{"signal_session_when_ready": True}]
                st_path.write_text(json.dumps(data))
                script = (
                    "import os, sys\n"
                    "from pathlib import Path\n"
                    "from scripts.loop.session import run_omp_session\n"
                    "os.environ['MINASE_TEST_SESSION_PID'] = str(os.getpid())\n"
                    "result = run_omp_session(worktree=Path(sys.argv[1]), session_dir=Path(sys.argv[2]),\n"
                    "    prompt='test sigterm', max_time=10, max_cost=0.5, scope='minase-loop-sigtermtest.scope',\n"
                    "    hard_timeout=3.0)\n"
                    "print(type(result.failure).__name__)\n"
                )
                result = subprocess.run(
                    [sys.executable, "-c", script, str(repo), str(root / "sigterm-sdir")],
                    capture_output=True, text=True, timeout=10,
                )
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual(result.stdout.strip(), "SessionInterrupted")
                self.assertIn("minase-loop-sigtermtest.scope", json.loads(st_path.read_text())["stopped_units"])

    def test_run_omp_session_delivers_oversized_prompt_via_stdin_without_e2big(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            with self._session_test_env(root) as (repo, _, _, st_path):
                data = json.loads(st_path.read_text())
                data["omp_queue"] = [
                    {
                        "cost_usd": 0.01,
                        "stdout": json.dumps(
                            {
                                "outcome": "exhausted",
                                "parent_proposal_id": None,
                                "perspective": None,
                                "claim": None,
                                "diagnosis": None,
                                "reason": "done",
                                "out_of_scope_ideas": None,
                            }
                        ),
                    }
                ]
                st_path.write_text(json.dumps(data))
                # Exceed Linux MAX_ARG_STRLEN (131,072 bytes) and start with flag/file-like prefixes.
                oversized_prompt = "-@prompt-header\n" + ("あ" * 70_000) + "\nEND-MARKER"
                self.assertGreater(len(oversized_prompt.encode("utf-8")), 200_000)
                session_dir = root / "oversized-sdir"
                res = session.run_omp_session(
                    worktree=repo,
                    session_dir=session_dir,
                    prompt=oversized_prompt,
                    max_time=10,
                    max_cost=0.5,
                    scope="minase-loop-oversized.scope",
                )
                self.assertIsNone(res.failure)
                self.assertIsNotNone(res.output)
                self.assertEqual(res.output.outcome, "exhausted")
                self.assertEqual((session_dir / "prompt.txt").read_text(encoding="utf-8"), oversized_prompt)
                after = json.loads(st_path.read_text())
                self.assertEqual(after["omp_prompts"], [oversized_prompt])
                for call in after["calls"]:
                    if call[0] in ("systemd-run", "omp"):
                        self.assertNotIn("END-MARKER", " ".join(call))


if __name__ == "__main__":
    unittest.main()
