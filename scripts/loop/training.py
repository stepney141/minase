"""学習系列（training_branch）の対照実行、候補分岐の学習、予備選別、および上位分岐の順位測定を進行する。

主な仕様は次のとおりである（設計判断は
docs/adr/compare-unattended-zero-training-settings-as-sibling-branches-screened-and-ranked-against-pinned-alphabeta.md と
docs/adr/prioritize-colab-over-filtered-vast-offers-in-unattended-loop-training-and-verify-colab-endpoints-through-the-cli-client.md）。
- 最低予算の検査（validate_minimum_training_budget）: 有効化した貸し手ごとに最低1分岐、Colab と vast.ai の合計で
  最低3分岐（対照2本と候補1本）を賄えない予算での開始を拒否する。
- シードの分離（_generation_offset、_register）: 各分岐に SharedLedger から一意な学習シードと、既存の本線・過去分岐・
  NAS 上の seed-ledger.jsonl の全サイクル区間（各サイクルで cycle * 10^9 + offset + 1 から
  cycle * 10^9 + offset + 1,000,000 まで）と重ならない 1,000,000 刻みの自己対局シード加算値を割り当てる。
- 進行順序（run_all）: 共通の親ネット（base_cycles_dir の branch_from サイクル）から設定を変えない対照2本
  （control-1、control-2）を先に学習・予備測定し、両対照が保留なく通過してから omp セッションで候補分岐（b0001 以降）を
  受け付ける。親ネットは途中で差し替えない。
- 完了済みサイクルの引き継ぎと借用（_train）: NAS 上に対象設定・コミット・シードと一致する完了済みサイクルがあれば
  それを引き継ぎ、全サイクル完了済みなら借用せず trained へ進める。残りサイクルがある場合は Colab を優先し、
  未解決の Colab セッションがない状態で Colab が使えないか切り替え条件に該当したときに vast.ai へ進む。vast.ai では
  予約見積もりが予算内に収まりミクロバッチ数が GPU 枚数の倍数である適合出品の中から、時間単価（dph_total）の昇順、
  上下回線速度の合計の降順、出品 ID の昇順で先頭の出品を予約して実行する。作成直後の一時失敗で実費0かつ削除確認済みの
  場合はその出品を除外し、初回を含めて最大3回まで試す。削除または実費を確認できない場合は精算せず vast_rental_disabled を記録する。
- 予備選別と順位測定（screen、run_all 後半）: 全分岐を同一の評価シード（同じ開始局面列）で screening_pairs（100 ペア）
  測定し、control-1 との対応のあるブートストラップ 95% 信頼区間の上端が負なら dropped、それ以外は screened とする。
  種別の最後には、両対照の得点率を上回り保留でも dropped でもない候補のうち得点率上位 top_branches_to_extend（最大2）本を
  選び、control-1 とともに同じ評価シードのまま ranking_pairs（400 ペア）まで延長する。control-1 は ranking を記録したまま
  verdict を screened に保ち、各候補は control-1 または当該候補に保留理由が出れば held、なければ ranked とする。
"""
from dataclasses import asdict, dataclass
import json

from . import colab_rental, ledger, zero_eval
from ..colab import colab_ops
from ..vast.zero import zero_vast


def _affordable_branches(available, cost):
    # Only the first three branches matter to admission. Compare costs directly
    # so an exactly funded boundary survives floating-point division.
    return sum(count * cost <= available for count in (1, 2, 3))


def validate_minimum_training_budget(*, colab_budget_cu, colab_balance_cu, colab_branch_cu,
                                     vast_budget_usd, available_vast_usd, offers,
                                     estimated_branch_hours, disk_gb, transfer_estimate):
    counts = []
    if colab_budget_cu > 0:
        counts.append(_affordable_branches(min(colab_budget_cu, colab_balance_cu), colab_branch_cu))
    if vast_budget_usd > 0:
        available = min(vast_budget_usd, available_vast_usd)
        selected = zero_vast.select_offers(
            offers, available_budget_usd=available, estimated_branch_hours=estimated_branch_hours,
            disk_gb=disk_gb, **asdict(transfer_estimate),
        )
        counts.append(max((_affordable_branches(available, quote.total_usd) for _, quote in selected), default=0))
    if counts and (min(counts) < 1 or sum(counts) < 3):
        raise ValueError("training budget must cover one branch per enabled provider and three in total")


