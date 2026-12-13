#!/usr/bin/env python3
"""フェーズ0の試作測定・長編集合検証・判定スクリプト（mate-search-long-mates）。

サブコマンド:
- `prepare-long`: 「摩天楼」（第16図）と長編7作品（第10, 12, 20, 30, 60, 70, 90図）のHTMLを
  拡張SFENとUSI着手列へ変換し、別プロセスの審判（`RuleSet=JCSA`）で全手の合法性と最終手での
  攻め方勝利を検証する。問題データはリポジトリ外の `--out-data-dir` に書き、SFENと作意を含まない
  検証結果CSVだけを `--out-audit-csv` に書き出す。
- `run-cond`: 条件A、条件C、条件C2、条件V（4通りの切り分けを含む）、条件N、または作業7（履歴つきk=2401）を
  実行し、標準エラーの `probe-p0` 計数（最大深さ・打ち切りの葉の回数）を回収し、返された詰み手順を
  別プロセスの審判で再生検証して、SFENを含まないCSVと詳細JSONを書き出す。
- `speed-hash`: 作業5として、キーをそのまま使うハッシュ関数版と標準ライブラリ既定ハッシュ関数版の
  2つの試作2バイナリで「摩天楼」（256 MiB）を性能コア1個に固定して交互に5回ずつ解き、探索核の時間
  （`core_us`）を比較して判定規則1を評価する。
- `rss-matenro`: 作業6として、`/usr/bin/time -v` の下でUSIの `go mate` から「摩天楼」（256 MiB）を解き、
  最大常駐メモリ（Maximum resident set size）を記録する。
- `check-gates`: フェーズ0の判定規則1および判定規則2を一括検証し、`phase0-summary.json` を書き出す。
"""

from __future__ import annotations

import argparse
import csv
import json
import os
import queue
import re
import subprocess
import threading
import time
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

BASE_PIECES = {
    "ousan": "K",
    "gyoku": "K",
    "shishi": "N",
    "hon_ou": "Q",
    "zou": "E",
    "kin": "G",
    "gin": "S",
    "dou": "C",
    "hyou": "F",
    "yari": "L",
    "kirin": "O",
    "houou": "X",
    "tora": "T",
    "kaku": "B",
    "hensha": "A",
    "ryuu": "D",
    "mma": "H",
    "hisha": "R",
    "tate": "V",
    "yoko": "M",
    "hyoko": "P",
    "chuunin": "I",
}
PROMOTED_PIECES = {
    "taishi2": "E",
    "kimbisha2": "G",
    "tate2": "S",
    "yoko2": "C",
    "choro2": "F",
    "hakku2": "L",
    "shishi2": "O",
    "hon_ou2": "X",
    "shika2": "T",
    "mma2": "B",
    "kujira2": "A",
    "washi2": "D",
    "taka2": "H",
    "ryuu2": "R",
    "ushi2": "V",
    "ino2": "M",
    "tokin2": "P",
    "zou2": "I",
}
PROMOTED_BY_LETTER = {letter: name for name, letter in PROMOTED_PIECES.items()}

LONG_PROBLEMS_SPEC = (
    ("tumechu10", "第10図", 483, "https://www.asahi-net.or.jp/~xr9s-ymgc/tume/tumechu10.html"),
    ("tumechu12", "第12図", 1009, "https://www.asahi-net.or.jp/~xr9s-ymgc/tume/tumechu12.html"),
    ("tumechu20", "第20図", 455, "https://www.asahi-net.or.jp/~xr9s-ymgc/tume/tumechu20.html"),
    ("tumechu30", "第30図", 365, "https://www.asahi-net.or.jp/~xr9s-ymgc/tume/tumechu30.html"),
    ("tumechu60", "第60図", 1343, "https://www.asahi-net.or.jp/~xr9s-ymgc/tume/tumechu60.html"),
    ("tumechu70", "第70図", 307, "https://www.asahi-net.or.jp/~xr9s-ymgc/tume/tumechu70.html"),
    ("tumechu90", "第90図", 315, "https://www.asahi-net.or.jp/~xr9s-ymgc/tume/tumechu90.html"),
)
MATENRO_SPEC = (
    "tumechu16",
    "第16図（摩天楼）",
    3257,
    "https://www.asahi-net.or.jp/~xr9s-ymgc/tume/tumechu16.html",
)

STAT_16_KEYS = (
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
    "reuses",
    "core_us",
    "verify_us",
    "research_us",
    "total_us",
)
TIME_4_KEYS = frozenset(("core_us", "verify_us", "research_us", "total_us"))
DETERMINISTIC_12_KEYS = tuple(k for k in STAT_16_KEYS if k not in TIME_4_KEYS)
NUMERIC_12_KEYS = frozenset(STAT_16_KEYS) - frozenset(
    ("verified", "core", "verification", "reason")
)


def load_dhtml_page(path: Path) -> tuple[dict[int, list[str]], dict[int, str]]:
    source = path.read_bytes().decode("cp932", errors="ignore")
    files = {
        int(m[1]): re.findall(r"'(\w+)'", m[2])
        for m in re.finditer(r"shoki\[(\d+)\] = new Array\((.*?)\);", source)
    }
    moves = {
        int(m[1]): m[2]
        for m in re.finditer(r"^sk\[(\d+)\] = '(\w*)';", source, re.M)
        if m[2]
    }
    return files, moves


def board_to_sfen(board: list[list[str]], ply: int) -> str:
    rows: list[str] = []
    for rank in range(12):
        row = ""
        empty = 0
        for file in range(11, -1, -1):
            code = board[file][rank]
            if code == "aki":
                empty += 1
                continue
            if empty:
                row += str(empty)
                empty = 0
            defender = code.startswith("_")
            name = code.lstrip("_")
            letter = (
                "+" + PROMOTED_PIECES[name]
                if name in PROMOTED_PIECES
                else BASE_PIECES[name]
            )
            row += letter.lower() if defender else letter
        if empty:
            row += str(empty)
        rows.append(row)
    return "/".join(rows) + (" b" if ply % 2 == 0 else " w") + " - 1"


def sk_move_to_usi(move: str) -> str:
    sf, sr = int(move[0:2]), int(move[2:4])
    tf, tr = int(move[4:6]), int(move[6:8])
    promo = "+" if move[8:9] == "N" else ""
    return f"{sf}{chr(96 + sr)}{tf}{chr(96 + tr)}{promo}"


