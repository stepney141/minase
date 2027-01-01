"""単一実行の台帳（ledger.jsonl）と実行間で共有する台帳（shared-ledger.jsonl）を管理する。

両台帳とも EventLog を基底とする1行1イベントの追記専用 UTF-8 JSONL であり、各行は event_type を必須キーとし、
書き込みごとに fsync する。RunLedger に対しては omp セッション起動の前後で runner._guard_session_ledger が
SHA-256 を照合し、改ざんを検知した場合は restore_after_tampering で改ざん後のファイルを .tampered に退避したうえで、
開始前の信頼できるバイト列を復元して run_status=needs_investigation を追記する（SharedLedger はこの復元の対象外）。

RunLedger（data/loop/<実行名>/ledger.jsonl）はイベント列の再生から RunState を導出する。
- 実行全体の状態（run_status イベント）: ready、running、waiting_for_machine、interrupted、
  needs_investigation、completed をとり、任意の reason を保持する。
- コード改良案（proposal_registered / proposal_updated）: p0001 からの連番 ID、parent_proposal_id、kind、
  perspective、claim、diagnosis（condition、observed、reason）、baseline_commit、proposal_commit、
  stage（queued、stc、ltc）、status（pending、kept、adopted、rejected、held、needs_investigation、
  unadopted_on_finish）、match_run_dir、verdict、reason、stc_seed、ltc_seed、target_pairs、match_seconds、
  workstation_seconds、cost_usd、および stacked_gate での構成コミット列 constituent_commits を持つ。
- 学習分岐（training_branch_registered / training_branch_updated）: control-1、control-2、および b0001 からの
  連番 ID、全設定 settings、generation_seed_offset、train_seed_base、perspective、claim、diagnosis、
  final_network_path、rental、result、予備測定（screening）、順位測定（ranking）、reason、ならびに
  verdict（queued、renting、trained、screened、dropped、ranked、held）を持つ。
- 意図イベントと完了イベント: 外部副作用の前に intent_session_start、intent_match_start、intent_branch_advance、
  intent_colab_create（続く colab_session_created で endpoint、account_email、balance_cu、rate_cu_per_hour、
  config_path、started_at を更新）、および intent_vast_create を記録し、対応する session_finished、match_started、
  branch_advanced（stacked=True なら kept、それ以外は adopted）、colab_reconciled、vast_reconciled が対になるまで
  未決着意図として保持して再起動時の二重投入と二重精算を防ぐ。
- セッション・時間・種別進行イベント: session_finished は outcome、cost_usd、elapsed_seconds、および任意の
  out_of_scope_ideas を記録し、exhausted で種別を枯渇集合へ入れ、同一種別で failed が2回連続したら種別を無効化する
  （kind_enabled で解除して連続失敗数を0へ戻す）。match_time_recorded は cumulative_seconds と直前の match_seconds の
  差分を作業機秒数へ加算し（任意の cpu_ratio / rss_ratio を伴う）、kind_time_recorded は bench 等の秒数を加算する。
  stack_started は種別ブランチの基準コミットを記録し、bench_attempt は invalid_width と measurement_failed を各1回だけ
  再試行可能と判定して invalid_width の連続件数を更新し、kind_completed は種別の完了を記録する。
- 貸し手状態と Colab CU 予算: colab_rental_disabled / colab_rental_enabled と vast_rental_disabled /
  vast_rental_enabled で貸し手の無効化理由を開閉し、colab_allocation_result で日付別の割当成否を記録する。
  Colab の CU 枠は実行単位で管理し、セッションごとの colab_budget_reserved と colab_budget_settled（actual_cu と
  照合用の balance_diff_cu）から消費済み、予約中、および利用可能 CU を算出する。

SharedLedger（data/loop/shared-ledger.jsonl）は複数のループ実行をまたぐ割当と履歴を保持する。
- シード割当: seed_allocated は (run_name, measurement_id) ごとに初期値 1,000,000 から幅 1,000,000 の区間を採番し、
  同一組の再照会には同じシードを返す。training_generation_seed_allocated は学習分岐ごとの自己対局シード加算値を記録する。
- 出し直しと重複の検査（measurement_started / proposal_outcome）: git patch-id が既測定の差分と一致する別提案を拒否する
  （同一実行で bench 通過後にまとめた stacked_gate の構成コミットを除く）。parent_proposal_id を持つ提出では、共通の根を
  持つ測定済みの系統全体（bench を除く）を集め、系統内の全測定が STC の H0 で棄却されていること（LTC 到達や H0 以外の結果が
  ないこと）、測定済み系統が空でなければ condition と reason が空でなく observed に数字を含む診断があること、および測定済み系統の
  件数が3件未満（初回＋出し直し最大2回）であることをすべて満たす場合に限って認める。
- LTC 連続棄却数（consecutive_ltc_h0）: 実行全体の監査（is_overall_audit=True）を除き、実行をまたいで LTC の H0 が
  連続した回数を数える。
- vast.ai 予算（vast_reserved / vast_settled）: 3回目の強化学習と共有する 100 米ドル上限（ループ外の既消費額
  external_rl3_spent_usd を差し引く）と当該実行の上限の両方から、精算済み実費と未精算予約額を引いた最小値を利用可能額とする。
"""

