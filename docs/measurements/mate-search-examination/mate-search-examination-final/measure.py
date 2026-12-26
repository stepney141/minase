#!/usr/bin/env python3
"""詰み探索の測定条件を実行し、別プロセスの審判で返答を再生する。

python3 measure.py C --input corpus.json --engine minase-base --replay input \
    --referee-engine minase-base --eval-file net.bin --cores 0 --out out/base --hash 256
python3 measure.py P --input periodic-2507.sfen --engine minase-final --replay diagram \
    --referee-engine minase-base --eval-file net.bin --cores 0 --out out/final

`--input` に指定するファイルは S/V/MS/diag が matenro.json、N/NS が
long_problems.csv、C/C2 が corpus.json またはその対照の入力、A が positions.csv、
P が問題図の拡張SFENを1行に書いたファイル、残りが problems.csv。
`--hash` と `--problem` は条件内の部分集合だけを実行する。

`--replay` は返された手順の再生の方法を選ぶ。
`input` は入力の規則と着手列のもとで再生する（反復を対局の規則で裁定する版の手順に使う）。
`diagram` は、入力の着手列を適用した後の問題図の拡張SFENから、履歴なしで、
反復規則をR1に置き換えた規則で再生し、問題図以降に同じ局面が2回現れないことも確かめる
（問題図以降の同一局面の再出現を攻め方の失敗とする版の手順に使う）。
局面の比較では、拡張SFENの手数の欄を除く。

`--cook-goal` は、余詰の検査まで行う条件（L、M、T、P、M16、ME2）で使う探索目標を選ぶ。
`shortest_and_cooks` は現行の版の余詰の検査（mate-cook の行）、`examine` は検討
（mate-note と mate-notes の行）である。
条件M0は条件Mの目標を shortest にしたもの、条件M16は条件Mの置換表を16 MiBにしたものである。
`examine` では、注記に添えられた手順も別プロセスの審判で再生して確かめる。
`--mate-check any_royal` は、王手の条件（USIオプション MateCheck）を王駒1枚にして測る。
既定の all_royals ではオプションを送らないので、MateCheck を持たない基準の版も測れる。

条件Pは周期型の2,507手詰を余詰の検査まで1億訪問で解く。
条件ME2は条件Mの延長手数（MateCookExtraPlies）を2にしたもので、採否には使わない。
`diag` は摩天楼を256 MiB、3,000万訪問、目標 shortest で調べる。
診断用の実行ファイルは基準コミットを別のworktreeに取り出し、diag.patch を適用して作る。
MSDG_DIAG=1 を設定すると、標準エラーの計測行も取り込む。
条件K2は、作品集のうち受け方に醉象が1枚ある70問の醉象を太子に置き換えた入力を、256 MiB、
1問あたり200万訪問で解く。候補手の数は、candidates.patch を適用した実行ファイルに
MSE_DIAG=1 を設定して取り込む。
診断の表の占有数は工程の終点と工程内の最大値で、置換表は現世代のスロットだけを数える。
下界表の駒データはレコード数と別にバイトで数える。下界表の世代交代は登録拒否とは別に数える。
分岐の番号は、検証済みの上界の手順と初めて異なる着手の手数（1始まり）。
検証から呼ばれた再探索の既存経路は反復キーで照合し、その後の探索経路は着手を照合する。

結果は <タグ>-cond-<条件>.json/.csv と同名の -stages.csv に書く。
条件CのCSVは容量別に分かれる。工程行には製品が報告した累計時刻と訪問数を残す。
時刻の起点はUSIの探索時計で、表の確保を含む。stats.total_us は確保後からの時間。
any は工程行を出さないため、検証済みの詰みは終了統計でのみ観測できる。
余詰ありの cooks は余詰の存在を確定した時点で、余詰手順の仕上げは含まない。
"""

from __future__ import annotations

import argparse
import csv
import hashlib
import json
import os
import re
import subprocess
import tempfile
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
from dataclasses import dataclass, replace
from pathlib import Path
from time import perf_counter_ns


@dataclass(frozen=True)
class Condition:
    source: str
    count: int
    goal: str
    hashes: tuple[int, ...]
    budget: str
    persistent: bool = False
    extra_plies: int = 0