def position_after(
    files: dict[int, list[str]], moves: dict[int, str], count: int
) -> list[list[str]]:
    board = [files[file][:] for file in range(12)]
    for index in range(1, count + 1):
        move = moves[index]
        source = (int(move[0:2]) - 1, int(move[2:4]) - 1)
        target = (int(move[4:6]) - 1, int(move[6:8]) - 1)
        piece = board[source[0]][source[1]]
        if piece == "aki":
            raise ValueError(f"move {index}: empty origin")
        if move[8:9] == "N":
            prefix = "_" if piece.startswith("_") else ""
            piece = prefix + PROMOTED_BY_LETTER[BASE_PIECES[piece.lstrip("_")]]
            captured = move[9:]
        else:
            captured = move[8:]
        occupant = board[target[0]][target[1]]
        if (occupant.lstrip("_") if captured else occupant) != (captured or "aki"):
            raise ValueError(f"move {index}: capture mismatch")
        if piece.startswith("_") != (index % 2 == 0):
            raise ValueError(f"move {index}: wrong side")
        board[source[0]][source[1]] = "aki"
        board[target[0]][target[1]] = piece
    return board


def parse_kv(tokens: list[str], line: str) -> dict[str, str]:
    out: dict[str, str] = {}
    for tok in tokens:
        if "=" not in tok:
            raise ValueError(f"malformed token {tok!r} in {line!r}")
        k, v = tok.split("=", 1)
        if k in out:
            raise ValueError(f"duplicate key {k!r} in {line!r}")
        out[k] = v
    return out


def parse_mate_stats(line: str) -> dict[str, str | int]:
    prefix = "info string mate-stats "
    tokens = line[len(prefix) :].strip().split()
    kv = parse_kv(tokens, line)
    if "error" in kv:
        if len(kv) != 1:
            raise ValueError(f"mixed error in mate-stats: {line!r}")
        if kv["error"] == "tt_alloc_failed":
            raise RuntimeError(f"tt_alloc_failed: {line!r}")
        return {"error": kv["error"]}
    if tuple(kv.keys()) != STAT_16_KEYS:
        raise ValueError(f"unexpected mate-stats keys in {line!r}")
    return {k: (int(kv[k]) if k in NUMERIC_12_KEYS else kv[k]) for k in STAT_16_KEYS}


def parse_mate_stage(line: str) -> dict[str, str | int]:
    prefix = "info string mate-stage "
    kv = parse_kv(line[len(prefix) :].strip().split(), line)
    return {
        "name": kv["name"],
        "plies": int(kv["plies"]),
        "visits": int(kv["visits"]),
        "time_us": int(kv["time_us"]),
    }


def parse_mate_shortest(line: str) -> dict[str, str | int]:
    prefix = "info string mate-shortest "
    kv = parse_kv(line[len(prefix) :].strip().split(), line)
    out: dict[str, str | int] = {
        "status": kv["status"],
        "plies": int(kv["plies"]),
        "line": kv["line"],
    }
    if "reason" in kv:
        out["reason"] = kv["reason"]
    return out


def parse_probe_p0(line: str) -> dict[str, int]:
    prefix = "probe-p0 "
    if not line.startswith(prefix):
        raise ValueError(f"unexpected probe line: {line!r}")
    kv = parse_kv(line[len(prefix) :].strip().split(), line)
    return {k: int(v) for k, v in kv.items()}


class RefereeProcess:
    """探索とは別プロセスでUSIの `position` と `state` により手順を再生検証する審判。"""

    def __init__(self, binary: Path, core: str | None = None) -> None:
        cmd = [str(binary), "--protocol", "usi"]
        if core is not None:
            cmd = ["taskset", "-c", str(core)] + cmd
        self.proc = subprocess.Popen(
            cmd,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            text=True,
            bufsize=1,
        )
        self.send("usi")
        self.read_until("usiok", "usi")

    def send(self, cmd: str) -> None:
        assert self.proc.stdin is not None
        self.proc.stdin.write(cmd + "\n")
        self.proc.stdin.flush()

    def read_until(self, prefix: str, ctx: str) -> str:
        assert self.proc.stdout is not None
        while True:
            line = self.proc.stdout.readline()
            if not line:
                raise RuntimeError(f"EOF from referee during {ctx}")
            s = line.rstrip("\r\n")
            if s.startswith("info string error:") or s.startswith("error"):
                raise RuntimeError(f"referee error during {ctx}: {s}")
            if s == prefix or s.startswith(prefix + " "):
                return s

    def verify_line(
        self,
        rules: str,
        sfen: str | None,
        base_moves: list[str],
        line_moves: list[str],
        expected_plies: int | None,
        label: str,
    ) -> str:
        if not line_moves:
            raise RuntimeError(f"{label}: empty mate line")
        if expected_plies is not None and len(line_moves) != expected_plies:
            raise RuntimeError(
                f"{label}: expected {expected_plies} moves, got {len(line_moves)}"
            )
        plies = len(line_moves)
        pos_base = f"position sfen {sfen}" if sfen else "position startpos"
        self.send(f"setoption name RuleSet value {rules}")

        self.send("usinewgame")
        if base_moves:
            self.send(f"{pos_base} moves {' '.join(base_moves)}")
        else:
            self.send(pos_base)
        self.send("state")
        st_root = self.read_until("state", f"{label} root")
        if not st_root.endswith(" status ongoing"):
            raise RuntimeError(f"{label}: root is not ongoing: {st_root}")
        root_tokens = st_root.split()
        status_idx = root_tokens.index("status")
        turn_tok = root_tokens[status_idx - 1]
        if turn_tok not in ("b", "w"):
            raise RuntimeError(f"{label}: unexpected turn token in {st_root}")
        attacker_color = "black" if turn_tok == "b" else "white"

        if plies > 1:
            self.send("usinewgame")
            prefix_all = base_moves + line_moves[:-1]
            self.send(f"{pos_base} moves {' '.join(prefix_all)}")
            self.send("state")
            st_before = self.read_until("state", f"{label} before end")
            if not st_before.endswith(" status ongoing"):
                raise RuntimeError(
                    f"{label}: ended early before ply {plies}: {st_before}"
                )

        self.send("usinewgame")
        full_all = base_moves + line_moves
        self.send(f"{pos_base} moves {' '.join(full_all)}")
        self.send("state")
        st_end = self.read_until("state", f"{label} at end")
        if f" status win {attacker_color} " not in st_end:
            raise RuntimeError(
                f"{label}: expected win for {attacker_color} at ply {plies}, got {st_end}"
            )
        return st_end.split(" status ", 1)[1]

    def close(self) -> None:
        if self.proc.poll() is None:
            try:
                self.send("quit")
                self.proc.wait(timeout=5)
            except Exception:
                self.proc.kill()


