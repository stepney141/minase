# minase 3.5.0の取り込み前後で通常探索を照合する

## 目的

[旧系列の評価関数を選んだ対局](../direct-screlu-evaluation/direct-screlu-evaluation-corrected-ltc.md)にはminase 3.4.0に旧系列の重みを読み込む機能を加えた実行ファイルを使った。
その後、[探索係数を比べる作業ブランチ](../../plans/archived/direct-screlu-search-coefficients.md)に[詰み探索を変更したminase 3.5.0](../../../CHANGELOG.md)を取り込んだ。
係数を変える前の通常探索（αβ探索）に、この版の違いが影響していないかを調べた。

## コマンドライン

[ビルド手順](direct-screlu-v350/build.sh)では、minase 3.4.0と3.5.0のソースを比較する。
規則の実装、通常のαβ探索、評価関数、探索係数、対局実行器について、スクリプトで指定したファイルとディレクトリに差分がないことを確かめてから、タグ`v3.5.0`のソースをビルドする。

主作業ツリーの`data/matches/`に対局記録を、`target/match-cache/`に元の対局に使った実行ファイルと3.5.0を取り込んだ版（`c4dda0b3`）をそろえ、ルートで次を実行する。
最後の集計では、3.5.0を取り込んだ版で補正版の重みを使った結果を`merged`、第3世代を使った結果を`merged3`として読み込む。
`compute`は作業機のメモリ使用量を制限するコマンドである。

```bash
set -euo pipefail
src=$PWD/data/worktrees/direct-screlu-search-coefficients/docs/measurements/adhoc/direct-screlu-v350
d=$(mktemp -d)
git diff --exit-code v3.4.0 f4f03a344d6811dc07ab7960f8bb1f944767b31b -- crates .cargo Cargo.toml Cargo.lock
compute env d="$d" /usr/bin/bash "$src/build.sh"
compute /usr/bin/bash "$src/measure.sh" "$d" target/match-cache/c4dda0b3881d2a7209dc012a8327ee20cb7dd662/minase
python3 -I - "$d" <<'PY'
from pathlib import Path
import json
import sys

d = Path(sys.argv[1])
def read(name):
    return list(map(json.loads, (d / (name + ".jsonl")).read_text().splitlines()))

for rule in ("lishogi", "JCSA"):
    pairs = [(x, y) for x, y in zip(read("merged"), read("merged3"), strict=True) if x["rule"] == rule]
    assert len(pairs) == 96
    assert all(all(x[k] == y[k] for k in ("rule", "pair", "game", "after", "stop")) for x, y in pairs)
    print(rule, sum(x["best"] != y["best"] for x, y in pairs), sum(x["score"] != y["score"] for x, y in pairs))
PY
```

[probe.py](direct-screlu-v350/probe.py)では、各局面で盤面と合法手の一覧、先を読まずに求めた評価値（静的評価値）、完了した反復ごとの探索情報、停止理由、最後の応答（`bestmove`行）を連結してSHA-256を求めた。
反復ごとの探索情報からは実行ごとに変動する毎秒の探索局面数と経過時間を除いた。
このハッシュ値と最善手などを1局面1行で保存し、[measure.sh](direct-screlu-v350/measure.sh)で結果ファイルをバイト単位で比較した。

## エンジン

評価関数には、[第3世代の重みと、旧系列の序中盤の点数を補正した重み（補正版）](../direct-screlu-evaluation/direct-screlu-evaluation-compatibility.md)を用いた。
第3世代のファイルのSHA-256は`415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9`、補正版は`d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451`である。

3.4.0の実行ファイルは作業開始時点のコミット`f4f03a34`から作った。
タグ`v3.4.0`（`d20cf221`）から文書だけが変わっており、両者のクレートとビルド設定は同じである。
下表の4つの実行ファイルすべてで第3世代を使い、旧系列の重みに対応した2つで補正版も使った。

| 比較対象 | コミット | 実行ファイルのSHA-256 |
|---|---|---|
| minase 3.4.0 | `f4f03a344d6811dc07ab7960f8bb1f944767b31b` | `ad48f4eb51a1841a64bc01f95f51ad578017bd256104789ced90f35027156daf` |
| 旧系列の重みに対応した版 | `e057548780ba86738fd1c25bcd67ab24b49b7430` | `7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d` |
| minase 3.5.0 | `6ba7768bb61be2efd4833bc8707cde1baa047abe` | `ab79e07d63f1178f1c8e1ebc532dc6d299dc8d2f375e8c37b10952dc8190d1bd` |
| 3.5.0を取り込んだ版 | `c4dda0b3881d2a7209dc012a8327ee20cb7dd662` | `aa4d443e2648d7269e13cdae03542ebd6b0232f1d8e1f6582fa8c2328e135d71` |

## 環境

2026年12月14日にIntel Core Ultra 7 265KF（物理20コア、メモリ30.9 GiB）で測定した。

局面は異なる規則で指した2つの対局記録から取った。
[長時間の対局](../direct-screlu-evaluation/direct-screlu-evaluation-corrected-ltc.md)の規則は`lishogi`（`L1,L2,P0,P3,R1,E1,E3`）だった。
[日本中将棋連盟の規則での対局](../direct-screlu-evaluation/direct-screlu-evaluation-jcsa-stc.md)は`JCSA`（`L0,P0,R1,E0`）だった。
各条件の先頭16ペアを使い、先後を入れ替えた2局の双方を対象とした。
各局で開始手順を除く実戦の手数の4分の1、2分の1、4分の3の時点を取り、端数を切り捨てた。
開始手順からの棋譜を与え、局面ごとに探索結果を消して1スレッド、置換表256 MiB、上限10万局面で読ませた。

## 結果

規則ごとに96局面、合計192局面を調べた。
第3世代では4つの実行ファイルすべての出力が、補正版では旧系列に対応した2つの実行ファイルの出力が、それぞれバイト単位で一致した。
全探索が局面数の上限で止まった。

| 評価関数 | 192局面の結果ファイルのSHA-256 |
|---|---|
| 第3世代 | `d3a07df7e8d2c9f6497a997101f10b530ec31f245242f14bacc17ea8b4b4c6ae` |
| 補正版 | `013608aca59d28ef7e7899e82b9f392e464a6df2f20e1b1bd6ad408e85115646` |

同じ実行ファイルでも評価関数によって結果が変わることを確認するため、3.5.0を取り込んだ版で重みだけを替えたところ、192局面すべてで静的評価値が変わった。
最後に選んだ手が変わったのは、`lishogi`で66局面、`JCSA`で75局面だった。

## 結論

2種類の規則で調べた192局面には、3.5.0の取り込みによって通常探索の結果が変わった例はなかった。
今回は1スレッドで読む局面数を制限したので、時間で打ち切る対局や、複数スレッドでの探索結果の一致を保証しない。
