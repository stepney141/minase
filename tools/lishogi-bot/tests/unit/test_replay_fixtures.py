"""Replay real lishogi game stream fixtures (atUyB0E8, 50YypZq3, cvhZnb5v, 0Ohthg7U, Y1Eow088) through GameSession."""

from __future__ import annotations

import json
import unittest
from pathlib import Path

from lishogi_bot.config import parse_config_toml
from lishogi_bot.coordinator import WorkerLaunchMode, WorkerOutcome
from lishogi_bot.session import (
    EnginePhase,
    FinishSessionAction,
    GameSession,
    PostKind,
    PostStatus,
    SendPostAction,
    SendUsiAction,
    SessionAction,
    StartEngineAction,
)
from lishogi_bot.types import (
    AccountInfo,
    GameFullEvent,
    GameStateEvent,
    parse_game_stream_event,
)
from tests.unit.test_config import VALID_TOML

CFG = parse_config_toml(VALID_TOML)
ACCOUNT = AccountInfo(user_id="minase-bot", username="minase-bot")
FIXTURES_DIR = Path(__file__).resolve().parents[1] / "fixtures"


def load_fixture(name: str) -> list[dict[str, object]]:
    path = FIXTURES_DIR / name
    return [
        json.loads(line)
        for line in path.read_text(encoding="utf-8").splitlines()
        if line.strip()
    ]


def find_next_moves_in_fixture(
    records: list[dict[str, object]],
    start_idx: int,
    current_ply: int,
) -> tuple[str | None, str | None, bool]:
    """Read our move at current_ply (or explicit 'resign' terminal event), opponent's reply at current_ply + 1, and whether a disconnect intervened first."""
    our_move: str | None = None
    saw_resign_at_current_ply = False
    for rec in records[start_idx + 1 :]:
        if rec["kind"] == "disconnect":
            if our_move is None and not saw_resign_at_current_ply:
                return None, None, True
            continue
        if rec["kind"] != "event":
            continue
        payload = rec["payload"]
        assert isinstance(payload, dict)
        st = payload["state"] if payload["type"] == "gameFull" else payload
        if not isinstance(st, dict) or "moves" not in st:
            continue
        moves_str = st["moves"]
        assert isinstance(moves_str, str)
        moves = tuple(moves_str.split()) if moves_str else ()
        if our_move is None and len(moves) > current_ply:
            our_move = moves[current_ply]
        if our_move is None and len(moves) == current_ply:
            status = st.get("status")
            if status == "resign":
                saw_resign_at_current_ply = True
            elif status not in (None, "started"):
                return None, None, True
        if our_move is not None and len(moves) > current_ply + 1:
            return our_move, moves[current_ply + 1], False
    if our_move is not None:
        return our_move, None, False
    if saw_resign_at_current_ply:
        return "resign", None, False
    return None, None, False


