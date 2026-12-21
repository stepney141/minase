"""Bot API JSON event parsers and chu-shogi SFEN / USI move syntax boundary types.

Reads player colors exclusively from gameFull.sente and gameFull.gote (ignoring reversed
lichess-legacy white/black fields), validates 21 chu-shogi SFEN piece letters (disallowing '+'
on non-promotable k/n/q) and move numbers 1..=9999, and formats USI position commands.
"""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from enum import Enum


class ProtocolValueError(ValueError):
    """Raised when external Bot API JSON or SFEN input violates protocol contracts."""


class Color(Enum):
    SENTE = "sente"
    GOTE = "gote"

    @property
    def opposite(self) -> Color:
        return Color.GOTE if self is Color.SENTE else Color.SENTE


@dataclass(frozen=True)
class InitialPosition:
    is_startpos: bool
    initial_turn: Color
    sfen_text: str

    def turn_at_ply(self, ply: int) -> Color:
        if not isinstance(ply, int) or isinstance(ply, bool) or ply < 0:
            raise ProtocolValueError("Expected a nonnegative ply")
        return self.initial_turn.opposite if ply % 2 else self.initial_turn

    def format_usi_position(self, moves: Sequence[str] = ()) -> str:
        position = "position startpos" if self.is_startpos else f"position sfen {self.sfen_text}"
        return position + " moves " + " ".join(moves) if moves else position


@dataclass(frozen=True)
class AccountInfo:
    user_id: str
    username: str


@dataclass(frozen=True)
class ClockTimeControl:
    limit_seconds: int
    increment_seconds: int
    byoyomi_seconds: int
    periods: int


@dataclass(frozen=True)
class CorrespondenceTimeControl:
    days_per_turn: int | None


@dataclass(frozen=True)
class UnlimitedTimeControl:
    pass


ChallengeTimeControl = ClockTimeControl | CorrespondenceTimeControl | UnlimitedTimeControl


@dataclass(frozen=True)
class ChallengeEvent:
    challenge_id: str
    challenger_id: str
    challenger_name: str
    challenger_rating: int
    challenger_title: str | None
    dest_user_id: str | None
    variant_key: str
    rated: bool
    time_control: ChallengeTimeControl


@dataclass(frozen=True)
class ChallengeCanceledEvent:
    challenge_id: str


@dataclass(frozen=True)
class GameStartEvent:
    game_id: str
    has_moved: bool
    is_my_turn: bool
    seconds_left: int | None


@dataclass(frozen=True)
class GameFinishEvent:
    game_id: str


@dataclass(frozen=True)
class PingEvent:
    pass


StreamEvent = ChallengeEvent | ChallengeCanceledEvent | GameStartEvent | GameFinishEvent | PingEvent


@dataclass(frozen=True)
class GameClockConfig:
    initial_ms: int
    increment_ms: int
    byoyomi_ms: int
    periods: int


@dataclass(frozen=True)
class GameStateEvent:
    moves: tuple[str, ...]
    btime_ms: int | None
    wtime_ms: int | None
    binc_ms: int
    winc_ms: int
    byo_ms: int
    status: str
    winner: Color | None = None


@dataclass(frozen=True)
class GameFullEvent:
    game_id: str
    variant_key: str
    speed: str
    rated: bool
    clock: GameClockConfig | None
    initial_position: InitialPosition
    bot_color: Color
    sente_id: str
    gote_id: str
    state: GameStateEvent


@dataclass(frozen=True)
class ChatLineEvent:
    room: str
    username: str
    text: str


GameStreamEvent = GameFullEvent | GameStateEvent | ChatLineEvent


def parse_initial_position(text: str) -> InitialPosition:
    import re

    if not isinstance(text, str) or not text.isascii():
        raise ProtocolValueError("Expected initial position text")
    if text == "startpos":
        return InitialPosition(True, Color.SENTE, "")
    fields = text.split()
    if len(fields) != 4 or any(char in text for char in "\r\n"):
        raise ProtocolValueError("Expected four SFEN fields")
    board, turn, lion, move = fields
    ranks = board.split("/")
    if len(ranks) != 12:
        raise ProtocolValueError("Expected twelve SFEN ranks")
    for rank in ranks:
        tokens = re.findall(r"[1-9][0-9]?|\+?[PILAFCSGTEXOMVBRHD]|[KNQ]", rank.upper())
        if "".join(tokens) != rank.upper() or sum(
            int(token) if token.isascii() and token.isdigit() else 1 for token in tokens
        ) != 12:
            raise ProtocolValueError("Invalid SFEN rank")
    if turn not in ("b", "w"):
        raise ProtocolValueError("Invalid SFEN turn")
    if not re.fullmatch(r"-|(?:[1-9]|1[0-2])[a-l]", lion):
        raise ProtocolValueError("Invalid SFEN lion square")
    if not re.fullmatch(r"0*[1-9][0-9]{0,3}", move):
        raise ProtocolValueError("Invalid SFEN move number")
    return InitialPosition(False, Color.SENTE if turn == "b" else Color.GOTE, " ".join(fields))


