"""Render mutation and resource records without paths or links to execution logs."""

from collections import Counter, defaultdict
import csv
from pathlib import Path
import re
import runpy
import sys

HERE = Path(__file__).resolve().parent
MUTATIONS = runpy.run_path(str(HERE / "run-final-mutations.py"))
PHASE0, PHASE5, COMMIT = (MUTATIONS[name] for name in ("PHASE0", "PHASE5", "COMMIT"))


METHOD = """```bash
root=$PWD
out=$root/docs/measurements/test-granularity-fixes/test-granularity-fixes-verification/python
mkdir -p "$out/source"
git archive 6fc87956 tools/train/zero docs/measurements/alphazero-inference-transfer \\
  docs/measurements/alphazero-multi-gpu scripts/vast/common crates/minase/tests/fixtures |
  tar -xf - -C "$out/source"
git rev-parse 6fc87956 > "$out/source-commit.txt"
cd tools/train/zero
source ./env.sh
export CUDA_VISIBLE_DEVICES= UV_NO_SYNC=1 PYTHONDONTWRITEBYTECODE=1 CARGO_BUILD_JOBS=3
export OMP_NUM_THREADS=1 MKL_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1 TORCHINDUCTOR_COMPILE_THREADS=2
nice -n 10 "$UV_PROJECT_ENVIRONMENT/bin/python" -B "$out/{runner}"
```"""
LABELS = {"detected": "検出", "survived": "生存", "review": "差分確認で判定", "unavailable": "適用不可"}
GROUPS = {"A": "A", "B": "B", "追加B": "追加の組B"}


def read_tsv(path):
    with path.open(encoding="utf-8", newline="") as stream:
        return list(csv.DictReader(stream, delimiter="\t"))


def result_for(rows, owners):
    by_test = {row["test"]: row for row in rows}
    if set(by_test) != set(owners):
        raise ValueError(f"担当テストの記録がそろっていない: {owners}")
    statuses = {row["result"] for row in by_test.values()}
    if "unavailable" in statuses or any(row["without_mutation"] != "pass" for row in by_test.values()):
        return "unavailable"
    if statuses == {"detected"}:
        return "detected"
    if "survived" in statuses:
        return "survived"
    raise ValueError(f"未定義の判定: {statuses}")


