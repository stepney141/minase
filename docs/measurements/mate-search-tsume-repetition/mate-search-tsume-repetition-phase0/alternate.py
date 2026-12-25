#!/usr/bin/env python3
"""同じ性能コアで基準と候補を交互に各5回測り、速度と最大常駐メモリを比較する。

compute taskset -c 0 python3 -B alternate.py M --problem kh31 --core 0 \
    --input problems.csv --base minase-base --candidate minase-cand \
    --referee-engine minase-base --eval-file net.bin --out out/alternate.json \
    --from search --to return

--from search は置換表を確保した後、--from request は確保前を起点とする。
--to return は --from search ではエンジンの total_us、--from request では
go mate の送信直前から checkmate の受信までを使う。
工程で終えるには両版の別worktreeに timing.patch を当ててビルドし、
例えば --from search --to shortest と指定する。エンジンは工程の確定時に自分で終了する。
標準のUSIで stop を送り返す方法では次の工程のメモリも含みうるため使わない。
工程を終点とする場合は、計時とは別に両版を同じ入力で完走させて返答を検証する。
診断ビルドは使わない。探索木を変えない変更では --same-tree を付ける。

1回分は各入力の時間の合計と最大常駐メモリの最大値。メモリはすべて起動から終点までの値。
採否（adopted_for_speed）は、時間の改善量が基準の幅を超え、かつ最大常駐メモリの悪化が基準の幅以内のときに真とする。
"""

from __future__ import annotations

import argparse
import os
from pathlib import Path
from statistics import median
from time import perf_counter_ns

from measure import (RSS_RE, collect, common_args, kv, parse_cores, selection, setup, sha256, usi,
                     write_json)
from verify import agreement, health, lost_stages, required_result, stable

ENDPOINTS = ("exists", "shortest", "main_line", "cooks")


def same_tree(row):
    state = stable(row)
    return (state["stats"], state["moves"], state["shortest"], state["cook"], state["stages"])


def gate(args, cfg, base, candidate):
    for b, c in zip(base, candidate, strict=True):
        failures = [*health(b, cfg), *health(c, cfg), *agreement(b, c),
                    *lost_stages(args.cond, b, c), *required_result(args.cond, c)]
        if args.same_tree and same_tree(b) != same_tree(c):
            failures.append("search statistics, stages or lines differ")
        if failures:
            raise ValueError(f"{b['id']}: {', '.join(failures)}")


def metrics(rounds, name):
    values = [r[name] for r in rounds]
    return dict(median=median(values), min=min(values), max=max(values))


def verdict(base, candidate):
    report = {}
    for key in ("elapsed_us", "max_rss_kib"):
        b, c = base[key], candidate[key]
        improvement = b["median"] - c["median"]
        spread = b["max"] - b["min"]
        report[key] = dict(improvement=improvement, baseline_spread=spread,
                           improves=improvement > spread, within_spread=improvement >= -spread)
    adopts = report["elapsed_us"]["improves"] and report["max_rss_kib"]["within_spread"]
    return report, adopts


def summarize(rows):
    return dict(elapsed_us=sum(r["elapsed_us"] for r in rows),
                max_rss_kib=max(r["max_rss_kib"] for r in rows), records=rows)


def full_run(args, cfg, modes, env):
    return [r for size, items in modes for r in collect(args, cfg, size, items, fresh=True, env=env)]


def full_metrics(args, rows):
    duration = (lambda r: r["stats"]["total_us"]) if args.start == "search" else (lambda r: r["wall_us"])
    if any(r["error"] for r in rows):
        raise ValueError("a selected problem did not start searching")
    return summarize([dict(id=r["id"], hash_mib=r["hash_mib"], elapsed_us=duration(r),
                           max_rss_kib=r["max_rss_kib"], stages=r["stages"], visits=r["stats"]["visits"])
                      for r in rows])


