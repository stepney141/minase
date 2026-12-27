"""Pure per-game state machine for USI engine serialization, pondering, POST reconciliation, and timers.

Separates engine process state (UNSTARTED, HANDSHAKING, IDLE, SEARCHING, PONDERING, STOPPING, CLOSED)
from stream connection generation and move POST state (UNSENT, IN_FLIGHT, UNCERTAIN, CONFIRMED).
Immediately revokes search adoption on stream disconnect, suppresses duplicate stop commands while
reclaiming discarded bestmove in STOPPING, starts pondering only after server gameState reflects the
bot's move with positive stopped clock, reconciles retryable POST failures via fresh gameFull (at most
attempt=2, honoring HTTP 429 Retry-After), and yields opponent-turn correspondence check-ins before
spawning minase.
"""

from __future__ import annotations

from dataclasses import dataclass, replace
from itertools import count
from enum import Enum

from lishogi_bot import clock
from lishogi_bot.config import BotConfig
from lishogi_bot.coordinator import WorkerLaunchMode, WorkerOutcome
from lishogi_bot.types import AccountInfo, GameFullEvent, GameStateEvent, GameStreamEvent

HANDSHAKE_WATCHDOG_MS = 15_000
STOP_WATCHDOG_MS = 5_000
SEARCH_WATCHDOG_GRACE_MS = 15_000


class EnginePhase(Enum):
    UNSTARTED = "unstarted"
    HANDSHAKING = "handshaking"
    IDLE = "idle"
    SEARCHING = "searching"
    PONDERING = "pondering"
    STOPPING = "stopping"
    CLOSED = "closed"


class SubmissionState(Enum):
    UNSENT = "unsent"
    IN_FLIGHT = "in_flight"
    UNCERTAIN = "uncertain"
    CONFIRMED = "confirmed"


class TimerKind(Enum):
    HANDSHAKE_WATCHDOG = "handshake_watchdog"
    STOP_WATCHDOG = "stop_watchdog"
    SEARCH_WATCHDOG = "search_watchdog"
    OPENING_ABORT = "opening_abort"
    CORRESPONDENCE_DISCONNECT = "correspondence_disconnect"
    RECONNECT_WAIT = "reconnect_wait"


class PostKind(Enum):
    MOVE = "move"
    RESIGN = "resign"
    ABORT = "abort"
    CHAT = "chat"


class PostStatus(Enum):
    OK = "ok"
    NOT_FOUND_404 = "not_found_404"
    CLIENT_ERROR_4XX = "client_error_4xx"
    RETRYABLE_ERROR = "retryable_error"


@dataclass(frozen=True)
class StartEngineAction:
    pass


@dataclass(frozen=True)
class SendUsiAction:
    command: str
    search_id: int | None = None


@dataclass(frozen=True)
class CloseEngineAction:
    force: bool


@dataclass(frozen=True)
class SendPostAction:
    request_id: int
    kind: PostKind
    move: str | None = None
    chat_text: str | None = None
    attempt: int = 1
    ply: int | None = None


@dataclass(frozen=True)
class ReconnectStreamAction:
    delay_ms: int = 0


@dataclass(frozen=True)
class SetTimerAction:
    timer_id: int
    kind: TimerKind
    deadline_ms: int


@dataclass(frozen=True)
class CancelTimerAction:
    timer_id: int


@dataclass(frozen=True)
class NotifyProgressAction:
    ply: int


@dataclass(frozen=True)
class FinishSessionAction:
    outcome: WorkerOutcome
    reason: str


SessionAction = (
    StartEngineAction
    | SendUsiAction
    | CloseEngineAction
    | SendPostAction
    | ReconnectStreamAction
    | SetTimerAction
    | CancelTimerAction
    | NotifyProgressAction
    | FinishSessionAction
)