# 余詰の検査まで行う条件の目標。実行時に --cook-goal の値へ置き換える。
COOK_GOAL = "cook-goal"
COOK_GOALS = ("shortest_and_cooks", "examine")
CONDS = {
    "S": Condition("matenro", 3, "any", (256,), "60000"),
    "V": Condition("matenro", 1, "any", (256, 64, 16), "infinite nodes 10000000"),
    "N": Condition("long", 7, "any", (256,), "infinite nodes 20000000", True),
    "A": Condition("csv", 150, "any", (256,), "infinite nodes 2000000", True),
    "B": Condition("csv", 144, "any", (1024,), "300000"),
    "C": Condition("corpus", 338, "any", (256, 16), "infinite nodes 200000", True),
    "D": Condition("csv", 144, "any", (16,), "300000"),
    "C2": Condition("corpus", 338, "shortest", (256,), "infinite nodes 200000", True),
    "L": Condition("classic_five", 5, COOK_GOAL, (1024,), "infinite nodes 300000000"),
    "M": Condition("classic_known", 121, COOK_GOAL, (1024,), "infinite nodes 60000000"),
    "M0": Condition("classic_known", 121, "shortest", (1024,), "infinite nodes 60000000"),
    "M16": Condition("classic_known", 121, COOK_GOAL, (16,), "infinite nodes 60000000"),
    "T": Condition("classic_known", 121, COOK_GOAL, (1024,), "300000"),
    "NS": Condition("long", 7, "shortest", (1024,), "infinite nodes 200000000"),
    "MS": Condition("matenro", 1, "shortest", (4096,), "1800000"),
    "diag": Condition("matenro", 1, "shortest", (256,), "infinite nodes 30000000"),
    # フェーズ3の比較: 残り2,401手と残り1,601手の縮小版2問。TAILHは置換表を半分にした場合。
    "TAIL": Condition("long", 2, "shortest", (1024,), "infinite nodes 100000000"),
    "TAILH": Condition("long", 2, "shortest", (512,), "infinite nodes 100000000"),
    "P": Condition("periodic", 1, COOK_GOAL, (1024,), "infinite nodes 100000000"),
    "ME2": Condition("classic_known", 121, COOK_GOAL, (1024,),
                     "infinite nodes 60000000", extra_plies=2),
    # 受け方の王駒を2枚にした70問。王手の条件（--mate-check）ごとの探索量を比べる。
    "K2": Condition("csv", 70, COOK_GOAL, (256,), "infinite nodes 2000000"),
}
LONG_FIVE = ("kh31", "sm48", "sns09", "sns21", "sm44")
STAT_KEYS = (
    "verified", "core", "verification", "reason", "visits", "nodes", "research_nodes",
    "verifier_positions", "store_failures", "researches", "contradictions", "reuses",
    "core_us", "verify_us", "research_us", "total_us",
)
STAGES = ("exists", "upper", "shortest", "main_line", "cooks", "examined", "selected")
NOTE_KINDS = ("variation", "final_reply_variation", "cook", "non_limiting", "same_length_attack",
              "final_move_cook", "longer_cook", "undecided")
# 分岐の後が本手順と同じ手数で終わる注記。添えられた手順は、ちょうど最短手数で攻め方の勝ちになる。
SAME_LENGTH_KINDS = NOTE_KINDS[:6]
ROOT_ERRORS = {"invalid_defender_royals", "no_legal_moves"}
RSS_RE = re.compile(r"Maximum resident set size \(kbytes\): (\d+)")


def read_json(path):
    return json.loads(path.read_text(encoding="utf-8"))


def write_json(path, value):
    with path.open("x", encoding="utf-8") as f:
        json.dump(value, f, ensure_ascii=False, indent=2)
        f.write("\n")


def write_csv(path, fields, rows):
    with path.open("x", encoding="utf-8", newline="") as f:
        writer = csv.DictWriter(f, fieldnames=fields)
        writer.writeheader()
        writer.writerows(rows)


