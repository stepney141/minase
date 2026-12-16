#!/usr/bin/env python3
"""最終測定記録の表（Markdown）を、測定結果のJSONから作る。

使い方: tables_final.py <JSONのディレクトリ>
`<タグ>-cond-<条件>.json` を読み、基準（base）と最終（final）の集計を標準出力へ書く。
"""

from __future__ import annotations

import json
import sys
from pathlib import Path

D = Path(sys.argv[1])
LABEL = {"base": "基準", "final": "最終", "p6expand": "フェーズ0の試作"}
STAGE = {0: "不明", 1: "上界", 2: "最短確定", 3: "本手順復元"}


def load(tag: str, cond: str) -> list[dict]:
    payload = json.loads((D / f"{tag}-cond-{cond}.json").read_text(encoding="utf-8"))
    if "records" in payload:
        return payload["records"]
    return [r for rows in payload["by_hash"].values() for r in rows]


def n(value: int | float) -> str:
    return f"{value:,}"


def verified(r: dict) -> str | None:
    return None if r["error"] is not None else r["stats"]["verified"]


def exact(r: dict) -> bool:
    return bool(r.get("shortest")) and r["shortest"]["status"] == "exact"


def restored(r: dict) -> bool:
    return exact(r) and r["shortest"]["line"] == "restored"


def cooks(r: dict) -> bool:
    return bool(r.get("cook")) and r["cook"]["status"] in ("found", "none")


def total(rows: list[dict], key: str) -> int:
    return sum(int(r["stats"][key]) for r in rows if r["error"] is None)


def counts(rows: list[dict]) -> str:
    mate = sum(verified(r) == "mate" for r in rows)
    nomate = sum(verified(r) == "nomate" for r in rows)
    return f"{mate} / {nomate} / {len(rows) - mate - nomate}"


def any_table(conds: list[tuple[str, str, int | None]]) -> None:
    print("| 条件 | ビルド | 局面数 | 詰み / 不詰 / 不明 | 訪問数の合計 | 展開節点数の合計 | 検証器の訪問局面数 | 保存失敗 | 矛盾 | 所要時間の合計（秒） |")
    print("|---|---|---:|---|---:|---:|---:|---:|---:|---:|")
    for cond, label, hash_mib in conds:
        for tag in ("base", "final"):
            rows = [r for r in load(tag, cond) if hash_mib is None or int(r["hash_mib"]) == hash_mib]
            print(
                f"| {label} | {LABEL[tag]} | {len(rows)} | {counts(rows)} | {n(total(rows, 'visits'))} | "
                f"{n(total(rows, 'nodes'))} | {n(total(rows, 'verifier_positions'))} | "
                f"{n(total(rows, 'store_failures'))} | {total(rows, 'contradictions')} | "
                f"{total(rows, 'total_us') / 1e6:,.2f} |"
            )
    print()


def shortest_table(conds: list[tuple[str, str]]) -> None:
    print("| 条件 | ビルド | 詰み / 不詰 / 不明 | 最短確定 | 本手順復元 | 余詰検査完了 | 訪問数の合計 | 検証器の訪問局面数 | 再利用 | 保存失敗 | 矛盾 | 所要時間の合計（秒） |")
    print("|---|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|")
    for cond, label in conds:
        for tag in ("base", "final"):
            rows = load(tag, cond)
            has_cooks = any(r.get("cook") for r in rows)
            print(
                f"| {label} | {LABEL[tag]} | {counts(rows)} | {sum(map(exact, rows))} | "
                f"{sum(map(restored, rows))} | {sum(map(cooks, rows)) if has_cooks else '対象外'} | "
                f"{n(total(rows, 'visits'))} | {n(total(rows, 'verifier_positions'))} | "
                f"{n(total(rows, 'reuses'))} | {n(total(rows, 'store_failures'))} | "
                f"{total(rows, 'contradictions')} | {total(rows, 'total_us') / 1e6:,.2f} |"
            )
    print()