def parse_moves(moves_text: str) -> tuple[str, ...]:
    import re

    if not isinstance(moves_text, str):
        raise ProtocolValueError("Expected move text")
    moves = tuple(moves_text.split())
    if any(not re.fullmatch(r"(?:(?:[1-9]|1[0-2])[a-l]){2,3}[+=?]?", move) for move in moves):
        raise ProtocolValueError("Invalid move notation")
    return moves


def _field(data, key, kind, *, optional=False):
    if not isinstance(data, Mapping):
        raise ProtocolValueError("Expected protocol object")
    if key not in data:
        if optional:
            return None
        raise ProtocolValueError(f"Missing field: {key}")
    value = data[key]
    if optional and value is None:
        return None
    if not isinstance(value, kind) or (kind is int and isinstance(value, bool)):
        raise ProtocolValueError(f"Invalid field type: {key}")
    return value


def _number(data, key, *, optional=False, minimum=0):
    value = _field(data, key, int, optional=optional)
    if value is not None and value < minimum:
        raise ProtocolValueError(f"Invalid field range: {key}")
    return value


def _nested_text(data, parent, key):
    return _field(_field(data, parent, Mapping), key, str)


def parse_account(data: Mapping[str, object]) -> AccountInfo:
    return AccountInfo(_field(data, "id", str), _field(data, "username", str))


def _parse_time_control(data):
    kind = _field(data, "type", str)
    if kind == "clock":
        return ClockTimeControl(*(_number(data, key) for key in ("limit", "increment", "byoyomi", "periods")))
    if kind == "correspondence":
        return CorrespondenceTimeControl(_number(data, "daysPerTurn", optional=True, minimum=1))
    if kind == "unlimited":
        return UnlimitedTimeControl()
    raise ProtocolValueError("Unknown challenge time control")


def parse_stream_event(data: Mapping[str, object]) -> StreamEvent | None:
    kind = _field(data, "type", str)
    if kind == "ping":
        return PingEvent()
    if kind in ("challengeCanceled", "challengeDeclined"):
        return ChallengeCanceledEvent(_nested_text(data, "challenge", "id"))
    if kind == "challenge":
        challenge = _field(data, "challenge", Mapping)
        player = _field(challenge, "challenger", Mapping)
        dest = _field(challenge, "destUser", Mapping, optional=True)
        return ChallengeEvent(
            _field(challenge, "id", str), _field(player, "id", str),
            _field(player, "name", str), _number(player, "rating"),
            _field(player, "title", str, optional=True),
            None if dest is None else _field(dest, "id", str),
            _nested_text(challenge, "variant", "key"), _field(challenge, "rated", bool),
            _parse_time_control(_field(challenge, "timeControl", Mapping)),
        )
    if kind == "gameStart":
        game = _field(data, "game", Mapping)
        return GameStartEvent(
            _field(game, "id", str), _field(game, "hasMoved", bool),
            _field(game, "isMyTurn", bool), _number(game, "secondsLeft", optional=True),
        )
    if kind == "gameFinish":
        return GameFinishEvent(_nested_text(data, "game", "id"))
    return None


def _parse_game_state(data):
    winner = _field(data, "winner", str, optional=True)
    try:
        color = None if winner is None else Color(winner)
    except ValueError:
        raise ProtocolValueError("Invalid winner color") from None
    return GameStateEvent(
        parse_moves(_field(data, "moves", str)),
        _number(data, "btime", optional=True),
        _number(data, "wtime", optional=True),
        _number(data, "binc"), _number(data, "winc"), _number(data, "byo"),
        _field(data, "status", str), color,
    )


def parse_game_stream_event(data: Mapping[str, object], bot_user_id: str) -> GameStreamEvent | None:
    kind = _field(data, "type", str)
    if kind == "gameState":
        return _parse_game_state(data)
    if kind == "chatLine":
        return ChatLineEvent(*(_field(data, key, str) for key in ("room", "username", "text")))
    if kind != "gameFull":
        return None

    sente = _nested_text(data, "sente", "id")
    gote = _nested_text(data, "gote", "id")
    if (sente == bot_user_id) == (gote == bot_user_id):
        raise ProtocolValueError("Bot must match exactly one game side")
    clock = _field(data, "clock", Mapping, optional=True)
    state = _field(data, "state", Mapping)
    if _field(state, "type", str) != "gameState":
        raise ProtocolValueError("Expected nested gameState")
    return GameFullEvent(
        _field(data, "id", str), _nested_text(data, "variant", "key"),
        _field(data, "speed", str), _field(data, "rated", bool),
        None if clock is None else GameClockConfig(
            *(_number(clock, key) for key in ("initial", "increment", "byoyomi", "periods"))
        ),
        parse_initial_position(_field(data, "initialSfen", str)),
        Color.SENTE if sente == bot_user_id else Color.GOTE,
        sente, gote, _parse_game_state(state),
    )
