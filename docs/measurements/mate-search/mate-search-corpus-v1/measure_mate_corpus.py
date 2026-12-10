#!/usr/bin/env python3
"""Extract the fixed mate-search benchmark corpus and run USI `go mate` measurements.

Follows the USI measurement contract in docs/plans/mate-search.md:
- Sends `setoption name USI_Hash` and `setoption name EvalFile` once after startup.
- For each position, after receiving the previous `checkmate`, sends:
  `setoption name RuleSet value <rules>` -> `isready` (awaits `readyok`) ->
  `usinewgame` -> `position ...` -> `go mate infinite nodes <N>`.
- Validates `info string mate-stats` strictly (either all 15 regular keys or a
  single `error=<reason>` key, with no unknown or mixed keys).
- Fails immediately on any `info string error:` or `error=tt_alloc_failed`.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import statistics
import subprocess
import sys
import tarfile
import time
from collections import Counter, defaultdict
from pathlib import Path

REGULAR_KEYS = (
    "verified",
    "core",
    "verification",
    "reason",
    "visits",
    "nodes",
    "research_nodes",
    "verifier_positions",
    "store_failures",
    "researches",
    "contradictions",
    "core_us",
    "verify_us",
    "research_us",
    "total_us",
)

VERIFIED_VALUES = {"mate", "nomate", "unknown"}
CORE_VALUES = {"mate", "nomate", "unknown"}
VERIFICATION_REASONS = {
    "passed": {"none"},
    "rejected": {
        "contradiction",
        "approx_immediate_win",
        "approx_immediate_draw",
        "approx_repetition",
        "approx_max_ply",
    },
    "incomplete": {"stopped", "timeout", "node_budget", "max_ply", "two_royals"},
    "not_started": {"stopped", "timeout", "node_budget"},
}
UNSUPPORTED_ERRORS = {
    "invalid_defender_royals",
    "no_attacker_royal",
    "no_legal_moves",
}

MANDATORY_REGRESSIONS = [
    {
        "id": "reg_01_unanswered_check_capture_e1",
        "category": "handcrafted",
        "source": "chu-shogi.md Art.8.4/21.1 unanswered check under E1",
        "rules": "L0,P0,R1,E1,E2",
        "sfen": "11k/9KI1/10R1/12/12/12/12/12/12/12/12/12 b - 1",
        "moves": [],
        "expected_verified": "mate",
        "expected_verification": "passed",
        "expected_reason": "none",
    },
    {
        "id": "reg_02_defender_captures_attacker_royal",
        "category": "handcrafted",
        "source": "chu-shogi.md Art.21.3.b/21.4 defender counter-captures last royal",
        "rules": "L0,P0,R1,E2",
        "sfen": "K11/12/12/12/12/12/12/7B4/12/9p2/12/r10k b - 1",
        "moves": [],
        "expected_verified": "nomate",
        "expected_verification": "passed",
        "expected_reason": "none",
    },
    {
        "id": "reg_03_attacker_two_royals_prince_survives",
        "category": "handcrafted",
        "source": "chu-shogi.md Art.20.3 attacker retains Crown Prince after King capture",
        "rules": "L0,P0,R1,E1,E2",
        "sfen": "K10k/9+EI1/10R1/12/12/12/12/12/12/12/12/r11 b - 1",
        "moves": [],
        "expected_verified": "mate",
        "expected_verification": "passed",
        "expected_reason": "none",
    },
    {
        "id": "reg_04_lion_two_stage_capture",
        "category": "handcrafted",
        "source": "chu-shogi.md Art.12.4/12.8 Lion intermediate/destination capture",
        "rules": "L0,P0,R1,E1,E2",
        "sfen": "12/12/7k4/12/12/7N4/12/12/12/12/12/K11 b - 1",
        "moves": ["5f5e", "5c5d"],
        "expected_verified": "mate",
        "expected_verification": "passed",
        "expected_reason": "none",
    },
    {
        "id": "reg_05_l0_unsupported_lion_bare_king_reject",
        "category": "handcrafted",
        "source": "chu-shogi.md Art.15/29 L0 unsupported Lion capture triggers E3 bare-king win",
        "rules": "L0,P0,R1,E3",
        "sfen": "K11/12/12/12/12/12/12/7B4/12/9n2/12/2p8k b 10l 1",
        "moves": [],
        "expected_verified": "unknown",
        "expected_verification": "rejected",
        "expected_reason": "approx_immediate_win",
    },
    {
        "id": "reg_06_l1_senjishi_forbids_lion_capture_nomate",
        "category": "handcrafted",
        "source": "chu-shogi.md Art.15/29 L1 senjishi forbids Lion capture",
        "rules": "L1,P0,R1,E3",
        "sfen": "K11/12/12/12/12/12/12/7B4/12/9n2/12/2p8k b 10l 1",
        "moves": [],
        "expected_verified": "nomate",
        "expected_verification": "passed",
        "expected_reason": "none",
    },
    {
        "id": "reg_07_defender_promotes_prince_two_royals",
        "category": "handcrafted",
        "source": "chu-shogi.md Art.20.2 defender promotes Drunk Elephant to second royal",
        "rules": "L0,P0,R1,E1,E2",
        "sfen": "11k/9KI1/10R1/12/12/12/12/3e8/12/12/12/12 b - 1",
        "moves": [],
        "expected_verified": "unknown",
        "expected_verification": "incomplete",
        "expected_reason": "two_royals",
    },
    {
        "id": "reg_08_stalemate_win_art23",
        "category": "handcrafted",
        "source": "chu-shogi.md Art.23.1 check leaving defender with no legal moves",
        "rules": "L0,P0,R1,E1,E2",
        "sfen": "10PK/10PP/8n3/12/12/12/12/12/12/12/12/k11 w - 1",
        "moves": [],
        "expected_verified": "mate",
        "expected_verification": "passed",
        "expected_reason": "none",
    },
    {
        "id": "reg_09_no_checking_moves_nomate",
        "category": "handcrafted",
        "source": "chu-shogi.md Art.8.1 legal moves exist but no checks",
        "rules": "L0,P0,R1,E1,E2",
        "sfen": "K11/12/12/12/12/12/12/12/12/12/12/11k b - 1",
        "moves": [],
        "expected_verified": "nomate",
        "expected_verification": "passed",
        "expected_reason": "none",
    },
    {
        "id": "reg_10_nonchecking_mate_excluded",
        "category": "handcrafted",
        "source": "chu-shogi.md Art.8.1/21.3 non-checking 1-ply mate 3b2b excluded from check-only search",
        "rules": "L0,P0,R1,E2",
        "sfen": "11k/9R2/9K2/12/12/12/12/12/12/12/12/12 b - 1",
        "moves": [],
        "expected_verified": "nomate",
        "expected_verification": "passed",
        "expected_reason": "none",
    },
    {
        "id": "reg_11_even_length_e0_mate",
        "category": "handcrafted",
        "source": "chu-shogi.md Art.22.1 even-length 2-ply mate ending on defender capture under E0+E1",
        "rules": "L0,P0,R1,E0,E1",
        "sfen": "11k/9KI1/10R1/12/12/12/12/12/12/12/12/12 b - 1",
        "moves": [],
        "expected_verified": "mate",
        "expected_verification": "passed",
        "expected_reason": "none",
    },
    {
        "id": "reg_12_e0_immediate_win_rejects_disproof",
        "category": "handcrafted",
        "source": "chu-shogi.md Art.22.1 E0 immediate exhaustion win rejects core disproof",
        "rules": "L0,P0,R1,E0",
        "sfen": "K11/12/12/12/12/12/12/7B4/12/9p2/12/11k b - 1",
        "moves": [],
        "expected_verified": "unknown",
        "expected_verification": "rejected",
        "expected_reason": "approx_immediate_win",
    },
    {
        "id": "reg_13_e0_bare_king_capture_draw_nomate",
        "category": "handcrafted",
        "source": "chu-shogi.md Art.21.3.d/22.8 bare-king capture immediate draw avoids mate",
        "rules": "L0,P0,R1,E0",
        "sfen": "K11/12/12/12/12/12/12/12/12/12/12/9B1k b - 1",
        "moves": [],
        "expected_verified": "nomate",
        "expected_verification": "passed",
        "expected_reason": "none",
    },
    {
        "id": "reg_14_r2_history_forbids_defender_escape_mate",
        "category": "handcrafted",
        "source": "chu-shogi.md Art.31 R2 pre-root history forbids defender escape",
        "rules": "L0,P0,R2,E1,E2",
        "sfen": "10R1/9K1k/11B/12/12/12/12/12/12/12/12/12 b - 1",
        "moves": ["2a2c", "1b1a"],
        "expected_verified": "mate",
        "expected_verification": "passed",
        "expected_reason": "none",
    },
    {
        "id": "reg_15_r1_repetition_rejects_disproof",
        "category": "handcrafted",
        "source": "chu-shogi.md Art.31 R1 second occurrence approximation rejected in disproof verification",
        "rules": "L0,P0,R1,E2",
        "sfen": "9LLk/9LL1/9LL1/9L1R/10LP/12/12/12/12/12/12/K11 w - 1",
        "moves": ["1a1b", "1d2d", "1b1a"],
        "expected_verified": "unknown",
        "expected_verification": "rejected",
        "expected_reason": "approx_repetition",
    },
    {
        "id": "reg_16_r3_repetition_rejects_disproof",
        "category": "handcrafted",
        "source": "chu-shogi.md Art.31 R3 second occurrence approximation rejected in disproof verification",
        "rules": "L0,P0,R3,E2",
        "sfen": "9LLk/9LL1/9LL1/9L1R/10LP/12/12/12/12/12/12/K11 w - 1",
        "moves": ["1a1b", "1d2d", "1b1a"],
        "expected_verified": "unknown",
        "expected_verification": "rejected",
        "expected_reason": "approx_repetition",
    },
    {
        "id": "reg_17_r2_history_removes_only_check_nomate",
        "category": "handcrafted",
        "source": "chu-shogi.md Art.31 R2 pre-root history forbids only checking move",
        "rules": "L0,P0,R2,E2",
        "sfen": "9LLk/9LL1/9LL1/9L1R/10LP/12/12/12/12/12/12/K11 w - 1",
        "moves": ["1a1b", "1d2d", "1b1a"],
        "expected_verified": "nomate",
        "expected_verification": "passed",
        "expected_reason": "none",
    },
    {
        "id": "reg_18_p2_r1_deferred_promotion_rights_mate",
        "category": "handcrafted",
        "source": "chu-shogi.md Art.24.1.d/31 R1 distinguishes deferred promotion rights",
        "rules": "L0,P2,R1,E1,E2",
        "sfen": "11k/9KI1/11R/12/12/12/12/12/12/12/12/12 w - 1 1c",
        "moves": ["1a2a", "1c2c", "2a1a"],
        "expected_verified": "mate",
        "expected_verification": "passed",
        "expected_reason": "none",
    },
]


def deterministic_sample(items: list, k: int, tag: str) -> list:
    scored = []
    for idx, item in enumerate(items):
        key = f"{tag}:{idx}:{item[0]}"
        digest = hashlib.sha256(key.encode("utf-8")).hexdigest()
        scored.append((digest, item))
    scored.sort(key=lambda pair: pair[0])
    return [item for _, item in scored[:k]]


def extract_selfplay_games(archive_path: Path, label: str) -> list[tuple[str, str, list[str]]]:
    games = []
    with tarfile.open(archive_path, "r:zst") as tar:
        manifest_member = next(m for m in tar.getmembers() if m.name.endswith("manifest.json"))
        manifest = json.loads(tar.extractfile(manifest_member).read().decode("utf-8"))
        rules = ",".join(manifest["canonical_rules"])
        pair_members = sorted(
            (m for m in tar.getmembers() if "/pairs/" in m.name and m.name.endswith(".json")),
            key=lambda m: m.name,
        )
        for member in pair_members:
            pair = json.loads(tar.extractfile(member).read().decode("utf-8"))
            opening = [str(m) for m in pair["opening"]["moves"]]
            pair_stem = Path(member.name).stem
            for gi, g in enumerate(pair["games"]):
                term = g["termination"]
                if term.get("kind") != "adjudicated_win" or term.get("reason") != "Mate":
                    continue
                turns = [
                    str(t["response"]["usi"])
                    for t in g["turns"]
                    if t["response"]["kind"] == "move"
                ]
                all_moves = opening + turns
                if len(all_moves) >= 12:
                    games.append((f"{label}:{pair_stem}#{gi}", rules, all_moves))
    return games


def extract_lishogi_games(
    ndjson_path: Path, diag_json_path: Path | None
) -> tuple[list[tuple[str, str, list[str], str]], dict[str, int]]:
    # Distinguish royal-capture games by whether mate occurred prior to capture if diagnostic info or replay is used.
    games_raw = []
    counts = Counter()
    with ndjson_path.open("r", encoding="utf-8") as fh:
        for line in fh:
            line = line.strip()
            if not line:
                continue
            v = json.loads(line)
            if v.get("variant") != "chushogi":
                continue
            if v.get("status") == "noStart":
                continue
            if v.get("initialSfen") is not None:
                continue
            moves_str = v.get("moves") or ""
            moves = moves_str.split()
            if not moves:
                continue
            # Royal capture games on lishogi have status "royalsLost".
            if v.get("status") == "royalsLost":
                counts["status_royals_lost_candidates"] += 1
                if len(moves) >= 12:
                    games_raw.append((f"lishogi:{v['id']}", "lishogi", moves))
    return games_raw, dict(counts)


def parse_mate_stats(line: str) -> dict[str, str | int]:
    prefix = "info string mate-stats "
    if not line.startswith(prefix):
        raise ValueError(f"not a mate-stats line: {line!r}")
    tokens = line[len(prefix) :].strip().split()
    if not tokens:
        raise ValueError("empty mate-stats line")
    parsed: dict[str, str] = {}
    for tok in tokens:
        if "=" not in tok:
            raise ValueError(f"malformed token {tok!r} in {line!r}")
        k, v = tok.split("=", 1)
        if k in parsed:
            raise ValueError(f"duplicate key {k!r} in {line!r}")
        parsed[k] = v

    if "error" in parsed:
        if len(parsed) != 1:
            raise ValueError(f"error mixed with regular keys in {line!r}")
        err = parsed["error"]
        if err == "tt_alloc_failed":
            raise RuntimeError(f"resource failure in mate search: {line}")
        if err not in UNSUPPORTED_ERRORS:
            raise ValueError(f"unknown mate-stats error {err!r} in {line!r}")
        return {"error": err}

    if tuple(parsed.keys()) != REGULAR_KEYS:
        missing = set(REGULAR_KEYS) - set(parsed.keys())
        extra = set(parsed.keys()) - set(REGULAR_KEYS)
        raise ValueError(
            f"mate-stats keys mismatch (missing={missing}, extra={extra}, order={list(parsed.keys())}) in {line!r}"
        )
    if parsed["verified"] not in VERIFIED_VALUES:
        raise ValueError(f"invalid verified={parsed['verified']!r}")
    if parsed["core"] not in CORE_VALUES:
        raise ValueError(f"invalid core={parsed['core']!r}")
    ver = parsed["verification"]
    if ver not in VERIFICATION_REASONS:
        raise ValueError(f"invalid verification={ver!r}")
    if parsed["reason"] not in VERIFICATION_REASONS[ver]:
        raise ValueError(f"invalid reason={parsed['reason']!r} for verification={ver!r}")

    result: dict[str, str | int] = {
        "verified": parsed["verified"],
        "core": parsed["core"],
        "verification": ver,
        "reason": parsed["reason"],
    }
    for num_key in REGULAR_KEYS[4:]:
        val = int(parsed[num_key])
        if val < 0:
            raise ValueError(f"negative numeric stat {num_key}={val}")
        result[num_key] = val
    return result


class UsiEngine:
    def __init__(self, binary: Path, eval_file: Path, hash_mib: int) -> None:
        self.proc = subprocess.Popen(
            [str(binary), "--protocol", "usi"],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            bufsize=1,
        )
        self.send("usi")
        self.read_until("usiok", context="usi handshake")
        self.send(f"setoption name USI_Hash value {hash_mib}")
        self.send(f"setoption name EvalFile value {eval_file}")

    def send(self, cmd: str) -> None:
        assert self.proc.stdin is not None
        self.proc.stdin.write(cmd + "\n")
        self.proc.stdin.flush()

    def read_line(self, context: str) -> str:
        assert self.proc.stdout is not None
        line = self.proc.stdout.readline()
        if not line:
            stderr = self.proc.stderr.read() if self.proc.stderr else ""
            raise RuntimeError(f"EOF from engine during {context}; stderr={stderr}")
        line = line.rstrip("\r\n")
        if line.startswith("info string error:"):
            raise RuntimeError(f"engine rejected command during {context}: {line}")
        return line

    def read_until(self, prefix: str, context: str) -> list[str]:
        lines = []
        while True:
            line = self.read_line(context)
            lines.append(line)
            if line == prefix or line.startswith(prefix + " "):
                return lines

    def query_state(self, rules: str, sfen: str | None, moves: list[str]) -> str:
        self.send(f"setoption name RuleSet value {rules}")
        self.send("isready")
        self.read_until("readyok", context="isready for state")
        self.send("usinewgame")
        pos_cmd = f"position sfen {sfen}" if sfen else "position startpos"
        if moves:
            pos_cmd += " moves " + " ".join(moves)
        self.send(pos_cmd)
        self.send("state")
        lines = self.read_until("state", context="state query")
        return lines[-1]

    def run_mate(self, item: dict, node_budget: int) -> dict:
        ctx = f"position {item['id']} ({item['source']})"
        self.send(f"setoption name RuleSet value {item['rules']}")
        self.send("isready")
        self.read_until("readyok", context=f"isready for {ctx}")
        self.send("usinewgame")
        pos_cmd = f"position sfen {item['sfen']}" if item.get("sfen") else "position startpos"
        if item["moves"]:
            pos_cmd += " moves " + " ".join(item["moves"])
        self.send(pos_cmd)

        t0 = time.perf_counter_ns()
        self.send(f"go mate infinite nodes {node_budget}")
        lines = self.read_until("checkmate", context=f"go mate for {ctx}")
        wall_us = (time.perf_counter_ns() - t0) // 1_000

        checkmate_line = lines[-1]
        stats_lines = [l for l in lines if l.startswith("info string mate-stats ")]
        if len(stats_lines) != 1 or lines[-2] != stats_lines[0]:
            raise RuntimeError(f"expected exactly one mate-stats line immediately before checkmate in {ctx}: {lines}")
        stats = parse_mate_stats(stats_lines[0])
        return {
            "id": item["id"],
            "category": item["category"],
            "offset": item.get("offset"),
            "source": item["source"],
            "rules": item["rules"],
            "checkmate": checkmate_line,
            "wall_us": wall_us,
            "stats": stats,
        }

    def run_alphabeta(self, item: dict, depth: int) -> dict:
        ctx = f"alphabeta {item['id']}"
        self.send(f"setoption name RuleSet value {item['rules']}")
        self.send("isready")
        self.read_until("readyok", context=ctx)
        self.send("usinewgame")
        pos_cmd = f"position sfen {item['sfen']}" if item.get("sfen") else "position startpos"
        if item["moves"]:
            pos_cmd += " moves " + " ".join(item["moves"])
        self.send(pos_cmd)
        self.send(f"go depth {depth}")
        lines = self.read_until("bestmove", context=ctx)
        score = None
        for l in lines:
            if l.startswith("info depth ") and " score " in l:
                parts = l.split()
                si = parts.index("score")
                score = f"{parts[si + 1]} {parts[si + 2]}"
        return {"id": item["id"], "bestmove": lines[-1], "score": score}

    def close(self) -> None:
        if self.proc.poll() is None:
            try:
                self.send("quit")
                self.proc.wait(timeout=5)
            except Exception:
                self.proc.kill()


def build_corpus(repo_root: Path, engine: UsiEngine, per_source_games: int) -> tuple[list[dict], dict]:
    ltc_games = extract_selfplay_games(
        repo_root / "data/matches/move-ordering-all-ltc.tar.zst", "move-ordering-all-ltc"
    )
    stc_games = extract_selfplay_games(
        repo_root / "data/matches/move-ordering-all-stc.tar.zst", "move-ordering-all-stc"
    )
    selfplay_all = ltc_games + stc_games

    lishogi_candidates, _ = extract_lishogi_games(repo_root / "data/lishogi/games.ndjson", None)

    sampled_selfplay = deterministic_sample(selfplay_all, per_source_games, "selfplay-mate")

    # Verify lishogi games finish by win royal-capture under Rules::LISHOGI and check whether twin E1=false had prior mate.
    lishogi_pool = deterministic_sample(lishogi_candidates, per_source_games * 3, "lishogi-royal-capture")
    verified_lishogi = []
    twin_rules = "L1,L2,P0,P3,R1,E3"  # Rules::LISHOGI without E1
    prior_mate_count = 0
    direct_capture_count = 0
    for game_id, rules, moves in lishogi_pool:
        if len(verified_lishogi) >= per_source_games:
            break
        try:
            end_state = engine.query_state(rules, None, moves)
        except RuntimeError:
            continue
        if not end_state.endswith("royal-capture"):
            continue
        # Check twin without E1: if an earlier move already ended the game by mate, query_state on all moves will fail or end earlier.
        prior_mate = False
        try:
            twin_state = engine.query_state(twin_rules, None, moves[:-1])
            if " status win " in twin_state and twin_state.endswith(" mate"):
                prior_mate = True
        except RuntimeError:
            # Rejected position because game already ended earlier in twin rules (prior mate!)
            prior_mate = True
        kind = "prior_mate" if prior_mate else "no_prior_mate"
        if prior_mate:
            prior_mate_count += 1
        else:
            direct_capture_count += 1
        verified_lishogi.append((game_id, rules, moves, kind))

    initial_sfen = (
        "lfcsgekgscfl/a1b1txot1b1a/mvrhdqndhrvm/pppppppppppp/3i4i3/12/12/"
        "3I4I3/PPPPPPPPPPPP/MVRHDNQDHRVM/A1B1TOXT1B1A/LFCSGKEGSCFL b - 1"
    )
    corpus = list(MANDATORY_REGRESSIONS)
    offsets = [1, 3, 5, 11]

    for game_id, rules, moves in sampled_selfplay:
        for d in offsets:
            if len(moves) > d:
                corpus.append(
                    {
                        "id": f"sp_{len(corpus):04d}_d{d}",
                        "category": "selfplay",
                        "offset": d,
                        "source": f"{game_id} (end-{d}, total_plies={len(moves)})",
                        "rules": rules,
                        "sfen": initial_sfen,
                        "moves": moves[:-d],
                    }
                )

    for game_id, rules, moves, kind in verified_lishogi:
        for d in offsets:
            if len(moves) > d:
                corpus.append(
                    {
                        "id": f"li_{len(corpus):04d}_d{d}",
                        "category": f"lishogi_{kind}",
                        "offset": d,
                        "source": f"{game_id} ({kind}, end-{d}, total_plies={len(moves)})",
                        "rules": rules,
                        "sfen": initial_sfen,
                        "moves": moves[:-d],
                    }
                )

    meta = {
        "selfplay_total_mate_games_len_ge_12": len(selfplay_all),
        "selfplay_sampled_games": len(sampled_selfplay),
        "lishogi_sampled_games": len(verified_lishogi),
        "lishogi_sampled_prior_mate_games": prior_mate_count,
        "lishogi_sampled_no_prior_mate_games": direct_capture_count,
        "handcrafted_count": len(MANDATORY_REGRESSIONS),
        "total_positions": len(corpus),
    }
    return corpus, meta


def summarize_results(results: list[dict]) -> dict:
    regular = [r for r in results if "error" not in r["stats"]]
    unsupported = [r for r in results if "error" in r["stats"]]

    verified_counts = Counter(r["stats"]["verified"] for r in regular)
    core_counts = Counter(r["stats"]["core"] for r in regular)
    unsupported_counts = Counter(r["stats"]["error"] for r in unsupported)

    total_contradictions = sum(int(r["stats"]["contradictions"]) for r in regular)
    total_visits = sum(int(r["stats"]["visits"]) for r in regular)
    total_nodes = sum(int(r["stats"]["nodes"]) for r in regular)
    total_research_nodes = sum(int(r["stats"]["research_nodes"]) for r in regular)
    total_verifier_pos = sum(int(r["stats"]["verifier_positions"]) for r in regular)
    total_store_failures = sum(int(r["stats"]["store_failures"]) for r in regular)
    total_researches = sum(int(r["stats"]["researches"]) for r in regular)
    total_core_us = sum(int(r["stats"]["core_us"]) for r in regular)
    total_verify_us = sum(int(r["stats"]["verify_us"]) for r in regular)
    total_research_us = sum(int(r["stats"]["research_us"]) for r in regular)
    total_solve_us = sum(int(r["stats"]["total_us"]) for r in regular)
    total_wall_us = sum(int(r["wall_us"]) for r in results)

    # Verification breakdown separated by core proof vs core disproof
    ver_by_claim = {}
    for claim in ("mate", "nomate"):
        started = [
            r for r in regular
            if r["stats"]["core"] == claim and r["stats"]["verification"] != "not_started"
        ]
        n_started = len(started)
        passed = sum(1 for r in started if r["stats"]["verification"] == "passed")
        rejected = sum(1 for r in started if r["stats"]["verification"] == "rejected")
        incomplete = sum(1 for r in started if r["stats"]["verification"] == "incomplete")
        completed = passed + rejected
        ver_by_claim[claim] = {
            "started": n_started,
            "passed": passed,
            "rejected": rejected,
            "incomplete": incomplete,
            "completed": completed,
            "completion_rate": (completed / n_started) if n_started > 0 else None,
            "pass_rate": (passed / n_started) if n_started > 0 else None,
            "rejected_reasons": dict(
                Counter(r["stats"]["reason"] for r in started if r["stats"]["verification"] == "rejected")
            ),
            "incomplete_reasons": dict(
                Counter(r["stats"]["reason"] for r in started if r["stats"]["verification"] == "incomplete")
            ),
        }

    not_started_reasons = Counter(
        r["stats"]["reason"] for r in regular if r["stats"]["verification"] == "not_started"
    )

    solved_nodes = sorted(
        int(r["stats"]["nodes"])
        for r in regular
        if r["stats"]["verified"] in ("mate", "nomate")
    )

    def pct(vals: list[int], q: float) -> int | None:
        if not vals:
            return None
        idx = min(len(vals) - 1, max(0, int(round((len(vals) - 1) * q))))
        return vals[idx]

    by_group = defaultdict(list)
    for r in regular:
        key = f"{r['category']}:end-{r['offset']}" if r.get("offset") else r["category"]
        by_group[key].append(r)

    group_table = {}
    for k, items in sorted(by_group.items()):
        vc = Counter(r["stats"]["verified"] for r in items)
        group_table[k] = {
            "count": len(items),
            "mate": vc["mate"],
            "nomate": vc["nomate"],
            "unknown": vc["unknown"],
            "solved_rate": (vc["mate"] + vc["nomate"]) / len(items),
        }

    return {
        "total_positions": len(results),
        "evaluated_positions": len(regular),
        "unsupported_positions": len(unsupported),
        "unsupported_reasons": dict(unsupported_counts),
        "verified_counts": dict(verified_counts),
        "core_counts": dict(core_counts),
        "solved_count": verified_counts["mate"] + verified_counts["nomate"],
        "solved_rate": (verified_counts["mate"] + verified_counts["nomate"]) / len(regular) if regular else 0.0,
        "contradictions": total_contradictions,
        "totals": {
            "visits": total_visits,
            "nodes": total_nodes,
            "research_nodes": total_research_nodes,
            "verifier_positions": total_verifier_pos,
            "store_failures": total_store_failures,
            "researches": total_researches,
            "core_us": total_core_us,
            "verify_us": total_verify_us,
            "research_us": total_research_us,
            "total_us": total_solve_us,
            "wall_us": total_wall_us,
            "nodes_per_sec": (total_nodes * 1_000_000 / total_solve_us) if total_solve_us > 0 else 0.0,
            "visits_per_sec": (total_visits * 1_000_000 / total_solve_us) if total_solve_us > 0 else 0.0,
        },
        "verification_by_claim": ver_by_claim,
        "not_started_reasons": dict(not_started_reasons),
        "solved_nodes_distribution": {
            "count": len(solved_nodes),
            "min": solved_nodes[0] if solved_nodes else None,
            "p25": pct(solved_nodes, 0.25),
            "median": int(statistics.median(solved_nodes)) if solved_nodes else None,
            "p75": pct(solved_nodes, 0.75),
            "p90": pct(solved_nodes, 0.90),
            "max": solved_nodes[-1] if solved_nodes else None,
        },
        "by_group": group_table,
    }


def check_mandatory_regressions(results: list[dict]) -> list[str]:
    by_id = {r["id"]: r for r in results}
    failures = []
    for spec in MANDATORY_REGRESSIONS:
        r = by_id[spec["id"]]
        st = r["stats"]
        if "error" in st:
            failures.append(f"{spec['id']}: unexpected error={st['error']}")
            continue
        if (
            st["verified"] != spec["expected_verified"]
            or st["verification"] != spec["expected_verification"]
            or st["reason"] != spec["expected_reason"]
        ):
            failures.append(
                f"{spec['id']}: expected ({spec['expected_verified']}, {spec['expected_verification']}, {spec['expected_reason']}), "
                f"got ({st['verified']}, {st['verification']}, {st['reason']})"
            )
    return failures


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--engine", type=Path, required=True)
    ap.add_argument("--eval-file", type=Path, default=None)
    ap.add_argument("--repo-root", type=Path, default=Path("."))
    ap.add_argument("--corpus", type=Path, required=True)
    ap.add_argument("--extract-per-source", type=int, default=0)
    ap.add_argument("--nodes", type=int, default=200_000)
    ap.add_argument("--hash-mib", type=int, default=256)
    ap.add_argument("--compare-hash-mib", type=int, default=16)
    ap.add_argument("--alphabeta-depth", type=int, default=6)
    ap.add_argument("--out", type=Path, required=True)
    args = ap.parse_args()

    eval_file = args.eval_file or (args.repo_root / "crates/minase/nets/test-layer-stack.bin")

    if args.extract_per_source > 0:
        eng = UsiEngine(args.engine, eval_file, 16)
        try:
            corpus, meta = build_corpus(args.repo_root, eng, args.extract_per_source)
        finally:
            eng.close()
        args.corpus.parent.mkdir(parents=True, exist_ok=True)
        args.corpus.write_text(
            json.dumps({"meta": meta, "positions": corpus}, ensure_ascii=False, indent=2) + "\n",
            encoding="utf-8",
        )
    else:
        loaded = json.loads(args.corpus.read_text(encoding="utf-8"))
        meta = loaded["meta"]
        corpus = loaded["positions"]

    # Primary run (e.g. USI_Hash = 256 MiB)
    eng_main = UsiEngine(args.engine, eval_file, args.hash_mib)
    try:
        main_results = [eng_main.run_mate(item, args.nodes) for item in corpus]
    finally:
        eng_main.close()

    reg_failures = check_mandatory_regressions(main_results)
    summary_main = summarize_results(main_results)

    # Secondary TT capacity invariance run (e.g. USI_Hash = 16 MiB)
    invariance = None
    if args.compare_hash_mib > 0:
        eng_cmp = UsiEngine(args.engine, eval_file, args.compare_hash_mib)
        try:
            cmp_results = [eng_cmp.run_mate(item, args.nodes) for item in corpus]
        finally:
            eng_cmp.close()
        summary_cmp = summarize_results(cmp_results)
        flips = []
        for r1, r2 in zip(main_results, cmp_results):
            v1 = r1["stats"].get("verified")
            v2 = r2["stats"].get("verified")
            if {v1, v2} == {"mate", "nomate"}:
                flips.append({"id": r1["id"], "main": v1, "compare": v2})
        invariance = {
            "compare_hash_mib": args.compare_hash_mib,
            "summary": summary_cmp,
            "mate_nomate_flips": len(flips),
            "flip_details": flips,
        }

    # Alpha-beta comparison diagnostic
    ab_diag = None
    if args.alphabeta_depth > 0:
        eng_ab = UsiEngine(args.engine, eval_file, 16)
        try:
            ab_mate_count = 0
            ab_mate_solver_nomate = 0
            ab_mate_solver_mate = 0
            ab_mate_solver_unknown = 0
            ab_mate_solver_nomate_ids = []
            for item, mr in zip(corpus, main_results):
                if "error" in mr["stats"]:
                    continue
                ab = eng_ab.run_alphabeta(item, args.alphabeta_depth)
                sc = ab["score"] or ""
                if sc.startswith("mate +") or (sc.startswith("mate ") and not sc.startswith("mate -")):
                    ab_mate_count += 1
                    ver = mr["stats"]["verified"]
                    if ver == "mate":
                        ab_mate_solver_mate += 1
                    elif ver == "nomate":
                        ab_mate_solver_nomate += 1
                        ab_mate_solver_nomate_ids.append(
                            {"id": item["id"], "source": item["source"], "ab_score": sc}
                        )
                    else:
                        ab_mate_solver_unknown += 1
        finally:
            eng_ab.close()
        ab_diag = {
            "depth": args.alphabeta_depth,
            "eval_file": str(eval_file),
            "ab_positive_mate_count": ab_mate_count,
            "solver_verified_mate": ab_mate_solver_mate,
            "solver_verified_nomate": ab_mate_solver_nomate,
            "solver_verified_unknown": ab_mate_solver_unknown,
            "solver_nomate_details": ab_mate_solver_nomate_ids,
        }

    report = {
        "engine": str(args.engine),
        "eval_file": str(eval_file),
        "nodes_budget": args.nodes,
        "hash_mib": args.hash_mib,
        "corpus_meta": meta,
        "mandatory_regression_failures": reg_failures,
        "summary": summary_main,
        "hash_invariance": invariance,
        "alphabeta_diagnostic": ab_diag,
    }
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")

    if reg_failures:
        print(f"ERROR: mandatory regression failures: {reg_failures}", file=sys.stderr)
        return 1
    if summary_main["contradictions"] != 0:
        print(f"ERROR: contradictions={summary_main['contradictions']}", file=sys.stderr)
        return 1
    if invariance and invariance["mate_nomate_flips"] != 0:
        print(f"ERROR: TT hash invariance flips={invariance['mate_nomate_flips']}", file=sys.stderr)
        return 1
    print(json.dumps(summary_main, ensure_ascii=False, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