class PersistentUsiWorker:
    """1ワーカー1プロセスで複数問を順に解くUSIワーカー（標準エラーのprobe-p0行も非同期回収）。"""

    def __init__(
        self,
        binary: Path,
        eval_file: Path,
        hash_mib: int,
        goal: str,
        core: str | None,
        extra_env: dict[str, str] | None = None,
    ) -> None:
        cmd = [str(binary), "--protocol", "usi"]
        if core is not None:
            cmd = ["taskset", "-c", str(core)] + cmd
        env = os.environ.copy()
        if extra_env:
            env.update(extra_env)
        self.proc = subprocess.Popen(
            cmd,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            bufsize=1,
            env=env,
        )
        self.probe_queue: queue.Queue[str] = queue.Queue()
        self.other_stderr: list[str] = []
        self._stderr_thread = threading.Thread(target=self._drain_stderr, daemon=True)
        self._stderr_thread.start()

        self.current_rules: str | None = None
        self.hash_mib = hash_mib
        self.goal = goal
        self.eval_file = eval_file
        self.ready = False

        self.send("usi")
        self.read_until("usiok", "usi")
        # αβ側の常駐置換表のメモリ消費を抑えるため最初は1 MiBでisreadyを済ませ、直後にUSI_Hashを目的値にする
        self.send("setoption name RuleSet value JCSA")
        self.current_rules = "JCSA"
        self.send("setoption name USI_Hash value 1")
        self.send(f"setoption name EvalFile value {eval_file}")
        self.send(f"setoption name MateGoal value {goal}")
        self.send("isready")
        self.read_until("readyok", "isready")
        if hash_mib != 1:
            self.send(f"setoption name USI_Hash value {hash_mib}")
        self.ready = True

    def _drain_stderr(self) -> None:
        assert self.proc.stderr is not None
        for raw in self.proc.stderr:
            s = raw.rstrip("\r\n")
            if s.startswith("probe-p0 "):
                self.probe_queue.put(s)
            elif s:
                self.other_stderr.append(s)

    def send(self, cmd: str) -> None:
        assert self.proc.stdin is not None
        self.proc.stdin.write(cmd + "\n")
        self.proc.stdin.flush()

    def read_until(self, prefix: str, ctx: str) -> list[str]:
        assert self.proc.stdout is not None
        lines: list[str] = []
        while True:
            line = self.proc.stdout.readline()
            if not line:
                raise RuntimeError(
                    f"EOF during {ctx}; stderr={self.other_stderr[-10:]}"
                )
            s = line.rstrip("\r\n")
            if s.startswith("info string error:") or s.startswith("error"):
                raise RuntimeError(f"engine error during {ctx}: {s}")
            lines.append(s)
            if s == prefix or s.startswith(prefix + " "):
                return lines

    def solve(
        self,
        pid: str,
        rules: str,
        sfen: str | None,
        base_moves: list[str],
        go_cmd: str,
        expect_probe: bool,
    ) -> dict:
        if rules != self.current_rules:
            self.send(f"setoption name RuleSet value {rules}")
            self.current_rules = rules
        self.send("usinewgame")
        pos_cmd = f"position sfen {sfen}" if sfen else "position startpos"
        if base_moves:
            pos_cmd += " moves " + " ".join(base_moves)
        self.send(pos_cmd)
        t0 = time.perf_counter_ns()
        self.send(go_cmd)
        lines = self.read_until("checkmate", f"{pid} go mate")
        wall_us = (time.perf_counter_ns() - t0) // 1_000

        stats_lines = [l for l in lines if l.startswith("info string mate-stats ")]
        if len(stats_lines) != 1:
            raise RuntimeError(f"{pid}: expected 1 mate-stats line, got {stats_lines}")
        stats = parse_mate_stats(stats_lines[0])

        stages = [
            parse_mate_stage(l) for l in lines if l.startswith("info string mate-stage ")
        ]
        shortest_lines = [
            l for l in lines if l.startswith("info string mate-shortest ")
        ]
        shortest = parse_mate_shortest(shortest_lines[0]) if shortest_lines else None

        checkmate_line = lines[-1]
        tokens = checkmate_line.split()
        if tokens[0] != "checkmate":
            raise RuntimeError(f"{pid}: missing checkmate line: {checkmate_line!r}")
        if len(tokens) == 2 and tokens[1] in ("nomate", "timeout"):
            reply_kind = tokens[1]
            moves: list[str] = []
        else:
            reply_kind = "mate"
            moves = tokens[1:]

        probe: dict[str, int] | None = None
        if expect_probe and "error" not in stats:
            try:
                probe_line = self.probe_queue.get(timeout=5.0)
            except queue.Empty as exc:
                raise RuntimeError(f"{pid}: missing probe-p0 stderr line") from exc
            probe = parse_probe_p0(probe_line)

        if "error" not in stats and stats["contradictions"] != 0:
            raise RuntimeError(f"{pid}: contradictions={stats['contradictions']} != 0")

        return {
            "id": pid,
            "rules": rules,
            "stats": stats,
            "stages": stages,
            "shortest": shortest,
            "reply_kind": reply_kind,
            "moves": moves,
            "probe": probe,
            "wall_us": wall_us,
        }

    def close(self) -> None:
        if self.proc.poll() is None:
            try:
                self.send("quit")
                self.proc.wait(timeout=5)
            except Exception:
                self.proc.kill()


def ensure_page(pages_dir: Path, name: str, url: str) -> Path:
    pages_dir.mkdir(parents=True, exist_ok=True)
    dest = pages_dir / f"{name}.html"
    if not dest.exists():
        with urllib.request.urlopen(url, timeout=30) as resp:
            dest.write_bytes(resp.read())
    return dest


