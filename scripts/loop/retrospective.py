"""ループ実行の終了時確認、対 HaChu ハンデ戦の集計、および振り返り文書（retrospective.md）の生成を行う。

終了時の確認は、すべての終了経路で必須の項目と、通常終了時に採用件数と残り時間に応じて行う条件つき項目に分かれる。
- 必須の確認（runner._finalize_completion と verify_loop_branch_commits）:
  1. 新規のセッション・測定・借用の投入を止める。
  2. Colab と vast.ai の借用履歴がある場合は復旧処理を呼び（Colab は未解決意図または未精算予約があるときに実状態を照会して
     owned endpoint の解除と精算を行い、vast.ai は対象ラベルの残存機械がないことを確かめて精算する）、両貸し手とも未精算の
     予約が0件であることを確認する（確認できなければ completed にせず needs_investigation とする）。
  3. loop/<名前> ブランチの start_commit..HEAD が一本道の単親コミット列であり、台帳の adopted_proposals
     （stacked_gate では constituent_commits を展開した列）と順序まで完全一致することを確かめる。
- 条件つきの確認（build_hachu_handicap_command、inspect_hachu_benchmark、check_audit_conditions）:
  - 採用件数が2件以上かつ期限までの残り時間が足りるとき（見積もり 26.0 時間）: 開始コミットを基準、loop/<名前> 先端を
    候補として規則 JCSA の LTC（60000+200 ミリ秒）で実行全体の GSPRT（audit-overall-ltc）を行う。この結果で個別の採用を
    自動で巻き戻すことはせず、SharedLedger の LTC 連続 H0 数（is_overall_audit=True）にも含めない。
  - 採用件数が1件以上かつ残り時間が足りるとき（2本合計で見積もり 2.0 時間、1本あたり 1.0 時間）: 開始コミットと最終コミットの
    それぞれを、規則 hachu で外部エンジン HaChu（60000+1000 ミリ秒）に対し約 1/64 の持ち時間（937+16 ミリ秒）で 100 ペア
    対局させる（audit-hachu-start、audit-hachu-head）。HaChu の不正着手件数を記録し、いずれかの側に拒否着手
    （candidate_rejected_moves または hachu_rejected_moves）が出た場合は対局記録の確認を求める注記を出す。

render_retrospective_markdown は実行概要、終了時の確認結果、改良案一覧、学習分岐一覧（予備測定と順位測定の3種の区間および
対照2本の得点率差を含む）、観点ごとの判定集計、種別ごとの作業機使用時間に加え、実行後に開発者と主エージェントが仕組みへ
知見を戻すための4つの表（観点が該当なしだった採用項目、暫定値と実行記録、棄却と保留および失敗の理由、種別に収まらない着想）
を出力する。これらの表からの観点一覧・種別定義・教訓・提案への反映は自動では行わず、開発者の承認を経て適用する。
"""

from __future__ import annotations

from collections import Counter
from dataclasses import dataclass
from pathlib import Path
import shlex
import subprocess

from . import match_exec

OVERALL_LTC_ESTIMATED_HOURS = 26.0
HACHU_AUDIT_ESTIMATED_HOURS = 2.0
HACHU_RULES = "hachu"


@dataclass(frozen=True)
class HaChuBenchmarkSummary:
    completed_pairs: int = 0
    valid_pairs: int = 0
    discarded_pairs: int = 0
    pentanomial: tuple[int, int, int, int, int] = (0, 0, 0, 0, 0)
    score_rate: float | None = None
    hachu_illegal_moves: int = 0
    hachu_rejected_moves: int = 0
    candidate_rejected_moves: int = 0
    active_wall_time_seconds: float = 0.0
    candidate_failures: match_exec.FailureBreakdown = match_exec.FailureBreakdown()
    hachu_failures: match_exec.FailureBreakdown = match_exec.FailureBreakdown()


def _adopted_ids(state):
    return list(state.adopted_proposals)


def count_loop_adoptions(state) -> int:
    return len(_adopted_ids(state))


def estimate_end_of_run_hours(adoptions: int) -> float:
    return (HACHU_AUDIT_ESTIMATED_HOURS * (adoptions > 0)
            + OVERALL_LTC_ESTIMATED_HOURS * (adoptions >= 2))


