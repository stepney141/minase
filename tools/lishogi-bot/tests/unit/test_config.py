"""Unit tests for config.toml and LISHOGI_BOT_TOKEN parsing (CFG-01..CFG-17) and types.py parsing (TYP-01..TYP-06)."""

from __future__ import annotations

import tempfile
import unittest
from dataclasses import replace
from pathlib import Path

from lishogi_bot.config import (
    BotConfig,
    ConfigError,
    load_config,
    parse_bot_token,
    parse_config_toml,
)
from lishogi_bot.types import (
    AccountInfo,
    ChallengeCanceledEvent,
    ChallengeEvent,
    ChatLineEvent,
    ClockTimeControl,
    Color,
    CorrespondenceTimeControl,
    GameFinishEvent,
    GameFullEvent,
    GameStartEvent,
    GameStateEvent,
    PingEvent,
    ProtocolValueError,
    UnlimitedTimeControl,
    parse_account,
    parse_game_stream_event,
    parse_initial_position,
    parse_moves,
    parse_stream_event,
)

VALID_TOML = """\
url = "https://lishogi.org/"

[engine]
path = "/opt/minase/minase"
eval_file = "/opt/minase/eval.nnue"
rule_set = "lishogi"
threads = 6
usi_hash_mib = 2048
byoyomi_margin_ms = 3000
draw_value_black = -1
draw_value_white = -1

[realtime]
ponder = true
first_move_ms = 1000
move_overhead_ms = 1900
abort_time_seconds = 30

[correspondence]
move_time_seconds = 600
checkin_seconds = 600
disconnect_seconds = 150

[challenge]
concurrency = 4
accept_bot = true
only_bot = false
variants = ["chushogi"]
time_controls = ["blitz", "rapid", "classical", "correspondence"]
modes = ["casual", "rated"]
min_base_seconds = 180
max_base_seconds = 10800
min_increment_seconds = 0
max_increment_seconds = 60
min_byoyomi_seconds = 0
max_byoyomi_seconds = 180

[greeting]
hello = "Hi! I'm {me}, running minase."
goodbye = "Good game!"
"""


def replace_line(target: str, replacement: str) -> str:
    assert target in VALID_TOML, f"missing line: {target}"
    return VALID_TOML.replace(target, replacement, 1)


