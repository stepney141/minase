"""Clock phase tracking (MainTime vs ByoyomiOrUncertain) and USI go / ponderhit conversion.

Tracks lishogi's stopped clock on opponent turns (R > 0 and R != B confirms MainTime at ply p_stop)
so low remaining main time is never collapsed to 0 by subtracting byoyomi, applies move_overhead_ms
only on clocks without byoyomi (leaving ByoyomiMargin to minase when byo > 0), caps opening plies 0..1
to first_move_ms within abort_time_seconds without extending on reconnect, and guards ponderhit against
>250 ms clock erosion or phase change.
"""

from __future__ import annotations

from dataclasses import dataclass
from enum import Enum

from lishogi_bot.config import BotConfig
from lishogi_bot.types import Color, GameFullEvent, GameStateEvent, ProtocolValueError

PONDERHIT_MAX_EROSION_MS = 250


class ByoyomiPhase(Enum):
    MAIN_TIME = "main_time"
    BYOYOMI_OR_UNCERTAIN = "byoyomi_or_uncertain"


@dataclass(frozen=True)
class ClockState:
    byoyomi_phase: ByoyomiPhase
    confirmed_main_stop_ply: int | None
    opening_ply_seen: tuple[int, int] | None = None


@dataclass(frozen=True)
class GoSpec:
    ponder: bool
    movetime_ms: int | None
    btime_ms: int | None = None
    wtime_ms: int | None = None
    binc_ms: int = 0
    winc_ms: int = 0
    byoyomi_ms: int = 0
    own_time_ms: int = 0
    effective_byoyomi_ms: int = 0
    byoyomi_phase: ByoyomiPhase | None = None

    def to_usi_command(self) -> str:
        prefix = "go ponder" if self.ponder else "go"
        if self.movetime_ms is not None:
            return f"{prefix} movetime {self.movetime_ms}"
        command = f"{prefix} btime {self.btime_ms} wtime {self.wtime_ms}"
        for key, value in (("binc", self.binc_ms), ("winc", self.winc_ms), ("byoyomi", self.byoyomi_ms)):
            if value > 0:
                command += f" {key} {value}"
        return command

    def search_watchdog_ms(self, grace_ms: int = 15_000) -> int:
        budget = self.movetime_ms
        if budget is None:
            budget = self.own_time_ms + self.effective_byoyomi_ms
        return budget + grace_ms


def _times(game_full: GameFullEvent, game_state: GameStateEvent) -> tuple[int | None, int | None]:
    if game_full.bot_color is Color.SENTE:
        return game_state.btime_ms, game_state.wtime_ms
    return game_state.wtime_ms, game_state.btime_ms


def init_clock_state(game_full: GameFullEvent, received_ms: int) -> ClockState:
    state = ClockState(ByoyomiPhase.BYOYOMI_OR_UNCERTAIN, None)
    return update_clock_state(
        state, game_full, game_full.state, received_ms, is_reconnect_snapshot=True,
    )


def update_clock_state(
    state: ClockState,
    game_full: GameFullEvent,
    game_state: GameStateEvent,
    received_ms: int,
    *,
    is_reconnect_snapshot: bool = False,
) -> ClockState:
    ply = len(game_state.moves)
    opening = None
    if ply < 2:
        opening = state.opening_ply_seen
        if opening is None or opening[0] != ply:
            opening = (ply, received_ms)

    stop_ply = None
    main_time = False
    if game_full.clock is not None:
        own, _ = _times(game_full, game_state)
        byo = game_state.byo_ms
        if ply < 2:
            main_time = game_full.clock.initial_ms > 0
            stop_ply = ply if main_time else None
        elif own is None:
            raise ProtocolValueError("Realtime state requires the bot clock")
        elif game_full.initial_position.turn_at_ply(ply) is not game_full.bot_color:
            main_time = own > 0 and own != byo
            stop_ply = ply if main_time else None
        else:
            if not is_reconnect_snapshot and state.byoyomi_phase is ByoyomiPhase.MAIN_TIME:
                stop_ply = state.confirmed_main_stop_ply
            main_time = own > byo or (own > 0 and stop_ply == ply - 1)
            if not main_time:
                stop_ply = None

    phase = ByoyomiPhase.MAIN_TIME if main_time else ByoyomiPhase.BYOYOMI_OR_UNCERTAIN
    return ClockState(phase, stop_ply, opening)


