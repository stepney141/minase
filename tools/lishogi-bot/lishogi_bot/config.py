"""Configuration schema and strict boundary parser for the lishogi Bot bridge.

Parses config.toml with Python 3.11 tomllib and validates all required sections,
types (rejecting bool in integer fields), USI option limits matching crates/minase/src/protocol/usi.rs
(Threads 1..=256, USI_Hash 1..=65536 MiB, ByoyomiMargin 0..=60000 ms, DrawValueBlack/White -28999..=28999),
and LISHOGI_BOT_TOKEN presence without ever logging or echoing token contents.
"""

from __future__ import annotations

from collections.abc import Mapping
from dataclasses import dataclass
from pathlib import Path


class ConfigError(ValueError):
    """Raised when config.toml or environment configuration violates constraints."""


@dataclass(frozen=True)
class EngineConfig:
    path: str
    eval_file: str
    rule_set: str
    threads: int
    usi_hash_mib: int
    byoyomi_margin_ms: int
    draw_value_black: int
    draw_value_white: int


@dataclass(frozen=True)
class RealtimeConfig:
    ponder: bool
    first_move_ms: int
    move_overhead_ms: int
    abort_time_seconds: int


@dataclass(frozen=True)
class CorrespondenceConfig:
    move_time_seconds: int
    checkin_seconds: int
    disconnect_seconds: int


@dataclass(frozen=True)
class ChallengeConfig:
    concurrency: int
    accept_bot: bool
    only_bot: bool
    variants: tuple[str, ...]
    time_controls: tuple[str, ...]
    modes: tuple[str, ...]
    min_base_seconds: int
    max_base_seconds: int
    min_increment_seconds: int
    max_increment_seconds: int
    min_byoyomi_seconds: int
    max_byoyomi_seconds: int


@dataclass(frozen=True)
class GreetingConfig:
    hello: str
    goodbye: str


@dataclass(frozen=True)
class BotConfig:
    url: str
    engine: EngineConfig
    realtime: RealtimeConfig
    correspondence: CorrespondenceConfig
    challenge: ChallengeConfig
    greeting: GreetingConfig


def _table(data, schema, name):
    if not isinstance(data, dict) or data.keys() != schema.keys():
        raise ConfigError(f"{name}: missing or unknown keys")
    return {key: check(data[key], f"{name}.{key}") for key, check in schema.items()}


def _typed(value, name, kind):
    if type(value) is not kind:
        raise ConfigError(f"{name}: expected {kind.__name__}")
    return value


def _integer(low, high=None):
    def check(value, name):
        value = _typed(value, name, int)
        if value < low or (high is not None and value > high):
            raise ConfigError(f"{name}: integer out of range")
        return value

    return check


def _string(value, name):
    return _typed(value, name, str)


def _nonempty(value, name):
    if not _string(value, name).strip():
        raise ConfigError(f"{name}: expected nonempty text")
    return value


def _boolean(value, name):
    return _typed(value, name, bool)


def _choices(*allowed):
    def check(value, name):
        if (not isinstance(value, list) or not value
                or any(item not in allowed for item in value)
                or len(set(value)) != len(value)):
            raise ConfigError(f"{name}: invalid choices")
        return tuple(value)

    return check


def _section(cls, **schema):
    def check(value, name):
        return cls(**_table(value, schema, name))

    return check


def _url(value, name):
    if not _nonempty(value, name).startswith(("http://", "https://")):
        raise ConfigError(f"{name}: expected HTTP or HTTPS URL")
    return value


def parse_config_toml(toml_text: str) -> BotConfig:
    import tomllib

    if not isinstance(toml_text, str):
        raise ConfigError("Expected TOML text")
    try:
        data = tomllib.loads(toml_text)
    except ValueError:
        raise ConfigError("Invalid TOML configuration") from None
    positive = _integer(1)
    nonnegative = _integer(0)
    bounds = {
        f"{bound}_{field}_seconds": positive if field == "base" else nonnegative
        for field in ("base", "increment", "byoyomi")
        for bound in ("min", "max")
    }
    config = BotConfig(**_table(data, {
        "url": _url,
        "engine": _section(
            EngineConfig, path=_nonempty, eval_file=_nonempty, rule_set=_nonempty,
            threads=_integer(1, 256), usi_hash_mib=_integer(1, 65_536),
            byoyomi_margin_ms=_integer(0, 60_000),
            draw_value_black=_integer(-28_999, 28_999),
            draw_value_white=_integer(-28_999, 28_999),
        ),
        "realtime": _section(
            RealtimeConfig, ponder=_boolean, first_move_ms=positive,
            move_overhead_ms=nonnegative, abort_time_seconds=positive,
        ),
        "correspondence": _section(
            CorrespondenceConfig, move_time_seconds=positive,
            checkin_seconds=positive, disconnect_seconds=positive,
        ),
        "challenge": _section(
            ChallengeConfig, concurrency=positive, accept_bot=_boolean, only_bot=_boolean,
            variants=_choices("chushogi"),
            time_controls=_choices("ultraBullet", "bullet", "blitz", "rapid", "classical", "correspondence"),
            modes=_choices("casual", "rated"), **bounds,
        ),
        "greeting": _section(GreetingConfig, hello=_string, goodbye=_string),
    }, "config"))
    challenge = config.challenge
    if challenge.only_bot and not challenge.accept_bot:
        raise ConfigError("challenge.only_bot requires accept_bot")
    for field in ("base", "increment", "byoyomi"):
        if getattr(challenge, f"min_{field}_seconds") > getattr(challenge, f"max_{field}_seconds"):
            raise ConfigError(f"challenge: reversed {field} bounds")
    return config


def load_config(path: Path) -> BotConfig:
    try:
        text = path.read_text(encoding="utf-8")
    except (OSError, UnicodeError):
        raise ConfigError("Cannot read configuration file") from None
    return parse_config_toml(text)


def parse_bot_token(env: Mapping[str, str]) -> str:
    from unicodedata import category

    key = "LISHOGI_BOT_TOKEN"
    if key not in env:
        raise ConfigError(f"{key} is required")
    token = env[key]
    if (not isinstance(token, str) or not token or token != token.strip()
            or any(category(char) == "Cc" for char in token)):
        raise ConfigError(f"{key} is invalid")
    return token