class TestConfigParsing(unittest.TestCase):
    def test_valid_production_config_parses_to_frozen_types(self) -> None:
        cfg = parse_config_toml(VALID_TOML)
        self.assertIsInstance(cfg, BotConfig)
        self.assertEqual(cfg.url, "https://lishogi.org/")
        self.assertEqual(cfg.engine.path, "/opt/minase/minase")
        self.assertEqual(cfg.engine.eval_file, "/opt/minase/eval.nnue")
        self.assertEqual(cfg.engine.rule_set, "lishogi")
        self.assertEqual(cfg.engine.threads, 6)
        self.assertEqual(cfg.engine.usi_hash_mib, 2048)
        self.assertEqual(cfg.engine.byoyomi_margin_ms, 3000)
        self.assertEqual(cfg.engine.draw_value_black, -1)
        self.assertEqual(cfg.engine.draw_value_white, -1)
        self.assertTrue(cfg.realtime.ponder)
        self.assertEqual(cfg.realtime.first_move_ms, 1000)
        self.assertEqual(cfg.realtime.move_overhead_ms, 1900)
        self.assertEqual(cfg.realtime.abort_time_seconds, 30)
        self.assertEqual(cfg.correspondence.move_time_seconds, 600)
        self.assertEqual(cfg.correspondence.checkin_seconds, 600)
        self.assertEqual(cfg.correspondence.disconnect_seconds, 150)
        self.assertEqual(cfg.challenge.concurrency, 4)
        self.assertEqual(cfg.challenge.variants, ("chushogi",))
        self.assertEqual(
            cfg.challenge.time_controls,
            ("blitz", "rapid", "classical", "correspondence"),
        )
        self.assertEqual(cfg.challenge.modes, ("casual", "rated"))
        with self.assertRaises(AttributeError):
            cfg.url = "https://example.invalid/"  # type: ignore[misc]

    def test_load_config_reads_utf8_toml_and_reports_unreadable_files(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "config.toml"
            with self.assertRaises(ConfigError):
                load_config(path)
            path.write_text(replace_line('goodbye = "Good game!"', 'goodbye = "対局ありがとう！"'), encoding="utf-8")
            cfg = load_config(path)
            self.assertEqual(cfg.engine.threads, 6)
            self.assertEqual(cfg.greeting.goodbye, "対局ありがとう！")
            path.write_bytes(VALID_TOML.encode("utf-8") + b"\n# \xff\n")
            with self.assertRaises(ConfigError):
                load_config(path)

    def test_rejects_unknown_keys_and_missing_keys(self) -> None:
        with self.assertRaises(ConfigError):
            parse_config_toml("extra = 1\n" + VALID_TOML)
        with self.assertRaises(ConfigError):
            parse_config_toml(VALID_TOML + "\n[extra_section]\na = 1\n")
        with self.assertRaises(ConfigError):
            parse_config_toml(replace_line("threads = 6", "threads = 6\nunknown_opt = 1"))
        for line in (
            'url = "https://lishogi.org/"',
            "threads = 6",
            "move_overhead_ms = 1900",
            "disconnect_seconds = 150",
            "concurrency = 4",
            'goodbye = "Good game!"',
        ):
            with self.subTest(missing=line):
                with self.assertRaises(ConfigError):
                    parse_config_toml(replace_line(line, ""))

    def test_rejects_bool_in_integer_fields_and_int_in_bool_fields(self) -> None:
        for line, bad in (
            ("threads = 6", "threads = true"),
            ("byoyomi_margin_ms = 3000", "byoyomi_margin_ms = false"),
            ("draw_value_black = -1", "draw_value_black = true"),
            ("move_overhead_ms = 1900", "move_overhead_ms = false"),
            ("concurrency = 4", "concurrency = true"),
            ("ponder = true", "ponder = 1"),
            ("accept_bot = true", "accept_bot = 1"),
            ("only_bot = false", "only_bot = 0"),
        ):
            with self.subTest(bad=bad):
                with self.assertRaises(ConfigError):
                    parse_config_toml(replace_line(line, bad))

    def test_enforces_usi_and_numeric_boundaries(self) -> None:
        for section, field, original, bounds in (
            ("engine", "threads", 6, (1, 256)),
            ("engine", "usi_hash_mib", 2048, (1, 65536)),
            ("engine", "byoyomi_margin_ms", 3000, (0, 60000)),
            ("engine", "draw_value_black", -1, (-28999, 28999)),
            ("engine", "draw_value_white", -1, (-28999, 28999)),
            ("realtime", "move_overhead_ms", 1900, (0,)),
            ("challenge", "min_base_seconds", 180, (1, 10800)),
            ("challenge", "max_increment_seconds", 60, (0,)),
            ("challenge", "max_byoyomi_seconds", 180, (0,)),
        ):
            for value in bounds:
                with self.subTest(field=field, value=value):
                    cfg = parse_config_toml(replace_line(f"{field} = {original}", f"{field} = {value}"))
                    self.assertEqual(getattr(getattr(cfg, section), field), value)

        invalid_cases = [
            ("threads = 6", "threads = 0"),
            ("threads = 6", "threads = 257"),
            ("usi_hash_mib = 2048", "usi_hash_mib = 0"),
            ("usi_hash_mib = 2048", "usi_hash_mib = 65537"),
            ("byoyomi_margin_ms = 3000", "byoyomi_margin_ms = -1"),
            ("byoyomi_margin_ms = 3000", "byoyomi_margin_ms = 60001"),
            ("draw_value_black = -1", "draw_value_black = -29000"),
            ("draw_value_black = -1", "draw_value_black = 29000"),
            ("draw_value_white = -1", "draw_value_white = -29000"),
            ("draw_value_white = -1", "draw_value_white = 29000"),
            ("first_move_ms = 1000", "first_move_ms = 0"),
            ("abort_time_seconds = 30", "abort_time_seconds = 0"),
            ("move_time_seconds = 600", "move_time_seconds = 0"),
            ("checkin_seconds = 600", "checkin_seconds = 0"),
            ("disconnect_seconds = 150", "disconnect_seconds = 0"),
            ("concurrency = 4", "concurrency = 0"),
            ("min_base_seconds = 180", "min_base_seconds = 0"),
            ("move_overhead_ms = 1900", "move_overhead_ms = -1"),
            ("min_increment_seconds = 0", "min_increment_seconds = -1"),
            ("min_byoyomi_seconds = 0", "min_byoyomi_seconds = -1"),
            ("min_base_seconds = 180", "min_base_seconds = 10801"),
            ("min_increment_seconds = 0", "min_increment_seconds = 61"),
            ("min_byoyomi_seconds = 0", "min_byoyomi_seconds = 181"),
        ]
        for line, replacement in invalid_cases:
            with self.subTest(invalid=replacement):
                with self.assertRaises(ConfigError):
                    parse_config_toml(replace_line(line, replacement))

    def test_validates_enums_strings_and_only_bot_contradiction(self) -> None:
        invalid_cases = [
            ('variants = ["chushogi"]', "variants = []"),
            ('variants = ["chushogi"]', 'variants = ["standard"]'),
            ('variants = ["chushogi"]', 'variants = ["chushogi", "chushogi"]'),
            (
                'time_controls = ["blitz", "rapid", "classical", "correspondence"]',
                "time_controls = []",
            ),
            (
                'time_controls = ["blitz", "rapid", "classical", "correspondence"]',
                'time_controls = ["unlimited"]',
            ),
            (
                'time_controls = ["blitz", "rapid", "classical", "correspondence"]',
                'time_controls = ["blitz", "blitz"]',
            ),
            ('modes = ["casual", "rated"]', "modes = []"),
            ('modes = ["casual", "rated"]', 'modes = ["friendly"]'),
            ('modes = ["casual", "rated"]', 'modes = ["rated", "rated"]'),
            ("accept_bot = true\nonly_bot = false", "accept_bot = false\nonly_bot = true"),
            ('url = "https://lishogi.org/"', 'url = ""'),
            ('url = "https://lishogi.org/"', 'url = "ftp://lishogi.org/"'),
            ('path = "/opt/minase/minase"', 'path = "   "'),
            ('eval_file = "/opt/minase/eval.nnue"', 'eval_file = ""'),
            ('rule_set = "lishogi"', 'rule_set = ""'),
        ]
        for line, replacement in invalid_cases:
            with self.subTest(invalid=replacement):
                with self.assertRaises(ConfigError):
                    parse_config_toml(replace_line(line, replacement))

    def test_parse_bot_token_enforces_presence_and_redacts_value(self) -> None:
        self.assertEqual(parse_bot_token({"LISHOGI_BOT_TOKEN": "lip_secret_123"}), "lip_secret_123")
        for bad_env in (
            {},
            {"LISHOGI_BOT_TOKEN": ""},
            {"LISHOGI_BOT_TOKEN": "   "},
            {"LISHOGI_BOT_TOKEN": " secret_with_space"},
            {"LISHOGI_BOT_TOKEN": "secret_with_newline\n"},
        ):
            with self.subTest(env=bad_env):
                with self.assertRaises(ConfigError) as ctx:
                    parse_bot_token(bad_env)
                self.assertNotIn("secret", str(ctx.exception))


class TestTypesParsing(unittest.TestCase):
    def test_startpos_turn_and_usi_position_formatting(self) -> None:
        pos = parse_initial_position("startpos")
        self.assertTrue(pos.is_startpos)
        self.assertEqual(pos.initial_turn, Color.SENTE)
        self.assertEqual(pos.turn_at_ply(0), Color.SENTE)
        self.assertEqual(pos.turn_at_ply(1), Color.GOTE)
        self.assertEqual(pos.turn_at_ply(2), Color.SENTE)
        self.assertEqual(pos.format_usi_position(()), "position startpos")
        self.assertEqual(
            pos.format_usi_position(("8i8h", "5d5e")),
            "position startpos moves 8i8h 5d5e",
        )
        with self.assertRaises(ProtocolValueError):
            pos.turn_at_ply(-1)

    def test_four_field_sfen_turn_for_black_and_white_starts(self) -> None:
        sfen_b = (
            "lfcsgekgscfl/a1b1txot1b1a/mvr6rvm/pppppppppppp/3i4i3/12/12/3I4I3/"
            "PPPPPPPPPPPP/MVRHDNQDHRVM/A1B1TOXT1B1A/LFCSGKEGSCFL b - 1"
        )
        sfen_w = (
            "lfcsgekgscfl/a1b1txot1b1a/mvr6rvm/pppppppppppp/3i4i3/12/12/3I4I3/"
            "PPPPPPPPPPPP/MVRHDNQDHRVM/A1B1TOXT1B1A/LFCSGKEGSCFL w 7f 14"
        )
        pos_b = parse_initial_position(sfen_b)
        self.assertFalse(pos_b.is_startpos)
        self.assertEqual(pos_b.turn_at_ply(0), Color.SENTE)
        self.assertEqual(pos_b.turn_at_ply(1), Color.GOTE)
        self.assertEqual(pos_b.format_usi_position(()), f"position sfen {sfen_b}")

        pos_w = parse_initial_position(sfen_w)
        self.assertEqual(pos_w.turn_at_ply(0), Color.GOTE)
        self.assertEqual(pos_w.turn_at_ply(1), Color.SENTE)
        self.assertEqual(
            pos_w.format_usi_position(("5d5e",)),
            f"position sfen {sfen_w} moves 5d5e",
        )

        for number in (1, 9999):
            with self.subTest(number=number):
                sfen = f"12/12/12/12/12/12/12/12/12/12/12/12 b - {number}"
                self.assertEqual(parse_initial_position(sfen).format_usi_position(), f"position sfen {sfen}")

        for invalid in (
            "",
            "only_two b",
            "12/12/12/12/12/12/12/12/12/12/12/12 x - 1",
            "12/12/12/12/12/12/12/12/12/12/12 b - 1",
            "12/12/12/12/12/12/12/12/12/12/12/12 b - 0",
            "12/12/12/12/12/12/12/12/12/12/12/12 b - 10000",
            "J11/12/12/12/12/12/12/12/12/12/12/12 b - 1",
            "ſ11/12/12/12/12/12/12/12/12/12/12/12 b - 1",
            "12/12/12/12/12/12/12/12/12/12/12/12 b - 1 extra",
        ):
            with self.subTest(invalid=invalid):
                with self.assertRaises(ProtocolValueError):
                    parse_initial_position(invalid)

    def test_article_17_1_sfen_rejects_promotion_for_royal_lion_and_queen(self) -> None:
        for piece in ("K", "N", "Q"):
            with self.subTest(piece=piece):
                with self.assertRaises(ProtocolValueError):
                    parse_initial_position(f"+{piece}11/12/12/12/12/12/12/12/12/12/12/12 b - 1")

    def test_parse_moves_accepts_usi_moves_and_rejects_malformed_tokens(self) -> None:
        self.assertEqual(parse_moves(""), ())
        self.assertEqual(
            parse_moves("8i8h 6f5e6f 3g1i+ 5d5e= 6d6e? 12l11k"),
            ("8i8h", "6f5e6f", "3g1i+", "5d5e=", "6d6e?", "12l11k"),
        )
        for invalid in (None, 123, "13a12a", "1m1l", "P*3d", "8i", "8i8h8i8h", "8i8h!", "8i8h 0a1a"):
            with self.subTest(invalid=invalid):
                with self.assertRaises(ProtocolValueError):
                    parse_moves(invalid)

    def test_game_full_uses_sente_and_gote_and_ignores_reversed_white_black(self) -> None:
        raw = {
            "type": "gameFull",
            "id": "cvhZnb5v",
            "variant": {"key": "chushogi", "name": "Chushogi"},
            "clock": {"initial": 10800000, "increment": 0, "byoyomi": 180000, "periods": 1},
            "speed": "classical",
            "rated": False,
            "sente": {"id": "dissidente", "name": "Dissidente"},
            "white": {"id": "dissidente", "name": "Dissidente"},
            "gote": {"id": "minase-bot", "name": "minase-bot"},
            "black": {"id": "minase-bot", "name": "minase-bot"},
            "initialSfen": "startpos",
            "state": {
                "type": "gameState",
                "moves": "8i8h",
                "btime": 10800000,
                "wtime": 10800000,
                "binc": 0,
                "winc": 0,
                "byo": 180000,
                "status": "started",
            },
        }
        parsed = parse_game_stream_event(raw, "minase-bot")
        self.assertIsInstance(parsed, GameFullEvent)
        assert isinstance(parsed, GameFullEvent)
        self.assertEqual(parsed.bot_color, Color.GOTE)
        self.assertEqual(parsed.sente_id, "dissidente")
        self.assertEqual(parsed.gote_id, "minase-bot")
        self.assertEqual(parsed.state.moves, ("8i8h",))

        # Even if white/black contain bogus IDs, sente/gote alone decide bot_color.
        raw_sente = {
            **raw,
            "sente": {"id": "minase-bot", "name": "minase-bot"},
            "gote": {"id": "opp", "name": "opp"},
            "white": {"id": "wrong", "name": "wrong"},
            "black": {"id": "minase-bot", "name": "minase-bot"},
        }
        parsed_sente = parse_game_stream_event(raw_sente, "minase-bot")
        assert isinstance(parsed_sente, GameFullEvent)
        self.assertEqual(parsed_sente.bot_color, Color.SENTE)

        with self.assertRaises(ProtocolValueError):
            parse_game_stream_event(raw, "unrelated-bot")

    def test_parses_correspondence_game_full_and_game_state_and_chat(self) -> None:
        corr_raw = {
            "type": "gameFull",
            "id": "0Ohthg7U",
            "variant": {"key": "chushogi", "name": "Chushogi"},
            "clock": None,
            "speed": "correspondence",
            "rated": False,
            "sente": {"id": "minase-bot", "name": "minase-bot"},
            "gote": {"id": "fxzfz", "name": "fxzfz"},
            "initialSfen": "startpos",
            "state": {
                "type": "gameState",
                "moves": "7j7h 6c6e",
                "btime": 171877000,
                "wtime": 172800000,
                "binc": 0,
                "winc": 0,
                "byo": 0,
                "status": "started",
            },
        }
        parsed = parse_game_stream_event(corr_raw, "minase-bot")
        self.assertIsInstance(parsed, GameFullEvent)
        assert isinstance(parsed, GameFullEvent)
        self.assertIsNone(parsed.clock)
        self.assertEqual(parsed.speed, "correspondence")
        self.assertEqual((parsed.game_id, parsed.variant_key, parsed.rated), ("0Ohthg7U", "chushogi", False))
        expected_state = GameStateEvent(("7j7h", "6c6e"), 171877000, 172800000, 0, 0, 0, "started")
        self.assertEqual(parsed.state, expected_state)
        self.assertEqual(parse_game_stream_event(corr_raw["state"], "minase-bot"), expected_state)
        resigned = dict(corr_raw["state"], binc=3000, winc=5000, byo=30000, status="resign", winner="sente")
        self.assertEqual(
            parse_game_stream_event(resigned, "minase-bot"),
            replace(expected_state, binc_ms=3000, winc_ms=5000, byo_ms=30000, status="resign", winner=Color.SENTE),
        )

        chat_ev = parse_game_stream_event(
            {"type": "chatLine", "room": "player", "username": "fxzfz", "text": "hi"},
            "minase-bot",
        )
        self.assertEqual(chat_ev, ChatLineEvent("player", "fxzfz", "hi"))

    def test_game_state_rejects_invalid_clock_values_and_winner(self) -> None:
        state = {
            "type": "gameState", "moves": "", "btime": 61_000, "wtime": 55_000,
            "binc": 0, "winc": 0, "byo": 0, "status": "resign", "winner": "sente",
        }
        for field, value in (("binc", True), ("wtime", -1), ("winner", "black")):
            with self.subTest(field=field, value=value):
                with self.assertRaises(ProtocolValueError):
                    parse_game_stream_event({**state, field: value}, "minase-bot")

    def test_challenge_rejects_unknown_time_control_type(self) -> None:
        with self.assertRaises(ProtocolValueError):
            parse_stream_event({
                "type": "challenge",
                "challenge": {
                    "id": "c1",
                    "challenger": {"id": "opp", "name": "Opponent", "rating": 1500},
                    "variant": {"key": "chushogi"},
                    "rated": False,
                    "timeControl": {"type": "unknown"},
                },
            })

    def test_parses_account_and_event_stream_messages(self) -> None:
        acc = parse_account({"id": "minase-bot", "username": "Minase Bot"})
        self.assertEqual(acc, AccountInfo("minase-bot", "Minase Bot"))

        clock_ch = parse_stream_event(
            {
                "type": "challenge",
                "challenge": {
                    "id": "eGEeNhw5",
                    "challenger": {"id": "do_moo", "name": "Do Moo", "title": None, "rating": 1327},
                    "destUser": {"id": "minase-bot", "name": "minase-bot"},
                    "variant": {"key": "chushogi"},
                    "rated": False,
                    "timeControl": {
                        "type": "clock",
                        "limit": 1800,
                        "increment": 3,
                        "byoyomi": 10,
                        "periods": 1,
                    },
                },
            }
        )
        self.assertEqual(clock_ch, ChallengeEvent(
            "eGEeNhw5", "do_moo", "Do Moo", 1327, None, "minase-bot",
            "chushogi", False, ClockTimeControl(1800, 3, 10, 1),
        ))

        corr_ch = parse_stream_event(
            {
                "type": "challenge",
                "challenge": {
                    "id": "xSHYPfhl",
                    "challenger": {"id": "a14481", "name": "A14481", "title": "LM", "rating": 2610},
                    "destUser": {"id": "minase-bot", "name": "minase-bot"},
                    "variant": {"key": "chushogi"},
                    "rated": True,
                    "timeControl": {"type": "correspondence", "daysPerTurn": 5},
                },
            }
        )
        self.assertEqual(corr_ch, ChallengeEvent(
            "xSHYPfhl", "a14481", "A14481", 2610, "LM", "minase-bot",
            "chushogi", True, CorrespondenceTimeControl(5),
        ))

        unlim_ch = parse_stream_event(
            {
                "type": "challenge",
                "challenge": {
                    "id": "aG0zGV4U",
                    "challenger": {"id": "u1", "name": "User 1", "title": None, "rating": 1500},
                    "destUser": {"id": "minase-bot", "name": "minase-bot"},
                    "variant": {"key": "annanshogi"},
                    "rated": False,
                    "timeControl": {"type": "unlimited"},
                },
            }
        )
        self.assertEqual(unlim_ch, ChallengeEvent(
            "aG0zGV4U", "u1", "User 1", 1500, None, "minase-bot",
            "annanshogi", False, UnlimitedTimeControl(),
        ))

        self.assertEqual(
            parse_stream_event({"type": "challengeCanceled", "challenge": {"id": "c1"}}),
            ChallengeCanceledEvent("c1"),
        )
        self.assertEqual(
            parse_stream_event({"type": "challengeDeclined", "challenge": {"id": "c2"}}),
            ChallengeCanceledEvent("c2"),
        )
        gs = parse_stream_event(
            {
                "type": "gameStart",
                "game": {
                    "id": "kxYoMqEy",
                    "gameId": "kxYoMqEy",
                    "hasMoved": True,
                    "isMyTurn": False,
                    "secondsLeft": 432000,
                },
            }
        )
        assert isinstance(gs, GameStartEvent)
        self.assertEqual(gs.game_id, "kxYoMqEy")
        self.assertTrue(gs.has_moved)
        self.assertFalse(gs.is_my_turn)
        self.assertEqual(gs.seconds_left, 432000)

        gf = parse_stream_event({"type": "gameFinish", "game": {"id": "hIsF3vl1"}})
        self.assertEqual(gf, GameFinishEvent("hIsF3vl1"))
        self.assertIsInstance(parse_stream_event({"type": "ping"}), PingEvent)


if __name__ == "__main__":
    unittest.main()