from dataclasses import dataclass, field
from hashlib import sha256
import json
from math import isfinite
import os
from pathlib import Path
import re
from shutil import copyfile


class LedgerError(ValueError):
    pass


class LedgerTamperedError(LedgerError):
    pass


class BudgetExceededError(LedgerError):
    pass


@dataclass(frozen=True)
class Diagnosis:
    condition: str
    observed: str
    reason: str


@dataclass(frozen=True)
class SubmissionVerdict:
    ok: bool
    reason: str | None = None


@dataclass
class Proposal:
    proposal_id: str
    parent_proposal_id: str | None
    kind: str
    perspective: str
    claim: str
    diagnosis: Diagnosis
    baseline_commit: str
    proposal_commit: str
    stage: str = "queued"
    status: str = "pending"
    match_run_dir: str | None = None
    verdict: str | None = None
    reason: str | None = None
    workstation_seconds: float = 0
    cost_usd: float = 0
    stc_seed: int | None = None
    ltc_seed: int | None = None
    target_pairs: int | None = None
    match_seconds: float = 0
    constituent_commits: list[str] = field(default_factory=list)


@dataclass
class TrainingBranch:
    branch_id: str
    settings: dict
    generation_seed_offset: int
    train_seed_base: int
    perspective: str | None = None
    claim: str | None = None
    diagnosis: dict | None = None
    verdict: str = "queued"
    reason: str | None = None
    final_network_path: str | None = None
    result: dict | None = None
    screening: dict | None = None
    ranking: dict | None = None
    rental: dict = field(default_factory=dict)


@dataclass
class RunState:
    run_status: str = "ready"
    status_reason: str | None = None
    proposals: dict[str, Proposal] = field(default_factory=dict)
    adopted_proposals: list[str] = field(default_factory=list)
    pending_session_intents: dict = field(default_factory=dict)
    pending_match_intents: dict = field(default_factory=dict)
    pending_branch_intents: dict = field(default_factory=dict)
    training_branches: dict[str, TrainingBranch] = field(default_factory=dict)
    vast_disabled_reason: str | None = None
    colab_disabled_reason: str | None = None
    pending_colab_intents: dict = field(default_factory=dict)
    pending_vast_intents: dict = field(default_factory=dict)
    exhausted_kinds: set[str] = field(default_factory=set)
    session_cost_usd: float = 0.0
    out_of_scope_ideas: list[dict] = field(default_factory=list)
    disabled_kinds: set[str] = field(default_factory=set)
    kind_seconds: dict[str, float] = field(default_factory=dict)
    kind_baselines: dict[str, str] = field(default_factory=dict)
    completed_kinds: set[str] = field(default_factory=set)
    kept_proposals: dict[str, list[str]] = field(default_factory=dict)
    bench_attempts: dict[str, list[dict]] = field(default_factory=dict)
    invalid_width_streaks: dict[str, int] = field(default_factory=dict)
    measurements_started: set[tuple[str, str]] = field(default_factory=set)


