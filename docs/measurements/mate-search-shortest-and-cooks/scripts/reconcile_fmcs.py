#!/usr/bin/env python3
"""minase（条件S・条件T）とfmcs（作品集測定記録およびout.fmo）の全123問照合スクリプト。

設計書「検証」節の規則に従い、最短の手数と余詰の有無のそれぞれについて双方が結論を確定した問題を照合し、
すべての食い違いについて (1) 何を比べたか、(2) どこで判断が分かれたか（審判での再生結果とfmcsの記録の対応）、
(3) その差が結論に効いたことの3点を機械的に検証してJSONと要約表を出力する。
"""

from __future__ import annotations

import argparse
import csv
import json
import re
import subprocess
from pathlib import Path


def hex_to_usi(h: str) -> str:
    assert len(h) == 2, f"invalid hex square: {h}"
    f_ch, r_ch = h[0].lower(), h[1].lower()
    file_num = int(f_ch, 16)
    rank_num = int(r_ch, 16)
    assert 1 <= file_num <= 12 and 1 <= rank_num <= 12, f"out of range: {h}"
    return f"{file_num}{chr(ord('a') + rank_num - 1)}"


def split_usi_move(mv: str) -> tuple[str, str | None, str, bool]:
    prom = mv.endswith("+")
    core = mv[:-1] if prom else mv
    sqs = re.findall(r"\d+[a-l]", core)
    if len(sqs) == 2:
        return sqs[0], None, sqs[1], prom
    if len(sqs) == 3:
        return sqs[0], sqs[1], sqs[2], prom
    raise ValueError(f"cannot split USI move: {mv}")


def parse_fmo(fmo_path: Path) -> dict:
    text = fmo_path.read_bytes().decode("cp932", errors="replace")
    lines = [ln.strip() for ln in text.splitlines() if ln.strip()]

    # 本手順ブロック：「... まで <N>手」で終わる連続行を抽出
    main_tokens: list[str] = []
    collecting: list[str] = []
    mate_plies: int | None = None
    notes: list[dict] = []

    move_token_re = re.compile(
        r"^(?:(?:同|[1-9a-cA-C]{2})(?:-(?:同|[1-9a-cA-C]{2}))?[^<0-9a-cA-C-]+<[1-9a-cA-C]{2}|(?:同|[1-9a-cA-C]{2})-[1-9a-cA-C]{2}[^<0-9a-cA-C-]+居)$"
    )
    note_re = re.compile(r"^(変化|非限定|余詰)：(\d+)手目〔([^〕]+)〕(.*)$")
    final_re = re.compile(r"^(最終手前変化|最終手余詰)〔([^〕]+)〕$")

    for ln in lines:
        m_note = note_re.match(ln)
        if m_note:
            notes.append(
                {
                    "kind": m_note.group(1),
                    "move_no": int(m_note.group(2)),
                    "ply": int(m_note.group(2)) - 1,
                    "fmo_move": m_note.group(3),
                    "rest": m_note.group(4).strip(),
                    "raw": ln,
                }
            )
            continue
        m_fin = final_re.match(ln)
        if m_fin:
            notes.append(
                {
                    "kind": m_fin.group(1),
                    "move_no": None,
                    "ply": None,
                    "fmo_move": m_fin.group(2),
                    "rest": "",
                    "raw": ln,
                }
            )
            continue

        parts = ln.split()
        if parts and all(move_token_re.match(tok) for tok in parts):
            collecting.extend(parts)
            continue
        if len(parts) >= 2 and parts[-2] == "まで" and parts[-1].endswith("手"):
            prefix_moves = parts[:-2]
            if all(move_token_re.match(tok) for tok in prefix_moves) and (collecting or prefix_moves):
                collecting.extend(prefix_moves)
                if not main_tokens:
                    main_tokens = collecting
                    mate_plies = int(parts[-1][:-1])
                collecting = []
                continue
        collecting = []

    return {
        "mate_plies": mate_plies,
        "main_tokens": main_tokens,
        "notes": notes,
        "raw_lines": lines,
    }