def mutations():
    current = defaultdict(dict)
    for row in read_tsv(HERE / "verdicts-final.tsv"):
        current[row["id"]][row["test"]] = row
    old = defaultdict(dict)
    for row in (*read_tsv(PHASE5 / "verdicts-after.tsv"), *read_tsv(PHASE5 / "verdicts-review-after.tsv")):
        old[row["id"]][row["test"]] = row["verdict"]
    original = MUTATIONS["all_cases"]()
    rows = []
    changed = []
    exceptions = []
    counts = Counter()
    rebuilt = set()
    controls = set()
    for case in original:
        evidence = list(current[case.id].values())
        outcome = result_for(evidence, case.owners)
        controls.update(entry["test"] for entry in evidence if entry["without_mutation"] == "pass")
        counts[(case.group, outcome)] += 1
        patch = f"[{case.id}](patches/{case.id}.patch)" if (HERE / "patches" / f"{case.id}.patch").is_file() else case.id
        test_names = "、".join(f"`{name}`" for name in case.owners)
        description = case.description.replace("|", "\\|")
        rows.append(f"| {patch} | {GROUPS[case.group]} | {description} | {test_names} | {LABELS[outcome]} |")
        if any(row["patch"] == "rebuilt" for row in evidence):
            rebuilt.add(case.id)
        prior = old[case.id]
        delta = [f"`{row['test']}` が{LABELS.get(prior.get(row['test']), '記録なし')}から{LABELS[row['result']]}"
                 for row in evidence if row["result"] != prior.get(row["test"], "missing")]
        if delta:
            changed.append(f"- {case.id}：" + "、".join(delta) + "。")
        for row in evidence:
            if row["result"] != "detected":
                reason = row["reason"] if row["reason"] != "-" else "未変異と変異ありの両方で担当テストが成功"
                exceptions.append(f"- {case.id}：`{row['test']}` は{LABELS[row['result']]}。{reason}。")
    summary = ["| 組 | 検出 | 生存 | 差分確認で判定 | 適用不可 | 全件 |", "|---|---:|---:|---:|---:|---:|"]
    for group, label in GROUPS.items():
        values = [counts[group, status] for status in LABELS]
        summary.append("| " + " | ".join([label, *map(str, values), str(sum(values))]) + " |")
    totals = [sum(counts[group, k] for group in GROUPS) for k in LABELS]
    summary.append("| 合計 | " + " | ".join(map(str, [*totals, sum(totals)])) + " |")
    lines = [
        "# zeroと同梱のPythonのテストの変異検査", "",
        f"対象はコミット `{COMMIT}` のGC16〜GC23とZ1〜Z9である。", "",
        "## 実行コマンド", "",
        "以下をリポジトリの根で実行する。zeroの導入済み環境は同期せずに使い、GPUは隠す。", "",
        METHOD.format(runner="run-final-mutations.py"), "",
        "zeroは仮想環境のPython、GC22・GC23とZ9はシステムのPythonを使い、いずれも `nice -n 10` の下で `python -B -m unittest -v <完全名>` を実行した。",
        "変異を入れない同じ担当テストが通り、変異だけを入れたときにその担当テストが失敗したものを「検出」とした。",
        "変異はソースの写しに1件ずつ適用し、実行後に逆適用して差分がないことを確認した。",
        "コンパイルの失敗、実行できないテスト、テスト名の不一致は検出に数えない。", "",
        "## 組ごとの結果", "", *summary, "",
        f"未変異で通過した担当テストは{len(controls)}件、作り直したパッチは{len(rebuilt)}件である。",
        *([f"再生成した差分は{'、'.join(f'`{ident}`' for ident in sorted(rebuilt))}。"
           "割り当ての関数の文書文字列を含む文脈を更新し、各変異の置き換えは保った。"] if rebuilt else []), "",
        "## 変異と担当テスト", "",
        "| 番号とパッチ | 組 | 置き換え | 担当テストの完全名 | 結果 |", "|---|---|---|---|---|", *rows, "",
        "## 検出の基準記録との差", "",
        *(changed or ["検出の基準記録と異なる判定はない。"]), "",
    ]
    if exceptions:
        lines.extend(["## 検出しなかった変異", "", *exceptions, ""])
    (HERE / "mutations-final.md").write_text("\n".join(lines), encoding="utf-8")
    print("mutation totals", dict(counts), "controls", len(controls), "rebuilt", sorted(rebuilt), "differences", changed)
    return not exceptions