def sha256(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


@dataclass(frozen=True)
class Position:
    id: str
    rules: str
    sfen: str | None
    moves: tuple[str, ...] = ()

    def command(self, suffix=()):
        base = "position startpos" if self.sfen is None else f"position sfen {self.sfen}"
        moves = (*self.moves, *suffix)
        return base + (" moves " + " ".join(moves) if moves else "")


def load_positions(path, cond_name, condition, hash_mib):
    source = condition.source
    if source == "matenro":
        sfen = read_json(path)["sfen"]
        ids = [f"trial_{i}" for i in range(1, 4)] if cond_name == "S" else [
            f"matenro_{hash_mib}mib" if cond_name == "V" else "matenro"
        ]
        items = [Position(pid, "JCSA", sfen) for pid in ids]
    elif source == "periodic":
        items = [Position("periodic2507", "JCSA", path.read_text(encoding="utf-8").strip())]
    elif source == "corpus":
        rows = read_json(path)["positions"]
        items = [Position(row["id"], row["rules"],
                          row["base_sfen"] if "base_sfen" in row else row["sfen"],
                          tuple(row.get("moves", ()))) for row in rows]
    else:
        with path.open(encoding="utf-8", newline="") as f:
            rows = list(csv.DictReader(f))
        if source == "classic_five":
            by_id = {row["id"]: row for row in rows}
            rows = [by_id[pid] for pid in LONG_FIVE]
        elif source == "classic_known":
            rows = [row for row in rows if row["noted_unsolvable"] == "False" and row["id"] != "kh01"]
        items = [Position(row["id"], "JCSA", row["sfen"]) for row in rows]
    if len(items) != condition.count or len({item.id for item in items}) != len(items):
        raise ValueError(f"{path}: expected {condition.count} distinct positions for {cond_name}")
    return items


class Usi:
    def __init__(self, proc, stderr):
        self.proc, self.stderr = proc, stderr
        self.err_pos = 0

    def send(self, command):
        self.proc.stdin.write(command + "\n")
        self.proc.stdin.flush()

    def until(self, prefix):
        out = []
        while line := self.proc.stdout.readline():
            line = line.rstrip("\r\n")
            if line.startswith(("info string error:", "error")):
                raise RuntimeError(f"engine error waiting for {prefix}: {line}")
            out.append(line)
            if line == prefix or line.startswith(prefix + " "):
                return out
        raise RuntimeError(f"engine EOF waiting for {prefix}: {self.new_stderr()}")

    def new_stderr(self):
        self.stderr.seek(self.err_pos)
        text = self.stderr.read()
        self.err_pos = self.stderr.tell()
        return text

    def finish(self):
        self.send("quit")
        if self.proc.wait(timeout=60) != 0:
            raise RuntimeError(f"engine exited with {self.proc.returncode}: {self.new_stderr()}")

    def option(self, name, value):
        self.send(f"setoption name {name} value {value}")

    def position(self, item, suffix=()):
        self.send("usinewgame")
        self.send(item.command(suffix))

    def state(self, item, suffix=()):
        self.position(item, suffix)
        self.send("state")
        return self.until("state")[-1]

    def legal(self):
        self.send("moves")
        return self.until("moves")[-1].split()[1:]


@contextmanager
def usi(binary, core, scratch, rss=False, env=None):
    # Separate files keep a full diagnostic pipe from blocking the engine.
    with tempfile.TemporaryDirectory(dir=scratch) as temp:
        rss_path = Path(temp) / "time.txt"
        with (Path(temp) / "stderr.log").open("w+", encoding="utf-8") as stderr:
            cmd = ["taskset", "-c", str(core)]
            if rss:
                cmd += ["/usr/bin/time", "-v", "-o", str(rss_path)]
            cmd += [str(binary.resolve(strict=True)), "--protocol", "usi"]
            env = dict(os.environ if env is None else env, LC_ALL="C")
            with subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                  stderr=stderr, text=True, env=env, start_new_session=True) as proc:
                engine = Usi(proc, stderr)
                try:
                    engine.send("usi")
                    engine.until("usiok")
                    yield engine, rss_path
                    if proc.poll() is None:
                        engine.finish()
                    elif proc.returncode != 0:
                        raise RuntimeError(f"engine exited with {proc.returncode}: {engine.new_stderr()}")
                finally:
                    if proc.poll() is None:
                        os.killpg(proc.pid, 9)
                        proc.wait()


def r1_rules(rules):
    return ",".join("R1" if re.fullmatch(r"R\d", code) else code for code in rules.split(","))


def diagram_sfen(ref, item, suffix=()):
    ref.position(item, suffix)
    ref.send("d")
    lines = [line for line in ref.until("rights-zobrist") if line.startswith("sfen ")]
    if len(lines) != 1:
        raise ValueError(f"{item.id}: d did not print one sfen line")
    return lines[0].removeprefix("sfen ")


