#!/usr/bin/env python3
"""第3世代のネットとv2.6.0のネットを、保存した対局と同じ局面の評価値で比べる集計を行う。

リポジトリのルートディレクトリで実行する。対局記録は data/matches/ にあり、エンジンのバイナリは
対局ハーネスがビルドした target/match-cache/<コミット>/minase を使う。途中の値（局面ごとの静的評価値と
探索値）は data/audits/gen3-network-against-v2-6-0-2026-12-06/ に保存し、2回目からはそれを読む。

  D=docs/audits/gen3-network-against-v2-6-0-2026-12-06
  python3 $D/analyze.py regression         > $D/regression.json
  python3 $D/analyze.py threshold-state    > $D/threshold_state.json
  python3 $D/analyze.py match-trajectories > $D/match_trajectories.json
  python3 $D/analyze.py depth-per-nodes    > $D/depth_per_nodes.json
"""
import glob
import json
import os
import re
import statistics as st
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor

import numpy as np

HACHU_RULES = "L1,L3,P0,P5,P6,R2,E1,E2"
NETS = "/mnt/synology_nas/minase/nnue/nets/"
GEN2_NET = NETS + "736227caec4d391a73595b47be877dccb06a570baae18e0ca0030b2c0dba0129.bin"
GEN3_NET = NETS + "415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin"
NO_FILTER_NET = NETS + "cd3cf702f6831e7262c753b7615b99e1bf265300dfce11edd1366a4757ed4e94.bin"
CACHE = "target/match-cache"
WORK = "data/audits/gen3-network-against-v2-6-0-2026-12-06"
V260 = "bac8e2c9367107d47d8cb3c71ae6757044d0ddc8"
V301FIX = "b74f11c45e7ba6cb43062014c4c34508398bf6a7"
V310 = "532b6e34c99eed1789ddca4d06eb1f09ecce2b55"
ITERATION = "f2eb705febe317229addc561ff8a0838c545e2eb"
JUDGE = "cd3e2b5c1b55cf34db33cb52ff025d1e3f86afe6"
# HaChuとの対局の実行ディレクトリ（docs/audits/mating-speed-against-hachu-2026-11-25.md の3版）。
HACHU_RUNS = {
    "v2.6.0": "diag-mating-v260-hachu",
    "v3.0.1fix": "diag-mating-v301fix-hachu",
    "v3.1.0": "diag-mating-v310-hachu",
}
# 時間制御の直接対局の実行ディレクトリと、その規則。
STC_RUNS = {
    "diag-v310-vs-v260-haitaka-rules-stc": "L1,P0,P3,R1,E1,E2",
    "diag-v310-vs-v260-lishogi-rules-stc": "L1,L2,P0,P3,R1,E1,E3",
}
# 各ネットの教師の探索値を勝率へ換算した尺度（1ロジットあたりのcp）。評価値をロジットにそろえるのに使う。
TEACHER_SCALE = {"v2.6.0": 1039.5786170404363, "generation 3": 733.1159421542734, "without filters": 733.1159421542734}
TEACHER_NODES = 20000
LABEL_WORKERS = 4
LABEL_BALANCED_SAMPLE = 2000

# HaChuの駒価値を歩兵100へ換算した値（crates/minase/src/eval/handcrafted.rs）。王駒は0とする。
BASE = dict(P=100, I=125, L=375, A=375, M=500, V=500, B=625, R=750, H=875, D=1000,
            Q=1500, E=503, F=375, T=380, C=250, S=250, G=378, O=385, X=383, N=2500, K=0)
# 成駒の価値。SFENの成駒は「+元の駒の記号」で書かれる。醉象の成駒の太子は王駒なので0とする。
PROMOTED = dict(P=378, I=503, L=875, A=625, M=1000, V=1000, B=875, R=1000, H=1250, D=1375,
                E=0, F=625, T=750, C=500, S=500, G=750, O=2500, X=1500)
