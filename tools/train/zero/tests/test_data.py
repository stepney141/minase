"""生成器の固定データとMNSDの形式仕様を使い、読み込み境界とリプレイバッファを検証する。"""

from pathlib import Path
import struct
import tempfile
import unittest
from unittest.mock import patch

import minase_mnsd_reader
import numpy as np

from minase_zero.data import is_training_sample, read_file, read_replay_buffer
from minase_zero.encoding import policy_labels, policy_mask


FIXTURE = Path(__file__).resolve().parents[1] / "fixtures" / "zero-selfplay-small.mnsd"


def single_game(
    number: int, side: int, outcome: int, value: int | None, probabilities: tuple[int, ...],
    *, moves: tuple[int, ...] = (),
) -> bytes:
    """Write a small game with the given moves followed by a final position."""
    board = bytearray(144)
    # 先手の王将と飛車、後手の王将と歩兵を置き、合法手と両陣営の王駒を確保する。
    board[0], board[12], board[143], board[131] = 12, 8, 76, 65
    reason = 11 if outcome == 2 else 7
    header = struct.pack("<IBBBBHI", number, 0, outcome, reason, 0, 23, len(moves) + 1)
    flags = 8 if value is None else 0
    entry = struct.pack("<HBHI", 0 if value is None else value, flags, len(probabilities), 128)
    entry += b"".join(struct.pack("<HH", index, probability) for index, probability in enumerate(probabilities))
    prefix = header + board + bytes([side, 255, 0])
    return prefix + b"".join(struct.pack("<H", move) + entry for move in (*moves, 65_535))


def write_small(path: Path, games: list[bytes], rule_set: str, *, seed=20261038) -> None:
    """Write the fixture games and their total entry count in a version-4 file."""
    rule_bytes = {
        "lishogi": bytes((3, 1, 1, 3, 0x45)),
        "JCSA": bytes((1, 1, 1, 1, 0)),
        "lion-counter:protected+promotion:one-move-recovery+repetition:fourfold-draw+exhaustion:standard": bytes((1, 2, 1, 1, 0)),
    }[rule_set]
    entry_count = sum(struct.unpack_from("<I", game, 10)[0] for game in games)
    header = (
        b"MNSD" + struct.pack("<I", 4) + rule_bytes + bytes(27)
        + b"a" * 40 + bytes(range(32))
        + struct.pack("<B7xQQQQ", 1, 128, seed, len(games), entry_count)
    )
    path.write_bytes(header + b"".join(games))


class FixtureDataTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.raw = minase_mnsd_reader.read(str(FIXTURE))
        cls.dataset, cls.info = read_file(FIXTURE)

    def test_fixture_metadata_and_selection(self) -> None:
        # 生成器のsummary.json: 32局・先手19勝・後手13勝、価値と方策を持つ4401局面。
        data, info = self.dataset, self.info
        self.assertEqual(info.header.teacher_kind, 1)
        self.assertEqual(info.header.origin, 0)
        self.assertEqual(info.header.rule_set, "lion-counter:unconditional-non-lion+kirin-promotion-recapture+promotion:standard+lance-last-rank-rescue+repetition:fourfold-draw+exhaustion:immediate-bare-king+royal-capture-only")
        self.assertTrue(info.header.lishogi)
        self.assertEqual(info.header.teacher_search_budget, 32)
        self.assertEqual(info.header.seed, 20261038)
        self.assertEqual(info.header.game_count, 32)
        # records::Readerで数えた4401探索項目と、各局の最終項目32件。
        self.assertEqual(info.header.entry_count, 4433)
        self.assertEqual(len(info.game_numbers), 32)
        self.assertEqual(info.position_count, 4401)
        self.assertEqual(len(data), 4401)
        self.assertEqual(data.boards.shape, (4401, 144))
        self.assertEqual(info.path, FIXTURE.resolve())
        self.assertEqual(info.size, FIXTURE.stat().st_size)
        self.assertEqual(info.training_count + info.validation_count, 4401)
        self.assertEqual(info.validation_count, np.count_nonzero(data.validation))
        # records::Readerの各局の採用数をis_validationとis_training_sampleの対局番号で合算した。
        self.assertEqual((info.training_count, info.validation_count), (3808, 593))
        np.testing.assert_array_equal(np.unique(data.games[data.validation]), [1, 6, 16, 25, 29])
        np.testing.assert_array_equal(np.unique(data.games[data.training_sample]), [7, 14, 27, 32])
        self.assertEqual(np.count_nonzero(data.training_sample), 713)
        outcomes = np.frombuffer(self.raw["outcomes"], dtype=np.uint8)
        self.assertEqual(set(data.games), set(range(1, 33)))
        game_outcomes = []
        for game in np.unique(data.games):
            mask = data.games == game
            self.assertEqual(len(np.unique(data.validation[mask])), 1)
            result = np.unique(outcomes[mask])
            self.assertEqual(len(result), 1)
            game_outcomes.append(int(result[0]))
        self.assertEqual(game_outcomes.count(0), 19)
        self.assertEqual(game_outcomes.count(1), 13)
        expected = np.where(outcomes == data.sides, 1.0, 0.0)
        np.testing.assert_array_equal(data.results, expected)
        self.assertEqual(data.results.dtype, np.float32)
        self.assertTrue(np.all((data.values >= 0) & (data.values <= 65535)))

    def test_generator_fixture_sparse_policy(self) -> None:
        data = self.dataset
        self.assertEqual(data.policy_offsets.shape, (4402,))
        self.assertEqual(data.policy_offsets[0], 0)
        self.assertEqual(data.policy_offsets[-1], len(data.policy_labels))
        self.assertEqual(len(data.policy_labels), len(data.policy_probabilities))
        self.assertEqual(data.policy_labels.dtype, np.uint16)
        self.assertEqual(data.policy_probabilities.dtype, np.uint16)
        self.assertTrue(np.all(data.policy_labels < 35856))
        for start, end in zip(data.policy_offsets[:-1], data.policy_offsets[1:]):
            self.assertGreater(end, start)
            self.assertEqual(int(data.policy_probabilities[start:end].sum(dtype=np.uint64)), 65535)
            self.assertEqual(len(np.unique(data.policy_labels[start:end])), end - start)

    def test_legal_labels_include_candidates_and_keep_extension_order(self) -> None:
        data = self.dataset
        self.assertEqual(data.legal_offsets.shape, (4402,))
        self.assertEqual(data.legal_offsets.dtype, np.uint64)
        self.assertEqual(data.legal_labels.dtype, np.uint16)
        self.assertEqual(data.legal_offsets[0], 0)
        self.assertEqual(data.legal_offsets[-1], len(data.legal_labels))
        self.assertTrue(np.all(policy_mask()[data.legal_labels]))
        legal_counts = np.diff(data.legal_offsets)
        expected = policy_labels(
            *(np.frombuffer(self.raw[f"legal_{column}"], dtype=np.uint8)
              for column in ("from", "mid", "to", "promote")),
            np.repeat(data.sides, legal_counts.astype(np.intp)),
        )
        np.testing.assert_array_equal(data.legal_labels, expected)
        self.assertTrue(np.all(legal_counts >= np.diff(data.policy_offsets)))
        for index in range(len(data)):
            legal = data.legal_labels[data.legal_offsets[index]:data.legal_offsets[index + 1]]
            candidates = data.policy_labels[data.policy_offsets[index]:data.policy_offsets[index + 1]]
            self.assertEqual(len(np.unique(legal)), len(legal))
            self.assertTrue(np.all(np.isin(candidates, legal)))
        np.testing.assert_array_equal(data.training_sample, is_training_sample(self.info.header.seed, data.games))
        self.assertTrue(np.any(data.training_sample))
        self.assertFalse(np.any(data.training_sample & data.validation))


