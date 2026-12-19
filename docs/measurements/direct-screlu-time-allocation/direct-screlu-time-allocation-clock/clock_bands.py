"""各局の時計を再構成し、対局開始直後の手と手数帯ごとの時間・深さ・停止理由を集計する。"""

import argparse
import json
import runpy
import statistics
import sys
from collections import Counter, defaultdict
from pathlib import Path

# 実行時の引数は対局記録のディレクトリと、対局実行器が確定したペア数。
REPO = Path(__file__).resolve().parents[4]

ADHOC = REPO / "docs/measurements/adhoc"
RECHECK = ADHOC / "direct-screlu-corrected-vs-v340-threads12/clockrecompute.py"


def describe(items):
    result = {"count": len(items), "missing": sum(r[0] is None for r in items)}
    if items:
        depth = [r[0] for r in items if r[0] is not None]
        if depth:
            result["mean_depth"] = statistics.mean(depth)
        result["think_ns"] = statistics.median(r[1] for r in items)
        result["max_think_ns"] = max(r[1] for r in items)
        result["remaining_ns"] = statistics.median(r[2] for r in items)
        result["stops"] = dict(Counter(r[3] for r in items))
    return result


def measure(folder, pairs):
    sys.path.insert(0, str(REPO / "scripts/match"))
    from clock_profile import PLY_BANDS, band_label, band_of, budgets

    manifest = json.loads((folder / "manifest.json").read_bytes())
    limit = manifest["candidate"]["limit"]
    if (
        limit != manifest["baseline"]["limit"]
        or limit["kind"] != "time"
        or limit["byoyomi_ms"]
        or manifest["concurrency"] != 10
        or manifest["ponder"]
        or manifest["rules_source"] != "lishogi"
        or manifest["max_ply"] != 4096
        or any(
            manifest["engine_threads"][role] != 1 or manifest["hash_mb"][role] != 256
            for role in ("candidate", "baseline")
        )
    ):
        raise ValueError(manifest)
    # 起動直後を比べる事前対局は1回で測る。逐次検定は延長する場合がある。
    runs = json.loads((folder / "invocations.json").read_bytes())
    summary = json.loads((folder / "summary.json").read_bytes())
    if not runs or summary["invocation_active"] or summary["interrupted"]:
        raise ValueError("incomplete run")
    if manifest["mode"]["kind"] == "elo" and (len(runs) != 1 or pairs != runs[0]["target_pairs"]):
        raise ValueError("expected one complete fixed-size run")
    groups = runpy.run_path(str(RECHECK))["collect"](folder, pairs)["rows"]
    roles = ("candidate", "baseline")
    increment = limit["increment_ms"] * budgets.NS_PER_MS
    startup = defaultdict(list)
    bands = defaultdict(list)
    totals = defaultdict(Counter)
    for number in range(1, pairs + 1):
        path = folder / "pairs" / f"{number:020}.json"
        pair = json.loads(path.read_bytes())
        category = "valid" if pair["category"] is not None else "discarded"
        if [g["candidate_color"] for g in pair["games"]] != ["black", "white"]:
            raise ValueError((number, "colors"))
        for index, game in enumerate(pair["games"]):
            if game["termination"]["kind"] not in ("adjudicated_win", "adjudicated_draw", "cutoff"):
                raise ValueError((number, index, game["termination"]))
            opening = len(pair["opening"]["moves"])
            left = {r: limit["base_ms"] * budgets.NS_PER_MS for r in roles}
            seen = set()
            for ply, turn in enumerate(game["turns"], opening):
                side = turn["side"]
                if side != ("black", "white")[ply % 2]:
                    raise ValueError((number, index, ply))
                role = roles[side != game["candidate_color"]]
                spent = turn["think_time_ns"]
                evaluation = turn["evaluation"]
                depth = None if evaluation is None else evaluation["depth"]
                item = (depth, spent, left[role], turn["stop_reason"])
                bands[category, role, band_of(ply)].append(item)
                if role not in seen:
                    # 再開の有無にかかわらず、先頭の10ペアの第1局だけを分ける。
                    first = number <= manifest["concurrency"] and index == 0
                    startup[category, role, first].append(item)
                    seen.add(role)
                left[role], late = budgets.advance_clock(left[role], spent, increment, 0)
                if late:
                    raise ValueError((number, index, ply, "late"))
                total = totals[category, role]
                total["moves"] += 1
                total["time_ns"] += spent
                if depth is not None:
                    total["depth_sum"] += depth
            for role in roles:
                totals[category, role]["end_ns"] += left[role]

    for key, group in groups.items():
        for role in roles:
            phases = group[role]
            overall = phases["all"]
            for field, value in totals[key, role].items():
                if overall[field] != value:
                    raise ValueError((key, role, field))
            phases["bands"] = {band_label(b): describe(bands[key, role, b]) for b in PLY_BANDS}
            if sum(b["count"] for b in phases["bands"].values()) != overall["moves"]:
                raise ValueError((key, role, "count"))
            first_group = startup[key, role, True]
            other = startup[key, role, False]
            if "first" not in phases or len(first_group) + len(other) != phases["first"]["moves"]:
                raise ValueError((key, role, "first"))
            phases["startup"] = describe(first_group)
            phases["later"] = describe(other)
    return groups


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    parser.add_argument("pairs", type=int)
    args = parser.parse_args()
    if args.pairs <= 0:
        parser.error("pairs must be positive")
    print(json.dumps(measure(args.folder, args.pairs), allow_nan=False))
