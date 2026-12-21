"""Unit tests for clock phase tracking, USI go conversion, ponder clocks, and ponderhit erosion (CLK-01..CLK-10)."""

from __future__ import annotations

import dataclasses
import unittest

from lishogi_bot.clock import (
    ByoyomiPhase,
    build_go_command,
    build_ponder_go_command,
    can_use_ponderhit,
    init_clock_state,
    update_clock_state,
)
from lishogi_bot.config import parse_config_toml
from lishogi_bot.types import (
    Color,
    GameClockConfig,
    GameFullEvent,
    GameStateEvent,
    parse_initial_position,
)
from tests.unit.test_config import VALID_TOML

CFG = parse_config_toml(VALID_TOML)


def make_game(
    *,
    bot_color: Color = Color.GOTE,
    clock: GameClockConfig | None = GameClockConfig(1_020_000, 0, 40_000, 1),
    speed: str = "rapid",
    initial_sfen: str = "startpos",
    moves: tuple[str, ...] = (),
    btime: int | None = 1_020_000,
    wtime: int | None = 1_020_000,
    binc: int = 0,
    winc: int = 0,
    byo: int = 40_000,
) -> tuple[GameFullEvent, GameStateEvent]:
    st = GameStateEvent(
        moves=moves,
        btime_ms=btime,
        wtime_ms=wtime,
        binc_ms=binc,
        winc_ms=winc,
        byo_ms=byo,
        status="started",
    )
    gf = GameFullEvent(
        game_id="g1",
        variant_key="chushogi",
        speed=speed,
        rated=False,
        clock=clock,
        initial_position=parse_initial_position(initial_sfen),
        bot_color=bot_color,
        sente_id="minase-bot" if bot_color is Color.SENTE else "opp",
        gote_id="minase-bot" if bot_color is Color.GOTE else "opp",
        state=st,
    )
    return gf, st


