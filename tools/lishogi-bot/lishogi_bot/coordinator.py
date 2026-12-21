"""Global concurrency slot reservation, correspondence check-in queue, and fault-restart coordinator.

Counts used slots as the set union len(active | reserved | restarting) so challenge.id == gameStart.game.id
never double-counts a game, prioritizes due correspondence check-ins (with is_my_turn=True first) ahead of
new challenge acceptances, and caps unexpected worker fault restarts at 3 attempts (2s, 4s, 8s backoff).
"""

from __future__ import annotations

from dataclasses import dataclass
from enum import Enum

from lishogi_bot.config import BotConfig
from lishogi_bot.challenge import challenge_priority, evaluate_challenge
from lishogi_bot.types import (
    ChallengeCanceledEvent, ChallengeEvent, ClockTimeControl,
    GameFinishEvent, GameStartEvent, StreamEvent,
)

RESERVATION_TIMEOUT_MS = 30_000
FAULT_RESTART_BACKOFF_MS = (2_000, 4_000, 8_000)


class WorkerLaunchMode(Enum):
    INITIAL = "initial"
    CHECKIN = "checkin"


class WorkerOutcome(Enum):
    GAME_FINISHED = "game_finished"
    CORRESPONDENCE_YIELD = "correspondence_yield"
    WORKER_FAULT = "worker_fault"
    QUARANTINE_FAULT = "quarantine_fault"


@dataclass(frozen=True)
class AcceptChallengeAction:
    challenge_id: str


@dataclass(frozen=True)
class DeclineChallengeAction:
    challenge_id: str
    reason: str


@dataclass(frozen=True)
class SpawnWorkerAction:
    game_id: str
    mode: WorkerLaunchMode


CoordinatorAction = AcceptChallengeAction | DeclineChallengeAction | SpawnWorkerAction