def _clock_go(
    state: ClockState,
    game_full: GameFullEvent,
    game_state: GameStateEvent,
    elapsed_ms: int,
    config: BotConfig,
    *,
    ponder: bool,
) -> GoSpec:
    own, opponent = _times(game_full, game_state)
    if own is None or opponent is None:
        raise ProtocolValueError("Realtime exploration requires both clocks")
    byo = game_state.byo_ms
    own_elapsed = 0 if ponder else elapsed_ms
    phase = state.byoyomi_phase if byo > 0 else None
    if byo == 0:
        own_time = max(0, own - own_elapsed - config.realtime.move_overhead_ms)
        effective_byo = 0
    elif phase is ByoyomiPhase.MAIN_TIME:
        own_time = max(0, own - own_elapsed)
        effective_byo = max(1, byo - max(0, own_elapsed - own))
    else:
        own_time = 0
        effective_byo = byo if ponder else max(1, min(own, byo) - own_elapsed)

    opponent_time = max(0, opponent - elapsed_ms) if ponder else opponent
    btime, wtime = (
        (own_time, opponent_time) if game_full.bot_color is Color.SENTE
        else (opponent_time, own_time)
    )
    return GoSpec(
        ponder=ponder, movetime_ms=None, btime_ms=btime, wtime_ms=wtime,
        binc_ms=game_state.binc_ms, winc_ms=game_state.winc_ms, byoyomi_ms=effective_byo,
        own_time_ms=own_time, effective_byoyomi_ms=effective_byo, byoyomi_phase=phase,
    )


def build_go_command(
    state: ClockState,
    game_full: GameFullEvent,
    game_state: GameStateEvent,
    elapsed_ms: int,
    config: BotConfig,
    now_ms: int,
) -> GoSpec:
    realtime = config.realtime
    if game_full.clock is None:
        if game_full.speed != "correspondence":
            raise ProtocolValueError("Unsupported game without a clock")
        own, _ = _times(game_full, game_state)
        cap = config.correspondence.move_time_seconds * 1000
        budget = cap if own is None else min(cap, max(1, own - realtime.move_overhead_ms - elapsed_ms))
        return GoSpec(False, budget)

    ply = len(game_state.moves)
    if ply < 2:
        if state.opening_ply_seen is None or state.opening_ply_seen[0] != ply:
            raise ProtocolValueError("Missing first observation for opening ply")
        _, first_seen = state.opening_ply_seen
        remaining = first_seen + realtime.abort_time_seconds * 1000 - now_ms - realtime.move_overhead_ms
        return GoSpec(False, max(1, min(realtime.first_move_ms, remaining)))
    return _clock_go(state, game_full, game_state, elapsed_ms, config, ponder=False)


def build_ponder_go_command(
    state: ClockState,
    game_full: GameFullEvent,
    game_state: GameStateEvent,
    elapsed_ms: int,
    config: BotConfig,
) -> GoSpec | None:
    if game_full.clock is None or not config.realtime.ponder:
        return None
    ply = len(game_state.moves)
    if ply == 0 or game_full.initial_position.turn_at_ply(ply) is game_full.bot_color:
        return None
    own, _ = _times(game_full, game_state)
    if own is None or own <= 0:
        return None
    return _clock_go(state, game_full, game_state, elapsed_ms, config, ponder=True)


def can_use_ponderhit(
    ponder_spec: GoSpec,
    current_state: ClockState,
    game_full: GameFullEvent,
    game_state: GameStateEvent,
    elapsed_ms: int,
    config: BotConfig,
    max_erosion_ms: int = PONDERHIT_MAX_EROSION_MS,
) -> bool:
    if not ponder_spec.ponder or game_full.clock is None or len(game_state.moves) < 2:
        return False
    current = _clock_go(current_state, game_full, game_state, elapsed_ms, config, ponder=False)
    before = ponder_spec.own_time_ms + ponder_spec.effective_byoyomi_ms
    after = current.own_time_ms + current.effective_byoyomi_ms
    return current.byoyomi_phase is ponder_spec.byoyomi_phase and before - after <= max_erosion_ms