class EventLog:
    def __init__(self, path):
        self.path = Path(path)

    def _bytes(self):
        try:
            return self.path.read_bytes()
        except FileNotFoundError:
            return b""

    def sha256(self):
        return sha256(self._bytes()).hexdigest()

    def verify_unchanged(self, digest):
        if self.sha256() != digest:
            raise LedgerTamperedError(f"{self.path}: ledger checksum changed")

    @staticmethod
    def _event(event):
        if not isinstance(event, dict) or not isinstance(event.get("event_type"), str):
            raise LedgerError("ledger event requires event_type")
        return event

    def read_events(self):
        try:
            data = self._bytes()
            if data and not data.endswith(b"\n"):
                raise LedgerError("incomplete final ledger entry")
            return [self._event(json.loads(line)) for line in data.splitlines()]
        except (OSError, ValueError) as error:
            raise LedgerError(f"{self.path}: {error}") from error

    def append(self, event):
        try:
            line = json.dumps(self._event(event), ensure_ascii=False, allow_nan=False) + "\n"
            self.path.parent.mkdir(parents=True, exist_ok=True)
            with self.path.open("a", encoding="utf-8") as target:
                target.write(line)
                target.flush()
                os.fsync(target.fileno())
        except (OSError, ValueError, TypeError) as error:
            raise LedgerError(f"{self.path}: {error}") from error


