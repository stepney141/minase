#!/usr/bin/env python3
"""HaChu戦の保存棋譜から、minaseが駒得差+1,500に達してからHaChuが投了するまでの手数を集計する。

設計書 docs/plans/archived/nnue-teacher-without-adjudication.md の「寄せの判定の規則」を実装する。
指標の定義は調査報告 docs/audits/mating-speed-against-hachu-2026-11-25/analyze.py と同じであり、
版とコミットの直書きを外して、実行ディレクトリと局面の再生に使うエンジンを引数で受ける。
実行ディレクトリの候補をminase、基準をHaChuとする。

  mating.py games    --replay <minase> --net <ネット> <名前>=<実行ディレクトリ> ...
  mating.py pilot    --replay <minase> --net <ネット> <実行ディレクトリ>
  mating.py paired   --replay <minase> --net <ネット> <候補の実行ディレクトリ> <対照の実行ディレクトリ>
  mating.py openings <実行ディレクトリ> ...

games は調査報告の games.json と同じ形のJSONを書き、調査報告の再集計の照合に使う。
pilot は1つの実行の開始手順ごとの適格と寄せの手数を、paired は候補と対照の対応のある比較を、
openings は実行の間で開始手順の着手列が重なる数を書く。出力はいずれも標準出力のJSONである。
局面の再生には、規則セットとネットを与えたminaseのUSIのdコマンドを使う。
"""
import argparse
import itertools
import json
import statistics as st
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np

RULES = "L1,L3,P0,P5,P6,R2,E1,E2"
# HaChuの駒価値を歩兵100へ換算した値（crates/minase/src/eval/handcrafted.rs）。王駒は0とする。
BASE = dict(P=100, I=125, L=375, A=375, M=500, V=500, B=625, R=750, H=875, D=1000,
            Q=1500, E=503, F=375, T=380, C=250, S=250, G=378, O=385, X=383, N=2500, K=0)
# 成駒の価値。SFENの成駒は「+元の駒の記号」で書かれる。醉象の成駒の太子は王駒なので0とする。
PROMOTED = dict(P=378, I=503, L=875, A=625, M=1000, V=1000, B=875, R=1000, H=1250, D=1375,
                E=0, F=625, T=750, C=500, S=500, G=750, O=2500, X=1500)
THRESHOLDS = (1500, 3000, 5000)
NEAR_RADIUS = 3
# 寄せの判定の規則（設計書の「設計判断」の表）。
MATING_THRESHOLD = 1500
MIN_ELIGIBLE = 30
POWER_ELIGIBLE = 106
BOOTSTRAP_ROUNDS = 10000
SIGN_FLIP_ROUNDS = 20000
SEED = 1
# 2つの実行で一致しなければならない実行条件（manifest.jsonの欄）。
SHARED_CONDITIONS = ("rules_source", "seed", "max_ply", "hash_mb", "engine_threads", "concurrency")


def position_command(moves):
    return "position startpos" + (" moves " + " ".join(moves) if moves else "") + "\n"


def pieces(board):
    """SFENの盤面から(筋, 段の添字, 元の駒の記号, 先手の駒か, 成駒か)の一覧を作る。"""
    out = []
    for rank, row in enumerate(board.split("/")):
        file, promoted, digits = 12, False, ""
        for ch in row:
            if ch.isdigit():
                digits += ch
                continue
            if digits:
                file -= int(digits)
                digits = ""
            if ch == "+":
                promoted = True
                continue
            out.append((file, rank, ch.upper(), ch.isupper(), promoted))
            file -= 1
            promoted = False
    return out


def is_royal(kind, promoted):
    return kind == "K" or (kind == "E" and promoted)


def material(board):
    """先手から見た盤上の駒価値の差（王駒を除く）。"""
    total = 0
    for _, _, kind, black, promoted in pieces(board):
        value = (PROMOTED if promoted else BASE)[kind]
        total += value if black else -value
    return total