THRESHOLDS = (1500, 3000, 5000)
NEAR_RADIUS = 3
BANDS = {
    "lead>=3000": lambda lead: lead >= 3000,
    "1500<=lead<3000": lambda lead: (lead >= 1500) & (lead < 3000),
    "|lead|<1500": lambda lead: np.abs(lead) < 1500,
}


def engine(commit, rules, net=None):
    """(起動コマンド, isreadyの前に送るsetoptionの列)を返す。v2.6.0は規則を起動引数で受け、ネットを埋め込む。"""
    path = f"{CACHE}/{commit}/minase"
    if commit == V260:
        return [path, "--protocol", "usi", "--rules", rules], ""
    return [path, "--protocol", "usi"], f"setoption name RuleSet value {rules}\nsetoption name EvalFile value {net}\n"


STATIC_ENGINES = {
    "v2.6.0": engine(V260, HACHU_RULES),
    "generation 3": engine(V310, HACHU_RULES, GEN3_NET),
    "without filters": engine(JUDGE, HACHU_RULES, NO_FILTER_NET),
}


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


def value(kind, promoted):
    return (PROMOTED if promoted else BASE)[kind]


def material(board):
    """先手から見た盤上の駒価値の差（王駒を除く）。"""
    return sum(value(k, p) if black else -value(k, p) for _, _, k, black, p in pieces(board))


def near_enemy_royal(board, black):
    """blackの側の王駒でない駒のうち、相手の王駒のどれかからチェビシェフ距離3以内にある枚数。"""
    ps = pieces(board)
    royals = [(f, r) for f, r, k, b, p in ps if b != black and is_royal(k, p)]
    return sum(1 for f, r, k, b, p in ps
               if b == black and not is_royal(k, p)
               and any(max(abs(f - rf), abs(r - rr)) <= NEAR_RADIUS for rf, rr in royals))


def boards(moves):
    """初期局面と各着手の後の局面のSFENの盤面。局面の再生にはv3.1.0のバイナリのdコマンドを使う。"""
    cmd, setup = engine(V310, HACHU_RULES, GEN3_NET)
    script = "usi\n" + setup + "isready\n"
    script += "".join(position_command(moves[:n]) + "d\n" for n in range(len(moves) + 1)) + "quit\n"
    out = subprocess.run(cmd, input=script, capture_output=True, text=True, check=True).stdout
    result = [line.split()[1] for line in out.splitlines() if line.startswith("sfen ")]
    if len(result) != len(moves) + 1:
        raise RuntimeError(f"replay produced {len(result)} boards for {len(moves)} moves")
    return result


def load(run):
    """実行ディレクトリの各局の(開始手順, 全着手, 候補の先後, 終局, 手ごとの記録)を、保存の順に返す。"""
    for path in sorted(glob.glob(f"data/matches/{run}/pairs/*.json")):
        pair = json.load(open(path))
        for game in pair["games"]:
            opening = list(pair["opening"]["moves"])
            played = [t["response"]["usi"] for t in game["turns"] if t["response"]["kind"] == "move"]
            yield opening, opening + played, game["candidate_color"], game["termination"], game


def hachu_games():
    return [(version, item) for version, run in HACHU_RUNS.items() for item in load(run)]


def hachu_positions():
    """HaChuとの120局の、開始手順の後のminaseの手番の局面。

    駒得差は、minaseから見た盤上の駒価値の差から、開始手順の終了時の値を引いたものである。
    """
    def one(entry):
        version, (opening, moves, color, _, _) = entry
        black = color == "black"
        sign = 1 if black else -1
        bs = boards(moves)
        base = sign * material(bs[len(opening)])
        return [dict(moves=moves[:n], version=version, plies_to_end=len(moves) - n,
                     lead=sign * material(bs[n]) - base,
                     own_near=near_enemy_royal(bs[n], black), enemy_near=near_enemy_royal(bs[n], not black))
                for n in range(len(opening), len(moves)) if (n % 2 == 0) == black]
    with ThreadPoolExecutor(6) as pool:
        return [row for rows in pool.map(one, hachu_games()) for row in rows]