def cmd_prepare_long(args: argparse.Namespace) -> int:
    ref = RefereeProcess(args.referee_engine)
    audit_rows: list[dict[str, str | int]] = []
    long_rows: list[dict[str, str | int]] = []
    try:
        # 摩天楼（第16図）
        m_id, m_diag, m_plies, m_url = MATENRO_SPEC
        m_page = ensure_page(args.pages_dir, m_id, m_url)
        m_files, m_moves = load_dhtml_page(m_page)
        m_sfen0 = board_to_sfen(position_after(m_files, m_moves, 0), 0)
        m_usi_moves = [sk_move_to_usi(m_moves[i]) for i in range(1, m_plies + 1)]
        m_end = ref.verify_line("JCSA", m_sfen0, [], m_usi_moves, m_plies, m_id)

        k = 2401
        prefix_len = m_plies - k
        m_sfen_k2401 = board_to_sfen(position_after(m_files, m_moves, prefix_len), prefix_len)
        m_prefix_k2401 = m_usi_moves[:prefix_len]

        args.out_data_dir.mkdir(parents=True, exist_ok=True)
        (args.out_data_dir / "matenro.json").write_text(
            json.dumps(
                {
                    "id": m_id,
                    "diagram": m_diag,
                    "plies": m_plies,
                    "sfen": m_sfen0,
                    "k2401_prefix_len": prefix_len,
                    "sfen_k2401_no_history": m_sfen_k2401,
                    "prefix_moves_k2401": m_prefix_k2401,
                },
                ensure_ascii=False,
                indent=2,
            ),
            encoding="utf-8",
        )
        print(f"{m_id} ({m_plies} plies): referee replay OK ({m_end})")

        # 長編集合（7作品）
        for pid, diag, plies, url in LONG_PROBLEMS_SPEC:
            page = ensure_page(args.pages_dir, pid, url)
            files, moves = load_dhtml_page(page)
            if len(moves) != plies:
                raise RuntimeError(f"{pid}: expected {plies} moves in page, got {len(moves)}")
            sfen0 = board_to_sfen(position_after(files, moves, 0), 0)
            usi_moves = [sk_move_to_usi(moves[i]) for i in range(1, plies + 1)]
            try:
                end_status = ref.verify_line("JCSA", sfen0, [], usi_moves, plies, pid)
                passed = True
            except Exception as exc:
                end_status = f"failed: {exc}"
                passed = False
            audit_rows.append(
                {
                    "id": pid,
                    "diagram": diag,
                    "plies": plies,
                    "replay_passed": "true" if passed else "false",
                    "end_status": end_status,
                }
            )
            if passed:
                long_rows.append(
                    {"id": pid, "diagram": diag, "plies": plies, "sfen": sfen0}
                )
            print(f"{pid} ({diag}, {plies} plies): passed={passed} ({end_status})")
    finally:
        ref.close()

    with (args.out_data_dir / "long_problems.csv").open(
        "w", encoding="utf-8", newline=""
    ) as fh:
        w = csv.DictWriter(fh, fieldnames=["id", "diagram", "plies", "sfen"])
        w.writeheader()
        w.writerows(long_rows)

    args.out_audit_csv.parent.mkdir(parents=True, exist_ok=True)
    with args.out_audit_csv.open("w", encoding="utf-8", newline="") as fh:
        w = csv.DictWriter(
            fh, fieldnames=["id", "diagram", "plies", "replay_passed", "end_status"]
        )
        w.writeheader()
        w.writerows(audit_rows)

    print(f"Long problem set size: {len(long_rows)} / {len(LONG_PROBLEMS_SPEC)}")
    return 0


def run_items_parallel(
    items: list[dict],
    binary: Path,
    referee_binary: Path,
    eval_file: Path,
    hash_mib: int,
    goal: str,
    nodes: int,
    cores: list[str],
    expect_probe: bool,
    extra_env: dict[str, str] | None = None,
) -> list[dict]:
    workers_q: queue.Queue[PersistentUsiWorker] = queue.Queue()
    workers = [
        PersistentUsiWorker(binary, eval_file, hash_mib, goal, c, extra_env=extra_env)
        for c in cores
    ]
    for w in workers:
        workers_q.put(w)

    go_cmd = f"go mate infinite nodes {nodes}"

    def task(idx_item: tuple[int, dict]) -> tuple[int, dict]:
        idx, item = idx_item
        w = workers_q.get()
        try:
            rec = w.solve(
                item["id"],
                item["rules"],
                item["sfen"],
                item.get("moves", []),
                go_cmd,
                expect_probe=expect_probe,
            )
            return idx, rec
        finally:
            workers_q.put(w)

    results: list[tuple[int, dict]] = []
    try:
        with ThreadPoolExecutor(max_workers=len(cores)) as ex:
            for pair in ex.map(task, enumerate(items)):
                results.append(pair)
    finally:
        for w in workers:
            w.close()

    results.sort(key=lambda pair: pair[0])
    records = [rec for _, rec in results]

    # 返されたすべての詰み手順を別プロセスの審判で再生検証する
    ref = RefereeProcess(referee_binary, core=cores[0])
    replayed = 0
    try:
        for item, rec in zip(items, records, strict=True):
            st = rec["stats"]
            if "error" in st:
                continue
            if st["verified"] == "mate":
                expected_plies = None
                if rec["shortest"] is not None:
                    expected_plies = int(rec["shortest"]["plies"])
                ref.verify_line(
                    item["rules"],
                    item["sfen"],
                    item.get("moves", []),
                    rec["moves"],
                    expected_plies,
                    f"{item['id']} ({hash_mib}MiB)",
                )
                replayed += 1
            rec["replay_verified"] = st["verified"] == "mate"
    finally:
        ref.close()

    print(
        f"Completed {len(records)} items (hash={hash_mib}MiB, goal={goal}, nodes={nodes}, replayed_mates={replayed})"
    )
    return records


def write_records_csv(out_csv: Path, records: list[dict], include_shortest: bool) -> None:
    out_csv.parent.mkdir(parents=True, exist_ok=True)
    fields = [
        "id",
        "rules",
        "error",
        *STAT_16_KEYS,
        "research_node_ratio",
        "answer_len",
        "replay_verified",
        "max_depth",
        "cutoff_leaves",
        "cutoff_at_limit",
        "cutoff_in_expand",
        "bounded_cutoffs",
    ]
    if include_shortest:
        fields.extend(["shortest_status", "shortest_plies", "shortest_line", "shortest_reason"])

    with out_csv.open("w", encoding="utf-8", newline="") as fh:
        w = csv.DictWriter(fh, fieldnames=fields)
        w.writeheader()
        for rec in records:
            st = rec["stats"]
            row: dict[str, str | int | float] = {"id": rec["id"], "rules": rec["rules"]}
            if "error" in st:
                row["error"] = st["error"]
                for k in STAT_16_KEYS:
                    row[k] = ""
                row["research_node_ratio"] = ""
            else:
                row["error"] = ""
                for k in STAT_16_KEYS:
                    row[k] = st[k]
                nodes_val = int(st["nodes"])
                rnodes_val = int(st["research_nodes"])
                row["research_node_ratio"] = (
                    f"{rnodes_val / nodes_val:.6f}" if nodes_val > 0 else "0.000000"
                )
            row["answer_len"] = len(rec["moves"])
            row["replay_verified"] = "true" if rec.get("replay_verified") else "false"
            probe = rec.get("probe")
            if probe is not None:
                row["max_depth"] = probe["max_depth"]
                row["cutoff_leaves"] = probe["cutoff_leaves"]
                row["cutoff_at_limit"] = probe["cutoff_at_limit"]
                row["cutoff_in_expand"] = probe["cutoff_in_expand"]
                row["bounded_cutoffs"] = probe["bounded_cutoffs"]
            else:
                for pk in (
                    "max_depth",
                    "cutoff_leaves",
                    "cutoff_at_limit",
                    "cutoff_in_expand",
                    "bounded_cutoffs",
                ):
                    row[pk] = ""
            if include_shortest:
                sh = rec.get("shortest")
                if sh is not None:
                    row["shortest_status"] = sh["status"]
                    row["shortest_plies"] = sh["plies"]
                    row["shortest_line"] = sh["line"]
                    row["shortest_reason"] = sh.get("reason", "")
                else:
                    row["shortest_status"] = ""
                    row["shortest_plies"] = ""
                    row["shortest_line"] = ""
                    row["shortest_reason"] = ""
            w.writerow(row)


