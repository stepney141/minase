#!/usr/bin/env python3
"""「摩天楼」の作意上の別の王手を1つ指した局面から、受け方の各応手の後を目標anyの詰み探索にかける（診断用）。

作意を第(ply-1)手まで進め、別の王手を指し、受け方の合法手ごとに `go mate` を実行する。
まず小さい予算で1手詰（王手放置）の応手を除き、残った応手を本予算で調べる。
どれか1つの応手で検証済みの不詰が返れば、その別の王手は手数無制限で反証できたことになる。
"""

import argparse
import csv
import json
import subprocess
import sys
import time

p = argparse.ArgumentParser()
p.add_argument("--engine", required=True)
p.add_argument("--core", required=True)
p.add_argument("--hash", type=int, default=256)
p.add_argument("--nodes", type=int, required=True)
p.add_argument("--puzzle", required=True)
p.add_argument("--lower-csv", required=True)
p.add_argument("--matenro-json", required=True)
p.add_argument("--eval-file", required=True)
p.add_argument("--plies", required=True, help="comma separated plies of the deviating check")
p.add_argument("--only-unresolved", action="store_true")
p.add_argument("--out-json", required=True)
args = p.parse_args()

sfen = json.load(open(args.matenro_json))["sfen"]
lines = open(args.puzzle).read().split()
start = lines.index("3257") + 1
raw = lines[start : start + 3257]


def sq(file: int, rank: int) -> str:
    return f"{file}{'abcdefghijkl'[rank - 1]}"


def main_move(text: str) -> str:
    promo = text.endswith("+")
    t = text.rstrip("+")
    return sq(int(t[0:2]), int(t[2:4])) + sq(int(t[4:6]), int(t[6:8])) + ("+" if promo else "")


def num_sq(n: int) -> str:
    return sq(n // 12 + 1, n % 12 + 1)


main = [main_move(t) for t in raw]
targets = []
wanted = [int(x) for x in args.plies.split(",")]
for row in csv.DictReader(open(args.lower_csv)):
    ply = int(row["ply"])
    if ply not in wanted:
        continue
    f, t, mid, promo = (int(x) for x in row["move"].split(","))
    need = 3258 - ply
    ex = row["excluded_including_first"]
    unresolved = ex != "inf" and int(ex) < need
    if args.only_unresolved and not unresolved:
        continue
    mv = num_sq(f) + (num_sq(mid) if mid != 144 else "") + num_sq(t) + ("+" if promo else "")
    targets.append({"ply": ply, "alt": mv, "prior_excluded": ex, "prior_states": int(row["states"]), "unresolved": unresolved})
targets.sort(key=lambda r: (wanted.index(r["ply"]), r["alt"]))


def run(moves: list[str], go: str, query_moves: bool = False):
    proc = subprocess.Popen(
        ["taskset", "-c", args.core, args.engine, "--protocol", "usi"],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
        text=True,
        bufsize=1,
    )

    def send(s: str) -> None:
        proc.stdin.write(s + "\n")
        proc.stdin.flush()

    def until(prefix: str) -> list[str]:
        out = []
        while True:
            line = proc.stdout.readline()
            if not line:
                sys.exit(f"engine exited: {moves[-3:]}")
            line = line.rstrip()
            out.append(line)
            if line == prefix or line.startswith(prefix + " "):
                return out

    send("usi")
    until("usiok")
    send("setoption name RuleSet value JCSA")
    send("setoption name USI_Hash value 1")
    send(f"setoption name EvalFile value {args.eval_file}")
    send("setoption name MateGoal value any")
    send("isready")
    until("readyok")
    send(f"setoption name USI_Hash value {args.hash}")
    send("usinewgame")
    send(f"position sfen {sfen} moves {' '.join(moves)}")
    if query_moves:
        send("moves")
        legal = until("moves")[-1].split()[1:]
        send("quit")
        proc.wait(timeout=30)
        return legal
    send(go)
    out = until("checkmate")
    send("quit")
    proc.wait(timeout=30)
    stats = next(line for line in out if line.startswith("info string mate-stats"))
    kv = dict(tok.split("=", 1) for tok in stats.split()[3:])
    return kv, out[-1].split()[1:3]


results = []
for tgt in targets:
    prefix = main[: tgt["ply"] - 1] + [tgt["alt"]]
    replies = run(prefix, "", query_moves=True)
    survivors = []
    for r in replies:
        kv, _ = run(prefix + [r], "go mate infinite nodes 2000")
        if kv.get("verified") != "mate":
            survivors.append((r, kv))
    tgt["legal_replies"] = len(replies)
    tgt["replies"] = []
    t0 = time.monotonic()
    for r, quick in survivors:
        if quick.get("verified") == "nomate":
            kv = quick
        else:
            kv, _ = run(prefix + [r], f"go mate infinite nodes {args.nodes}")
        rec = {"reply": r, **{k: kv.get(k) for k in ("verified", "core", "verification", "reason", "visits", "nodes", "verifier_positions", "store_failures", "reuses", "total_us", "error")}}
        tgt["replies"].append(rec)
        print(f"[{time.strftime('%H:%M:%S')}] ply={tgt['ply']} alt={tgt['alt']} prior={tgt['prior_excluded']}/{tgt['prior_states']} reply={r} {rec['verified']} reason={rec['reason']} visits={rec['visits']} vpos={rec['verifier_positions']}", flush=True)
        if kv.get("verified") == "nomate":
            break
    tgt["refuted_unbounded"] = any(x["verified"] == "nomate" for x in tgt["replies"])
    tgt["wall_s"] = time.monotonic() - t0
    results.append(tgt)
    json.dump(results, open(args.out_json, "w"), ensure_ascii=False, indent=1)
print("done")