def cached(name, compute):
    path = f"{WORK}/{name}.json"
    if os.path.exists(path):
        return json.load(open(path))
    os.makedirs(WORK, exist_ok=True)
    result = compute()
    json.dump(result, open(path, "w"))
    return result


def static_evals(name, positions):
    cmd, setup = STATIC_ENGINES[name]
    script = "usi\n" + setup + "isready\n" + "".join(position_command(m) + "eval\n" for m in positions) + "quit\n"
    out = subprocess.run(cmd, input=script, capture_output=True, text=True, check=True).stdout
    values = [int(line.split()[-1]) for line in out.splitlines() if line.startswith("info string evaluation ")]
    if len(values) != len(positions):
        raise RuntimeError(f"{name} printed {len(values)} evaluations for {len(positions)} positions")
    return values


def search_values(cmd, setup, positions):
    """各局面を1スレッドでTEACHER_NODESノード探索し、最後に出力した評価値の(種類, 値)を返す。"""
    proc = subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
    proc.stdin.write("usi\n" + setup + "isready\n")
    proc.stdin.flush()
    for line in proc.stdout:
        if line.startswith("readyok"):
            break
    result = []
    for moves in positions:
        proc.stdin.write("usinewgame\n" + position_command(moves) + f"go nodes {TEACHER_NODES}\n")
        proc.stdin.flush()
        last = None
        for line in proc.stdout:
            if line.startswith("info") and " score " in line:
                last = line
            if line.startswith("bestmove"):
                break
        found = re.search(r"score (cp|mate) (-?\d+)", last or "")
        if not found:
            raise RuntimeError("search printed no score")
        result.append((found.group(1), int(found.group(2))))
    proc.stdin.write("quit\n")
    proc.stdin.flush()
    proc.wait()
    return result


def teacher_like_values(positions):
    """駒得差+1,500以上の全局面と、絶対値1,500未満から選んだ局面を、第2世代のネットで探索した値。

    第3世代の教師を生成したのと同じコミットとネットで、教師と同じ1手20,000ノードを探索する。
    返すのは(局面の添字, 評価値の種類, 値)の一覧である。
    """
    lead = np.array([p["lead"] for p in positions])
    balanced = np.random.default_rng(1).choice(np.flatnonzero(np.abs(lead) < 1500), LABEL_BALANCED_SAMPLE, replace=False)
    pick = np.sort(np.concatenate([np.flatnonzero(lead >= 1500), balanced]))
    cmd, setup = engine(ITERATION, HACHU_RULES, GEN2_NET)
    chunks = [pick[k::LABEL_WORKERS] for k in range(LABEL_WORKERS)]
    with ThreadPoolExecutor(LABEL_WORKERS) as pool:
        values = list(pool.map(lambda chunk: search_values(cmd, setup, [positions[i]["moves"] for i in chunk]), chunks))
    return sorted((int(i), kind, v) for chunk, vs in zip(chunks, values) for i, (kind, v) in zip(chunk, vs))


def fit(rows, y):
    """評価値を、切片、駒得差、相手の王駒の近くの自駒、自分の王駒の近くの相手の駒、終局までの手数へ回帰する。"""
    x = np.array([[1, r["lead"], r["own_near"], r["enemy_near"], r["plies_to_end"]] for r in rows], float)
    coef = np.linalg.lstsq(x, y, rcond=None)[0]
    residual = y - x @ coef
    return dict(mean=float(y.mean()), per_material=float(coef[1]),
                own_near_in_material=float(coef[2] / coef[1]),
                enemy_near_in_material=float(coef[3] / coef[1]),
                ten_plies_closer_to_end_in_material=float(-10 * coef[4] / coef[1]),
                r_squared=float(1 - residual.var() / y.var()))


