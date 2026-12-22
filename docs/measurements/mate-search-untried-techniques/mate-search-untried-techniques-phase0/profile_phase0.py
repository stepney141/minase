#!/usr/bin/env python3
"""フェーズ0のperf計測: 攻め方節点での着手生成・王手判定（候補4）と検証器の候補照会（候補10a）の時間を測る。

使い方:
  compute taskset -c 6 python3 -B profile_phase0.py run \
    --engine /path/to/minase-fp --matenro /path/to/matenro.json \
    --problems /path/to/problems.csv --eval-file /path/to/net.bin \
    --raw /path/to/raw --output /path/to/out
"""

from __future__ import annotations

import argparse
from collections import Counter
import csv
from functools import lru_cache
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile

PERIOD = 8_000_009
EVENT = f"cpu_core/cycles,period={PERIOD}/u:"
SAMPLE = re.compile(r"^ *(\d+) " + re.escape(EVENT) + r" *(.*)$")
FRAME = re.compile(r"^([\da-f]+) (.*) \((.*?)(?:\+0x([\da-f]+))?\)$")
CLASSIC_FIVE = ("kh26", "kh31", "kh37", "kh62", "sm48")


def cases(matenro_path: Path, problems_path: Path):
    matenro = json.loads(matenro_path.read_text(encoding="utf-8"))["sfen"]
    yield "matenro_any", matenro, "any", 256, "infinite"
    with problems_path.open(encoding="utf-8", newline="") as f:
        positions = {row["id"]: row["sfen"] for row in csv.DictReader(f)}
    for name in CLASSIC_FIVE:
        yield name, positions[name], "shortest_and_cooks", 1024, "infinite nodes 60000000"


def run_usi(command, stderr, eval_file: Path, sfen: str, goal: str, hash_mib: int, budget: str):
    with subprocess.Popen(
        command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=stderr, text=True
    ) as proc:
        try:
            def send(*lines):
                proc.stdin.write("\n".join(lines) + "\n")
                proc.stdin.flush()

            def receive(prefix):
                for line in proc.stdout:
                    line = line.strip()
                    if line.startswith(("info string error:", "error")):
                        raise RuntimeError(f"USI error: {line}")
                    yield line
                    if line == prefix or line.startswith(prefix + " "):
                        return
                raise RuntimeError(f"USI ended before {prefix}")

            send("usi")
            for _ in receive("usiok"):
                pass
            send(
                "setoption name RuleSet value JCSA",
                "setoption name Threads value 1",
                "setoption name USI_Hash value 1",
                f"setoption name EvalFile value {eval_file}",
                f"setoption name MateGoal value {goal}",
                "isready",
            )
            for _ in receive("readyok"):
                pass
            send(
                f"setoption name USI_Hash value {hash_mib}",
                "usinewgame",
                f"position sfen {sfen}",
                f"go mate {budget}",
            )
            stats = None
            terminal = None
            moves = 0
            digest = ""
            for line in receive("checkmate"):
                if line.startswith("info string mate-stats "):
                    stats = dict(word.split("=", 1) for word in line.split()[3:])
                if line == "checkmate" or line.startswith("checkmate "):
                    result = line.split()[1:]
                    terminal = (
                        result[0]
                        if result in (["nomate"], ["timeout"], ["notimplemented"])
                        else "mate"
                    )
                    moves = len(result) if terminal == "mate" else 0
                    digest = hashlib.sha256(line.encode()).hexdigest()
            send("quit")
            if proc.wait(timeout=60) != 0 or stats is None or "visits" not in stats:
                raise RuntimeError("Failed USI run")
            return {
                "visits": int(stats["visits"]),
                "nodes": int(stats["nodes"]),
                "verifier_positions": int(stats["verifier_positions"]),
                "total_us": int(stats["total_us"]),
                "checkmate": terminal,
                "moves": moves,
                "checkmate_sha256": digest,
            }
        finally:
            if proc.poll() is None:
                proc.kill()


def call(command, **kwargs):
    return subprocess.run(
        command,
        check=True,
        text=True,
        env=os.environ | {"DEBUGINFOD_URLS": "", "LC_ALL": "C"},
        **kwargs,
    ).stdout


def parse_frame(line: str):
    match = FRAME.fullmatch(line.strip())
    if match is None:
        raise ValueError(f"Unrecognized frame: {line!r}")
    _, name, dso, offset = match.groups()
    return name, dso, int(offset, 16) if offset is not None else None