class TestClockConversion(unittest.TestCase):
    def test_correspondence_movetime_and_no_ponder(self) -> None:
        gf, st = make_game(
            bot_color=Color.SENTE,
            clock=None,
            speed="correspondence",
            moves=("7j7h", "6c6e"),
            btime=86_400_000,
            wtime=86_400_000,
            byo=0,
        )
        cs = init_clock_state(gf, received_ms=1_000)
        spec = build_go_command(cs, gf, st, elapsed_ms=50, config=CFG, now_ms=1_050)
        self.assertEqual(spec.to_usi_command(), "go movetime 600000")
        self.assertEqual(spec.search_watchdog_ms(), 615_000)
        self.assertIsNone(build_ponder_go_command(cs, gf, st, elapsed_ms=10, config=CFG))

        # When remaining correspondence time is smaller than move_time_seconds (600,000 ms):
        _, low_st = make_game(
            bot_color=Color.SENTE,
            clock=None,
            speed="correspondence",
            moves=("7j7h", "6c6e"),
            btime=10_000,
            wtime=86_400_000,
            byo=0,
        )
        spec_low = build_go_command(cs, gf, low_st, elapsed_ms=100, config=CFG, now_ms=1_100)
        # 10,000 - 1,900 - 100 == 8,000
        self.assertEqual(spec_low.to_usi_command(), "go movetime 8000")

        # When btime is omitted (None), falls back to configured move_time_seconds (600,000 ms):
        _, none_st = make_game(
            bot_color=Color.SENTE,
            clock=None,
            speed="correspondence",
            moves=("7j7h", "6c6e"),
            btime=None,
            wtime=None,
            byo=0,
        )
        self.assertEqual(
            build_go_command(cs, gf, none_st, elapsed_ms=100, config=CFG, now_ms=1_100).to_usi_command(),
            "go movetime 600000",
        )

    def test_opening_two_plies_movetime_and_no_reconnect_extension_and_ply2_cutoff(self) -> None:
        # Ply 0 (Sente)
        gf0, st0 = make_game(bot_color=Color.SENTE, moves=())
        cs0 = init_clock_state(gf0, received_ms=10_000)
        self.assertEqual(
            build_go_command(cs0, gf0, st0, elapsed_ms=50, config=CFG, now_ms=10_050).to_usi_command(),
            "go movetime 1000",
        )
        # Reconnecting on the SAME ply 0 at t=37,500 ms MUST preserve first_seen=10,000 ms!
        # Remaining until 10,000 + 30,000 = 40,000 is 2,500 ms; minus move_overhead 1,900 = 600 ms!
        cs0_reconn = update_clock_state(cs0, gf0, st0, received_ms=37_500, is_reconnect_snapshot=True)
        self.assertEqual(
            build_go_command(cs0_reconn, gf0, st0, elapsed_ms=0, config=CFG, now_ms=37_500).to_usi_command(),
            "go movetime 600",
        )
        # Past deadline clamps to 1 ms:
        self.assertEqual(
            build_go_command(cs0_reconn, gf0, st0, elapsed_ms=0, config=CFG, now_ms=39_000).to_usi_command(),
            "go movetime 1",
        )

        # Ply 1 (Gote) still uses opening movetime, anchored when ply 1 is first seen:
        gf1, st1 = make_game(bot_color=Color.GOTE, moves=("8i8h",))
        cs1 = init_clock_state(gf1, received_ms=15_000)
        self.assertEqual(
            build_go_command(cs1, gf1, st1, elapsed_ms=20, config=CFG, now_ms=15_020).to_usi_command(),
            "go movetime 1000",
        )

        # Ply 2 MUST NOT use opening movetime (switches to regular clock go)!
        gf2, st2 = make_game(bot_color=Color.SENTE, moves=("8i8h", "5d5e"))
        cs2 = init_clock_state(gf2, received_ms=20_000)
        self.assertEqual(
            build_go_command(cs2, gf2, st2, elapsed_ms=20, config=CFG, now_ms=20_020).to_usi_command(),
            "go btime 1019980 wtime 1020000 byoyomi 40000",
        )

    def test_fischer_increment_and_sudden_death_color_placement(self) -> None:
        # Bot is SENTE: btime gets own (R - E - M), wtime gets opp, increment NOT subtracted even if R < inc!
        gf_s, st_s = make_game(
            bot_color=Color.SENTE,
            clock=GameClockConfig(300_000, 45_000, 0, 0),
            moves=("8i8h", "5d5e"),
            btime=20_000,
            wtime=150_000,
            binc=45_000,
            winc=30_000,
            byo=0,
        )
        cs_s = init_clock_state(gf_s, received_ms=1_000)
        spec_s = build_go_command(cs_s, gf_s, st_s, elapsed_ms=100, config=CFG, now_ms=1_100)
        # 20,000 - 100 - 1,900 == 18,000
        self.assertEqual(
            spec_s.to_usi_command(),
            "go btime 18000 wtime 150000 binc 45000 winc 30000",
        )
        self.assertEqual(spec_s.search_watchdog_ms(), 33_000)

        # Bot is GOTE with sudden death (inc=0): wtime gets own, btime gets opp!
        gf_g, st_g = make_game(
            bot_color=Color.GOTE,
            clock=GameClockConfig(300_000, 0, 0, 0),
            moves=("8i8h", "5d5e", "9j7h"),
            btime=250_000,
            wtime=10_000,
            binc=0,
            winc=0,
            byo=0,
        )
        cs_g = init_clock_state(gf_g, received_ms=1_000)
        spec_g = build_go_command(cs_g, gf_g, st_g, elapsed_ms=50, config=CFG, now_ms=1_050)
        # 10,000 - 50 - 1,900 == 8,050
        self.assertEqual(spec_g.to_usi_command(), "go btime 250000 wtime 8050")

        # R < E + M clamps own time to 0:
        _, st_low = make_game(
            bot_color=Color.GOTE,
            clock=GameClockConfig(300_000, 5_000, 0, 0),
            moves=("8i8h", "5d5e", "9j7h"),
            btime=250_000,
            wtime=1_500,
            binc=5_000,
            winc=5_000,
            byo=0,
        )
        self.assertEqual(
            build_go_command(cs_g, gf_g, st_low, elapsed_ms=600, config=CFG, now_ms=1_600).to_usi_command(),
            "go btime 250000 wtime 0 binc 5000 winc 5000",
        )

    def test_byoyomi_regression_50YypZq3_and_cvhZnb5v_and_no_revert_to_main_time(self) -> None:
        # 1. Regression for 50YypZq3: bot is GOTE, initial=1,020,000, byo=40,000.
        # After our move at ply 2 (moves len 2, opponent SENTE to move), our stopped clock is 2,500 ms (< 3,000 margin and < 40,000 byo, != 40,000).
        gf, _ = make_game(
            bot_color=Color.GOTE,
            clock=GameClockConfig(1_020_000, 0, 40_000, 1),
            moves=(),
            btime=1_020_000,
            wtime=1_020_000,
            byo=40_000,
        )
        cs = init_clock_state(gf, received_ms=0)
        self.assertEqual(cs.byoyomi_phase, ByoyomiPhase.MAIN_TIME)

        # Ply 2 (opponent turn, our stopped clock = 2,500 ms): confirms MainTime at p_stop=2!
        st_ply2 = GameStateEvent(
            moves=("m1", "m2"),
            btime_ms=900_000,
            wtime_ms=2_500,
            binc_ms=0,
            winc_ms=0,
            byo_ms=40_000,
            status="started",
        )
        cs = update_clock_state(cs, gf, st_ply2, received_ms=10_000)
        self.assertEqual(cs.byoyomi_phase, ByoyomiPhase.MAIN_TIME)
        self.assertEqual(cs.confirmed_main_stop_ply, 2)

        # Ply 3 (our turn, wtime=2,500 <= B=40,000): because p_stop == 2 == 3 - 1, MUST stay MainTime!
        st_ply3 = GameStateEvent(
            moves=("m1", "m2", "m3"),
            btime_ms=880_000,
            wtime_ms=2_500,
            binc_ms=0,
            winc_ms=0,
            byo_ms=40_000,
            status="started",
        )
        cs = update_clock_state(cs, gf, st_ply3, received_ms=20_000)
        self.assertEqual(cs.byoyomi_phase, ByoyomiPhase.MAIN_TIME)
        spec_ply3 = build_go_command(cs, gf, st_ply3, elapsed_ms=20, config=CFG, now_ms=20_020)
        # wtime = 2,480, byoyomi = 40,000 (total 42,480 ms, NOT crushed to wtime=0 byoyomi=2480!)
        self.assertEqual(spec_ply3.to_usi_command(), "go btime 880000 wtime 2480 byoyomi 40000")

        # Also check E > R while in MainTime (e.g. E=2,800 > R=2,500): T_own=0, B_eff=39,700 (T_own + B_eff = R + B - E = 39,700).
        spec_lag = build_go_command(cs, gf, st_ply3, elapsed_ms=2_800, config=CFG, now_ms=22_800)
        self.assertEqual(spec_lag.to_usi_command(), "go btime 880000 wtime 0 byoyomi 39700")

        # Now on ply 4 (after our move spent > 2,500 ms and entered byoyomi), server reloads our stopped clock to byo=40,000!
        st_ply4 = GameStateEvent(
            moves=("m1", "m2", "m3", "m4"),
            btime_ms=880_000,
            wtime_ms=40_000,
            binc_ms=0,
            winc_ms=0,
            byo_ms=40_000,
            status="started",
        )
        cs = update_clock_state(cs, gf, st_ply4, received_ms=55_000)
        self.assertEqual(cs.byoyomi_phase, ByoyomiPhase.BYOYOMI_OR_UNCERTAIN)
        self.assertIsNone(cs.confirmed_main_stop_ply)

        # Ply 5 (our turn): server notification generation delay delivers wtime = B - 10 ms = 39,990 ms!
        # MUST NOT revert to MainTime!
        st_ply5 = GameStateEvent(
            moves=("m1", "m2", "m3", "m4", "m5"),
            btime_ms=850_000,
            wtime_ms=39_990,
            binc_ms=0,
            winc_ms=0,
            byo_ms=40_000,
            status="started",
        )
        cs = update_clock_state(cs, gf, st_ply5, received_ms=85_000)
        self.assertEqual(cs.byoyomi_phase, ByoyomiPhase.BYOYOMI_OR_UNCERTAIN)
        spec_ply5 = build_go_command(cs, gf, st_ply5, elapsed_ms=15, config=CFG, now_ms=85_015)
        self.assertEqual(spec_ply5.to_usi_command(), "go btime 850000 wtime 0 byoyomi 39975")

        # 2. Regression for cvhZnb5v: reconnect gameFull on our turn (ply=125, GOTE) mid-byoyomi with wtime=64,500 < B=180,000!
        moves_125 = tuple(f"m{i}" for i in range(125))
        gf_cvh, st_cvh = make_game(
            bot_color=Color.GOTE,
            clock=GameClockConfig(10_800_000, 0, 180_000, 1),
            moves=moves_125,
            btime=6_358_720,
            wtime=64_500,
            byo=180_000,
        )
        cs_cvh = init_clock_state(gf_cvh, received_ms=100_000)
        self.assertEqual(cs_cvh.byoyomi_phase, ByoyomiPhase.BYOYOMI_OR_UNCERTAIN)
        spec_cvh = build_go_command(cs_cvh, gf_cvh, st_cvh, elapsed_ms=50, config=CFG, now_ms=100_050)
        self.assertEqual(spec_cvh.to_usi_command(), "go btime 6358720 wtime 0 byoyomi 64450")

        # Initial base=0 game starts in BYOYOMI_OR_UNCERTAIN immediately:
        gf_zero, _ = make_game(
            bot_color=Color.SENTE,
            clock=GameClockConfig(0, 0, 30_000, 1),
            moves=(),
            btime=0,
            wtime=0,
            byo=30_000,
        )
        self.assertEqual(
            init_clock_state(gf_zero, received_ms=0).byoyomi_phase,
            ByoyomiPhase.BYOYOMI_OR_UNCERTAIN,
        )

    def test_ponder_go_and_ponderhit_erosion_guard(self) -> None:
        # 1. Byoyomi MainTime ponder (Bot is GOTE, ply=4 opponent turn, stopped wtime=500,000, binc=winc=45,000):
        gf, st_opp = make_game(
            bot_color=Color.GOTE,
            clock=GameClockConfig(1_800_000, 45_000, 30_000, 2),
            moves=("m1", "m2", "m3", "m4"),
            btime=1_839_060,
            wtime=500_000,
            binc=45_000,
            winc=45_000,
            byo=30_000,
        )
        cs = init_clock_state(gf, received_ms=1_000)
        ponder_spec = build_ponder_go_command(cs, gf, st_opp, elapsed_ms=20, config=CFG)
        assert ponder_spec is not None
        self.assertEqual(
            ponder_spec.to_usi_command(),
            "go ponder btime 1839040 wtime 500000 binc 45000 winc 45000 byoyomi 30000",
        )

        # On ponderhit at ply=5: erosion 250 ms -> allowed; erosion 251 ms -> rejected!
        st_hit_ok = dataclasses.replace(st_opp, moves=("m1", "m2", "m3", "m4", "m5"), wtime_ms=499_800)
        cs_hit_ok = update_clock_state(cs, gf, st_hit_ok, received_ms=5_000)
        self.assertTrue(
            can_use_ponderhit(ponder_spec, cs_hit_ok, gf, st_hit_ok, elapsed_ms=50, config=CFG)
        )
        self.assertFalse(
            can_use_ponderhit(ponder_spec, cs_hit_ok, gf, st_hit_ok, elapsed_ms=51, config=CFG)
        )

        # 2. ByoyomiOrUncertain ponder (stopped wtime == byo == 30,000):
        st_byo_opp = dataclasses.replace(st_opp, wtime_ms=30_000, binc_ms=0, winc_ms=0)
        cs_byo = init_clock_state(dataclasses.replace(gf, state=st_byo_opp), received_ms=1_000)
        ponder_byo = build_ponder_go_command(cs_byo, gf, st_byo_opp, elapsed_ms=10, config=CFG)
        assert ponder_byo is not None
        self.assertEqual(ponder_byo.to_usi_command(), "go ponder btime 1839050 wtime 0 byoyomi 30000")

        # Stopped clock R <= 0 or ponder=False suppresses pondering:
        st_zero = dataclasses.replace(st_byo_opp, wtime_ms=0)
        self.assertIsNone(build_ponder_go_command(cs_byo, gf, st_zero, elapsed_ms=10, config=CFG))
        no_ponder_cfg = dataclasses.replace(
            CFG,
            realtime=dataclasses.replace(CFG.realtime, ponder=False),
        )
        self.assertIsNone(build_ponder_go_command(cs, gf, st_opp, elapsed_ms=10, config=no_ponder_cfg))

        # 3. No-byoyomi ponder subtracts move_overhead_ms from stopped R:
        gf_nobyo, st_nobyo = make_game(
            bot_color=Color.SENTE,
            clock=GameClockConfig(300_000, 10_000, 0, 0),
            moves=("m1",),
            btime=300_000,
            wtime=300_000,
            binc=10_000,
            winc=10_000,
            byo=0,
        )
        cs_nobyo = init_clock_state(gf_nobyo, received_ms=1_000)
        p_nobyo = build_ponder_go_command(cs_nobyo, gf_nobyo, st_nobyo, elapsed_ms=30, config=CFG)
        assert p_nobyo is not None
        # 300,000 - 1,900 == 298,100
        self.assertEqual(
            p_nobyo.to_usi_command(),
            "go ponder btime 298100 wtime 299970 binc 10000 winc 10000",
        )


if __name__ == "__main__":
    unittest.main()
