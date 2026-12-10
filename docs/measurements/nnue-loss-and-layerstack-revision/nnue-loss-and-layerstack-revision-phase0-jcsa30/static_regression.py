#!/usr/bin/env python3
"""Evaluate an A/LayerStack NNUE .bin on the Gen3 audit static regression set."""

import argparse
import json
import pathlib
import subprocess
import numpy as np


def evaluate_positions(binary: str, rules: str, eval_file: str, positions: list[dict], indices: list[int]) -> list[tuple[float, float, float, float]]:
    lines = [
        "usi",
        f"setoption name RuleSet value {rules}",
        f"setoption name EvalFile value {eval_file}",
        "isready",
    ]
    for idx in indices:
        moves = positions[idx]["moves"]
        if moves:
            lines.append("position startpos moves " + " ".join(moves))
        else:
            lines.append("position startpos")
        lines.append("eval")
    lines.append("quit")
    payload = "\n".join(lines) + "\n"

    proc = subprocess.run(
        [binary, "--protocol", "usi"],
        input=payload,
        text=True,
        capture_output=True,
        check=True,
    )

    results = []
    cur = {}
    for line in proc.stdout.splitlines():
        if line == "info string end":
            results.append((
                cur["evaluation"],
                cur["psqt"] / cur["fv-scale"],
                cur["dense"] / cur["fv-scale"],
                float(cur["fv-scale"]),
            ))
            cur = {}
        elif line.startswith("info string evaluation "):
            cur["evaluation"] = float(line.split()[-1])
        elif line.startswith("info string psqt "):
            cur["psqt"] = float(line.split()[-1])
        elif line.startswith("info string dense "):
            cur["dense"] = float(line.split()[-1])
        elif line.startswith("info string fv-scale "):
            cur["fv-scale"] = float(line.split()[-1])

    assert len(results) == len(indices), f"expected {len(indices)}, got {len(results)}"
    return results


def regress(positions: list[dict], indices: list[int], evals: list[tuple[float, float, float, float]]) -> dict:
    n = len(indices)
    x = np.empty((n, 5), dtype=np.float64)
    y_total = np.empty(n, dtype=np.float64)
    y_psqt = np.empty(n, dtype=np.float64)
    y_dense = np.empty(n, dtype=np.float64)

    for row, idx in enumerate(indices):
        pos = positions[idx]
        x[row, 0] = 1.0
        x[row, 1] = float(pos["lead"])
        x[row, 2] = float(pos["own_near"])
        x[row, 3] = float(pos["enemy_near"])
        x[row, 4] = float(pos["plies_to_end"])
        ev, psqt, dense, _ = evals[row]
        y_total[row] = ev
        y_psqt[row] = psqt
        y_dense[row] = dense

    c_total, *_ = np.linalg.lstsq(x, y_total, rcond=None)
    c_psqt, *_ = np.linalg.lstsq(x, y_psqt, rcond=None)
    c_dense, *_ = np.linalg.lstsq(x, y_dense, rcond=None)

    pred = x @ c_total
    ss_res = float(np.sum((y_total - pred) ** 2))
    ss_tot = float(np.sum((y_total - np.mean(y_total)) ** 2))
    r2 = 1.0 - ss_res / ss_tot

    lead_coef = float(c_total[1])
    return {
        "n": n,
        "mean": float(np.mean(y_total)),
        "per_material": lead_coef,
        "near": float(c_total[2] / lead_coef),
        "L": float(c_psqt[2] / lead_coef),
        "N": float(c_dense[2] / lead_coef),
        "enemy_near": float(c_total[3] / lead_coef),
        "ten_ply": float(-10.0 * c_total[4] / lead_coef),
        "r2": r2,
    }


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", required=True)
    parser.add_argument("--rules", default="JCSA")
    parser.add_argument("--eval-file", required=True)
    parser.add_argument("--audit-dir", default="data/audits/gen3-network-against-v2-6-0-2026-12-06")
    args = parser.parse_args()

    audit = pathlib.Path(args.audit_dir)
    positions = json.loads((audit / "positions.json").read_text())
    tl = json.loads((audit / "teacher-like-values.json").read_text())

    searched_cp_indices = [idx for idx, kind, _ in tl if kind == "cp" and positions[idx]["lead"] >= 3000]
    all_lead_indices = [idx for idx, p in enumerate(positions) if p["lead"] >= 3000]

    ev_searched = evaluate_positions(args.binary, args.rules, args.eval_file, positions, searched_cp_indices)
    res_searched = regress(positions, searched_cp_indices, ev_searched)

    ev_all = evaluate_positions(args.binary, args.rules, args.eval_file, positions, all_lead_indices)
    res_all = regress(positions, all_lead_indices, ev_all)

    print("searched_cp(lead>=3000):", json.dumps(res_searched, indent=2))
    print("all(lead>=3000):", json.dumps(res_all, indent=2))


if __name__ == "__main__":
    main()