def near_enemy_royal(board, black):
    """blackの側の王駒でない駒のうち、相手の王駒のどれかからチェビシェフ距離3以内にある枚数。"""
    ps = pieces(board)
    royals = [(f, r) for f, r, k, b, p in ps if b != black and is_royal(k, p)]
    if not royals:
        return None
    return sum(1 for f, r, k, b, p in ps
               if b == black and not is_royal(k, p)
               and min(max(abs(f - rf), abs(r - rr)) for rf, rr in royals) <= NEAR_RADIUS)


class Replayer:
    def __init__(self, binary, net):
        self.command = [binary, "--protocol", "usi"]
        self.setup = f"setoption name RuleSet value {RULES}\nsetoption name EvalFile value {net}\n"

    def boards(self, moves):
        """初期局面と各着手の後の局面のSFENの盤面。"""
        script = "usi\n" + self.setup + "isready\n"
        script += "".join(position_command(moves[:n]) + "d\n" for n in range(len(moves) + 1)) + "quit\n"
        out = subprocess.run(self.command, input=script, capture_output=True, text=True, check=True).stdout
        result = [line.split()[1] for line in out.splitlines() if line.startswith("sfen ")]
        if len(result) != len(moves) + 1:
            raise RuntimeError(f"replay produced {len(result)} boards for {len(moves)} moves")
        return result


def load(run):
    """実行ディレクトリのペアを、ペア番号順に(ペア番号, 開始手順, 2局)で返す。"""
    paths = sorted(Path(run, "pairs").glob("*.json"))
    if not paths:
        raise RuntimeError(f"{run}: no pairs")
    for path in paths:
        pair = json.loads(path.read_text())
        games = []
        for game in pair["games"]:
            moves = list(pair["opening"]["moves"])
            for turn in game["turns"]:
                if turn["response"]["kind"] == "move":
                    moves.append(turn["response"]["usi"])
            games.append((pair["pair_number"], pair["opening"]["moves"], moves,
                          game["candidate_color"], game["termination"]))
        yield pair["pair_number"], pair["opening"]["moves"], games


def winner_of(termination):
    if "winner" in termination:
        return termination["winner"]
    if "loser" in termination:
        return {"black": "white", "white": "black"}[termination["loser"]]
    return None


def ending(termination, color):
    """終局の理由を、minase（候補）とHaChu（基準）の側で分類する。"""
    kind = termination["kind"]
    if kind == "resigned":
        return "hachu_resigned" if termination["loser"] != color else "minase_resigned"
    if kind == "forfeit":
        side = "hachu" if termination["loser"] != color else "minase"
        if side == "hachu" and termination["reason"] == "illegal_move":
            return "hachu_illegal_move"
        return f"anomaly:{side}:{termination['reason']}"
    if kind == "adjudicated_win":
        side = "minase" if termination["winner"] == color else "hachu"
        return f"adjudicated_win:{side}:{termination['reason']}"
    if kind == "adjudicated_draw":
        return f"adjudicated_draw:{termination['reason']}"
    if kind == "cutoff":
        return "cutoff"
    raise RuntimeError(f"unknown termination {termination}")


def analyse_game(replayer, item):
    pair_number, opening, moves, color, termination = item
    bs = replayer.boards(moves)
    sign = 1 if color == "black" else -1
    start = len(opening)
    lead = [sign * material(b) - sign * material(bs[start]) for b in bs[start:]]
    near = [near_enemy_royal(b, color == "black") for b in bs[start:]]
    winner = winner_of(termination)
    result = "draw" if winner is None else ("win" if winner == color else "loss")
    game = dict(pair=pair_number, candidate_color=color, result=result, termination=termination["kind"],
                plies=len(moves) - start, final_lead=lead[-1])
    for th in THRESHOLDS:
        first = next((i for i, v in enumerate(lead) if v >= th), None)
        game[f"reach_{th}"] = first
        game[f"plies_after_{th}"] = None if first is None else len(moves) - start - first
        values = [] if first is None else [x for x in near[first:] if x is not None]
        game[f"near_after_{th}"] = st.mean(values) if values else None
    game["ending"] = ending(termination, color)
    return game