def strip_moves_for_public_json(records: list[dict], keep_moves: bool) -> list[dict]:
    out = []
    for rec in records:
        c = dict(rec)
        c["answer_len"] = len(rec["moves"])
        if not keep_moves:
            del c["moves"]
        out.append(c)
    return out


def cmd_run_cond(args: argparse.Namespace) -> int:
    cores = [c.strip() for c in args.cores.split(",") if c.strip()]
    referee_bin = args.referee_engine or args.engine
    cond = args.cond

    if cond == "cond-a":
        rows = list(csv.DictReader(args.positions.open("r", encoding="utf-8", newline="")))
        items = [{"id": r["id"], "rules": "JCSA", "sfen": r["sfen"], "moves": []} for r in rows]
        records = run_items_parallel(
            items, args.engine, referee_bin, args.eval_file, 256, "any", 2_000_000, cores, args.expect_probe
        )
        write_records_csv(args.out_csv, records, include_shortest=False)
        args.out_json.write_text(json.dumps({"cond": cond, "records": records}, indent=2), encoding="utf-8")

    elif cond == "cond-c":
        cdata = json.loads(args.corpus.read_text(encoding="utf-8"))
        citems = cdata["positions"] if isinstance(cdata, dict) else cdata
        items = [
            {
                "id": it["id"],
                "rules": it["rules"],
                "sfen": it.get("base_sfen", it.get("sfen")),
                "moves": it.get("moves", []),
            }
            for it in citems
        ]
        by_hash: dict[str, list[dict]] = {}
        for hm in (256, 16):
            recs = run_items_parallel(
                items, args.engine, referee_bin, args.eval_file, hm, "any", 200_000, cores, args.expect_probe
            )
            by_hash[str(hm)] = recs
            csv_path = args.out_csv.parent / f"{args.out_csv.stem}-{hm}mib.csv"
            write_records_csv(csv_path, recs, include_shortest=False)
        args.out_json.write_text(json.dumps({"cond": cond, "by_hash": by_hash}, indent=2), encoding="utf-8")

    elif cond == "cond-c2":
        cdata = json.loads(args.corpus.read_text(encoding="utf-8"))
        citems = cdata["positions"] if isinstance(cdata, dict) else cdata
        items = [
            {
                "id": it["id"],
                "rules": it["rules"],
                "sfen": it.get("base_sfen", it.get("sfen")),
                "moves": it.get("moves", []),
            }
            for it in citems
        ]
        records = run_items_parallel(
            items, args.engine, referee_bin, args.eval_file, 256, "shortest", 200_000, cores, args.expect_probe
        )
        write_records_csv(args.out_csv, records, include_shortest=True)
        args.out_json.write_text(json.dumps({"cond": cond, "records": records}, indent=2), encoding="utf-8")

    elif cond == "cond-n":
        rows = list(csv.DictReader(args.long_problems.open("r", encoding="utf-8", newline="")))
        items = [{"id": r["id"], "rules": "JCSA", "sfen": r["sfen"], "moves": []} for r in rows]
        records = run_items_parallel(
            items, args.engine, referee_bin, args.eval_file, 256, "any", 20_000_000, cores, args.expect_probe
        )
        write_records_csv(args.out_csv, records, include_shortest=False)
        args.out_json.write_text(
            json.dumps({"cond": cond, "records": strip_moves_for_public_json(records, keep_moves=False)}, indent=2),
            encoding="utf-8",
        )

    elif cond == "cond-v":
        matenro = json.loads(args.matenro_json.read_text(encoding="utf-8"))
        item = {"id": matenro["id"], "rules": "JCSA", "sfen": matenro["sfen"], "moves": []}
        all_rows: list[dict] = []
        # 256, 64, 16 MiB (試作2の標準構成)
        for hm in (256, 64, 16):
            recs = run_items_parallel(
                [item], args.engine, referee_bin, args.eval_file, hm, "any", 10_000_000, [cores[0]], args.expect_probe
            )
            rec = recs[0]
            rec["id"] = f"matenro_{hm}mib_4way_skip1"
            all_rows.append(rec)

        # 256 MiB での 2x2 切り分け（4連想+スキップあり は上で実行済みなので残る3通りを実行）
        if args.run_ablation:
            combos = [
                ("matenro_256mib_1way_skip0", {"P0_TT_WAYS": "1", "P0_SKIP_BACK_EDGE": "0"}),
                ("matenro_256mib_1way_skip1", {"P0_TT_WAYS": "1", "P0_SKIP_BACK_EDGE": "1"}),
                ("matenro_256mib_4way_skip0", {"P0_TT_WAYS": "4", "P0_SKIP_BACK_EDGE": "0"}),
            ]
            for label, env in combos:
                recs = run_items_parallel(
                    [item],
                    args.engine,
                    referee_bin,
                    args.eval_file,
                    256,
                    "any",
                    10_000_000,
                    [cores[0]],
                    args.expect_probe,
                    extra_env=env,
                )
                rec = recs[0]
                rec["id"] = label
                all_rows.append(rec)

        write_records_csv(args.out_csv, all_rows, include_shortest=False)
        args.out_json.write_text(
            json.dumps({"cond": cond, "records": strip_moves_for_public_json(all_rows, keep_moves=False)}, indent=2),
            encoding="utf-8",
        )

    elif cond == "step7-history-k2401":
        matenro = json.loads(args.matenro_json.read_text(encoding="utf-8"))
        # 開始局面からの着手列つき（履歴あり）と、比較用のSFENのみ（履歴なし）の両方を16 MiB・訪問数1,000万（および参考3,000万）で記録
        cases = [
            (
                "k2401_with_history_16mib_10m",
                matenro["sfen"],
                matenro["prefix_moves_k2401"],
                10_000_000,
            ),
            (
                "k2401_no_history_16mib_10m",
                matenro["sfen_k2401_no_history"],
                [],
                10_000_000,
            ),
        ]
        all_rows = []
        for label, sfen, bmoves, budget in cases:
            item = {"id": label, "rules": "JCSA", "sfen": sfen, "moves": bmoves}
            recs = run_items_parallel(
                [item], args.engine, referee_bin, args.eval_file, 16, "any", budget, [cores[0]], args.expect_probe
            )
            all_rows.append(recs[0])
        write_records_csv(args.out_csv, all_rows, include_shortest=False)
        args.out_json.write_text(
            json.dumps({"cond": cond, "records": strip_moves_for_public_json(all_rows, keep_moves=False)}, indent=2),
            encoding="utf-8",
        )
    else:
        raise ValueError(f"unknown cond: {cond}")
    return 0