@dataclass(frozen=True)
class BranchRunResult:
    completed_cycles: int
    all_cycles_complete: bool
    final_network_path: str | None
    actual_cost: float | None
    cleaned_up: bool
    held_reason: str | None
    backend: str
    gpu: str
    needs_investigation: bool = False
    switch_backend: bool = False


@dataclass(frozen=True)
class VastBranchRunResult:
    completed_cycles: int
    all_cycles_complete: bool
    final_network_path: str | None
    actual_cost_usd: float | None
    destroyed: bool
    held_reason: str | None
    transient_create_failure: bool = False


@dataclass(frozen=True)
class TrainingSummary:
    branches: dict
    extended_branch_ids: tuple[str, ...]


class TrainingBranchCoordinator:
    def __init__(self, *, run_name, alphazero_root, commit, kind, run_ledger, shared_ledger,
                 run_vast_budget_usd, external_rl3_spent_usd, offers_fn, session_fn, rent_fn,
                 eval_fn, max_sessions=None, can_rent=lambda: True, run_colab_budget_cu=0.0,
                 colab_gpu=None, colab_balance_fn=None, colab_rent_fn=None, colab_notify_fn=None,
                 ranking_started_fn=None):
        self.run_name = run_name
        self.root = alphazero_root
        self.commit = commit
        self.config = kind.settings
        self.run_ledger = run_ledger
        self.shared = shared_ledger
        self.budget = dict(run_name=run_name, run_budget_usd=run_vast_budget_usd,
                           external_rl3_spent_usd=external_rl3_spent_usd)
        self.offers = offers_fn
        self.session = session_fn
        self.rent = rent_fn
        self.evaluate = eval_fn
        self.max_sessions = max_sessions
        self.can_rent = can_rent
        self.colab_budget = run_colab_budget_cu
        self.colab_gpu = colab_gpu
        self.colab_balance = colab_balance_fn
        self.colab_rent = colab_rent_fn
        self.colab_notify = colab_notify_fn or (lambda _msg: None)
        self.ranking_started = ranking_started_fn or (lambda branch: branch.ranking is not None)

    def _event(self, event_type, **fields):
        self.run_ledger.append(dict(event_type=event_type, **fields))

    def _update(self, branch, **fields):
        self._event("training_branch_updated", branch_id=branch.branch_id, **fields)
        for key, value in fields.items():
            setattr(branch, key, value)

    def _reservation_id(self, branch):
        return branch.rental.get("reservation_id", f"{self.run_name}:{branch.branch_id}")

    def reconcile(self):
        state = self.run_ledger.derive_state()
        for branch in state.training_branches.values():
            if branch.result and branch.result.get("destroyed") and branch.result["actual_cost_usd"] is not None:
                reservation = self._reservation_id(branch)
                self.shared.settle_vast_budget(reservation_id=reservation,
                                               actual_cost_usd=branch.result["actual_cost_usd"])
                if reservation in state.pending_vast_intents:
                    self._event("vast_reconciled", reservation_id=reservation)

    def _generation_offset(self, branch_id):
        events = self.shared.read_events()
        allocations = [row for row in events
                       if row["event_type"] == "training_generation_seed_allocated"]
        for row in allocations:
            if (row["run_name"], row["branch_id"]) == (self.run_name, branch_id):
                return row["offset"]
        unavailable = {300_000_000, 400_000_000, 600_000_000, 610_000_000}
        unavailable.update(row["offset"] for row in allocations)
        unavailable.update(row["seed"] for row in events if row["event_type"] == "seed_allocated"
                           and row["measurement_id"].endswith("-training"))
        unavailable.update(branch.generation_seed_offset
                           for branch in self.run_ledger.derive_state().training_branches.values())
        try:
            lines = (self.root / "seed-ledger.jsonl").read_text(encoding="utf-8").splitlines()
        except FileNotFoundError:
            lines = []
        intervals = [(row["low"], row["high"]) for row in map(json.loads, lines)]
        first = self.config["branch_from"] + 1
        for offset in range(1_000_000, 10**9, 1_000_000):
            if offset in unavailable:
                continue
            if any(low <= cycle * 10**9 + offset + 1_000_000 and cycle * 10**9 + offset + 1 <= high
                   for cycle in range(first, first + self.config["cycles_per_branch"])
                   for low, high in intervals):
                continue
            self.shared.append(dict(event_type="training_generation_seed_allocated",
                                    run_name=self.run_name, branch_id=branch_id, offset=offset))
            return offset
        raise ledger.LedgerError("no available training generation seed offset")

    def _register(self, branch_id, perspective=None, claim=None, diagnosis=None, settings=None):
        seed = self.shared.allocate_seed(self.run_name, f"{branch_id}-train-seed")
        branch = ledger.TrainingBranch(
            branch_id, self.config["control_settings"] | (settings or {}), self._generation_offset(branch_id), seed,
            perspective, claim, asdict(diagnosis) if diagnosis else None,
        )
        self._event("training_branch_registered", **asdict(branch))
        return branch

    def _halted(self):
        state = self.run_ledger.derive_state()
        return bool(state.pending_vast_intents or state.pending_colab_intents) or state.run_status in ("needs_investigation", "interrupted")

    def _may_rent(self):
        state = self.run_ledger.derive_state()
        colab_open = self.colab_budget > 0 and not state.colab_disabled_reason
        vast_open = self.budget["run_budget_usd"] > 0 and not state.vast_disabled_reason
        return (not (state.pending_colab_intents or state.pending_vast_intents)
                and state.run_status not in ("needs_investigation", "interrupted")
                and (colab_open or vast_open)
                and self.can_rent())

    def _train(self, branch):
        if branch.verdict != "queued" or self._halted():
            return
        label = zero_vast.branch_label(self.run_name, branch.branch_id)
        first = self.config["branch_from"] + 1
        target = self.config["cycles_per_branch"]
        initial_completed = zero_vast.completed_branch_cycles(
            self.root, label, first_cycle=first, cycles_per_branch=target,
            expected_commit=self.commit, expected_base_cycles_dir=self.config["base_cycles_dir"],
            expected_branch_from=self.config["branch_from"], expected_generation_seed_offset=branch.generation_seed_offset,
            expected_train_seed_base=branch.train_seed_base, expected_settings=branch.settings,
        )
        if initial_completed == target:
            final_path = str(self.root / label / f"cycle-{first + target - 1:04d}/train/model.onnx")
            if branch.final_network_path is not None and branch.final_network_path != final_path:
                raise ValueError(f"recorded final network path mismatch for {label}")
            self._update(branch, verdict="trained", final_network_path=final_path, reason=None)
            return
        if branch.final_network_path is not None:
            raise ValueError(f"recorded final network for {label} disagrees with completed NAS cycles ({initial_completed}/{target})")
        if not self._may_rent():
            return
        remaining_cycles = target - initial_completed
        state = self.run_ledger.derive_state()
        colab_available = self.run_ledger.colab_budget_summary(self.colab_budget)["available_cu"]
        colab_branch_cu = (colab_rental.estimate_colab_branch_cu(
            cycles_per_branch=remaining_cycles, profile=self.config["colab_profiles"][self.colab_gpu],
            session_limit_hours=self.config["colab_session_limit_hours"],
            stop_margin_minutes=self.config["colab_session_stop_margin_minutes"],
        )[1] if self.colab_budget > 0 and self.colab_gpu else None)
        colab_balance = None
        colab_disabled = state.colab_disabled_reason
        if (self.colab_budget > 0 and not colab_disabled and colab_branch_cu is not None
                and colab_available >= colab_branch_cu):
            try:
                colab_balance = self.colab_balance()
            except colab_ops.ColabError as error:
                colab_disabled = str(error)
                if not self._halted():
                    self._event("colab_rental_disabled", reason=colab_disabled)
                self.colab_notify(colab_disabled)
                if self._halted():
                    return
        state = self.run_ledger.derive_state()
        has_unresolved_colab = bool(state.pending_colab_intents or self.run_ledger.colab_budget_summary(self.colab_budget)["reserved_cu"] > 0)
        backend = colab_rental.decide_training_backend(
            colab_budget_cu=self.colab_budget, colab_available_cu=colab_available,
            colab_balance_cu=colab_balance, colab_branch_cu=colab_branch_cu,
            colab_disabled_reason=colab_disabled,
            vast_budget_usd=self.budget["run_budget_usd"],
            vast_available_usd=0.0, vast_min_quote_usd=None,
            vast_disabled_reason=state.vast_disabled_reason,
            has_unresolved_colab=has_unresolved_colab,
        )
        if backend == "colab":
            result = self.colab_rent(branch)
            if not result.switch_backend or result.needs_investigation:
                complete = (result.cleaned_up and result.all_cycles_complete
                            and result.completed_cycles == self.config["cycles_per_branch"]
                            and result.final_network_path and not result.held_reason)
                self._update(branch, verdict="trained" if complete else "held",
                             result=asdict(result), final_network_path=result.final_network_path,
                             reason=result.held_reason)
                if result.needs_investigation or not result.cleaned_up:
                    self._event("run_status", status="needs_investigation", reason=result.held_reason)
                return
            state = self.run_ledger.derive_state()
            has_unresolved_colab = bool(state.pending_colab_intents or self.run_ledger.colab_budget_summary(self.colab_budget)["reserved_cu"] > 0)
        if has_unresolved_colab or not self.budget["run_budget_usd"] or state.vast_disabled_reason:
            return
        config = self.config
        estimate = zero_vast.estimate_transfer_bytes(
            alphazero_root=self.root, base_cycles_dir=config["base_cycles_dir"],
            branch_from=config["branch_from"], num_cycles=config["cycles_per_branch"],
            replay_buffer_games=branch.settings["replay_buffer_games"], commit=self.commit,
            cycles_dir=label, completed_cycles=initial_completed,
        )
        microbatches = branch.settings["batch_size"] // branch.settings["micro_batch_size"]
        estimated_branch_hours = config["estimated_branch_hours"]
        if initial_completed > 0:
            estimated_branch_hours = 0.5 + estimated_branch_hours * remaining_cycles / target
        excluded = set()
        base_id = self._reservation_id(branch)
        next_id = 1
        for attempt in range(3):
            if not self._may_rent():
                return
            vast_available = self.shared.available_vast_budget(**self.budget)
            selected = zero_vast.select_offers(
                [offer for offer in self.offers() if offer.get("id") not in excluded],
                available_budget_usd=vast_available,
                estimated_branch_hours=estimated_branch_hours, disk_gb=config["disk_gb"],
                **asdict(estimate),
            )
            selected = [(offer, quote) for offer, quote in selected if microbatches % offer["num_gpus"] == 0]
            if not selected:
                return
            offer, quote = selected[0]
            state = self.run_ledger.derive_state()
            if colab_rental.decide_training_backend(
                colab_budget_cu=0.0, colab_available_cu=0.0, colab_balance_cu=None, colab_branch_cu=None,
                colab_disabled_reason="switched",
                vast_budget_usd=self.budget["run_budget_usd"], vast_available_usd=vast_available,
                vast_min_quote_usd=quote.total_usd, vast_disabled_reason=state.vast_disabled_reason,
                has_unresolved_colab=bool(state.pending_colab_intents),
            ) != "vast":
                return
            reservation = base_id if next_id == 1 else f"{base_id}:{next_id}"
            while reservation in self.shared._reservations():
                next_id += 1
                reservation = f"{base_id}:{next_id}"
            rental = dict(label=label, offer=offer, quote=asdict(quote), transfer=asdict(estimate),
                          backend="vast", gpu=offer.get("gpu_name"))
            self._event("intent_vast_create", reservation_id=reservation, branch_id=branch.branch_id,
                        amount_usd=quote.total_usd, **rental)
            self._update(branch, verdict="renting", rental=rental | {"reservation_id": reservation})
            self.shared.reserve_vast_budget(reservation_id=reservation, amount_usd=quote.total_usd, **self.budget)
            result = self.rent(branch)
            if not (result.transient_create_failure and result.destroyed and result.actual_cost_usd == 0.0):
                break
            if attempt < 2:
                self._update(branch, verdict="queued", rental={}, result=None, reason=None)
                self.shared.settle_vast_budget(reservation_id=reservation, actual_cost_usd=0.0)
                self._event("vast_reconciled", reservation_id=reservation)
                excluded.add(offer["id"])
        complete = (result.destroyed and result.all_cycles_complete
                    and result.completed_cycles == config["cycles_per_branch"]
                    and result.final_network_path and result.held_reason is None)
        self._update(branch, verdict="trained" if complete else "held",
                     result=asdict(result), final_network_path=result.final_network_path,
                     reason=result.held_reason or (None if complete else "training incomplete"))
        if result.destroyed and result.actual_cost_usd is not None:
            self.shared.settle_vast_budget(reservation_id=reservation, actual_cost_usd=result.actual_cost_usd)
            self._event("vast_reconciled", reservation_id=reservation)
        else:
            self._event("vast_rental_disabled", reason="Vast deletion or cost unconfirmed")

    def _eval(self, branch, seed, pairs, stage):
        saved = getattr(branch, stage)
        if saved is not None:
            summary = saved["summary"]
            return zero_eval.FixedEvalSummary(**(summary | {
                "pairs": tuple(zero_eval.PairScore(**pair) for pair in summary["pairs"]),
            }))
        result = self.evaluate(branch, seed, pairs)
        self._update(branch, **{stage: {"summary": asdict(result)}})
        return result

    def run_all(self):
        self.reconcile()
        state = self.run_ledger.derive_state()
        branches = state.training_branches
        controls = ("control-1", "control-2")
        if self._halted():
            return TrainingSummary(branches, ())
        for branch_id in controls:
            if branch_id not in branches:
                branches[branch_id] = self._register(branch_id)
            self._train(branches[branch_id])
            if self._halted() or branches[branch_id].verdict not in ("trained", "screened", "ranked"):
                return TrainingSummary(branches, ())
        seed = self.shared.allocate_seed(self.run_name, "training-evaluation")
        screening_pairs = self.config["screening_pairs"]
        control1, control2 = [self._eval(branches[key], seed, screening_pairs, "screening") for key in controls]
        for key, evaluation in zip(controls, (control1, control2), strict=True):
            if evaluation.held:
                self._update(branches[key], verdict="held", reason=evaluation.hold_reason)
            elif branches[key].verdict == "trained":
                self._update(branches[key], verdict="screened")
        if control1.held or control2.held:
            return TrainingSummary(branches, ())

        def screen(branch):
            evaluation = self._eval(branch, seed, screening_pairs, "screening")
            if evaluation.held:
                self._update(branch, verdict="held", reason=evaluation.hold_reason)
                return
            comparison = zero_eval.paired_bootstrap_vs_control(evaluation, control1, seed=seed)
            self._update(branch, verdict="dropped" if comparison.dropped else "screened",
                         screening=branch.screening | {"comparison": asdict(comparison)})

        def train_queued():
            queued = False
            for branch in branches.values():
                if branch.verdict == "queued":
                    self._train(branch)
                    if self._halted():
                        return False
                if branch.verdict == "trained":
                    screen(branch)
                queued |= branch.verdict == "queued"
            return not queued

        sessions = 0
        while train_queued() and self._may_rent() and (self.max_sessions is None or sessions < self.max_sessions):
            submissions = self.session()
            if self._halted():
                return TrainingSummary(branches, ())
            if not submissions:
                break
            sessions += 1
            for submission in submissions:
                number = 1 + max((int(key[1:]) for key in branches if key.startswith("b")), default=0)
                branch = self._register(f"b{number:04d}", *submission)
                branches[branch.branch_id] = branch

        if self._halted():
            return TrainingSummary(branches, ())
        if "comparison" not in branches["control-2"].screening:
            comparison = zero_eval.paired_bootstrap_vs_control(control2, control1, seed=seed)
            self._update(branches["control-2"], screening=branches["control-2"].screening
                         | {"comparison": asdict(comparison)})
        ranked = []
        extended = []
        for key, branch in branches.items():
            if key in controls:
                continue
            if branch.ranking is not None or self.ranking_started(branch):
                extended.append(key)
            elif branch.verdict in ("screened", "dropped"):
                evaluation = self._eval(branch, seed, screening_pairs, "screening")
                comparison = zero_eval.paired_bootstrap_vs_control(evaluation, control1, seed=seed)
                ranked.append((key, evaluation, comparison))
        selected = zero_eval.select_top_branches_for_extension(
            control1=control1, control2=control2, candidates=ranked,
            limit=max(0, self.config["top_branches_to_extend"] - len(extended)),
        )
        selected = [key for key in extended if branches[key].verdict == "screened"] + selected
        if self._halted():
            return TrainingSummary(branches, ())
        if selected:
            pairs = self.config["ranking_pairs"]
            reference = self._eval(branches["control-1"], seed, pairs, "ranking")
            for key in selected:
                branch = branches[key]
                evaluation = self._eval(branch, seed, pairs, "ranking")
                reason = reference.hold_reason or evaluation.hold_reason
                if reason:
                    self._update(branch, verdict="held", reason=reason)
                else:
                    comparison = zero_eval.paired_bootstrap_vs_control(evaluation, reference, seed=seed)
                    self._update(branch, verdict="ranked", ranking=branch.ranking | {"comparison": asdict(comparison)})
        return TrainingSummary(branches, tuple(selected))