def load_samples(data: Path):
    command = [
        "perf", "script", "-i", str(data), "--no-inline", "-F", "tid,event,ip,sym,dso,dsoff"
    ]
    samples = []
    text = call(command, stdout=subprocess.PIPE).strip()
    if not text:
        return samples
    for block in text.split("\n\n"):
        rows = block.splitlines()
        match = SAMPLE.fullmatch(rows[0])
        if match is None or match[2]:
            raise ValueError(f"Unrecognized sample header: {rows[0]!r}")
        samples.append((int(match[1]), tuple(map(parse_frame, rows[1:]))))
    return samples


@lru_cache(maxsize=None)
def executable_segments(engine: str):
    segments = []
    for line in call(["readelf", "-lW", engine], stdout=subprocess.PIPE).splitlines():
        fields = line.split()
        if fields and fields[0] == "LOAD" and "E" in fields[6:-1]:
            start, virtual, _, size = (int(value, 16) for value in fields[1:5])
            segments.append((start, start + size, virtual - start))
    return segments


def symbolize_offsets(engine: str, offsets: set[int]):
    if not offsets:
        return {}
    segments = executable_segments(engine)
    addresses = {}
    for offset in sorted(offsets):
        for start, end, delta in segments:
            if start <= offset < end:
                addresses[offset] = f"0x{offset + delta:x}"
                break
    text = call(
        ["llvm-symbolizer", f"--obj={engine}", "--inlines", "--output-style=JSON"],
        input="".join(address + "\n" for address in addresses.values()),
        stdout=subprocess.PIPE,
    )
    result = {}
    for offset, line in zip(addresses, text.splitlines(), strict=True):
        rec = json.loads(line)
        if int(rec["Address"], 16) != int(addresses[offset], 16):
            raise ValueError(f"Unmatched address: {offset:x}")
        result[offset] = tuple(
            (frame["FunctionName"], Path(frame["FileName"]).name, frame["Line"])
            for frame in rec["Symbol"]
            if frame["FunctionName"] != "??"
        )
    return result


@lru_cache(maxsize=None)
def frame_tags(frame: tuple[str, str, int]) -> frozenset[str]:
    name, file, line = frame
    tags = set()
    if name.startswith("<minase::search::mate::MateSolver>::solve_with_callbacks"):
        tags.add("scope")
    if (
        name.startswith(
            (
                "<minase::search::mate::tt::Table>",
                "<minase::search::mate::reuse::ReuseTable>",
                "<minase::search::mate::lower_bound::LowerBoundTable>",
            )
        )
        and any(f">::{op}" in name for op in ("advance", "clear", "new"))
    ):
        tags.add("clear")

    is_advice = (
        name.startswith("<minase::search::mate::dfpn::Dfpn as ")
        and "::Advice>::lookup" in name
    )
    if is_advice:
        tags.add("verifier")
        tags.add("advice_lookup")
    elif (
        (name.startswith("<minase::search::mate::dfpn::Dfpn>") and ">::search" in name)
        or name.startswith("<minase::search::mate::dfpn::Tree<")
        or name.startswith("<minase::search::mate::dfpn::Frame>")
        or name.startswith("minase::search::mate::dfpn::defense::")
    ):
        tags.add("dfpn")
    elif name.startswith(
        (
            "minase::search::mate::verifier::verify",
            "<minase::search::mate::verifier::Tree>",
            "<minase::search::mate::verifier::Frame>",
            "<minase::search::mate::verifier::UpperBound>",
        )
    ):
        tags.add("verifier")

    if name.startswith("minase::search::mate::dfpn::defense::"):
        tags.add("dfpn_defense_gen")
    if ">::can_capture_defending_royals" in name:
        tags.add("dfpn_def_royal_probe")

    if (
        name.startswith(
            (
                "<minase_core::movegen::MoveGenerator>::generate_moves",
                "minase_core::movegen::generate::",
                "minase_core::movegen::expand::",
                "minase::search::alphabeta::royal::captures_last_royal",
            )
        )
    ):
        tags.add("movegen_or_royal_cap")

    if (
        name.startswith(
            (
                "<minase_core::movegen::gives_check::CheckContext>::gives_check",
                "<minase_core::position::Position>::gives_check",
                "minase_core::movegen::gives_check::",
            )
        )
    ):
        tags.add("gives_check")

    if (
        name.startswith("<minase::search::mate::dfpn::Tree<")
        and ">::expand" in name
        and file == "dfpn.rs"
    ):
        if 494 <= line <= 500:
            tags.add("dfpn_atk_gen_site")
        if 531 <= line <= 533:
            tags.add("dfpn_atk_check_site")

    if (
        name.startswith("<minase::search::mate::verifier::Frame>::next")
        and file == "verifier.rs"
        and 591 <= line <= 608
    ):
        tags.add("verifier_known_block")
    if (
        "<minase::search::mate::verifier::Frame>::select_disproof_line_move" in name
        and file == "verifier.rs"
    ):
        tags.add("verifier_disproof_line_select")

    return frozenset(tags)