def cmd_speed_hash(args: argparse.Namespace) -> int:
    matenro = json.loads(args.matenro_json.read_text(encoding="utf-8"))
    referee_bin = args.referee_engine or args.id_engine
    ref = RefereeProcess(referee_bin, core=args.core)

    rounds_out: list[dict] = []
    id_core_us: list[int] = []
    std_core_us: list[int] = []

    try:
        for r in range(1, args.rounds + 1):
            # 偶数ラウンドは順序を反転して交互測定の偏りを抑える
            order = (
                [("identity", args.id_engine), ("std_default", args.std_engine)]
                if r % 2 == 1
                else [("std_default", args.std_engine), ("identity", args.id_engine)]
            )
            for variant, bin_path in order:
                w = PersistentUsiWorker(
                    bin_path, args.eval_file, 256, "any", args.core
                )
                try:
                    rec = w.solve(
                        f"round{r}_{variant}",
                        "JCSA",
                        matenro["sfen"],
                        [],
                        "go mate infinite nodes 10000000",
                        expect_probe=False,
                    )
                finally:
                    w.close()
                st = rec["stats"]
                if st["verified"] != "mate":
                    raise RuntimeError(f"round {r} {variant}: failed to solve Matenro: {st}")
                ref.verify_line(
                    "JCSA", matenro["sfen"], [], rec["moves"], None, f"round{r}_{variant}"
                )
                cus = int(st["core_us"])
                if variant == "identity":
                    id_core_us.append(cus)
                else:
                    std_core_us.append(cus)
                row = {
                    "round": r,
                    "variant": variant,
                    "core_us": cus,
                    "verify_us": int(st["verify_us"]),
                    "research_us": int(st["research_us"]),
                    "total_us": int(st["total_us"]),
                    "visits": int(st["visits"]),
                    "nodes": int(st["nodes"]),
                    "store_failures": int(st["store_failures"]),
                    "answer_len": len(rec["moves"]),
                }
                rounds_out.append(row)
                print(
                    f"round {r} {variant:11s}: core_us={cus} ({cus/1e6:.3f}s) total_us={st['total_us']} visits={st['visits']}"
                )
    finally:
        ref.close()

    id_max = max(id_core_us)
    id_min = min(id_core_us)
    std_min = min(std_core_us)
    std_max = max(std_core_us)
    selected = "identity" if id_max < std_min else "std_default"

    args.out_csv.parent.mkdir(parents=True, exist_ok=True)
    with args.out_csv.open("w", encoding="utf-8", newline="") as fh:
        w = csv.DictWriter(
            fh,
            fieldnames=[
                "round",
                "variant",
                "core_us",
                "verify_us",
                "research_us",
                "total_us",
                "visits",
                "nodes",
                "store_failures",
                "answer_len",
            ],
        )
        w.writeheader()
        w.writerows(rounds_out)

    summary = {
        "rounds": args.rounds,
        "core": args.core,
        "identity_core_us": id_core_us,
        "std_default_core_us": std_core_us,
        "identity_min_us": id_min,
        "identity_max_us": id_max,
        "std_default_min_us": std_min,
        "std_default_max_us": std_max,
        "rule1_identity_max_lt_std_min": id_max < std_min,
        "selected_hasher": selected,
    }
    args.out_json.write_text(json.dumps(summary, indent=2), encoding="utf-8")
    print(
        f"Hash comparison: identity=[{id_min}, {id_max}] us vs std=[{std_min}, {std_max}] us -> selected={selected}"
    )
    return 0


def cmd_rss_matenro(args: argparse.Namespace) -> int:
    matenro = json.loads(args.matenro_json.read_text(encoding="utf-8"))
    time_file = args.out_json.with_suffix(".time.txt")
    cmd = [
        "/usr/bin/time",
        "-v",
        "-o",
        str(time_file),
        "taskset",
        "-c",
        str(args.core),
        str(args.engine),
        "--protocol",
        "usi",
    ]
    proc = subprocess.Popen(
        cmd,
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        bufsize=1,
    )

    def send(line: str) -> None:
        assert proc.stdin is not None
        proc.stdin.write(line + "\n")
        proc.stdin.flush()

    def read_until(prefix: str) -> list[str]:
        assert proc.stdout is not None
        out = []
        while True:
            l = proc.stdout.readline()
            if not l:
                raise RuntimeError("EOF in rss-matenro")
            s = l.rstrip("\r\n")
            out.append(s)
            if s == prefix or s.startswith(prefix + " "):
                return out

    send("usi")
    read_until("usiok")
    send("setoption name RuleSet value JCSA")
    send(f"setoption name EvalFile value {args.eval_file}")
    # USI_Hash と MateGoal は既定値（256 MiB, any）のまま
    send("isready")
    read_until("readyok")
    send(f"position sfen {matenro['sfen']}")
    send("go mate 60000")
    lines = read_until("checkmate")
    send("quit")
    proc.wait(timeout=10)

    stats_line = [l for l in lines if l.startswith("info string mate-stats ")][0]
    stats = parse_mate_stats(stats_line)
    if stats["verified"] != "mate":
        raise RuntimeError(f"rss-matenro did not solve Matenro: {stats}")
    moves = lines[-1].split()[1:]

    ref = RefereeProcess(args.referee_engine or args.engine, core=str(args.core))
    try:
        ref.verify_line("JCSA", matenro["sfen"], [], moves, None, "rss-matenro")
    finally:
        ref.close()

    time_text = time_file.read_text(encoding="utf-8")
    m = re.search(r"Maximum resident set size \(kbytes\):\s*(\d+)", time_text)
    if not m:
        raise RuntimeError(f"could not parse max RSS from {time_text}")
    max_rss_kib = int(m.group(1))
    out = {
        "max_rss_kib": max_rss_kib,
        "max_rss_mib": round(max_rss_kib / 1024.0, 2),
        "stats": stats,
        "answer_len": len(moves),
    }
    args.out_json.write_text(json.dumps(out, indent=2), encoding="utf-8")
    if time_file.exists():
        time_file.unlink()
    print(f"Matenro USI go mate max RSS: {max_rss_kib} KiB ({max_rss_kib/1024:.2f} MiB)")
    return 0