def analyse_run(replayer, run):
    """実行の全局を解析し、ペア番号から(開始手順, 先手の局, 後手の局)への辞書を返す。"""
    pairs = list(load(run))
    items = [game for _, _, games in pairs for game in games]
    with ThreadPoolExecutor(8) as pool:
        analysed = list(pool.map(lambda item: analyse_game(replayer, item), items))
    result = {}
    for (pair_number, opening, _), first, second in zip(pairs, analysed[0::2], analysed[1::2]):
        by_color = {first["candidate_color"]: first, second["candidate_color"]: second}
        if set(by_color) != {"black", "white"}:
            raise RuntimeError(f"{run}: pair {pair_number} does not swap colors")
        result[pair_number] = (opening, by_color["black"], by_color["white"])
    return result


def permutation_median(x, y, rounds=20000, seed=1):
    """中央値の差 median(y) - median(x) と、両側の並べ替え検定のp値。"""
    rng = np.random.default_rng(seed)
    x, y = np.asarray(x, float), np.asarray(y, float)
    observed = np.median(y) - np.median(x)
    pooled = np.concatenate([x, y])
    hits = 0
    for _ in range(rounds):
        rng.shuffle(pooled)
        hits += abs(np.median(pooled[len(x):]) - np.median(pooled[:len(x)])) >= abs(observed)
    return float(observed), hits / rounds


def games_command(args):
    """調査報告のanalyze.py gamesと同じ集計を、名前つきの実行ディレクトリについて行う。"""
    replayer = Replayer(args.replay, args.net)
    runs = dict(spec.split("=", 1) for spec in args.runs)
    per_version = {}
    for version, run in runs.items():
        analysed = analyse_run(replayer, run)
        # 調査報告と同じく、保存された順（ペア番号順、ペアの中は記録の順）に並べる。
        per_version[version] = ordered_games(run, analysed)
    summary = {}
    for version, gs in per_version.items():
        s = dict(games=len(gs), wins=sum(g["result"] == "win" for g in gs),
                 losses=sum(g["result"] == "loss" for g in gs),
                 median_plies=st.median(g["plies"] for g in gs),
                 median_final_lead=st.median(g["final_lead"] for g in gs))
        for th in THRESHOLDS:
            tail = [g[f"plies_after_{th}"] for g in gs if g[f"plies_after_{th}"] is not None and g["result"] == "win"]
            near = [g[f"near_after_{th}"] for g in gs if g[f"near_after_{th}"] is not None]
            s[f"reached_{th}"] = sum(g[f"reach_{th}"] is not None for g in gs)
            s[f"median_plies_after_{th}"] = st.median(tail) if tail else None
            s[f"mean_near_after_{th}"] = st.mean(near) if near else None
        summary[version] = s
    tests = {}
    for a, b in itertools.combinations(runs, 2):
        t = {}
        for key in [f"plies_after_{th}" for th in (1500, 5000)] + ["final_lead"]:
            xa = [g[key] for g in per_version[a] if g[key] is not None]
            xb = [g[key] for g in per_version[b] if g[key] is not None]
            diff, p = permutation_median(xa, xb)
            t[key] = dict(median_difference=diff, p=p)
        tests[f"{a} -> {b}"] = t
    json.dump(dict(summary=summary, tests=tests, games=per_version), sys.stdout, ensure_ascii=False, indent=1)