def verify_loop_branch_commits(repo_root: Path, *, start_commit: str, loop_branch_ref: str, state) -> tuple[bool, str | None]:
    def git(*args):
        return subprocess.run(["git", *args], cwd=repo_root, text=True,
                              capture_output=True, check=True).stdout.strip()

    try:
        start = git("rev-parse", "--verify", f"{start_commit}^{{commit}}")
        head = git("rev-parse", "--verify", f"{loop_branch_ref}^{{commit}}")
        git("merge-base", "--is-ancestor", start, head)
        rows = git("rev-list", "--reverse", "--parents", f"{start}..{head}").splitlines()
    except subprocess.CalledProcessError as error:
        return False, f"cannot verify loop ancestry: {error}"
    actual = []
    for row in rows:
        commits = row.split()
        if len(commits) != 2:
            return False, f"nonlinear loop history at {commits[0]}"
        actual.append(commits[0])
    expected = []
    previous = start
    for pid in _adopted_ids(state):
        proposal = state.proposals[pid]
        commits = list(proposal.constituent_commits) or [proposal.proposal_commit]
        if proposal.baseline_commit != previous or commits[-1] != proposal.proposal_commit:
            return False, f"broken adoption chain at {proposal.proposal_id}"
        expected.extend(commits)
        previous = proposal.proposal_commit
    if actual != expected:
        return False, "loop commits differ from ledger adoptions"
    return True, None


def build_hachu_handicap_command(
    *,
    harness: Path,
    run_dir: Path,
    seed: int,
    candidate_commit: str,
    eval_file: Path,
    hachu_bin: str,
    concurrency: int,
    hash_mb: int = 256,
) -> list[str]:
    return ["compute", str(harness), "match", "run", "--run-dir", str(run_dir),
            "--seed", str(seed), "--candidate", f"commit:{candidate_commit}",
            "--candidate-option", f"EvalFile={eval_file}", "--candidate-limit", "time=937+16",
            "--baseline", f"cecp:{hachu_bin}", "--baseline-limit", "time=60000+1000",
            "--rules", HACHU_RULES, "--candidate-hash", str(hash_mb),
            "--baseline-hash", str(hash_mb), "--concurrency", str(concurrency),
            "--max-ply", "4096", "--response-timeout", "120", "elo", "--pairs", "100"]


def inspect_hachu_benchmark(
    run_dir: Path,
    *,
    expected_seed: int,
    expected_candidate_commit: str,
    expected_eval_sha256: str,
    expected_eval_file: Path | None = None,
    expected_hachu_bin: str | None = None,
    expected_threads: int = 1,
    expected_hash_mb: int = 256,
    expected_pairs: int = 100,
    allow_replayed_active: bool = False,
) -> HaChuBenchmarkSummary:
    records = match_exec.inspect_match_records(run_dir.resolve(), integrated_pairs=expected_pairs)
    check_hachu_manifest(records.manifest, expected_seed, expected_candidate_commit,
                         expected_eval_sha256, expected_hash_mb, expected_eval_file=expected_eval_file,
                         expected_hachu_bin=expected_hachu_bin, expected_threads=expected_threads)
    if ((not allow_replayed_active and records.invocation_active is not False)
            or records.completed_pairs != expected_pairs
            or not records.invocations or any(
                not isinstance(item, dict) or type(item.get("target_pairs")) is not int
                or item["target_pairs"] != expected_pairs for item in records.invocations
            )):
        raise ValueError(f"{run_dir}: incomplete HaChu benchmark")
    valid = expected_pairs - records.discarded_pairs
    counts = records.integrated_pentanomial
    return HaChuBenchmarkSummary(
        expected_pairs, valid, records.discarded_pairs, counts,
        sum(category * count for category, count in enumerate(counts)) / (4 * valid) if valid else None,
        records.baseline_failures.illegal_moves, records.baseline_failures.rejected_moves,
        records.candidate_failures.rejected_moves, records.active_wall_time_seconds,
        records.candidate_failures, records.baseline_failures,
    )


def time_limit(base_ms, increment_ms):
    return {"kind": "time", "base_ms": base_ms, "increment_ms": increment_ms, "byoyomi_ms": 0}


