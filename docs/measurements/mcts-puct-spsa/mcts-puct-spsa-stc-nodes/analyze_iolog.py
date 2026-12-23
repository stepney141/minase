#!/usr/bin/env python3
"""20ペアSTC対局のpairs記録と--io-logから、1手のシミュレーション回数の中央値N・分位点・引き分け局数・非1点ペア数を集計する。"""

from __future__ import annotations

import argparse
from decimal import Decimal, ROUND_HALF_UP
import json
from pathlib import Path

import numpy as np


def round_half_up(val: float) -> int:
    return int(Decimal(str(val)).quantize(Decimal("1"), rounding=ROUND_HALF_UP))


def parse_iolog_file(path: Path) -> list[dict]:
    """1つの--io-logファイルを読み、usinewgame区切りまたは単一セッションのgoごとのnodes列を返す。"""
    lines = path.read_text(encoding="utf-8", errors="replace").splitlines()
    has_go = False
    turns = []
    current_pos_moves: list[str] = []
    in_go = False
    last_nodes: int | None = None

    for raw in lines:
        # <elapsed_ms> <dir> <payload>
        parts = raw.split(" ", 2)
        if len(parts) < 3:
            continue
        direction = parts[1]
        payload = parts[2].rstrip("\r")

        if direction == ">":
            stripped = payload.strip()
            if stripped.startswith("position "):
                tokens = stripped.split()
                if "moves" in tokens:
                    idx = tokens.index("moves")
                    current_pos_moves = tokens[idx + 1 :]
                else:
                    current_pos_moves = []
            elif stripped == "go" or stripped.startswith("go "):
                if in_go:
                    raise ValueError(f"nested go without bestmove in {path}")
                has_go = True
                in_go = True
                last_nodes = None
        elif direction == "<" and in_go:
            tokens = payload.split()
            if not tokens:
                continue
            if tokens[0] == "info":
                if len(tokens) >= 2 and tokens[1] == "string":
                    continue
                if "nodes" in tokens:
                    n_idx = tokens.index("nodes")
                    if n_idx + 1 >= len(tokens):
                        raise ValueError(f"malformed nodes token in {path}: {payload}")
                    last_nodes = int(tokens[n_idx + 1])
            elif tokens[0] == "bestmove":
                bm = tokens[1] if len(tokens) >= 2 else ""
                turns.append(
                    {
                        "position_moves": list(current_pos_moves),
                        "nodes": last_nodes,
                        "bestmove": bm,
                    }
                )
                in_go = False
                last_nodes = None

    if not has_go:
        return []
    return [{"path": str(path), "turns": turns, "unclosed_go": in_go}]


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--run-dir", type=Path, required=True)
    parser.add_argument("--iolog-dir", type=Path, required=True)
    parser.add_argument("--report-json", type=Path, required=False)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()

    manifest = json.loads((args.run_dir / "manifest.json").read_text(encoding="utf-8"))
    summary = json.loads((args.run_dir / "summary.json").read_text(encoding="utf-8"))
    pair_files = sorted((args.run_dir / "pairs").glob("*.json"))
    if not pair_files:
        raise ValueError(f"no pair files in {args.run_dir / 'pairs'}")

    # 1. --io-log の全ファイルを解析し、各手番の (side, tuple(position_moves)) -> nodes 辞書を作る
    log_files = sorted(args.iolog_dir.glob("*.log"))
    probe_log_count = 0
    game_log_sessions = []
    for lf in log_files:
        parsed = parse_iolog_file(lf)
        if not parsed:
            probe_log_count += 1
        else:
            game_log_sessions.extend(parsed)

    # 各セッションは1対局の片側エンジン起動に対応する。(全局面履歴, bestmove) の完全列で索引化する
    sessions_by_sig: dict[tuple[tuple[tuple[str, ...], str], ...], list[dict]] = {}
    for sess in game_log_sessions:
        if sess["unclosed_go"]:
            continue
        sig = tuple((tuple(t["position_moves"]), t["bestmove"]) for t in sess["turns"])
        sessions_by_sig.setdefault(sig, []).append(sess)

    # 2. pairs/*.json を走査し、正常終了局の全手番の nodes をセッション単位で厳密照合して集める
    total_pairs = 0
    valid_pairs = 0
    discarded_pairs = 0
    pentanomial = [0, 0, 0, 0, 0]
    non_one_point_pairs = 0
    total_games = 0
    normal_games = 0
    abnormal_games = 0
    draw_games = 0
    termination_counts: dict[str, int] = {}
    normal_nodes: list[int] = []
    per_game_ply_counts: list[int] = []

    for pf in pair_files:
        pair = json.loads(pf.read_text(encoding="utf-8"))
        total_pairs += 1
        cat = pair["category"]
        if cat is None:
            discarded_pairs += 1
        else:
            valid_pairs += 1
            pentanomial[int(cat)] += 1
            if int(cat) != 2:
                non_one_point_pairs += 1

        opening_moves = list(pair["opening"]["moves"])
        for g_idx, game in enumerate(pair["games"]):
            total_games += 1
            term_kind = game["termination"]["kind"]
            termination_counts[term_kind] = termination_counts.get(term_kind, 0) + 1
            if term_kind == "adjudicated_draw":
                draw_games += 1

            is_abnormal = term_kind == "forfeit"
            if is_abnormal:
                abnormal_games += 1
                continue
            normal_games += 1
            per_game_ply_counts.append(len(game["turns"]))

            cur_moves = list(opening_moves)
            side_expected: dict[str, list[tuple[tuple[str, ...], str]]] = {
                "black": [],
                "white": [],
            }
            for turn in game["turns"]:
                resp = turn["response"]
                bm = "resign" if resp["kind"] == "resigned" else resp["usi"]
                side_expected[turn["side"]].append((tuple(cur_moves), bm))
                if resp["kind"] == "move":
                    cur_moves.append(resp["usi"])

            for side in ("black", "white"):
                seq = side_expected[side]
                if not seq:
                    continue
                sig = tuple(seq)
                matched_list = sessions_by_sig.get(sig)
                if not matched_list:
                    raise ValueError(
                        f"missing io-log session for pair {pair['pair_number']} game {g_idx} side {side}"
                    )
                sess = matched_list.pop(0)
                for t_idx, t in enumerate(sess["turns"]):
                    if t["nodes"] is None:
                        raise ValueError(
                            f"missing nodes line in normal game: pair {pair['pair_number']} game {g_idx} side {side} turn {t_idx}"
                        )
                    normal_nodes.append(t["nodes"])

    if not normal_nodes:
        raise ValueError("no normal game turns collected")

    arr = np.array(normal_nodes, dtype=np.float64)
    q10, q25, q50, q75, q90 = np.percentile(arr, [10, 25, 50, 75, 90])
    n_median = round_half_up(float(q50))
    if n_median < 1:
        raise ValueError(f"rounded median N must be >= 1, got {n_median}")
    n_ltc = round_half_up(2.5 * n_median)

    report_data = None
    if args.report_json and args.report_json.exists():
        report_data = json.loads(args.report_json.read_text(encoding="utf-8"))

    result = {
        "seed": manifest["seed"],
        "canonical_rules": manifest["canonical_rules"],
        "candidate_network_sha256": manifest.get("candidate", {}).get("network_sha256"),
        "baseline_network_sha256": manifest.get("baseline", {}).get("network_sha256"),
        "active_wall_time_sec": summary["active_wall_time_ns"] / 1e9,
        "iolog_files": {
            "total": len(log_files),
            "probe_logs": probe_log_count,
            "game_logs": len(game_log_sessions),
        },
        "pairs": {
            "total_pairs": total_pairs,
            "valid_pairs": valid_pairs,
            "discarded_pairs": discarded_pairs,
            "pentanomial": pentanomial,
            "non_one_point_pairs": non_one_point_pairs,
        },
        "games": {
            "total_games": total_games,
            "normal_games": normal_games,
            "abnormal_games": abnormal_games,
            "draw_games": draw_games,
            "all_40_draws": (total_games == 40 and draw_games == 40),
            "termination_counts": termination_counts,
            "normal_game_turns_mean": float(np.mean(per_game_ply_counts)),
            "normal_game_turns_p50": float(np.median(per_game_ply_counts)),
        },
        "simulations_per_move": {
            "count": len(normal_nodes),
            "mean": float(arr.mean()),
            "min": int(arr.min()),
            "p10": float(q10),
            "p25": float(q25),
            "p50_raw": float(q50),
            "p75": float(q75),
            "p90": float(q90),
            "max": int(arr.max()),
            "N_rounded": n_median,
            "N_ltc_2_5x_rounded": n_ltc,
        },
        "match_report": report_data,
    }

    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(result, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(result, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