def diagram(ref, item):
    """入力の規則で着手列を適用した後の問題図を、履歴なし、反復規則R1の入力に直す。"""
    ref.option("RuleSet", item.rules)
    return Position(item.id, r1_rules(item.rules), diagram_sfen(ref, item))


def identity(sfen):
    board, side, lion, _move_number, deferred = sfen.split()
    return board, side, lion, deferred


def replay(ref, item, line, mode):
    if mode == "diagram":
        item = diagram(ref, item)
    ref.option("RuleSet", item.rules)
    if mode == "diagram":
        seen = set()
        for length in range(len(line) + 1):
            position = identity(diagram_sfen(ref, item, line[:length]))
            if position in seen:
                raise ValueError(f"{item.id}: the position after {length} plies recurs")
            seen.add(position)
    root = ref.state(item)
    if not root.endswith(" status ongoing") or not line:
        raise ValueError(f"{item.id}: invalid replay root or empty mate line")
    turn = root.split(" status ", 1)[0].split()[-1]
    winner = {"b": "black", "w": "white"}[turn]
    if len(line) > 1 and not ref.state(item, line[:-1]).endswith(" status ongoing"):
        raise ValueError(f"{item.id}: mate line ends early")
    win = f" status win {winner} "
    end = ref.state(item, line)
    if win not in end:
        raise ValueError(f"{item.id}: expected {winner} to win, got {end}")
    reason = end.split(win, 1)[1]
    if len(line) >= 2 and reason == "royal-capture":
        prefix = line[:-2]
        ref.position(item, prefix)
        for reply in ref.legal():
            suffix = [*prefix, reply]
            state = ref.state(item, suffix)
            if not state.endswith(" status ongoing"):
                if win in state:
                    continue
                # The opposing side ended the game without losing.
                return reason, True
            if not any(ref.state(item, [*suffix, move]).endswith(win + "royal-capture")
                       for move in ref.legal()):
                return reason, True
    return reason, False


def kv(text):
    out = {}
    for token in text.split():
        key, value = token.split("=", 1)
        if not key or not value or key in out:
            raise ValueError(f"invalid key/value in {text!r}")
        out[key] = int(value) if value.isdecimal() else value
    return out


def note_line(text):
    fields, sep, moves = text.partition(" moves ")
    note = kv(fields)
    note["line"] = moves.split()
    if (note.get("kind") not in NOTE_KINDS or not isinstance(note.get("ply"), int) or "move" not in note
            or (sep and not note["line"])):
        raise ValueError(text)
    return note


