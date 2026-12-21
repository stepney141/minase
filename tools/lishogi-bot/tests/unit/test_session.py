"""Unit tests for GameSession state machine transitions (handshake, search, ponder, disconnect revocation, Stopping, POST reconciliation, watchdogs, correspondence)."""

from __future__ import annotations

import dataclasses
import unittest

from lishogi_bot.config import parse_config_toml
from lishogi_bot.coordinator import WorkerLaunchMode, WorkerOutcome
from lishogi_bot.session import (
    CloseEngineAction,
    EnginePhase,
    FinishSessionAction,
    GameSession,
    NotifyProgressAction,
    PostKind,
    PostStatus,
    ReconnectStreamAction,
    SendPostAction,
    SendUsiAction,
    SessionAction,
    SetTimerAction,
    StartEngineAction,
    TimerKind,
)
from lishogi_bot.types import (
    AccountInfo,
    Color,
    GameClockConfig,
    GameFullEvent,
    GameStateEvent,
    parse_initial_position,
)
from tests.unit.test_config import VALID_TOML

CFG = parse_config_toml(VALID_TOML)
ACCOUNT = AccountInfo(user_id="minase-bot", username="minase-bot")


def make_gf(
    *,
    bot_color: Color = Color.SENTE,
    clock: GameClockConfig | None = GameClockConfig(600_000, 0, 30_000, 1),
    speed: str = "rapid",
    moves: tuple[str, ...] = (),
    btime: int | None = 600_000,
    wtime: int | None = 600_000,
    binc: int = 0,
    winc: int = 0,
    byo: int = 30_000,
    status: str = "started",
) -> GameFullEvent:
    st = GameStateEvent(
        moves=moves,
        btime_ms=btime,
        wtime_ms=wtime,
        binc_ms=binc,
        winc_ms=winc,
        byo_ms=byo,
        status=status,
    )
    return GameFullEvent(
        game_id="g1",
        variant_key="chushogi",
        speed=speed,
        rated=False,
        clock=clock,
        initial_position=parse_initial_position("startpos"),
        bot_color=bot_color,
        sente_id="minase-bot" if bot_color is Color.SENTE else "opp",
        gote_id="minase-bot" if bot_color is Color.GOTE else "opp",
        state=st,
    )


def usi_cmds(actions: tuple[SessionAction, ...]) -> list[str]:
    return [a.command for a in actions if isinstance(a, SendUsiAction)]


def post_actions(actions: tuple[SessionAction, ...]) -> list[SendPostAction]:
    return [a for a in actions if isinstance(a, SendPostAction)]


def complete_handshake(sess: GameSession, now_ms: int = 100) -> tuple[SessionAction, ...]:
    a1 = sess.on_usi_line("usiok", now_ms=now_ms)
    cmds = usi_cmds(a1)
    assert "isready" in cmds, f"expected isready in {cmds}"
    sess.on_usi_line("info string network_sha256 546d2085" + "0" * 56, now_ms=now_ms + 10)
    return a1 + sess.on_usi_line("readyok", now_ms=now_ms + 20)


