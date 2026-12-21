"""Challenge acceptance, scalashogi speed classification, decline reasons, and priority scoring.

Implements scalashogi Clock.estimateTotalSeconds (limit + 60 * increment + 25 * max(periods, 1) * byoyomi)
and Speed.byTime thresholds (<60 ultraBullet, <300 bullet, <600 blitz, <1500 rapid, >=1500 classical),
producing valid lishogi /api/challenge/{id}/decline reason keys.
"""

from __future__ import annotations

from dataclasses import dataclass

from lishogi_bot.config import ChallengeConfig
from lishogi_bot.types import ChallengeEvent, ClockTimeControl, CorrespondenceTimeControl


@dataclass(frozen=True)
class ChallengeDecision:
    accepted: bool
    decline_reason: str | None = None


_SPEEDS = ("ultraBullet", "bullet", "blitz", "rapid", "classical")


def estimate_total_seconds(tc: ClockTimeControl) -> int:
    return tc.limit_seconds + 60 * tc.increment_seconds + 25 * max(tc.periods, 1) * tc.byoyomi_seconds


def classify_speed(tc: ClockTimeControl) -> str:
    total = estimate_total_seconds(tc)
    for speed, limit in zip(_SPEEDS, (60, 300, 600, 1500)):
        if total < limit:
            return speed
    return "classical"


def evaluate_challenge(
    challenge: ChallengeEvent,
    config: ChallengeConfig,
    bot_user_id: str,
) -> ChallengeDecision:
    if challenge.challenger_id == bot_user_id:
        return ChallengeDecision(False, "generic")
    if challenge.variant_key not in config.variants:
        return ChallengeDecision(False, "variant")
    if ("rated" if challenge.rated else "casual") not in config.modes:
        return ChallengeDecision(False, "casual" if challenge.rated else "rated")
    is_bot = challenge.challenger_title == "BOT"
    if is_bot and not config.accept_bot:
        return ChallengeDecision(False, "noBot")
    if not is_bot and config.only_bot:
        return ChallengeDecision(False, "onlyBot")

    tc = challenge.time_control
    if isinstance(tc, CorrespondenceTimeControl) and "correspondence" in config.time_controls:
        return ChallengeDecision(True)
    if not isinstance(tc, ClockTimeControl):
        return ChallengeDecision(False, "timeControl")
    bounds = (
        (tc.limit_seconds, config.min_base_seconds, config.max_base_seconds),
        (tc.increment_seconds, config.min_increment_seconds, config.max_increment_seconds),
        (tc.byoyomi_seconds, config.min_byoyomi_seconds, config.max_byoyomi_seconds),
    )
    if any(value < low for value, low, _ in bounds):
        return ChallengeDecision(False, "tooFast")
    if any(value > high for value, _, high in bounds):
        return ChallengeDecision(False, "tooSlow")

    speed = classify_speed(tc)
    if speed in config.time_controls:
        return ChallengeDecision(True)
    allowed = [index for index, name in enumerate(_SPEEDS) if name in config.time_controls]
    index = _SPEEDS.index(speed)
    if allowed and index < min(allowed):
        return ChallengeDecision(False, "tooFast")
    if allowed and index > max(allowed):
        return ChallengeDecision(False, "tooSlow")
    return ChallengeDecision(False, "timeControl")


def challenge_priority(challenge: ChallengeEvent) -> int:
    titled = challenge.challenger_title is not None and challenge.challenger_title != "BOT"
    return challenge.challenger_rating + 200 * challenge.rated + 200 * titled
