#!/usr/bin/env python3
"""自己対局の評価の依頼の記録から、スレッドの中とスレッドをまたいだ重複の割合を数える。

入力は、測定用の改変（onnx_trace.patch）を当てた生成器が環境変数MINASE_EVAL_TRACE_DIRの下に書く
evaluator-<番号>.binであり、1依頼32バイトの<QQQIHH>（入力のハッシュ、入力と手のラベルの列のハッシュ、
基準時刻からのナノ秒、評価器の中のバッチの通し番号、手の数、予約）の列である。
生成器は1スレッドに1つの評価器を作るので、評価器の番号をスレッドとみなす。

数える量は次のとおりで、鍵は「入力のハッシュ」と「入力と手のラベルの列のハッシュ」の両方で数える。
- バッチの中の重複：同じバッチの中で、同じ鍵が前に出た依頼の割合。
- スレッドの中の重複：同じスレッドで、同じ鍵が前のバッチか同じバッチの前に出た依頼の割合（容量の上限なし）。
- 全スレッドの重複：全スレッドの依頼をバッチの時刻の順に並べ、同じ鍵が前に出た依頼の割合（容量の上限なし）。
  時刻が同じ依頼はスレッドの番号、記録の順に並べる。スレッドをまたいだ重複は、全スレッドの重複からスレッドの中の重複を引いた割合とする。
- スレッドごとの容量つきキャッシュの当たりの割合：バッチの中の重複を除いた依頼について、スレッドごとに
  古い項目から捨てるキャッシュ（当たっても順序を変えない）を模擬する。1項目のバイト数は、入力22,896バイトに、
  手1つあたりラベル4バイトとlogit 4バイト、および価値と管理の64バイトを足した値で見積もる。

使い方: python3 dup_rates.py <MINASE_EVAL_TRACE_DIR> [...]
"""

import json
from pathlib import Path
import sys

import numpy as np

RECORD = np.dtype([("input", "<u8"), ("key", "<u8"), ("time", "<u8"), ("batch", "<u4"),
                   ("moves", "<u2"), ("reserved", "<u2")])
INPUT_BYTES = 22_896
BUDGETS_MIB = (64, 256, 512, 1024, 4096)


def entry_bytes(moves: int) -> int:
    return INPUT_BYTES + 8 * moves + 64


def first_seen_fraction(keys: np.ndarray) -> float:
    """列の中で、前に同じ値が出ていた要素の割合。"""
    return 1.0 - len(np.unique(keys)) / len(keys)


def fifo_hits(keys: np.ndarray, moves: np.ndarray, budget: int) -> int:
    """古い順に捨てる、当たっても順序を変えないキャッシュの当たりの数。"""
    entries: dict[int, int] = {}
    order: list[tuple[int, int]] = []
    head = 0
    used = 0
    hits = 0
    for key, count in zip(keys.tolist(), moves.tolist()):
        if key in entries:
            hits += 1
            continue
        size = entry_bytes(count)
        while used + size > budget and head < len(order):
            old_key, old_size = order[head]
            head += 1
            del entries[old_key]
            used -= old_size
        entries[key] = size
        order.append((key, size))
        used += size
    return hits


def analyze(directory: Path) -> dict:
    threads = [np.fromfile(path, dtype=RECORD)
               for path in sorted(directory.glob("evaluator-*.bin"), key=lambda p: int(p.stem.split("-")[1]))]
    if not threads or any(len(records) == 0 for records in threads):
        raise ValueError(f"{directory}: missing or empty evaluator records")
    total = sum(len(records) for records in threads)
    result = {"directory": str(directory), "threads": len(threads), "queries": total,
              "mean_moves": float(np.mean(np.concatenate([records["moves"] for records in threads])))}
    for field in ("input", "key"):
        in_batch = sum(len(records) - np.unique(np.stack([records["batch"].astype(np.uint64), records[field]]),
                                                axis=1).shape[1] for records in threads)
        within = sum(len(records) - len(np.unique(records[field])) for records in threads)
        merged = np.concatenate([np.stack([records["time"], np.full(len(records), index, dtype=np.uint64),
                                           np.arange(len(records), dtype=np.uint64), records[field]])
                                 for index, records in enumerate(threads)], axis=1)
        order = np.lexsort((merged[2], merged[1], merged[0]))
        global_dup = total - len(np.unique(merged[3][order]))
        caches = {}
        for budget in BUDGETS_MIB:
            hits = 0
            for records in threads:
                _, first = np.unique(np.stack([records["batch"].astype(np.uint64), records[field]]), axis=1,
                                     return_index=True)
                first.sort()
                hits += fifo_hits(records[field][first], records["moves"][first], budget * 1024 * 1024)
            caches[f"{budget}MiB"] = hits / total
        result[field] = {"in_batch": in_batch / total, "within_thread": within / total,
                         "all_threads": global_dup / total, "across_threads": (global_dup - within) / total,
                         "thread_cache_hits": caches}
    return result


def main() -> None:
    results = [analyze(Path(argument)) for argument in sys.argv[1:]]
    print(json.dumps(results, indent=2))


if __name__ == "__main__":
    main()
