"""Pool move statistics over all nonterminal moves in the three diagnostics."""
import json
from math import fsum, sqrt
from pathlib import Path
import sys


def pool(rows, which):
    items = [row[which] for row in rows if row["matched_count"] > 0]
    n = sum(x["count"] for x in items)
    if n != sum(r["matched_count"] for r in rows):
        raise ValueError("inconsistent move count")
    mean = fsum(x["count"] * x["mean_cp"] for x in items) / n
    var = fsum(x["count"] * (x["std_cp"]**2 + (x["mean_cp"]-mean)**2) for x in items) / n
    mae = fsum(x["count"] * x["mean_absolute_cp"] for x in items) / n
    return n, mean, sqrt(var), mae, max(x["max_absolute_cp"] for x in items)


def main(folder):
    dist = json.loads((folder / "distribution.json").read_text())
    ref = None
    for pair in dist["pairs"]:
        name = pair["name"]
        print(name, pair["sample_count"], pair["candidate_statistics"]["std_cp"],
              pair["regression_slope"], pair["pearson_correlation"])
        result = json.loads((folder / f"moves-{name}.json").read_text())
        if (result["candidate_only_count"] or result["baseline_only_count"] or
                result["standard_deviation_ddof"] or "error" in result):
            raise ValueError(name)
        rows = result["by_position"]
        check = [(r["index"], r["matched_count"], r["baseline"]) for r in rows]
        if ref is None:
            ref = check
        if (ref != check or result["net"] != pair["candidate"] or result["base"] != pair["baseline"]
                or {**result["positions"], "record_count": dist["population_count"]} != dist["input_files"][0]
                or len(rows) != result["position_count"]):
            raise ValueError("inconsistent inputs")
        print("positions", len(rows), "terminal", result["terminal_count"])
        for kind in ("baseline", "candidate", "candidate_minus_baseline", "candidate_minus_baseline_pst"):
            print(kind, *pool(rows, kind))


if __name__ == "__main__":
    main(Path(sys.argv[1]))
