"""Unit tests for challenge speed estimation, acceptance, decline reasons, and priority (CHL-01..CHL-09)."""

from __future__ import annotations

import dataclasses
import unittest

from lishogi_bot.challenge import (
    ChallengeDecision,
    challenge_priority,
    classify_speed,
    estimate_total_seconds,
    evaluate_challenge,
)
from lishogi_bot.config import ChallengeConfig
from lishogi_bot.types import (
    ChallengeEvent,
    ChallengeTimeControl,
    ClockTimeControl,
    CorrespondenceTimeControl,
    UnlimitedTimeControl,
)

DEFAULT_CHALLENGE_CFG = ChallengeConfig(
    concurrency=4,
    accept_bot=True,
    only_bot=False,
    variants=("chushogi",),
    time_controls=("blitz", "rapid", "classical", "correspondence"),
    modes=("casual", "rated"),
    min_base_seconds=180,
    max_base_seconds=10800,
    min_increment_seconds=0,
    max_increment_seconds=60,
    min_byoyomi_seconds=0,
    max_byoyomi_seconds=180,
)


def make_challenge(
    *,
    challenge_id: str = "ch1",
    challenger_id: str = "alice",
    challenger_rating: int = 1800,
    challenger_title: str | None = None,
    variant_key: str = "chushogi",
    rated: bool = False,
    time_control: ChallengeTimeControl = ClockTimeControl(600, 0, 10, 1),
) -> ChallengeEvent:
    return ChallengeEvent(
        challenge_id=challenge_id,
        challenger_id=challenger_id,
        challenger_name=challenger_id,
        challenger_rating=challenger_rating,
        challenger_title=challenger_title,
        dest_user_id="minase-bot",
        variant_key=variant_key,
        rated=rated,
        time_control=time_control,
    )


