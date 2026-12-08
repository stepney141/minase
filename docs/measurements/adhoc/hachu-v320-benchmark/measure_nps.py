#!/usr/bin/env python3
"""Measure NPS on the 15 canonical bench positions for HaChu (1T) and minase (1/4/8/16T)."""

import argparse
import json
import re
import subprocess
import sys
import time
from pathlib import Path

BENCH_POSITIONS = [
    ("initial", "lfcsgekgscfl/a1b1txot1b1a/mvrhdqndhrvm/pppppppppppp/3i4i3/12/12/3I4I3/PPPPPPPPPPPP/MVRHDNQDHRVM/A1B1TOXT1B1A/LFCSGKEGSCFL b"),
    ("game-2-ply-40", "lfcsgekgsc1l/a1b1txot1bfa/mvrhd1d4r/1p1p1p2+INpp/p1pi2pp4/4p1n5/9P2/3IP2P4/PPPP1PP1POPP/MVR1D2D1RVM/A1B1T1XT1B1A/LFCSGKEGSCFL b"),
    ("game-2-ply-60", "lfcsgekg1c1l/a1b1txo2s1a/mvrh1d6/1p1p1p2+IN+Op/p2i2ppB3/2p1p1n5/9P2/3IP2P4/PPPP1PP1P1PP/MVR1D2D1RVM/A3T1XT1B1A/LFCSGKEGSCFL b"),
    ("game-3-ply-310", "1q1b2ko3l/1d1h1ett1b1a/1dm7r1/1+g1psn1xpmv1/2pisghcip2/3+p5fpp/6N5/2P3PH4/4R2TMV2/3T1DBDG3/2H2OXS3A/Q2SGKE1FC1L b"),
    ("game-3-ply-465", "3+s1ok5/5ett4/12/3ps1x+bpm1+r/3i1g1cip+p1/4+b+pP5/4n2N4/7E4/12/12/4S+VD5/5KS1FC2 w"),
    ("game-4-ply-164", "2q1gekog3/4tddtsb2/fvrbs3h3/2mp1c1xp1v1/1ppip1ppi2m/5p6/3I5p2/1P2P1PPI3/1MPP4PN2/2VRDQD1+c3/2BHTOXR4/1FCSGKEGS1n1 b"),
    ("game-4-ply-246", "4gekog3/5d1ts3/1v1t8/2mp1c2p3/Xf1ipsppmx2/1pp9/3I8/1P2PpPN4/1MPP8/2V1OGHE3+d/R3T7/1FCSGK2S1+v+r b"),
    ("game-5-ply-170", "1hcs1ek3+P1/1f2gxgq4/m1rd1t2ton1/1v1pp3p1s1/2p3N5/1p3p2X3/3I4H3/1PP1PP2IQ2/L2P4P2+L/VC4D3V1/2F1TO1TC3/3SGKEGS1F1 b"),
    ("game-5-ply-255", "2cs1keh4/1f4g3o1/m2dtg4+H1/1v1pp7/11O/1pp9/3I1pQ4+V/1PPPPP2I3/L7P3/VC4+L5/2F1TEGT1F2/3SGK2S3 w"),
    ("game-6-ply-51", "l1c1gekgsc1l/a1bst2t1b1a/1vr1dq1dhrv1/mf1p1poxp1fm/pppih1ppippp/4pn6/1P1N8/P1PIPPPPIPPP/MF1PX1C1P3/2RHD1Q1HRVM/ACB1TODT1B1A/LV1SGKEGS1FL w"),
    ("game-6-ply-77", "l1c1gekgsc1l/3st2t1b1a/1vr1dq1dhrv1/a2p1poxp1fm/1p2h1ppippp/p4n6/1PFbf7/PN3PPPIPPP/MC1P1OC1P3/2RHD1Q1HRVM/A1B1T1DT1B1A/LV1SGKEGS1FL w"),
    ("game-8-ply-183", "l3g1k4l/a2stegt3a/m7d2m/p2+I+D+P+S4p/1F9h/10s1/P8f2/3P1PP2nc1/2R8P/4CTG1TF1A/A5XE1C2/L4K2Q2L w"),
    ("game-8-ply-275", "l5k4l/a2sge1t3a/12/p4+P5p/3+f3m2E1/1+I1+F5T2/P2C2P5/3P8/11P/11A/A3K7/L10L w"),
    ("game-10-ply-277", "+l+d4k4v/4exqhob2/1+rr5mc2/3tt5f1/5ppNp1p1/1m7p2/5P4P1/4O2Pi3/2+a3P3M1/3T2GDR2F/2S2GXEHV2/2Q3K1SC2 w"),
    ("game-10-ply-416", "4+l1k2+b1v/2+d3e5/6+m5/2+r9/8pNp1/5p3p2/6p3P1/2o9/5G6/6E4F/8+R1VC/6QKS3 b"),
]