class TestGameSession(unittest.TestCase):
    def test_handshake_options_usinewgame_first_move_ponder_hit_and_erosion_fallback(self) -> None:
        sess = GameSession(CFG, ACCOUNT, "g1", WorkerLaunchMode.INITIAL)
        sess.on_stream_connected(1, now_ms=0)
        a_gf = sess.on_stream_event(1, make_gf(bot_color=Color.SENTE, moves=()), received_ms=10, now_ms=10)
        self.assertTrue(any(isinstance(a, StartEngineAction) for a in a_gf))
        self.assertIn("usi", usi_cmds(a_gf))
        # Hello chat sent once on initial game start with replaced {me}:
        chats = [p for p in post_actions(a_gf) if p.kind is PostKind.CHAT]
        self.assertEqual(len(chats), 1)
        self.assertIn("minase-bot", chats[0].chat_text or "")

        a_hs = complete_handshake(sess, now_ms=50)
        hs_cmds = usi_cmds(a_hs)
        for expected in (
            "setoption name RuleSet value lishogi",
            "setoption name EvalFile value /opt/minase/eval.nnue",
            "setoption name USI_Variant value chushogi",
            "setoption name Threads value 6",
            "setoption name USI_Hash value 2048",
            "setoption name ByoyomiMargin value 3000",
            "setoption name DrawValueBlack value -1",
            "setoption name DrawValueWhite value -1",
            "isready",
            "usinewgame",
            "position startpos",
            "go movetime 1000",
        ):
            self.assertIn(expected, hs_cmds)
        self.assertTrue(all("ResignValue" not in c for c in hs_cmds))
        self.assertEqual(sess.engine_phase, EnginePhase.SEARCHING)
        self.assertEqual(sess.network_sha256, "546d2085" + "0" * 56)

        # Duplicate gameState while searching MUST NOT re-trigger search:
        self.assertEqual(
            usi_cmds(sess.on_stream_event(1, make_gf(bot_color=Color.SENTE, moves=()).state, received_ms=80)),
            [],
        )

        # Bestmove with ponder move posts move ONLY (does NOT start go ponder before server gameState!):
        a_bm = sess.on_usi_line("bestmove 8i8h ponder 5d5e", now_ms=200)
        self.assertEqual(usi_cmds(a_bm), [])
        moves_posted = [p for p in post_actions(a_bm) if p.kind is PostKind.MOVE]
        self.assertEqual(len(moves_posted), 1)
        self.assertEqual(moves_posted[0].move, "8i8h")

        # Duplicate gameState at ply 0 while IN_FLIGHT MUST NOT search or post again:
        a_dup = sess.on_stream_event(1, make_gf(bot_color=Color.SENTE, moves=()).state, received_ms=210)
        self.assertEqual(usi_cmds(a_dup), [])
        self.assertEqual(post_actions(a_dup), [])

        # Server broadcasts our move reflected (ply 1, opponent turn) BEFORE POST completes -> starts go ponder & confirms move!
        st_ply1 = GameStateEvent(
            moves=("8i8h",),
            btime_ms=600_000,
            wtime_ms=600_000,
            binc_ms=0,
            winc_ms=0,
            byo_ms=30_000,
            status="started",
        )
        a_p1 = sess.on_stream_event(1, st_ply1, received_ms=250, now_ms=255)
        self.assertEqual(
            usi_cmds(a_p1),
            [
                "position startpos moves 8i8h 5d5e",
                "go ponder btime 600000 wtime 599995 byoyomi 30000",
            ],
        )
        self.assertEqual(sess.engine_phase, EnginePhase.PONDERING)
        self.assertTrue(any(isinstance(a, NotifyProgressAction) for a in a_p1))

        # Late RETRYABLE_ERROR from the already-confirmed POST is ignored (does NOT reconnect or mark Uncertain)!
        a_late_post = sess.on_post_result(moves_posted[0].request_id, PostStatus.RETRYABLE_ERROR, now_ms=300)
        self.assertFalse(any(isinstance(a, ReconnectStreamAction) for a in a_late_post))

        # Opponent plays the pondered move 5d5e within 250 ms erosion -> ponderhit!
        st_ply2 = dataclasses.replace(st_ply1, moves=("8i8h", "5d5e"), btime_ms=600_000, wtime_ms=600_000)
        a_hit = sess.on_stream_event(1, st_ply2, received_ms=500, now_ms=520)
        self.assertEqual(usi_cmds(a_hit), ["ponderhit"])
        self.assertEqual(sess.engine_phase, EnginePhase.SEARCHING)

        # Next move + ponder, then opponent plays pondered move WITH > 250 ms clock erosion -> stop instead of ponderhit!
        a_bm2 = sess.on_usi_line("bestmove 7j6h ponder 2c2b", now_ms=900)
        req2 = [p for p in post_actions(a_bm2) if p.kind is PostKind.MOVE][0]
        sess.on_post_result(req2.request_id, PostStatus.OK, now_ms=920)
        st_ply3 = dataclasses.replace(st_ply1, moves=("8i8h", "5d5e", "7j6h"), btime_ms=595_000)
        sess.on_stream_event(1, st_ply3, received_ms=930, now_ms=930)
        self.assertEqual(sess.engine_phase, EnginePhase.PONDERING)

        # Opponent plays 2c2b, BUT worker processed it 400 ms late (> 250 ms limit)!
        st_ply4_lag = dataclasses.replace(st_ply3, moves=("8i8h", "5d5e", "7j6h", "2c2b"))
        a_eroded = sess.on_stream_event(1, st_ply4_lag, received_ms=1_000, now_ms=1_400)
        self.assertEqual(usi_cmds(a_eroded), ["stop"])
        self.assertEqual(sess.engine_phase, EnginePhase.STOPPING)

        # Stopping discards bestmove resign and starts fresh normal go with eroded clock!
        a_reclaimed = sess.on_usi_line("bestmove resign", now_ms=1_410)
        self.assertEqual(post_actions(a_reclaimed), [])
        self.assertEqual(
            usi_cmds(a_reclaimed),
            [
                "position startpos moves 8i8h 5d5e 7j6h 2c2b",
                "go btime 594590 wtime 600000 byoyomi 30000",
            ],
        )

    def test_ponder_miss_skip_ponder_when_opponent_already_replied_and_unsolicited_bestmove_fault(self) -> None:
        sess = GameSession(CFG, ACCOUNT, "g1", WorkerLaunchMode.INITIAL)
        sess.on_stream_connected(1, now_ms=0)
        sess.on_stream_event(1, make_gf(bot_color=Color.SENTE, moves=()), received_ms=0)
        complete_handshake(sess, now_ms=10)
        a_bm = sess.on_usi_line("bestmove 8i8h ponder 5d5e", now_ms=50)
        sess.on_post_result(post_actions(a_bm)[0].request_id, PostStatus.OK, now_ms=60)

        # Stream jumps straight to ply 2 (opponent already replied 2c2b before ply 1 notification) -> skips ponder, runs normal go!
        st_jump = GameStateEvent(
            moves=("8i8h", "2c2b"),
            btime_ms=600_000,
            wtime_ms=600_000,
            binc_ms=0,
            winc_ms=0,
            byo_ms=30_000,
            status="started",
        )
        a_jump = sess.on_stream_event(1, st_jump, received_ms=100, now_ms=100)
        self.assertEqual(
            usi_cmds(a_jump),
            [
                "position startpos moves 8i8h 2c2b",
                "go btime 600000 wtime 600000 byoyomi 30000",
            ],
        )

        # Start ponder on ply 3, then receive unsolicited bestmove while PONDERING -> protocol violation fault!
        sess.on_usi_line("bestmove 7j6h ponder 5d5e", now_ms=200)
        sess.on_stream_event(
            1,
            dataclasses.replace(st_jump, moves=("8i8h", "2c2b", "7j6h")),
            received_ms=250,
            now_ms=250,
        )
        self.assertEqual(sess.engine_phase, EnginePhase.PONDERING)
        a_proto_err = sess.on_usi_line("bestmove 5d5e", now_ms=260)
        self.assertTrue(any(isinstance(a, CloseEngineAction) and a.force for a in a_proto_err))
        self.assertTrue(
            any(
                isinstance(a, FinishSessionAction) and a.outcome is WorkerOutcome.WORKER_FAULT
                for a in a_proto_err
            )
        )

    def test_disconnect_immediately_revokes_search_and_reconnect_never_uses_ponderhit_or_stale_connection(self) -> None:
        # 1. Disconnect during normal SEARCHING: bestmove arriving before reconnect MUST NOT be posted!
        sess = GameSession(CFG, ACCOUNT, "g1", WorkerLaunchMode.INITIAL)
        sess.on_stream_connected(1, now_ms=0)
        sess.on_stream_event(1, make_gf(bot_color=Color.SENTE, moves=()), received_ms=0)
        complete_handshake(sess, now_ms=10)
        self.assertEqual(sess.engine_phase, EnginePhase.SEARCHING)

        a_disc = sess.on_stream_disconnected(1, now_ms=100, retry_delay_ms=1_000)
        self.assertEqual(usi_cmds(a_disc), ["stop"])
        self.assertEqual(sess.engine_phase, EnginePhase.STOPPING)

        # Stale event from old connection_id 1 is completely ignored:
        self.assertEqual(
            sess.on_stream_event(
                1,
                make_gf(bot_color=Color.SENTE, moves=("8i8h", "5d5e")).state,
                received_ms=105,
            ),
            (),
        )

        # Second disconnect while STOPPING does NOT send a second stop:
        sess.on_stream_connected(2, now_ms=108)
        a_disc_again = sess.on_stream_disconnected(2, now_ms=110)
        self.assertEqual(usi_cmds(a_disc_again), [])
        self.assertEqual(sess.engine_phase, EnginePhase.STOPPING)

        # bestmove arriving while STOPPING and disconnected is discarded!
        a_bm_disc = sess.on_usi_line("bestmove 8i8h", now_ms=120)
        self.assertEqual(post_actions(a_bm_disc), [])
        self.assertEqual(sess.engine_phase, EnginePhase.IDLE)

        # Reconnect on connection_id 3 where opponent is to move -> stays IDLE without searching!
        sess.on_stream_connected(3, now_ms=1_100)
        a_reconn_opp = sess.on_stream_event(
            3,
            make_gf(bot_color=Color.SENTE, moves=("8i8h",)),
            received_ms=1_150,
        )
        self.assertEqual(usi_cmds(a_reconn_opp), [])
        self.assertEqual(sess.engine_phase, EnginePhase.IDLE)

        # Late/stale on_stream_connected(1) or on_stream_connected(2) MUST NOT regress connection_id!
        self.assertEqual(sess.on_stream_connected(1, now_ms=1_155), ())
        self.assertEqual(sess.on_stream_connected(2, now_ms=1_156), ())

        # Late/stale event from old connection_id 1 AFTER connection_id 3 is synced MUST be rejected!
        self.assertEqual(
            sess.on_stream_event(
                1,
                make_gf(bot_color=Color.SENTE, moves=("8i8h", "5d5e"), status="resign"),
                received_ms=1_160,
            ),
            (),
        )
        self.assertEqual(sess.engine_phase, EnginePhase.IDLE)

        # 2. Disconnect during PONDERING when opponent played the pondered move while disconnected:
        # MUST send stop (NEVER ponderhit) and re-search with fresh gameFull clock!
        sess2 = GameSession(CFG, ACCOUNT, "g2", WorkerLaunchMode.INITIAL)
        sess2.on_stream_connected(1, now_ms=0)
        sess2.on_stream_event(1, make_gf(bot_color=Color.SENTE, moves=("8i8h", "5d5e")), received_ms=0)
        complete_handshake(sess2, now_ms=10)
        sess2.on_usi_line("bestmove 7j6h ponder 2c2b", now_ms=50)
        sess2.on_stream_event(
            1,
            make_gf(bot_color=Color.SENTE, moves=("8i8h", "5d5e", "7j6h")).state,
            received_ms=80,
        )
        self.assertEqual(sess2.engine_phase, EnginePhase.PONDERING)

        # Disconnect -> stop sent immediately; reconnect arrives BEFORE bestmove is reclaimed!
        a_d2 = sess2.on_stream_disconnected(1, now_ms=100)
        self.assertEqual(usi_cmds(a_d2), ["stop"])
        sess2.on_stream_connected(2, now_ms=200)
        a_gf2 = sess2.on_stream_event(
            2,
            make_gf(
                bot_color=Color.SENTE,
                moves=("8i8h", "5d5e", "7j6h", "2c2b"),
                btime=450_000,
                wtime=580_000,
            ),
            received_ms=210,
            now_ms=210,
        )
        # Still STOPPING: must NOT send a second stop, must NOT send ponderhit, must wait for bestmove!
        self.assertEqual(usi_cmds(a_gf2), [])
        a_reclaim2 = sess2.on_usi_line("bestmove 6i6h", now_ms=230)
        self.assertEqual(post_actions(a_reclaim2), [])
        self.assertEqual(
            usi_cmds(a_reclaim2),
            [
                "position startpos moves 8i8h 5d5e 7j6h 2c2b",
                "go btime 449980 wtime 580000 byoyomi 30000",
            ],
        )

        # Even if a snapshot gameFull arrives directly while PONDERING with matching move and 0 clock drop,
        # snapshot gameFull MUST send stop (never ponderhit)!
        sess2.on_usi_line("bestmove 6i6h ponder 5a6b", now_ms=250)
        sess2.on_stream_event(
            2,
            make_gf(bot_color=Color.SENTE, moves=("8i8h", "5d5e", "7j6h", "2c2b", "6i6h"), btime=449_980, wtime=580_000).state,
            received_ms=260,
        )
        self.assertEqual(sess2.engine_phase, EnginePhase.PONDERING)
        a_snap_ponder = sess2.on_stream_event(
            2,
            make_gf(
                bot_color=Color.SENTE,
                moves=("8i8h", "5d5e", "7j6h", "2c2b", "6i6h", "5a6b"),
                btime=449_980,
                wtime=580_000,
            ),
            received_ms=270,
            now_ms=270,
        )
        self.assertEqual(usi_cmds(a_snap_ponder), ["stop"])
        self.assertEqual(sess2.engine_phase, EnginePhase.STOPPING)

    def test_uncertain_post_reconciliation_four_branches_and_max_one_retry(self) -> None:
        # Helper to bring session to IN_FLIGHT move POST "8i8h" at ply 0:
        def setup_in_flight() -> tuple[GameSession, SendPostAction]:
            s = GameSession(CFG, ACCOUNT, "g1", WorkerLaunchMode.INITIAL)
            s.on_stream_connected(1, now_ms=0)
            s.on_stream_event(1, make_gf(bot_color=Color.SENTE, moves=()), received_ms=0)
            complete_handshake(s, now_ms=10)
            abm = s.on_usi_line("bestmove 8i8h", now_ms=50)
            req = [p for p in post_actions(abm) if p.kind is PostKind.MOVE][0]
            return s, req

        # Branch A: POST fails retryably -> reconnects -> gameFull shows our move "8i8h" was accepted -> Confirmed, NO resend!
        s_acc, req_acc = setup_in_flight()
        a_unc = s_acc.on_post_result(req_acc.request_id, PostStatus.RETRYABLE_ERROR, now_ms=100)
        self.assertEqual(post_actions(a_unc), [])
        self.assertTrue(any(isinstance(a, ReconnectStreamAction) for a in a_unc))
        s_acc.on_stream_connected(2, now_ms=200)
        a_rec_acc = s_acc.on_stream_event(
            2,
            make_gf(bot_color=Color.SENTE, moves=("8i8h",)),
            received_ms=210,
        )
        self.assertEqual(post_actions(a_rec_acc), [])

        # Branch B: gameFull shows ply==0 still our turn -> retries ONCE (attempt=2); if attempt=2 also fails and ply==0 -> WorkerFault!
        s_ret, req_ret = setup_in_flight()
        s_ret.on_post_result(req_ret.request_id, PostStatus.RETRYABLE_ERROR, now_ms=100)
        s_ret.on_stream_connected(2, now_ms=200)
        a_rec_ret = s_ret.on_stream_event(2, make_gf(bot_color=Color.SENTE, moves=()), received_ms=210)
        retries = [p for p in post_actions(a_rec_ret) if p.kind is PostKind.MOVE]
        self.assertEqual(len(retries), 1)
        self.assertEqual(retries[0].move, "8i8h")
        self.assertEqual(retries[0].attempt, 2)
        self.assertEqual(usi_cmds(a_rec_ret), [])  # Does NOT re-search!

        # Attempt 2 also fails retryably and reconciles to ply==0 -> faults instead of 3rd retry!
        s_ret.on_post_result(retries[0].request_id, PostStatus.RETRYABLE_ERROR, now_ms=300)
        s_ret.on_stream_connected(3, now_ms=400)
        a_rec_fail = s_ret.on_stream_event(3, make_gf(bot_color=Color.SENTE, moves=()), received_ms=410)
        self.assertEqual([p for p in post_actions(a_rec_fail) if p.kind is PostKind.MOVE], [])
        self.assertTrue(
            any(
                isinstance(a, FinishSessionAction) and a.outcome is WorkerOutcome.WORKER_FAULT
                for a in a_rec_fail
            )
        )

        # Branch C: gameFull shows game already finished -> finishes cleanly without resend!
        s_fin, req_fin = setup_in_flight()
        s_fin.on_post_result(req_fin.request_id, PostStatus.RETRYABLE_ERROR, now_ms=100)
        s_fin.on_stream_connected(2, now_ms=200)
        a_rec_fin = s_fin.on_stream_event(
            2,
            make_gf(bot_color=Color.SENTE, moves=(), status="aborted"),
            received_ms=210,
        )
        self.assertEqual([p for p in post_actions(a_rec_fin) if p.kind is PostKind.MOVE], [])
        self.assertTrue(
            any(
                isinstance(a, FinishSessionAction) and a.outcome is WorkerOutcome.GAME_FINISHED
                for a in a_rec_fin
            )
        )

        # Branch D: gameFull shows a DIFFERENT move at ply 0 -> protocol mismatch WorkerFault, NO resend!
        s_mis, req_mis = setup_in_flight()
        s_mis.on_post_result(req_mis.request_id, PostStatus.RETRYABLE_ERROR, now_ms=100)
        s_mis.on_stream_connected(2, now_ms=200)
        a_rec_mis = s_mis.on_stream_event(
            2,
            make_gf(bot_color=Color.SENTE, moves=("7j6h",)),
            received_ms=210,
        )
        self.assertEqual([p for p in post_actions(a_rec_mis) if p.kind is PostKind.MOVE], [])
        self.assertTrue(
            any(
                isinstance(a, FinishSessionAction) and a.outcome is WorkerOutcome.WORKER_FAULT
                for a in a_rec_mis
            )
        )

        # Branch E: 429 Retry-After race (earlier stream disconnect schedules 1s reconnect before 60s 429 arrives):
        # premature gameFull at 1,400 ms MUST NOT resend before 60,400 ms; RECONNECT_WAIT timer at 60,400 ms triggers fresh reconnect + attempt 2!
        s_429, req_429 = setup_in_flight()
        s_429.on_stream_disconnected(1, now_ms=300, retry_delay_ms=1_000)
        a_429 = s_429.on_post_result(
            req_429.request_id,
            PostStatus.RETRYABLE_ERROR,
            now_ms=400,
            retry_after_ms=60_000,
        )
        rw_timer = [a for a in a_429 if isinstance(a, SetTimerAction) and a.kind is TimerKind.RECONNECT_WAIT][0]
        self.assertEqual(rw_timer.deadline_ms, 60_400)
        s_429.on_stream_connected(2, now_ms=1_300)
        a_early_gf = s_429.on_stream_event(2, make_gf(bot_color=Color.SENTE, moves=()), received_ms=1_400)
        self.assertEqual([p for p in post_actions(a_early_gf) if p.kind is PostKind.MOVE], [])
        rw_timer2 = [a for a in a_early_gf if isinstance(a, SetTimerAction) and a.kind is TimerKind.RECONNECT_WAIT][0]
        self.assertEqual(rw_timer2.deadline_ms, 60_400)
        a_rw_exp = s_429.on_timer_expired(rw_timer2.timer_id, now_ms=60_400)
        self.assertTrue(any(isinstance(a, ReconnectStreamAction) for a in a_rw_exp))
        s_429.on_stream_connected(3, now_ms=60_450)
        a_after_429 = s_429.on_stream_event(3, make_gf(bot_color=Color.SENTE, moves=()), received_ms=60_500)
        retries_429 = [p for p in post_actions(a_after_429) if p.kind is PostKind.MOVE]
        self.assertEqual(len(retries_429), 1)
        self.assertEqual(retries_429[0].attempt, 2)

    def test_resignation_errors_watchdogs_opening_abort_and_correspondence_checkin_and_timer_cancellation(self) -> None:
        # 1. Adopted bestmove resign calls resign POST:
        sess = GameSession(CFG, ACCOUNT, "g1", WorkerLaunchMode.INITIAL)
        sess.on_stream_connected(1, now_ms=0)
        sess.on_stream_event(1, make_gf(bot_color=Color.SENTE, moves=("8i8h", "5d5e")), received_ms=0)
        complete_handshake(sess, now_ms=10)
        a_res = sess.on_usi_line("bestmove resign", now_ms=50)
        self.assertEqual([p.kind for p in post_actions(a_res)], [PostKind.RESIGN])

        # 2. Engine info string error -> immediate forced close + WorkerFault:
        a_err = sess.on_usi_line("info string error: illegal move", now_ms=60)
        self.assertTrue(any(isinstance(a, CloseEngineAction) and a.force for a in a_err))
        self.assertTrue(
            any(
                isinstance(a, FinishSessionAction) and a.outcome is WorkerOutcome.WORKER_FAULT
                for a in a_err
            )
        )

        # 3. Handshake missing network_sha256 before readyok, plus Handshake / Search / Stop watchdog timeouts -> WorkerFault:
        s_nosha = GameSession(CFG, ACCOUNT, "g_nosha", WorkerLaunchMode.INITIAL)
        s_nosha.on_stream_connected(1, now_ms=0)
        s_nosha.on_stream_event(1, make_gf(bot_color=Color.SENTE, moves=()), received_ms=0)
        s_nosha.on_usi_line("usiok", now_ms=5)
        a_nosha = s_nosha.on_usi_line("readyok", now_ms=10)
        self.assertTrue(any(isinstance(a, CloseEngineAction) and a.force for a in a_nosha))
        self.assertTrue(
            any(isinstance(a, FinishSessionAction) and a.outcome is WorkerOutcome.WORKER_FAULT for a in a_nosha)
        )

        s_hw = GameSession(CFG, ACCOUNT, "g_hw", WorkerLaunchMode.INITIAL)
        s_hw.on_stream_connected(1, now_ms=0)
        a_init = s_hw.on_stream_event(1, make_gf(bot_color=Color.SENTE, moves=()), received_ms=0)
        hw_timer = [a for a in a_init if isinstance(a, SetTimerAction) and a.kind is TimerKind.HANDSHAKE_WATCHDOG][0]
        a_hw_exp = s_hw.on_timer_expired(hw_timer.timer_id, now_ms=hw_timer.deadline_ms)
        self.assertTrue(any(isinstance(a, CloseEngineAction) and a.force for a in a_hw_exp))
        self.assertTrue(
            any(
                isinstance(a, FinishSessionAction) and a.outcome is WorkerOutcome.WORKER_FAULT
                for a in a_hw_exp
            )
        )

        # Search watchdog timeout -> forced close + WorkerFault:
        s_sw = GameSession(CFG, ACCOUNT, "g_sw", WorkerLaunchMode.INITIAL)
        s_sw.on_stream_connected(1, now_ms=0)
        s_sw.on_stream_event(1, make_gf(bot_color=Color.SENTE, moves=()), received_ms=0)
        a_sw_hs = complete_handshake(s_sw, now_ms=10)
        sw_timer = [a for a in a_sw_hs if isinstance(a, SetTimerAction) and a.kind is TimerKind.SEARCH_WATCHDOG][0]
        a_sw_exp = s_sw.on_timer_expired(sw_timer.timer_id, now_ms=sw_timer.deadline_ms)
        self.assertTrue(any(isinstance(a, CloseEngineAction) and a.force for a in a_sw_exp))
        self.assertTrue(
            any(isinstance(a, FinishSessionAction) and a.outcome is WorkerOutcome.WORKER_FAULT for a in a_sw_exp)
        )

        # Stop watchdog timeout, game finish during STOPPING (waits for bestmove before quit), and info string error during STOPPING:
        s_stw = GameSession(CFG, ACCOUNT, "g_stw", WorkerLaunchMode.INITIAL)
        s_stw.on_stream_connected(1, now_ms=0)
        s_stw.on_stream_event(1, make_gf(bot_color=Color.SENTE, moves=()), received_ms=0)
        complete_handshake(s_stw, now_ms=10)
        a_fin_stop = s_stw.on_stream_event(
            1,
            make_gf(bot_color=Color.SENTE, moves=(), status="resign").state,
            received_ms=50,
        )
        # While STOPPING after terminal event, quit MUST NOT be sent yet!
        self.assertEqual(usi_cmds(a_fin_stop), ["stop"])
        self.assertFalse(any(isinstance(a, CloseEngineAction) for a in a_fin_stop))
        # Once bestmove is reclaimed, quit and FinishSessionAction(GAME_FINISHED) are emitted:
        a_fin_reclaim = s_stw.on_usi_line("bestmove 8i8h", now_ms=60)
        self.assertEqual(usi_cmds(a_fin_reclaim), ["quit"])
        self.assertTrue(
            any(isinstance(a, FinishSessionAction) and a.outcome is WorkerOutcome.GAME_FINISHED for a in a_fin_reclaim)
        )

        # Stop watchdog expiry AND info string error during STOPPING:
        for use_watchdog in (True, False):
            s_st2 = GameSession(CFG, ACCOUNT, "g_st2", WorkerLaunchMode.INITIAL)
            s_st2.on_stream_connected(1, now_ms=0)
            s_st2.on_stream_event(1, make_gf(bot_color=Color.SENTE, moves=()), received_ms=0)
            complete_handshake(s_st2, now_ms=10)
            a_d = s_st2.on_stream_disconnected(1, now_ms=50)
            stop_t = [a for a in a_d if isinstance(a, SetTimerAction) and a.kind is TimerKind.STOP_WATCHDOG][0]
            a_fault = (
                s_st2.on_timer_expired(stop_t.timer_id, now_ms=stop_t.deadline_ms)
                if use_watchdog
                else s_st2.on_usi_line("info string error: crash during stop", now_ms=55)
            )
            self.assertTrue(any(isinstance(a, CloseEngineAction) and a.force for a in a_fault))
            self.assertTrue(
                any(isinstance(a, FinishSessionAction) and a.outcome is WorkerOutcome.WORKER_FAULT for a in a_fault)
            )

        # 4. Opening abort timer on opponent's turn (ply 0, bot is GOTE):
        s_ab = GameSession(CFG, ACCOUNT, "g_ab", WorkerLaunchMode.INITIAL)
        s_ab.on_stream_connected(1, now_ms=0)
        a_ab_init = s_ab.on_stream_event(1, make_gf(bot_color=Color.GOTE, moves=()), received_ms=1_000)
        ab_timer = [a for a in a_ab_init if isinstance(a, SetTimerAction) and a.kind is TimerKind.OPENING_ABORT][0]
        self.assertEqual(ab_timer.deadline_ms, 31_000)
        a_ab_fire = s_ab.on_timer_expired(ab_timer.timer_id, now_ms=31_000)
        ab_posts = [p for p in post_actions(a_ab_fire) if p.kind is PostKind.ABORT]
        self.assertEqual(len(ab_posts), 1)
        a_ab_done = s_ab.on_post_result(ab_posts[0].request_id, PostStatus.OK, now_ms=31_100)
        self.assertTrue(
            any(
                isinstance(a, FinishSessionAction) and a.outcome is WorkerOutcome.GAME_FINISHED
                for a in a_ab_done
            )
        )

        # 5. Correspondence CHECKIN on opponent's turn yields IMMEDIATELY without starting engine:
        s_chk = GameSession(CFG, ACCOUNT, "g_corr", WorkerLaunchMode.CHECKIN)
        s_chk.on_stream_connected(1, now_ms=0)
        a_chk = s_chk.on_stream_event(
            1,
            make_gf(bot_color=Color.GOTE, clock=None, speed="correspondence", moves=()),
            received_ms=10,
        )
        self.assertFalse(any(isinstance(a, StartEngineAction) for a in a_chk))
        self.assertTrue(
            any(
                isinstance(a, FinishSessionAction) and a.outcome is WorkerOutcome.CORRESPONDENCE_YIELD
                for a in a_chk
            )
        )

        # 6. Correspondence INITIAL on opponent's turn sets 150s timer, CANCELS it if opponent moves at 149s (so our 600s search is NOT killed at 150s!), and sets new 150s timer after our move!
        s_cinit = GameSession(CFG, ACCOUNT, "g_corr2", WorkerLaunchMode.INITIAL)
        s_cinit.on_stream_connected(1, now_ms=0)
        a_ci = s_cinit.on_stream_event(
            1,
            make_gf(bot_color=Color.GOTE, clock=None, speed="correspondence", moves=(), btime=86400000, wtime=86400000),
            received_ms=1_000,
        )
        complete_handshake(s_cinit, now_ms=1_050)
        disc_t1 = [a for a in a_ci if isinstance(a, SetTimerAction) and a.kind is TimerKind.CORRESPONDENCE_DISCONNECT][0]
        self.assertEqual(disc_t1.deadline_ms, 151_000)

        # Stream blips and reconnects at t=20_000 while still opponent's turn -> 151_000 ms deadline MUST be preserved (neither lost nor extended)!
        s_cinit.on_stream_disconnected(1, now_ms=19_000)
        s_cinit.on_stream_connected(2, now_ms=19_500)
        a_ci_reconn = s_cinit.on_stream_event(
            2,
            make_gf(bot_color=Color.GOTE, clock=None, speed="correspondence", moves=(), btime=86400000, wtime=86400000),
            received_ms=20_000,
        )
        disc_t1_rearmed = [
            a for a in a_ci_reconn if isinstance(a, SetTimerAction) and a.kind is TimerKind.CORRESPONDENCE_DISCONNECT
        ][0]
        self.assertEqual(disc_t1_rearmed.deadline_ms, 151_000)

        # At t=150_000 (149s), opponent moves! Our 600s search begins, and old timer expiration at 151_000 MUST be ignored!
        st_opp_mv = GameStateEvent(
            moves=("8i8h",),
            btime_ms=86400000,
            wtime_ms=86400000,
            binc_ms=0,
            winc_ms=0,
            byo_ms=0,
            status="started",
        )
        a_our_turn = s_cinit.on_stream_event(2, st_opp_mv, received_ms=150_000, now_ms=150_000)
        self.assertIn("go movetime 600000", usi_cmds(a_our_turn))
        self.assertEqual(s_cinit.on_timer_expired(disc_t1_rearmed.timer_id, now_ms=151_000), ())
        self.assertEqual(s_cinit.engine_phase, EnginePhase.SEARCHING)

        # At t=500_000 (350s into our 600s search), we move; once reflected on stream, new 150s timer fires -> CORRESPONDENCE_YIELD!
        a_cbm = s_cinit.on_usi_line("bestmove 5d5e", now_ms=500_000)
        s_cinit.on_post_result(post_actions(a_cbm)[0].request_id, PostStatus.OK, now_ms=500_100)
        a_refl = s_cinit.on_stream_event(
            2,
            dataclasses.replace(st_opp_mv, moves=("8i8h", "5d5e")),
            received_ms=500_200,
        )
        disc_t2 = [a for a in a_refl if isinstance(a, SetTimerAction) and a.kind is TimerKind.CORRESPONDENCE_DISCONNECT][0]
        self.assertEqual(disc_t2.deadline_ms, 650_200)
        a_yield = s_cinit.on_timer_expired(disc_t2.timer_id, now_ms=650_200)
        self.assertIn("quit", usi_cmds(a_yield))
        self.assertTrue(
            any(
                isinstance(a, FinishSessionAction) and a.outcome is WorkerOutcome.CORRESPONDENCE_YIELD
                for a in a_yield
            )
        )


if __name__ == "__main__":
    unittest.main()