def check_cond_retention(base_recs: list[dict], cand_recs: list[dict], label: str) -> dict:
    base_by_id = {r["id"]: r for r in base_recs}
    cand_by_id = {r["id"]: r for r in cand_recs}
    lost: list[str] = []
    flipped: list[str] = []
    gained: list[str] = []
    base_solved = 0
    cand_solved = 0
    for pid, br in base_by_id.items():
        cr = cand_by_id[pid]
        bst = br["stats"]
        cst = cr["stats"]
        if "error" in bst:
            if cst.get("error") != bst["error"]:
                raise RuntimeError(f"{label} {pid}: error mismatch {bst} vs {cst}")
            continue
        bv = bst["verified"]
        cv = cst["verified"]
        if bv in ("mate", "nomate"):
            base_solved += 1
            if cv != bv:
                lost.append(f"{pid}: {bv} -> {cv}")
        if cv in ("mate", "nomate"):
            cand_solved += 1
            if bv not in ("mate", "nomate"):
                gained.append(f"{pid}: {bv} -> {cv}")
        if bv in ("mate", "nomate") and cv in ("mate", "nomate") and bv != cv:
            flipped.append(f"{pid}: {bv} -> {cv}")
    return {
        "label": label,
        "base_solved": base_solved,
        "cand_solved": cand_solved,
        "lost": lost,
        "flipped": flipped,
        "gained": gained,
        "passed": len(lost) == 0 and len(flipped) == 0,
    }


def check_c2_criterion8(base_recs: list[dict], cand_recs: list[dict]) -> dict:
    base_by_id = {r["id"]: r for r in base_recs}
    cand_by_id = {r["id"]: r for r in cand_recs}
    mate_lost: list[str] = []
    shortest_lost_or_changed: list[str] = []
    main_line_lost: list[str] = []
    main_line_differed: list[dict] = []

    base_exact = 0
    cand_exact = 0
    base_restored = 0
    cand_restored = 0

    for pid, br in base_by_id.items():
        cr = cand_by_id[pid]
        bst = br["stats"]
        cst = cr["stats"]
        if "error" in bst:
            continue
        if bst["verified"] == "mate" and cst["verified"] != "mate":
            mate_lost.append(pid)
        bsh = br.get("shortest")
        csh = cr.get("shortest")
        if bsh and bsh["status"] == "exact":
            base_exact += 1
            if not csh or csh["status"] != "exact" or csh["plies"] != bsh["plies"]:
                shortest_lost_or_changed.append(f"{pid}: base={bsh} cand={csh}")
        if csh and csh["status"] == "exact":
            cand_exact += 1
        if bsh and bsh["line"] == "restored":
            base_restored += 1
            if not csh or csh["line"] != "restored":
                main_line_lost.append(pid)
            elif br["moves"] != cr["moves"]:
                diff_idx = next(
                    i
                    for i, (m1, m2) in enumerate(zip(br["moves"], cr["moves"]))
                    if m1 != m2
                )
                main_line_differed.append(
                    {
                        "id": pid,
                        "plies": bsh["plies"],
                        "first_diff_ply": diff_idx,
                        "base_move": br["moves"][diff_idx],
                        "cand_move": cr["moves"][diff_idx],
                    }
                )
        if csh and csh["line"] == "restored":
            cand_restored += 1

    passed = (
        len(mate_lost) == 0
        and len(shortest_lost_or_changed) == 0
        and len(main_line_lost) == 0
    )
    return {
        "base_exact": base_exact,
        "cand_exact": cand_exact,
        "base_restored": base_restored,
        "cand_restored": cand_restored,
        "mate_lost": mate_lost,
        "shortest_lost_or_changed": shortest_lost_or_changed,
        "main_line_lost": main_line_lost,
        "main_line_differed": main_line_differed,
        "passed": passed,
    }