def ordered_games(run, analysed):
    """保存された順（ペア番号順、ペアの中は記録の順）に、ending欄を除いた局を並べる。"""
    out = []
    for path in sorted(Path(run, "pairs").glob("*.json")):
        pair = json.loads(path.read_text())
        _, black, white = analysed[pair["pair_number"]]
        for game in pair["games"]:
            g = black if game["candidate_color"] == "black" else white
            out.append({k: v for k, v in g.items() if k != "ending"})
    return out


def eligible(game):
    """HaChuの投了によるminaseの勝ちで、駒得差+1,500に達した局か。"""
    return game["ending"] == "hachu_resigned" and game[f"reach_{MATING_THRESHOLD}"] is not None


def run_report(analysed):
    """1つの実行の全局の勝敗、終局の理由、到達の有無、および異常の件数。"""
    games = [g for _, black, white in analysed.values() for g in (black, white)]
    endings = {}
    for g in games:
        endings[g["ending"]] = endings.get(g["ending"], 0) + 1
    return dict(
        games=len(games),
        wins=sum(g["result"] == "win" for g in games),
        losses=sum(g["result"] == "loss" for g in games),
        draws=sum(g["result"] == "draw" for g in games),
        win_rate=sum(g["result"] == "win" for g in games) / len(games),
        reached=sum(g[f"reach_{MATING_THRESHOLD}"] is not None for g in games),
        reach_rate=sum(g[f"reach_{MATING_THRESHOLD}"] is not None for g in games) / len(games),
        endings=dict(sorted(endings.items())),
        anomalies=sum(n for e, n in endings.items() if e.startswith("anomaly:")),
        hachu_illegal_moves=endings.get("hachu_illegal_move", 0),
    )


def opening_mean(black, white):
    return (black[f"plies_after_{MATING_THRESHOLD}"] + white[f"plies_after_{MATING_THRESHOLD}"]) / 2


def per_game_rows(analysed):
    return [dict(pair=number, color=g["candidate_color"], result=g["result"], ending=g["ending"],
                 plies=g["plies"], reach=g[f"reach_{MATING_THRESHOLD}"],
                 plies_after=g[f"plies_after_{MATING_THRESHOLD}"])
            for number, (_, black, white) in sorted(analysed.items()) for g in (black, white)]


def pilot_command(args):
    replayer = Replayer(args.replay, args.net)
    analysed = analyse_run(replayer, args.run)
    means = {number: opening_mean(black, white)
             for number, (_, black, white) in sorted(analysed.items())
             if eligible(black) and eligible(white)}
    values = list(means.values())
    report = dict(
        run=run_report(analysed),
        openings=len(analysed),
        eligible_openings=len(values),
        eligible_fraction=len(values) / len(analysed),
        mean_of_opening_means=st.mean(values) if values else None,
        median_of_opening_means=st.median(values) if values else None,
        sd_of_opening_means=st.stdev(values) if len(values) > 1 else None,
        opening_means=means,
        games=per_game_rows(analysed),
    )
    json.dump(report, sys.stdout, ensure_ascii=False, indent=1)


def check_same_conditions(candidate, control):
    manifests = [json.loads(Path(run, "manifest.json").read_text()) for run in (candidate, control)]
    for key in SHARED_CONDITIONS:
        if manifests[0][key] != manifests[1][key]:
            raise RuntimeError(f"manifest field {key} differs: {manifests[0][key]} != {manifests[1][key]}")
    for side in ("candidate", "baseline"):
        if manifests[0][side]["limit"] != manifests[1][side]["limit"]:
            raise RuntimeError(f"{side} limit differs")
    if manifests[0]["baseline"]["identity"] != manifests[1]["baseline"]["identity"]:
        raise RuntimeError("baseline (HaChu) identity differs")


def bootstrap_interval(differences):
    rng = np.random.default_rng(SEED)
    d = np.asarray(differences, float)
    means = d[rng.integers(0, len(d), size=(BOOTSTRAP_ROUNDS, len(d)))].mean(axis=1)
    low, high = np.percentile(means, [2.5, 97.5])
    return float(low), float(high)


