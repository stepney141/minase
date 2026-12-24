"""リプレイバッファの仕様から、抽出数、分割、保持件数、更新順と再開時の照合を検証する。"""

from dataclasses import fields
import hashlib
import json
from pathlib import Path
import shutil
import signal
import unittest
from unittest.mock import patch

import minase_mnsd_reader
import numpy as np
import torch

from minase_zero.data import Dataset, is_training_sample, read_replay_buffer, sample_training_indices

from minase_zero.__main__ import main
from minase_zero.train import initialize
from tests.cli import COMMIT, assert_cli_error, interrupt_after_checkpoint, invoke_main, require_success, run_cli, train_arguments
from tests.test_data import single_game, write_small
from tests.training import SHORT_ORDER, order_digest, resume_arguments, save_initial, short_arguments, short_replay, single_thread, workspace


# shuffle.rsの既知値。seed=11と22の0..79について、検証に入る対局番号である。
VALIDATION_GAMES = {11: {4, 15, 22, 41, 48, 59, 70}, 22: {6, 8, 35, 44, 58, 63, 74}}


def reference_sample(total: int, count: int, seed: int) -> list[int]:
    """docstringの交換式を、全長Tの通常の配列で独立に評価する。"""
    rng = np.random.Generator(np.random.PCG64(seed))
    if count > total:
        raise ValueError("sample count must not exceed total")
    permutation = list(range(total))
    for index in range(count):
        other = int(rng.integers(index, total, dtype=np.int64))
        permutation[index], permutation[other] = permutation[other], permutation[index]
    return permutation[:count]


def cycle_files(directory: Path) -> list[Path]:
    """過去サイクルの1ファイルと、最新サイクルの2つの塊を作る。"""
    paths = [directory / name for name in ("older.mnsd", "latest-chunk-00000.mnsd", "latest-chunk-00001.mnsd")]
    for path, seed, games in zip(paths, (11, 22, 22), (range(80), range(40), range(40, 80)), strict=True):
        write_small(path, [single_game(game, game % 2, game % 3, 200 * game, (65_535,)) for game in games],
                    "lishogi", seed=seed)
    return paths


def training_keys() -> list[tuple[int, int]]:
    """既知の検証分割から、ファイル番号と対局番号を抽出前の通し番号順に並べる。"""
    return [(file, game)
            for file, seed, games in ((0, 11, range(80)), (1, 22, range(40)), (2, 22, range(40, 80)))
            for game in games if game not in VALIDATION_GAMES[seed]]