def drive_realtime_fixture(
    records: list[dict[str, object]],
    *,
    predict_ponder_every: int = 2,
) -> tuple[list[str], list[SendPostAction], list[FinishSessionAction]]:
    sess = GameSession(CFG, ACCOUNT, "fixture", WorkerLaunchMode.INITIAL)
    all_usi: list[str] = []
    all_posts: list[SendPostAction] = []
    finishes: list[FinishSessionAction] = []
    connected_cid: int | None = None
    turn_counter = 0
    latest_moves_len = 0

    def process_actions(actions: tuple[SessionAction, ...], idx: int, now_ms: int) -> None:
        nonlocal turn_counter
        q = list(actions)
        while q:
            act = q.pop(0)
            if isinstance(act, StartEngineAction):
                continue
            if isinstance(act, SendUsiAction):
                all_usi.append(act.command)
                if act.command == "usi":
                    q.extend(sess.on_usi_line("usiok", now_ms=now_ms + 1))
                elif act.command == "isready":
                    q.extend(
                        sess.on_usi_line(
                            "info string network_sha256 " + "a" * 64,
                            now_ms=now_ms + 2,
                        )
                    )
                    q.extend(sess.on_usi_line("readyok", now_ms=now_ms + 3))
                elif act.command.startswith("go") and not act.command.startswith("go ponder"):
                    turn_counter += 1
                    our_mv, actual_opp, disconnected_first = find_next_moves_in_fixture(
                        records, idx, latest_moves_len
                    )
                    if disconnected_first:
                        # Stream disconnected while engine was still thinking on this ply!
                        continue
                    assert our_mv is not None
                    if our_mv == "resign":
                        bm = "bestmove resign"
                    else:
                        # Alternate ponder hit (actual_opp) and ponder miss ("1a1b")!
                        ponder_mv = (
                            actual_opp
                            if (actual_opp and turn_counter % predict_ponder_every == 0)
                            else "1a1b"
                        )
                        bm = f"bestmove {our_mv} ponder {ponder_mv}"
                    q.extend(sess.on_usi_line(bm, now_ms=now_ms + 10, search_id=act.search_id))
                elif act.command == "ponderhit":
                    turn_counter += 1
                    our_mv, actual_opp, disconnected_first = find_next_moves_in_fixture(
                        records, idx, latest_moves_len
                    )
                    if disconnected_first:
                        continue
                    ponder_mv = (
                        actual_opp
                        if (actual_opp and turn_counter % predict_ponder_every == 0)
                        else "1a1b"
                    )
                    bm = "bestmove resign" if our_mv == "resign" else f"bestmove {our_mv} ponder {ponder_mv}"
                    q.extend(sess.on_usi_line(bm, now_ms=now_ms + 10, search_id=act.search_id))
                elif act.command == "stop":
                    q.extend(sess.on_usi_line("bestmove 6i6h", now_ms=now_ms + 2))
            elif isinstance(act, SendPostAction):
                all_posts.append(act)
                q.extend(sess.on_post_result(act.request_id, PostStatus.OK, now_ms=now_ms + 5))
            elif isinstance(act, FinishSessionAction):
                finishes.append(act)

    for idx, rec in enumerate(records):
        at_ms = int(rec["at_ms"])  # type: ignore[arg-type]
        if rec["kind"] == "disconnect":
            if connected_cid is not None:
                process_actions(sess.on_stream_disconnected(connected_cid, now_ms=at_ms), idx, at_ms)
                connected_cid = None
            continue
        cid = int(rec["connection_id"])  # type: ignore[arg-type]
        if connected_cid != cid:
            connected_cid = cid
            process_actions(sess.on_stream_connected(cid, now_ms=at_ms), idx, at_ms)
        if rec["kind"] == "heartbeat":
            continue
        ev = parse_game_stream_event(rec["payload"], "minase-bot")  # type: ignore[arg-type]
        if ev is None:
            continue
        if isinstance(ev, GameFullEvent):
            latest_moves_len = len(ev.state.moves)
        elif isinstance(ev, GameStateEvent):
            latest_moves_len = len(ev.moves)
        process_actions(sess.on_stream_event(cid, ev, received_ms=at_ms, now_ms=at_ms), idx, at_ms)

    return all_usi, all_posts, finishes