def check_audit_conditions(manifest, *, seed, rules, mode, candidate_limit, baseline_limit):
    if (type(manifest["format_version"]) is not int or manifest["format_version"] != 9
            or manifest["ponder"] is not False
            or type(manifest["seed"]) is not int or manifest["seed"] != seed
            or manifest["rules_source"] != rules or manifest["mode"] != mode
            or type(manifest["max_ply"]) is not int or manifest["max_ply"] != 4096
            or type(manifest["response_timeout_secs"]) is not int or manifest["response_timeout_secs"] != 120):
        raise ValueError("manifest does not match audit conditions")
    for side, limit in (("candidate", candidate_limit), ("baseline", baseline_limit)):
        actual = manifest[side]["limit"]
        if actual != limit or any(type(actual[key]) is not int for key in ("base_ms", "increment_ms", "byoyomi_ms")):
            raise ValueError(f"{side} time limit does not match audit conditions")


def check_hachu_manifest(manifest, seed, commit, eval_sha, hash_mb, *,
                         expected_eval_file=None, expected_hachu_bin=None, expected_threads=1):
    try:
        check_audit_conditions(manifest, seed=seed, rules=HACHU_RULES, mode={"kind": "elo"},
                               candidate_limit=time_limit(937, 16), baseline_limit=time_limit(60000, 1000))
        candidate = manifest["candidate"]
        baseline = manifest["baseline"]
        identity = baseline["identity"]
        program, args = identity["program"], identity["args"]
        if (candidate["identity"]["kind"] != "commit" or candidate["identity"]["hash"] != commit
                or candidate["network_sha256"] != eval_sha or baseline["network_sha256"] is not None
                or identity["kind"] != "command" or identity["protocol"] != "cecp"
                or not isinstance(program, str) or not program or not isinstance(args, list)
                or not all(isinstance(arg, str) for arg in args)
                or type(manifest["engine_threads"]["candidate"]) is not int
                or manifest["engine_threads"]["candidate"] != expected_threads
                or manifest["engine_threads"]["baseline"] is not None
                or any(type(manifest["hash_mb"][side]) is not int for side in ("candidate", "baseline"))
                or manifest["hash_mb"] != {"candidate": hash_mb, "baseline": hash_mb}):
            raise ValueError("HaChu manifest does not match audit inputs")
        if (expected_hachu_bin is not None and program != str(expected_hachu_bin)
                and [program, *args] != shlex.split(str(expected_hachu_bin))):
            raise ValueError("HaChu command does not match audit inputs")
        if expected_eval_file is not None and ["EvalFile", str(expected_eval_file)] not in candidate["options"]:
            raise ValueError("HaChu candidate EvalFile does not match audit inputs")
    except (KeyError, TypeError) as error:
        raise ValueError(f"invalid HaChu manifest: {error}") from error


def render_hachu_markdown(name, commit, seed, summary, *, command_line=None):
    score = ("算出不可（有効ペア0件）" if summary.score_rate is None else f"{summary.score_rate:.1%}")
    counts = ", ".join(map(str, summary.pentanomial))
    lines = [
        f"# {name}", "",
        f"コミット `{commit}` をシード {seed} で測定した。",
        f"規則は `{HACHU_RULES}` で、持ち時間（ミリ秒）は minase が 937+16、HaChu が 60000+1000 だった。",
        f"全 {summary.completed_pairs} ペア、有効 {summary.valid_pairs} ペア、破棄 {summary.discarded_pairs} ペア。",
        f"ペンタノミアルの度数は ({counts}) で、得点率は {score} だった。",
        f"HaChuの不正着手 {summary.hachu_illegal_moves} 件、"
        f"minaseの拒否着手 {summary.candidate_rejected_moves} 件、"
        f"HaChuの拒否着手 {summary.hachu_rejected_moves} 件。",
    ]
    if summary.candidate_rejected_moves or summary.hachu_rejected_moves:
        lines.append("着手の拒否が発生したため、対局記録を確認する必要がある。")
    for engine, failures in (("minase", summary.candidate_failures), ("HaChu", summary.hachu_failures)):
        lines.append(f"{engine}の応答タイムアウト {failures.timeouts} 件、クラッシュ {failures.crashes} 件、"
                     f"時間切れ（time_forfeits）{failures.time_forfeits} 件。")
    lines.append(f"測定には {summary.active_wall_time_seconds:.1f} 秒かかった。")
    if command_line:
        lines.extend(("", "```sh", command_line, "```"))
    return "\n".join(lines) + "\n"


def _format_value(value):
    if value is None:
        return "なし"
    if isinstance(value, dict):
        return "、".join(f"{key}={_format_value(item)}" for key, item in value.items()) or "記録なし"
    if isinstance(value, (list, tuple)):
        return "、".join(map(_format_value, value)) or "記録なし"
    if isinstance(value, float):
        return "0" if value == 0 else f"{value:.4f}".rstrip("0").rstrip(".")
    return str(value)


