"""Re-evaluate the same positions with each network, from the candidate player's viewpoint."""
import json
from pathlib import Path
import runpy
import sys

import numpy as np


def evaluate(run, engine, net, positions):
    script = "".join(f"position startpos moves {' '.join(moves)}\neval\n" for moves in positions)
    lines = run(engine, net, "lishogi", script, 1)

    def values(field):
        result = [int(s.split()[3]) for s in lines if s.startswith(f"info string {field} ")]
        if len(result) != len(positions):
            raise ValueError((net, field, len(result)))
        return np.array(result)

    total = values("evaluation")
    if lines.count("info string structure LayerStack") == len(positions):
        scale = values("fv-scale")
        linear = values("psqt") / scale
        dense = values("dense") / scale
        raw = np.trunc((values("psqt") + values("dense")) / scale)
    elif lines.count("info string structure Direct") == len(positions):
        linear, dense = values("linear"), values("nonlinear")
        raw = linear + dense
    else:
        raise ValueError(net)
    np.testing.assert_array_equal(total, np.clip(raw, -28999, 28999))
    return np.column_stack((total, linear, dense, total - linear - dense))


def sample(directories, ply):
    moves, signs = [], []
    for i in range(1, 201):
        records = [json.loads((folder / "pairs" / f"{i:020}.json").read_text())
                   for folder in directories]
        opening = records[0]["opening"]
        for pair in records:
            if pair["pair_number"] != i or pair["opening"] != opening:
                raise ValueError((i, "opening"))
            if [game["candidate_color"] for game in pair["games"]] != ["black", "white"]:
                raise ValueError((i, "colors"))
        if any(len(g["turns"]) <= ply for p in records for g in p["games"]):
            continue
        for pair in records:
            for game in pair["games"]:
                turns = game["turns"]
                moves.append(opening["moves"] + [t["response"]["usi"] for t in turns[:ply]])
                signs.append(1 if turns[ply]["side"] == game["candidate_color"] else -1)
    rows = np.array(signs).reshape(-1, len(directories), 2)
    if not np.all(rows[:, :, 0] == -rows[:, :, 1]) or not np.all(rows == rows[:, :1]):
        raise ValueError("sides differ")
    return moves, np.array(signs)[:, None]


if __name__ == "__main__":
    source, engine, *names = sys.argv[1:]
    api = runpy.run_path(source)
    folders = [Path("data/matches", name) for name in names]
    manifests = [json.loads((path / "manifest.json").read_text()) for path in folders]
    nets = [Path(dict(m["candidate"]["options"])["EvalFile"]) for m in manifests]
    for m, net in zip(manifests, nets, strict=True):
        if (m["rules_source"] != "lishogi" or m["candidate"]["network_sha256"] != net.stem
                or m["baseline"]["network_sha256"] != nets[0].stem):
            raise ValueError(net)
    for ply in (0, 80, 160, 200):
        moves, signs = sample(folders, ply)
        for label, net in zip(names, nets, strict=True):
            flat = evaluate(api["run"], engine, net, moves) * signs
            paired = flat.reshape(-1, len(folders), 2, 4).mean(axis=2)
            if ply == 0:
                np.testing.assert_array_equal(paired, 0)
            print(ply, label, len(paired), "pairs; total, linear, nonlinear, rounding/clipping")
            for j, name in enumerate(names):
                delta = paired[:, j] - paired[:, 0]
                print(name, "mean", paired[:, j].mean(axis=0).round(3),
                      "change", delta.mean(axis=0).round(3),
                      "SE (total)", round(delta[:, 0].std(ddof=1) / len(paired)**0.5, 3))