def parse_reply(item, hash_mib, goal, lines, stderr, wall_us, rss):
    stats = []
    stages = []
    notes = []
    shortest = cook = summary = None
    for line in lines[:-1]:
        match line.split(" ", 3):
            case ["info", "string", "mate-stats", text]:
                stats.append(kv(text))
            case ["info", "string", "mate-stage", text]:
                stage = kv(text)
                if (set(stage) != {"name", "plies", "visits", "time_us"}
                        or stage["name"] not in STAGES
                        or any(not isinstance(stage[k], int) for k in ("plies", "visits", "time_us"))):
                    raise ValueError(line)
                stages.append(dict(stage, raw=line))
            case ["info", "string", "mate-shortest", text] if shortest is None:
                shortest = kv(text)
            case ["info", "string", "mate-cook", text] if cook is None:
                fields, sep, moves = text.partition(" moves ")
                cook = kv(fields)
                if sep:
                    cook["moves"] = moves.split()
            case ["info", "string", "mate-note", text]:
                notes.append(dict(note_line(text), raw=line))
            case ["info", "string", "mate-notes", text] if summary is None:
                summary = dict(kv(text), raw=line)
            case ["info", "string", ("mate-shortest" | "mate-cook" | "mate-notes"), _]:
                raise ValueError(f"{item.id}: duplicate {line}")
    if len(stats) != 1:
        raise ValueError(f"{item.id}: expected one mate-stats line")
    stats, = stats
    error = stats.get("error")
    if error is not None:
        if error not in ROOT_ERRORS or len(stats) != 1:
            raise ValueError(f"{item.id}: {stats}")
    elif set(stats) != set(STAT_KEYS):
        raise ValueError(f"{item.id}: unexpected mate stats {stats}")
    if stats.get("contradictions") or any(row and row.get("reason") == "contradiction"
                                            for row in (stats, shortest, cook, summary, *notes)):
        raise ValueError(f"{item.id}: contradiction")
    if summary and any("contradiction" in str(v) for k, v in summary.items() if k != "raw"):
        raise ValueError(f"{item.id}: contradiction")
    if goal == "any" and (stages or shortest or cook):
        raise ValueError(f"{item.id}: unexpected shortest search output")
    if goal != "examine" and (notes or summary):
        raise ValueError(f"{item.id}: unexpected examination output")
    if goal == "examine" and cook:
        raise ValueError(f"{item.id}: unexpected mate-cook line")
    if notes and summary is None:
        raise ValueError(f"{item.id}: notes without a summary line")
    if summary and summary.get("status") != "not_started":
        for kind in NOTE_KINDS:
            if summary.get(kind) != sum(note["kind"] == kind for note in notes):
                raise ValueError(f"{item.id}: {kind} count differs from the note lines")
        if [(n["ply"]) for n in notes] != sorted(n["ply"] for n in notes):
            raise ValueError(f"{item.id}: notes are not ordered by ply")
    if any(a["visits"] > b["visits"] or a["time_us"] > b["time_us"] for a, b in zip(stages, stages[1:])):
        raise ValueError(f"{item.id}: stage clock or visits went backwards")
    moves = lines[-1].split()[1:]
    conclusion = stats.get("verified", "unknown")
    if conclusion == "mate":
        if not moves or moves[0] in ("nomate", "timeout", "notimplemented"):
            raise ValueError(f"{item.id}: missing mate line")
        if shortest and len(moves) != shortest["plies"] and shortest["line"] == "restored":
            raise ValueError(f"{item.id}: restored line has wrong length")
    else:
        expected = ["nomate"] if conclusion == "nomate" else ["timeout"]
        if moves != expected:
            raise ValueError(f"{item.id}: expected checkmate {expected}, got {moves}")
        moves = []
    diagnostic = [dict(kv(line.split(" ", 1)[1]), raw=line)
                  for line in stderr.splitlines() if line.startswith(("msdg-diag ", "mse-diag "))]
    return dict(id=item.id, hash_mib=hash_mib, rules=item.rules, stats=stats, error=error,
                stages=stages, shortest=shortest, cook=cook, notes=notes, notes_summary=summary,
                moves=moves, diag=diagnostic, wall_us=wall_us, max_rss_kib=rss)


def verify_note(ref, item, main, note, mode):
    """注記の分岐と、添えられた手順を確かめる。手順のない注記は分岐の位置だけを確かめる。"""
    ply, kind = note["ply"], note["kind"]
    if not 0 <= ply < len(main) or note["move"] == main[ply]:
        raise ValueError(f"{item.id}: note {kind} at ply {ply} does not branch off the main line")
    if not note["line"] and kind != "final_move_cook":
        return False
    moves = [*main[:ply], note["move"], *note["line"]]
    if kind in SAME_LENGTH_KINDS and len(moves) != len(main):
        raise ValueError(f"{item.id}: note {kind} at ply {ply} has {len(moves)} plies")
    if kind == "longer_cook" and not len(main) < len(moves) <= ply + 1 + note["plies"]:
        raise ValueError(f"{item.id}: longer cook at ply {ply} has {len(moves)} plies")
    if kind == "undecided":
        raise ValueError(f"{item.id}: undecided note carries a line")
    replay(ref, item, moves, mode)
    return True


def verify_replies(ref, items, results, mode):
    for item, result in zip(items, results, strict=True):
        result["replay_mode"] = mode
        if result["moves"]:
            reason, violation = replay(ref, item, result["moves"], mode)
            result.update(replay_verified=True, final_win_reason=reason,
                          trailing_escape_violation=violation)
            if violation:
                raise ValueError(f"{item.id}: final check could be escaped")
        cook = result["cook"]
        if cook and cook["status"] == "found":
            moves, ply = cook["moves"], cook["ply"]
            main = result["moves"]
            if (len(moves) != cook["plies"] or len(moves) > cook["limit"]
                    or not 0 <= ply < min(len(main), len(moves)) or moves[:ply] != main[:ply]
                    or moves[ply] != cook["move"] or moves[ply] == main[ply]):
                raise ValueError(f"{item.id}: invalid cook line")
            reason, violation = replay(ref, item, moves, mode)
            result.update(cook_replay_verified=True, cook_final_win_reason=reason,
                          cook_trailing_escape_violation=violation)
            if violation:
                raise ValueError(f"{item.id}: final cook check could be escaped")
        if result["notes"]:
            result["note_lines_replayed"] = sum(
                verify_note(ref, item, result["moves"], note, mode) for note in result["notes"])