def _training_score(evaluation):
    if evaluation is None:
        return None
    return evaluation.get("summary", evaluation).get("score_rate")


def _training_evaluation(evaluation):
    if evaluation is None:
        return None
    score = _training_score(evaluation)
    details = [f"得点率 {score:.1%}"] if score is not None else []
    comparison = evaluation.get("comparison")
    if comparison:
        for key, label in (
            ("valid_both", "両方が有効なペア"),
            ("discarded_as_losses", "片側破棄を負けと仮定"),
            ("discarded_as_wins", "片側破棄を勝ちと仮定"),
        ):
            interval = comparison[key]
            mean, lower, upper = (interval[field] for field in ("mean", "lower", "upper"))
            details.append(f"control-1との差 {label}: ペア平均 {mean * 100:+.2f} ポイント"
                           f"（95%信頼区間 {lower * 100:+.2f} ～ {upper * 100:+.2f} ポイント）")
    return "。".join(details) or "記録なし"


def render_retrospective_markdown(*, name, config, head, state, events, kind_defs,
                                  checks, via_finish, vast_spent, vast_checked=True, vast_reserved=0.0,
                                  colab_spent=0.0, colab_reserved=0.0, colab_checked=False):
    def table(title, headers, rows):
        def row(cells):
            return "| " + " | ".join(
                " ".join(_format_value(cell).split()).replace("|", "&#124;")
                .replace("\u2014", "、").replace("\u2015", "、")
                for cell in cells
            ) + " |"
        return [f"## {title}", "", row(headers), row(["---"] * len(headers)),
                *(row(cells) for cells in rows), ""]

    proposals = list(state.proposals.values())
    branches = list(state.training_branches.values())
    sessions = [event for event in events if event["event_type"] == "session_finished"]
    failures = [event for event in sessions if event["outcome"] == "failed"]
    adopted = [p for p in proposals if p.status == "adopted"]
    members = {commit for p in adopted if p.kind == "speed" for commit in p.constituent_commits}
    mode = "finishで終了" if via_finish else "通常の終了"
    lines = [
        f"# {name} の振り返り", "",
        f"開始コミットは `{config['start_commit']}` で、`loop/{name}` の最終コミットは `{head}` だった。",
        f"{len(adopted)} 件を採用し、{mode}となった。",
        f"作業機は上限 {config['workstation_budget_hours']} 時間のうち {sum(state.kind_seconds.values()) / 3600:.2f} 時間を使った。",
        f"セッションは {len(sessions)} 件で、そのうち {len(failures)} 件が失敗した。",
        f"セッションには上限 {config['session_budget_usd']} 米ドルのうち {state.session_cost_usd:.2f} 米ドルを使った。",
        f"Colabでは {colab_spent:.2f} CU を使い、未精算の予約は {colab_reserved:.2f} CU だった。",
        f"vast.aiでは {vast_spent:.2f} 米ドルを使い、未精算の予約は {vast_reserved:.2f} 米ドルだった。",
        "", "## 終了時の確認", "",
        "新規の投入を止めた。",
        *(["Colabの割当解除と予約の精算を確認した。"] if colab_checked else ["Colabの割当は照会しなかった。"]),
        *(["借用機の削除と予約の精算を確認した。"] if vast_checked else []),
        "ループのブランチのコミット列が台帳の採用記録と一致した。",
        *checks, "",
    ]
    lines += table("改良案", ("種別と番号", "観点", "主張", "基準", "コミット", "状態", "判定", "理由", "作業機の秒数"),
                   ((f"{p.kind} {p.proposal_id}", p.perspective, p.claim, p.baseline_commit,
                     p.proposal_commit, p.status, p.verdict, p.reason, p.workstation_seconds) for p in proposals))
    if branches:
        lines += table("学習分岐", ("番号", "観点", "主張", "設定", "貸し手", "GPU", "判定", "理由", "予備測定", "順位測定"),
                       ((b.branch_id, b.perspective, b.claim, b.settings,
                         (b.result or {}).get("backend") or b.rental.get("backend"),
                         (b.result or {}).get("gpu") or b.rental.get("gpu"), b.verdict, b.reason,
                         _training_evaluation(b.screening), _training_evaluation(b.ranking)) for b in branches))
        controls = [state.training_branches.get(key) for key in ("control-1", "control-2")]
        if all(controls):
            for attr, label in (("screening", "予備測定"), ("ranking", "順位測定")):
                first, second = (_training_score(getattr(branch, attr)) for branch in controls)
                if first is not None and second is not None:
                    lines.extend((f"{label}での control-2 の得点率から control-1 を引くと"
                                  f" {(second - first) * 100:+.2f} ポイントだった。", ""))
    else:
        lines += ["## 学習分岐", "", "学習分岐はなかった。", ""]
    perspectives = Counter((p.perspective, p.status) for p in proposals)
    perspectives.update((b.perspective, b.verdict) for b in branches)
    lines += table("観点ごとの判定", ("観点", "判定", "件数"),
                   ((*key, count) for key, count in perspectives.items()))
    lines += table("種別ごとの作業機の使用時間", ("種別", "時間"),
                   ((kind, f"{state.kind_seconds.get(kind, 0) / 3600:.2f}") for kind in kind_defs))
    unmatched = [(f"{p.kind} {p.proposal_id}", p.claim) for p in proposals
                 if p.perspective == "該当なし" and (p.status == "adopted" or (p.proposal_commit in members and p.status == "kept"))]
    lines += table("観点が該当なしだった採用項目", ("種別と番号", "主張"), unmatched)
    def observations(kind):
        ids = {p.proposal_id for p in proposals if p.kind == kind}
        attempts = [attempt for pid, attempts in state.bench_attempts.items() if pid in ids for attempt in attempts]
        records = [e for e in events if e.get("kind") == kind or e.get("proposal_id") in ids]
        return {
            "max_resource_ratio": [f"CPU {e['cpu_ratio']:.3f} 倍 / RSS {e['rss_ratio']:.3f} 倍"
                                   for e in records if e["event_type"] == "match_time_recorded"
                                   and e.get("cpu_ratio") is not None and e.get("rss_ratio") is not None],
            "max_parent_nps_width": [a["parent_nps_width"] for a in attempts if "parent_nps_width" in a],
            "min_cumulative_nps_gain": [float(p.diagnosis.observed) - 1 for p in proposals
                                        if p.kind == kind and p.constituent_commits]
                                       + [e["candidate_vs_baseline_nps"] - 1 for e in records
                                          if e["event_type"] == "kind_completed" and "candidate_vs_baseline_nps" in e],
            "min_remaining_gate_hours": [e["gate_remaining_hours"] for e in records if "gate_remaining_hours" in e],
            "min_baseline_nps_ratio": [a["candidate_vs_baseline_nps"] for a in attempts
                                       if "candidate_vs_baseline_nps" in a],
            "max_kept_commits": len(state.kept_proposals.get(kind, [])),
            "estimated_branch_hours": [(b.rental["stopped_at"] - b.rental["started"]) / 3600 for b in branches
                                       if kind == "training" and b.rental.get("stopped_at") is not None
                                       and b.rental.get("started") is not None],
        }

    limits = [(key, kind, definition.settings[key], observed)
              for kind, definition in kind_defs.items() for key, observed in observations(kind).items()
              if key in definition.settings]
    overall = {
        "workstation_budget_hours": sum(state.kind_seconds.values()) / 3600,
        "session_max_time_seconds": [e["elapsed_seconds"] for e in sessions if "elapsed_seconds" in e],
        "session_max_cost_usd": [e["cost_usd"] for e in sessions if "cost_usd" in e],
    }
    limits.extend((key, "全体", config[key], observed) for key, observed in overall.items() if key in config)
    limits.extend(("kind_limits", kind, limit, state.kind_seconds.get(kind, 0) / 3600)
                  for kind, limit in config.get("kind_limits", {}).items())
    lines += table("暫定値と実行記録", ("項目", "対象", "設定値", "観測値"), limits)
    reasons = Counter((p.status, p.reason or p.verdict) for p in proposals if p.status in ("rejected", "held"))
    reasons.update((b.verdict, b.reason) for b in branches if b.verdict in ("rejected", "held"))
    reasons.update(("セッション失敗", event.get("reason")) for event in failures)
    lines += table("棄却と保留および失敗の理由", ("判定", "理由", "件数"),
                   ((*key, count) for key, count in reasons.items()))
    lines += table("種別に収まらない着想", ("種別", "セッション", "着想"),
                   ((e["kind"], e.get("session_id"), e["out_of_scope_ideas"]) for e in state.out_of_scope_ideas))
    return "\n".join(lines)
