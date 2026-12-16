"""Recompute realized scores with NumPy, indexing by match, path and continuation."""

import json
import runpy
import sys
from pathlib import Path
from statistics import NormalDist

import numpy as np


def verify(base, games, out):
    design = json.loads(Path(__file__).with_name("design.json").read_bytes())
    report = json.loads((out / "result.json").read_bytes())
    prices = runpy.run_path(
        str(base / "../../audits/gen3-network-against-v2-6-0-2026-12-06/analyze.py")
    )
    layout = runpy.run_path(
        str(
            base
            / "../nnue-outcome-regression/nnue-outcome-regression-fit/placement_distance.py"
        )
    )
    indices = [n for n in range(400) if n // 2 + 1 != 89]
    scores = np.zeros((199, 2, 2, 2))
    open_game = np.zeros_like(scores, dtype=bool)
    pieces = []
    reply = {"g": [], "c": []}
    for index, n in enumerate(indices):
        a, b = divmod(index, 2)
        side = ("white", "black")[b]
        for j, k in enumerate("GC"):
            r = json.loads((games / f"{n:03}-{k}.json").read_bytes())
            m = r["start"]["moves"] + r["segment"]
            assert len(m) == 121 - b
            board = layout["parse_board"](layout["START"])
            for move in m:
                sq = [
                    (int(f), layout["RANKS"].index(t))
                    for f, t in layout["SQ"].findall(move)
                ]
                p, *way, last = sq
                name, owner, promoted = board.pop(p)
                for pos in way:
                    if pos != p:
                        board.pop(pos, None)
                board[last] = (name, owner, promoted or move.endswith("+"))
            pieces.append(
                sum(
                    prices["value"](t.upper(), pr) * (1 if owner == 1 - b else -1)
                    for t, owner, pr in board.values()
                )
            )
            for w, q in enumerate("GC"):
                end = r["after"][q]
                reply[q.lower()].append(end["moves"][0])
                words = end["status"].split()
                result = 0.5
                if words[0] == "win":
                    result = float(words[1] == side)
                elif words == ["ongoing"]:
                    assert len(m) + len(end["moves"]) == 4096
                    open_game[a, b, j, w] = True
                else:
                    assert words[0] == "draw"
                scores[a, b, j, w] = result
    for j, k in enumerate("GC"):
        for w, q in enumerate("GC"):
            arm = scores[:, :, j, w]
            mask = open_game[:, :, j, w]
            assert [np.sum(arm == v) for v in [1, 0]] + [
                np.sum((arm == 0.5) & ~mask),
                mask.sum(),
            ] == report["counts"][k + q]
    selections = {}
    for label in ["material", *design["networks"]]:
        if label == "material":
            variants = {"material": pieces}
        else:
            items = [
                json.loads(s)
                for s in (out / (label + ".jsonl")).read_text().splitlines()
            ]
            assert len(items) == 796
            assert [(x["idx"], x["path"]) for x in items] == [
                (i, k) for i in indices for k in "GC"
            ]
            if label in reply:
                assert [x["search"]["best"] for x in items] == reply[label]
            values = []
            for item in items:
                t = item["search"]
                if t["depth"] == 0:
                    values.append(np.nan)
                elif t["unit"] == "mate":
                    n = int(t["raw"])
                    values.append((32000 if n > 0 else -32000) - n)
                else:
                    assert t["unit"] == "cp"
                    values.append(int(t["raw"]))
            variants = {
                label + "-static": [x["fields"]["evaluation"] for x in items],
                label + "-search": values,
            }
        for ident, raw in variants.items():
            g, c = np.asarray(raw).reshape(-1, 2).T
            prob = np.where(c > g, 1.0, np.where(c < g, 0.0, 0.5))
            meta = report["metadata"][ident]
            assert [np.sum(prob == s) for s in [0, 0.5, 1]] == meta["actions"]
            assert np.isnan(raw).sum() == meta["missing"]
            selections[ident] = prob.reshape(199, 2)
    g, c = scores.mean(axis=3).transpose(2, 0, 1)
    selections["best"] = np.where(c > g, 1.0, np.where(c < g, 0.0, 0.5))

    def verify_contrast(result, p, q, coefficient=None):
        def selected(s):
            return (
                scores[:, :, 0, :] * (1 - s[..., None])
                + scores[:, :, 1, :] * s[..., None]
            )

        delta = selected(p) - selected(q)
        grouped = np.stack(
            [delta[:, :, 0], delta[:, :, 1], delta.mean(axis=2)], axis=2
        ).mean(axis=1)
        for col, key in enumerate(("G", "C", "both")):
            x = grouped[:, col]
            assert len(x) == 199
            mean = x.mean()
            assert abs(mean - result[key]["mean"]) < 1e-12
            spread = np.linalg.norm(x - mean) / np.sqrt(198 * 199)
            np.testing.assert_allclose(
                mean + np.array([-1.96, 1.96]) * spread,
                result[key]["interval"],
                rtol=0,
                atol=1e-11,
            )
            if key == "both":
                shift = (abs(p - q) * open_game.sum(axis=(2, 3))).mean() / 4
                np.testing.assert_allclose(
                    [mean - shift, mean + shift],
                    result[key]["bounds"],
                    atol=1e-11,
                    rtol=0,
                )
                if coefficient is not None:
                    np.testing.assert_allclose(
                        mean + np.array([-1, 1]) * spread * coefficient,
                        result[key]["adjusted"],
                        atol=1e-11,
                        rtol=0,
                    )
        if "reverse" in result:
            assert np.sum(np.abs(p - q) == 1) == result["reverse"]
            assert np.sum(p != q) == result["different"]

    assert len(report["contrasts"]) == 20
    for name, prob in selections.items():
        verify_contrast(report["estimates"][name], prob, np.full_like(prob, 0.5))
    for name, result in report["gain"].items():
        verify_contrast(
            result, selections[name + "-search"], selections[name + "-static"]
        )
    for group in ("contrasts", "loss_scale"):
        for name, result in report[group].items():
            a, b, kind = name.split("-")
            z = -NormalDist().inv_cdf(0.05 / 40) if group == "contrasts" else None
            verify_contrast(
                result, selections[a + "-" + kind], selections[b + "-" + kind], z
            )
    assert len(report["disagreement"]) == 6
    for method in ("static", "search"):
        for first, middle, last in [
            ("g", "j", "u"),
            ("qa", "j", "u"),
            ("qa", "y", "x"),
        ]:
            name = "-".join([first, middle, last, method])
            out = report["disagreement"][name]
            a, b, c = [selections[k + "-" + method] for k in (first, middle, last)]
            p, q = np.abs(a - b) == 1, np.abs(c - b) == 1
            assert (p.sum(), q.sum(), (p & q).sum()) == (
                out["left"],
                out["right"],
                out["both"],
            )
            assert ((a == 0.5) | (b == 0.5) | (c == 0.5)).sum() == out["ties"]
            d = p.mean(axis=1) - q.mean(axis=1)
            assert abs(out["delta"] - d.mean()) < 1e-11
            for key, z in [
                ("interval", 1.96),
                ("adjusted", -NormalDist().inv_cdf(0.05 / 8)),
            ]:
                if first == "g" and key == "adjusted":
                    assert key not in out
                    continue
                half = d.std(ddof=1) * z / np.sqrt(199)
                np.testing.assert_allclose(
                    out[key], [d.mean() - half, d.mean() + half], rtol=0, atol=1e-11
                )
    print(
        "checked",
        len(selections),
        len(report["gain"]),
        len(report["contrasts"]),
        len(report["loss_scale"]),
    )


if __name__ == "__main__":
    assert __debug__
    verify(*map(Path, sys.argv[1:]))