def analyze_case(raw_dir: Path, engine: Path, output_dir: Path, name: str):
    data = raw_dir / f"{name}.perf.data"
    report_path = output_dir / f"{name}.perf-report.txt"
    with report_path.open("w", encoding="utf-8") as stream:
        call(
            [
                "perf", "report", "-i", str(data), "--stdio", "--no-inline",
                "--children", "-g", "none", "--sort", "dso,symbol",
            ],
            stdout=stream,
        )
    lost = None
    for line in report_path.read_text(encoding="utf-8").splitlines():
        if line.startswith("# Total Lost Samples:"):
            lost = int(line.partition(":")[2])
            break
    if lost is None:
        raise ValueError(f"No sample loss metadata in {report_path}")

    samples = load_samples(data)
    engine_str = str(engine.resolve())
    offsets = {
        offset
        for _, stack in samples
        for _, dso, offset in stack
        if dso == engine_str and offset is not None
    }
    libc_callers = {
        stack[1][2]
        for _, stack in samples
        if len(stack) > 1
        and Path(stack[0][1]).name == "libc.so.6"
        and stack[1][1] == engine_str
        and stack[1][2] is not None
    }
    inlines = symbolize_offsets(engine_str, offsets | {o - 1 for o in libc_callers if o > 0})

    records = []
    for tid, stack in samples:
        logical = []
        for symbol, dso, offset in stack:
            sub = inlines.get(offset) if dso == engine_str else None
            logical.extend(sub or ((symbol, "", 0),))
        ftags = [frame_tags(f) for f in logical]
        if (
            len(stack) > 1
            and Path(stack[0][1]).name == "libc.so.6"
            and stack[1][1] == engine_str
            and stack[1][2] is not None
            and stack[1][2] > 0
        ):
            caller_tags = [frame_tags(f) for f in inlines.get(stack[1][2] - 1, ())]
            ftags[1:1] = caller_tags
        region = next(
            (r for item in ftags for r in ("dfpn", "verifier") if r in item),
            "other",
        )
        union = frozenset().union(*ftags)
        in_scope = region != "other" or "scope" in union
        records.append((tid, in_scope, region, union, stack[0][0] if stack else ""))

    worker_ids = {tid for tid, sc, *_ in records if sc}
    if len(worker_ids) != 1:
        raise ValueError(f"Expected 1 worker thread in {name}, got {sorted(worker_ids)}")
    worker = next(iter(worker_ids))
    first = next(i for i, r in enumerate(records) if r[1])
    last = len(records) - next(i for i, r in enumerate(reversed(records)) if r[1])

    c = Counter(total=len(records), lost=lost)
    for i, (tid, sc, region, union, sym) in enumerate(records):
        if tid != worker:
            c["other_thread"] += 1
        elif "clear" in union:
            c["table_init_or_clear"] += 1
        elif not (first <= i < last):
            c["worker_outside_solve"] += 1
        else:
            c["normalized"] += 1
            c[region if sc or region != "other" else "unattributed"] += 1
            is_def_gen = "dfpn_defense_gen" in union or "dfpn_def_royal_probe" in union
            atk_check = region == "dfpn" and (
                "gives_check" in union or "dfpn_atk_check_site" in union
            )
            atk_gen = (
                region == "dfpn"
                and not is_def_gen
                and not atk_check
                and ("movegen_or_royal_cap" in union or "dfpn_atk_gen_site" in union)
            )
            c["dfpn_attacker_movegen"] += int(atk_gen)
            c["dfpn_attacker_gives_check"] += int(atk_check)
            c["dfpn_attacker_movegen_or_check"] += int(atk_gen or atk_check)
            in_disproof_sel = "verifier_disproof_line_select" in union
            adv_cand = "advice_lookup" in union and not in_disproof_sel
            known_blk = adv_cand or ("verifier_known_block" in union and not in_disproof_sel)
            c["verifier_candidate_advice_lookup"] += int(adv_cand)
            c["verifier_candidate_known_stage"] += int(known_blk)
            c["verifier_disproof_line_lookup"] += int("advice_lookup" in union and in_disproof_sel)
    return c


