"""Unit tests for Coordinator slot reservations, correspondence re-registration, priority dispatch, and fault restarts (CRD-01..CRD-10)."""

from __future__ import annotations

import dataclasses
import unittest

from lishogi_bot.config import parse_config_toml
from lishogi_bot.coordinator import (
    AcceptChallengeAction,
    Coordinator,
    DeclineChallengeAction,
    SpawnWorkerAction,
    WorkerLaunchMode,
    WorkerOutcome,
)
from lishogi_bot.types import (
    ChallengeCanceledEvent,
    ChallengeEvent,
    ClockTimeControl,
    CorrespondenceTimeControl,
    GameFinishEvent,
    GameStartEvent,
)
from tests.unit.test_config import VALID_TOML


def make_cfg(concurrency: int = 2):
    base = parse_config_toml(VALID_TOML)
    return dataclasses.replace(
        base,
        challenge=dataclasses.replace(base.challenge, concurrency=concurrency),
    )


def make_ch(
    cid: str,
    *,
    rating: int = 1800,
    rated: bool = False,
    title: str | None = None,
    correspondence: bool = False,
    variant: str = "chushogi",
) -> ChallengeEvent:
    tc = CorrespondenceTimeControl(3) if correspondence else ClockTimeControl(600, 0, 10, 1)
    return ChallengeEvent(
        challenge_id=cid,
        challenger_id=f"user_{cid}",
        challenger_name=f"user_{cid}",
        challenger_rating=rating,
        challenger_title=title,
        dest_user_id="minase-bot",
        variant_key=variant,
        rated=rated,
        time_control=tc,
    )