def measure_endpoint(args, cfg, size, item, env, expected):
    stages = {s["name"]: s for s in expected["stages"]}
    if args.end not in stages or (args.start in ENDPOINTS and args.start not in stages):
        raise ValueError(f"{item.id}: verification run did not reach the chosen interval")
    env = dict(env, MSDG_TIMING_END=args.end)
    with usi(args.engine, args.cores[0], args.out.parent, rss=True, env=env) as (engine, rss_path):
        setup(engine, item.rules, cfg, size, args.eval_file, False)
        engine.position(item)
        started = perf_counter_ns()
        engine.send(f"go mate {cfg.budget}")
        for line in engine.proc.stdout:
            if line.startswith(("checkmate ", "info string error:", "error")):
                raise ValueError(f"{item.id}: engine returned before {args.end} (was timing.patch applied?): {line.strip()}")
        wall_us = (perf_counter_ns() - started) // 1000
        if engine.proc.wait(timeout=60) != 0:
            raise RuntimeError(f"{item.id}: endpoint process failed: {engine.new_stderr()}")
        rss = RSS_RE.search(rss_path.read_text(encoding="utf-8"))
        timed = [kv(line.removeprefix("msdg-timing ")) for line in engine.new_stderr().splitlines()
                 if line.startswith("msdg-timing ")]
    if rss is None or not timed or timed[-1]["name"] != args.end:
        raise ValueError(f"{item.id}: missing timing endpoint or RSS")
    end = timed[-1]
    if end["plies"] != stages[args.end]["plies"]:
        raise ValueError(f"{item.id}: endpoint plies differ from verified run")
    if args.same_tree and end["visits"] != stages[args.end]["visits"]:
        raise ValueError(f"{item.id}: endpoint visits differ from verified run")
    if args.start == "search":
        elapsed = end["search_us"]
    elif args.start == "request":
        elapsed = end["request_us"]
    else:
        starts = [t for t in timed[:-1] if t["name"] == args.start]
        if len(starts) != 1:
            raise ValueError(f"{item.id}: missing or repeated start stage {args.start}")
        elapsed = end["request_us"] - starts[0]["request_us"]
    return dict(id=item.id, hash_mib=size, elapsed_us=elapsed, max_rss_kib=int(rss[1]),
                stages=timed, wall_us=wall_us, visits=end["visits"])


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    common_args(parser)
    parser.add_argument("--base", type=Path, required=True)
    parser.add_argument("--candidate", type=Path, required=True)
    parser.add_argument("--core", required=True, type=parse_cores)
    parser.add_argument("--from", dest="start", choices=("request", "search", *ENDPOINTS), required=True)
    parser.add_argument("--to", dest="end", choices=(*ENDPOINTS, "return"), required=True)
    parser.add_argument("--same-tree", action="store_true")
    parser.add_argument("--base-replay", required=True, choices=("input", "diagram"))
    parser.add_argument("--candidate-replay", required=True, choices=("input", "diagram"))
    args = parser.parse_args()
    replays = dict(base=args.base_replay, candidate=args.candidate_replay)
    if len(args.core) != 1 or not 0 <= args.core[0] <= 7:
        parser.error("select one performance core (0–7)")
    args.cores = args.core
    os.sched_setaffinity(0, args.cores)
    order = ("request", "search", *ENDPOINTS, "return")
    if order.index(args.start) >= order.index(args.end) or (args.end == "return" and args.start in ENDPOINTS):
        parser.error("a stage start requires a later stage endpoint; return starts at search or request")
    cfg, modes = selection(args)
    if args.cond == "diag" or (args.end != "return" and cfg.goal == "any") or (args.end == "cooks" and cfg.goal != "shortest_and_cooks"):
        parser.error("the requested endpoint is not available for this condition")
    if args.out.exists():
        parser.error(f"output already exists: {args.out}")
    args.out.parent.mkdir(parents=True, exist_ok=True)
    env = {k: v for k, v in os.environ.items() if k not in ("MSDG_DIAG", "MSDG_TIMING_END")}
    binaries = dict(base=args.base, candidate=args.candidate)
    preflight = {}
    if args.end != "return":
        for name, args.engine in binaries.items():
            args.replay = replays[name]
            preflight[name] = full_run(args, cfg, modes, env)
        gate(args, cfg, preflight["base"], preflight["candidate"])
    rounds = {name: [] for name in binaries}
    for round_index in range(5):
        actual = {}
        for name, args.engine in binaries.items():
            args.replay = replays[name]
            if args.end == "return":
                actual[name] = full_run(args, cfg, modes, env)
                sample = full_metrics(args, actual[name])
            else:
                baseline = {(r["hash_mib"], r["id"]): r for r in preflight[name]}
                sample = summarize([measure_endpoint(args, cfg, size, item, env, baseline[size, item.id])
                                    for size, items in modes for item in items])
            rounds[name].append(dict(round=round_index + 1, **sample))
        if args.end == "return":
            gate(args, cfg, actual["base"], actual["candidate"])
    summary = {name: {key: metrics(samples, key) for key in ("elapsed_us", "max_rss_kib")}
               for name, samples in rounds.items()}
    decision, adopts = verdict(summary["base"], summary["candidate"])
    observed = all(r["elapsed_us"] > 0 for samples in rounds.values() for r in samples)
    checksums = {name: sha256(path) for name, path in binaries.items()}
    checksums.update({key: sha256(getattr(args, key)) for key in ("input", "eval_file", "referee_engine")})
    write_json(args.out, dict(condition=args.cond, goal=cfg.goal, budget=cfg.budget,
                              core=args.core[0], start=args.start, end=args.end, replay=replays,
                              sha256=checksums,
                              rounds=rounds, summary=summary, decision=decision,
                              interval_observed=observed, adopted_for_speed=observed and adopts))
    print(args.out)


if __name__ == "__main__":
    main()
