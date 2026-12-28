"""Small on-disk states for tests that do not need to train an earlier cycle."""

import hashlib
import json
from pathlib import Path
import struct
import tempfile

import torch

from minase_zero.__main__ import parse
from minase_zero.net import ZeroNet
from tests.cli import COMMIT, train_arguments
from tests.test_data import single_game, write_small


# With PCG64(42), Fisher–Yates over the 16 training positions below selects
# positions in this order. The latest file has 13 training positions.
SHORT_ORDER = (1, 12, 11, 8, 9, 14, 6, 13, 4, 3, 7, 15, 5, 2, 10, 0)


def workspace(case, prefix="minase-zero-") -> Path:
    directory = tempfile.TemporaryDirectory(prefix=prefix)
    case.addCleanup(directory.cleanup)
    return Path(directory.name)


def single_thread(case) -> None:
    case.addCleanup(torch.set_num_threads, torch.get_num_threads())
    torch.set_num_threads(1)


def initial_state(*, seed=23, optimizer_steps=0, completed_steps=0, total_steps=0) -> dict:
    """Build only the model and counters read when starting a cycle; no initialization provenance."""
    with torch.random.fork_rng(devices=[]):
        torch.random.default_generator.manual_seed(seed)
        model = ZeroNet(1, 2)
    optimizer = None
    if optimizer_steps:
        sgd = torch.optim.SGD(model.parameters(), lr=0.01, momentum=0.9, weight_decay=0.0001, nesterov=True)
        for index, parameter in enumerate(model.parameters(), 1):
            sgd.state[parameter]["momentum_buffer"] = torch.full_like(parameter, index / 1024)
        optimizer = sgd.state_dict()
    return {"model": model.state_dict(), "optimizer": optimizer, "optimizer_steps": optimizer_steps,
            "completed_steps": completed_steps, "total_steps": total_steps, "cycle": 0, "seed": seed,
            "config": {"blocks": 1, "channels": 2, "seed": seed, "trainer_commit": COMMIT}}


def save_initial(path: Path, **options) -> Path:
    torch.save(initial_state(**options), path)
    return path


def tiny_data(path: Path, games=(1, 7, 14)) -> Path:
    """Seed 20261038: game 1 is validation, and games 7 and 14 are diagnostics."""
    write_small(path, [single_game(game, game % 2, game % 3, 1000 * game, (65_535,)) for game in games], "lishogi")
    return path


def short_replay(root: Path, *, extra_validation: bool = False) -> tuple[Path, Path]:
    """Two cycles with distinct sampled training games and interleaved latest validation."""
    older, latest = root / "older.mnsd", root / "latest.mnsd"
    for path, seed, games in ((older, 11, (0, 4, 13, 18)),
                              (latest, 22, (0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 32, 33, 34))):
        # Game 6 in seed 22 is validation. Move 0 takes the king from 0 to 1.
        write_small(path, [
            single_game(game, game % 2, game % 3, 1000 * game, (65_535,),
                        moves=(0,) if extra_validation and seed == 22 and game == 6 else ())
            for game in games
        ], "lishogi", seed=seed)
    return older, latest


def short_arguments(
    initial: Path, out: Path, paths, *, samples="latest", sample_multiplier=1,
    lr_schedule="constant", weight_decay_targets="all", micro_batch_size=2, checkpoint_steps=1,
):
    return train_arguments(initial, out, paths=paths, latest=paths[-1:], batch_size=4,
                           micro_batch_size=micro_batch_size, checkpoint_steps=checkpoint_steps, samples=samples,
                           sample_multiplier=sample_multiplier, lr_schedule=lr_schedule,
                           weight_decay_targets=weight_decay_targets)


def train_config(arguments):
    config = vars(parse(arguments))
    del config["command"]
    return config, config.pop("out_dir")


def resume_arguments(out: Path, *, threads=1, lr=0.01):
    return ["train", "--resume", str(out), "--device", "cpu", "--replay-threads", str(threads), "--lr", str(lr)]


def order_digest(order, batch_size):
    digest = bytes(32)
    for start in range(0, len(order) - batch_size + 1, batch_size):
        digest = hashlib.sha256(digest + struct.pack(f"<{batch_size}q", *order[start:start + batch_size])).digest()
    return digest.hex()