def regression():
    positions = cached("positions", hachu_positions)
    evals = {name: np.array(cached(f"static-{name.replace(' ', '-')}",
                                   lambda name=name: static_evals(name, [p["moves"] for p in positions])), float)
             for name in STATIC_ENGINES}
    labels = cached("teacher-like-values", lambda: teacher_like_values(positions))
    lead = np.array([p["lead"] for p in positions])
    searched = np.array([i for i, kind, _ in labels if kind == "cp"])
    label = np.zeros(len(positions))
    label[searched] = [v for _, kind, v in labels if kind == "cp"]
    in_sample = np.zeros(len(positions), bool)
    in_sample[searched] = True
    result = dict(positions=len(positions), searched_positions=len(labels),
                  mate_scores=sum(kind == "mate" for _, kind, _ in labels), all_positions={}, searched={})
    for band, test in BANDS.items():
        mask = test(lead)
        rows = [positions[i] for i in np.flatnonzero(mask)]
        entry = dict(positions=int(mask.sum()), mean_own_near=float(np.mean([r["own_near"] for r in rows])))
        for name in STATIC_ENGINES:
            entry[name] = fit(rows, evals[name][mask])
            entry[name]["mean_logit"] = entry[name]["mean"] / TEACHER_SCALE[name]
        result["all_positions"][band] = entry

        mask &= in_sample
        rows = [positions[i] for i in np.flatnonzero(mask)]
        y = label[mask]
        q = 1 / (1 + np.exp(-np.abs(y) / TEACHER_SCALE["generation 3"]))
        entry = dict(positions=int(mask.sum()), generation_2_search=fit(rows, y),
                     search_value_share_at_least={str(t): float(np.mean(np.abs(y) >= t)) for t in (2000, 4000, 4250)},
                     mean_q_times_one_minus_q=float(np.mean(q * (1 - q))))
        for name in STATIC_ENGINES:
            entry[name] = fit(rows, evals[name][mask])
        for name in ("generation 3", "without filters"):
            difference = evals[name][mask] - y
            entry[name]["minus_search_mean"] = float(difference.mean())
            entry[name]["minus_search_mean_abs"] = float(np.abs(difference).mean())
            entry[name]["correlation_with_search"] = float(np.corrcoef(evals[name][mask], y)[0, 1])
        result["searched"][band] = entry
    json.dump(result, sys.stdout, indent=1)


def threshold_state():
    """駒得差が初めて閾値に達した局面の状態と、そこから終局までの手数を、版ごとに集計する。"""
    def one(entry):
        version, (opening, moves, color, _, _) = entry
        black = color == "black"
        sign = 1 if black else -1
        bs = boards(moves)
        start = len(opening)
        base = sign * material(bs[start])
        game = dict(version=version)
        for th in THRESHOLDS:
            first = next((n for n in range(start, len(bs)) if sign * material(bs[n]) - base >= th), None)
            if first is None:
                game[str(th)] = None
                continue
            enemy = [p for p in pieces(bs[first]) if p[3] != black]
            game[str(th)] = dict(plies_to_reach=first - start, plies_after=len(moves) - first,
                                 pieces=len(pieces(bs[first])), enemy_pieces=len(enemy),
                                 enemy_material=sum(value(p[2], p[4]) for p in enemy),
                                 own_near=near_enemy_royal(bs[first], black))
        return game
    with ThreadPoolExecutor(6) as pool:
        games = list(pool.map(one, hachu_games()))
    result = {}
    for th in map(str, THRESHOLDS):
        entry = {}
        for version in HACHU_RUNS:
            gs = [g[th] for g in games if g["version"] == version and g[th]]
            entry[version] = dict(games=len(gs), mean_own_near=st.mean(g["own_near"] for g in gs),
                                  **{f"median_{key}": st.median(g[key] for g in gs)
                                     for key in ("plies_to_reach", "plies_after", "pieces", "enemy_pieces", "enemy_material")})
        # 終局までの手数を、v3系かどうかと、到達時の相手の駒数と駒価値へ回帰する。
        rows = np.array([[1, g["version"] != "v2.6.0", g[th]["enemy_pieces"], g[th]["enemy_material"] / 1000,
                          g[th]["plies_after"]] for g in games if g[th]], float)
        for label, cols in (("version_only", [0, 1]), ("with_enemy_pieces", [0, 1, 2]),
                            ("with_enemy_pieces_and_material", [0, 1, 2, 3])):
            x, y = rows[:, cols], rows[:, 4]
            coef = np.linalg.lstsq(x, y, rcond=None)[0]
            residual = y - x @ coef
            se = np.sqrt(residual.var(ddof=len(cols)) * np.linalg.inv(x.T @ x)[1, 1])
            entry[f"v3_extra_plies_{label}"] = dict(estimate=float(coef[1]), half_width_95=float(1.96 * se))
        result[th] = entry
    json.dump(result, sys.stdout, indent=1)