class RunLedger(EventLog):
    def restore_after_tampering(self, snapshot, reason):
        # Restore the trusted prefix and publish the investigation status together.
        temporary = self.path.with_suffix(".recovery")
        recovery = EventLog(temporary)
        temporary.unlink(missing_ok=True)
        with temporary.open("xb") as target:
            target.write(snapshot)
        recovery.append({"event_type": "run_status", "status": "needs_investigation", "reason": reason})
        if self.path.exists():
            copyfile(self.path, self.path.with_name(self.path.name + ".tampered"))
        temporary.replace(self.path)


    def next_proposal_id(self):
        proposals = self.derive_state().proposals
        return f"p{max((int(key[1:]) for key in proposals), default=0) + 1:04d}"

    def _colab_budget_entries(self):
        reserved, settled = {}, {}
        for event in self.read_events():
            if event["event_type"] == "colab_budget_reserved":
                reserved[event["reservation_id"]] = event
            elif event["event_type"] == "colab_budget_settled":
                settled[event["reservation_id"]] = event
        return reserved, settled

    def colab_budget_summary(self, run_budget_cu):
        reserved, settled = self._colab_budget_entries()
        spent = sum(event["actual_cu"] for event in settled.values())
        outstanding = sum(reserved[key]["amount_cu"] for key in reserved.keys() - settled.keys())
        return dict(spent_cu=spent, reserved_cu=outstanding,
                    available_cu=max(0.0, run_budget_cu - spent - outstanding))

    def next_colab_attempt_index(self, run_name, branch_id):
        prefix = f"{run_name}:{branch_id}:s"
        highest = 0
        for event in self.read_events():
            if event["event_type"] not in ("intent_colab_create", "colab_budget_reserved"):
                continue
            reservation = event.get("reservation_id")
            if isinstance(reservation, str) and reservation.startswith(prefix):
                suffix = reservation[len(prefix):]
                if suffix.isdigit():
                    highest = max(highest, int(suffix))
        return highest + 1

    def reserve_colab_budget(self, *, reservation_id, amount_cu, run_budget_cu,
                             branch_id, session_name, gpu, **details):
        event = dict(event_type="colab_budget_reserved", reservation_id=reservation_id,
                     amount_cu=_amount(amount_cu), branch_id=branch_id,
                     session_name=session_name, gpu=gpu, **details)
        reserved, settled = self._colab_budget_entries()
        if reservation_id in settled:
            raise LedgerError("Colab reservation already settled")
        if reservation_id in reserved:
            if reserved[reservation_id] != event:
                raise LedgerError("conflicting Colab reservation")
            return
        if amount_cu > self.colab_budget_summary(run_budget_cu)["available_cu"]:
            raise BudgetExceededError("insufficient Colab CU")
        self.append(event)

    def settle_colab_budget(self, *, reservation_id, actual_cu, balance_diff_cu=None):
        reserved, settled = self._colab_budget_entries()
        if reservation_id not in reserved:
            raise LedgerError("unknown Colab reservation")
        event = dict(event_type="colab_budget_settled", reservation_id=reservation_id,
                     actual_cu=_amount(actual_cu), balance_diff_cu=balance_diff_cu)
        if reservation_id in settled:
            if settled[reservation_id] != event:
                raise LedgerError("conflicting Colab settlement")
            return
        self.append(event)

    def derive_state(self):
        state = RunState()
        streaks = {}
        try:
            for row in self.read_events():
                event = row.copy()
                kind = event.pop("event_type")
                if kind == "proposal_registered":
                    event["diagnosis"] = Diagnosis(**event["diagnosis"])
                    proposal = Proposal(**event)
                    if not re.fullmatch(r"p[0-9]+", proposal.proposal_id) or proposal.proposal_id in state.proposals:
                        raise LedgerError("invalid or duplicate proposal ID")
                    state.proposals[proposal.proposal_id] = proposal
                elif kind == "proposal_updated":
                    pid = event.pop("proposal_id")
                    for key, value in event.items():
                        if key not in ("stage", "status", "match_run_dir", "verdict", "reason",
                                       "target_pairs", "match_seconds"):
                            raise LedgerError(f"invalid proposal update: {key}")
                        setattr(state.proposals[pid], key, value)
                elif kind == "run_status":
                    state.run_status = event["status"]
                    state.status_reason = event.get("reason")
                elif kind == "intent_match_start":
                    pid, stage = event["proposal_id"], event["stage"]
                    if stage not in ("stc", "ltc"):
                        raise LedgerError(f"invalid stage: {stage}")
                    proposal = state.proposals[pid]
                    proposal.stage = stage
                    proposal.match_run_dir = event["match_run_dir"]
                    setattr(proposal, f"{stage}_seed", event["seed"])
                    state.pending_match_intents[pid] = event
                elif kind == "match_started":
                    pid = event["proposal_id"]
                    state.measurements_started.add((pid, event["stage"]))
                    state.pending_match_intents.pop(pid, None)
                elif kind == "intent_branch_advance":
                    state.pending_branch_intents[event["proposal_id"]] = event
                elif kind == "branch_advanced":
                    pid = event["proposal_id"]
                    proposal = state.proposals[pid]
                    if event.get("stacked"):
                        proposal.status = "kept"
                        state.kept_proposals.setdefault(proposal.kind, []).append(pid)
                    else:
                        proposal.status = "adopted"
                        if pid not in state.adopted_proposals:
                            state.adopted_proposals.append(pid)
                    state.pending_branch_intents.pop(pid, None)
                elif kind == "training_branch_registered":
                    branch = TrainingBranch(**event)
                    if branch.branch_id in state.training_branches:
                        raise LedgerError("duplicate training branch")
                    state.training_branches[branch.branch_id] = branch
                elif kind == "training_branch_updated":
                    branch = state.training_branches[event.pop("branch_id")]
                    if event.keys() - {"verdict", "reason", "final_network_path", "result",
                                       "screening", "ranking", "rental"}:
                        raise LedgerError("invalid training branch update")
                    for key, value in event.items():
                        setattr(branch, key, value)
                elif kind == "colab_rental_disabled":
                    state.colab_disabled_reason = event["reason"]
                elif kind == "colab_rental_enabled":
                    state.colab_disabled_reason = None
                elif kind in ("intent_colab_create", "colab_session_created"):
                    state.pending_colab_intents.setdefault(event["reservation_id"], {}).update(event)
                elif kind == "colab_reconciled":
                    state.pending_colab_intents.pop(event["reservation_id"], None)
                elif kind in ("colab_budget_reserved", "colab_budget_settled", "colab_allocation_result"):
                    pass
                elif kind == "vast_rental_disabled":
                    state.vast_disabled_reason = event["reason"]
                elif kind == "vast_rental_enabled":
                    state.vast_disabled_reason = None
                elif kind == "intent_vast_create":
                    state.pending_vast_intents[event["reservation_id"]] = event
                elif kind == "vast_reconciled":
                    state.pending_vast_intents.pop(event["reservation_id"], None)
                elif kind == "intent_session_start":
                    state.pending_session_intents[event["session_id"]] = event
                elif kind == "session_finished":
                    state.pending_session_intents.pop(event.get("session_id"), None)
                    name = event["kind"]
                    if event["outcome"] == "exhausted":
                        state.exhausted_kinds.add(name)
                    state.session_cost_usd += _amount(event.get("cost_usd", 0.0))
                    if event.get("out_of_scope_ideas"):
                        state.out_of_scope_ideas.append(event)
                    streaks[name] = streaks.get(name, 0) + 1 if event["outcome"] == "failed" else 0
                    if streaks[name] >= 2:
                        state.disabled_kinds.add(name)
                elif kind == "kind_enabled":
                    name = event["kind"]
                    if not isinstance(name, str) or not name:
                        raise LedgerError("invalid kind_enabled kind")
                    state.disabled_kinds.discard(name)
                    streaks[name] = 0
                elif kind == "match_time_recorded":
                    proposal = state.proposals[event["proposal_id"]]
                    if event["stage"] != proposal.stage:
                        raise LedgerError("measurement time does not match proposal stage")
                    cumulative = _amount(event["cumulative_seconds"])
                    delta = _amount(cumulative - proposal.match_seconds)
                    proposal.match_seconds = cumulative
                    proposal.workstation_seconds += delta
                    state.kind_seconds[proposal.kind] = state.kind_seconds.get(proposal.kind, 0) + delta
                elif kind == "stack_started":
                    state.kind_baselines[event["kind"]] = event["baseline_commit"]
                elif kind == "kind_completed":
                    state.completed_kinds.add(event["kind"])
                elif kind == "bench_attempt":
                    pid = event["proposal_id"]
                    proposal = state.proposals[pid]
                    attempts = state.bench_attempts.setdefault(pid, [])
                    attempts.append(event)
                    decision = event["decision"]
                    if not bench_should_retry(attempts):
                        name = proposal.kind
                        state.invalid_width_streaks[name] = (
                            state.invalid_width_streaks.get(name, 0) + 1 if decision == "invalid_width" else 0
                        )
                elif kind == "kind_time_recorded":
                    name = event["kind"]
                    seconds = _amount(event["workstation_seconds"])
                    state.kind_seconds[name] = state.kind_seconds.get(name, 0) + seconds
                    if "proposal_id" in event:
                        state.proposals[event["proposal_id"]].workstation_seconds += seconds
                else:
                    raise LedgerError(f"unknown run event: {kind}")
        except (KeyError, TypeError, ValueError) as error:
            raise LedgerError(f"{self.path}: {error}") from error
        return state