def parse_rank(rank_str: str) -> list[str]:
    cells = []
    i = 0
    while i < len(rank_str):
        ch = rank_str[i]
        if ch.isdigit():
            j = i
            while j < len(rank_str) and rank_str[j].isdigit():
                j += 1
            cells.extend([""] * int(rank_str[i:j]))
            i = j
        elif ch == "+":
            cells.append("+" + rank_str[i + 1])
            i += 2
        else:
            cells.append(ch)
            i += 1
    assert len(cells) == 12, f"rank {rank_str} has {len(cells)} cells"
    return cells


def format_rank(cells: list[str]) -> str:
    out = []
    empty = 0
    for c in cells:
        if c == "":
            empty += 1
        else:
            if empty:
                out.append(str(empty))
                empty = 0
            out.append(c)
    if empty:
        out.append(str(empty))
    return "".join(out)


def swap_piece_color(cell: str) -> str:
    if not cell:
        return ""
    if cell.startswith("+"):
        return "+" + cell[1].swapcase()
    return cell.swapcase()


def normalize_to_sente(sfen: str) -> str:
    """Return board string normalized so side-to-move is sente (minase 'b', HaChu WHITE)."""
    board, stm = sfen.split()
    ranks = [parse_rank(r) for r in board.split("/")]
    assert len(ranks) == 12
    if stm == "b":
        return board
    # Rotate 180 degrees and flip piece colors
    rotated = []
    for r in reversed(ranks):
        rotated.append([swap_piece_color(c) for c in reversed(r)])
    return "/".join(format_rank(r) for r in rotated)


def run_hachu(hachu_bin: str, boards: list[tuple[str, str]], st_sec: int, hash_mb: int) -> dict:
    proc = subprocess.Popen(
        [hachu_bin],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        bufsize=1,
    )
    assert proc.stdin and proc.stdout

    def send(cmd: str) -> None:
        proc.stdin.write(cmd + "\n")
        proc.stdin.flush()

    send("xboard")
    send("protover 2")
    send(f"memory {hash_mb}")
    send("post")
    send("ping 1")
    while True:
        line = proc.stdout.readline()
        if not line:
            raise RuntimeError("HaChu exited during handshake")
        if line.strip() == "pong 1":
            break

    # Thinking output: "<depth> <score> <time_cs> <nodes> <pv>"
    thinking_re = re.compile(r"^\s*(\d+)\s+(-?\d+)\s+(\d+)\s+(\d+)\s+")

    per_pos = []
    total_nodes = 0
    total_time_ms = 0
    for name, board in boards:
        send("new")
        send("variant chu")
        send("force")
        send(f"setboard {board}")
        send(f"st {st_sec}")
        send(f"time {st_sec * 100}")
        send("go")

        last_nodes = None
        last_time_cs = None
        last_depth = None
        while True:
            line = proc.stdout.readline()
            if not line:
                raise RuntimeError(f"HaChu exited during position {name}")
            s = line.strip()
            if s.startswith("tellusererror"):
                raise RuntimeError(f"HaChu error on {name}: {s}")
            m = thinking_re.match(s)
            if m:
                last_depth = int(m.group(1))
                last_time_cs = int(m.group(3))
                last_nodes = int(m.group(4))
            if s.startswith("move ") and not s.endswith(","):
                break

        if last_nodes is None or last_time_cs is None or last_time_cs == 0:
            raise RuntimeError(f"HaChu produced invalid stats on {name}: nodes={last_nodes}, time_cs={last_time_cs}")

        time_ms = last_time_cs * 10
        nps = last_nodes / (time_ms / 1000.0)
        total_nodes += last_nodes
        total_time_ms += time_ms
        per_pos.append({
            "name": name,
            "depth": last_depth,
            "nodes": last_nodes,
            "time_ms": time_ms,
            "nps": round(nps, 1),
        })

    send("quit")
    proc.wait(timeout=10)
    return {
        "engine": "hachu",
        "threads": 1,
        "total_nodes": total_nodes,
        "total_time_ms": total_time_ms,
        "nps": round(total_nodes / (total_time_ms / 1000.0), 1),
        "positions": per_pos,
    }