def pct(num: int, den: int) -> str:
    return f"{100.0 * num / den:.2f}%" if den else "n/a"


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("mode", choices=("run", "analyze"))
    parser.add_argument("--engine", type=Path, required=True)
    parser.add_argument("--matenro", type=Path)
    parser.add_argument("--problems", type=Path)
    parser.add_argument("--eval-file", type=Path)
    parser.add_argument("--raw", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--cases", nargs="+")
    args = parser.parse_args()

    args.raw.mkdir(parents=True, exist_ok=True)
    args.output.mkdir(parents=True, exist_ok=True)

    if args.mode == "run":
        affinity = os.sched_getaffinity(0)
        if len(affinity) != 1 or not (0 <= next(iter(affinity)) <= 7):
            parser.error("Pin to a single performance core (0-7) with taskset -c <core>")
        all_cases = dict(
            (n, rest) for n, *rest in cases(args.matenro, args.problems)
        )
        selected = args.cases or list(all_cases)
        usi_meta = {}
        for name in selected:
            sfen, goal, size, budget = all_cases[name]
            data = args.raw / f"{name}.perf.data"
            cmd = [
                "perf", "record", "-o", str(data), "-m", "128",
                "-e", f"cpu_core/cycles,period={PERIOD}/u",
                "--call-graph", "fp", "--user-callchains", "--",
                str(args.engine.resolve()), "--protocol", "usi",
            ]
            with tempfile.TemporaryFile(mode="w+") as stderr:
                usi_meta[name] = run_usi(cmd, stderr, args.eval_file, sfen, goal, size, budget)
            print(f"recorded {name}: {usi_meta[name]}", flush=True)
        (args.output / "usi-runs.json").write_text(
            json.dumps(usi_meta, indent=2) + "\n", encoding="utf-8"
        )
        case_names = selected
    else:
        case_names = args.cases or ["matenro_any", *CLASSIC_FIVE]

    tallies = {}
    for name in case_names:
        tallies[name] = analyze_case(args.raw, args.engine, args.output, name)
    if all(k in tallies for k in CLASSIC_FIVE):
        tallies["classic5_total"] = sum((tallies[k] for k in CLASSIC_FIVE), Counter())

    rows = []
    keys = (
        "normalized", "lost", "unattributed", "dfpn", "verifier",
        "dfpn_attacker_movegen", "dfpn_attacker_gives_check", "dfpn_attacker_movegen_or_check",
        "verifier_candidate_advice_lookup", "verifier_candidate_known_stage",
        "verifier_disproof_line_lookup",
    )
    for name, c in tallies.items():
        den = c["normalized"]
        row = {"case": name, **{k: c[k] for k in keys}}
        row["atk_movegen_pct"] = pct(c["dfpn_attacker_movegen"], den)
        row["atk_check_pct"] = pct(c["dfpn_attacker_gives_check"], den)
        row["atk_movegen_or_check_pct"] = pct(c["dfpn_attacker_movegen_or_check"], den)
        row["verifier_advice_pct"] = pct(c["verifier_candidate_advice_lookup"], den)
        row["verifier_known_stage_pct"] = pct(c["verifier_candidate_known_stage"], den)
        rows.append(row)
        print(
            f"{name:15s} norm={den:6d} lost={c['lost']:3d} "
            f"atk_gen={row['atk_movegen_pct']:>6s} atk_chk={row['atk_check_pct']:>6s} "
            f"atk_sum={row['atk_movegen_or_check_pct']:>6s} "
            f"ver_lookup={row['verifier_advice_pct']:>6s} ver_known={row['verifier_known_stage_pct']:>6s}",
            flush=True,
        )

    out_csv = args.output / "phase0-perf-summary.csv"
    with out_csv.open("w", encoding="utf-8", newline="") as f:
        writer = csv.DictWriter(f, fieldnames=list(rows[0].keys()))
        writer.writeheader()
        writer.writerows(rows)
    (args.output / "phase0-perf-summary.json").write_text(
        json.dumps(rows, indent=2) + "\n", encoding="utf-8"
    )


if __name__ == "__main__":
    main()