def bench_should_retry(attempts):
    if not attempts:
        return True
    decision = attempts[-1]["decision"]
    return (
        decision in ("invalid_width", "measurement_failed")
        and sum(attempt["decision"] == decision for attempt in attempts) == 1
    )


def _amount(value):
    if type(value) not in (int, float) or not isfinite(value) or value < 0:
        raise LedgerError(f"invalid nonnegative amount: {value!r}")
    return value


class SharedLedger(EventLog):
    def allocate_seed(self, run_name, measurement_id, *, span=1_000_000, initial_base=1_000_000):
        if type(span) is not int or span <= 0 or type(initial_base) is not int or initial_base <= 0:
            raise LedgerError("seed span and initial base must be positive integers")
        seed = initial_base
        for event in self.read_events():
            if event["event_type"] != "seed_allocated":
                continue
            if (event["run_name"], event["measurement_id"]) == (run_name, measurement_id):
                return event["seed"]
            seed = max(seed, event["seed"] + event["span"])
        if seed + span > 2 ** 64:
            raise LedgerError("seed interval exceeds u64")
        self.append(dict(event_type="seed_allocated", run_name=run_name, measurement_id=measurement_id,
                         seed=seed, span=span))
        return seed

    @staticmethod
    def normalize_parent(parent, run_name):
        if parent and run_name and re.fullmatch(r"p[0-9]+", parent):
            return f"{run_name}:{parent}"
        return parent

    def check_submission_allowed(self, *, patch_id, parent_proposal_id, diagnosis,
                                 run_name=None, registered_parents=None, proposal_id=None):
        started, outcomes = {}, {}
        for event in self.read_events():
            if event["event_type"] not in ("measurement_started", "proposal_outcome"):
                continue
            key = f'{event["run_name"]}:{event["proposal_id"]}'
            if event["event_type"] == "measurement_started":
                if event["patch_id"] == patch_id and (
                    proposal_id is None or (event["run_name"], event["proposal_id"]) != (run_name, proposal_id)
                ):
                    return SubmissionVerdict(False, "patch already measured")
                if event["stage"] != "bench":
                    started[key] = event
            elif event["stage"] == "stc":
                outcomes[key] = event["outcome"]
        if parent_proposal_id is None:
            return SubmissionVerdict(True)
        parents = dict(registered_parents or {})
        parents.update({
            key: self.normalize_parent(event["parent_proposal_id"], event["run_name"])
            for key, event in started.items()
        })

        def root(proposal_id):
            seen = set()
            while parents.get(proposal_id) is not None:
                if proposal_id in seen:
                    raise LedgerError("cycle in proposal lineage")
                seen.add(proposal_id)
                proposal_id = parents[proposal_id]
            return proposal_id

        parent = self.normalize_parent(parent_proposal_id, run_name)
        if parent not in parents:
            return SubmissionVerdict(False, "unknown parent proposal")
        ancestor = root(parent)
        lineage = {key for key in started if root(key) == ancestor}
        if any(started[key]["stage"] == "ltc" or outcomes.get(key) != "H0" for key in lineage):
            return SubmissionVerdict(False, "lineage must have been rejected in STC")
        if lineage and (
            not diagnosis or not diagnosis.condition.strip() or not diagnosis.reason.strip()
            or not re.search(r"\d", diagnosis.observed)
        ):
            return SubmissionVerdict(False, "resubmission requires a numerical diagnosis")
        if len(lineage) >= 3:
            return SubmissionVerdict(False, "lineage has exhausted its two resubmissions")
        return SubmissionVerdict(True)

    def record_measurement_started(self, *, run_name, proposal_id, parent_proposal_id, patch_id, stage, stack_members=()):
        event = dict(event_type="measurement_started", run_name=run_name, proposal_id=proposal_id,
                     parent_proposal_id=self.normalize_parent(parent_proposal_id, run_name),
                     patch_id=patch_id, stage=stage)
        rows = [row for row in self.read_events() if row["event_type"] == "measurement_started"]
        for row in rows:
            if (row["run_name"], row["proposal_id"]) == (run_name, proposal_id):
                if row["stage"] == stage:
                    row["parent_proposal_id"] = self.normalize_parent(row["parent_proposal_id"], run_name)
                    if row != event:
                        raise LedgerError("conflicting measurement start")
                    return
            elif row["patch_id"] == patch_id and not (
                row["stage"] == "bench" and row["run_name"] == run_name
                and row["proposal_id"] in stack_members
            ):
                raise LedgerError("patch already measured")
        self.append(event)

    def record_proposal_outcome(self, *, run_name, proposal_id, stage, outcome, is_overall_audit=False):
        event = dict(event_type="proposal_outcome", run_name=run_name, proposal_id=proposal_id,
                     stage=stage, outcome=outcome, is_overall_audit=is_overall_audit)
        if event not in self.read_events():
            self.append(event)
        return self.consecutive_ltc_h0()

    def consecutive_ltc_h0(self, *, before=None):
        streak = 0
        for event in self.read_events():
            if event["event_type"] == "proposal_outcome" and event["stage"] == "ltc" and not event["is_overall_audit"]:
                if (event["run_name"], event["proposal_id"]) == before:
                    break
                streak = streak + 1 if event["outcome"] == "H0" else 0
        return streak

    def _reservations(self):
        reservations = {}
        for event in self.read_events():
            if event["event_type"] == "vast_reserved":
                reservations[event["reservation_id"]] = (event["run_name"], event["amount_usd"], None)
            elif event["event_type"] == "vast_settled":
                key = event["reservation_id"]
                owner, amount, _ = reservations[key]
                reservations[key] = (owner, amount, event["actual_cost_usd"])
        return reservations

    def available_vast_budget(self, *, run_name, run_budget_usd, external_rl3_spent_usd):
        shared = 100 - _amount(external_rl3_spent_usd)
        run = _amount(run_budget_usd)
        for owner, amount, actual in self._reservations().values():
            charge = amount if actual is None else actual
            shared -= charge
            if owner == run_name:
                run -= charge
        return max(0, min(shared, run))

    def reserve_vast_budget(self, *, reservation_id, run_name, amount_usd, run_budget_usd, external_rl3_spent_usd):
        amount = _amount(amount_usd)
        previous = self._reservations().get(reservation_id)
        if previous is not None:
            if previous[:2] != (run_name, amount):
                raise LedgerError("conflicting budget reservation")
            return
        if amount > self.available_vast_budget(run_name=run_name, run_budget_usd=run_budget_usd,
                                               external_rl3_spent_usd=external_rl3_spent_usd):
            raise BudgetExceededError("vast budget exceeded")
        self.append(dict(event_type="vast_reserved", reservation_id=reservation_id, run_name=run_name, amount_usd=amount))

    def settle_vast_budget(self, *, reservation_id, actual_cost_usd, run_name=None):
        actual = _amount(actual_cost_usd)
        previous = self._reservations().get(reservation_id)
        if previous is None or run_name is not None and previous[0] != run_name:
            raise LedgerError("unknown budget reservation")
        if previous[2] is not None:
            if actual != previous[2]:
                raise LedgerError("conflicting budget settlement")
            return
        self.append(dict(event_type="vast_settled", reservation_id=reservation_id, run_name=previous[0], actual_cost_usd=actual))