class Coordinator:
    def __init__(self, config: BotConfig, bot_user_id: str) -> None:
        self._config = config
        self._bot_user_id = bot_user_id
        self._active: set[str] = set()
        self._reserved: dict[str, int] = {}
        self._accepted_clock: dict[str, int] = {}
        self._pending: dict[str, tuple[ChallengeEvent, int]] = {}
        self._checkins: dict[str, tuple[bool, int]] = {}
        self._restarts: dict[str, int] = {}
        self._failures: dict[str, int] = {}
        self._finished: set[str] = set()
        self._quarantined: set[str] = set()

    @property
    def used_slots(self) -> int:
        return len(self._active | self._reserved.keys() | self._restarts.keys())

    @property
    def active_game_ids(self) -> frozenset[str]:
        return frozenset(self._active)

    @property
    def reserved_game_ids(self) -> frozenset[str]:
        return frozenset(self._reserved)

    @property
    def queued_checkin_game_ids(self) -> tuple[str, ...]:
        return tuple(self._checkins)

    @property
    def quarantined_game_ids(self) -> frozenset[str]:
        return frozenset(self._quarantined)

    def next_wakeup_ms(self) -> int | None:
        deadlines = [
            *self._reserved.values(),
            *self._restarts.values(),
            *self._accepted_clock.values(),
            *(deadline for _, deadline in self._pending.values()),
        ]
        if self._has_slot():
            deadlines.extend(deadline for _, deadline in self._checkins.values())
        return min(deadlines, default=None)

    def _has_slot(self) -> bool:
        return self.used_slots < self._config.challenge.concurrency

    def _spawn(self, game_id: str, mode: WorkerLaunchMode) -> SpawnWorkerAction:
        self._active.add(game_id)
        return SpawnWorkerAction(game_id, mode)

    def _expire_reservations(self, now_ms: int) -> None:
        for game_id, deadline in tuple(self._reserved.items()):
            if deadline <= now_ms:
                del self._reserved[game_id]
        for game_id, deadline in tuple(self._accepted_clock.items()):
            if deadline <= now_ms:
                del self._accepted_clock[game_id]

    def _finish(self, game_id: str) -> None:
        self._finished.add(game_id)
        self._reserved.pop(game_id, None)
        self._pending.pop(game_id, None)
        self._checkins.pop(game_id, None)
        self._restarts.pop(game_id, None)
        self._failures.pop(game_id, None)
        self._accepted_clock.pop(game_id, None)

    def handle_stream_event(self, event: StreamEvent, now_ms: int) -> tuple[CoordinatorAction, ...]:
        self._expire_reservations(now_ms)
        actions: list[CoordinatorAction] = []
        if isinstance(event, ChallengeEvent):
            game_id = event.challenge_id
            if (game_id not in self._pending and game_id not in self._reserved
                    and game_id not in self._accepted_clock and game_id not in self._active
                    and game_id not in self._finished):
                decision = evaluate_challenge(event, self._config.challenge, self._bot_user_id)
                if decision.decline_reason is not None:
                    actions.append(DeclineChallengeAction(game_id, decision.decline_reason))
                else:
                    self._pending[game_id] = (event, now_ms + RESERVATION_TIMEOUT_MS)
        elif isinstance(event, ChallengeCanceledEvent):
            self._pending.pop(event.challenge_id, None)
        elif isinstance(event, GameStartEvent):
            game_id = event.game_id
            if (game_id not in self._active and game_id not in self._finished
                    and game_id not in self._quarantined and game_id not in self._restarts
                    and game_id not in self._checkins):
                self._pending.pop(game_id, None)
                if game_id in self._reserved or game_id in self._accepted_clock:
                    self._reserved.pop(game_id, None)
                    self._accepted_clock.pop(game_id, None)
                    actions.append(self._spawn(game_id, WorkerLaunchMode.INITIAL))
                elif self._has_slot():
                    mode = (
                        WorkerLaunchMode.CHECKIN if event.has_moved and not event.is_my_turn
                        else WorkerLaunchMode.INITIAL
                    )
                    actions.append(self._spawn(game_id, mode))
                else:
                    self._checkins[game_id] = (not event.is_my_turn, now_ms)
        elif isinstance(event, GameFinishEvent):
            self._finish(event.game_id)
        return (*actions, *self.handle_tick(now_ms))

    def handle_accept_result(
        self,
        challenge_id: str,
        succeeded: bool,
        now_ms: int,
    ) -> tuple[CoordinatorAction, ...]:
        if not succeeded:
            self._reserved.pop(challenge_id, None)
            self._accepted_clock.pop(challenge_id, None)
        return self.handle_tick(now_ms)

    def handle_worker_progress(self, game_id: str) -> None:
        self._failures.pop(game_id, None)

    def handle_worker_exit(
        self,
        game_id: str,
        outcome: WorkerOutcome,
        now_ms: int,
    ) -> tuple[CoordinatorAction, ...]:
        if game_id not in self._active:
            return self.handle_tick(now_ms)
        self._active.remove(game_id)
        if outcome is WorkerOutcome.GAME_FINISHED:
            self._finish(game_id)
        elif game_id not in self._finished:
            if outcome is WorkerOutcome.CORRESPONDENCE_YIELD:
                deadline = now_ms + self._config.correspondence.checkin_seconds * 1000
                self._checkins[game_id] = (True, deadline)
            elif outcome is WorkerOutcome.QUARANTINE_FAULT:
                self._quarantined.add(game_id)
            else:
                failures = self._failures.get(game_id, 0)
                if failures == len(FAULT_RESTART_BACKOFF_MS):
                    self._quarantined.add(game_id)
                else:
                    self._failures[game_id] = failures + 1
                    self._restarts[game_id] = now_ms + FAULT_RESTART_BACKOFF_MS[failures]
        return self.handle_tick(now_ms)

    def handle_tick(self, now_ms: int) -> tuple[CoordinatorAction, ...]:
        self._expire_reservations(now_ms)
        actions: list[CoordinatorAction] = []
        for game_id in sorted(self._restarts, key=self._restarts.__getitem__):
            if self._restarts[game_id] > now_ms:
                break
            del self._restarts[game_id]
            actions.append(self._spawn(game_id, WorkerLaunchMode.INITIAL))

        while self._has_slot():
            checkin = min(
                (game_id for game_id, (_, deadline) in self._checkins.items() if deadline <= now_ms),
                key=self._checkins.__getitem__,
                default=None,
            )
            if checkin is not None:
                del self._checkins[checkin]
                actions.append(self._spawn(checkin, WorkerLaunchMode.CHECKIN))
                continue

            if not self._pending:
                break
            game_id = max(self._pending, key=lambda key: challenge_priority(self._pending[key][0]))
            challenge, _ = self._pending.pop(game_id)
            self._reserved[game_id] = now_ms + RESERVATION_TIMEOUT_MS
            if isinstance(challenge.time_control, ClockTimeControl):
                self._accepted_clock[game_id] = now_ms + 10 * RESERVATION_TIMEOUT_MS
            actions.append(AcceptChallengeAction(game_id))

        if not self._has_slot():
            for game_id, (_, deadline) in tuple(self._pending.items()):
                if deadline <= now_ms:
                    del self._pending[game_id]
                    actions.append(DeclineChallengeAction(game_id, "later"))
        return tuple(actions)