def run_minase(
    minase_bin: str,
    eval_file: str,
    boards: list[tuple[str, str]],
    threads: int,
    movetime_ms: int,
    hash_mb: int,
    rules: str,
) -> dict:
    proc = subprocess.Popen(
        [minase_bin, "--protocol", "usi"],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        bufsize=1,
    )
    assert proc.stdin and proc.stdout

    def send(cmd: str) -> None:
        proc.stdin.write(cmd + "\n")
        proc.stdin.flush()

    send("usi")
    while True:
        line = proc.stdout.readline()
        if not line:
            raise RuntimeError("minase exited during usi")
        if line.strip() == "usiok":
            break

    send(f"setoption name RuleSet value {rules}")
    send(f"setoption name EvalFile value {eval_file}")
    send(f"setoption name USI_Hash value {hash_mb}")
    send(f"setoption name Threads value {threads}")
    send("isready")
    net_sha = None
    while True:
        line = proc.stdout.readline()
        if not line:
            raise RuntimeError("minase exited during isready")
        s = line.strip()
        if "network_sha256" in s:
            net_sha = s
        if s == "readyok":
            break

    nodes_re = re.compile(r"\bnodes\s+(\d+)")
    time_re = re.compile(r"\btime\s+(\d+)")
    depth_re = re.compile(r"\bdepth\s+(\d+)")

    per_pos = []
    total_nodes = 0
    total_time_ms = 0
    for name, board in boards:
        send("usinewgame")
        send("isready")
        while True:
            line = proc.stdout.readline()
            if not line:
                raise RuntimeError(f"minase exited before {name}")
            if line.strip() == "readyok":
                break

        send(f"position sfen {board} b - 1")
        send(f"go movetime {movetime_ms}")

        last_nodes = None
        last_time_ms = None
        last_depth = None
        while True:
            line = proc.stdout.readline()
            if not line:
                raise RuntimeError(f"minase exited during {name}")
            s = line.strip()
            if s.startswith("info string error:"):
                raise RuntimeError(f"minase error on {name}: {s}")
            if s.startswith("info "):
                nm = nodes_re.search(s)
                tm = time_re.search(s)
                dm = depth_re.search(s)
                if nm and tm:
                    last_nodes = int(nm.group(1))
                    last_time_ms = int(tm.group(1))
                    if dm:
                        last_depth = int(dm.group(1))
            if s.startswith("bestmove "):
                break

        if last_nodes is None or last_time_ms is None or last_time_ms == 0:
            raise RuntimeError(f"minase invalid stats on {name}: nodes={last_nodes}, time={last_time_ms}")

        nps = last_nodes / (last_time_ms / 1000.0)
        total_nodes += last_nodes
        total_time_ms += last_time_ms
        per_pos.append({
            "name": name,
            "depth": last_depth,
            "nodes": last_nodes,
            "time_ms": last_time_ms,
            "nps": round(nps, 1),
        })

    send("quit")
    proc.wait(timeout=10)
    return {
        "engine": "minase",
        "threads": threads,
        "network_info": net_sha,
        "total_nodes": total_nodes,
        "total_time_ms": total_time_ms,
        "nps": round(total_nodes / (total_time_ms / 1000.0), 1),
        "positions": per_pos,
    }


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--hachu", required=True)
    parser.add_argument("--minase", required=True)
    parser.add_argument("--eval-file", required=True)
    parser.add_argument("--out", required=True)
    parser.add_argument("--hash-mb", type=int, default=256)
    parser.add_argument("--hachu-st", type=int, default=10)
    parser.add_argument("--minase-movetime-ms", type=int, default=3000)
    parser.add_argument("--rules", default="L1,L3,P0,P5,P6,R2,E1,E2")
    parser.add_argument("--reps", type=int, default=2)
    args = parser.parse_args()

    boards = [(name, normalize_to_sente(sfen)) for name, sfen in BENCH_POSITIONS]

    results = {
        "meta": {
            "hachu": args.hachu,
            "minase": args.minase,
            "eval_file": args.eval_file,
            "hash_mb": args.hash_mb,
            "hachu_st_sec": args.hachu_st,
            "minase_movetime_ms": args.minase_movetime_ms,
            "rules": args.rules,
            "reps": args.reps,
            "positions_count": len(boards),
            "timestamp": time.strftime("%Y-%m-%dT%H:%M:%S%z"),
        },
        "runs": [],
    }

    configs = [
        ("hachu", 1),
        ("minase", 1),
        ("minase", 4),
        ("minase", 8),
        ("minase", 16),
    ]

    for rep in range(1, args.reps + 1):
        for eng, threads in configs:
            t0 = time.monotonic()
            if eng == "hachu":
                res = run_hachu(args.hachu, boards, args.hachu_st, args.hash_mb)
            else:
                res = run_minase(
                    args.minase,
                    args.eval_file,
                    boards,
                    threads,
                    args.minase_movetime_ms,
                    args.hash_mb,
                    args.rules,
                )
            res["rep"] = rep
            res["wall_sec"] = round(time.monotonic() - t0, 2)
            results["runs"].append(res)
            print(
                f"[rep {rep}] {eng} T={threads}: {res['nps']:,.1f} NPS "
                f"(nodes={res['total_nodes']:,}, time={res['total_time_ms']}ms, wall={res['wall_sec']}s)",
                flush=True,
            )

    Path(args.out).write_text(json.dumps(results, indent=2) + "\n")
    print(f"Saved results to {args.out}")


if __name__ == "__main__":
    main()