def stage(r: dict) -> int:
    if verified(r) != "mate":
        return 0
    return 3 if restored(r) else 2 if exact(r) else 1


def per_work(cond: str, tags: tuple[str, ...]) -> None:
    print("| 作品 | ビルド | 到達段階 | 手数 | 打ち切りの理由 | 初回の詰みの手数 | 上界の更新回数 | 訪問数 | 展開節点数 | 検証器の訪問局面数 | 再利用 | 保存失敗 | 所要時間（秒） | 最大常駐メモリ（MiB） |")
    print("|---|---|---|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|")
    for index in range(len(load(tags[0], cond))):
        for tag in tags:
            r = load(tag, cond)[index]
            s = r["stats"]
            first = r.get("stage_first", {}).get("exists")
            shortest = r.get("shortest") or {}
            print(
                f"| `{r['id']}` | {LABEL[tag]} | {STAGE[stage(r)]} | {len(r['moves']) or '-'} | "
                f"`{shortest.get('reason') or s['reason']}` | {first['plies'] if first else '-'} | "
                f"{r.get('upper_updates', 0)} | {n(int(s['visits']))} | {n(int(s['nodes']))} | "
                f"{n(int(s['verifier_positions']))} | {n(int(s['reuses']))} | {n(int(s['store_failures']))} | "
                f"{int(s['total_us']) / 1e6:,.1f} | {r['max_rss_kib'] / 1024:,.1f} |"
            )
    print()


def s_table() -> None:
    print("| ビルド | 試行 | 結果 | 手順の手数 | 訪問数 | 検証器の訪問局面数 | 探索核の時間（秒） | 検証の時間（秒） | 総時間（秒） | 最大常駐メモリ（MiB） |")
    print("|---|---:|---|---:|---:|---:|---:|---:|---:|---:|")
    for tag in ("base", "final"):
        for i, r in enumerate(load(tag, "s"), 1):
            s = r["stats"]
            print(
                f"| {LABEL[tag]} | {i} | {s['verified']} | {len(r['moves'])} | {n(int(s['visits']))} | "
                f"{n(int(s['verifier_positions']))} | {int(s['core_us']) / 1e6:.3f} | "
                f"{int(s['verify_us']) / 1e6:.3f} | {int(s['total_us']) / 1e6:.3f} | {r['max_rss_kib'] / 1024:,.2f} |"
            )
    print()


def have(tag: str, cond: str) -> bool:
    return (D / f"{tag}-cond-{cond}.json").exists()


def both(cond: str) -> bool:
    return have("base", cond) and have("final", cond)


if both("s"):
    print("### 条件S\n")
    s_table()
if both("v"):
    print("### 条件V\n")
    per_work("v", ("base", "final"))
print("### 目標anyの回帰\n")
any_table(
    [
        (c, label, h)
        for c, label, h in (
            ("n", "条件N（256 MiB、2,000万訪問）", None),
            ("a", "条件A（256 MiB、200万訪問）", None),
            ("b", "条件B（1,024 MiB、1問5分）", None),
            ("c", "条件C（256 MiB、20万訪問）", 256),
            ("c", "条件C（16 MiB、20万訪問）", 16),
            ("d", "条件D（16 MiB、1問5分）", None),
        )
        if both(c)
    ]
)
print("### 目標shortestとshortest_and_cooksの回帰\n")
shortest_table(
    [
        (c, label)
        for c, label in (
            ("c2", "条件C2（256 MiB、20万訪問）"),
            ("l", "条件L（1,024 MiB、3億訪問）"),
            ("m", "条件M（1,024 MiB、6,000万訪問）"),
            ("t", "条件T（1,024 MiB、1問5分）"),
            ("ns", "条件NS（1,024 MiB、2億訪問）"),
        )
        if both(c)
    ]
)
if both("ns"):
    print("### 条件NS（作品ごと）\n")
    per_work("ns", ("base", "final"))
if both("ms") and have("p6expand", "ms"):
    print("### 条件MS\n")
    per_work("ms", ("base", "p6expand", "final"))
