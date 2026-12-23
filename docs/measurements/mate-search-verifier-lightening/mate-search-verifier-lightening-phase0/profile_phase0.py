#!/usr/bin/env python3
"""フェーズ0のperf計測: 検証器の候補照会（候補1a）、候補整列（候補1b）、
攻め方フレームの王手判定（候補4a）、およびフレームの局面保存（候補4b）の包含時間を測る。

使い方:
  compute taskset -c 6 python3 -B profile_phase0.py run \
    --engine /path/to/minase-fp --matenro matenro.json --problems problems.csv \
    --long long_problems.csv --tail tail_problems.csv --eval-file net.bin \
    --raw /path/to/raw --output /path/to/out [--cases NAME...]
  python3 -B profile_phase0.py analyze --engine /path/to/minase-fp --raw RAW --output OUT

実行ファイルはフレームポインタとデバッグ情報つきでビルドする。
事例は「摩天楼」の目標any（条件S）、条件Mの121問、条件NSの第90図、
条件TAILの残り1,601手、および条件Nの第60図である。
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
EXTRA = ("s_matenro_any", "ns_tumechu90", "tail_matenro_tail1601", "n_tumechu60")


def rows_by_id(path: Path):
    with path.open(encoding="utf-8", newline="") as f:
        return {row["id"]: row for row in csv.DictReader(f)}


def cases(args):
    """(名前, sfen, 目標, 置換表MiB, 打ち切り) を条件の定義どおりに並べる。"""
    result = {}
    matenro = json.loads(args.matenro.read_text(encoding="utf-8"))["sfen"]
    result["s_matenro_any"] = (matenro, "any", 256, "60000")
    long_rows = rows_by_id(args.long)
    result["ns_tumechu90"] = (
        long_rows["tumechu90"]["sfen"], "shortest", 1024, "infinite nodes 200000000")
    result["n_tumechu60"] = (long_rows["tumechu60"]["sfen"], "any", 256, "infinite nodes 20000000")
    result["tail_matenro_tail1601"] = (
        rows_by_id(args.tail)["matenro_tail1601"]["sfen"], "shortest", 1024,
        "infinite nodes 100000000")
    for pid, row in rows_by_id(args.problems).items():
        if row["noted_unsolvable"] == "False" and pid != "kh01":
            result[f"m_{pid}"] = (
                row["sfen"], "shortest_and_cooks", 1024, "infinite nodes 60000000")
    if sum(name.startswith("m_") for name in result) != 121:
        raise ValueError("expected 121 problems for condition M")
    return result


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


SYMBOLS: dict[int, tuple] = {}


def symbolize_offsets(engine: str, offsets: set[int]):
    """未解決のオフセットだけを解決し、事例をまたいで結果を使い回す。"""
    missing = sorted(offsets - SYMBOLS.keys())
    if missing:
        segments = executable_segments(engine)
        addresses = {}
        for offset in missing:
            for start, end, delta in segments:
                if start <= offset < end:
                    addresses[offset] = f"0x{offset + delta:x}"
                    break
            else:
                SYMBOLS[offset] = ()
        text = call(
            ["llvm-symbolizer", f"--obj={engine}", "--inlines", "--output-style=JSON"],
            input="".join(address + "\n" for address in addresses.values()),
            stdout=subprocess.PIPE,
        )
        for offset, line in zip(addresses, text.splitlines(), strict=True):
            rec = json.loads(line)
            if int(rec["Address"], 16) != int(addresses[offset], 16):
                raise ValueError(f"Unmatched address: {offset:x}")
            SYMBOLS[offset] = tuple(
                frame["FunctionName"] for frame in rec["Symbol"] if frame["FunctionName"] != "??"
            )
    return SYMBOLS


@lru_cache(maxsize=None)
def frame_tags(name: str) -> frozenset[str]:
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

    if name.startswith("<minase::search::mate::dfpn::Dfpn as ") and "::Advice>::" in name:
        tags.add("verifier")
        if "::Advice>::lookup" in name:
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

    if name.startswith(
        (
            "<minase_core::movegen::gives_check::CheckContext>::gives_check",
            "<minase_core::position::Position>::gives_check",
            "minase_core::movegen::gives_check::",
        )
    ):
        tags.add("gives_check")
    if name.startswith("<minase::search::mate::verifier::Frame>::next"):
        tags.add("frame_next")
    if name.startswith("<minase::search::mate::verifier::Tree>::frame"):
        tags.add("tree_frame")
    if "<minase::search::mate::verifier::Frame>::select_disproof_line_move" in name:
        tags.add("disproof_line_select")
    if "::slice::sort::" in name or "sort_by_key" in name or "sort_by_cached_key" in name:
        tags.add("sort")
    if "minase::search::mate::packed::" in name:
        tags.add("packed")
    if "minase::search::mate::verifier::Frame>" in name and "drop_in_place" in name:
        tags.add("frame_drop")
    return frozenset(tags)


KEYS = (
    "normalized", "lost", "unattributed", "dfpn", "verifier",
    "advice_lookup", "known_sort", "tree_frame", "tree_frame_gives_check",
    "verifier_gives_check", "packed", "frame_drop",
)


def analyze_case(raw_dir: Path, engine: Path, name: str):
    data = raw_dir / f"{name}.perf.data"
    header = call(["perf", "report", "-i", str(data), "--stdio", "--header-only"],
                  stdout=subprocess.PIPE)
    stat = call(["perf", "report", "-i", str(data), "--stats"], stdout=subprocess.PIPE,
                stderr=subprocess.STDOUT)
    lost = 0
    for line in (header + stat).splitlines():
        if "LOST_SAMPLES events" in line or "LOST events" in line:
            lost += int(re.search(r"(\d+)", line.split(":")[-1])[1])

    samples = load_samples(data)
    engine_str = str(engine.resolve())
    # A caller frame holds a return address; the call itself is one byte before it.
    samples = [
        (tid, tuple((symbol, dso, offset - 1 if depth and offset else offset)
                    for depth, (symbol, dso, offset) in enumerate(stack)))
        for tid, stack in samples
    ]
    offsets = {
        offset
        for _, stack in samples
        for _, dso, offset in stack
        if dso == engine_str and offset is not None
    }
    inlines = symbolize_offsets(engine_str, offsets)

    records = []
    for tid, stack in samples:
        ftags = []
        for symbol, dso, offset in stack:
            sub = inlines.get(offset) if dso == engine_str else None
            ftags.extend(frame_tags(n) for n in (sub or (symbol,)))
        region = next(
            (r for item in ftags for r in ("dfpn", "verifier") if r in item),
            "other",
        )
        union = frozenset().union(*ftags) if ftags else frozenset()
        in_scope = region != "other" or "scope" in union
        records.append((tid, in_scope, region, union))

    worker_ids = {tid for tid, sc, *_ in records if sc}
    if len(worker_ids) != 1:
        raise ValueError(f"Expected 1 worker thread in {name}, got {sorted(worker_ids)}")
    worker = next(iter(worker_ids))
    first = next(i for i, r in enumerate(records) if r[1])
    last = len(records) - next(i for i, r in enumerate(reversed(records)) if r[1])

    c = Counter(total=len(records), lost=lost)
    for i, (tid, sc, region, union) in enumerate(records):
        if tid != worker:
            c["other_thread"] += 1
        elif "clear" in union:
            c["table_init_or_clear"] += 1
        elif not (first <= i < last):
            c["worker_outside_solve"] += 1
        else:
            c["normalized"] += 1
            c[region if sc or region != "other" else "unattributed"] += 1
            in_verifier = region == "verifier"
            c["advice_lookup"] += int(
                "advice_lookup" in union and "disproof_line_select" not in union)
            c["known_sort"] += int(in_verifier and "sort" in union and "frame_next" in union)
            c["tree_frame"] += int(in_verifier and "tree_frame" in union)
            c["tree_frame_gives_check"] += int(
                in_verifier and "tree_frame" in union and "gives_check" in union)
            c["verifier_gives_check"] += int(in_verifier and "gives_check" in union)
            c["packed"] += int("packed" in union)
            c["frame_drop"] += int("frame_drop" in union)
    return c


def pct(num: int, den: int) -> str:
    return f"{100.0 * num / den:.2f}%" if den else "n/a"


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("mode", choices=("run", "analyze"))
    parser.add_argument("--engine", type=Path, required=True)
    parser.add_argument("--matenro", type=Path)
    parser.add_argument("--problems", type=Path)
    parser.add_argument("--long", type=Path)
    parser.add_argument("--tail", type=Path)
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
        all_cases = cases(args)
        selected = args.cases or list(all_cases)
        meta_path = args.output / "usi-runs.json"
        usi_meta = json.loads(meta_path.read_text(encoding="utf-8")) if meta_path.exists() else {}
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
            meta_path.write_text(json.dumps(usi_meta, indent=2) + "\n", encoding="utf-8")
        return

    case_names = args.cases or sorted(p.name.removesuffix(".perf.data")
                                      for p in args.raw.glob("*.perf.data"))
    tallies = {name: analyze_case(args.raw, args.engine, name) for name in case_names}
    groups = {
        "classic5_total": [f"m_{pid}" for pid in CLASSIC_FIVE],
        "m_total": [name for name in tallies if name.startswith("m_")],
    }
    for group, members in groups.items():
        if members and all(m in tallies for m in members):
            tallies[group] = sum((tallies[m] for m in members), Counter())
            tallies[group]["members"] = len(members)

    rows = []
    for name, c in tallies.items():
        den = c["normalized"]
        row = {"case": name, "members": c.get("members", 1), **{k: c[k] for k in KEYS}}
        for key in KEYS[3:]:
            row[f"{key}_pct"] = pct(c[key], den)
        rows.append(row)
    show = [r for r in rows if not r["case"].startswith("m_") or r["case"] in groups
            or r["case"].removeprefix("m_") in CLASSIC_FIVE]
    for row in show:
        print(" ".join(f"{k}={row[k]}" for k in ("case", "normalized", "lost", "dfpn_pct",
              "verifier_pct", "advice_lookup_pct", "known_sort_pct", "tree_frame_pct",
              "tree_frame_gives_check_pct", "packed_pct", "frame_drop_pct")), flush=True)

    with (args.output / "phase0-perf-summary.csv").open("w", encoding="utf-8", newline="") as f:
        writer = csv.DictWriter(f, fieldnames=list(rows[0].keys()))
        writer.writeheader()
        writer.writerows(rows)
    (args.output / "phase0-perf-summary.json").write_text(
        json.dumps(rows, indent=2) + "\n", encoding="utf-8"
    )


if __name__ == "__main__":
    main()