def assert_training_outputs_equal(case, continuous, resumed):
    """Compare a resumed run with the same configuration and no interruption."""
    def compare(left, right, path):
        case.assertIs(type(right), type(left), path)
        if isinstance(left, torch.Tensor):
            torch.testing.assert_close(left, right, rtol=0, atol=0,
                                       msg=lambda detail: f"{path}: {detail}")
        elif isinstance(left, dict):
            case.assertEqual(left.keys(), right.keys(), path)
            for key in left:
                compare(left[key], right[key], f"{path}.{key}")
        elif isinstance(left, (list, tuple)):
            case.assertEqual(len(left), len(right), path)
            for index, (a, b) in enumerate(zip(left, right, strict=True)):
                compare(a, b, f"{path}[{index}]")
        else:
            case.assertEqual(left, right, path)

    runs = (continuous, resumed)
    checkpoints = [torch.load(out / "checkpoint.pt", weights_only=True) for out in runs]
    summaries = [json.loads((out / "summary.json").read_text(encoding="utf-8")) for out in runs]
    for index, phase in enumerate(("continuous", "resumed")):
        case.assertIn("model", checkpoints[index].keys(), f"{phase} checkpoint")
        case.assertIn("training_losses", summaries[index].keys(), f"{phase} summary")
        case.assertEqual(
            summaries[index]["training_losses"].keys(), {"policy", "value", "value_result"},
            f"{phase} summary.training_losses",
        )
    measured = {"elapsed_seconds", "loading_peak_rss_bytes"}
    for kind, records, excluded in (
        ("checkpoint", checkpoints, measured),
        ("summary", summaries, measured | {"positions_per_second"}),
    ):
        left, right = ({key: value for key, value in record.items() if key not in excluded} for record in records)
        compare(left, right, kind)
    case.assertEqual((continuous / "model.onnx").read_bytes(), (resumed / "model.onnx").read_bytes())
    return checkpoints[1], summaries[0]


def saved_cycle(
    out: Path, paths: tuple[Path, ...], *, completed_steps: int, world_size=1, extra_validation: bool = False,
) -> dict:
    """Write the fields checked by resume and read by finalization, not a full provenance record."""
    initial = out.parent / "initial.pt"
    if len(paths) == 1:
        arguments = train_arguments(initial, out, paths=paths, batch_size=1, micro_batch_size=1, checkpoint_steps=1)
        # tiny_data has two training positions, selected in order by PCG64(42).
        selected = (0, 1)
        file_counts = ((20261038, 2, 1),)
    else:
        arguments = short_arguments(initial, out, paths)
        selected = SHORT_ORDER[:13]
        file_counts = ((11, 3, 1), (22, 13, 3 if extra_validation else 2))
    config, _ = train_config(arguments)
    del config["data_list"], config["replay_threads"]
    batch_size = config["batch_size"]
    total_steps = len(selected) // batch_size
    positions_seen = batch_size * completed_steps
    sampling = {"latest_data": config["latest_data"], "samples": "latest",
                "sample_multiplier": config["sample_multiplier"], "sample_count": len(selected),
                "replay_buffer_training_count": sum(training for _, training, _ in file_counts),
                "file_training_counts": [training for _, training, _ in file_counts],
                "sample_sha256": hashlib.sha256(struct.pack(f"<{len(selected)}q", *selected)).hexdigest()}
    state = initial_state(optimizer_steps=completed_steps, completed_steps=completed_steps, total_steps=total_steps)
    config.update(blocks=1, channels=2, data=list(map(str, paths)), **sampling)
    provenance = {"trainer_commit": COMMIT, "world_size": world_size, "files": []}
    for path, (seed, training, validation) in zip(paths, file_counts, strict=True):
        contents = path.read_bytes()
        provenance["files"].append({"path": str(path), "size": len(contents), "training_count": training,
                                    "validation_count": validation, "position_count": training + validation,
                                    "sha256": hashlib.sha256(contents).hexdigest(), "header": {"seed": seed}})
    averages = {"policy": 2.0, "value": 1.0, "value_result": 0.5}
    curve = [{"completed_steps": step, "training_losses": averages, "lr": step * 0.01 / 250,
              "optimizer_steps_start": 0, "optimizer_steps": step} for step in range(1, completed_steps + 1)]
    state.update(config=config, cycle=1, seed=42, training_count=batch_size * total_steps,
                 validation_count=file_counts[-1][2],
                 positions_seen=positions_seen, loss_sums={name: value * positions_seen for name, value in averages.items()},
                 optimizer_steps_start=0, learning_curve=curve, provenance=provenance,
                 data_order_sha256=order_digest(selected[:positions_seen], batch_size), loading_peak_rss_bytes=1,
                 elapsed_seconds={"loading": 2.0, "training": 3.0}, **sampling)
    out.mkdir()
    torch.save(state, out / "checkpoint.pt")
    return state