class TestChallengeRules(unittest.TestCase):
    def test_estimate_total_seconds_matches_scalashogi_clock_scala(self) -> None:
        # When byoyomi == 0, periods are ignored even if positive.
        self.assertEqual(estimate_total_seconds(ClockTimeControl(180, 5, 0, 3)), 180 + 60 * 5)
        # When byoyomi > 0 and periods == 0, max(periods, 1) == 1 applies.
        self.assertEqual(
            estimate_total_seconds(ClockTimeControl(180, 0, 10, 0)),
            180 + 25 * 1 * 10,
        )
        # Multiple periods scale the byoyomi term.
        self.assertEqual(
            estimate_total_seconds(ClockTimeControl(600, 10, 30, 2)),
            600 + 60 * 10 + 25 * 2 * 30,
        )

    def test_classify_speed_exact_boundaries(self) -> None:
        cases = [
            (ClockTimeControl(0, 0, 0, 0), "ultraBullet"),
            (ClockTimeControl(59, 0, 0, 0), "ultraBullet"),
            (ClockTimeControl(60, 0, 0, 0), "bullet"),
            (ClockTimeControl(180, 0, 0, 0), "bullet"),
            (ClockTimeControl(299, 0, 0, 0), "bullet"),
            (ClockTimeControl(300, 0, 0, 0), "blitz"),
            (ClockTimeControl(180, 0, 10, 1), "blitz"),  # 430s
            (ClockTimeControl(599, 0, 0, 0), "blitz"),
            (ClockTimeControl(600, 0, 0, 0), "rapid"),
            (ClockTimeControl(1499, 0, 0, 0), "rapid"),
            (ClockTimeControl(1500, 0, 0, 0), "classical"),
            (ClockTimeControl(10800, 60, 180, 1), "classical"),
        ]
        for tc, expected in cases:
            with self.subTest(tc=tc):
                self.assertEqual(classify_speed(tc), expected)

    def test_rejects_self_variant_mode_and_bot_filters(self) -> None:
        self.assertEqual(
            evaluate_challenge(
                make_challenge(challenger_id="minase-bot"),
                DEFAULT_CHALLENGE_CFG,
                "minase-bot",
            ),
            ChallengeDecision(False, "generic"),
        )
        self.assertEqual(
            evaluate_challenge(
                make_challenge(variant_key="standard"),
                DEFAULT_CHALLENGE_CFG,
                "minase-bot",
            ),
            ChallengeDecision(False, "variant"),
        )

        casual_only = dataclasses.replace(DEFAULT_CHALLENGE_CFG, modes=("casual",))
        self.assertEqual(
            evaluate_challenge(make_challenge(rated=True), casual_only, "minase-bot"),
            ChallengeDecision(False, "casual"),
        )
        rated_only = dataclasses.replace(DEFAULT_CHALLENGE_CFG, modes=("rated",))
        self.assertEqual(
            evaluate_challenge(make_challenge(rated=False), rated_only, "minase-bot"),
            ChallengeDecision(False, "rated"),
        )

        no_bot_cfg = dataclasses.replace(DEFAULT_CHALLENGE_CFG, accept_bot=False, only_bot=False)
        self.assertEqual(
            evaluate_challenge(
                make_challenge(challenger_title="BOT"),
                no_bot_cfg,
                "minase-bot",
            ),
            ChallengeDecision(False, "noBot"),
        )
        only_bot_cfg = dataclasses.replace(DEFAULT_CHALLENGE_CFG, accept_bot=True, only_bot=True)
        self.assertEqual(
            evaluate_challenge(
                make_challenge(challenger_title=None),
                only_bot_cfg,
                "minase-bot",
            ),
            ChallengeDecision(False, "onlyBot"),
        )
        self.assertEqual(
            evaluate_challenge(
                make_challenge(challenger_title="LM"),
                only_bot_cfg,
                "minase-bot",
            ),
            ChallengeDecision(False, "onlyBot"),
        )
        self.assertEqual(
            evaluate_challenge(
                make_challenge(challenger_title="BOT"),
                only_bot_cfg,
                "minase-bot",
            ),
            ChallengeDecision(True, None),
        )

    def test_evaluates_correspondence_unlimited_and_clock_boundaries(self) -> None:
        self.assertEqual(
            evaluate_challenge(
                make_challenge(time_control=UnlimitedTimeControl()),
                DEFAULT_CHALLENGE_CFG,
                "minase-bot",
            ),
            ChallengeDecision(False, "timeControl"),
        )
        self.assertEqual(
            evaluate_challenge(
                make_challenge(time_control=CorrespondenceTimeControl(days_per_turn=3)),
                DEFAULT_CHALLENGE_CFG,
                "minase-bot",
            ),
            ChallengeDecision(True, None),
        )
        no_corr = dataclasses.replace(
            DEFAULT_CHALLENGE_CFG,
            time_controls=("blitz", "rapid", "classical"),
        )
        self.assertEqual(
            evaluate_challenge(
                make_challenge(time_control=CorrespondenceTimeControl(days_per_turn=3)),
                no_corr,
                "minase-bot",
            ),
            ChallengeDecision(False, "timeControl"),
        )

        # Exact 300s boundary between bullet (rejected tooFast) and blitz (accepted)!
        # 180 + 60 * 2 == 300s (blitz), 180 + 0 + 0 == 180s (bullet), 299s with min_base=180 -> 239+60*1=299s (bullet)
        self.assertEqual(
            evaluate_challenge(
                make_challenge(time_control=ClockTimeControl(239, 1, 0, 0)),
                DEFAULT_CHALLENGE_CFG,
                "minase-bot",
            ),
            ChallengeDecision(False, "tooFast"),
        )
        self.assertEqual(
            evaluate_challenge(
                make_challenge(time_control=ClockTimeControl(240, 1, 0, 0)),
                DEFAULT_CHALLENGE_CFG,
                "minase-bot",
            ),
            ChallengeDecision(True, None),
        )
        self.assertEqual(
            evaluate_challenge(
                make_challenge(time_control=ClockTimeControl(180, 0, 0, 0)),
                DEFAULT_CHALLENGE_CFG,
                "minase-bot",
            ),
            ChallengeDecision(False, "tooFast"),
        )
        self.assertEqual(
            evaluate_challenge(
                make_challenge(time_control=ClockTimeControl(180, 0, 10, 1)),
                DEFAULT_CHALLENGE_CFG,
                "minase-bot",
            ),
            ChallengeDecision(True, None),
        )

        # Numeric min/max limits on base, increment, and byoyomi
        self.assertEqual(
            evaluate_challenge(
                make_challenge(time_control=ClockTimeControl(179, 5, 10, 1)),
                DEFAULT_CHALLENGE_CFG,
                "minase-bot",
            ),
            ChallengeDecision(False, "tooFast"),
        )
        self.assertEqual(
            evaluate_challenge(
                make_challenge(time_control=ClockTimeControl(10800, 60, 180, 1)),
                DEFAULT_CHALLENGE_CFG,
                "minase-bot",
            ),
            ChallengeDecision(True, None),
        )
        for slow_tc in (
            ClockTimeControl(10801, 0, 0, 0),
            ClockTimeControl(600, 61, 0, 0),
            ClockTimeControl(600, 0, 181, 1),
        ):
            with self.subTest(slow_tc=slow_tc):
                self.assertEqual(
                    evaluate_challenge(
                        make_challenge(time_control=slow_tc),
                        DEFAULT_CHALLENGE_CFG,
                        "minase-bot",
                    ),
                    ChallengeDecision(False, "tooSlow"),
                )

    def test_challenge_priority_scoring(self) -> None:
        self.assertEqual(
            challenge_priority(make_challenge(challenger_rating=1500, rated=False, challenger_title=None)),
            1500,
        )
        self.assertEqual(
            challenge_priority(make_challenge(challenger_rating=1500, rated=True, challenger_title=None)),
            1700,
        )
        # BOT title does NOT receive the +200 human-title bonus.
        self.assertEqual(
            challenge_priority(make_challenge(challenger_rating=2400, rated=False, challenger_title="BOT")),
            2400,
        )
        self.assertEqual(
            challenge_priority(make_challenge(challenger_rating=2400, rated=True, challenger_title="LM")),
            2800,
        )


if __name__ == "__main__":
    unittest.main()