class RefereeDriver:
    def __init__(self, engine: Path) -> None:
        self.proc = subprocess.Popen(
            [str(engine), "--protocol", "usi"],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
            bufsize=1,
        )
        assert self.proc.stdin and self.proc.stdout
        self.send("setoption name RuleSet value JCSA")

    def send(self, cmd: str) -> None:
        assert self.proc.stdin
        self.proc.stdin.write(cmd + "\n")
        self.proc.stdin.flush()

    def query_one(self, cmd: str, prefix: str) -> str:
        self.send(cmd)
        assert self.proc.stdout
        while True:
            ln = self.proc.stdout.readline()
            if not ln:
                raise RuntimeError(f"EOF waiting for {prefix}")
            ln = ln.strip()
            if ln.startswith(prefix):
                return ln

    def set_pos(self, sfen: str, moves: list[str]) -> str:
        self.send("usinewgame")
        if moves:
            self.send(f"position sfen {sfen} moves {' '.join(moves)}")
        else:
            self.send(f"position sfen {sfen}")
        line = self.query_one("state", "state ")
        idx = line.find(" status ")
        if idx < 0:
            raise RuntimeError(f"missing status in state output: {line}")
        return line[idx + 1 :]


    def legal_moves(self, sfen: str, moves: list[str]) -> list[str]:
        st = self.set_pos(sfen, moves)
        if st != "status ongoing":
            return []
        line = self.query_one("moves", "moves")
        return line.split()[1:]

    def resolve_fmo_token(
        self, sfen: str, prefix_moves: list[str], token: str, prev_to_sq: str | None
    ) -> tuple[str, str]:
        """fmoの着手トークンをminase合法手（USI表記）へ解決し、(usi_move, to_sq)を返す。"""
        if "<" not in token and token.endswith("居") and "-" in token:
            mid_part, rest = token.split("-", 1)
            mid_sq = prev_to_sq if mid_part == "同" else hex_to_usi(mid_part)
            origin_sq = hex_to_usi(rest[:2])
            from_sq = origin_sq
            to_sq = origin_sq
            prom = False
        else:
            body, from_hex = token.split("<")
            from_sq = hex_to_usi(from_hex)
            prom = body.endswith("成")
            if "-" in body:
                mid_part, rest = body.split("-", 1)
                mid_sq = prev_to_sq if mid_part == "同" else hex_to_usi(mid_part)
                dest_part = "同" if rest.startswith("同") else rest[:2]
                to_sq = mid_sq if dest_part == "同" else hex_to_usi(dest_part)
            else:
                dest_part = "同" if body.startswith("同") else body[:2]
                mid_sq = None
                to_sq = prev_to_sq if dest_part == "同" else hex_to_usi(dest_part)
        assert to_sq is not None

        legals = self.legal_moves(sfen, prefix_moves)
        prom_s = "+" if prom else ""
        candidates = []
        if mid_sq is not None:
            cand3 = f"{from_sq}{mid_sq}{to_sq}{prom_s}"
            if cand3 in legals:
                return cand3, to_sq
            cand2 = f"{from_sq}{to_sq}{prom_s}"
            if cand2 in legals:
                return cand2, to_sq
        else:
            cand2 = f"{from_sq}{to_sq}{prom_s}"
            if cand2 in legals:
                return cand2, to_sq
        for lm in legals:
            lf, lmid, lto, lp = split_usi_move(lm)
            if lf == from_sq and lto == to_sq and lp == prom:
                if mid_sq is None or lmid == mid_sq:
                    candidates.append(lm)
        if len(candidates) == 1:
            return candidates[0], to_sq
        if mid_sq is None and len(candidates) > 1:
            states = {self.set_pos(sfen, prefix_moves + [c]) for c in candidates}
            if len(states) == 1:
                return candidates[0], to_sq
        # jitto in fmcs (to == from without explicit empty mid square)
        if from_sq == to_sq and not prom:
            jittos = [
                lm for lm in legals
                if split_usi_move(lm)[0] == from_sq and split_usi_move(lm)[2] == to_sq
            ]
            if jittos:
                return jittos[0], to_sq
        raise RuntimeError(
            f"Could not resolve fmo token {token} (from={from_sq}, mid={mid_sq}, to={to_sq}, prom={prom}) "
            f"in legals={legals[:20]} after {prefix_moves}"
        )

    def translate_fmo_line(self, sfen: str, fmo_tokens: list[str]) -> list[str]:
        usi_moves: list[str] = []
        prev_to: str | None = None
        for tok in fmo_tokens:
            umv, prev_to = self.resolve_fmo_token(sfen, usi_moves, tok, prev_to)
            usi_moves.append(umv)
        return usi_moves

    def close(self) -> None:
        try:
            self.send("quit")
            self.proc.wait(timeout=3)
        except Exception:
            self.proc.kill()


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--engine", type=Path, required=True)
    ap.add_argument("--positions", type=Path, required=True)
    ap.add_argument("--fmcs-csv", type=Path, required=True)
    ap.add_argument("--fmcs-runs-dir", type=Path, required=True)
    ap.add_argument("--cond-s-json", type=Path, required=True)
    ap.add_argument("--cond-t-json", type=Path, required=True)
    ap.add_argument("--out-json", type=Path, required=True)
    args = ap.parse_args()

    pos_by_id = {
        r["id"]: r
        for r in csv.DictReader(args.positions.open("r", encoding="utf-8"))
    }
    fmcs_by_id = {
        r["id"]: r
        for r in csv.DictReader(args.fmcs_csv.open("r", encoding="utf-8"))
    }
    cond_s = {
        r["id"]: r
        for r in json.loads(args.cond_s_json.read_text(encoding="utf-8"))["records"]
    }
    cond_t = {
        r["id"]: r
        for r in json.loads(args.cond_t_json.read_text(encoding="utf-8"))["records"]
    }

    assert set(cond_s.keys()) == set(cond_t.keys())
    problem_ids = sorted(cond_s.keys())
    assert len(problem_ids) == 123

    drv = RefereeDriver(args.engine)
    try:
        shortest_compared = 0
        shortest_matched = 0
        shortest_diffs: list[dict] = []

        cook_compared = 0
        cook_matched = 0
        cook_diffs: list[dict] = []
        one_side_undecided: list[dict] = []

        for pid in problem_ids:
            sfen = pos_by_id[pid]["sfen"]
            fr = fmcs_by_id[pid]
            sr = cond_s[pid]
            tr = cond_t[pid]

            # fmcsの確定状態の判定（設計書724-730行）
            # kh01: interrupted, n_solutions=0 -> 最短未確定・余詰未確定
            # kh37: interrupted, confirmed_s="" -> 最短未確定・余詰未確定
            # sm45: limit=21でfmcs_unsolvable=True -> minaseの最短が21以下なら食い違い、22以上ならfmcs上限外
            # kh26: interruptedだがconfirmed_s!=""かつn_solutions=2 -> 最短確定(19)かつ余詰あり確定
            fmcs_shortest_confirmed = (
                fr["fmcs_unsolvable"] != "True"
                and bool(fr["confirmed_s"])
                and bool(fr["solution_len"])
            )
            fmcs_shortest_plies = int(fr["solution_len"]) if fmcs_shortest_confirmed else None

            fmcs_cook_confirmed = False
            fmcs_has_cook: bool | None = None
            if fmcs_shortest_confirmed:
                n_sol = int(fr["n_solutions"] or 0)
                if fr["status"] in ("complete", "complete_cook_limit"):
                    fmcs_cook_confirmed = True
                    fmcs_has_cook = n_sol >= 2
                elif fr["status"] == "interrupted" and n_sol >= 2:
                    # kh26: 2つ目の解を見つけた後に時間切れ
                    fmcs_cook_confirmed = True
                    fmcs_has_cook = True

            minase_shortest_confirmed = sr["shortest_status"] == "exact"
            minase_shortest_plies = int(sr["shortest_plies"]) if minase_shortest_confirmed else None

            if pid == "sm45" and minase_shortest_confirmed:
                if minase_shortest_plies <= 21:
                    shortest_diffs.append(
                        {
                            "id": pid,
                            "minase_plies": minase_shortest_plies,
                            "fmcs_limit": 21,
                            "note": "sm45 <= 21 disagrees with fmcs 21-ply disproof",
                        }
                    )

            if minase_shortest_confirmed and fmcs_shortest_confirmed:
                shortest_compared += 1
                if minase_shortest_plies == fmcs_shortest_plies:
                    shortest_matched += 1
                else:
                    shortest_diffs.append(
                        {
                            "id": pid,
                            "minase_plies": minase_shortest_plies,
                            "fmcs_plies": fmcs_shortest_plies,
                        }
                    )

            minase_cook_confirmed = tr["cook_status"] in ("found", "none")
            minase_has_cook = (
                (tr["cook_status"] == "found") if minase_cook_confirmed else None
            )

            if not (minase_cook_confirmed and fmcs_cook_confirmed):
                one_side_undecided.append(
                    {
                        "id": pid,
                        "minase_shortest": f"{sr['shortest_status']}:{sr['shortest_plies']}",
                        "minase_cook": tr["cook_status"],
                        "fmcs_status": fr["status"],
                        "fmcs_unsolvable": fr["fmcs_unsolvable"],
                        "fmcs_confirmed_s": fr["confirmed_s"],
                        "fmcs_n_solutions": fr["n_solutions"],
                    }
                )
                continue

            cook_compared += 1
            if minase_has_cook == fmcs_has_cook:
                cook_matched += 1
                continue

            # 余詰の有無が食い違った問題：out.fmoを解析して3点証明を構築
            fmo = parse_fmo(args.fmcs_runs_dir / pid / "out.fmo")
            fmcs_usi_main = drv.translate_fmo_line(sfen, fmo["main_tokens"])
            fmcs_main_end_state = drv.set_pos(sfen, fmcs_usi_main)
            minase_main = tr["moves"]
            minase_main_end_state = drv.set_pos(sfen, minase_main)

            first_diff_ply = next(
                (
                    i
                    for i, (m1, m2) in enumerate(zip(minase_main, fmcs_usi_main))
                    if m1 != m2
                ),
                None,
            )

            entry: dict = {
                "id": pid,
                "collection_limit": int(fr["limit"]),
                "shortest_plies": minase_shortest_plies,
                "minase_cook_status": tr["cook_status"],
                "fmcs_status": fr["status"],
                "fmcs_n_solutions": int(fr["n_solutions"]),
                "minase_main_line": minase_main,
                "minase_main_end_state": minase_main_end_state,
                "fmcs_main_line_usi": fmcs_usi_main,
                "fmcs_main_line_fmo": fmo["main_tokens"],
                "fmcs_main_end_state": fmcs_main_end_state,
                "main_line_first_diff_ply": first_diff_ply,
                "fmcs_notes": fmo["notes"],
            }

            if tr["cook_status"] == "found":
                # minase=found, fmcs=none (n_solutions=1)
                c_ply = int(tr["cook_ply"])
                c_move = tr["cook_move"]
                c_plies = int(tr["cook_plies"])
                c_moves = tr["cook_moves"]
                c_end_state = drv.set_pos(sfen, c_moves)
                on_fmcs_main = fmcs_usi_main[:c_ply] == minase_main[:c_ply]
                mf, mmid, mto, mprom = split_usi_move(minase_main[c_ply])
                cf, cmid, cto, cprom = split_usi_move(c_move)

                matching_hi = [
                    nt for nt in fmo["notes"]
                    if nt["kind"] == "非限定" and nt["ply"] == c_ply
                ]
                if mf == cf and mmid == cmid and mto == cto and mprom != cprom:
                    category = "unpromoted_vs_promoted_move"
                elif mf == cf and mto == cto and mmid != cmid:
                    category = "two_step_capture_vs_direct_jump"
                elif not on_fmcs_main:
                    category = "different_equal_length_defender_branch"
                elif matching_hi:
                    category = "fmcs_classified_as_non_limiting_hirentei"
                else:
                    category = "other_minase_found"

                entry.update(
                    {
                        "direction": "minase_found_fmcs_none",
                        "category": category,
                        "minase_cook_ply": c_ply,
                        "minase_main_move_at_ply": minase_main[c_ply],
                        "minase_cook_move": c_move,
                        "minase_cook_plies": c_plies,
                        "minase_cook_moves": c_moves,
                        "minase_cook_end_state": c_end_state,
                        "branch_position_on_fmcs_main_line": on_fmcs_main,
                    }
                )
            else:
                # minase=none, fmcs=found (n_solutions>=2)
                fmcs_cook_notes = [nt for nt in fmo["notes"] if nt["kind"] == "余詰"]
                resolved_cooks = []
                for nt in fmcs_cook_notes:
                    b_ply = int(nt["ply"])
                    on_minase_main = fmcs_usi_main[:b_ply] == minase_main[:b_ply]
                    prev_to = (
                        split_usi_move(fmcs_usi_main[b_ply - 1])[2]
                        if b_ply > 0
                        else None
                    )
                    branch_usi, _ = drv.resolve_fmo_token(
                        sfen, fmcs_usi_main[:b_ply], nt["fmo_move"], prev_to
                    )
                    after_state = drv.set_pos(
                        sfen, fmcs_usi_main[:b_ply] + [branch_usi]
                    )
                    resolved_cooks.append(
                        {
                            "ply": b_ply,
                            "move_no": nt["move_no"],
                            "fmo_move": nt["fmo_move"],
                            "usi_move": branch_usi,
                            "fmcs_main_move_at_ply": fmcs_usi_main[b_ply],
                            "on_minase_main_line": on_minase_main,
                            "minase_state_after_branch_move": after_state,
                        }
                    )
                if all(not rc["on_minase_main_line"] for rc in resolved_cooks) and resolved_cooks:
                    category = "fmcs_cook_off_minase_main_line"
                else:
                    category = "rule_difference_on_shared_branch"
                entry.update(
                    {
                        "direction": "minase_none_fmcs_found",
                        "category": category,
                        "fmcs_cooks": resolved_cooks,
                    }
                )

            cook_diffs.append(entry)
    finally:
        drv.close()

    report = {
        "total_123": len(problem_ids),
        "shortest_compared": shortest_compared,
        "shortest_matched": shortest_matched,
        "shortest_diffs": shortest_diffs,
        "cook_compared": cook_compared,
        "cook_matched": cook_matched,
        "cook_diff_count": len(cook_diffs),
        "cook_diffs": cook_diffs,
        "one_side_undecided": one_side_undecided,
    }
    args.out_json.parent.mkdir(parents=True, exist_ok=True)
    args.out_json.write_text(
        json.dumps(report, indent=2, ensure_ascii=False), encoding="utf-8"
    )
    print(
        f"Shortest: compared={shortest_compared}, matched={shortest_matched}, diffs={len(shortest_diffs)}"
    )
    print(
        f"Cooks: compared={cook_compared}, matched={cook_matched}, diffs={len(cook_diffs)}"
    )
    for cd in cook_diffs:
        print(f"  [{cd['id']}] {cd['direction']} -> {cd['category']}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