class DataTests(unittest.TestCase):
    def setUp(self) -> None:
        directory = tempfile.TemporaryDirectory(prefix="minase-zero-data-")
        self.addCleanup(directory.cleanup)
        self.directory = Path(directory.name)

    def test_extension_returns_python_scalars_and_little_endian_bytes(self) -> None:
        path = self.directory / "scalars.mnsd"
        write_small(path, [single_game(0x10203040, 0, 1, 0x1234, (65535,))], "lishogi")
        raw = minase_mnsd_reader.read(str(path))
        self.assertEqual(minase_mnsd_reader.FORMAT_VERSION, 4)
        for key in ("origin", "teacher_kind", "teacher_search_budget", "seed", "game_count", "entry_count"):
            self.assertIs(type(raw[key]), int)
        self.assertIs(type(raw["lishogi"]), bool)
        self.assertIs(type(raw["rule_set"]), str)
        self.assertEqual(raw["generation_commit"], "a" * 40)
        self.assertEqual(raw["network_checksum"], bytes(range(32)))
        self.assertEqual(raw["games"], b"\x40\x30\x20\x10")
        self.assertEqual(raw["game_numbers"], raw["games"])
        self.assertEqual(raw["plies"], b"\x17\0")
        self.assertEqual(raw["values"], b"\x34\x12\0\0")
        self.assertEqual(raw["visits"], b"\x80\0\0\0")
        self.assertEqual(raw["policy_offsets"], struct.pack("<QQ", 0, 1))
        self.assertEqual(raw["policy_probabilities"], b"\xff\xff")

    def test_same_normalized_path_is_rejected(self) -> None:
        original, alias = self.directory / "original.mnsd", self.directory / "alias.mnsd"
        write_small(original, [single_game(3, 0, 0, 123, (65535,))], "lishogi")
        alias.symlink_to(original)
        for paths in ([original, original], [original, alias]):
            with self.subTest(paths=paths):
                with self.assertRaisesRegex(ValueError, "duplicate normalized MNSD path"):
                    read_replay_buffer(paths, paths, 42,
                        samples="latest", sample_multiplier=1, rank=0, world_size=1, batch_size=1, micro_batch_size=1, replay_threads=1,
                    )

    def test_same_seed_disjoint_games_preserve_input_and_candidate_order(self) -> None:
        first, second = self.directory / "first.mnsd", self.directory / "second.mnsd"
        write_small(first, [single_game(9, 0, 0, 123, (12345, 53190))], "lishogi")
        write_small(second, [single_game(3, 1, 0, 456, (65535,))], "lishogi")
        data, infos, _, _ = read_replay_buffer([first, second], [first, second], 42,
            samples="latest", sample_multiplier=1, rank=0, world_size=1, batch_size=1, micro_batch_size=1, replay_threads=1,
        )
        self.assertEqual([info.path for info in infos], [first, second])
        np.testing.assert_array_equal(data.games, [9, 3])
        np.testing.assert_array_equal(data.plies, [23, 23])
        np.testing.assert_array_equal(data.values, [123, 456])
        np.testing.assert_array_equal(data.file_indices, [0, 1])
        np.testing.assert_array_equal(data.results, [1, 0])
        np.testing.assert_array_equal(data.policy_offsets, [0, 2, 3])
        np.testing.assert_array_equal(data.policy_probabilities, [12345, 53190, 65535])
        self.assertTrue(np.all(np.diff(data.legal_offsets) > np.diff(data.policy_offsets)))
        # 方策の仕様表: 先手の王将の右・右前、後手の歩兵の前。移動元は0、0、131。
        np.testing.assert_array_equal(data.policy_labels, [3168, 1584, 12])
        reversed_data, _, _, _ = read_replay_buffer([second, first], [second, first], 42,
            samples="latest", sample_multiplier=1, rank=0, world_size=1, batch_size=1, micro_batch_size=1, replay_threads=1,
        )
        np.testing.assert_array_equal(reversed_data.games, [3, 9])
        np.testing.assert_array_equal(reversed_data.policy_offsets, [0, 1, 3])
        np.testing.assert_array_equal(reversed_data.policy_labels, [12, 3168, 1584])
        first_data, _ = read_file(first)
        second_data, _ = read_file(second)
        np.testing.assert_array_equal(data.legal_offsets,
                                      [0, len(first_data.legal_labels),
                                       len(first_data.legal_labels) + len(second_data.legal_labels)])
        np.testing.assert_array_equal(data.legal_labels,
                                      np.concatenate([first_data.legal_labels, second_data.legal_labels]))
        np.testing.assert_array_equal(reversed_data.legal_labels,
                                      np.concatenate([second_data.legal_labels, first_data.legal_labels]))
        np.testing.assert_array_equal(reversed_data.legal_offsets,
                                      [0, len(second_data.legal_labels), len(data.legal_labels)])

    def test_same_game_number_with_different_seed_is_accepted(self) -> None:
        first, second = self.directory / "first.mnsd", self.directory / "second.mnsd"
        write_small(first, [single_game(1, 0, 2, 32768, (65535,))], "lishogi")
        changed = bytearray(first.read_bytes())
        struct.pack_into("<Q", changed, 128, 42)
        second.write_bytes(changed)
        data, infos, _, _ = read_replay_buffer([first, second], [first, second], 42,
            samples="latest", sample_multiplier=1, rank=0, world_size=1, batch_size=1, micro_batch_size=1, replay_threads=1,
        )
        self.assertEqual([info.header.seed for info in infos], [20261038, 42])
        np.testing.assert_array_equal(data.games, [1, 1])
        np.testing.assert_array_equal(data.results, [0.5, 0.5])

    def test_duplicate_games_are_rejected_with_or_without_training_positions(self) -> None:
        first, second = self.directory / "first.mnsd", self.directory / "second.mnsd"
        seed = 20261038
        unselected = single_game(1, 0, 2, None, ())
        training_game = single_game(3, 0, 0, 123, (65535,))
        other_game = single_game(9, 1, 0, 456, (65535,))
        for case, duplicate, records, game_numbers in (
            ("identical files with a training game", 3, ([training_game], [training_game]), ((3,), (3,))),
            ("only the unselected game overlaps", 1,
             ([unselected, training_game], [unselected, other_game]), ((1, 3), (1, 9))),
        ):
            with self.subTest(case=case):
                for path, games, numbers in zip((first, second), records, game_numbers, strict=True):
                    write_small(path, games, "lishogi", seed=seed)
                    data, info = read_file(path)
                    self.assertEqual(data.games.tolist(), [numbers[-1]], path.name)
                    self.assertEqual(info.training_count, 1, path.name)
                    self.assertEqual(info.game_numbers, numbers, path.name)
                with self.assertRaisesRegex(ValueError, rf"duplicate game \(seed={seed}, game={duplicate}\)"):
                    read_replay_buffer([first, second], [second], 42, samples="latest", sample_multiplier=1,
                                       rank=0, world_size=1, batch_size=1, micro_batch_size=1, replay_threads=1)

    def test_integer_sample_count_rejects_a_nonunit_multiplier(self) -> None:
        path = self.directory / "one-game.mnsd"
        write_small(path, [single_game(3, 0, 0, 123, (65535,))], "lishogi")
        with self.assertRaisesRegex(ValueError, "sample_multiplier must be 1 when samples is an integer"):
            read_replay_buffer([path], [path], 42, samples=1, sample_multiplier=2, rank=0,
                               world_size=1, batch_size=1, micro_batch_size=1, replay_threads=1)

    def test_empty_files_and_empty_replay_buffer(self) -> None:
        path = self.directory / "empty.mnsd"
        write_small(path, [], "lishogi")
        data, info = read_file(path)
        self.assertEqual(len(data), 0)
        self.assertEqual(data.boards.shape, (0, 144))
        np.testing.assert_array_equal(data.policy_offsets, [0])
        np.testing.assert_array_equal(data.legal_offsets, [0])
        self.assertEqual(len(data.legal_labels), 0)
        self.assertEqual(info.header.origin, None)
        self.assertEqual(info.training_count, 0)
        self.assertEqual(info.validation_count, 0)
        with self.assertRaises(ValueError):
            read_replay_buffer([path], [path], 42,
                samples="latest", sample_multiplier=1, rank=0, world_size=1, batch_size=1, micro_batch_size=1, replay_threads=1,
            )
        with self.assertRaises(ValueError):
            read_replay_buffer([], [], 42, samples="latest", sample_multiplier=1, rank=0, world_size=1, batch_size=1, micro_batch_size=1, replay_threads=1)

    def test_article_33_6_lishogi_rules_are_accepted_and_other_rules_rejected(self) -> None:
        path = self.directory / "rules.mnsd"
        game = single_game(1, 0, 2, 32768, (65535,))
        write_small(path, [game], "lishogi")
        data, info = read_file(path)
        self.assertEqual(len(data), 1)
        self.assertTrue(info.header.lishogi)
        self.assertEqual(info.header.rule_set, "lion-counter:unconditional-non-lion+kirin-promotion-recapture+promotion:standard+lance-last-rank-rescue+repetition:fourfold-draw+exhaustion:immediate-bare-king+royal-capture-only")
        for rules in ("JCSA", "lion-counter:protected+promotion:one-move-recovery+repetition:fourfold-draw+exhaustion:standard"):
            with self.subTest(rules=rules):
                write_small(path, [game], rules)
                with self.assertRaisesRegex(ValueError, "rules must equal lishogi"):
                    read_file(path)

    def test_non_mcts_non_selfplay_and_deferred_positions_are_rejected(self) -> None:
        path = self.directory / "rejected.mnsd"
        write_small(path, [single_game(1, 0, 2, 123, (65535,))], "lishogi")
        original = path.read_bytes()
        alpha = bytearray(original)
        alpha[112] = 0
        del alpha[152 + 161 + 7:152 + 161 + 11]
        path.write_bytes(alpha)
        self.assertEqual(minase_mnsd_reader.read(str(path))["teacher_kind"], 0)
        with self.assertRaises(ValueError):
            read_file(path)
        for origin in (1, 2):
            changed = bytearray(original)
            changed[152 + 4] = origin
            path.write_bytes(changed)
            self.assertEqual(minase_mnsd_reader.read(str(path))["origin"], origin)
            with self.assertRaises(ValueError):
                read_file(path)
        # recordsの駒コードのビット128は、盤の100番升の歩兵に付く保留印である。
        write_small(path, [single_game(1, 0, 2, 123, (65535,))], "lishogi")
        changed = bytearray(path.read_bytes())
        changed[152 + 14 + 100] = 129
        path.write_bytes(changed)
        self.assertEqual(minase_mnsd_reader.read(str(path))["boards"][100], 129)
        with self.assertRaises(ValueError):
            read_file(path)

    def test_value_without_policy_is_not_a_training_position(self) -> None:
        path = self.directory / "policy.mnsd"
        write_small(path, [single_game(1, 0, 2, 123, ())], "lishogi")
        info = minase_mnsd_reader.scan(str(path))
        self.assertEqual((info["training_count"], info["validation_count"]), (0, 0))
        data, metadata = read_file(path)
        self.assertEqual(len(data), 0)
        self.assertEqual(metadata.position_count, 0)
        self.assertEqual(metadata.game_numbers, (1,))

    def test_selected_positions_still_require_candidates(self) -> None:
        path = self.directory / "policy.mnsd"
        write_small(path, [single_game(1, 0, 2, 123, (65535,))], "lishogi")
        raw = minase_mnsd_reader.read(str(path))
        # 拡張モジュールから不完全な局面が返った場合も、Python側の検査で拒否する。
        raw["policy_offsets"] = struct.pack("<QQ", 0, 0)
        raw["policy_probabilities"] = b""
        with patch("minase_zero.data.minase_mnsd_reader.read", return_value=raw):
            with self.assertRaisesRegex(ValueError, "must have policy candidates"):
                read_file(path)

    def test_wrong_probability_sum_is_rejected(self) -> None:
        path = self.directory / "policy.mnsd"
        write_small(path, [single_game(1, 0, 2, 123, (65534,))], "lishogi")
        with self.assertRaises(ValueError):
            read_file(path)

    def test_probability_sums_are_checked_per_selected_position(self) -> None:
        path = self.directory / "policy.mnsd"
        write_small(path, [
            single_game(1, 0, 2, 123, (65535,)),
            single_game(3, 0, 2, 456, (32768, 32767)),
        ], "lishogi")
        raw = minase_mnsd_reader.read(str(path))
        # The first position is short by one and the second has one extra.
        # The aggregate is valid, but neither position's teacher is valid.
        raw["policy_probabilities"] = struct.pack("<HHH", 65534, 32769, 32767)
        with patch("minase_zero.data.minase_mnsd_reader.read", return_value=raw):
            with self.assertRaisesRegex(ValueError, "policy probabilities must sum to 65535 per position"):
                read_file(path)

    def test_mate_in_three_results_use_the_winners_color(self) -> None:
        path = self.directory / "mate.mnsd"
        games = []
        for number, (side, winner) in enumerate(((0, 0), (0, 1), (1, 0), (1, 1)), 1):
            game = bytearray(single_game(number, side, winner, 32768, (65535,)))
            game[6] = 12
            games.append(bytes(game))
        write_small(path, games, "lishogi")
        data, info = read_file(path)
        self.assertEqual(info.position_count, 4)
        np.testing.assert_array_equal(data.results, [1.0, 0.0, 0.0, 1.0])

    def test_extension_distinguishes_io_and_format_errors(self) -> None:
        path = self.directory / "missing.mnsd"
        with self.assertRaises(OSError):
            minase_mnsd_reader.read(str(path))
        path.write_bytes(b"MNSD")
        with self.assertRaises(ValueError):
            minase_mnsd_reader.read(str(path))



if __name__ == "__main__":
    unittest.main()