class TestReplayRealFixtures(unittest.TestCase):
    def test_atUyB0E8_fischer_and_byoyomi_full_game_with_ponder_hits_and_misses(self) -> None:
        records = load_fixture("atUyB0E8.ndjson")
        usi_log, posts, finishes = drive_realtime_fixture(records)
        go_cmds = [c for c in usi_log if c.startswith("go") and not c.startswith("go ponder")]
        self.assertGreater(len(go_cmds), 30)
        # First bot move at ply 1 uses movetime 1000:
        self.assertEqual(go_cmds[0], "go movetime 1000")
        # Both ponderhit and ponder-miss stop occurred cleanly:
        self.assertIn("ponderhit", usi_log)
        self.assertIn("stop", usi_log)
        # Increments 45000 are preserved on every post-opening go:
        for cmd in go_cmds[1:]:
            self.assertIn("binc 45000 winc 45000", cmd)
        # No duplicate move POST at the same ply:
        move_plies = [p.ply for p in posts if p.kind is PostKind.MOVE]
        self.assertEqual(len(move_plies), len(set(move_plies)))
        self.assertEqual(len(finishes), 1)
        self.assertEqual(finishes[0].outcome, WorkerOutcome.GAME_FINISHED)

    def test_50YypZq3_regression_never_crushes_low_main_time_to_1ms_byoyomi(self) -> None:
        records = load_fixture("50YypZq3.ndjson")
        usi_log, posts, finishes = drive_realtime_fixture(records, predict_ponder_every=999)
        go_cmds = [c for c in usi_log if c.startswith("go btime")]
        self.assertGreater(len(go_cmds), 60)
        # In 50YypZq3 (byo=40,000 ms), total time (wtime + byoyomi) on bot turns MUST NEVER collapse below 35,000 ms!
        for cmd in go_cmds:
            tokens = cmd.split()
            wtime = int(tokens[tokens.index("wtime") + 1])
            byoyomi = int(tokens[tokens.index("byoyomi") + 1])
            self.assertGreaterEqual(
                wtime + byoyomi,
                35_000,
                f"50YypZq3 regression: clock collapsed in {cmd}",
            )
        move_plies = [p.ply for p in posts if p.kind is PostKind.MOVE]
        self.assertEqual(len(move_plies), len(set(move_plies)))
        self.assertEqual(finishes[-1].outcome, WorkerOutcome.GAME_FINISHED)

    def test_cvhZnb5v_mid_byoyomi_reconnect_uses_snapshot_remaining_byoyomi(self) -> None:
        records = load_fixture("cvhZnb5v.ndjson")
        usi_log, _posts, finishes = drive_realtime_fixture(records, predict_ponder_every=3)
        # Right after the reconnect in cvhZnb5v (wtime=64500, byo=180000), bot must search with wtime 0 byoyomi 64500!
        self.assertTrue(
            any("wtime 0" in c and "byoyomi 64500" in c for c in usi_log),
            f"expected mid-byoyomi reconnect go in {usi_log[-10:]}",
        )
        self.assertEqual(finishes[-1].outcome, WorkerOutcome.GAME_FINISHED)

    def test_correspondence_fixtures_0Ohthg7U_and_Y1Eow088_checkin_cycles(self) -> None:
        for fname in ("0Ohthg7U.ndjson", "Y1Eow088.ndjson"):
            with self.subTest(fixture=fname):
                records = load_fixture(fname)
                # Group into per-connection check-in worker runs, matching real correspondence check-in lifecycle!
                segments: list[list[dict[str, object]]] = []
                cur: list[dict[str, object]] = []
                for r in records:
                    if r["kind"] == "disconnect":
                        if cur:
                            segments.append(cur)
                            cur = []
                    else:
                        cur.append(r)
                if cur:
                    segments.append(cur)

                yield_count = 0
                unstarted_yield_count = 0
                move_count = 0
                for seg_idx, seg in enumerate(segments):
                    mode = WorkerLaunchMode.INITIAL if seg_idx == 0 else WorkerLaunchMode.CHECKIN
                    sess = GameSession(CFG, ACCOUNT, fname.split(".")[0], mode)
                    started_engine = False
                    seg_finishes: list[FinishSessionAction] = []
                    cid = int(seg[0]["connection_id"])  # type: ignore[arg-type]
                    t0 = int(seg[0]["at_ms"])  # type: ignore[arg-type]
                    sess.on_stream_connected(cid, now_ms=t0)
                    for rec_i, rec in enumerate(seg):
                        if rec["kind"] != "event":
                            continue
                        ev = parse_game_stream_event(rec["payload"], "minase-bot")  # type: ignore[arg-type]
                        if ev is None:
                            continue
                        at_ms = int(rec["at_ms"])  # type: ignore[arg-type]
                        actions = list(sess.on_stream_event(cid, ev, received_ms=at_ms, now_ms=at_ms))
                        while actions:
                            act = actions.pop(0)
                            if isinstance(act, StartEngineAction):
                                started_engine = True
                            elif isinstance(act, SendUsiAction):
                                self.assertFalse(act.command.startswith("go ponder"))
                                if act.command == "usi":
                                    actions.extend(sess.on_usi_line("usiok", now_ms=at_ms + 1))
                                elif act.command == "isready":
                                    actions.extend(
                                        sess.on_usi_line(
                                            "info string network_sha256 " + "a" * 64,
                                            now_ms=at_ms + 2,
                                        )
                                    )
                                    actions.extend(sess.on_usi_line("readyok", now_ms=at_ms + 3))
                                elif act.command.startswith("go movetime"):
                                    ply_now = len(ev.state.moves if isinstance(ev, GameFullEvent) else ev.moves)  # type: ignore[union-attr]
                                    mv, _, _ = find_next_moves_in_fixture(seg, rec_i, ply_now)
                                    if mv is None:
                                        # Segment disconnected/ended while search was still running in this check-in window.
                                        continue
                                    actions.extend(
                                        sess.on_usi_line(f"bestmove {mv}", now_ms=at_ms + 10, search_id=act.search_id)
                                    )
                            elif isinstance(act, SendPostAction):
                                if act.kind is PostKind.MOVE:
                                    move_count += 1
                                actions.extend(sess.on_post_result(act.request_id, PostStatus.OK, now_ms=at_ms + 15))
                            elif isinstance(act, FinishSessionAction):
                                seg_finishes.append(act)
                                if act.outcome is WorkerOutcome.CORRESPONDENCE_YIELD:
                                    yield_count += 1
                                    if not started_engine:
                                        unstarted_yield_count += 1
                    if mode is WorkerLaunchMode.CHECKIN and seg_finishes:
                        if seg_finishes[0].outcome is WorkerOutcome.CORRESPONDENCE_YIELD:
                            self.assertFalse(started_engine)
                self.assertGreaterEqual(yield_count, 1)
                self.assertGreaterEqual(unstarted_yield_count, 1)
                self.assertGreaterEqual(move_count, 1)


if __name__ == "__main__":
    unittest.main()