def cmd_check_gates(args: argparse.Namespace) -> int:
    long_rows = list(csv.DictReader(args.long_audit_csv.open("r", encoding="utf-8", newline="")))
    long_passed = [r["id"] for r in long_rows if r["replay_passed"] == "true"]

    base_a = json.loads(args.base_a.read_text(encoding="utf-8"))["records"]
    base_c = json.loads(args.base_c.read_text(encoding="utf-8"))["by_hash"]
    base_c2 = json.loads(args.base_c2.read_text(encoding="utf-8"))["records"]

    p1_a = json.loads(args.p1_a.read_text(encoding="utf-8"))["records"]
    p1_c = json.loads(args.p1_c.read_text(encoding="utf-8"))["by_hash"]

    p2_v = json.loads(args.p2_v.read_text(encoding="utf-8"))["records"]
    p2_n = json.loads(args.p2_n.read_text(encoding="utf-8"))["records"]
    p2_a = json.loads(args.p2_a.read_text(encoding="utf-8"))["records"]
    p2_c = json.loads(args.p2_c.read_text(encoding="utf-8"))["by_hash"]
    p2_c2 = json.loads(args.p2_c2.read_text(encoding="utf-8"))["records"]

    hash_cmp = json.loads(args.hash_json.read_text(encoding="utf-8"))
    rss_info = json.loads(args.rss_json.read_text(encoding="utf-8"))
    step7_info = json.loads(args.step7_json.read_text(encoding="utf-8"))["records"]

    p1_checks = {
        "cond_a": check_cond_retention(base_a, p1_a, "proto1 cond-a"),
        "cond_c_256": check_cond_retention(base_c["256"], p1_c["256"], "proto1 cond-c 256"),
        "cond_c_16": check_cond_retention(base_c["16"], p1_c["16"], "proto1 cond-c 16"),
    }
    p2_checks = {
        "cond_a": check_cond_retention(base_a, p2_a, "proto2 cond-a"),
        "cond_c_256": check_cond_retention(base_c["256"], p2_c["256"], "proto2 cond-c 256"),
        "cond_c_16": check_cond_retention(base_c["16"], p2_c["16"], "proto2 cond-c 16"),
        "cond_c2_retention": check_cond_retention(base_c2, p2_c2, "proto2 cond-c2"),
        "cond_c2_criterion8": check_c2_criterion8(base_c2, p2_c2),
    }

    v_standard = {
        r["id"]: r["stats"]["verified"]
        for r in p2_v
        if r["id"] in (
            "matenro_256mib_4way_skip1",
            "matenro_64mib_4way_skip1",
            "matenro_16mib_4way_skip1",
        )
    }
    crit4_passed = len(v_standard) == 3 and all(v == "mate" for v in v_standard.values())

    cond_n_solved = {
        r["id"]: r["stats"]["verified"]
        for r in p2_n
        if r["stats"].get("verified") in ("mate", "nomate")
    }

    # 基準で256手の打ち切りの葉を使った問題の集計
    def summarize_cutoffs(recs: list[dict]) -> list[dict]:
        used = []
        for r in recs:
            p = r.get("probe")
            if p and p["cutoff_leaves"] > 0:
                used.append(
                    {
                        "id": r["id"],
                        "verified": r["stats"].get("verified"),
                        "max_depth": p["max_depth"],
                        "cutoff_leaves": p["cutoff_leaves"],
                        "cutoff_at_limit": p["cutoff_at_limit"],
                        "cutoff_in_expand": p["cutoff_in_expand"],
                    }
                )
        return used

    base_cutoffs = {
        "cond_a": summarize_cutoffs(base_a),
        "cond_c_256": summarize_cutoffs(base_c["256"]),
        "cond_c_16": summarize_cutoffs(base_c["16"]),
        "cond_c2": summarize_cutoffs(base_c2),
    }

    all_passed = (
        len(long_passed) >= 1
        and all(c["passed"] for c in p1_checks.values())
        and crit4_passed
        and all(c["passed"] for c in p2_checks.values())
    )

    summary = {
        "all_gates_passed": all_passed,
        "long_set_count": len(long_passed),
        "long_set_ids": long_passed,
        "selected_hasher": hash_cmp["selected_hasher"],
        "hash_comparison": hash_cmp,
        "matenro_rss": rss_info,
        "crit4_cond_v": v_standard,
        "crit4_passed": crit4_passed,
        "cond_n_proto2_baseline": cond_n_solved,
        "proto1_checks": p1_checks,
        "proto2_checks": p2_checks,
        "baseline_256ply_cutoff_usage": base_cutoffs,
        "step7_history_k2401": step7_info,
    }
    args.out_json.parent.mkdir(parents=True, exist_ok=True)
    args.out_json.write_text(json.dumps(summary, indent=2, ensure_ascii=False), encoding="utf-8")
    print(f"Phase 0 gates: all_gates_passed={all_passed}, selected_hasher={hash_cmp['selected_hasher']}")
    if not all_passed:
        return 1
    return 0


def main() -> int:
    parser = argparse.ArgumentParser()
    sub = parser.add_subparsers(dest="cmd", required=True)

    p_prep = sub.add_parser("prepare-long")
    p_prep.add_argument("--pages-dir", type=Path, required=True)
    p_prep.add_argument("--referee-engine", type=Path, required=True)
    p_prep.add_argument("--out-data-dir", type=Path, required=True)
    p_prep.add_argument("--out-audit-csv", type=Path, required=True)
    p_prep.set_defaults(func=cmd_prepare_long)

    p_cond = sub.add_parser("run-cond")
    p_cond.add_argument(
        "--cond",
        choices=["cond-a", "cond-c", "cond-c2", "cond-n", "cond-v", "step7-history-k2401"],
        required=True,
    )
    p_cond.add_argument("--engine", type=Path, required=True)
    p_cond.add_argument("--referee-engine", type=Path)
    p_cond.add_argument("--eval-file", type=Path, required=True)
    p_cond.add_argument("--cores", type=str, default="16,17,18")
    p_cond.add_argument("--expect-probe", action="store_true")
    p_cond.add_argument("--run-ablation", action="store_true")
    p_cond.add_argument("--positions", type=Path)
    p_cond.add_argument("--corpus", type=Path)
    p_cond.add_argument("--long-problems", type=Path)
    p_cond.add_argument("--matenro-json", type=Path)
    p_cond.add_argument("--out-csv", type=Path, required=True)
    p_cond.add_argument("--out-json", type=Path, required=True)
    p_cond.set_defaults(func=cmd_run_cond)

    p_hash = sub.add_parser("speed-hash")
    p_hash.add_argument("--id-engine", type=Path, required=True)
    p_hash.add_argument("--std-engine", type=Path, required=True)
    p_hash.add_argument("--referee-engine", type=Path)
    p_hash.add_argument("--eval-file", type=Path, required=True)
    p_hash.add_argument("--matenro-json", type=Path, required=True)
    p_hash.add_argument("--core", type=str, default="0")
    p_hash.add_argument("--rounds", type=int, default=5)
    p_hash.add_argument("--out-csv", type=Path, required=True)
    p_hash.add_argument("--out-json", type=Path, required=True)
    p_hash.set_defaults(func=cmd_speed_hash)

    p_rss = sub.add_parser("rss-matenro")
    p_rss.add_argument("--engine", type=Path, required=True)
    p_rss.add_argument("--referee-engine", type=Path)
    p_rss.add_argument("--eval-file", type=Path, required=True)
    p_rss.add_argument("--matenro-json", type=Path, required=True)
    p_rss.add_argument("--core", type=str, default="0")
    p_rss.add_argument("--out-json", type=Path, required=True)
    p_rss.set_defaults(func=cmd_rss_matenro)

    p_gates = sub.add_parser("check-gates")
    p_gates.add_argument("--long-audit-csv", type=Path, required=True)
    p_gates.add_argument("--base-a", type=Path, required=True)
    p_gates.add_argument("--base-c", type=Path, required=True)
    p_gates.add_argument("--base-c2", type=Path, required=True)
    p_gates.add_argument("--p1-a", type=Path, required=True)
    p_gates.add_argument("--p1-c", type=Path, required=True)
    p_gates.add_argument("--p2-v", type=Path, required=True)
    p_gates.add_argument("--p2-n", type=Path, required=True)
    p_gates.add_argument("--p2-a", type=Path, required=True)
    p_gates.add_argument("--p2-c", type=Path, required=True)
    p_gates.add_argument("--p2-c2", type=Path, required=True)
    p_gates.add_argument("--hash-json", type=Path, required=True)
    p_gates.add_argument("--rss-json", type=Path, required=True)
    p_gates.add_argument("--step7-json", type=Path, required=True)
    p_gates.add_argument("--out-json", type=Path, required=True)
    p_gates.set_defaults(func=cmd_check_gates)

    args = parser.parse_args()
    return args.func(args)


if __name__ == "__main__":
    raise SystemExit(main())