def match_trajectories():
    """時間制御の直接対局で、両エンジンが報告した探索の深さと評価値を集計する。候補がv3.1.0である。"""
    scale = {"candidate": TEACHER_SCALE["generation 3"], "baseline": TEACHER_SCALE["v2.6.0"]}
    result = {}
    for run in STC_RUNS:
        depth = {"candidate": [], "baseline": []}
        logits = {"candidate": [], "baseline": []}
        cpu = {"candidate": [], "baseline": []}
        wins = {"candidate": 0, "baseline": 0, "draw": 0}
        for _, _, color, termination, game in load(run):
            winner = termination.get("winner")
            wins["draw" if winner is None else ("candidate" if winner == color else "baseline")] += 1
            for side in cpu:
                cpu[side].append(game[f"{side}_cpu_time_ns"] / 1e9)
            for ply, turn in enumerate(game["turns"]):
                evaluation = turn.get("evaluation")
                if not evaluation:
                    continue
                side = "candidate" if turn["side"] == color else "baseline"
                depth[side].append(evaluation["depth"])
                if evaluation["score"]["kind"] == "cp":
                    logits[side].append((ply, evaluation["score"]["value"] / scale[side]))
        entry = dict(wins=wins)
        for side in depth:
            entry[side] = dict(mean_depth=st.mean(depth[side]), mean_cpu_seconds_per_game=st.mean(cpu[side]),
                               mean_own_logit_by_ply={f"{lo}-{hi}": st.mean(v for ply, v in logits[side] if lo <= ply < hi)
                                                      for lo, hi in ((0, 40), (40, 80), (80, 120), (120, 200))})
        result[run] = entry
    json.dump(result, sys.stdout, indent=1)


def depth_per_nodes(nodes=400000):
    """同じ12局面を各版に1スレッドでnodesノード探索させ、最後に出力した深さと毎秒のノード数を記録する。"""
    rules = STC_RUNS["diag-v310-vs-v260-haitaka-rules-stc"]
    positions = []
    for index, (_, moves, _, _, _) in enumerate(load("diag-v310-vs-v260-haitaka-rules-stc")):
        if index % 2 == 0 and index < 12:
            positions += [moves[:70], moves[:200]]
    result = dict(nodes=nodes, positions=len(positions))
    for name, (cmd, setup) in (("v2.6.0", engine(V260, rules)), ("v3.0.1fix", engine(V301FIX, rules, GEN3_NET)),
                               ("v3.1.0", engine(V310, rules, GEN3_NET))):
        depths, searched, elapsed = [], 0, 0
        for moves in positions:
            script = "usi\n" + setup + "isready\n" + position_command(moves) + f"go nodes {nodes}\n"
            out = subprocess.run(cmd, input=script, capture_output=True, text=True, check=True).stdout
            last = [line for line in out.splitlines() if line.startswith("info") and " nps " in line][-1]
            field = lambda key: int(re.search(rf" {key} (\d+)", last).group(1))
            depths.append(field("depth"))
            searched += field("nodes")
            elapsed += field("time")
        result[name] = dict(depths=depths, mean_depth=st.mean(depths), nodes_per_second=round(searched * 1000 / elapsed))
    json.dump(result, sys.stdout, indent=1)


if __name__ == "__main__":
    {"regression": regression, "threshold-state": threshold_state, "match-trajectories": match_trajectories,
     "depth-per-nodes": depth_per_nodes}[sys.argv[1]]()
