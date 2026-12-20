"""相手2種類と補正の有無を組み合わせた4対戦を、開始手順ごとに対応させる。"""

import json
from pathlib import Path

import numpy as np

NETS = {
    "nnue-archive-unadjusted": "d45c5cb256bf20f9aa9c5357154eed5296e88c820f2f96edd00423cfdb505264",
    "direct-screlu-residual-groups-5": "546d2085eeadd7bf54f4e2d3dbe777cdbf6e77698ce3187377b17a2cf3f483c7",
    "gen3": "415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9",
    "jcsa30-v4": "3d456c9a5cf227c9d3fcb26472e96f2994c0656fa3e7e3f6c1f588ad6514e679",
}
COMMIT = "e057548780ba86738fd1c25bcd67ab24b49b7430"


def matches(ours, opponent):
    name = f"{ours}-vs-{opponent}-nodes20000"
    root = Path("data/matches", name)
    info = json.loads((root / "manifest.json").read_bytes())
    if info["rules_source"] != "lishogi" or info["mode"]["kind"] != "elo":
        raise ValueError(name)
    for side, net in [("candidate", ours), ("baseline", opponent)]:
        engine = info[side]
        if engine["identity"]["hash"] != COMMIT or engine["limit"]["nodes"] != 20000:
            raise ValueError(name)
        if engine["network_sha256"] != NETS[net]:
            raise ValueError(name)
    data = []
    for i in range(1, 201):
        pair = json.loads((root / "pairs" / f"{i:020d}.json").read_bytes())
        seeds = [
            (g["candidate_color"], g["candidate_seed"], g["baseline_seed"])
            for g in pair["games"]
        ]
        data.append(((pair["opening"], seeds), pair["category"]))
    return data


def contrast(scores):
    ug, hg, uj, hj = np.moveaxis(scores, -1, 0)
    g, j = hg - ug, hj - uj
    return np.array([g, j, j - g]) * 100


series = [
    matches(ours, opp)
    for opp in ("gen3", "jcsa30-v4")
    for ours in ("nnue-archive-unadjusted", "direct-screlu-residual-groups-5")
]
rows = []
for group in zip(*series, strict=True):
    if any(key != group[0][0] for key, _ in group):
        raise ValueError("開始手順か先後・乱数の種が一致しない")
    if all(score is not None for _, score in group):
        rows.append([score / 4 for _, score in group])

scores = np.array(rows)
print("N, UG, HG, UJ, HJ", len(rows), scores.mean(axis=0))
print("G, J, J-G", contrast(scores.mean(axis=0)))
rng = np.random.default_rng(20261220)
replicates = []
for _ in range(100):
    indices = rng.integers(len(rows), size=(1000, len(rows)))
    replicates.append(contrast(scores[indices].mean(axis=1)))
sample = np.concatenate(replicates, axis=1)
print("95% individual", np.quantile(sample, [0.025, 0.975], axis=1))
print("95% Bonferroni", np.quantile(sample, [0.025 / 3, 1 - 0.025 / 3], axis=1))
