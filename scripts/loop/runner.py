"""ループの実行全体の進行、状態遷移と復旧、種別ごとの選別と採否、および終了時監査を統括する。

実行ディレクトリ data/loop/<名前>/ の構成、状態遷移、および排他制御は次のとおりである。
- acquire_loop_lock: data/loop/.loop.lock を flock(LOCK_EX | LOCK_NB) で保持し、同一リポジトリで複数の
  ループ実行や操作が同時に走ることを防ぐ。
- start: リポジトリの .cargo/ に未コミットの変更がないこと、評価ネット・HaChu・clock 検査用 Python・性能コア番号
  （--bench-cpu）が有効であることを確かめる。開始時点の master^{commit} を start_commit として判定用の minase を
  data/loop/<名前>/bin/minase にビルドし、scripts/bench/ 一式を data/loop/<名前>/bench/ に複製し、minase と
  評価ネットの SHA-256（minase_sha256、eval_sha256）を config.json へ記録する（bench/ は複製による固定のみで実行時の
  SHA-256 照合は行わない）。採用変更を積むブランチ loop/<名前> を作成し、借用機予算が正の実行では tools/train/zero/env.sh
  から推論用の2環境変数を抽出・検証して保存し、学習系列で最低3分岐（有効な各貸し手で最低1分岐）を賄える予算を検査する。
- run と状態遷移: 起動時に未決着の意図イベント（セッション、借用機、ブランチ更新、対局開始）を復旧し、run_status が
  interrupted なら ready に戻す（needs_investigation や completed ならそのまま終了する）。外部の測定が稼働中なら
  waiting_for_machine で待機し、セッションまたは測定の実行中は running とし、処理一巡後に ready に戻す。セッションが
  needs_user を返した場合、費用検証・台帳検査に失敗した場合、または想定外例外が起きた場合は needs_investigation で止まる。
  STOP 検知や SIGTERM 受信時、または未決着の改良案・学習分岐・未完了スタックを残して期限か作業機予算に達したときは
  interrupted に移り、未決着なく全種別が終わるか上限に達したときは _finalize_completion で completed（異常時は
  needs_investigation）へ移る。種別は order の順（strength -> speed -> cleanup -> training）に1つずつ進め、同時に
  動かすのは測定1本またはセッション1本のどちらか一方に限る。
  - single_gate: 差分検査、出し直し検査、および測定前 preflight（cargo fmt、check_clock_exceptions.py、
    cargo nextest、run_feature_only_tests.sh）を通った候補を段階ゲートにかけ、LTC で H1 通過後にマージ用 preflight
    （5構成の cargo doc、4構成の doctest、MSRV 2 crate、CI 検査3本）を通れば loop/<名前> を進め、失敗なら棄却する。
  - stacked_gate / stacked_review: 種別専用ブランチ loop/<名前>-<種別> の上で既存テスト変更を held に分け、測定前
    preflight と性能コア固定の bench_compare.py（既定5ラウンド）を実行する。探索不一致は棄却し、measurement_failed と
    invalid_width（parent_nps_width > max_parent_nps_width）は各1回だけ再測する。再測でも measurement_failed なら
    調査待ちとし、再測でも invalid_width ならその候補を rejected にしたうえで同一種別で2件連続したら実行全体を
    needs_investigation にする。stacked_gate は親比増分が parent_nps_width を超える候補を積み、stacked_review は
    基準比 min_baseline_nps_ratio 以上かつ親比 -parent_nps_width 以上の候補を max_kept_commits 件まで積む。両進め方とも
    種別終了時に積んだコミットがあれば check_bench_unchanged.py --direct で探索不変を再確認し（失敗時は調査待ち）、
    stacked_gate のみ基準比累積向上が min_cumulative_nps_gain 以上かつ残り時間が min_remaining_gate_hours 以上なら段階ゲートへ進む。
  - training_branch: TrainingBranchCoordinator に委譲し、期限から追加対局と終了時監査の所要時間を逆算して新規借用を止める。
- extend: interrupted または needs_investigation の実行に限り受け付け、先に Colab と vast.ai の残存借用回収・削除と
  予約精算を完了させる（未解決予約が残れば設定を変えずに失敗する）。期限と各予算を更新後、無効化されていた貸し手と未完了種別
  （学習系列は候補の順位測定開始前に限る）を再有効化する。予備測定前（screening is None）で held の学習分岐のうち、対照分岐は
  途中でも queued へ戻し、候補分岐は学習系列が未完了かつ final_network_path と all_cycles_complete=True があり未開始の
  順位測定枠が残っている場合に限って queued へ戻す。実行が needs_investigation だった場合は調査待ちの改良案を held に変えて
  実行状態を interrupted へ戻す。
- finish / _finalize_completion: finish は interrupted または needs_investigation に限り受け付ける。終了処理では
  Colab（借用履歴がある場合に _recover_colab を呼び、未解決意図または未精算予約があれば実照会・解除・精算したうえで
  reserved_cu == 0 を確認）と vast.ai の削除・精算確認、および loop/<名前> のコミット列と台帳採用記録の一致を必須とする。
  通常終了では採用2件以上で audit-overall-ltc、採用1件以上で対 HaChu 100 ペア2本を残り時間の範囲で実行し、finish では
  未決着案と未完了スタック種別を unadopted_on_finish として retrospective.md を出力し completed に遷移する。
"""

from contextlib import contextmanager
from dataclasses import asdict, dataclass
from datetime import datetime, timezone
import fcntl
from hashlib import file_digest, sha256
import json
from math import isfinite
import os
from pathlib import Path
import re
import shlex
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from uuid import uuid4

if __package__:
    from .training import TrainingBranchCoordinator, VastBranchRunResult, validate_minimum_training_budget
    from . import guards, kinds, ledger, match_exec, retrospective, session, zero_eval
    from . import colab_rental
    from ..colab import colab_ops
    from ..vast.zero import rental, zero_vast
else:
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
    from scripts.loop.training import TrainingBranchCoordinator, VastBranchRunResult, validate_minimum_training_budget
    from scripts.loop import guards, kinds, ledger, match_exec, retrospective, session, zero_eval
    from scripts.loop import colab_rental
    from scripts.colab import colab_ops
    from scripts.vast.zero import rental, zero_vast


@dataclass(frozen=True)
class BenchCompareReport:
    mismatches: tuple[dict, ...]
    parent_nps_width: float
    candidate_nps_increment_vs_parent: float
    candidate_vs_baseline_nps: float


def read_bench_compare_json(path: Path) -> BenchCompareReport:
    try:
        return _parse_bench_compare_report(json.loads(path.read_text()))
    except (OSError, ValueError) as error:
        raise ValueError(f"{path}: {error}") from error


def _parse_bench_compare_report(data):
    try:
        mismatches = data["mismatches"]
        width = data["parent_nps_width"]
        increment = data["candidate_nps_increment_vs_parent"]
        ratio = data["candidate_vs_baseline"]["nps"]
        if not isinstance(mismatches, list) or any(not isinstance(item, dict) for item in mismatches):
            raise ValueError("invalid mismatches")
        if any(type(value) not in (int, float) or not isfinite(value)
               for value in (width, increment, ratio)):
            raise ValueError("invalid NPS numbers")
        if width < 0 or increment <= -1 or ratio <= 0:
            raise ValueError("NPS numbers out of range")
        return BenchCompareReport(tuple(mismatches), float(width), float(increment), float(ratio))
    except (KeyError, TypeError, OverflowError) as error:
        raise ValueError("invalid bench report") from error


def decide_speed_bench(report: BenchCompareReport, *, max_parent_nps_width: float) -> str:
    if report.mismatches:
        return "mismatch"
    if report.parent_nps_width > max_parent_nps_width:
        return "invalid_width"
    return "keep" if report.candidate_nps_increment_vs_parent > report.parent_nps_width else "reject"


def should_run_speed_staged_gate(*, candidate_vs_baseline_nps: float,
                                 remaining_workstation_hours: float, remaining_deadline_hours: float,
                                 min_cumulative_nps_gain: float, min_remaining_gate_hours: float) -> bool:
    return (candidate_vs_baseline_nps >= 1.0 + min_cumulative_nps_gain
            and min(remaining_workstation_hours, remaining_deadline_hours) >= min_remaining_gate_hours)


def decide_cleanup_bench(report: BenchCompareReport, *, kept_commits_so_far: int,
                         max_parent_nps_width: float, min_baseline_nps_ratio: float,
                         max_kept_commits: int) -> str:
    if report.mismatches:
        return "mismatch"
    if kept_commits_so_far >= max_kept_commits:
        return "cap_reached"
    if report.parent_nps_width > max_parent_nps_width:
        return "invalid_width"
    if (report.candidate_nps_increment_vs_parent >= -report.parent_nps_width
            and report.candidate_vs_baseline_nps >= min_baseline_nps_ratio):
        return "keep"
    return "reject"


class TrainingInputsChanged(RuntimeError):
    pass


class MatchInterrupted(KeyboardInterrupt):
    pass


class LoopLockError(RuntimeError):
    pass


@contextmanager
def acquire_loop_lock(data_loop_dir):
    data_loop_dir.mkdir(parents=True, exist_ok=True)
    with (data_loop_dir / ".loop.lock").open("a") as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError as error:
            raise LoopLockError("another loop holds the measurement lock") from error
        yield


def validate_performance_cpu(cpu, *, sysfs_cpus_path=Path("/sys/devices/cpu_core/cpus")):
    text = sysfs_cpus_path.read_text().strip()
    if not re.fullmatch(r"\d+(?:-\d+)?(?:,\d+(?:-\d+)?)*", text):
        raise ValueError(f"invalid CPU list: {text!r}")
    ranges = []
    for item in text.split(","):
        lo, _, hi = item.partition("-")
        bounds = int(lo), int(hi or lo)
        if bounds[0] > bounds[1]:
            raise ValueError(f"invalid CPU range: {item}")
        ranges.append(bounds)
    if not any(lo <= cpu <= hi for lo, hi in ranges):
        raise ValueError(f"CPU {cpu} is outside the performance core list")


def _run(cwd, *args, check=True, env=None):
    return subprocess.run(args, cwd=cwd, check=check, capture_output=True, text=True, env=env)


def _preflight_error(error):
    return f"preflight failed: {error}: {(error.stderr or '').strip()}"


def _git(repo, *args):
    return _run(repo, "git", *args).stdout.rstrip("\n")


def _sha256(path):
    with path.open("rb") as source:
        return file_digest(source, "sha256").hexdigest()


def _deadline(value):
    date = datetime.fromisoformat(value)
    if date.tzinfo is None:
        raise ValueError("deadline requires a UTC offset")
    return date


def deadline_reached(remaining_seconds):
    """Return whether the run deadline has been reached."""
    return remaining_seconds <= 0


def can_start_work(remaining_seconds, required_seconds):
    """Return whether the remaining time covers the entire next task."""
    return remaining_seconds >= required_seconds


def session_start_required_seconds(adoptions):
    """Return the audit reserve, with a one-second minimum to start a session."""
    return max(1.0, 3600 * retrospective.estimate_end_of_run_hours(adoptions))


def new_audit_required_seconds(hours, resumable, *, audit_index=None):
    """Return the minimum time to start the group or one audit, or None if resuming."""
    if audit_index is None:
        return None if any(resumable) else hours * 3600
    return None if resumable[audit_index] else (hours / len(resumable)) * 3600


def _name(value):
    if not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_-]*", value):
        raise ValueError(f"invalid loop name: {value}")
    return value


def _registered_worktree(repo, path):
    registered = _git(repo, "worktree", "list", "--porcelain", "-z").split("\0")
    return f"worktree {path}" in registered


def _bench_worktree_reusable(repo, checkout):
    git_file = checkout / ".git"
    if (checkout.is_symlink() or not _registered_worktree(repo, checkout.resolve())
            or git_file.is_symlink() or not git_file.is_file()):
        return False
    try:
        return Path(_git(checkout, "rev-parse", "--show-toplevel")).resolve() == checkout.resolve()
    except subprocess.CalledProcessError:
        return False


def _remove_worktree(repo, path):
    path = path.parent.resolve() / path.name
    if _registered_worktree(repo, path):
        _git(repo, "worktree", "remove", "--force", str(path))
    elif path.is_dir() and not path.is_symlink():
        shutil.rmtree(path)
    elif path.exists() or path.is_symlink():
        path.unlink()


@contextmanager
def _worktree(repo, path, commit):
    _remove_worktree(repo, path)
    _git(repo, "worktree", "add", "--detach", str(path), commit)
    try:
        yield path
    finally:
        _git(repo, "worktree", "remove", "--force", str(path))