class TestCoordinator(unittest.TestCase):
    def test_union_slot_counting_prevents_double_counting_and_duplicate_spawn(self) -> None:
        coord = Coordinator(make_cfg(concurrency=2), "minase-bot")
        actions = coord.handle_stream_event(make_ch("g1"), now_ms=1_000)
        self.assertEqual(actions, (AcceptChallengeAction("g1"),))
        self.assertEqual(coord.used_slots, 1)
        self.assertIn("g1", coord.reserved_game_ids)

        # gameStart arrives BEFORE accept HTTP response completes: union count remains 1!
        actions = coord.handle_stream_event(
            GameStartEvent("g1", has_moved=False, is_my_turn=True, seconds_left=600),
            now_ms=1_100,
        )
        self.assertEqual(actions, (SpawnWorkerAction("g1", WorkerLaunchMode.INITIAL),))
        self.assertEqual(coord.used_slots, 1)
        self.assertIn("g1", coord.active_game_ids)

        # Late accept HTTP completion and duplicate gameStart do not spawn again or leak reservation.
        self.assertEqual(coord.handle_accept_result("g1", succeeded=True, now_ms=1_200), ())
        self.assertEqual(coord.used_slots, 1)
        self.assertEqual(coord.reserved_game_ids, frozenset())
        self.assertEqual(
            coord.handle_stream_event(
                GameStartEvent("g1", has_moved=False, is_my_turn=True, seconds_left=600),
                now_ms=1_300,
            ),
            (),
        )

    def test_reservation_expires_on_accept_failure_or_30s_timeout_and_dispatches_highest_priority(self) -> None:
        coord = Coordinator(make_cfg(concurrency=1), "minase-bot")
        self.assertEqual(
            coord.handle_stream_event(make_ch("g1", rating=1500), now_ms=1_000),
            (AcceptChallengeAction("g1"),),
        )
        # While full, two eligible challenges and one invalid challenge arrive.
        self.assertEqual(
            coord.handle_stream_event(make_ch("bad", variant="standard"), now_ms=1_100),
            (DeclineChallengeAction("bad", "variant"),),
        )
        self.assertEqual(
            coord.handle_stream_event(make_ch("low", rating=1600, rated=False), now_ms=1_200),
            (),
        )
        self.assertEqual(
            coord.handle_stream_event(make_ch("high", rating=2200, rated=True, title="LM"), now_ms=1_300),
            (),
        )
        self.assertEqual(
            coord.handle_stream_event(make_ch("canceled", rating=2500, rated=True), now_ms=1_400),
            (),
        )
        self.assertEqual(
            coord.handle_stream_event(ChallengeCanceledEvent("canceled"), now_ms=1_500),
            (),
        )

        # At 30,999 ms (29,999 ms after reservation), reservation g1 has not expired yet.
        self.assertEqual(coord.handle_tick(now_ms=30_999), ())
        self.assertEqual(coord.used_slots, 1)

        # At 31,000 ms (30,000 ms after reservation), g1 expires and highest-priority "high" is accepted.
        self.assertEqual(
            coord.handle_tick(now_ms=31_000),
            (AcceptChallengeAction("high"),),
        )

        # If "high" accept POST fails immediately, "low" is accepted next.
        self.assertEqual(
            coord.handle_accept_result("high", succeeded=False, now_ms=31_100),
            (AcceptChallengeAction("low"),),
        )

    def test_pending_challenge_declined_with_later_when_slots_stay_full(self) -> None:
        coord = Coordinator(make_cfg(concurrency=1), "minase-bot")
        coord.handle_stream_event(
            GameStartEvent("active1", has_moved=False, is_my_turn=True, seconds_left=600),
            now_ms=0,
        )
        self.assertEqual(coord.handle_stream_event(make_ch("wait1"), now_ms=1_000), ())
        self.assertEqual(coord.handle_tick(now_ms=30_999), ())
        self.assertEqual(
            coord.handle_tick(now_ms=31_000),
            (DeclineChallengeAction("wait1", "later"),),
        )

    def test_correspondence_yield_re_registers_and_takes_priority_over_new_challenges(self) -> None:
        coord = Coordinator(make_cfg(concurrency=1), "minase-bot")
        # Start a correspondence game on slot 1.
        self.assertEqual(
            coord.handle_stream_event(
                GameStartEvent("corr1", has_moved=True, is_my_turn=True, seconds_left=86400),
                now_ms=1_000,
            ),
            (SpawnWorkerAction("corr1", WorkerLaunchMode.INITIAL),),
        )
        # Worker finishes move and yields after 150s wait; checkin_seconds is 600s (600,000 ms).
        self.assertEqual(
            coord.handle_worker_exit("corr1", WorkerOutcome.CORRESPONDENCE_YIELD, now_ms=200_000),
            (),
        )
        self.assertEqual(coord.used_slots, 0)
        self.assertEqual(coord.queued_checkin_game_ids, ("corr1",))
        self.assertEqual(coord.next_wakeup_ms(), 800_000)

        # Before 800,000 ms, a realtime challenge CAN use the free slot.
        self.assertEqual(
            coord.handle_stream_event(make_ch("rt1", rating=2000), now_ms=300_000),
            (AcceptChallengeAction("rt1"),),
        )
        coord.handle_stream_event(
            GameStartEvent("rt1", has_moved=False, is_my_turn=True, seconds_left=600),
            now_ms=300_100,
        )

        # While rt1 is running, corr1 becomes due at 800_000 ms AND a high-priority challenge rt2 arrives.
        self.assertEqual(
            coord.handle_stream_event(make_ch("rt2", rating=2700, rated=True), now_ms=810_000),
            (),
        )

        # When rt1 finishes at 820_000 ms, due correspondence corr1 MUST launch BEFORE rt2!
        self.assertEqual(
            coord.handle_worker_exit("rt1", WorkerOutcome.GAME_FINISHED, now_ms=820_000),
            (SpawnWorkerAction("corr1", WorkerLaunchMode.CHECKIN),),
        )

        # When corr1 yields immediately (still opponent's turn), rt2 now gets accepted!
        self.assertEqual(
            coord.handle_worker_exit("corr1", WorkerOutcome.CORRESPONDENCE_YIELD, now_ms=820_500),
            (AcceptChallengeAction("rt2"),),
        )
        self.assertIn("corr1", coord.queued_checkin_game_ids)

        # If gameFinish arrives for corr1, it is removed from the check-in queue.
        self.assertEqual(coord.handle_stream_event(GameFinishEvent("corr1"), now_ms=821_000), ())
        self.assertNotIn("corr1", coord.queued_checkin_game_ids)

    def test_startup_burst_prioritizes_my_turn_games_and_deduplicates(self) -> None:
        coord = Coordinator(make_cfg(concurrency=2), "minase-bot")
        # Slot 1 & 2 filled by first two startup events; then opp_turn and my_turn arrive while full.
        self.assertEqual(
            coord.handle_stream_event(
                GameStartEvent("c1", has_moved=True, is_my_turn=False, seconds_left=432000),
                now_ms=100,
            ),
            (SpawnWorkerAction("c1", WorkerLaunchMode.CHECKIN),),
        )
        self.assertEqual(
            coord.handle_stream_event(
                GameStartEvent("c2", has_moved=True, is_my_turn=False, seconds_left=432000),
                now_ms=101,
            ),
            (SpawnWorkerAction("c2", WorkerLaunchMode.CHECKIN),),
        )
        self.assertEqual(
            coord.handle_stream_event(
                GameStartEvent("c3_opp", has_moved=True, is_my_turn=False, seconds_left=432000),
                now_ms=102,
            ),
            (),
        )
        self.assertEqual(
            coord.handle_stream_event(
                GameStartEvent("c4_mine", has_moved=True, is_my_turn=True, seconds_left=432000),
                now_ms=103,
            ),
            (),
        )
        # Duplicate gameStart for c3_opp is deduplicated.
        self.assertEqual(
            coord.handle_stream_event(
                GameStartEvent("c3_opp", has_moved=True, is_my_turn=False, seconds_left=432000),
                now_ms=104,
            ),
            (),
        )
        # When c1 yields, c4_mine (is_my_turn=True) launches ahead of c3_opp!
        self.assertEqual(
            coord.handle_worker_exit("c1", WorkerOutcome.CORRESPONDENCE_YIELD, now_ms=200),
            (SpawnWorkerAction("c4_mine", WorkerLaunchMode.CHECKIN),),
        )
        # The waiting opponent-turn game is not lost and starts only once.
        self.assertEqual(
            coord.handle_worker_exit("c2", WorkerOutcome.CORRESPONDENCE_YIELD, now_ms=201),
            (SpawnWorkerAction("c3_opp", WorkerLaunchMode.CHECKIN),),
        )
        self.assertEqual(
            coord.handle_worker_exit("c4_mine", WorkerOutcome.GAME_FINISHED, now_ms=202),
            (),
        )

    def test_delayed_realtime_gamestart_after_reservation_expiry_spawns_immediately(self) -> None:
        coord = Coordinator(make_cfg(concurrency=1), "minase-bot")
        self.assertEqual(
            coord.handle_stream_event(make_ch("rt_late"), now_ms=0),
            (AcceptChallengeAction("rt_late"),),
        )
        # Reservation expires at 30,000 ms, and another game takes the slot.
        self.assertEqual(coord.handle_tick(now_ms=30_000), ())
        coord.handle_stream_event(
            GameStartEvent("rt_other", has_moved=False, is_my_turn=True, seconds_left=600),
            now_ms=30_100,
        )
        # Now server actually delivers gameStart for rt_late! Because rt_late was a realtime challenge,
        # it spawns immediately rather than sitting in a correspondence queue and forfeiting.
        self.assertEqual(
            coord.handle_stream_event(
                GameStartEvent("rt_late", has_moved=False, is_my_turn=True, seconds_left=600),
                now_ms=30_500,
            ),
            (SpawnWorkerAction("rt_late", WorkerLaunchMode.INITIAL),),
        )
        self.assertEqual(coord.used_slots, 2)

    def test_worker_fault_bounded_backoff_restart_protects_slot_and_quarantines(self) -> None:
        # With concurrency=1, a pending challenge MUST NOT steal the slot of a faulting game during backoff!
        coord1 = Coordinator(make_cfg(concurrency=1), "minase-bot")
        coord1.handle_stream_event(
            GameStartEvent("g_active", has_moved=False, is_my_turn=True, seconds_left=600),
            now_ms=0,
        )
        self.assertEqual(coord1.handle_stream_event(make_ch("ch_steal"), now_ms=100), ())
        self.assertEqual(
            coord1.handle_worker_exit("g_active", WorkerOutcome.WORKER_FAULT, now_ms=200),
            (),
        )
        self.assertEqual(coord1.used_slots, 1)
        self.assertEqual(coord1.next_wakeup_ms(), 2_200)
        self.assertEqual(
            coord1.handle_tick(now_ms=2_200),
            (SpawnWorkerAction("g_active", WorkerLaunchMode.INITIAL),),
        )

        coord = Coordinator(make_cfg(concurrency=2), "minase-bot")
        coord.handle_stream_event(
            GameStartEvent("g_fault", has_moved=False, is_my_turn=True, seconds_left=600),
            now_ms=1_000,
        )
        # 1st fault -> restart after 2,000 ms
        self.assertEqual(
            coord.handle_worker_exit("g_fault", WorkerOutcome.WORKER_FAULT, now_ms=2_000),
            (),
        )
        self.assertEqual(coord.handle_tick(now_ms=3_999), ())
        self.assertEqual(
            coord.handle_tick(now_ms=4_000),
            (SpawnWorkerAction("g_fault", WorkerLaunchMode.INITIAL),),
        )
        # 2nd consecutive fault -> restart after 4,000 ms
        self.assertEqual(
            coord.handle_worker_exit("g_fault", WorkerOutcome.WORKER_FAULT, now_ms=5_000),
            (),
        )
        self.assertEqual(
            coord.handle_tick(now_ms=9_000),
            (SpawnWorkerAction("g_fault", WorkerLaunchMode.INITIAL),),
        )
        # 3rd consecutive fault -> restart after 8,000 ms
        self.assertEqual(
            coord.handle_worker_exit("g_fault", WorkerOutcome.WORKER_FAULT, now_ms=10_000),
            (),
        )
        self.assertEqual(
            coord.handle_tick(now_ms=18_000),
            (SpawnWorkerAction("g_fault", WorkerLaunchMode.INITIAL),),
        )
        # After 3 restarts, next consecutive fault quarantines the game_id!
        self.assertEqual(
            coord.handle_worker_exit("g_fault", WorkerOutcome.WORKER_FAULT, now_ms=19_000),
            (),
        )
        self.assertIn("g_fault", coord.quarantined_game_ids)
        self.assertEqual(coord.handle_tick(now_ms=100_000), ())

        # Progress resets consecutive fault count; QUARANTINE_FAULT quarantines immediately.
        coord.handle_stream_event(
            GameStartEvent("g_prog", has_moved=False, is_my_turn=True, seconds_left=600),
            now_ms=20_000,
        )
        coord.handle_worker_exit("g_prog", WorkerOutcome.WORKER_FAULT, now_ms=21_000)
        coord.handle_tick(now_ms=23_000)
        coord.handle_worker_progress("g_prog")
        coord.handle_worker_exit("g_prog", WorkerOutcome.WORKER_FAULT, now_ms=25_000)
        # Reset back to 1st backoff (2,000 ms instead of 4,000 ms)!
        self.assertEqual(
            coord.handle_tick(now_ms=27_000),
            (SpawnWorkerAction("g_prog", WorkerLaunchMode.INITIAL),),
        )
        coord.handle_worker_exit("g_prog", WorkerOutcome.QUARANTINE_FAULT, now_ms=28_000)
        self.assertIn("g_prog", coord.quarantined_game_ids)


if __name__ == "__main__":
    unittest.main()