def sign_flip_p(differences):
    rng = np.random.default_rng(SEED)
    d = np.asarray(differences, float)
    signs = rng.choice([-1.0, 1.0], size=(SIGN_FLIP_ROUNDS, len(d)))
    observed = abs(d.mean())
    return float(np.mean(np.abs((signs * d).mean(axis=1)) >= observed))


def paired_command(args):
    check_same_conditions(args.candidate, args.control)
    replayer = Replayer(args.replay, args.net)
    candidate = analyse_run(replayer, args.candidate)
    control = analyse_run(replayer, args.control)
    if set(candidate) != set(control):
        raise RuntimeError(f"pair numbers differ: {sorted(set(candidate) ^ set(control))}")
    classes = {"both": 0, "candidate_only": 0, "control_only": 0, "neither": 0}
    rows = []
    differences = []
    for number in sorted(candidate):
        c_opening, c_black, c_white = candidate[number]
        k_opening, k_black, k_white = control[number]
        if c_opening != k_opening:
            raise RuntimeError(f"pair {number}: opening moves differ")
        c_ok = eligible(c_black) and eligible(c_white)
        k_ok = eligible(k_black) and eligible(k_white)
        cls = "both" if c_ok and k_ok else "candidate_only" if c_ok else "control_only" if k_ok else "neither"
        classes[cls] += 1
        row = dict(pair=number, eligibility=cls)
        if cls == "both":
            row.update(candidate_mean=opening_mean(c_black, c_white), control_mean=opening_mean(k_black, k_white))
            row["difference"] = row["candidate_mean"] - row["control_mean"]
            differences.append(row["difference"])
        rows.append(row)
    n = len(differences)
    if n < MIN_ELIGIBLE:
        decision, interval, p = "not_judged", None, None
    else:
        interval = bootstrap_interval(differences)
        decision = "shortened" if interval[1] < 0 else "not_shortened"
        p = sign_flip_p(differences)
    report = dict(
        candidate=run_report(candidate),
        control=run_report(control),
        eligibility=classes,
        eligible_openings=n,
        mean_difference=st.mean(differences) if differences else None,
        sd_difference=st.stdev(differences) if n > 1 else None,
        bootstrap_95=interval,
        sign_flip_p=p,
        decision=decision,
        underpowered=n < POWER_ELIGIBLE,
        openings=rows,
        candidate_games=per_game_rows(candidate),
        control_games=per_game_rows(control),
    )
    json.dump(report, sys.stdout, ensure_ascii=False, indent=1)


def openings_command(args):
    sets = {}
    for run in args.runs:
        seen = [tuple(opening) for _, opening, _ in load(run)]
        sets[run] = set(seen)
        if len(sets[run]) != len(seen):
            raise RuntimeError(f"{run}: duplicated openings within the run")
    overlaps = {f"{a} & {b}": len(sets[a] & sets[b]) for a, b in itertools.combinations(args.runs, 2)}
    json.dump(dict(openings={run: len(s) for run, s in sets.items()}, overlaps=overlaps),
              sys.stdout, ensure_ascii=False, indent=1)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="command", required=True)
    for name in ("games", "pilot", "paired"):
        p = sub.add_parser(name)
        p.add_argument("--replay", required=True, help="局面の再生に使うminaseの実行ファイル")
        p.add_argument("--net", required=True, help="再生に使うminaseに与えるネット")
    sub.choices["games"].add_argument("runs", nargs="+", metavar="NAME=RUN_DIR")
    sub.choices["pilot"].add_argument("run")
    sub.choices["paired"].add_argument("candidate")
    sub.choices["paired"].add_argument("control")
    sub.add_parser("openings").add_argument("runs", nargs="+")
    args = parser.parse_args()
    dict(games=games_command, pilot=pilot_command, paired=paired_command, openings=openings_command)[args.command](args)


if __name__ == "__main__":
    main()