class LoopRunner:
    def __init__(self, repo_root, data_loop_dir, name, config):
        self.repo_root = Path(repo_root).resolve()
        self.data_loop_dir = Path(data_loop_dir).resolve()
        self.name = _name(name)
        self.directory = self.data_loop_dir / name
        self.branch = f"loop/{name}"
        self.config = config
        self.run_ledger = ledger.RunLedger(self.directory / "ledger.jsonl")
        self.shared_ledger = ledger.SharedLedger(self.data_loop_dir / "shared-ledger.jsonl")
        self.kind_defs = {kind.name: kind for kind in kinds.load_kinds_dir(self.directory / "kinds")}

    @classmethod
    def load(cls, *, repo_root, data_loop_dir, name):
        path = Path(data_loop_dir) / _name(name) / "config.json"
        return cls(repo_root, data_loop_dir, name, json.loads(path.read_text()))

    @classmethod
    def start(cls, *, repo_root, data_loop_dir, config):
        repo_root, data_loop_dir = repo_root.resolve(), data_loop_dir.resolve()
        root = config.get("alphazero_root")
        if root is not None:
            root = Path(os.path.abspath(root))
            if root.is_symlink():
                raise ValueError(f"AlphaZero root is a symbolic link: {root}")
            config["alphazero_root"] = str(root)
        name = _name(config["name"])
        _deadline(config["deadline"])
        for key in ("workstation_budget_hours", "vast_budget_usd", "external_rl3_spent_usd", "session_budget_usd"):
            ledger._amount(config[key])
        seconds = config.setdefault("session_max_time_seconds", 1800)
        cost = ledger._amount(config.setdefault("session_max_cost_usd", 2.0))
        if type(seconds) is not int or seconds <= 0 or cost <= 0:
            raise ValueError("session time and cost limits must be positive")
        colab_budget = ledger._amount(config["colab_budget_cu"])
        gpu = config["colab_gpu"]
        if (colab_budget > 0 and gpu not in ("L4", "A100", "G4")) or (colab_budget == 0 and gpu is not None):
            raise ValueError("--colab-gpu is required exactly when --colab-budget-cu is positive")
        if (colab_budget or config["vast_budget_usd"]) and not config["notify_cmd"]:
            raise ValueError("--notify-cmd is required with a positive training budget")
        if colab_budget or config["vast_budget_usd"]:
            inference = zero_eval.extract_inference_env(repo_root / "tools/train/zero/env.sh")
            zero_eval.validate_inference_env(inference)
            config["inference_env"] = inference
        for command in ("git", "cargo", "cargo-nextest", "compute", "omp", "systemd-run", "systemctl", "lscpu", "ps", "taskset", config["hachu_bin"], config["clock_python"]):
            if not shutil.which(command):
                raise ValueError(f"required executable not found: {command}")
        if config["notify_cmd"] and not shutil.which(shlex.split(config["notify_cmd"])[0]):
            raise ValueError("notification command not found")
        validate_performance_cpu(config["bench_cpu"], sysfs_cpus_path=Path(config["sysfs_cpus_path"]))
        source = repo_root / "scripts/loop"
        perspectives = (source / "perspectives.md").read_bytes()
        if not perspectives.decode("utf-8").strip():
            raise ValueError("perspectives.md is empty")
        definitions = kinds.load_kinds_dir(source / "kinds")
        if config["kind_limits"].keys() - {kind.name for kind in definitions}:
            raise ValueError("unknown kind in --kind-limit")
        config["eval_sha256"] = _sha256(Path(config["eval_file"]))
        with acquire_loop_lock(data_loop_dir):
            cls._check_cargo(repo_root)
            commit = _git(repo_root, "rev-parse", "--verify", "master^{commit}")
            if colab_budget or config["vast_budget_usd"]:
                training = next((kind for kind in definitions if kind.strategy == kinds.Strategy.TRAINING_BRANCH), None)
                if training is not None:
                    if root is None:
                        raise ValueError("--alphazero-root is required for a positive training budget")
                    settings = training.settings
                    zero_vast.verify_parent_reference(root / settings["base_cycles_dir"], expected_last_cycle=settings["branch_from"])
                    zero_vast.ensure_source_archive(repo_root=repo_root, alphazero_root=root, commit=commit)
                    cu_balance, branch_cu = None, None
                    if colab_budget:
                        colab_ops.check_cli_version()
                        snapshot = colab_ops.query_state()
                        if snapshot.assignments:
                            raise ValueError("Colab account has existing assignments")
                        cu_balance = snapshot.consumption.balance_cu
                        branch_cu = colab_rental.branch_estimate(settings, gpu)
                        config["colab_account_email"] = snapshot.account_email
                    estimate, available, offers = None, 0.0, []
                    if config["vast_budget_usd"] > 0:
                        estimate = zero_vast.estimate_transfer_bytes(
                            alphazero_root=root, base_cycles_dir=settings["base_cycles_dir"],
                            branch_from=settings["branch_from"], num_cycles=settings["cycles_per_branch"],
                            replay_buffer_games=settings["control_settings"]["replay_buffer_games"], commit=commit,
                        )
                        available = ledger.SharedLedger(data_loop_dir / "shared-ledger.jsonl").available_vast_budget(
                            run_name=name, run_budget_usd=config["vast_budget_usd"],
                            external_rl3_spent_usd=config["external_rl3_spent_usd"],
                        )
                        offers = rental.list_offers(disk_gb=settings["disk_gb"])
                    validate_minimum_training_budget(
                        colab_budget_cu=colab_budget, colab_balance_cu=cu_balance, colab_branch_cu=branch_cu,
                        vast_budget_usd=config["vast_budget_usd"], available_vast_usd=available, offers=offers,
                        estimated_branch_hours=settings["estimated_branch_hours"],
                        disk_gb=settings["disk_gb"], transfer_estimate=estimate,
                    )
            directory = data_loop_dir / name
            directory.mkdir()
            try:
                shutil.copytree(source / "kinds", directory / "kinds")
                (directory / "perspectives.md").write_bytes(perspectives)
                with _worktree(repo_root, directory / "start-source", commit) as checkout:
                    shutil.copytree(checkout / "scripts/bench", directory / "bench")
                    target = directory / "build"
                    _run(checkout, "compute", "cargo", "build", "--release", "--bin", "minase",
                         "--target-dir", str(target))
                binary = directory / "bin/minase"
                binary.parent.mkdir()
                shutil.move(target / "release/minase", binary)
                shutil.rmtree(target)
                options = subprocess.run(
                    [str(binary), "--protocol", "usi"], cwd=repo_root,
                    input="usi\nquit\n", text=True, capture_output=True, check=True, timeout=10,
                ).stdout
                for option, key in (("Threads", "engine_threads"), ("USI_Hash", "hash_mb")):
                    defaults = re.findall(
                        rf"^option name {option} type spin default ([0-9]+)(?=\s|$)",
                        options, re.MULTILINE,
                    )
                    if len(defaults) != 1 or int(defaults[0]) <= 0:
                        raise ValueError(f"invalid USI default for {option}")
                    config[key] = int(defaults[0])
                subprocess.run(
                    [config["hachu_bin"]], cwd=repo_root, input="xboard\nquit\n",
                    text=True, capture_output=True, check=True, timeout=10,
                )
                config["minase_sha256"] = _sha256(binary)
                config["start_commit"] = commit
                (directory / "config.json").write_text(json.dumps(config) + "\n")
                _git(repo_root, "branch", f"loop/{name}", commit)
            except BaseException:
                shutil.rmtree(directory)
                raise
        return cls(repo_root, data_loop_dir, name, config)

    @staticmethod
    def _check_cargo(repo_root):
        if _git(repo_root, "status", "--porcelain", "--untracked-files=all", "--", ".cargo/"):
            raise ValueError(".cargo/ contains uncommitted changes")

    def _event(self, event_type, **fields):
        self.run_ledger.append(dict(event_type=event_type, **fields))

    def _status(self, status, **fields):
        if status == "completed":
            _remove_worktree(self.repo_root, self.directory / "bench-worktree")
        self._event("run_status", status=status, **fields)

    def _update(self, proposal, **fields):
        self._event("proposal_updated", proposal_id=proposal.proposal_id, **fields)

    def _kind_branch(self, kind):
        if self.kind_defs[kind].strategy == kinds.Strategy.SINGLE_GATE:
            return self.branch
        return f"{self.branch}-{kind}"

    def _ensure_stack(self, kind, state):
        branch = self._kind_branch(kind)
        ref = f"refs/heads/{branch}"
        if kind not in state.kind_baselines:
            baseline = _git(self.repo_root, "rev-parse", f"refs/heads/{self.branch}")
            self._event("stack_started", kind=kind, baseline_commit=baseline)
            state = self.run_ledger.derive_state()
        baseline = state.kind_baselines[kind]
        kept = state.kept_proposals.get(kind, [])
        expected = state.proposals[kept[-1]].proposal_commit if kept else baseline
        current = _run(self.repo_root, "git", "rev-parse", "--verify", ref, check=False)
        if current.returncode and not kept:
            _git(self.repo_root, "update-ref", ref, baseline, "")
        elif current.returncode or current.stdout.strip() != expected:
            raise ledger.LedgerError(f"stack branch does not match the ledger: {ref}")
        return baseline

    def enqueue_prepared_proposal(self, *, kind, proposal_commit, perspective, claim, diagnosis,
                                  parent_proposal_id=None):
        if kind not in self.kind_defs:
            raise ValueError(f"unknown kind: {kind}")
        state = self.run_ledger.derive_state()
        branch = self._kind_branch(kind)
        if branch != self.branch:
            if kind in state.completed_kinds or any(
                item.kind == kind and item.constituent_commits for item in state.proposals.values()
            ):
                raise ValueError(f"kind closed to submissions: {kind}")
            earlier = {name for name, definition in self.kind_defs.items()
                       if definition.order < self.kind_defs[kind].order}
            if (earlier - state.completed_kinds
                    or any(item.kind in earlier and item.status == "pending" for item in state.proposals.values())):
                raise ValueError(f"earlier kinds must finish before starting {kind}")
            self._ensure_stack(kind, state)
        baseline = _git(self.repo_root, "rev-parse", f"refs/heads/{branch}")
        commit = _git(self.repo_root, "rev-parse", "--verify", proposal_commit + "^{commit}")
        pid = self.run_ledger.next_proposal_id()
        self._event("proposal_registered", proposal_id=pid, kind=kind, proposal_commit=commit,
                    baseline_commit=baseline, perspective=perspective, claim=claim,
                    diagnosis=asdict(diagnosis),
                    parent_proposal_id=self.shared_ledger.normalize_parent(parent_proposal_id, self.name))
        self._ensure_proposal_ref(pid, commit)
        return pid

    def _ensure_proposal_ref(self, pid, commit):
        ref = f"refs/loop/{self.name}/proposals/{pid}"
        current = _run(self.repo_root, "git", "rev-parse", "--verify", ref, check=False)
        if current.returncode:
            _git(self.repo_root, "update-ref", ref, commit, "")
        elif current.stdout.strip() != commit:
            raise ledger.LedgerError(f"proposal ref does not match the ledger: {ref}")

    def _reconcile_sessions(self, state):
        for pid, proposal in state.proposals.items():
            self._ensure_proposal_ref(pid, proposal.proposal_commit)
        for session_id, event in state.pending_session_intents.items():
            checkout = self.directory / f"session-{session_id}"
            session_dir = self.directory / "sessions" / session_id
            scope = f"minase-loop-{session_id}.scope"
            if (
                not re.fullmatch(r"[A-Za-z0-9_-]+", session_id)
                or Path(event["worktree"]) != checkout
                or Path(event["session_dir"]) != session_dir
                or event["scope"] != scope
            ):
                raise ledger.LedgerError("invalid session intent paths or scope")
            branch_heads = event["branch_heads"]
            if not isinstance(branch_heads, dict) or not branch_heads or any(
                not isinstance(branch, str) or not isinstance(head, str)
                for branch, head in branch_heads.items()
            ):
                raise ledger.LedgerError("invalid session intent branch_heads")
            session.stop_scope(scope)
            _remove_worktree(self.repo_root, checkout)
            cost, verified = session.recover_session_cost(session_dir)
            if any(self._session_branch_changed(branch, head) for branch, head in
                   branch_heads.items()):
                self._status("needs_investigation", reason="loop branch changed during session")
            if not verified:
                self._status("needs_investigation", reason="unverified omp session cost")
            self._event(
                "session_finished", session_id=session_id, kind=event["kind"],
                outcome="interrupted", cost_usd=cost,
            )

    def _reconcile_branches(self, state):
        for pid, event in state.pending_branch_intents.items():
            proposal = state.proposals[pid]
            target = event["target_commit"]
            stacked = self._kind_branch(proposal.kind) != self.branch and not proposal.constituent_commits
            branch = self._kind_branch(proposal.kind) if stacked else self.branch
            ref = f"refs/heads/{branch}"
            if event["branch"] != branch or target != proposal.proposal_commit:
                raise ledger.LedgerError("branch advance does not match the proposal")
            current = _git(self.repo_root, "rev-parse", ref)
            if current != target:
                _git(self.repo_root, "update-ref", ref, target, proposal.baseline_commit)
            self._event("branch_advanced", proposal_id=pid, stacked=stacked,
                        constituent_commits=proposal.constituent_commits)

    def _notify(self, reason):
        if not self.config["notify_cmd"]:
            return
        try:
            subprocess.run(
                [*shlex.split(self.config["notify_cmd"]), reason],
                cwd=self.repo_root, stdin=subprocess.DEVNULL, check=True, timeout=60,
            )
        except (OSError, subprocess.SubprocessError) as error:
            print(f"Loop notification failed: {error}", file=sys.stderr)

    def _has_vast_history(self):
        return (bool(self.run_ledger.derive_state().pending_vast_intents)
                or any(owner == self.name for owner, _, _ in self.shared_ledger._reservations().values()))

    def _has_colab_history(self):
        state = self.run_ledger.derive_state()
        return bool(state.pending_colab_intents or self.run_ledger._colab_budget_entries()[0])

    def _should_check_vast(self):
        return self._has_vast_history() or (bool(self.config.get("alphazero_root")) and self.config["vast_budget_usd"] > 0)

    def _recover_colab(self):
        if not self._has_colab_history():
            return True

        def notify(reason):
            self._status("needs_investigation", reason=reason)
            self._notify(reason)

        return colab_rental.recover_colab_sessions(
            run_name=self.name, run_ledger=self.run_ledger, notify=notify,
            expected_account_email=self.config.get("colab_account_email"),
        )

    def reconcile_startup(self):
        colab_ok = self._recover_colab()
        if self._should_check_vast():
            self._recover_training_rentals()
        state = self.run_ledger.derive_state()
        if state.pending_vast_intents and state.run_status != "needs_investigation":
            self._status("needs_investigation", reason="unresolved vast creation intent")
            return
        if not colab_ok or state.run_status == "needs_investigation":
            return
        self._reconcile_sessions(self.run_ledger.derive_state())
        state = self.run_ledger.derive_state()
        if state.run_status == "needs_investigation":
            return
        self._reconcile_branches(state)
        state = self.run_ledger.derive_state()
        for kind in state.kind_baselines:
            try:
                self._ensure_stack(kind, state)
            except ledger.LedgerError as error:
                self._status("needs_investigation", reason=str(error))
                return
        for pid, event in state.pending_match_intents.items():
            path = self._match_path(pid, event["stage"])
            if path != Path(event["match_run_dir"]):
                raise ledger.LedgerError("match intent path does not match its proposal")
            seed = self.shared_ledger.allocate_seed(self.name, f'{pid}-{event["stage"]}')
            if seed != event["seed"]:
                raise ledger.LedgerError("match intent seed does not match its allocation")
        if state.pending_vast_intents and state.run_status != "needs_investigation":
            self._status("needs_investigation", reason="unresolved vast creation intent")

    def _match_path(self, pid, stage):
        return self.directory / "matches" / f"{pid}-{stage}"

    def _check_proposal(self, proposal, definition):
        diff = guards.inspect_proposal_commit(self.repo_root, proposal.baseline_commit, proposal.proposal_commit)
        if not diff.ok:
            return diff, diff.reason
        for verdict in (
            guards.check_commit_subject(diff.subject, definition.commit_types),
            guards.check_allowed_paths(diff.touched_paths, definition.allowed_paths, definition.excluded_paths),
            guards.check_added_lines_content(line for change in diff.files.values() for line in change.added_lines),
        ):
            if not verdict.ok:
                return diff, verdict.reason
        for change in diff.files.values():
            if change.path in definition.forbid_time_params_in or change.old_path in definition.forbid_time_params_in:
                verdict = guards.check_time_params_untouched(change.old_text, change.new_text, change.added_lines)
                if not verdict.ok:
                    return diff, verdict.reason
        return diff, None

    def _preflight(self, checkout, *, merge):
        cargo = ("compute", "cargo")
        if not merge:
            commands = [
                (*cargo, "fmt", "--all", "--check"),
                ("compute", self.config["clock_python"], "scripts/ci/check_clock_exceptions.py"),
                (*cargo, "nextest", "run", "--workspace"),
                ("compute", "scripts/ci/run_feature_only_tests.sh"),
            ]
        else:
            configurations = [
                ("-p", "minase-core"), ("-p", "minase"),
                ("-p", "minase", "--lib", "--no-default-features"),
                ("-p", "minase", "--lib", "--no-default-features", "--features", "embedded-pst-search"),
                ("-p", "minase", "--features", "embedded-pst-search,search-stats"),
            ]
            commands = [(*cargo, "doc", "--no-deps", *flags) for flags in configurations]
            commands += [
                (*cargo, "test", "--workspace", "--doc"),
                (*cargo, "test", "--doc", "-p", "minase", "--no-default-features"),
                (*cargo, "test", "--doc", "-p", "minase", "--no-default-features",
                 "--features", "embedded-pst-search"),
                (*cargo, "test", "--doc", "-p", "minase", "--features", "embedded-pst-search,search-stats"),
            ]
            commands += [("compute", "scripts/ci/check_msrv.sh", package) for package in ("minase-core", "minase")]
            commands += [(sys.executable, f"scripts/ci/{name}.py")
                         for name in ("check_workflow_tests", "check_engine_launches", "check_cfg_test")]
        for command in commands:
            env = {**os.environ, "RUSTDOCFLAGS": "-D warnings"} if command[:3] == (*cargo, "doc") else None
            _run(checkout, *command, env=env)

    def _external_measurement(self):
        entries = []
        for row in _run(self.repo_root, "ps", "-eo", "pid=,args=").stdout.splitlines():
            pid, command = row.strip().split(maxsplit=1)
            entries.append((int(pid), command))
        return match_exec.has_external_measurement_running(entries, own_pids={os.getpid()}, own_run_dir=None)

    def _concurrency(self):
        text = _run(self.repo_root, "lscpu", "-p=SOCKET,CORE").stdout
        cores = {line for line in text.splitlines() if line and not line.startswith("#")}
        return match_exec.compute_loop_concurrency(physical_cores=len(cores))

    def _manifest_verdict(self, manifest, proposal):
        return guards.check_manifest_resources(
            manifest, expected_threads=self.config["engine_threads"],
            expected_hash_mb=self.config["hash_mb"],
            expected_eval_sha256=_sha256(Path(self.config["eval_file"])),
            expected_candidate_commit=proposal.proposal_commit,
            expected_baseline_commit=proposal.baseline_commit,
        )

    def _remaining_seconds(self, state):
        return self.config["workstation_budget_hours"] * 3600 - sum(state.kind_seconds.values())

    def _must_stop(self, remaining_seconds):
        return (self.directory / "STOP").exists() or self._expired() or remaining_seconds <= 0

    def _execute_match(self, args, path, proposal, *, audit_manifest=None, finish_fixed_pairs=False):
        manifest_checked = False
        checked_pairs = set()
        error = None
        manifest_path = path / "manifest.json"
        remaining = self._remaining_seconds(self.run_ledger.derive_state())
        started = time.monotonic()
        terminated = False

        def request_stop(_signum, _frame):
            nonlocal terminated
            terminated = True

        previous = signal.signal(signal.SIGTERM, request_stop)
        try:
            with subprocess.Popen(args, cwd=self.repo_root, text=True, stdout=subprocess.PIPE,
                                  stderr=subprocess.PIPE, start_new_session=True) as process:
                def signal_group(sig):
                    if process.returncode is not None:
                        return
                    try:
                        os.killpg(process.pid, sig)
                    except ProcessLookupError:
                        pass

                stopping = False
                try:
                    while True:
                        try:
                            stdout, stderr = process.communicate(timeout=0.2)
                            break
                        except subprocess.TimeoutExpired:
                            pass
                        pair_fault = False
                        try:
                            if not manifest_checked and manifest_path.exists():
                                manifest = json.loads(manifest_path.read_text())
                                verdict = (audit_manifest(manifest) if audit_manifest is not None
                                           else self._manifest_verdict(manifest, proposal))
                                error = None if verdict.ok else verdict
                                manifest_checked = True
                            for record in (() if audit_manifest is not None else (path / "pairs").glob("*.json")):
                                if record not in checked_pairs:
                                    pair = json.loads(record.read_text())
                                    pair_fault |= any(match_exec.game_failures(game) for game in pair["games"])
                                    checked_pairs.add(record)
                        except (KeyError, TypeError, ValueError, OSError) as failure:
                            error = guards.Verdict(False, f"invalid match records: {failure}")
                        stop = ((self.directory / "STOP").exists() if finish_fixed_pairs
                                else self._must_stop(float("inf") if audit_manifest is not None
                                                     else remaining - (time.monotonic() - started)))
                        if terminated or error or pair_fault or stop:
                            stopping = True
                            for sig in (signal.SIGINT, signal.SIGTERM, signal.SIGKILL):
                                signal_group(sig)
                                try:
                                    stdout, stderr = process.communicate(timeout=2)
                                    break
                                except subprocess.TimeoutExpired:
                                    continue
                            else:
                                stdout, stderr = process.communicate()
                            break
                finally:
                    signal_group(signal.SIGKILL)
                    process.wait()
        finally:
            signal.signal(signal.SIGTERM, previous)
        if terminated:
            raise MatchInterrupted
        if error:
            return stdout, error, False
        if stopping or process.returncode in (0, 130, -signal.SIGINT):
            return stdout, None, process.returncode == 0 and not stopping
        error = guards.Verdict(False, f"match exited with code {process.returncode}: {stderr.strip()}")
        return stdout, error, False

    def _investigate(self, proposal, reason):
        self._update(proposal, status="needs_investigation", reason=reason)
        self._status("needs_investigation", reason=reason)

    def _measurement_error(self, proposal, verdict):
        reason = verdict.reason
        if verdict.side == "candidate":
            self._update(proposal, status="rejected", reason=reason)
        else:
            self._investigate(proposal, reason)

    def _expired(self):
        now = datetime.now(timezone.utc)
        return deadline_reached((_deadline(self.config["deadline"]) - now).total_seconds())

    def _measure(self, proposal, definition, diff):
        state = self.run_ledger.derive_state()
        if self._must_stop(self._remaining_seconds(state)):
            self._status("interrupted")
            return
        pid = proposal.proposal_id
        stage = "stc" if proposal.stage == "queued" else proposal.stage
        key = pid, stage
        path = self._match_path(pid, stage)
        settings = definition.settings
        target = proposal.target_pairs or settings["stc_max_pairs" if stage == "stc" else "ltc_initial_max_pairs"]
        seed = getattr(proposal, f"{stage}_seed")
        if seed is None:
            seed = self.shared_ledger.allocate_seed(self.name, f"{pid}-{stage}")
            self._event("intent_match_start", proposal_id=pid, stage=stage, match_run_dir=str(path), seed=seed)
        first = not (state.measurements_started - {key})
        self.shared_ledger.record_measurement_started(
            run_name=self.name, proposal_id=pid, parent_proposal_id=proposal.parent_proposal_id,
            patch_id=diff.patch_id, stage=stage,
            stack_members=(
                state.kept_proposals[proposal.kind] if proposal.constituent_commits else ()
            ),
        )
        if key not in state.measurements_started:
            gate_time = {}
            if proposal.constituent_commits and stage == "stc":
                gate_time["gate_remaining_hours"] = min(self._remaining_seconds(state),
                                                        self._deadline_remaining()) / 3600
            self._event("match_started", proposal_id=pid, stage=stage, **gate_time)
        binary = self.directory / "bin/minase"
        args = ["compute", str(binary), "match", "run"]
        if (path / "manifest.json").exists():
            try:
                manifest = json.loads((path / "manifest.json").read_text())
                if manifest["seed"] != seed:
                    raise ValueError("saved match seed does not match the allocation")
                verdict = self._manifest_verdict(manifest, proposal)
                invocations = json.loads((path / "invocations.json").read_text())
                if not isinstance(invocations, list):
                    raise ValueError("invalid match invocations")
            except (KeyError, TypeError, ValueError, OSError) as failure:
                self._investigate(proposal, f"invalid saved match records: {failure}")
                return
            if not verdict.ok:
                self._measurement_error(proposal, verdict)
                return
            args += ["--resume", str(path)]
            if invocations and target > invocations[-1]["target_pairs"]:
                args += ["--target-pairs", str(target)]
        else:
            path.parent.mkdir(parents=True, exist_ok=True)
            time_control = "10000+100" if stage == "stc" else "60000+200"
            option = f'EvalFile={self.config["eval_file"]}'
            args += ["--run-dir", str(path), "--seed", str(seed),
                     "--candidate", f"commit:{proposal.proposal_commit}",
                     "--baseline", f"commit:{proposal.baseline_commit}",
                     "--candidate-option", option, "--baseline-option", option,
                     "--rules", "JCSA", "--concurrency", str(self._concurrency()),
                     "--each", f"time={time_control}", "gsprt", "--max-pairs", str(target)]
        command_line = shlex.join(args)
        commands_path = path.parent / f"{path.name}.commands"
        with commands_path.open("a") as commands:
            commands.write(command_line + "\n")
            commands.flush()
            os.fsync(commands.fileno())
        stdout, error, _ = self._execute_match(args, path, proposal)
        if error:
            self._measurement_error(proposal, error)
            return
        try:
            summary = match_exec.parse_gsprt_stdout(stdout)
            if not (path / "summary.json").exists() and summary is None:
                self._status("interrupted")
                return
            records = match_exec.inspect_match_records(
                path, integrated_pairs=summary.pairs if summary is not None else None,
            )
        except ValueError as failure:
            self._investigate(proposal, str(failure))
            return
        verdict = self._manifest_verdict(records.manifest, proposal)
        if not verdict.ok:
            self._measurement_error(proposal, verdict)
            return
        ratios = guards.check_post_match_resource_ratios(records.games, max_ratio=settings["max_resource_ratio"])
        self._event("match_time_recorded", proposal_id=pid, stage=stage,
                    cumulative_seconds=records.active_wall_time_seconds,
                    cpu_ratio=ratios.cpu_ratio, rss_ratio=ratios.rss_ratio)
        if summary is not None and (
            summary.seed != seed
            or summary.pentanomial != records.integrated_pentanomial
            or summary.discarded_pairs != records.integrated_discarded_pairs
            or summary.failures != records.integrated_failures
        ):
            self._investigate(proposal, "match stdout does not agree with saved records")
            return
        ltc_h0_before = self.shared_ledger.consecutive_ltc_h0(before=(self.name, pid))
        decision = match_exec.decide_staged_gate(
            stage=stage, summary=summary, is_first_match_in_run=first,
            candidate_faults=records.candidate_failures.total, baseline_faults=records.baseline_failures.total,
            resource_ratio_exceeded=not ratios.ok or ratios.exceeded,
            modifies_existing_tests=guards.detect_existing_test_modification(diff.files),
            consecutive_ltc_h0_before=ltc_h0_before,
            stc_max_pairs=settings["stc_max_pairs"], current_target_pairs=target,
            ltc_extend_step_pairs=settings["ltc_extend_step_pairs"],
        )
        action = decision.action
        if summary is not None:
            destination = self.directory / "measurements"
            destination.mkdir(exist_ok=True)
            (destination / f"{pid}-{stage}.md").write_text(match_exec.render_measurement_markdown(
                title=f"{pid} {stage.upper()}", purpose=proposal.claim, command_line=commands_path.read_text().rstrip("\n"),
                gsprt=summary, inspection=records, conclusion=action.value,
            ))
        if action == match_exec.GateAction.NEEDS_INVESTIGATION:
            if (stage == "ltc" and summary is not None and summary.decision == "H0"
                    and not (records.candidate_failures.total or records.baseline_failures.total)
                    and ltc_h0_before >= 2):
                self.shared_ledger.record_proposal_outcome(run_name=self.name, proposal_id=pid,
                                                           stage=stage, outcome="H0")
                reason = "three consecutive LTC H0 results"
                self._update(proposal, status="rejected", reason=reason)
                self._status("needs_investigation", reason=reason)
            else:
                self._investigate(proposal, "engine failure in first match or on baseline side")
            return
        if action == match_exec.GateAction.RESUME_SAME_DIR:
            self._status("interrupted")
        elif action == match_exec.GateAction.EXTEND_LTC_PAIRS:
            if decision.next_target_pairs > 1_000_000:
                self._investigate(proposal, "LTC extension exceeds the allocated seed interval")
                return
            self._update(proposal, target_pairs=decision.next_target_pairs)
        elif action == match_exec.GateAction.ADVANCE_TO_LTC:
            self._update(proposal, stage="ltc", target_pairs=None, match_seconds=0)
        else:
            if summary is not None and not (records.candidate_failures.total or records.baseline_failures.total):
                outcome = "H0" if stage == "stc" and action == match_exec.GateAction.REJECT else summary.decision
                self.shared_ledger.record_proposal_outcome(run_name=self.name, proposal_id=pid,
                                                           stage=stage, outcome=outcome)
            if action == match_exec.GateAction.ADOPT:
                with _worktree(self.repo_root, self.directory / f"{pid}-checks", proposal.proposal_commit) as checkout:
                    try:
                        self._preflight(checkout, merge=True)
                    except subprocess.CalledProcessError as failure:
                        self._update(proposal, status="rejected", reason=_preflight_error(failure))
                        return
                self._event("intent_branch_advance", proposal_id=pid, branch=self.branch,
                            target_commit=proposal.proposal_commit)
                self.reconcile_startup()
            else:
                status = {
                    match_exec.GateAction.REJECT: "rejected",
                    match_exec.GateAction.HOLD_FOR_USER: "held",
                }[action]
                self._update(proposal, status=status, reason=action.value)

    @contextmanager
    def _guard_session_ledger(self):
        snapshot = self.run_ledger._bytes()
        digest = sha256(snapshot).hexdigest()
        try:
            yield
        finally:
            try:
                self.run_ledger.verify_unchanged(digest)
            except ledger.LedgerTamperedError as error:
                self.run_ledger.restore_after_tampering(snapshot, str(error))
                raise

    def _session_branch_changed(self, ref, parent):
        current = _run(self.repo_root, "git", "rev-parse", "--verify", ref, check=False)
        return current.returncode != 0 or current.stdout.strip() != parent

    def _deadline_remaining(self):
        return (_deadline(self.config["deadline"]) - datetime.now(timezone.utc)).total_seconds()

    def _run_session(self, state, kind, budget, omp):
        session_id = uuid4().hex
        ref = f"refs/heads/{self._kind_branch(kind)}"
        refs = {f"refs/heads/{self.branch}", ref}
        refs.update(f"refs/heads/{self._kind_branch(name)}" for name in state.kind_baselines)
        branch_heads = {branch: _git(self.repo_root, "rev-parse", branch) for branch in refs}
        parent = branch_heads[ref]
        prompt = session.build_session_prompt(
            kind=self.kind_defs[kind],
            ledger_summary=session.summarize_ledger_for_prompt(state, kind_name=kind),
            perspectives_text=(self.directory / "perspectives.md").read_text(encoding="utf-8"),
        )
        self._status("running")
        checkout = self.directory / f"session-{session_id}"
        session_dir = self.directory / "sessions" / session_id
        scope = f"minase-loop-{session_id}.scope"
        self._event(
            "intent_session_start", session_id=session_id, kind=kind, scope=scope,
            worktree=str(checkout), session_dir=str(session_dir), parent=parent, branch_heads=branch_heads,
        )
        with _worktree(self.repo_root, checkout, parent):
            deadline_remaining = self._deadline_remaining()
            max_time = int(min(self.config["session_max_time_seconds"], deadline_remaining))
            if max_time < 1:
                self._event("session_finished", session_id=session_id, kind=kind,
                            outcome="interrupted", cost_usd=0)
                return
            started = time.monotonic()
            with self._guard_session_ledger():
                result = omp(
                    worktree=checkout, session_dir=session_dir, scope=scope,
                    prompt=prompt, max_time=max_time,
                    hard_timeout=min(deadline_remaining, max_time + 30),
                    max_cost=min(budget, self.config["session_max_cost_usd"]),
                )
            elapsed = time.monotonic() - started
            output = result.output
            failure = result.failure
            commit = None
            branch_changed = any(self._session_branch_changed(branch, head)
                                 for branch, head in branch_heads.items())
            if branch_changed:
                failure = session.SessionOutputError("loop branch changed during session")
                output = None
            if not result.cost_verified:
                failure = session.SessionOutputError("unverified omp session cost")
                output = None
            if output is not None:
                head = _git(checkout, "rev-parse", "HEAD")
                if output.outcome == "submit":
                    ancestry = _git(checkout, "rev-list", "--parents", "-n", "1", head).split()
                    if head == parent or ancestry != [head, parent]:
                        failure = session.SessionOutputError("submit requires one commit on the current parent")
                    else:
                        commit = head
                elif head != parent:
                    failure = session.SessionOutputError("terminal outcome requires unchanged HEAD")
            if branch_changed or not result.cost_verified:
                self._status("needs_investigation", reason=str(failure))
            self._event(
                "session_finished", kind=kind, session_id=session_id, cost_usd=result.cost_usd,
                elapsed_seconds=elapsed,
                outcome=("interrupted" if isinstance(failure, session.SessionInterrupted)
                         else "failed" if failure else output.outcome),
                reason=str(failure) if failure else output.reason,
                out_of_scope_ideas=output.out_of_scope_ideas if output else None,
            )
            if isinstance(failure, session.SessionInterrupted):
                raise MatchInterrupted
            if failure:
                return
            if commit is not None:
                self.enqueue_prepared_proposal(
                    kind=kind, proposal_commit=commit, perspective=output.perspective,
                    claim=output.claim, diagnosis=output.diagnosis,
                    parent_proposal_id=output.parent_proposal_id,
                )
            elif output.outcome == "needs_user":
                self._status("needs_investigation", reason=output.reason)

    def _bench_proposal(self, proposal, definition, diff, state):
        pid = proposal.proposal_id
        kind = proposal.kind
        if guards.detect_existing_test_modification(diff.files):
            self._update(proposal, status="held", reason="modifies existing tests")
            return
        baseline = self._ensure_stack(kind, state)
        branch = self._kind_branch(kind)
        if _git(self.repo_root, "rev-parse", f"refs/heads/{branch}") != proposal.baseline_commit:
            self._update(proposal, status="rejected", reason="proposal parent is no longer the stack head")
            return
        settings = definition.settings
        attempts = state.bench_attempts.get(pid, [])
        while ledger.bench_should_retry(attempts):
            while attempts and self._external_measurement():
                state_now = self.run_ledger.derive_state()
                if self._must_stop(self._remaining_seconds(state_now)):
                    raise MatchInterrupted
                if state_now.run_status != "waiting_for_machine":
                    self._status("waiting_for_machine")
                time.sleep(1)
            if self._must_stop(self._remaining_seconds(self.run_ledger.derive_state())):
                raise MatchInterrupted
            output = self.directory / f"{pid}-bench-{len(attempts) + 1}.json"
            output.unlink(missing_ok=True)
            command = (
                "compute", sys.executable, str(self.directory / "bench/bench_compare.py"),
                "--reference", baseline, "--baseline", baseline, "--parent", proposal.baseline_commit,
                "--rounds", str(settings["bench_rounds"]), "--cpu", str(self.config["bench_cpu"]),
                "--eval-file", self.config["eval_file"], "--json", str(output),
            )
            checkout = self.directory / "bench-worktree"
            if _bench_worktree_reusable(self.repo_root, checkout):
                _git(checkout, "checkout", "--detach", "--force", proposal.proposal_commit)
                _git(checkout, "clean", "-fdx", "-e", "target")
                (checkout / "target/release/minase").unlink(missing_ok=True)
            else:
                _remove_worktree(self.repo_root, checkout)
                _git(self.repo_root, "worktree", "add", "--detach", str(checkout), proposal.proposal_commit)
            self._status("running")
            result = self._run_timed_bench(checkout, kind, command, proposal_id=pid)
            messages = result.stdout + "\n" + result.stderr
            record = {}
            mismatches = None
            try:
                data = json.loads(output.read_text())
                if isinstance(data, dict):
                    mismatches = data.get("mismatches")
                report = _parse_bench_compare_report(data)
            except (OSError, ValueError) as error:
                report = None
                record["error"] = str(error)
            if (isinstance(mismatches, list) and mismatches or "MISMATCH:" in messages
                    or "bench position lists differ" in messages):
                decision = "mismatch"
            elif result.returncode or report is None:
                decision = "measurement_failed"
                record.update(returncode=result.returncode, output=messages.strip())
            elif definition.strategy == kinds.Strategy.STACKED_GATE:
                decision = decide_speed_bench(report, max_parent_nps_width=settings["max_parent_nps_width"])
            else:
                decision = decide_cleanup_bench(
                    report, kept_commits_so_far=len(state.kept_proposals.get(kind, [])), **{
                        key: settings[key] for key in
                        ("max_parent_nps_width", "min_baseline_nps_ratio", "max_kept_commits")
                    },
                )
            if report is not None:
                record.update(asdict(report))
            if decision == "mismatch":
                record.update(mismatches=mismatches, output=messages.strip())
            if decision in ("keep", "reject", "mismatch", "cap_reached"):
                self.shared_ledger.record_measurement_started(
                    run_name=self.name, proposal_id=pid, parent_proposal_id=proposal.parent_proposal_id,
                    patch_id=diff.patch_id, stage="bench",
                )
            record["decision"] = decision
            self._event("bench_attempt", proposal_id=pid, **record)
            attempts = [*attempts, record]
        decision = attempts[-1]["decision"]
        if decision == "keep":
            self._event("intent_branch_advance", proposal_id=pid, branch=branch,
                        target_commit=proposal.proposal_commit)
            self.reconcile_startup()
        elif decision == "measurement_failed":
            self._investigate(proposal, "bench measurement failed after retry")
        else:
            self._update(proposal, status="rejected", reason=decision)
            if (decision == "invalid_width"
                    and self.run_ledger.derive_state().invalid_width_streaks[kind] >= 2):
                self._status("needs_investigation", reason=f"two invalid bench widths for {kind}")

    def _run_timed_bench(self, checkout, kind, command, **fields):
        remaining = self._remaining_seconds(self.run_ledger.derive_state())
        if self._must_stop(remaining):
            raise MatchInterrupted
        started = time.monotonic()
        terminated = False

        def request_stop(_signum, _frame):
            nonlocal terminated
            terminated = True

        previous = signal.signal(signal.SIGTERM, request_stop)
        try:
            with subprocess.Popen(command, cwd=checkout, text=True, stdout=subprocess.PIPE,
                                  stderr=subprocess.PIPE, start_new_session=True) as process:
                try:
                    while not terminated and not self._must_stop(remaining - (time.monotonic() - started)):
                        try:
                            stdout, stderr = process.communicate(timeout=0.2)
                        except subprocess.TimeoutExpired:
                            continue
                        if not terminated:
                            return subprocess.CompletedProcess(command, process.returncode, stdout, stderr)
                    raise MatchInterrupted
                except (MatchInterrupted, KeyboardInterrupt):
                    try:
                        os.killpg(process.pid, signal.SIGKILL)
                    except ProcessLookupError:
                        pass
                    raise
        except OSError as error:
            return subprocess.CompletedProcess(command, 1, "", str(error))
        finally:
            signal.signal(signal.SIGTERM, previous)
            self._event("kind_time_recorded", kind=kind,
                        workstation_seconds=time.monotonic() - started, **fields)

    def _finish_kind(self, definition, state):
        kind = definition.name
        kept = state.kept_proposals.get(kind, [])
        gate = next((item for item in state.proposals.values()
                     if item.kind == kind and item.constituent_commits), None)
        if gate is not None:
            self._event("kind_completed", kind=kind, decision=gate.status)
            return
        if not kept:
            self._event("kind_completed", kind=kind, decision="empty")
            return
        baseline = self._ensure_stack(kind, state)
        commits = [state.proposals[pid].proposal_commit for pid in kept]
        self._status("running")
        result = self._run_timed_bench(self.repo_root, kind, (
            "compute", sys.executable, str(self.directory / "bench/check_bench_unchanged.py"),
            "--direct", baseline, commits[-1],
        ))
        if result.returncode:
            self._status("needs_investigation",
                         reason=f"{kind} search results check failed: {(result.stdout + result.stderr)[-4096:]}")
            return
        if definition.strategy == kinds.Strategy.STACKED_REVIEW:
            self._event("kind_completed", kind=kind, decision="review")
            return
        ratio = state.bench_attempts[kept[-1]][-1]["candidate_vs_baseline_nps"]
        state = self.run_ledger.derive_state()
        workstation_hours = self._remaining_seconds(state) / 3600
        deadline_hours = self._deadline_remaining() / 3600
        if not should_run_speed_staged_gate(
            candidate_vs_baseline_nps=ratio,
            remaining_workstation_hours=workstation_hours,
            remaining_deadline_hours=deadline_hours,
            min_cumulative_nps_gain=definition.settings["min_cumulative_nps_gain"],
            min_remaining_gate_hours=definition.settings["min_remaining_gate_hours"],
        ):
            self._event("kind_completed", kind=kind, decision="gate_skipped",
                        candidate_vs_baseline_nps=ratio,
                        gate_remaining_hours=min(workstation_hours, deadline_hours),
                        skip_reason=("insufficient_gain"
                                     if ratio < 1.0 + definition.settings["min_cumulative_nps_gain"]
                                     else "insufficient_time"))
            return
        pid = self.run_ledger.next_proposal_id()
        self._event(
            "proposal_registered", proposal_id=pid, kind=kind, proposal_commit=commits[-1],
            baseline_commit=baseline, perspective="stacked_gate",
            claim=f"{kind} stack staged gate", parent_proposal_id=None, constituent_commits=commits,
            diagnosis=asdict(ledger.Diagnosis("bench", str(ratio), "cumulative NPS ratio")),
        )
        self._ensure_proposal_ref(pid, commits[-1])

    def _stack_gate_diff(self, proposal):
        patch = subprocess.run(
            ["git", "diff", "--no-ext-diff", "--no-textconv", proposal.baseline_commit,
             proposal.proposal_commit], cwd=self.repo_root, check=True, capture_output=True,
        ).stdout
        patch_id = subprocess.run(
            ["git", "patch-id", "--stable"], cwd=self.repo_root, input=patch,
            check=True, capture_output=True,
        ).stdout.split()
        if not patch_id:
            raise ledger.LedgerError("stack gate has an empty patch")
        return guards.ProposalDiff(True, patch_id=patch_id[0].decode("ascii"))

    def _notify_vast(self, reason):
        self._event("vast_rental_disabled", reason=reason)
        self._notify(reason)

    def _recover_training_rentals(self):
        state = self.run_ledger.derive_state()
        try:
            ok, instances = zero_vast.check_auth_and_list_instances()
        except Exception as error:
            self._notify_vast(f"Vast instance listing failed: {error}")
            return False
        if not ok:
            self._notify_vast("Vast authentication expired")
            if state.pending_vast_intents:
                self._status("needs_investigation", reason="Vast rental deletion unconfirmed")
            return False
        branches = state.training_branches
        intents = state.pending_vast_intents
        by_label = {item["label"]: branches.get(item["branch_id"]) for item in intents.values()
                    if "branch_id" in item}
        matched = {item["id"]: item for item in instances
                   if zero_vast.is_run_instance_label(item.get("label"), self.name)}

        def save_rental(branch, **fields):
            branch.rental = branch.rental | fields
            self._event("training_branch_updated", branch_id=branch.branch_id, rental=branch.rental)

        def salvage(instance):
            branch = by_label.get(instance["label"])
            instance_id = instance["id"]
            stopped = instance.get("actual_status") in ("stopped", "exited")
            if branch is None:
                if not stopped:
                    zero_vast.common.stop(instance_id)
                    raise RuntimeError("untracked running Vast instance requires manual inspection")
                raise RuntimeError("untracked stopped Vast instance requires manual inspection")
            phase = branch.rental.get("phase")
            if branch.rental and branch.rental.get("instance_id") is None:
                save_rental(branch, instance_id=instance_id)
            if phase in ("salvaged", "destroying", "destroyed") or not branch.rental.get("jobs_started"):
                return
            directory = self.directory / "training" / branch.branch_id
            try:
                if branch.rental.get("transfer_cap_exceeded"):
                    raise zero_vast.TransferCapExceededError("transfer cap exceeded; manual salvage required before deletion")
                message = ("transfer journal unavailable for stopped instance recovery" if stopped
                           else "transfer journal unavailable for running instance recovery")
                if branch.rental.get("journal_corrupt"):
                    raise ValueError(message)
                try:
                    journal = rental.TransferJournal.load(directory / "transfers.json")
                except Exception as error:
                    save_rental(branch, journal_corrupt=True)
                    raise ValueError(message) from error
                if stopped:
                    tracker = journal.tracker
                    if tracker.download_bytes_cap - tracker.downloaded < branch.rental["transfer"]["download_bytes_cap"] // 2:
                        raise zero_vast.TransferCapExceededError("insufficient download allowance for stopped instance copy")
                    salvage_dest = (directory / "salvage").resolve()
                    with tempfile.TemporaryDirectory(dir=directory, prefix=".salvage-copy-") as temporary:
                        copy_dest = Path(temporary).resolve() / "copy"
                        copy_dest.mkdir()
                        zero_vast.common.copy(instance_id, f"/workspace/az/{instance['label']}", copy_dest)
                        zero_vast._reject_symlinks(copy_dest)
                        files = [path for path in copy_dest.rglob("*") if not path.is_dir()]
                        journal.record("download", sum(map(zero_vast._size, files)))
                        for path in files:
                            target = salvage_dest / path.relative_to(copy_dest)
                            target.parent.mkdir(parents=True, exist_ok=True)
                            path.replace(target)
                else:
                    host, port = zero_vast.common.ssh_address(instance_id, 60)
                    remote = rental.Remote(host, port, journal)
                    remote.salvage(Path(self.config["alphazero_root"]), directory / "salvage", instance["label"])
                save_rental(branch, phase="salvaged")
            except Exception as failure:
                if not stopped:
                    try:
                        zero_vast.common.stop(instance_id)
                        save_rental(branch, stopped_at=time.time())
                    except Exception as error:
                        self._notify_vast(f"Vast instance {instance_id}: stop unconfirmed: {error}")
                if isinstance(failure, zero_vast.TransferCapExceededError):
                    save_rental(branch, transfer_cap_exceeded=True)
                raise

        def destroy(instance_id):
            instance = matched[instance_id]
            branch = by_label.get(instance["label"])
            if instance.get("actual_status") not in ("stopped", "exited"):
                zero_vast.common.stop(instance_id)
                if branch and branch.rental:
                    save_rental(branch, stopped_at=time.time())
            zero_vast.common.destroy(instance_id)

        outcome = zero_vast.reconcile_run_instances(
            run_name=self.name, instances=list(matched.values()), salvage_fn=salvage,
            destroy_fn=destroy, notify_fn=self._notify_vast,
        )
        remaining_labels = {matched[instance_id]["label"] for instance_id in outcome.remaining_ids}
        reservations = self.shared_ledger._reservations()
        for reservation, intent in intents.items():
            label = intent["label"]
            if label in remaining_labels:
                continue
            branch = branches.get(intent.get("branch_id"))
            early = branch is None or not branch.rental or branch.rental.get("instance_id") is None
            cost_estimated = False
            if reservation in reservations:
                _, _, actual = reservations[reservation]
                if actual is None:
                    if early:
                        actual = 0.0
                    else:
                        stopped = branch.rental.get("stopped_at")
                        actual = branch.rental.get("actual_cost_usd")
                        if actual is None and branch.result:
                            actual = branch.result["actual_cost_usd"]
                        if actual is None:
                            info = branch.rental
                            offer = info["offer"]
                            transfer_cost = info["quote"]["transfer_cap_usd"]
                            if not info.get("journal_corrupt"):
                                try:
                                    journal = rental.TransferJournal.load(
                                        self.directory / "training" / branch.branch_id / "transfers.json",
                                    )
                                    transfer_cost = journal.cost(offer)
                                except Exception:
                                    save_rental(branch, journal_corrupt=True)
                            now = time.time()
                            if stopped is None:
                                stopped = max(info.get("last_alive_at", info["started"]),
                                              min(now, info.get("self_stop", now) + 1800))
                                cost_estimated = True
                            actual = zero_vast.compute_actual_vast_cost(
                                offer, started=info["started"], stopped_at=stopped, destroyed_at=now,
                                disk_gb=self.kind_defs["training"].settings["disk_gb"],
                                transfer_cost_usd=transfer_cost,
                            )
                        save_rental(branch, phase="destroyed", actual_cost_usd=actual,
                                    **({"stopped_at": stopped} if stopped is not None and branch.rental.get("stopped_at") is None else {}))
                    self.shared_ledger.settle_vast_budget(reservation_id=reservation, actual_cost_usd=actual)
            if early and branch and branch.verdict in ("queued", "renting"):
                self._event("training_branch_updated", branch_id=branch.branch_id, verdict="queued",
                            rental={}, reason=None)
            elif branch and branch.verdict == "renting":
                self._event("training_branch_updated", branch_id=branch.branch_id, verdict="held",
                            reason="recovered interrupted training rental")
            self._event("vast_reconciled", reservation_id=reservation, cost_estimated=cost_estimated)
        if not outcome.all_destroyed or self.run_ledger.derive_state().pending_vast_intents:
            self._status("needs_investigation", reason="Vast rental deletion or settlement unconfirmed")
            return False
        return True

    def _verify_training_inputs(self):
        try:
            self._check_cargo(self.repo_root)
            if _sha256(Path(self.config["eval_file"])) != self.config["eval_sha256"]:
                raise ValueError("EvalFile SHA-256 mismatch")
            harness = self.directory / "bin/minase"
            if not harness.is_file() or _sha256(harness) != self.config["minase_sha256"]:
                raise ValueError("pinned minase SHA-256 mismatch")
        except (OSError, ValueError, subprocess.SubprocessError) as error:
            self._status("needs_investigation", reason=str(error))
            raise TrainingInputsChanged(str(error)) from error

    def _run_training_kind(self, definition):
        self._verify_training_inputs()
        config = definition.settings
        root = Path(self.config["alphazero_root"])
        commit = self.config["start_commit"]
        harness = self.directory / "bin/minase"

        def running():
            return not (self.directory / "STOP").exists() and not self._expired()

        def may_rent():
            state = self.run_ledger.derive_state()
            return (running() and state.run_status != "needs_investigation"
                    and self._started_candidate_ranking_count(state) < config["top_branches_to_extend"]
                    and state.kind_seconds.get(definition.name, 0)
                    < self.config["kind_limits"].get(definition.name, float("inf")) * 3600
                    and can_start_work(self._deadline_remaining(), (config["estimated_branch_hours"] + 10
                        + retrospective.estimate_end_of_run_hours(retrospective.count_loop_adoptions(state))) * 3600))

        def submit():
            while True:
                state = self.run_ledger.derive_state()
                limit = self.config["kind_limits"].get(definition.name, float("inf")) * 3600
                budget = min(self.config["session_max_cost_usd"],
                             self.config["session_budget_usd"] - state.session_cost_usd)
                seconds = int(min(self.config["session_max_time_seconds"], self._deadline_remaining()))
                if (not running() or state.run_status == "needs_investigation"
                        or definition.name in state.exhausted_kinds or definition.name in state.disabled_kinds
                        or budget <= 0 or seconds < 1 or state.kind_seconds.get(definition.name, 0) >= limit
                        or self._must_stop(self._remaining_seconds(state))):
                    return []
                session_id = f"training-{uuid4().hex}"
                directory = self.directory / "sessions" / session_id
                text = session.build_training_session_prompt(
                    kind=definition,
                    ledger_summary=session.summarize_training_branches_for_prompt(state),
                    perspectives_text=(self.directory / "perspectives.md").read_text(encoding="utf-8"),
                )
                scope = f"minase-loop-{session_id}.scope"
                checkout = self.directory / f"session-{session_id}"
                refs = {f"refs/heads/{self.branch}", *(
                    f"refs/heads/{self._kind_branch(name)}" for name in state.kind_baselines
                )}
                heads = {ref: _git(self.repo_root, "rev-parse", ref) for ref in refs}
                self._event("intent_session_start", session_id=session_id, kind=definition.name,
                            session_dir=str(directory), worktree=str(checkout), scope=scope,
                            parent=commit, branch_heads=heads)
                with _worktree(self.repo_root, checkout, commit):
                    with self._guard_session_ledger():
                        result = session.run_omp_session(
                            worktree=checkout, session_dir=directory, prompt=text, max_cost=budget,
                            max_time=seconds, scope=scope, training_kind=definition,
                        )
                    modified = (_git(checkout, "rev-parse", "HEAD") != commit
                                or bool(_git(checkout, "status", "--porcelain", "--untracked-files=all")))
                interrupted = isinstance(result.failure, session.SessionInterrupted)
                failure = session.SessionOutputError("training session must not modify repository") if modified else result.failure
                output = result.output if failure is None and not interrupted else None
                outcome = "interrupted" if interrupted else output.outcome if output else "failed"
                self._event("session_finished", kind=definition.name, session_id=session_id,
                            outcome=outcome, cost_usd=result.cost_usd,
                            reason=str(failure) if failure else None,
                            out_of_scope_ideas=output.out_of_scope_ideas if output else None)
                if any(self._session_branch_changed(ref, head) for ref, head in heads.items()):
                    self._status("needs_investigation", reason="loop branch changed during training session")
                    return []
                if interrupted:
                    raise MatchInterrupted
                if not result.cost_verified or outcome == "needs_user":
                    self._status("needs_investigation", reason=output.reason if output else "unverified training session cost")
                    return []
                if outcome != "failed":
                    return [(item.perspective, item.claim, item.diagnosis, item.settings)
                            for item in output.branches]

        def rent(branch):
            self._verify_training_inputs()
            try:
                result = rental.run_branch(
                    repo=self.repo_root, root=root, directory=self.directory / "training" / branch.branch_id,
                    commit=commit, kind=config, branch=branch, harness=harness,
                    record=lambda info: self._event("training_branch_updated", branch_id=branch.branch_id, rental=info),
                    notify=self._notify_vast, run_deadline=_deadline(self.config["deadline"]).timestamp(),
                    may_continue=lambda: (self._verify_training_inputs() is None and running()),
                )
            except Exception as error:
                self._notify_vast(f"{branch.rental['label']}: {error}")
                raise
            return VastBranchRunResult(**result)

        def colab_balance():
            snapshot = colab_ops.query_state()
            if (snapshot.account_email != self.config["colab_account_email"]
                    or snapshot.assignments or snapshot.consumption.assignments_count != 0):
                reason = "Colab account changed or has an existing assignment"
                self._status("needs_investigation", reason=reason)
                raise colab_ops.ColabError(reason)
            return snapshot.consumption.balance_cu

        def rent_colab(branch):
            return colab_rental.run_colab_branch(
                repo=self.repo_root, root=root, directory=self.directory / "training" / branch.branch_id,
                run_name=self.name, commit=commit, kind=config, branch=branch, gpu=self.config["colab_gpu"],
                run_ledger=self.run_ledger, run_colab_budget_cu=self.config["colab_budget_cu"], harness=harness,
                record=lambda info: self._event("training_branch_updated", branch_id=branch.branch_id, rental=info),
                notify=self._notify, run_deadline=_deadline(self.config["deadline"]).timestamp(),
                may_continue=lambda: (self._verify_training_inputs() is None and running()),
                expected_account_email=self.config["colab_account_email"],
            )

        def evaluate(branch, seed, pairs):
            path = self.directory / "training" / branch.branch_id / "evaluation"
            provenance = dict(expected_seed=seed, expected_mcts_commit=config["mcts_commit"],
                              expected_alphabeta_commit=config["alphabeta_commit"],
                              expected_net_path=Path(branch.final_network_path),
                              expected_mcts_simulations=config["mcts_simulations"],
                              expected_nn_batch_size=config["mcts_nn_batch_size"],
                              expected_alphabeta_nodes=config["alphabeta_nodes"],
                              expected_max_ply=config["eval_max_ply"])
            completed_so_far = len(list((path / "pairs").glob("*.json")))
            if (path / "manifest.json").exists():
                zero_eval.validate_eval_manifest(path / "manifest.json", require_identities=True, **provenance)
                history = json.loads((path / "invocations.json").read_text(encoding="utf-8"))
                previous = history[-1]["target_pairs"]
                if previous > pairs:
                    raise ValueError(f"fixed evaluation already advanced past {pairs} pairs: {path}")
                command = zero_eval.build_alphabeta_resume_command(harness=harness, run_dir=path, target_pairs=pairs)
                if previous == pairs:
                    command = command[:-2]
                    summary = json.loads((path / "summary.json").read_text(encoding="utf-8"))
                    if summary["invocation_active"] is False and completed_so_far == pairs:
                        command = None
            else:
                cache_dir = path.parent / "trt-cache"
                cache_dir.mkdir(parents=True, exist_ok=True)
                command = zero_eval.build_alphabeta_match_command(
                    harness=harness, run_dir=path, net_path=Path(branch.final_network_path),
                    seed=seed, pairs=pairs, concurrency=config["mcts_eval_concurrency"],
                    mcts_commit=config["mcts_commit"], alphabeta_commit=config["alphabeta_commit"],
                    mcts_simulations=config["mcts_simulations"], nn_batch_size=config["mcts_nn_batch_size"],
                    alphabeta_nodes=config["alphabeta_nodes"], max_ply=config["eval_max_ply"],
                    nn_cache_dir=cache_dir,
                )
            if command is not None:
                while self._external_measurement():
                    if self._must_stop(self._remaining_seconds(self.run_ledger.derive_state())):
                        raise MatchInterrupted
                    if self.run_ledger.derive_state().run_status != "waiting_for_machine":
                        self._status("waiting_for_machine")
                    time.sleep(1)
                if self._must_stop(self._remaining_seconds(self.run_ledger.derive_state())):
                    raise MatchInterrupted
                if (pairs > config["screening_pairs"]
                        and not can_start_work(self._deadline_remaining(), (pairs - completed_so_far) / 100 * 3600)):
                    raise MatchInterrupted
                self._verify_training_inputs()
                self._status("running")
                started = time.monotonic()
                try:
                    inference = self.config["inference_env"]
                    zero_eval.validate_inference_env(inference)
                    env = zero_eval.build_inference_subprocess_env(os.environ, inference)
                    _run(self.repo_root, *command, env=env)
                finally:
                    self._event("kind_time_recorded", kind=definition.name, workstation_seconds=time.monotonic() - started)
            result = zero_eval.inspect_fixed_eval(
                path, max_discarded_ratio=config["max_discarded_pair_ratio"],
                min_score_rate=config["min_eval_score_rate"], max_score_rate=config["max_eval_score_rate"],
                **provenance,
            )
            if result.attempted_pairs != pairs:
                raise ValueError(f"incomplete fixed evaluation: {path}")
            return result

        zero_vast.verify_parent_reference(root / config["base_cycles_dir"], expected_last_cycle=config["branch_from"])
        zero_vast.ensure_source_archive(repo_root=self.repo_root, alphazero_root=root, commit=commit)
        coordinator = TrainingBranchCoordinator(
            run_name=self.name, alphazero_root=root, commit=commit, kind=definition,
            run_ledger=self.run_ledger, shared_ledger=self.shared_ledger,
            run_vast_budget_usd=self.config["vast_budget_usd"],
            external_rl3_spent_usd=self.config["external_rl3_spent_usd"],
            offers_fn=lambda: rental.list_offers(disk_gb=config["disk_gb"]),
            session_fn=submit, rent_fn=rent, eval_fn=evaluate, can_rent=may_rent,
            run_colab_budget_cu=self.config["colab_budget_cu"],
            colab_gpu=self.config["colab_gpu"], colab_balance_fn=colab_balance, colab_rent_fn=rent_colab,
            colab_notify_fn=self._notify,
            ranking_started_fn=lambda branch: self._branch_ranking_started(
                branch.branch_id, branch, ranking_pairs=config["ranking_pairs"],
            ),
        )
        self._status("running")
        coordinator.run_all()
        state = self.run_ledger.derive_state()
        controls = [state.training_branches.get(key) for key in ("control-1", "control-2")]
        held = next((branch for branch in controls if branch and branch.verdict == "held"), None)
        if state.run_status in ("needs_investigation", "interrupted"):
            return
        if held:
            self._status("needs_investigation", reason=held.reason)
        elif state.vast_disabled_reason and self.config["colab_budget_cu"] == 0:
            self._status("needs_investigation", reason=state.vast_disabled_reason)
        elif state.colab_disabled_reason and self.config["vast_budget_usd"] == 0:
            self._status("needs_investigation", reason=state.colab_disabled_reason)
        elif state.vast_disabled_reason and state.colab_disabled_reason:
            self._status("needs_investigation", reason=f"{state.colab_disabled_reason}; {state.vast_disabled_reason}")
        elif state.pending_vast_intents:
            self._status("needs_investigation", reason="Vast rental deletion or settlement unconfirmed")
        elif state.pending_colab_intents:
            self._status("needs_investigation", reason="Colab rental stop or settlement unconfirmed")
        elif state.run_status == "running":
            if not running() or not all(branch and branch.verdict in ("screened", "ranked") for branch in controls):
                self._status("interrupted")
            else:
                self._event("kind_completed", kind=definition.name, decision="training finished")

    def run(self, *, max_proposals=None):
        with acquire_loop_lock(self.data_loop_dir):
            try:
                self.reconcile_startup()
                if self.run_ledger.derive_state().run_status == "interrupted":
                    self._status("ready")
                completed = 0
                while max_proposals is None or completed < max_proposals:
                    state = self.run_ledger.derive_state()
                    if state.run_status in ("needs_investigation", "completed"):
                        return
                    undecided = (
                        any(item.status == "pending" for item in state.proposals.values())
                        or any(item.verdict in ("queued", "trained", "renting") for item in state.training_branches.values())
                        or any(state.kept_proposals.get(name) for name in self.kind_defs.keys() - state.completed_kinds)
                    )
                    if (self.directory / "STOP").exists():
                        self._status("interrupted")
                        return
                    if self._expired() or sum(state.kind_seconds.values()) >= self.config["workstation_budget_hours"] * 3600:
                        if undecided:
                            self._status("interrupted")
                            return
                        self._finalize_completion(via_finish=False)
                        return
                    if self._external_measurement():
                        if state.run_status != "waiting_for_machine":
                            self._status("waiting_for_machine")
                        time.sleep(1)
                        continue
                    proposal = None
                    budget = round(self.config["session_budget_usd"] - state.session_cost_usd, 12)
                    for kind, definition in self.kind_defs.items():
                        proposal = next((item for item in state.proposals.values()
                                         if item.kind == kind and item.status == "pending"), None)
                        if proposal is not None:
                            break
                        if kind not in state.completed_kinds:
                            break
                    else:
                        self._finalize_completion(via_finish=False)
                        return
                    if definition.strategy == kinds.Strategy.TRAINING_BRANCH:
                        controls = [state.training_branches.get(key) for key in ("control-1", "control-2")]
                        controls_done = all(
                            branch and branch.verdict in ("trained", "screened", "ranked") for branch in controls
                        )
                        if state.vast_disabled_reason and self.config["colab_budget_cu"] == 0 and self.config["vast_budget_usd"] > 0:
                            if state.pending_vast_intents or not controls_done:
                                self._status("needs_investigation", reason=state.vast_disabled_reason)
                                return
                        if state.colab_disabled_reason and self.config["vast_budget_usd"] == 0 and self.config["colab_budget_cu"] > 0:
                            if state.pending_colab_intents or not controls_done:
                                self._status("needs_investigation", reason=state.colab_disabled_reason)
                                return
                        if (self.config["vast_budget_usd"] > 0 or self.config["colab_budget_cu"] > 0) and self.config.get("alphazero_root"):
                            self._verify_training_inputs()
                            self._run_training_kind(definition)
                        else:
                            self._event("kind_completed", kind=kind, decision="training budget is zero")
                        if self.run_ledger.derive_state().run_status in ("interrupted", "needs_investigation"):
                            return
                        continue
                    if proposal is None:
                        limit = self.config["kind_limits"].get(kind, float("inf")) * 3600
                        cap = definition.settings.get("max_kept_commits", float("inf"))
                        may_submit = (
                            kind not in state.disabled_kinds and kind not in state.exhausted_kinds
                            and not any(item.kind == kind and item.constituent_commits
                                        for item in state.proposals.values())
                            and can_start_work(limit - state.kind_seconds.get(kind, 0), 1)
                            and len(state.kept_proposals.get(kind, [])) < cap
                            and budget > 0
                            and can_start_work(self._deadline_remaining(), session_start_required_seconds(
                                retrospective.count_loop_adoptions(state)
                            ))
                        )
                        if may_submit:
                            if definition.strategy != kinds.Strategy.SINGLE_GATE:
                                self._ensure_stack(kind, state)
                                state = self.run_ledger.derive_state()
                            self._run_session(state, kind, budget, session.OmpSessionRunner())
                            continue
                        self._finish_kind(definition, state)
                        continue
                    try:
                        self._check_cargo(self.repo_root)
                    except ValueError as failure:
                        self._status("needs_investigation", reason=str(failure))
                        return
                    if _sha256(Path(self.config["eval_file"])) != self.config["eval_sha256"]:
                        self._status("needs_investigation", reason="EvalFile SHA-256 mismatch")
                        return
                    binary = self.directory / "bin/minase"
                    if not binary.is_file() or _sha256(binary) != self.config["minase_sha256"]:
                        self._status("needs_investigation", reason="pinned minase SHA-256 mismatch")
                        return
                    self._status("running")
                    definition = self.kind_defs[proposal.kind]
                    if proposal.constituent_commits:
                        diff, reason = self._stack_gate_diff(proposal), None
                    else:
                        diff, reason = self._check_proposal(proposal, definition)
                    if reason is None and proposal.stage == "queued" and not proposal.constituent_commits:
                        verdict = self.shared_ledger.check_submission_allowed(
                            patch_id=diff.patch_id, parent_proposal_id=proposal.parent_proposal_id,
                            diagnosis=proposal.diagnosis, run_name=self.name, proposal_id=proposal.proposal_id,
                            registered_parents={
                                f"{self.name}:{item.proposal_id}": self.shared_ledger.normalize_parent(
                                    item.parent_proposal_id, self.name)
                                for item in state.proposals.values()
                            },
                        )
                        reason = verdict.reason
                        if reason is None:
                            with _worktree(self.repo_root, self.directory / f"{proposal.proposal_id}-checks",
                                           proposal.proposal_commit) as checkout:
                                try:
                                    self._preflight(checkout, merge=False)
                                except subprocess.CalledProcessError as failure:
                                    reason = _preflight_error(failure)
                    if reason is not None:
                        self._update(proposal, status="rejected", reason=reason)
                    elif proposal.constituent_commits or definition.strategy == kinds.Strategy.SINGLE_GATE:
                        self._measure(proposal, definition, diff)
                    else:
                        self._bench_proposal(proposal, definition, diff, state)
                    updated = self.run_ledger.derive_state()
                    if updated.run_status in ("interrupted", "needs_investigation"):
                        return
                    if updated.proposals[proposal.proposal_id].status != "pending":
                        completed += 1
                self._status("ready")
            except (ledger.LedgerTamperedError, TrainingInputsChanged):
                return
            except MatchInterrupted:
                self._status("interrupted")
            except KeyboardInterrupt:
                self._status("interrupted")
                raise
            except Exception as error:
                if self.run_ledger.derive_state().run_status == "running":
                    self._status("needs_investigation", reason=str(error))
                raise

    def _branch_ranking_started(self, branch_id, branch, *, ranking_pairs):
        return branch.ranking is not None or zero_eval.has_started_ranking_invocation(
            self.directory / "training" / branch_id / "evaluation", ranking_pairs=ranking_pairs,
        )

    def _started_candidate_ranking_count(self, state):
        if "training" not in self.kind_defs:
            return 0
        ranking_pairs = self.kind_defs["training"].settings["ranking_pairs"]
        return sum(
            1 for key, branch in state.training_branches.items()
            if key not in ("control-1", "control-2")
            and self._branch_ranking_started(key, branch, ranking_pairs=ranking_pairs)
        )

    def extend(self, *, deadline=None, add_workstation_budget_hours=0, add_vast_budget_usd=0,
               add_session_budget_usd=0, add_colab_budget_cu=0):
        with acquire_loop_lock(self.data_loop_dir):
            state = self.run_ledger.derive_state()
            if state.run_status not in ("interrupted", "needs_investigation"):
                raise ValueError("only interrupted runs can be extended")
            colab_add = ledger._amount(add_colab_budget_cu)
            vast_add = ledger._amount(add_vast_budget_usd)
            colab_budget = self.config["colab_budget_cu"]
            if (colab_add or vast_add) and not (colab_budget or self.config["vast_budget_usd"]):
                raise ValueError("cannot add training budget to a run started without training budget")
            if colab_add and not self.config["colab_gpu"]:
                raise ValueError("cannot add Colab CU to a run started without --colab-gpu")
            colab_ok = self._recover_colab()
            if self._should_check_vast():
                vast_ok = self._recover_training_rentals()
            elif state.pending_vast_intents:
                raise ValueError("the outstanding vast reservation must be reconciled first")
            else:
                vast_ok = True
            if not (colab_ok and vast_ok):
                return
            current = self.run_ledger.derive_state()
            if (current.pending_vast_intents or current.pending_colab_intents
                    or self.run_ledger.colab_budget_summary(colab_budget)["reserved_cu"] > 0
                    or any(owner == self.name and actual is None
                           for owner, _, actual in self.shared_ledger._reservations().values())):
                raise ledger.LedgerError("unresolved rental reservation remains after recovery")
            started_rankings = self._started_candidate_ranking_count(current)
            ranking_slots = (
                self.kind_defs["training"].settings["top_branches_to_extend"]
                if "training" in self.kind_defs else 0
            )
            if deadline is not None:
                if _deadline(deadline) <= _deadline(self.config["deadline"]):
                    raise ValueError("new deadline must be later")
                self.config["deadline"] = deadline
            self.config["workstation_budget_hours"] += ledger._amount(add_workstation_budget_hours)
            self.config["vast_budget_usd"] += vast_add
            self.config["colab_budget_cu"] = colab_budget + colab_add
            self.config["session_budget_usd"] += ledger._amount(add_session_budget_usd)
            if (self.config["vast_budget_usd"] or self.config["colab_budget_cu"]) and not self.config["notify_cmd"]:
                raise ValueError("a positive training budget requires a notification command")
            temporary = self.directory / "config.json.tmp"
            temporary.write_text(json.dumps(self.config) + "\n")
            temporary.replace(self.directory / "config.json")
            if current.vast_disabled_reason and self.config["vast_budget_usd"] > 0:
                self._event("vast_rental_enabled")
            if current.colab_disabled_reason and self.config["colab_budget_cu"] > 0:
                self._event("colab_rental_enabled")
            for kind_name in sorted(current.disabled_kinds):
                if (kind_name not in current.completed_kinds
                        and kind_name not in current.exhausted_kinds
                        and self.config["kind_limits"].get(kind_name, float("inf")) > 0
                        and not (kind_name == "training" and started_rankings > 0)):
                    self._event("kind_enabled", kind=kind_name)
            for branch_id, branch in current.training_branches.items():
                if branch.verdict != "held" or branch.screening is not None:
                    continue
                if branch_id in ("control-1", "control-2"):
                    if branch.final_network_path is None:
                        self._event("training_branch_updated", branch_id=branch_id, verdict="queued",
                                    rental={}, result=None, reason=None)
                    else:
                        self._event("training_branch_updated", branch_id=branch_id, verdict="queued", reason=None)
                elif ("training" not in current.completed_kinds
                      and branch.final_network_path is not None
                      and isinstance(branch.result, dict)
                      and branch.result.get("all_cycles_complete") is True
                      and started_rankings < ranking_slots):
                    self._event("training_branch_updated", branch_id=branch_id, verdict="queued", reason=None)
            if state.run_status == "needs_investigation":
                for proposal in state.proposals.values():
                    if proposal.status == "needs_investigation":
                        self._update(proposal, status="held")
                self._status("interrupted")

    def _wait_for_audit(self, binary, eval_file):
        while True:
            if (self.directory / "STOP").exists():
                raise MatchInterrupted
            if self._expired():
                return False
            if not self._external_measurement():
                break
            time.sleep(1)
        self._check_cargo(self.repo_root)
        if _sha256(eval_file) != self.config["eval_sha256"]:
            raise ValueError("audit evaluation file SHA-256 mismatch")
        if _sha256(binary) != self.config["minase_sha256"]:
            raise ValueError("audit harness SHA-256 mismatch")
        return True

    def _audit_paths(self, name):
        path = self.directory / "matches" / name
        return path, path.with_suffix(".commands"), self.directory / "measurements" / f"{name}.md"

    def _prepare_completion_audit(self, name, commit, *, via_finish):
        path, commands, report = self._audit_paths(name)
        if not path.exists():
            return False
        if not all((path / filename).is_file() for filename in ("manifest.json", "invocations.json", "summary.json")):
            if any((path / "pairs").glob("*.json")):
                raise ValueError(f"{path}: audit metadata missing with saved pairs")
            if not via_finish:
                shutil.rmtree(path)
            return False
        manifest = json.loads((path / "manifest.json").read_text())
        identity = manifest["candidate"]["identity"]
        old_commit = identity["hash"]
        if identity["kind"] != "commit":
            raise ValueError(f"{path}: invalid audit candidate identity")
        if old_commit == commit:
            return True
        start = self.config["start_commit"]
        ancestors = _git(self.repo_root, "rev-list", f"{start}..{commit}").splitlines()
        if name == "audit-hachu-start" or old_commit not in ancestors:
            raise ValueError(f"{path}: audit candidate is outside the loop ancestry")
        if not via_finish:
            archive = path.with_name(f"superseded-{name}-{old_commit[:12]}")
            if archive.exists():
                raise ValueError(f"{archive}: audit archive already exists")
            path.rename(archive)
            for artifact in (commands, report):
                if artifact.exists():
                    artifact.rename(archive / artifact.name)
        return False

    def _run_completion_audit(self, name, commit, *, resume, baseline=None, via_finish=False):
        if via_finish and not resume:
            return None
        path, commands, report = self._audit_paths(name)
        binary = self.directory / "bin/minase"
        eval_file = Path(self.config["eval_file"])
        measurement_id = name if name == "audit-hachu-start" else f"{name}-{commit[:12]}"
        seed = self.shared_ledger.allocate_seed(self.name, measurement_id)
        eval_sha = self.config["eval_sha256"]
        hash_mb = self.config["hash_mb"]
        threads = self.config["engine_threads"]
        hachu = baseline is None
        hachu_inputs = dict(expected_eval_file=eval_file, expected_threads=threads,
                            expected_hachu_bin=self.config["hachu_bin"])
        manifest_path = path / "manifest.json"
        prefix = ["compute", str(binary), "match", "run"]
        saved_stdout = path / "audit-result.txt"

        def validate(manifest):
            if hachu:
                retrospective.check_hachu_manifest(manifest, seed, commit, eval_sha, hash_mb, **hachu_inputs)
                return guards.Verdict(True)
            limit = retrospective.time_limit(60000, 200)
            retrospective.check_audit_conditions(
                manifest, seed=seed, rules="JCSA",
                mode={"kind": "gsprt", "h0_elo": 0.0, "h1_elo": 10.0, "alpha": 0.05, "beta": 0.05},
                candidate_limit=limit, baseline_limit=limit,
            )
            for side in ("candidate", "baseline"):
                if ["EvalFile", str(eval_file)] not in manifest[side]["options"]:
                    raise ValueError(f"overall LTC {side} EvalFile does not match audit inputs")
            result = guards.check_manifest_resources(
                manifest, expected_threads=threads, expected_hash_mb=hash_mb,
                expected_eval_sha256=eval_sha, expected_candidate_commit=commit,
                expected_baseline_commit=baseline,
            )
            if not result.ok:
                raise ValueError(result.reason)
            return result

        def command_history():
            return commands.read_text().rstrip() if commands.is_file() else ""

        def render_hachu(*, allow_replayed_active=False):
            summary = retrospective.inspect_hachu_benchmark(
                path, expected_seed=seed, expected_candidate_commit=commit,
                expected_eval_sha256=eval_sha, expected_hash_mb=hash_mb,
                allow_replayed_active=allow_replayed_active, **hachu_inputs,
            )
            markdown = retrospective.render_hachu_markdown(
                name, commit, seed, summary, command_line=command_history(),
            )
            report.write_text(markdown)
            return f"### {name}\n" + markdown.partition("\n")[2].rstrip() + "\n"

        def render_overall(summary, records):
            report.write_text(match_exec.render_measurement_markdown(
                title=name, purpose="実行全体の棋力を確認する。",
                command_line=command_history(), gsprt=summary, inspection=records,
                conclusion=f"判定は {summary.decision} だった。",
            ))
            return f"{name} の判定は {summary.decision} だった。"

        path.parent.mkdir(parents=True, exist_ok=True)
        report.parent.mkdir(parents=True, exist_ok=True)
        if resume:
            validate(json.loads(manifest_path.read_text()))
        if hachu:
            if resume:
                records = match_exec.inspect_match_records(path)
                if records.invocation_active is False and records.completed_pairs == 100:
                    return render_hachu()
            if via_finish:
                return None
            args = retrospective.build_hachu_handicap_command(
                harness=binary, run_dir=path, seed=seed, candidate_commit=commit,
                eval_file=eval_file, hachu_bin=self.config["hachu_bin"],
                concurrency=self._concurrency(), hash_mb=hash_mb,
            )
        else:
            settings = self.kind_defs["strength"].settings
            args = prefix + [
                "--run-dir", str(path), "--seed", str(seed),
                "--candidate", f"commit:{commit}", "--baseline", f"commit:{baseline}",
                "--candidate-option", f"EvalFile={eval_file}", "--baseline-option", f"EvalFile={eval_file}",
                "--rules", "JCSA", "--concurrency", str(self._concurrency()),
                "--candidate-hash", str(hash_mb), "--baseline-hash", str(hash_mb),
                "--max-ply", "4096", "--response-timeout", "120",
                "--each", "time=60000+200", "gsprt", "--max-pairs", str(settings["ltc_initial_max_pairs"]),
            ]
        resume_args = prefix + ["--resume", str(path)]
        if resume:
            args = resume_args
        # A verified clean run can leave the active flag set after replay.
        allow_replayed_active = not hachu and resume and saved_stdout.is_file()
        if allow_replayed_active:
            stdout = saved_stdout.read_text()
        elif via_finish:
            return None
        else:
            stdout = None

        while True:
            if stdout is None:
                if not self._wait_for_audit(binary, eval_file):
                    raise MatchInterrupted
                with commands.open("a") as log:
                    log.write(shlex.join(args) + "\n")
                    log.flush()
                    os.fsync(log.fileno())
                stdout, error, allow_replayed_active = self._execute_match(
                    args, path, None, audit_manifest=validate, finish_fixed_pairs=hachu,
                )
                if (self.directory / "STOP").exists():
                    raise MatchInterrupted
                if error:
                    raise ValueError(error.reason)
                if hachu:
                    return render_hachu(allow_replayed_active=allow_replayed_active)
                if self._expired() and not (path / "summary.json").is_file():
                    raise MatchInterrupted
            summary = match_exec.parse_gsprt_stdout(stdout)
            if summary is None:
                if self._expired() and not via_finish:
                    raise MatchInterrupted
                raise ValueError("missing overall LTC result")
            records = match_exec.inspect_match_records(path, integrated_pairs=summary.pairs)
            validate(records.manifest)
            if records.invocation_active and not allow_replayed_active:
                if via_finish:
                    return None
                if self._expired():
                    raise MatchInterrupted
            self._verify_audit_result(summary, records, seed, allow_replayed_active=allow_replayed_active)
            if summary.decision == "pending":
                target = records.invocations[-1]["target_pairs"]
                if self._expired() and not via_finish and summary.pairs != 1_000_000:
                    raise MatchInterrupted
                if type(target) is not int or summary.pairs != target:
                    raise ValueError("overall LTC stopped before reaching its target")
                if summary.pairs < 1_000_000:
                    if via_finish:
                        return None
                    target = min(1_000_000, target + settings["ltc_extend_step_pairs"])
                    args = resume_args + ["--target-pairs", str(target)]
                    # A restored intermediate result must not mask the next invocation.
                    saved_stdout.unlink(missing_ok=True)
                    stdout = None
                    continue
                if summary.pairs != 1_000_000:
                    raise ValueError("overall LTC exceeded its maximum target")
            if not via_finish and allow_replayed_active:
                pending = saved_stdout.with_suffix(".tmp")
                pending.write_text(stdout)
                pending.replace(saved_stdout)
            return render_overall(summary, records)

    @staticmethod
    def _verify_audit_result(summary, records, seed, *, allow_replayed_active=False):
        if ((not allow_replayed_active and records.invocation_active is not False)
                or summary.seed != seed
                or summary.pentanomial != records.integrated_pentanomial
                or summary.discarded_pairs != records.integrated_discarded_pairs
                or summary.failures != records.integrated_failures):
            raise ValueError("overall LTC stdout does not agree with saved records")

    def _finalize_completion(self, *, via_finish):
        def stop(_signum, _frame):
            raise MatchInterrupted

        previous = signal.signal(signal.SIGTERM, stop)
        try:
            state = self.run_ledger.derive_state()
            reservations = self.shared_ledger._reservations()
            colab_checked = self._has_colab_history()
            colab_ok = self._recover_colab() if colab_checked else True
            vast_checked = self._should_check_vast()
            vast_ok = self._recover_training_rentals() if vast_checked else True
            if not colab_ok:
                return
            if vast_checked and not vast_ok:
                if self.run_ledger.derive_state().run_status != "needs_investigation":
                    self._status("needs_investigation", reason="Vast rental deletion unconfirmed")
                return
            colab = self.run_ledger.colab_budget_summary(self.config["colab_budget_cu"])
            if colab["reserved_cu"] > 0:
                self._status("needs_investigation", reason="unsettled Colab budget reservation")
                return
            reservations = self.shared_ledger._reservations()
            if vast_checked and any(owner == self.name and actual is None for owner, _, actual in reservations.values()):
                self._status("needs_investigation", reason="unsettled vast budget reservation")
                return
            state = self.run_ledger.derive_state()
            start = self.config["start_commit"]
            ref = f"refs/heads/{self.branch}"
            ok, reason = retrospective.verify_loop_branch_commits(
                self.repo_root, start_commit=start, loop_branch_ref=ref, state=state,
            )
            if not ok:
                self._status("needs_investigation", reason=reason)
                return
            head = _git(self.repo_root, "rev-parse", ref)
            adoptions = retrospective.count_loop_adoptions(state)
            checks = []
            for names, minimum, hours, insufficient in (
                (("audit-overall-ltc",), 2, retrospective.OVERALL_LTC_ESTIMATED_HOURS, "採用件数が2件未満"),
                (("audit-hachu-start", "audit-hachu-head"), 1, retrospective.HACHU_AUDIT_ESTIMATED_HOURS, "採用件数が0件"),
            ):
                if adoptions < minimum and not via_finish:
                    checks.append(f"{' と '.join(names)} は{insufficient}のため省略した。")
                    continue
                audits = [(name, start if name == "audit-hachu-start" else head) for name in names]
                resumable = [self._prepare_completion_audit(name, commit, via_finish=via_finish)
                             for name, commit in audits]
                required = None if via_finish else new_audit_required_seconds(hours, resumable)
                if required is not None and not can_start_work(self._deadline_remaining(), required):
                    checks.append(f"{' と '.join(names)} は期限までの残り時間不足のため省略した。")
                    continue
                for index, ((name, commit), resume) in enumerate(zip(audits, resumable, strict=True)):
                    required = None if via_finish else new_audit_required_seconds(hours, resumable, audit_index=index)
                    if required is not None and not can_start_work(self._deadline_remaining(), required):
                        checks.append(f"{name} は期限までの残り時間不足のため省略した。")
                        continue
                    result = self._run_completion_audit(
                        name, commit, resume=resume, baseline=start if minimum == 2 else None,
                        via_finish=via_finish,
                    )
                    if result is not None:
                        checks.append(result)
                    elif resume:
                        checks.append(f"{name} はfinishによる終了時点で未完了だった。")
                    else:
                        checks.append(f"{name} はfinishによる終了のため省略した。")
            if not via_finish and (self.directory / "STOP").exists():
                raise MatchInterrupted
            if via_finish:
                for proposal in state.proposals.values():
                    if proposal.status in ("pending", "needs_investigation"):
                        self._update(proposal, status="unadopted_on_finish")
                for kind in state.kept_proposals.keys() - state.completed_kinds:
                    self._event("kind_completed", kind=kind, decision="unadopted_on_finish")
                state = self.run_ledger.derive_state()
            events = self.run_ledger.read_events()
            spent = sum(actual for owner, _, actual in reservations.values() if owner == self.name and actual is not None)
            vast_reserved = sum(amount for owner, amount, actual in reservations.values() if owner == self.name and actual is None)
            report = retrospective.render_retrospective_markdown(
                name=self.name, config=self.config, head=head, state=state,
                events=events, kind_defs=self.kind_defs, checks=checks,
                via_finish=via_finish, vast_spent=spent, vast_checked=vast_checked,
                vast_reserved=vast_reserved,
                colab_spent=colab["spent_cu"], colab_reserved=colab["reserved_cu"], colab_checked=colab_checked,
            )
            pending = self.directory / "retrospective.tmp"
            pending.write_text(report)
            pending.replace(self.directory / "retrospective.md")
            self._status("completed")
        except MatchInterrupted:
            self._status("interrupted")
        except (KeyError, IndexError, TypeError, ValueError, OSError, subprocess.CalledProcessError) as error:
            self._status("needs_investigation", reason=str(error))
        finally:
            signal.signal(signal.SIGTERM, previous)

    def finish(self):
        with acquire_loop_lock(self.data_loop_dir):
            state = self.run_ledger.derive_state()
            if state.run_status not in ("interrupted", "needs_investigation"):
                raise ValueError("only interrupted runs can be finished")
            self._reconcile_sessions(state)
            self._reconcile_branches(state)
            self._finalize_completion(via_finish=True)

    def status(self):
        state = self.run_ledger.derive_state()
        colab = self.run_ledger.colab_budget_summary(self.config["colab_budget_cu"])
        vast = [(amount, actual) for owner, amount, actual in self.shared_ledger._reservations().values()
                if owner == self.name]
        return {
            "colab_spent_cu": colab["spent_cu"],
            "colab_reserved_cu": colab["reserved_cu"],
            "remaining_colab_cu": colab["available_cu"],
            "colab_disabled_reason": state.colab_disabled_reason,
            "vast_spent_usd": sum(actual for _, actual in vast if actual is not None),
            "vast_reserved_usd": sum(amount for amount, actual in vast if actual is None),
            "status": state.run_status,
            "status_reason": state.status_reason,
            "deadline": self.config["deadline"],
            "remaining_workstation_hours": max(0, self.config["workstation_budget_hours"] - sum(state.kind_seconds.values()) / 3600),
            "remaining_kind_hours": {
                name: max(0, limit - state.kind_seconds.get(name, 0) / 3600)
                for name, limit in self.config["kind_limits"].items()
            },
            "remaining_vast_usd": self.shared_ledger.available_vast_budget(
                run_name=self.name, run_budget_usd=self.config["vast_budget_usd"],
                external_rl3_spent_usd=self.config["external_rl3_spent_usd"],
            ),
            "training_branches": {key: asdict(branch) for key, branch in state.training_branches.items()},
            "vast_disabled_reason": state.vast_disabled_reason,
            "disabled_kinds": sorted(state.disabled_kinds),
            "exhausted_kinds": sorted(state.exhausted_kinds),
            "session_cost_usd": state.session_cost_usd,
            "remaining_session_usd": max(0, self.config["session_budget_usd"] - state.session_cost_usd),
            "out_of_scope_ideas": state.out_of_scope_ideas,
            "proposals": {pid: asdict(proposal) for pid, proposal in state.proposals.items()},
        }