class SamplingTests(unittest.TestCase):
    def test_sparse_sampling_matches_the_exchange_contract_and_preserves_random_state(self) -> None:
        state = np.random.get_state()
        # Small fixed vectors also document the PCG64 exchange order.
        fixed = {(1, 1, 0): [0], (7, 4, 0): [5, 4, 1, 2], (7, 7, 42): [0, 5, 1, 4, 2, 6, 3],
                 (7, 4, (1 << 64) - 1): [3, 5, 6, 2]}
        for total in (1, 2, 7, 31):
            for count in sorted({1, total // 2 + 1, total}):
                for seed in (0, 42, (1 << 64) - 1):
                    with self.subTest(total=total, count=count, seed=seed):
                        selected = sample_training_indices(total, count, seed)
                        self.assertEqual(selected.dtype, np.int64)
                        actual = selected.tolist()
                        self.assertEqual(actual, reference_sample(total, count, seed))
                        if (total, count, seed) in fixed:
                            self.assertEqual(actual, fixed[total, count, seed])
                        self.assertEqual(len(np.unique(selected)), count)
                        self.assertTrue(np.all((0 <= selected) & (selected < total)))
        after = np.random.get_state()
        self.assertEqual(state[0], after[0])
        np.testing.assert_array_equal(state[1], after[1])
        self.assertEqual(state[2:], after[2:])

    def test_sampling_rejects_count_above_total(self) -> None:
        with self.assertRaisesRegex(ValueError, "sample count must not exceed total"):
            sample_training_indices(7, 8, 42)

    def test_sampling_rejects_invalid_counts_totals_and_seeds(self) -> None:
        for total, count, seed, reason in (
            (1, 0, 0, "positive"),
            (0, 2, 0, "positive"),
            (1, 1, -1, "uint64"),
            (1, 1, 1 << 64, "uint64"),
        ):
            with self.subTest(total=total, count=count, seed=seed), self.assertRaisesRegex(ValueError, reason):
                sample_training_indices(total, count, seed)


class ReplayBufferTests(unittest.TestCase):
    def setUp(self) -> None:
        self.paths = cycle_files(workspace(self, "minase-zero-replay-buffer-"))

    def test_same_seed_reproduces_selection_and_other_seed_changes_it(self) -> None:
        data, infos, first, _ = read_replay_buffer(self.paths, self.paths[1:], 42,
            samples="latest", sample_multiplier=1, rank=0, world_size=1, batch_size=1, micro_batch_size=1, replay_threads=1,
        )
        repeated_data, _, repeated, _ = read_replay_buffer(self.paths, self.paths[1:], 42,
            samples="latest", sample_multiplier=1, rank=0, world_size=1, batch_size=1, micro_batch_size=1, replay_threads=1,
        )
        _, _, different, _ = read_replay_buffer(self.paths, self.paths[1:], 43,
            samples="latest", sample_multiplier=1, rank=0, world_size=1, batch_size=1, micro_batch_size=1, replay_threads=1,
        )
        self.assertEqual([info.training_count for info in infos], [73, 37, 36])
        self.assertEqual(first.tolist(), reference_sample(146, 73, 42))
        np.testing.assert_array_equal(first, repeated)
        self.assertNotEqual(first.tolist(), different.tolist())
        for field in fields(Dataset):
            np.testing.assert_array_equal(getattr(data, field.name), getattr(repeated_data, field.name))

    def test_selected_positions_exclude_validation_and_keep_only_latest_validation(self) -> None:
        data, _, selected, _ = read_replay_buffer(self.paths, self.paths[1:], 42,
            samples="latest", sample_multiplier=1, rank=0, world_size=1, batch_size=1, micro_batch_size=1, replay_threads=1,
        )
        self.assertEqual(len(selected), 73)
        self.assertEqual(len(set(selected)), 73)
        keys = training_keys()
        expected = [keys[index] for index in sorted(set(selected))]
        actual = list(zip(data.file_indices[~data.validation].tolist(), data.games[~data.validation].tolist()))
        self.assertEqual(actual, expected)
        self.assertTrue(np.all(data.plies == 23))
        actual_validation = set(zip(data.file_indices[data.validation].tolist(), data.games[data.validation].tolist()))
        self.assertEqual(actual_validation, {(1 if game < 40 else 2, game) for game in VALIDATION_GAMES[22]})
        latest_sample = data.training_sample & (data.file_indices >= 1)
        # With seed 22, game 32 is the only remainder-one game in 0..79.
        self.assertEqual(
            list(zip(data.file_indices[latest_sample].tolist(), data.games[latest_sample].tolist(), strict=True)),
            [(1, 32)],
        )
        self.assertFalse(np.any(data.training_sample & data.validation))

    def test_extension_and_python_keep_only_sampled_rows_and_latest_validation(self) -> None:
        data, infos, selected, _ = read_replay_buffer(self.paths, self.paths[1:], 42,
            samples="latest", sample_multiplier=1, rank=0, world_size=1, batch_size=1, micro_batch_size=1, replay_threads=1,
        )
        self.assertEqual(len(data), 73 + 7)
        self.assertLess(len(data), sum(info.position_count for info in infos))
        offset = 0
        rows = 0
        for index, info in enumerate(infos):
            local = np.unique(selected[(selected >= offset) & (selected < offset + info.training_count)] - offset)
            raw = minase_mnsd_reader.read_selected(str(info.path), local.tolist(), [], index >= 1)
            kept = len(local) + (info.validation_count if index >= 1 else 0)
            self.assertEqual(len(raw["games"]), kept * 4)
            self.assertEqual(len(raw["boards"]), kept * 144)
            self.assertEqual(len(raw["policy_offsets"]), (kept + 1) * 8)
            self.assertEqual(len(raw["legal_offsets"]), (kept + 1) * 8)
            rows += kept
            offset += info.training_count
        self.assertEqual(rows, len(data))

    def test_latest_paths_must_match_the_suffix_as_strings_in_order(self) -> None:
        first, second, third = self.paths
        alias = str(third.parent) + "/./" + third.name
        for latest in ([], [first], [third, second], [second], [alias], [first, second, third, third]):
            with self.subTest(latest=latest), self.assertRaises(ValueError):
                read_replay_buffer([str(path) for path in self.paths], latest, 42,
                    samples="latest", sample_multiplier=1, rank=0, world_size=1, batch_size=1, micro_batch_size=1, replay_threads=1,
                )
        # パス列を並べ替えれば通し番号も変わるが、新しい末尾に対する抽出は定義できる。
        _, infos, selected, _ = read_replay_buffer([third, second, first], [first], 42,
            samples="latest", sample_multiplier=1, rank=0, world_size=1, batch_size=1, micro_batch_size=1, replay_threads=1,
        )
        self.assertEqual([info.training_count for info in infos], [36, 37, 73])
        self.assertEqual(len(selected), 73)

    def test_latest_without_training_positions_is_rejected_before_replay(self) -> None:
        path = self.paths[-1]
        # seed=20261038の対局番号によらず、価値なしの項目は訓練局面数に含まない。
        write_small(path, [single_game(100, 0, 2, None, ())], "lishogi")
        with (patch.object(minase_mnsd_reader, "read_selected",
                           side_effect=AssertionError("replay must not start")),
              self.assertRaisesRegex(ValueError, "latest.*no training positions")):
            read_replay_buffer(self.paths, [path], 42,
                samples="latest", sample_multiplier=1, rank=0, world_size=1, batch_size=1, micro_batch_size=1, replay_threads=1,
            )

    def test_ranks_keep_assigned_occurrences_and_rank_zero_diagnostics_without_the_tail(self):
        keys = training_keys()
        # 最新が1ファイルならL=36、2ファイルならL=73である。
        # B=32の倍数だけ使い、末尾の4局面または9局面を捨てる。
        for latest, count in ((self.paths[-1:], 36), (self.paths[1:], 73)):
            selected = reference_sample(146, count, 42)
            used = selected[:count // 32 * 32]
            diagnostics = {index for index in used
                           if is_training_sample(11 if keys[index][0] == 0 else 22,
                                                 np.array([keys[index][1]], dtype=np.uint32))[0]}
            for n in (1, 2, 4):
                for rank in range(n):
                    with self.subTest(count=count, n=n, rank=rank):
                        expected = {ordinal for position, ordinal in enumerate(used) if (position // 8) % n == rank}
                        if rank == 0:
                            expected |= diagnostics
                        data, infos, actual, retained = read_replay_buffer(
                            self.paths, latest, 42, samples="latest", sample_multiplier=1, rank=rank, world_size=n,
                            batch_size=32, micro_batch_size=8, replay_threads=2,
                        )
                        self.assertEqual(actual.tolist(), selected)
                        self.assertEqual(retained.tolist(), sorted(expected))
                        self.assertEqual(list(zip(data.file_indices[~data.validation], data.games[~data.validation])),
                                         [keys[index] for index in sorted(expected)])
                        validation_count = sum(info.validation_count for info in infos[-len(latest):]) if rank == 0 else 0
                        self.assertEqual(np.count_nonzero(data.validation), validation_count)
                        if rank == 0:
                            diagnostic_rows = list(zip(data.file_indices[data.training_sample], data.games[data.training_sample]))
                            self.assertEqual(diagnostic_rows, [keys[index] for index in sorted(diagnostics)])

    def test_latest_size_equal_to_batch_size_makes_one_full_update(self):
        # 最新2ファイルは37+36=73局面なので、B=73なら全抽出局面を1更新で使う。
        data, _, selected, retained = read_replay_buffer(
            self.paths, self.paths[1:], 42, samples="latest", sample_multiplier=1, rank=0, world_size=1,
            batch_size=73, micro_batch_size=73, replay_threads=2,
        )
        self.assertEqual(len(selected), 73)
        self.assertEqual(len(set(selected)), 73)
        self.assertEqual(retained.tolist(), sorted(selected))
        self.assertEqual(np.count_nonzero(~data.validation), 73)

    def test_integer_samples_selects_requested_count_without_replacement_and_drops_tail(self):
        # L=73, T=146: both 1 and a number larger than L remain valid.
        for count, batch_size in ((1, 1), (101, 4)):
            with self.subTest(count=count):
                data, _, selected, retained = read_replay_buffer(
                    self.paths, self.paths[1:], 42, samples=count, sample_multiplier=1, rank=0, world_size=1,
                    batch_size=batch_size, micro_batch_size=1, replay_threads=2,
                )
                self.assertEqual(len(selected), count)
                self.assertEqual(len(set(selected)), count)
                self.assertTrue(np.all((0 <= selected) & (selected < 146)))
                self.assertEqual(selected.tolist(), reference_sample(146, count, 42))
                used_count = batch_size * (count // batch_size)
                self.assertEqual(retained.tolist(), sorted(selected[:used_count]))
                self.assertEqual(np.count_nonzero(~data.validation), used_count)

    def test_sample_count_includes_exact_replay_size(self):
        _, _, selected, _ = read_replay_buffer(
            self.paths, self.paths[1:], 42, samples=146, sample_multiplier=1, rank=0, world_size=1,
            batch_size=2, micro_batch_size=1, replay_threads=1,
        )
        self.assertEqual(selected.tolist(), reference_sample(146, 146, 42))

    def test_samples_outside_training_bounds_fail_before_replay(self):
        for samples, batch, message in (
            ("latest", 74, "at least batch_size"),
            (1, 2, "at least batch_size"),
            (147, 2, "must not exceed.*146"),
        ):
            with (self.subTest(samples=samples, batch=batch),
                  patch.object(minase_mnsd_reader, "read_selected",
                               side_effect=AssertionError("replay must not start")),
                  self.assertRaisesRegex(ValueError, message)):
                read_replay_buffer(self.paths, self.paths[1:], 42, samples=samples, sample_multiplier=1, rank=0, world_size=1,
                                   batch_size=batch, micro_batch_size=1, replay_threads=2)


class ReplayBufferArgumentTests(unittest.TestCase):
    def test_new_training_requires_latest_data(self):
        root = workspace(self)
        out = root / "run"
        arguments = train_arguments(root / "unused.pt", out)
        index = arguments.index("--latest-data")
        del arguments[index:index + 2]
        result = invoke_main(main, arguments)
        assert_cli_error(self, result, "--latest-data")
        self.assertEqual(len(result.stderr.splitlines()), 1, result.stderr)
        self.assertFalse(out.exists())


class ReplayBufferTrainTests(unittest.TestCase):
    def assert_state_equal(self, left, right, path):
        """Compare every field except the measurements removed by the caller."""
        if isinstance(left, torch.Tensor):
            self.assertIsInstance(right, torch.Tensor, path)
            self.assertEqual(left.dtype, right.dtype, path)
            self.assertTrue(torch.equal(left, right), path)
        elif isinstance(left, dict):
            self.assertEqual(left.keys(), right.keys(), path)
            for key in left:
                self.assert_state_equal(left[key], right[key], f"{path}.{key}")
        elif isinstance(left, (list, tuple)):
            self.assertEqual(type(left), type(right), path)
            self.assertEqual(len(left), len(right), path)
            for index, (a, b) in enumerate(zip(left, right, strict=True)):
                self.assert_state_equal(a, b, f"{path}[{index}]")
        else:
            self.assertIs(type(right), type(left), path)
            self.assertEqual(left, right, path)

    def interrupt(self, root, initial, out, paths, *, ranks, samples):
        args = short_arguments(initial, out, paths, samples=samples)
        self.assertEqual(interrupt_after_checkpoint(args, root / "ready", ranks), -signal.SIGKILL)
        state = torch.load(out / "checkpoint.pt", weights_only=True)
        self.assertEqual(state["completed_steps"], 1)
        self.assertLess(state["completed_steps"], state["total_steps"])
        self.assertFalse((out / "summary.json").exists())
        return state

    def assert_batchnorm_updates(self, initial_model, model, count):
        names = {key for key in initial_model if key.endswith(".num_batches_tracked")}
        self.assertNotEqual(names, set(), "initial model has no BatchNorm counters")
        self.assertEqual(
            {key: value.item() for key, value in model.items() if key.endswith(".num_batches_tracked")},
            dict.fromkeys(names, count),
        )

    def test_sigkill_resume_matches_uninterrupted_training(self):
        single_thread(self)
        for ranks, samples, sample_count, initial_steps, rates in (
            (2, "latest", 13, 0, (0.01 / 250, 0.02 / 250, 0.03 / 250)),
            (1, 15, 15, 248, (0.01 * 249 / 250, 0.01, 0.01)),
        ):
            with self.subTest(ranks=ranks, samples=samples):
                root = workspace(self, "minase-zero-replay-resume-")
                paths = short_replay(root)
                if initial_steps == 0:
                    initial_dir = root / "initial"
                    with torch.random.fork_rng(devices=[]):
                        initialize(1, 2, 23, initial_dir, COMMIT)
                    initial = initial_dir / "checkpoint.pt"
                else:
                    initial = save_initial(root / "initial.pt", optimizer_steps=initial_steps,
                                           completed_steps=1, total_steps=1)
                with initial.open("rb") as stream:
                    initial_digest = hashlib.file_digest(stream, "sha256").hexdigest()
                initial_model = torch.load(initial, weights_only=True)["model"]
                continuous, resumed = root / "continuous", root / "resumed"
                uninterrupted = run_cli(short_arguments(initial, continuous, paths, samples=samples), ranks)
                require_success(uninterrupted)
                partial = self.interrupt(root, initial, resumed, paths, ranks=ranks, samples=samples)
                self.assertEqual(partial["optimizer_steps"], initial_steps + 1)
                resumed.with_name(resumed.name + "-data.json").unlink()
                result = run_cli(resume_arguments(resumed), ranks)
                require_success(result)
                self.assertIn("resume: completed_steps=1/3", result.stderr)
                checkpoints = [torch.load(out / "checkpoint.pt", weights_only=True) for out in (continuous, resumed)]
                summaries = [json.loads((out / "summary.json").read_text()) for out in (continuous, resumed)]
                for records, ignored, kind in (
                    (checkpoints, {"elapsed_seconds", "loading_peak_rss_bytes"}, "checkpoint"),
                    (summaries, {"elapsed_seconds", "loading_peak_rss_bytes", "positions_per_second"}, "summary"),
                ):
                    left, right = ({key: value for key, value in record.items() if key not in ignored}
                                   for record in records)
                    self.assert_state_equal(left, right, kind)
                    self.assertEqual(left["sample_count"], sample_count)
                    self.assertEqual(left["positions_seen"], 12)
                    self.assertEqual(left["data_order_sha256"], order_digest(SHORT_ORDER[:sample_count], 4))
                    self.assertEqual((left["completed_steps"], left["total_steps"]), (3, 3))
                    self.assertEqual((left["optimizer_steps_start"], left["optimizer_steps"]),
                                     (initial_steps, initial_steps + 3))
                    for point, rate in zip(left["learning_curve"], rates, strict=True):
                        self.assertAlmostEqual(point["lr"], rate, places=15)
                    self.assertEqual(left["provenance"]["world_size"], ranks)
                    self.assertEqual(left["provenance"]["init_sha256"], initial_digest)
                    self.assertNotIn("replay_threads", left["config"])
                for checkpoint in checkpoints:
                    self.assert_batchnorm_updates(initial_model, checkpoint["model"], 3 * (2 // ranks))
                self.assertEqual((continuous / "model.onnx").read_bytes(), (resumed / "model.onnx").read_bytes())

    def test_resume_can_change_world_size_and_replay_threads(self):
        root = workspace(self, "minase-zero-changed-ranks-")
        paths = short_replay(root)
        initial = save_initial(root / "initial.pt")
        source, resumed = root / "partial", root / "resumed"
        partial = self.interrupt(root, initial, source, paths, ranks=1, samples="latest")
        shutil.copytree(source, resumed)
        require_success(run_cli(resume_arguments(resumed, threads=2), 2))
        state = torch.load(resumed / "checkpoint.pt", weights_only=True)
        self.assertEqual(state["provenance"]["world_size"], 1)
        self.assertEqual((state["completed_steps"], state["total_steps"]), (3, 3))
        self.assertEqual((state["positions_seen"], state["optimizer_steps"]), (12, 3))
        self.assertEqual(state["sample_sha256"], partial["sample_sha256"])
        self.assertEqual(state["data_order_sha256"], order_digest(SHORT_ORDER[:13], 4))
        initial_model = torch.load(initial, weights_only=True)["model"]
        # The first update runs two microbatches on rank zero; each resumed update runs one.
        self.assert_batchnorm_updates(initial_model, partial["model"], 2)
        self.assert_batchnorm_updates(initial_model, state["model"], 4)


if __name__ == "__main__":
    unittest.main()