@dataclass
class _Submission:
    prefix: tuple[str, ...]
    post: SendPostAction
    state: SubmissionState = SubmissionState.IN_FLIGHT

    def reflected_in(self, moves: tuple[str, ...]) -> bool:
        return self.post.kind is PostKind.MOVE and moves[:len(self.prefix) + 1] == (
            *self.prefix, self.post.move,
        )


class GameSession:
    def __init__(
        self,
        config: BotConfig,
        bot_account: AccountInfo,
        game_id: str,
        launch_mode: WorkerLaunchMode,
        *,
        search_watchdog_grace_ms: int = SEARCH_WATCHDOG_GRACE_MS,
    ) -> None:
        self._config = config
        self._bot_account = bot_account
        self._game_id = game_id
        self._launch_mode = launch_mode
        self._search_watchdog_grace_ms = search_watchdog_grace_ms
        self._phase = EnginePhase.UNSTARTED
        self._sha: str | None = None
        self._waiting_ready = False
        self._connection: int | None = None
        self._connected = False
        self._synced = False
        self._full: GameFullEvent | None = None
        self._state: GameStateEvent
        self._clock: clock.ClockState
        self._received = 0
        self._timer_ids = count(1)
        self._request_ids = count(1)
        self._search_ids = count(1)
        self._timers: dict[TimerKind, int] = {}
        self._search_id: int | None = None
        self._search_moves: tuple[str, ...] = ()
        self._ponder_spec: clock.GoSpec
        self._prediction: str | None = None
        self._submission: _Submission | None = None
        self._submitted: set[tuple[str, ...]] = set()
        self._abort_request: int | None = None
        self._retry_not_before_ms = 0
        self._corr_idle_ply: int | None = None
        self._corr_idle_deadline_ms: int | None = None
        self._ending: tuple[WorkerOutcome, str] | None = None

    @property
    def engine_phase(self) -> EnginePhase:
        return self._phase

    @property
    def network_sha256(self) -> str | None:
        return self._sha

    @property
    def _my_turn(self) -> bool:
        assert self._full is not None
        return self._full.initial_position.turn_at_ply(len(self._state.moves)) is self._full.bot_color

    def _cancel(self, actions: list[SessionAction], *kinds: TimerKind) -> None:
        for kind in kinds:
            if kind in self._timers:
                actions.append(CancelTimerAction(self._timers.pop(kind)))

    def _timer(self, actions: list[SessionAction], kind: TimerKind, deadline: int) -> None:
        self._cancel(actions, kind)
        timer_id = next(self._timer_ids)
        self._timers[kind] = timer_id
        actions.append(SetTimerAction(timer_id, kind, deadline))

    def _chat(self, actions: list[SessionAction], message: str) -> None:
        if message:
            actions.append(SendPostAction(
                next(self._request_ids), PostKind.CHAT,
                chat_text=message.replace("{me}", self._bot_account.username),
            ))

    def _stop(self, actions: list[SessionAction], now: int) -> None:
        if self._phase in (EnginePhase.SEARCHING, EnginePhase.PONDERING):
            self._phase = EnginePhase.STOPPING
            self._cancel(actions, TimerKind.SEARCH_WATCHDOG)
            actions.append(SendUsiAction("stop", self._search_id))
            self._timer(actions, TimerKind.STOP_WATCHDOG, now + STOP_WATCHDOG_MS)

    def _close(self, actions: list[SessionAction], outcome: WorkerOutcome, reason: str,
               *, force: bool = False) -> None:
        self._cancel(actions, *self._timers)
        if self._phase is not EnginePhase.UNSTARTED:
            if not force:
                actions.append(SendUsiAction("quit"))
            actions.append(CloseEngineAction(force))
        self._phase = EnginePhase.CLOSED
        actions.append(FinishSessionAction(outcome, reason))

    def _finish(self, actions: list[SessionAction], outcome: WorkerOutcome, reason: str,
                now: int) -> None:
        if self._ending is None:
            self._ending = (outcome, reason)
        self._cancel(actions, TimerKind.OPENING_ABORT, TimerKind.CORRESPONDENCE_DISCONNECT)
        self._stop(actions, now)
        if self._phase is not EnginePhase.STOPPING:
            self._close(actions, *self._ending)

    def _fault(self, actions: list[SessionAction], reason: str) -> tuple[SessionAction, ...]:
        self._close(actions, WorkerOutcome.WORKER_FAULT, reason, force=True)
        return tuple(actions)

    def _go(self, actions: list[SessionAction], moves: tuple[str, ...],
            spec: clock.GoSpec, now: int) -> None:
        assert self._full is not None
        self._search_id = next(self._search_ids)
        self._search_moves = moves
        actions.extend((
            SendUsiAction(self._full.initial_position.format_usi_position(moves)),
            SendUsiAction(spec.to_usi_command(), self._search_id),
        ))
        if spec.ponder:
            self._ponder_spec = spec
            self._phase = EnginePhase.PONDERING
        else:
            self._phase = EnginePhase.SEARCHING
            self._search_watchdog(actions, spec, now)

    def _search_watchdog(self, actions: list[SessionAction], spec: clock.GoSpec, now: int) -> None:
        self._timer(actions, TimerKind.SEARCH_WATCHDOG,
                    now + spec.search_watchdog_ms(self._search_watchdog_grace_ms))

    def _evaluate(self, actions: list[SessionAction], now: int) -> None:
        if self._ending is not None:
            self._finish(actions, *self._ending, now)
        elif self._phase is EnginePhase.IDLE and self._synced and self._my_turn:
            assert self._full is not None
            if self._state.moves not in self._submitted and (
                self._submission is None or self._submission.state is SubmissionState.CONFIRMED
            ):
                spec = clock.build_go_command(
                    self._clock, self._full, self._state, max(0, now - self._received),
                    self._config, now,
                )
                self._go(actions, self._state.moves, spec, now)

    def _disconnect(self, actions: list[SessionAction], now: int) -> None:
        self._connected = self._synced = False
        self._prediction = None
        self._cancel(actions, TimerKind.OPENING_ABORT, TimerKind.CORRESPONDENCE_DISCONNECT)
        self._stop(actions, now)

    def on_stream_connected(self, connection_id: int, now_ms: int) -> tuple[SessionAction, ...]:
        actions: list[SessionAction] = []
        if (
            self._phase is not EnginePhase.CLOSED
            and connection_id > 0
            and (self._connection is None or connection_id > self._connection)
        ):
            self._disconnect(actions, now_ms)
            self._connection = connection_id
            self._connected = True
        return tuple(actions)

    def on_stream_event(
        self,
        connection_id: int,
        event: GameStreamEvent,
        received_ms: int,
        *,
        now_ms: int | None = None,
    ) -> tuple[SessionAction, ...]:
        if (self._phase is EnginePhase.CLOSED or self._ending is not None
                or connection_id != self._connection or not self._connected):
            return ()
        snapshot = isinstance(event, GameFullEvent)
        first = self._full is None
        if isinstance(event, GameFullEvent):
            state = event.state
            self._full = event
            self._synced = True
            self._prediction = None
        elif isinstance(event, GameStateEvent) and self._synced:
            state = event
        else:
            return ()
        assert self._full is not None
        full = self._full
        now = received_ms if now_ms is None else now_ms
        elapsed = max(0, now - received_ms)
        changed = first or state.moves != self._state.moves
        self._state = state
        self._received = received_ms
        moves = state.moves
        actions: list[SessionAction] = []

        if first and full.clock is None and full.speed != "correspondence":
            self._close(actions, WorkerOutcome.QUARANTINE_FAULT, "Unsupported game without clock")
            return tuple(actions)

        submission = self._submission
        reflected = submission is not None and submission.reflected_in(moves)
        finished = state.status != "started"
        if submission is not None and submission.state is not SubmissionState.CONFIRMED:
            if finished or reflected:
                submission.state = SubmissionState.CONFIRMED
                actions.append(NotifyProgressAction(len(moves)))
            elif snapshot and submission.state is SubmissionState.UNCERTAIN:
                if moves != submission.prefix or submission.post.attempt >= 2:
                    return self._fault(actions, "Unable to reconcile move or resignation POST")
                if now < self._retry_not_before_ms:
                    self._disconnect(actions, now)
                    self._timer(actions, TimerKind.RECONNECT_WAIT, self._retry_not_before_ms)
                    return tuple(actions)
                submission.post = replace(
                    submission.post, request_id=next(self._request_ids), attempt=2,
                )
                submission.state = SubmissionState.IN_FLIGHT
                actions.append(submission.post)

        if finished:
            if not first:
                self._chat(actions, self._config.greeting.goodbye)
            self._finish(actions, WorkerOutcome.GAME_FINISHED, state.status, now)
            return tuple(actions)

        correspondence = full.speed == "correspondence"
        if (snapshot and correspondence and not self._my_turn
                and self._launch_mode is WorkerLaunchMode.CHECKIN):
            self._finish(actions, WorkerOutcome.CORRESPONDENCE_YIELD, "Opponent's turn", now)
            return tuple(actions)

        self._clock = (
            clock.init_clock_state(full, received_ms) if first else
            clock.update_clock_state(self._clock, full, state, received_ms,
                                     is_reconnect_snapshot=snapshot)
        )
        if self._phase is EnginePhase.UNSTARTED:
            if self._launch_mode is WorkerLaunchMode.INITIAL and len(moves) < 2:
                self._chat(actions, self._config.greeting.hello)
            self._phase = EnginePhase.HANDSHAKING
            actions.extend((StartEngineAction(), SendUsiAction("usi")))
            self._timer(actions, TimerKind.HANDSHAKE_WATCHDOG, now + HANDSHAKE_WATCHDOG_MS)

        if changed or self._my_turn or snapshot:
            self._cancel(actions, TimerKind.OPENING_ABORT, TimerKind.CORRESPONDENCE_DISCONNECT)
        if self._my_turn:
            self._corr_idle_ply = None
            self._corr_idle_deadline_ms = None
        else:
            if correspondence:
                if self._corr_idle_ply != len(moves) or self._corr_idle_deadline_ms is None:
                    self._corr_idle_ply = len(moves)
                    self._corr_idle_deadline_ms = (
                        now + self._config.correspondence.disconnect_seconds * 1000
                    )
                if now >= self._corr_idle_deadline_ms:
                    self._finish(actions, WorkerOutcome.CORRESPONDENCE_YIELD, "Opponent's turn", now)
                    return tuple(actions)
                self._timer(
                    actions,
                    TimerKind.CORRESPONDENCE_DISCONNECT,
                    self._corr_idle_deadline_ms,
                )
            elif (len(moves) < 2 and TimerKind.OPENING_ABORT not in self._timers
                  and self._abort_request is None):
                assert self._clock.opening_ply_seen is not None
                _, seen = self._clock.opening_ply_seen
                self._timer(actions, TimerKind.OPENING_ABORT,
                            seen + self._config.realtime.abort_time_seconds * 1000)

        if self._phase is EnginePhase.PONDERING and (snapshot or changed):
            if not snapshot and moves == self._search_moves and clock.can_use_ponderhit(
                self._ponder_spec, self._clock, full, state, elapsed, self._config,
            ):
                actions.append(SendUsiAction("ponderhit", self._search_id))
                self._phase = EnginePhase.SEARCHING
                self._search_watchdog(actions, self._ponder_spec, now)
            else:
                self._stop(actions, now)
        elif self._phase is EnginePhase.SEARCHING and (snapshot or moves != self._search_moves):
            self._stop(actions, now)
        elif self._phase is EnginePhase.IDLE and self._prediction is not None and changed:
            prediction, self._prediction = self._prediction, None
            if (reflected and submission is not None and len(moves) == len(submission.prefix) + 1
                    and not self._my_turn):
                spec = clock.build_ponder_go_command(self._clock, full, state, elapsed, self._config)
                if spec is not None:
                    self._go(actions, (*moves, prediction), spec, now)
        self._evaluate(actions, now)
        return tuple(actions)

    def on_stream_game_not_found(self, now_ms: int) -> tuple[SessionAction, ...]:
        """Handle an HTTP 404 before the stream can deliver a game snapshot."""
        actions: list[SessionAction] = []
        self._finish(actions, WorkerOutcome.GAME_FINISHED, "Game no longer exists", now_ms)
        return tuple(actions)

    def on_stream_disconnected(
        self,
        connection_id: int,
        now_ms: int,
        *,
        retry_delay_ms: int = 1_000,
    ) -> tuple[SessionAction, ...]:
        if (self._phase is EnginePhase.CLOSED or connection_id != self._connection
                or not self._connected):
            return ()
        actions: list[SessionAction] = []
        self._disconnect(actions, now_ms)
        if self._ending is None:
            wait_ms = max(retry_delay_ms, self._retry_not_before_ms - now_ms)
            actions.append(ReconnectStreamAction(wait_ms))
        return tuple(actions)

    def on_usi_line(
        self,
        line: str,
        now_ms: int,
        *,
        search_id: int | None = None,
    ) -> tuple[SessionAction, ...]:
        if self._phase in (EnginePhase.UNSTARTED, EnginePhase.CLOSED):
            return ()
        actions: list[SessionAction] = []
        words = line.split()
        if words[:3] == ["info", "string", "error"] or words[:3] == ["info", "string", "error:"]:
            return self._fault(actions, line)
        if self._phase is EnginePhase.HANDSHAKING:
            if words == ["usiok"] and not self._waiting_ready:
                engine = self._config.engine
                options = (
                    ("RuleSet", engine.rule_set), ("EvalFile", engine.eval_file),
                    ("USI_Variant", "chushogi"), ("Threads", engine.threads),
                    ("USI_Hash", engine.usi_hash_mib), ("ByoyomiMargin", engine.byoyomi_margin_ms),
                    ("DrawValueBlack", engine.draw_value_black), ("DrawValueWhite", engine.draw_value_white),
                )
                actions.extend(SendUsiAction(f"setoption name {key} value {value}")
                               for key, value in options)
                actions.append(SendUsiAction("isready"))
                self._waiting_ready = True
            elif self._waiting_ready:
                if len(words) == 4 and words[:3] == ["info", "string", "network_sha256"]:
                    sha = words[3]
                    if len(sha) != 64 or any(c not in "0123456789abcdefABCDEF" for c in sha):
                        return self._fault(actions, f"Invalid network_sha256: {sha}")
                    self._sha = sha.lower()
                elif words == ["readyok"]:
                    if self._sha is None:
                        return self._fault(actions, "Missing network_sha256 before readyok")
                    self._cancel(actions, TimerKind.HANDSHAKE_WATCHDOG)
                    actions.append(SendUsiAction("usinewgame"))
                    self._phase = EnginePhase.IDLE
                    self._evaluate(actions, now_ms)
            return tuple(actions)

        if words[:1] != ["bestmove"] or (search_id is not None and search_id != self._search_id):
            return ()
        if self._phase is EnginePhase.PONDERING:
            return self._fault(actions, "Unexpected bestmove during ponder")
        if self._phase is EnginePhase.STOPPING:
            self._cancel(actions, TimerKind.STOP_WATCHDOG)
            self._phase = EnginePhase.IDLE
            self._evaluate(actions, now_ms)
        elif self._phase is EnginePhase.SEARCHING:
            if len(words) != 2 and (len(words) != 4 or words[2] != "ponder"):
                return self._fault(actions, "Malformed bestmove")
            self._cancel(actions, TimerKind.SEARCH_WATCHDOG)
            self._phase = EnginePhase.IDLE
            move = words[1]
            resign = move == "resign"
            self._prediction = words[3] if len(words) == 4 and not resign else None
            prefix = self._search_moves
            post = SendPostAction(
                next(self._request_ids), PostKind.RESIGN if resign else PostKind.MOVE,
                move=None if resign else move, ply=len(prefix),
            )
            self._submission = _Submission(prefix, post)
            self._submitted.add(prefix)
            actions.append(post)
        return tuple(actions)

    def on_engine_terminated(
        self,
        returncode: int | None,
        now_ms: int,
    ) -> tuple[SessionAction, ...]:
        if self._phase in (EnginePhase.CLOSED, EnginePhase.UNSTARTED):
            return ()
        return self._fault([], f"Unexpected engine termination ({returncode})")

    def on_post_result(
        self,
        request_id: int,
        status: PostStatus,
        now_ms: int,
        *,
        retry_after_ms: int | None = None,
    ) -> tuple[SessionAction, ...]:
        if self._phase is EnginePhase.CLOSED or self._ending is not None:
            return ()
        actions: list[SessionAction] = []
        if request_id == self._abort_request:
            if status in (PostStatus.OK, PostStatus.NOT_FOUND_404):
                self._finish(actions, WorkerOutcome.GAME_FINISHED, "Opening abort", now_ms)
            else:
                return self._fault(actions, f"Opening abort POST failed: {status.value}")
            return tuple(actions)
        submission = self._submission
        if (submission is None or request_id != submission.post.request_id
                or submission.state is not SubmissionState.IN_FLIGHT):
            return ()
        if status is PostStatus.OK:
            submission.state = SubmissionState.CONFIRMED
            actions.append(NotifyProgressAction(len(self._state.moves)))
            self._evaluate(actions, now_ms)
        elif status is PostStatus.NOT_FOUND_404:
            self._finish(actions, WorkerOutcome.GAME_FINISHED, "Game no longer exists", now_ms)
        elif status is PostStatus.CLIENT_ERROR_4XX:
            return self._fault(actions, "Move or resignation POST rejected")
        elif status is PostStatus.RETRYABLE_ERROR:
            submission.state = SubmissionState.UNCERTAIN
            if retry_after_ms is not None and retry_after_ms > 0:
                self._retry_not_before_ms = max(
                    self._retry_not_before_ms,
                    now_ms + retry_after_ms,
                )
            wait_ms = max(retry_after_ms or 0, self._retry_not_before_ms - now_ms)
            self._disconnect(actions, now_ms)
            if wait_ms > 0:
                self._timer(actions, TimerKind.RECONNECT_WAIT, now_ms + wait_ms)
            else:
                actions.append(ReconnectStreamAction(0))
        return tuple(actions)

    def on_timer_expired(
        self,
        timer_id: int,
        now_ms: int,
    ) -> tuple[SessionAction, ...]:
        kind = next((kind for kind, active_id in self._timers.items() if active_id == timer_id), None)
        if kind is None:
            return ()
        del self._timers[kind]
        actions: list[SessionAction] = []
        if kind is TimerKind.OPENING_ABORT:
            self._abort_request = next(self._request_ids)
            actions.append(SendPostAction(self._abort_request, PostKind.ABORT))
        elif kind is TimerKind.CORRESPONDENCE_DISCONNECT:
            self._finish(actions, WorkerOutcome.CORRESPONDENCE_YIELD, "Opponent's turn", now_ms)
        elif kind is TimerKind.RECONNECT_WAIT:
            if self._ending is None and not self._connected:
                actions.append(ReconnectStreamAction(0))
        else:
            return self._fault(actions, f"Engine watchdog expired: {kind.value}")
        return tuple(actions)
