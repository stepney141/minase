"""Run training controls, screen proposals, and extend the strongest networks."""
from dataclasses import asdict, dataclass
import json

from . import ledger, zero_eval
from ..vast.zero import zero_vast


def validate_minimum_training_vast_budget(*, vast_budget_usd, available_vast_usd, offers,
                                          estimated_branch_hours, disk_gb, transfer_estimate):
    if vast_budget_usd == 0:
        return
    selected = zero_vast.select_offers(
        offers, available_budget_usd=available_vast_usd, estimated_branch_hours=estimated_branch_hours,
        disk_gb=disk_gb, **asdict(transfer_estimate),
    )
    if not any(3 * quote.total_usd <= min(vast_budget_usd, available_vast_usd) for _, quote in selected):
        raise ValueError("vast budget must cover two controls and one training branch")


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
                 eval_fn, max_sessions=None, can_rent=lambda: True):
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
            if branch.result and branch.result["destroyed"] and branch.result["actual_cost_usd"] is not None:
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
        return bool(state.pending_vast_intents) or state.run_status in ("needs_investigation", "interrupted")

    def _may_rent(self):
        state = self.run_ledger.derive_state()
        return (not state.vast_disabled_reason and state.run_status not in ("needs_investigation", "interrupted")
                and self.can_rent())

    def _train(self, branch):
        if branch.verdict != "queued" or not self._may_rent():
            return
        config = self.config
        estimate = zero_vast.estimate_transfer_bytes(
            alphazero_root=self.root, base_cycles_dir=config["base_cycles_dir"],
            branch_from=config["branch_from"], num_cycles=config["cycles_per_branch"],
            replay_buffer_games=branch.settings["replay_buffer_games"], commit=self.commit,
        )
        microbatches = branch.settings["batch_size"] // branch.settings["micro_batch_size"]
        excluded = set()
        label = zero_vast.branch_label(self.run_name, branch.branch_id)
        base_id = self._reservation_id(branch)
        next_id = 1
        for attempt in range(3):
            if not self._may_rent():
                return
            selected = zero_vast.select_offers(
                [offer for offer in self.offers() if offer.get("id") not in excluded],
                available_budget_usd=self.shared.available_vast_budget(**self.budget),
                estimated_branch_hours=config["estimated_branch_hours"], disk_gb=config["disk_gb"],
                **asdict(estimate),
            )
            selected = [(offer, quote) for offer, quote in selected if microbatches % offer["num_gpus"] == 0]
            if not selected:
                return
            offer, quote = selected[0]
            reservation = base_id if next_id == 1 else f"{base_id}:{next_id}"
            while reservation in self.shared._reservations():
                next_id += 1
                reservation = f"{base_id}:{next_id}"
            rental = dict(label=label, offer=offer, quote=asdict(quote), transfer=asdict(estimate))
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
                if branch.verdict == "queued" and self._may_rent():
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
            if branch.ranking is not None:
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
