#!/usr/bin/env python3
"""Capture the four Rust behavior comparisons in the test-granularity plan."""

import argparse
from hashlib import file_digest
import json
from pathlib import Path
import re
import shlex
import subprocess
import sys
from tempfile import TemporaryDirectory

from nps import bench


MATCH_SEED = 1701
TEACHER_SEED = 8
GAMES = 8


def run(*args, commands=()):
    print(shlex.join(map(str, args)), file=sys.stderr, flush=True)
    result = subprocess.run(args, input="".join(f"{line}\n" for line in commands),
                            text=True, capture_output=True, timeout=60)
    if result.returncode:
        raise RuntimeError(f"exit {result.returncode}:\n{result.stdout}\n{result.stderr}")
    return result.stdout


def handshake(engine, protocol, commands, end):
    lines = run(engine, "--protocol", protocol, "--search", "alphabeta",
                commands=[*commands, "quit"]).splitlines()
    if not lines or lines[-1] != end or any(
            line.startswith(("Error ", "tellusererror ")) for line in lines):
        raise RuntimeError(f"incomplete {protocol} handshake: {lines}")
    return lines


def protocol_capture(engine, work):
    protocol = {
        "usi": handshake(engine, "usi", ["usi"], "usiok"),
        "protover_2": handshake(engine, "cecp", ["xboard", "protover 2"], "feature done=1"),
    }
    match = work / "match"
    run(engine, "match", "run", "--run-dir", match, "--seed", str(MATCH_SEED),
        "--rules", "JCSA", "--max-ply", "512", "--candidate", "random", "--baseline", "random",
        "--each", "depth=1", "--concurrency", "1", "elo", "--pairs", "1")
    pair_file, = (match / "pairs").glob("*.json")
    pair = json.loads(pair_file.read_text())
    games = []
    for game in pair["games"]:
        moves = [*pair["opening"]["moves"], *(turn["response"]["usi"] for turn in game["turns"]
                 if turn["response"]["kind"] == "move")]
        termination = game["termination"]
        if not game["turns"] or termination["kind"] not in {"adjudicated_win", "adjudicated_draw"}:
            raise RuntimeError(f"random match did not finish normally: {termination}")
        # The termination contains both the reason and the winner (win) or no winner (draw).
        games.append({"moves": moves, "termination": termination})
    if len(games) != 2:
        raise RuntimeError(f"expected two games in the pair: {pair_file}")
    protocol["random_match"] = games
    return protocol


def search_capture(engine, net):
    stdout, count, _ = bench(engine, net)
    positions = re.findall(r"^info string position=(\S+) depth=\d+ nodes=(\d+) best=(\S+) ",
                           stdout, flags=re.MULTILINE)
    if len(positions) != count or len({row[0] for row in positions}) != count:
        raise RuntimeError(f"missing or duplicate bench positions:\n{stdout}")
    return {name: {"nodes": int(nodes), "best": best} for name, nodes, best in positions}


def teacher_capture(engine, net, work, expected_commit):
    directory = work / "teacher"
    run(engine, "data", "selfplay", "generate", "--eval-file", net, "--output-dir", directory,
        "--seed", str(TEACHER_SEED), "--games", str(GAMES), "--chunk-games", str(GAMES),
        "--nodes", "64", "--max-ply", "512", "--random-moves", "0", "--concurrency", "1",
        "--hash-mb", "1")
    teacher = directory / "teacher.mnsd"
    dump = run(engine, "data", "selfplay", "inspect", "--dump", str(GAMES), teacher)
    contents, summary = dump.split("\nsummary:\n", 1)
    header, *entries = contents.split("\nentry: ")

    def fields(text):
        return dict(line.split(": ", 1) for line in text.splitlines())

    header = fields(header.removeprefix("header:\n"))
    commit = header["generation_commit"]
    if commit != expected_commit:
        raise RuntimeError(f"teacher generation commit {commit}, expected {expected_commit}")
    count = int(header["entry_count"])
    if count == 0 or len(entries) != count or int(fields(summary)["eligible_positions"]) == 0:
        raise RuntimeError("inspect did not dump a complete, nonempty teacher with eligible positions")
    # Outcome is the game-result component of the supervised target; SFEN and the
    # lion fields describe the reconstructed position, including the rule state.
    keys = ("sfen", "lion_square", "lion_by_kirin_promotion", "played_move", "value", "outcome")
    games = {}
    for entry in entries:
        identifier, body = entry.split("\n", 1)
        game, index = map(int, identifier.split())
        parsed = fields(body)
        positions = games.setdefault(game, [])
        if len(positions) != index:
            raise RuntimeError(f"out-of-order teacher entry {identifier}")
        positions.append({key: parsed[key] for key in keys})
    if len(games) != int(header["game_count"]):
        raise RuntimeError("missing teacher game")
    return teacher, {"rule_set": header["rule_set"], "games": list(games.values())}, commit


def trainer_capture(trainer, teacher, pst_init, work):
    def train(name, subcommand, *options):
        directory = work / name
        run(trainer, *subcommand, "--data", teacher, "--output-dir", directory,
            "--threads", "1", "--seed", "1", "--batch", "16", "--lambda", "1",
            "--validation-sample", "16", *options)
        return directory

    nnue = train("nnue", ("nnue", "train", "layerstack"), "--device", "cpu", "--rules", "lishogi",
                 "--teacher-cp-per-logit", "600", "--superbatches", "1", "--batches-per-superbatch",
                 "1", "--validation-superbatches", "1", "--lr-schedule", "constant:1")
    epoch = ("--epochs", "1", "--patience", "1", "--teacher-cp-per-logit", "calibrate")
    pst = train("pst", ("pst", "train"), *epoch, "--init", pst_init, "--removal-reference", "init")
    fm = train("fm", ("fm", "train"), *epoch, "--init", pst / "pst.bin")
    joint = train("joint", ("joint", "train"), *epoch, "--base", fm / "fm.bin",
                  "--pst-init", pst / "pst-float.npz", "--fm-init", fm / "fm-float.npz",
                  "--fm-reference", fm / "fm.bin")
    outputs = {"nnue": nnue / "nnue.bin", "pst": pst / "pst.bin",
               "fm": fm / "fm.bin", "joint": joint / "pst.bin"}
    hashes = {}
    for name, path in outputs.items():
        with path.open("rb") as stream:
            hashes[name] = file_digest(stream, "sha256").hexdigest()
    return hashes


def write_json(path, value):
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("engine", type=Path)
    parser.add_argument("trainer", type=Path)
    parser.add_argument("output", type=Path, help="new output directory")
    parser.add_argument("--net", type=Path, required=True, help="fixed LayerStack test network")
    parser.add_argument("--pst-init", type=Path, required=True, help="initial PST network")
    parser.add_argument("--commit", required=True, help="expected teacher generation commit (full SHA)")
    args = parser.parse_args()
    engine, trainer, net, pst_init = (
        path.resolve(strict=True) for path in (args.engine, args.trainer, args.net, args.pst_init)
    )
    output = args.output.resolve()
    output.mkdir()
    with TemporaryDirectory(dir=output) as temporary:
        work = Path(temporary)
        protocol = protocol_capture(engine, work)
        search = search_capture(engine, net)
        teacher, decoded, commit = teacher_capture(engine, net, work, args.commit)
        training = trainer_capture(trainer, teacher, pst_init, work)
    write_json(output / "teacher-generation.json", {"generation_commit": commit})
    write_json(output / "behavior.json", {"protocol": protocol, "search": search,
                                        "teacher": decoded, "trainer": training})


if __name__ == "__main__":
    main()