def setup(engine, rules, cfg, hash_mib, eval_file, legacy_s, mate_check="all_royals"):
    engine.option("RuleSet", rules)
    if mate_check != "all_royals":
        engine.option("MateCheck", mate_check)
    if not legacy_s:
        engine.option("USI_Hash", 1)
        engine.option("MateGoal", cfg.goal)
        engine.option("MateCookExtraPlies", cfg.extra_plies)
        if cfg.goal != "examine":
            engine.option("MateCookFinalMove", "false")
    engine.option("EvalFile", eval_file)
    engine.send("isready")
    engine.until("readyok")
    if not legacy_s:
        engine.option("USI_Hash", hash_mib)


def solve(engine, item, budget):
    engine.position(item)
    started = perf_counter_ns()
    engine.send(f"go mate {budget}")
    lines = engine.until("checkmate")
    return lines, (perf_counter_ns() - started) // 1000


def collect(args, cfg, hash_mib, items, *, fresh=False, env=None):
    # Fixed lanes are deterministic, and each engine is pinned to just one core.
    def work(core, lane):
        rows = []
        if cfg.persistent and not fresh:
            with usi(args.engine, core, args.out.parent, env=env) as (engine, _):
                setup(engine, "JCSA", cfg, hash_mib, args.eval_file, False, args.mate_check)
                rules = "JCSA"
                for item in lane:
                    if rules != item.rules:
                        rules = item.rules
                        engine.option("RuleSet", rules)
                    lines, wall = solve(engine, item, cfg.budget)
                    rows.append(parse_reply(item, hash_mib, cfg.goal, lines, engine.new_stderr(), wall, None))
        else:
            for item in lane:
                with usi(args.engine, core, args.out.parent, rss=True, env=env) as (engine, time_path):
                    setup(engine, item.rules, cfg, hash_mib, args.eval_file, args.cond == "S", args.mate_check)
                    lines, wall = solve(engine, item, cfg.budget)
                    engine.finish()
                    match = RSS_RE.search(time_path.read_text(encoding="utf-8"))
                    if match is None:
                        raise ValueError(f"{item.id}: GNU time did not report RSS")
                    rows.append(parse_reply(item, hash_mib, cfg.goal, lines, engine.new_stderr(), wall, int(match[1])))
        return rows

    cores = args.cores[:len(items)]
    with ThreadPoolExecutor(max_workers=len(cores)) as ex:
        jobs = [ex.submit(work, core, items[i::len(cores)]) for i, core in enumerate(cores)]
        by_id = {r["id"]: r for job in jobs for r in job.result()}
    results = [by_id[item.id] for item in items]
    with usi(args.referee_engine, cores[0], args.out.parent) as (ref, _):
        verify_replies(ref, items, results, args.replay)
    return results


def csv_rows(results):
    for r in results:
        by_name = {s["name"]: s for s in r["stages"]}
        yield dict(id=r["id"], hash_mib=r["hash_mib"], rules=r["rules"],
                   **{k: r["stats"].get(k) for k in STAT_KEYS}, error=r["error"],
                   answer_len=len(r["moves"]), wall_us=r["wall_us"], max_rss_kib=r["max_rss_kib"],
                   shortest_status=r["shortest"]["status"] if r["shortest"] else None,
                   shortest_plies=r["shortest"]["plies"] if r["shortest"] else None,
                   line_status=r["shortest"]["line"] if r["shortest"] else None,
                   cook_status=r["cook"]["status"] if r["cook"] else None,
                   **{f"notes_{key}": (r["notes_summary"] or {}).get(key)
                      for key in ("status", "selection", "selection_reason", "examined_from",
                                  "examined_reason", "branches", "longer", "longer_from", "longer_reason",
                                  *NOTE_KINDS, "not_same_length", "shorter_variation", "final_unescaping")},
                   note_lines_replayed=r.get("note_lines_replayed"),
                   upper_updates=sum(s["name"] == "upper" for s in r["stages"]),
                   **{f"stage_{stage}_{key}": by_name[stage][key] if stage in by_name else None
                      for stage in STAGES if stage != "upper" for key in ("plies", "visits", "time_us")},
                   replay_verified=r.get("replay_verified", False),
                   cook_replay_verified=r.get("cook_replay_verified", False))