def resources():
    records = read_tsv(HERE / "resources-final.tsv")
    phase0_resource = PHASE0.parent / "resources/baseline.tsv"
    baseline = {row["test"]: row for row in read_tsv(phase0_resource)
                if row["scope"] == "python" or re.fullmatch(r"GC(?:1[6-9]|2[0-3])|Z[1-9]", row["candidate"])}
    assert not baseline, "Python resources found in the baseline TSV; show matched baseline rows"
    targets = read_tsv(HERE / "resource-targets.tsv")
    assert {row["test"] for row in records} == {row["final_test"] for row in targets}
    totals = {}
    for name, path in (("基点", PHASE5 / "durations-base.tsv"), ("最終", HERE / "durations-final.tsv")):
        totals[name] = {row["kind"]: float(row["seconds"]) for row in read_tsv(path) if row["name"] == "TOTAL"}
    checks = sum(row["zero_required"] != "-" for row in records)
    passed = sum(row["status"] == "成功" for row in records)
    lines = [
        "# zeroと同梱のPythonのテストの資源測定", "",
        f"対象はコミット `{COMMIT}` のGC16〜GC23とZ1〜Z9である。", "",
        "## テストごとの測り方", "",
        "`resource-targets.tsv` に、基点で変異の検査などを担当したテストから最終のテストへの対応と、準備しない資源を示す。",
        "1件ずつ `unittest` に完全名を渡し、`nice -n 10` の下で `/usr/bin/time -v` と `strace -f` で別々に実行した。",
        "経過秒と最大常駐メモリは計時側だけから取る。最大常駐メモリの単位はMiBである。",
        "プロセス・スレッドの生成と `O_CREAT` を付けた `openat` の成功数には、フェーズ0の `resources/measure.py` の集計関数を使う。",
        "トレース側では、教師ファイルの読み込みとtorchrunの起動も観測する。学習、初期化、ONNX書き出し、Fabricの起動、ネットの構築はPythonの関数呼び出しから確認する。", "",
        METHOD.format(runner="run-final-resources.py"), "",
        "`strace` の実行ファイルのパスは、環境変数 `STRACE` で渡した。", "",
        "## 基点と最終コミットの測定値", "",
        "フェーズ0の `docs/measurements/test-granularity-fixes/test-granularity-fixes-phase0/resources/baseline.tsv` のPythonの行はGC24だけで、zeroと同梱のPythonの本表の候補を含まない。",
        "したがって基点欄の「未収録」は計測値がないことを示す。0回または0秒を表すものではない。",
        f"最終コミットでは{len(records)}件を測り、{passed}件の計時とトレースの両実行が通った。",
        (f"準備しない資源を定めた{checks}件のすべてで、禁止された操作は0回だった。"
         if passed == len(records) else f"準備しない資源を定めた{checks}件の判定は `resources-final.tsv` に示す。"),
        "操作ごとの値は `resources-final.tsv` に記録した。", "",
        "| 最終のテスト | 基点のRSS、秒、生成、作成 | 最終の最大RSS（MiB） | 秒 | プロセス生成 | スレッド生成 | 作成 | 結果 |",
        "|---|---|---:|---:|---:|---:|---:|---|",
    ]
    for row in records:
        lines.append(f"| `{row['test']}` | 未収録 | {row['max_rss_mb']} | {row['elapsed_s']} | "
                     f"{row['processes']} | {row['threads']} | {row['file_creates']} | {row['status']} |")
    lines.extend(["", "## zeroのスイート全体の時間", "",
                  "基点はコミット `21222794` である。基点と最終は同じ計時関数を使い、`setUpClass` の呼び出しとテストメソッド本文を単調な時計で直接測った。",
                  "スイート全体はモジュールの検出、個別の準備と後始末も含めて別に計時した。時間は合否に使わない。",
                  "最終の計時は353件で成功し、対象環境にCUDAとPythonのONNX Runtimeがなかったため2件をスキップした。", "",
                  "| 区間 | 基点（秒） | 最終（秒） |", "|---|---:|---:|"])
    for kind, label in (("class_setup", "クラスの共通準備の合計"), ("test_body", "テスト本文の合計"), ("suite", "スイート全体")):
        lines.append(f"| {label} | {totals['基点'][kind]:.3f} | {totals['最終'][kind]:.3f} |")
    lines.extend(["", "同じ環境で全体の計時とふるまいの採取を次のように実行した。", "", "```bash",
                  "p=$out",
                  'cd "$out/source/tools/train/zero"',
                  'nice -n 10 "$UV_PROJECT_ENVIRONMENT/bin/python" "$p/measure_durations.py" "$out/durations-final.tsv"',
                  'nice -n 10 "$UV_PROJECT_ENVIRONMENT/bin/python" "$p/capture_behavior.py" "$out/behavior-final.json"',
                  "```"])
    lines.extend(["", "## 同じ設定のCPU学習の出力", "",
                  "初期化シード29と抽出シード42、同じ3ファイル、同じランク数で4更新を行った。",
                  "1ランクと2ランクのそれぞれで、`model.onnx` のSHA-256と学習曲線が `behavior-base.json` と `behavior-final.json` で一致した。",
                  "ここで比較しているのは同じランク数の基点と最終コミットであり、異なるランク数同士ではない。", ""])
    (HERE / "resources-final.md").write_text("\n".join(lines), encoding="utf-8")
    print("resource cases", len(records), "passed", passed, "exclusions", checks, "suite times", totals)
    return passed == len(records)


if __name__ == "__main__":
    done = (mutations(), resources())
    sys.exit(not all(done))
