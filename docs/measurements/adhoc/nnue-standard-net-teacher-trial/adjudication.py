#!/usr/bin/env python3
"""最後まで指した対局に、教師の生成器と同じ評価値による裁定を当てはめ、実際の勝者と比べる。

使い方: python3 adjudication.py <点数> <連続する手数> <対局の実行ディレクトリ>...

裁定の規則は、crates/minase/src/bin/minase/selfplay_gen/play.rs の EvaluationAdjudication に合わせる。
手番側の探索値を先手から見た値に直し、絶対値が<点数>以上で同じ側が優勢の手が<連続する手数>だけ続いた時点で、
その側の勝ちとする。詰みの値は数えず、連続を0に戻す。
引き分けと手数の上限で打ち切った局は勝者がないので、裁定になれば誤りに数える。
"""

import json
from pathlib import Path
import sys


def adjudicate(turns, limit, plies):
    """裁定した側と、裁定の後に指していた手数を返す。裁定にならなければNoneを返す。"""
    leader, count = None, 0
    for index, turn in enumerate(turns):
        score = (turn['evaluation'] or {'score': {'kind': None}})['score']
        if score['kind'] != 'cp' or abs(score['value']) < limit:
            leader, count = None, 0
            continue
        if turn['evaluation']['perspective'] != turn['side']:
            raise ValueError('探索値が手番側から見た値ではありません')
        ahead = turn['side'] if score['value'] > 0 else {'black': 'white', 'white': 'black'}[turn['side']]
        count = count + 1 if ahead == leader else 1
        leader = ahead
        if count == plies:
            return leader, len(turns) - 1 - index
    return None


def main():
    limit, plies = int(sys.argv[1]), int(sys.argv[2])
    print('実行ディレクトリ', '局数', '裁定', '誤り', '省ける手数の割合', sep='\t')
    for run in map(Path, sys.argv[3:]):
        games = decided = wrong = total = saved = 0
        for path in sorted((run / 'pairs').glob('*.json')):
            for game in json.loads(path.read_text())['games']:
                games += 1
                total += len(game['turns'])
                result = adjudicate(game['turns'], limit, plies)
                if result is not None:
                    decided += 1
                    wrong += result[0] != game['termination'].get('winner')
                    saved += result[1]
        print(run.name, games, decided, wrong, f'{saved / total:.1%}', sep='\t')


if __name__ == '__main__':
    main()