def outputs(prefix, results):
    rows = list(csv_rows(results))
    write_csv(prefix.with_name(prefix.name + ".csv"), list(rows[0]), rows)
    write_csv(prefix.with_name(prefix.name + "-stages.csv"),
              ["id", "hash_mib", "sequence", "name", "plies", "visits", "time_us", "raw"],
              (dict(id=r["id"], hash_mib=r["hash_mib"], sequence=i, **s)
               for r in results for i, s in enumerate(r["stages"], 1)))


def parse_cores(text):
    cores = tuple(map(int, text.split(",")))
    if len(set(cores)) != len(cores) or not set(cores) <= os.sched_getaffinity(0):
        raise argparse.ArgumentTypeError("cores must be distinct and available")
    return cores


def common_args(parser):
    for arg in ("input", "referee-engine", "eval-file", "out"):
        parser.add_argument(f"--{arg}", required=True, type=Path)
    parser.add_argument("cond", choices=CONDS)
    parser.add_argument("--hash", type=int, action="append")
    parser.add_argument("--problem", action="append")
    parser.add_argument("--mate-check", default="all_royals", choices=("all_royals", "any_royal"))


def selection(args):
    cfg = CONDS[args.cond]
    hashes = args.hash if args.hash is not None else cfg.hashes
    if len(set(hashes)) != len(hashes) or not set(hashes) <= set(cfg.hashes):
        raise ValueError(f"{args.cond}: choose distinct hash sizes from {cfg.hashes}")
    modes = []
    for hash_mib in hashes:
        items = load_positions(args.input, args.cond, cfg, hash_mib)
        if args.problem is not None:
            wanted = set(args.problem)
            items = [item for item in items if item.id in wanted]
            if len(items) != len(args.problem):
                raise ValueError(f"{args.cond}/{hash_mib}: unknown or repeated problem ID")
        modes.append((hash_mib, items))
    return cfg, modes


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    common_args(parser)
    parser.add_argument("--engine", required=True, type=Path)
    parser.add_argument("--cores", required=True, type=parse_cores)
    parser.add_argument("--replay", required=True, choices=("input", "diagram"))
    parser.add_argument("--cook-goal", required=True, choices=COOK_GOALS)
    args = parser.parse_args()
    cfg, modes = selection(args)
    if cfg.goal == COOK_GOAL:
        cfg = replace(cfg, goal=args.cook_goal)
    if cfg.source == "matenro" and len(args.cores) != 1:
        parser.error("S, V, MS and diag must use one core")
    args.out.parent.mkdir(parents=True, exist_ok=True)
    prefix = args.out.with_name(f"{args.out.name}-cond-{args.cond.lower()}")
    json_path = prefix.with_name(prefix.name + ".json")
    csv_prefixes = ([prefix.with_name(f"{prefix.name}-{size}mib") for size, _ in modes]
                    if args.cond == "C" else [prefix])
    paths = [json_path, *(p.with_name(p.name + ".csv") for p in csv_prefixes),
             *(p.with_name(p.name + "-stages.csv") for p in csv_prefixes)]
    existing = [str(p) for p in paths if p.exists()]
    if existing:
        parser.error(f"output already exists: {', '.join(existing)}")
    hashes = {key: sha256(getattr(args, key)) for key in ("input", "engine", "referee_engine", "eval_file")}
    started = perf_counter_ns()
    batches = [collect(args, cfg, size, items) for size, items in modes]
    records = [r for batch in batches for r in batch]
    for p, batch in zip(csv_prefixes, batches if args.cond == "C" else [records], strict=True):
        outputs(p, batch)
    write_json(json_path, dict(cond=args.cond, goal=cfg.goal, mate_check=args.mate_check,
                               budget=cfg.budget, cores=args.cores,
                               replay=args.replay, sha256=hashes,
                               wall_us=(perf_counter_ns() - started) // 1000, records=records))
    print(f"{json_path}: {len(records)} records")


if __name__ == "__main__":
    main()
