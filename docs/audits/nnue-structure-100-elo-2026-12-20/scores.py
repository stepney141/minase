"""先後を替えた2局を1標本として、監査で比べた対局の記録を再集計する。"""

import json
import math
import statistics
import sys
import tarfile
from pathlib import Path

ROOT = Path("data/matches")
INPUTS = {"nnue-replacement-features-stc": 116, "halfkp-retrain-stc": 87}
FIXED = {
    "nnue-architecture-revision-fixed-nodes": 200,
    "nnue-architecture-revision-init-fixed-nodes": 200,
    "nnue-archive-folded-vs-wide-kl-nodes20000": 400,
    "nnue-archive-four-buckets-vs-wide-kl-nodes20000": 400,
    "nnue-hidden16-vs-direct-128-nodes20000": 64,
    "nnue-gen3-mean-horse-vs-direct-128-nodes20000": 64,
    "nnue-archive-unadjusted-vs-jcsa30-v4-nodes20000": 200,
    "nnue-archive-unadjusted-vs-gen3-nodes20000": 200,
    "nnue-archive-corrected-vs-unadjusted-nodes20000": 200,
    "nnue-fit-correction-gen3-fitted-nodes20000": 200,
    "nnue-fit-correction-gen3-mean-horse-nodes20000": 200,
    "direct-screlu-residual-groups-5-vs-gen3-nodes20000": 200,
    "direct-screlu-residual-groups-5-vs-jcsa30-v4-nodes20000": 200,
    "direct-screlu-baseline-nets-fixed-stc": 200,
    "direct-screlu-combined-nets-fixed-stc": 200,
    "direct-screlu-mean-horse-vs-gen3-stc": 200,
    "direct-screlu-fixed-jf-vs-horse-integrated-round1-stc": 200,
}


def pairs(name):
    if name in INPUTS:
        with tarfile.open(ROOT / f"{name}.tar.zst", "r|zst") as archive:
            for member in archive:
                if Path(member.name).match("pairs/*.json"):
                    yield json.load(archive.extractfile(member))
    else:
        for path in sorted((ROOT / name / "pairs").glob("*.json")):
            yield json.loads(path.read_bytes())


def points(game):
    end = game["termination"]
    match end["kind"]:
        case "adjudicated_win" if end["winner"] in ("black", "white"):
            return 2 if end["winner"] == game["candidate_color"] else 0
        case "adjudicated_draw":
            return 1
        case "cutoff":
            return None
        case _:
            raise ValueError(end)


def elo(p):
    return 400 * math.log10(p / (1 - p))


def lower_bound(scores):
    # 全比較の両側を数える。打ち切りは下限を求める側の負けとしてある。
    threshold = 2 * (len(INPUTS) + len(FIXED)) / 0.05
    lo, hi = 0.0, 1.0
    for _ in range(60):
        q = (lo + hi) / 2
        if math.prod(1 + x - q for x in scores) >= threshold:
            lo = q
        else:
            hi = q
    return elo(lo)


def report(name, count):
    seen = set()
    complete, worst, reversed_worst = [], [], []
    results = [0, 0, 0]
    different = 0
    for pair in pairs(name):
        seen.add(pair["pair_number"])
        a, b = pair["games"]
        if (a["candidate_color"], b["candidate_color"]) != ("black", "white"):
            raise ValueError((name, pair["pair_number"]))
        u, v = a["turns"][0], b["turns"][0]
        if u["side"] != v["side"]:
            raise ValueError((name, pair["pair_number"]))
        different += u["response"]["usi"] != v["response"]["usi"]
        scores = [points(a), points(b)]
        category = None if None in scores else sum(scores)
        if category != pair["category"]:
            raise ValueError((name, pair["pair_number"], scores))
        # 入力の比較では基準側がA型なので、向きを反転する。
        if name in INPUTS:
            scores = [None if x is None else 2 - x for x in scores]
        worst.append(sum(x for x in scores if x is not None) / 4)
        reversed_worst.append(sum(2 - x for x in scores if x is not None) / 4)
        if category is not None:
            complete.append(sum(scores) / 4)
            for x in scores:
                results[x] += 1
    if seen != set(range(1, count + 1)) or len(worst) != count:
        raise ValueError((name, len(seen), len(worst)))
    freq = [complete.count(i / 4) for i in range(5)]
    p = statistics.mean(complete)
    interval = "na"
    if name not in INPUTS:
        margin = 1.96 * statistics.pstdev(complete) / math.sqrt(len(complete))
        interval = f"{elo(p - margin):+.1f} .. {elo(p + margin):+.1f}"
    sensitivity = f"{lower_bound(worst):+.1f} .. {-lower_bound(reversed_worst):+.1f}"
    if name == "halfkp-retrain-stc":
        print(
            f"7ペアをすべて2敗として加えた場合の下限 {lower_bound(worst + [0] * 7):+.1f} Elo",
            file=sys.stderr,
        )
    loss, draw, win = results
    print(
        name,
        f"{win}/{loss}/{draw}",
        freq,
        f"{p:.3%}",
        f"{elo(p):+.1f}",
        interval,
        sensitivity,
        f"{different}/{count}",
        f"{statistics.mean(worst):.3%}",
        sep="\t",
    )


print(
    "run\tW/L/D\tcounts\tscore\tElo\t95%\tsensitivity\tdifferent_first_move\tcutoffs_as_losses"
)
for run, n in (INPUTS | FIXED).items():
    report(run, n)
