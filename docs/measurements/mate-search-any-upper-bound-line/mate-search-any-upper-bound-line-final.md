# 「詰み探索の既定の目標と上界の手順における受け方の応手選択の改良」の最終測定

## 目的

本測定は、[設計書](../../plans/archived/mate-search-any-upper-bound-line.md)のフェーズ1とフェーズ2を実装した最終ビルド（コミット`f0558ed9b9d1d8668057730c80538c1ec16d5408`）を着手時点の基準ビルド（タグ`v3.5.0`、コミット`6ba7768bb61be2efd4833bc8707cde1baa047abe`）と比べ、同設計書が定める測定の完了条件（項目2から項目8まで）をすべて満たすかを判定する。

## コマンドライン

測定は2026年12月15日に実施した。
再現用の測定と照合のスクリプトは[`measure_final.py`](mate-search-any-upper-bound-line-final/measure_final.py)であり、問題の局面文字列（SFEN）と作意を除いた各条件のCSVおよび完了条件の自動照合結果（[`final-summary.json`](mate-search-any-upper-bound-line-final/final-summary.json)）とあわせて本記録と同名のディレクトリ[`mate-search-any-upper-bound-line-final/`](mate-search-any-upper-bound-line-final/)に置いている。
3,257手詰の作品「摩天楼」と300手超の長編7作品からなる入力ファイルは、[数千手の詰め中将棋のフェーズ0監査報告](../../audits/mate-search-long-mates-2026-12-14.md)の`run_phase0.py prepare-long`で原典のHTMLから生成した。
古典詰め中将棋作品集3冊の`positions.csv`（150問）と`problems.csv`（重複を除いた144問、および手数既知の121問）は、[既存の詰将棋ソルバfmcsとの比較測定](../adhoc/go-mate-vs-fmcs-aligned-conditions.md)の手順で用意した。

測定は全11条件で行った（各条件の設定は「結果」節の各表に示す）。
訪問数上限で打ち切る決定論的な7条件は、単一プロセスで実行する条件Vと条件Cを論理CPU 14に、3並列で実行する条件N、条件A、条件C2、条件L、および条件Mを論理CPU 14〜16に固定して実行した。
実時間で打ち切る4条件はマシン全体の他負荷がない状態で実行し、条件Sを論理CPU 0に、8並列で実行する条件B、条件D、および条件Tを論理CPU 0〜7に固定した。

```bash
SCRIPT=docs/measurements/mate-search-any-upper-bound-line/mate-search-any-upper-bound-line-final/measure_final.py
OUT_DIR=docs/measurements/mate-search-any-upper-bound-line/mate-search-any-upper-bound-line-final
TMP_JSON=/tmp/mate-any-ub-final/json
BASE_BIN=/tmp/mate-any-ub-data/minase-base
FINAL_BIN=target/release/minase
EVAL_FILE=/mnt/synology_nas/minase/nnue/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin
LONG_DATA=/tmp/mate-any-ub-data
ALIGN_DATA=data/go-mate-vs-fmcs-aligned-conditions
CORPUS=docs/measurements/mate-search/mate-search-corpus-v1/corpus.json

# 訪問数固定の7条件（V, N, A, C, C2, L, M）
python3 "$SCRIPT" run --cond cond-v --goal-override shortest --engine "$BASE_BIN" --eval-file "$EVAL_FILE" \
  --matenro-json "$LONG_DATA/matenro.json" --cores 14 \
  --out-csv "$OUT_DIR/cond-v-baseline-shortest.csv" --out-json "$TMP_JSON/base-cond-v-sh.json"
python3 "$SCRIPT" run --cond cond-v --engine "$FINAL_BIN" --eval-file "$EVAL_FILE" \
  --matenro-json "$LONG_DATA/matenro.json" --cores 14 \
  --out-csv "$OUT_DIR/cond-v.csv" --out-json "$TMP_JSON/cand-cond-v.json"

python3 "$SCRIPT" run --cond cond-n --engine "$BASE_BIN" --eval-file "$EVAL_FILE" \
  --long-problems "$LONG_DATA/long_problems.csv" --cores 14,15,16 \
  --out-csv "$OUT_DIR/cond-n-baseline-256mib.csv" --out-json "$TMP_JSON/base-cond-n.json"
python3 "$SCRIPT" run --cond cond-n --goal-override shortest --engine "$BASE_BIN" --eval-file "$EVAL_FILE" \
  --long-problems "$LONG_DATA/long_problems.csv" --cores 14,15,16 \
  --out-csv "$OUT_DIR/cond-n-baseline-shortest-256mib.csv" --out-json "$TMP_JSON/base-cond-n-sh.json"
python3 "$SCRIPT" run --cond cond-n --engine "$FINAL_BIN" --eval-file "$EVAL_FILE" \
  --long-problems "$LONG_DATA/long_problems.csv" --cores 14,15,16 \
  --out-csv "$OUT_DIR/cond-n-256mib.csv" --out-json "$TMP_JSON/cand-cond-n.json"

python3 "$SCRIPT" run --cond cond-a --engine "$BASE_BIN" --eval-file "$EVAL_FILE" \
  --positions "$ALIGN_DATA/positions.csv" --cores 14,15,16 \
  --out-csv "$OUT_DIR/cond-a-baseline-256mib.csv" --out-json "$TMP_JSON/base-cond-a.json"
python3 "$SCRIPT" run --cond cond-a --goal-override shortest --engine "$BASE_BIN" --eval-file "$EVAL_FILE" \
  --positions "$ALIGN_DATA/positions.csv" --cores 14,15,16 \
  --out-csv "$OUT_DIR/cond-a-baseline-shortest-256mib.csv" --out-json "$TMP_JSON/base-cond-a-sh.json"
python3 "$SCRIPT" run --cond cond-a --engine "$FINAL_BIN" --eval-file "$EVAL_FILE" \
  --positions "$ALIGN_DATA/positions.csv" --cores 14,15,16 \
  --out-csv "$OUT_DIR/cond-a-256mib.csv" --out-json "$TMP_JSON/cand-cond-a.json"

python3 "$SCRIPT" run --cond cond-c --engine "$BASE_BIN" --eval-file "$EVAL_FILE" \
  --corpus "$CORPUS" --cores 14 \
  --out-csv "$OUT_DIR/cond-c-baseline.csv" --out-json "$TMP_JSON/base-cond-c.json"
python3 "$SCRIPT" run --cond cond-c --goal-override shortest --hash-list 16 --engine "$BASE_BIN" --eval-file "$EVAL_FILE" \
  --corpus "$CORPUS" --cores 14 \
  --out-csv "$OUT_DIR/cond-c-baseline-shortest.csv" --out-json "$TMP_JSON/base-cond-c-16-sh.json"
python3 "$SCRIPT" run --cond cond-c --engine "$FINAL_BIN" --eval-file "$EVAL_FILE" \
  --corpus "$CORPUS" --cores 14 \
  --out-csv "$OUT_DIR/cond-c.csv" --out-json "$TMP_JSON/cand-cond-c.json"

python3 "$SCRIPT" run --cond cond-c2 --engine "$BASE_BIN" --eval-file "$EVAL_FILE" \
  --corpus "$CORPUS" --cores 14,15,16 \
  --out-csv "$OUT_DIR/cond-c2-baseline-256mib.csv" --out-json "$TMP_JSON/base-cond-c2.json"
python3 "$SCRIPT" run --cond cond-c2 --engine "$FINAL_BIN" --eval-file "$EVAL_FILE" \
  --corpus "$CORPUS" --cores 14,15,16 \
  --out-csv "$OUT_DIR/cond-c2-256mib.csv" --out-json "$TMP_JSON/cand-cond-c2.json"

python3 "$SCRIPT" run --cond cond-l --engine "$BASE_BIN" --eval-file "$EVAL_FILE" \
  --problems "$ALIGN_DATA/problems.csv" --cores 14,15,16 \
  --out-csv "$OUT_DIR/cond-l-baseline-1024mib.csv" --out-json "$TMP_JSON/base-cond-l.json"
python3 "$SCRIPT" run --cond cond-l --engine "$FINAL_BIN" --eval-file "$EVAL_FILE" \
  --problems "$ALIGN_DATA/problems.csv" --cores 14,15,16 \
  --out-csv "$OUT_DIR/cond-l-1024mib.csv" --out-json "$TMP_JSON/cand-cond-l.json"

python3 "$SCRIPT" run --cond cond-m --engine "$BASE_BIN" --eval-file "$EVAL_FILE" \
  --problems "$ALIGN_DATA/problems.csv" --cores 14,15,16 \
  --out-csv "$OUT_DIR/cond-m-baseline-1024mib.csv" --out-json "$TMP_JSON/base-cond-m.json"
python3 "$SCRIPT" run --cond cond-m --engine "$FINAL_BIN" --eval-file "$EVAL_FILE" \
  --problems "$ALIGN_DATA/problems.csv" --cores 14,15,16 \
  --out-csv "$OUT_DIR/cond-m-1024mib.csv" --out-json "$TMP_JSON/cand-cond-m.json"

# 時間制限つきの4条件（S, B, D, T、無負荷）
python3 "$SCRIPT" run --cond cond-s --trials 3 --engine "$FINAL_BIN" --eval-file "$EVAL_FILE" \
  --matenro-json "$LONG_DATA/matenro.json" --cores 0 \
  --out-csv "$OUT_DIR/cond-s-256mib.csv" --out-json "$TMP_JSON/cand-cond-s.json"

python3 "$SCRIPT" run --cond cond-b --engine "$BASE_BIN" --eval-file "$EVAL_FILE" \
  --problems "$ALIGN_DATA/problems.csv" --cores 0,1,2,3,4,5,6,7 \
  --out-csv "$OUT_DIR/cond-b-baseline-1024mib.csv" --out-json "$TMP_JSON/base-cond-b.json"
python3 "$SCRIPT" run --cond cond-b --engine "$FINAL_BIN" --eval-file "$EVAL_FILE" \
  --problems "$ALIGN_DATA/problems.csv" --cores 0,1,2,3,4,5,6,7 \
  --out-csv "$OUT_DIR/cond-b-1024mib.csv" --out-json "$TMP_JSON/cand-cond-b.json"

python3 "$SCRIPT" run --cond cond-d --engine "$BASE_BIN" --eval-file "$EVAL_FILE" \
  --problems "$ALIGN_DATA/problems.csv" --cores 0,1,2,3,4,5,6,7 \
  --out-csv "$OUT_DIR/cond-d-baseline-16mib.csv" --out-json "$TMP_JSON/base-cond-d.json"
python3 "$SCRIPT" run --cond cond-d --engine "$FINAL_BIN" --eval-file "$EVAL_FILE" \
  --problems "$ALIGN_DATA/problems.csv" --cores 0,1,2,3,4,5,6,7 \
  --out-csv "$OUT_DIR/cond-d-16mib.csv" --out-json "$TMP_JSON/cand-cond-d.json"

python3 "$SCRIPT" run --cond cond-t --engine "$BASE_BIN" --eval-file "$EVAL_FILE" \
  --problems "$ALIGN_DATA/problems.csv" --cores 0,1,2,3,4,5,6,7 \
  --out-csv "$OUT_DIR/cond-t-baseline-1024mib.csv" --out-json "$TMP_JSON/base-cond-t.json"
python3 "$SCRIPT" run --cond cond-t --engine "$FINAL_BIN" --eval-file "$EVAL_FILE" \
  --problems "$ALIGN_DATA/problems.csv" --cores 0,1,2,3,4,5,6,7 \
  --out-csv "$OUT_DIR/cond-t-1024mib.csv" --out-json "$TMP_JSON/cand-cond-t.json"

# 完了条件（項目2〜項目8）の一括照合
python3 "$SCRIPT" verify --mode final \
  --cand-s "$TMP_JSON/cand-cond-s.json" \
  --base-v-shortest "$TMP_JSON/base-cond-v-sh.json" \
  --cand-v "$TMP_JSON/cand-cond-v.json" \
  --base-n "$TMP_JSON/base-cond-n.json" \
  --base-n-shortest "$TMP_JSON/base-cond-n-sh.json" \
  --cand-n "$TMP_JSON/cand-cond-n.json" \
  --base-a "$TMP_JSON/base-cond-a.json" \
  --base-a-shortest "$TMP_JSON/base-cond-a-sh.json" \
  --cand-a "$TMP_JSON/cand-cond-a.json" \
  --base-b "$TMP_JSON/base-cond-b.json" \
  --cand-b "$TMP_JSON/cand-cond-b.json" \
  --base-c "$TMP_JSON/base-cond-c.json" \
  --base-c-16-shortest "$TMP_JSON/base-cond-c-16-sh.json" \
  --cand-c "$TMP_JSON/cand-cond-c.json" \
  --base-d "$TMP_JSON/base-cond-d.json" \
  --cand-d "$TMP_JSON/cand-cond-d.json" \
  --base-c2 "$TMP_JSON/base-cond-c2.json" \
  --cand-c2 "$TMP_JSON/cand-cond-c2.json" \
  --base-l "$TMP_JSON/base-cond-l.json" \
  --cand-l "$TMP_JSON/cand-cond-l.json" \
  --base-m "$TMP_JSON/base-cond-m.json" \
  --cand-m "$TMP_JSON/cand-cond-m.json" \
  --base-t "$TMP_JSON/base-cond-t.json" \
  --cand-t "$TMP_JSON/cand-cond-t.json" \
  --out-json "$OUT_DIR/final-summary.json"
```

詰み探索自体に乱数シードはない。

## 対象

比較した2つのビルドは次のとおりである。

- **基準ビルド**: コミット`6ba7768bb61be2efd4833bc8707cde1baa047abe`（タグ`v3.5.0`）。目標`any`では検証器が各受け方手番で最初に試した合法手（`frame.cursor == 1`）だけを記録して返し、上界の手順（`UpperBound`）と記録表（`ReuseTable`）の応手比較でも同じ高さの受け方応手が並んだときは先に試した候補を残す。
- **最終ビルド**: コミット`f0558ed9b9d1d8668057730c80538c1ec16d5408`（ブランチ`mate-search-any-upper-bound-line`）。先頭合法手を記録する旧経路を廃止し、目標`any`を含むすべての詰み検証で上界の手順を返す。さらに、上界の手順と記録表の応手更新で同じ高さの受け方応手が並んだときは、直後の1手で残りの王駒をすべて取られない応手（王手を回避する応手）を優先する。

どちらもRust 1.100.0と`RUSTFLAGS="-C target-cpu=native -C llvm-args=-inline-threshold=1000"`を用いて`cargo build --release --bin minase`（`lto = true`、`codegen-units = 1`）でビルドした。
USIの初期化（`isready`）には評価ネット`415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin`を指定した（詰み探索自体は評価ネットを参照しない）。

## 環境

- マシン: Linux 6.18.65-1-lts x86_64
- CPU: Intel Core Ultra 7 265KF（20物理コア、ハイパースレッディングなし。論理CPU 0〜7が性能コア、論理CPU 8〜19が高効率コア）
- メモリ: 31 GiB（31,679 MiB）
- 並行動作と並列数:
  - 訪問数固定の決定論的な7条件（条件V、条件N、条件A、条件C、条件C2、条件L、条件M）は、別セッションの対局測定（論理CPU 0〜16で同時10局）および固定訪問数検査3本（論理CPU 17〜19）と並行して、空きコアである高効率コア（単一プロセス条件の条件Vと条件Cは論理CPU 14、複数問題条件の条件N、条件A、条件C2、条件L、および条件Mは論理CPU 14〜16の3並列）に`taskset -c`で固定して実行した。これらの条件はすべて訪問数上限による打ち切りであり、CPU負荷によって結論、訪問数、手数、および手順は変化しない。
  - 時間制限つきの4条件（条件S、条件B、条件D、条件T）は、別セッションの測定がすべて停止した無負荷状態（開始時点の1分ロードアベレージ0.97、稼働中の他エンジンプロセス0本）で実行した。条件Sは性能コア1個（論理CPU 0）に固定して1試行ずつ新しいプロセスを起動し、条件B、条件D、および条件Tは性能コア8個（論理CPU 0〜7）に1ワーカーずつ固定して8問並列で実行した。

## 結果

全11条件における延べ3,916試行（基準ビルド2,204試行、最終ビルド1,712試行）すべてにおいて、検証の矛盾（`contradictions`）は0件、エンジンの異常終了は0件だった。
返されたすべての詰み手順と余詰手順を別プロセスの審判（USIの`usinewgame`、`position`、`moves`、および`state`）で先頭から再生した結果、最終手の直前まで対局継続（`ongoing`）であり、最終手ちょうどで攻め方の勝ちになることを全件で確認した。
さらに、手順長が2手以上かつ最終手の勝敗理由が王駒捕獲（`royal-capture`）である手順について、最後から2手目の受け方局面に王手を回避する合法応手が残っていないかを別プロセスの審判で全数検査した（末尾の王手回避検査）。
基準ビルドでは目標`any`の詰み手順の大半（条件Aの126問中126問、条件Bの123問中123問、条件Cの256 MiB版と16 MiB版のそれぞれで228問中119問、条件Dの121問中121問）と、目標`shortest`および`shortest_and_cooks`の未復元の上界手順の一部（条件C2で5問、条件Mで2問、条件Tで1問）がこの検査で違反となった。
これに対し、最終ビルドでは全11条件の詰み手順および余詰手順を通じて違反は**0件**だった（完了条件の項目2を達成）。

なお、以下の表における「再探索回数」は検証中に探索核（df-pnによる候補探索部）を呼び直した回数、「保存失敗」は4連想置換表の組に空きがなく確定値を保存できなかった回数、「再利用回数」は検証済みの部分木を記録表から再利用して再生を省いた回数を指す。

### 条件S・条件V（「摩天楼」の時間制限実行と置換表容量別実行）

最終ビルドに対する最初の連続3試行として計測した条件S（「摩天楼」、既定の置換表256 MiB・目標`any`、制限時間60秒、性能コア0固定）と、置換表容量を変えた条件V（「摩天楼」、目標`any`、訪問数上限1,000万、高効率コア14固定）の結果を次の表に示す。

| 条件と試行 | 容量 | 検証後の結論 | 返却手数 | 最終手の勝敗理由 | 訪問数（`visits`） | 展開節点数（`nodes`） | 再探索の展開節点数（割合） | 検証器の訪問局面数 | 再探索回数 | 保存失敗 | 再利用回数 | エンジン総時間（秒） | 実経過時間（秒） |
|---|---|---|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 条件S（試行1） | 256 MiB | 詰み | 3,271 | `mate` | 4,814,153 | 2,956,542 | 0（0.00%） | 1,856,933 | 0 | 0 | 662 | 21.555 | 21.601 |
| 条件S（試行2） | 256 MiB | 詰み | 3,271 | `mate` | 4,814,153 | 2,956,542 | 0（0.00%） | 1,856,933 | 0 | 0 | 662 | 21.605 | 21.650 |
| 条件S（試行3） | 256 MiB | 詰み | 3,271 | `mate` | 4,814,153 | 2,956,542 | 0（0.00%） | 1,856,933 | 0 | 0 | 662 | 21.581 | 21.628 |
| 条件V（256 MiB） | 256 MiB | 詰み | 3,271 | `mate` | 4,814,153 | 2,956,542 | 0（0.00%） | 1,856,933 | 0 | 0 | 662 | 28.950 | 29.043 |
| 条件V（64 MiB） | 64 MiB | 詰み | 3,271 | `mate` | 4,821,626 | 2,959,543 | 0（0.00%） | 1,861,405 | 0 | 0 | 128 | 28.945 | 29.005 |
| 条件V（16 MiB） | 16 MiB | 詰み | 3,271 | `mate` | 4,926,494 | 3,088,855 | 38（0.00%） | 1,836,864 | 16 | 630 | 40 | 29.817 | 29.863 |

条件Sでは最初の連続3試行すべてが約21.60〜21.65秒（制限60秒の約36%）で完了し、いずれも3,270手目に唯一の王手回避手`1b1a`を選び、3,271手目`1d1c`で詰み裁定（`state`出力の`win black mate`）に至る3,271手の手順を返した（完了条件の項目3を達成）。
条件Vでも256 MiB、64 MiB、および16 MiBの3容量すべてで3,271手・詰み裁定（`mate`）の検証済み詰み手順を返し、訪問数と上界手数が基準ビルドの目標`shortest`における第1工程（`exists`）と全容量で完全に一致した（完了条件の項目4を達成）。
なお、条件Vの実経過時間が約29秒であるのは高効率コア14で実行したためであり、訪問数と手順は性能コア0の条件Sと同一である。

### 条件N（300手超の長編集合7作品）

「摩天楼」以外の300手を超える7作品に対する条件N（置換表256 MiB、目標`any`、訪問数上限2,000万）の比較結果を次の表に示す。

| 作品識別子 | 図番号 | 作意の手数 | 基準`any`の返却手数 | 基準`shortest`第1工程（`exists`） | 最終`any`の結論 | 最終`any`の返却手数 | 最終手の勝敗理由 | 最終`any`の訪問数 | 検証器の訪問局面数 | 再利用回数 | エンジン総時間（秒） |
|---|---|---:|---:|---|---|---:|---|---:|---:|---:|---:|
| `tumechu10` | 第10図 | 483 | 3 | 詰み（64,031訪問・483手） | 詰み | 483 | `mate` | 64,031 | 28,673 | 1 | 0.212 |
| `tumechu12` | 第12図 | 1,009 | なし | 不明（20,000,000訪問） | 不明 | なし | なし | 20,000,000 | 3,111,210 | 12,222 | 157.108 |
| `tumechu20` | 第20図 | 455 | 3 | 詰み（546,702訪問・493手） | 詰み | 493 | `mate` | 546,702 | 253,336 | 1,585 | 2.472 |
| `tumechu30` | 第30図 | 365 | 3 | 詰み（101,330訪問・111手） | 詰み | 111 | `mate` | 101,330 | 13,517 | 34 | 0.464 |
| `tumechu60` | 第60図 | 1,343 | なし | 不明（20,000,000訪問） | 不明 | なし | なし | 20,000,000 | 9,287,583 | 5,554 | 86.274 |
| `tumechu70` | 第70図 | 307 | 3 | 詰み（42,583訪問・307手） | 詰み | 307 | `mate` | 42,583 | 33,811 | 1 | 0.109 |
| `tumechu90` | 第90図 | 315 | 3 | 詰み（3,198,058訪問・315手） | 詰み | 315 | `mate` | 3,198,058 | 1,511,819 | 717 | 16.749 |

基準ビルドの目標`any`では、確定した5作品すべてが王手放置による3手手順になっていた。
これに対し最終ビルドでは、確定した5作品（第10図、第20図、第30図、第70図、第90図）すべてで最終手が詰み裁定（`mate`）に至る上界の手順（111〜493手、第30図は作意より短い111手の余詰順）を返した。
また、未確定の2作品を含む全7作品で、基準ビルドの目標`shortest`における第1工程（`exists`）と結論、訪問数、および上界手数が完全に一致した（完了条件の項目5を達成）。

### 条件A・条件B・条件C・条件D（目標`any`の回帰測定）

目標`any`を用いる既存の回帰測定4条件における基準ビルドと最終ビルドの比較を次の表に示す。
「結論内訳」は「詰み / 不詰 / 不明」の件数、「返却手数の範囲」は詰みを確定した問題における返却手順長の最小値〜最大値、「末尾回避違反」は末尾の王手回避検査で違反となった詰み手順の件数である。

| 条件 | ビルド | 対象数 | 結論内訳（詰 / 不詰 / 不明） | 返却手数の範囲 | 末尾回避違反 | 総訪問数 | 総展開節点数 | 検証器の総訪問局面数 | 総再利用回数 | エンジン時間合計（秒） |
|---|---|---:|---|---|---:|---:|---:|---:|---:|---:|
| 条件A（256 MiB・200万訪問） | 基準（`6ba7768b`） | 150 | 126 / 21 / 3 | 3〜5 | 126 | 19,067,066 | 16,921,382 | 2,144,919 | 34,933 | 117.80 |
| 条件A（256 MiB・200万訪問） | 最終（`f0558ed9`） | 150 | 126 / 21 / 3 | 5〜75 | 0 | 19,067,066 | 16,921,382 | 2,144,919 | 34,933 | 117.72 |
| 条件B（1,024 MiB・1問5分） | 基準（`6ba7768b`） | 144 | 123 / 21 / 0 | 3〜5 | 123 | 63,088,553 | 58,339,209 | 4,748,603 | 35,656 | 351.17 |
| 条件B（1,024 MiB・1問5分） | 最終（`f0558ed9`） | 144 | 123 / 21 / 0 | 5〜75 | 0 | 63,088,553 | 58,339,209 | 4,748,603 | 35,656 | 352.33 |
| 条件C（256 MiB・20万訪問） | 基準（`6ba7768b`） | 338 | 228 / 100 / 10 | 1〜11 | 119 | 1,786,316 | 1,094,683 | 691,583 | 4,029 | 6.61 |
| 条件C（256 MiB・20万訪問） | 最終（`f0558ed9`） | 338 | 228 / 100 / 10 | 1〜81 | 0 | 1,786,316 | 1,094,683 | 691,583 | 4,029 | 6.59 |
| 条件C（16 MiB・20万訪問） | 基準（`6ba7768b`） | 338 | 228 / 100 / 10 | 1〜11 | 119 | 1,786,555 | 1,094,683 | 691,822 | 3,987 | 6.55 |
| 条件C（16 MiB・20万訪問） | 最終（`f0558ed9`） | 338 | 228 / 100 / 10 | 1〜81 | 0 | 1,786,555 | 1,094,683 | 691,822 | 3,987 | 6.54 |
| 条件D（16 MiB・1問5分） | 基準（`6ba7768b`） | 144 | 121 / 21 / 2 | 3〜5 | 121 | 446,043,688 | 66,133,789 | 379,909,159 | 37,855 | 686.57 |
| 条件D（16 MiB・1問5分） | 最終（`f0558ed9`） | 144 | 121 / 21 / 2 | 5〜71 | 0 | 438,847,016 | 64,425,757 | 374,420,519 | 37,855 | 687.10 |

訪問数固定の条件Aおよび条件C（256 MiBと16 MiB）では、基準ビルドの目標`any`が確定した結論を全問で維持しただけでなく、総訪問数、展開節点数、検証器の総訪問局面数、および総再利用回数も1の差もなく一致した。
さらに、基準ビルドの目標`shortest`における第1工程（`exists`、不詰と不明では最終結果）と、結論、訪問数、および上界手数も全問で一致した（完了条件の項目6を達成）。

時間制限つき（1問5分）の条件Bでは、完了条件が定める240秒の判定基準を基準ビルドで超えた1問（`kh01`、基準257.51秒、基準・最終ともに詰み確定）が比較判定の対象外となった。
ただし、その1問を含め144問すべての確定結論（詰み123問、不詰21問）は基準と完全に一致し、エンジン時間合計の差も0.33%（351.17秒対352.33秒）に収まった。
条件D（16 MiB・1問5分）では、基準ビルドが確定した142問（詰み121問、不詰21問）すべてが基準で240秒以内に完了しており（除外0件）、最終ビルドでもその142問すべての結論を1問も失わず維持した（完了条件の項目8のうち条件Bと条件Dを達成）。

### 条件C2・条件L・条件M・条件T（目標`shortest`および`shortest_and_cooks`の回帰測定）

目標`shortest`および`shortest_and_cooks`で、上限つきの探索のもと最短手数の確定、手順復元、および余詰検査を行う4条件の比較を次の表に示す。
「最短確定」は`mate-shortest`が`status=exact`となった件数、「本手順復元」は`line=restored`となった件数、「余詰内訳」は詰み確定問題における`mate-cook`の「あり（`found`） / なし（`none`） / 未完了」の件数、「末尾回避違反」は本手順と余詰手順の合計違反件数である。

| 条件 | ビルド | 結論内訳（詰 / 不詰 / 不明） | 最短確定 | 本手順復元 | 余詰内訳（あり / なし / 未完） | 末尾回避違反 | 総訪問数 | 総展開節点数 | 総保存失敗 | エンジン時間合計（秒） |
|---|---|---|---:|---:|---|---:|---:|---:|---:|---:|
| 条件C2（338局面・256 MiB・20万訪問） | 基準（`6ba7768b`） | 228 / 100 / 10 | 220 | 220 | 対象外 | 5 | 3,514,082 | 2,176,812 | 0 | 12.35 |
| 条件C2（338局面・256 MiB・20万訪問） | 最終（`f0558ed9`） | 228 / 100 / 10 | 220 | 220 | 対象外 | 0 | 3,514,082 | 2,176,812 | 0 | 12.31 |
| 条件L（長手数5問・1,024 MiB・3億訪問） | 基準（`6ba7768b`） | 5 / 0 / 0 | 5 | 5 | 4 / 1 / 0 | 0 | 304,192,752 | 79,571,302 | 0 | 1,367.39 |
| 条件L（長手数5問・1,024 MiB・3億訪問） | 最終（`f0558ed9`） | 5 / 0 / 0 | 5 | 5 | 4 / 1 / 0 | 0 | 304,192,752 | 79,571,302 | 0 | 1,314.67 |
| 条件M（121問・1,024 MiB・6,000万訪問） | 基準（`6ba7768b`） | 121 / 0 / 0 | 119 | 119 | 65 / 54 / 2 | 2 | 380,436,863 | 142,021,650 | 0 | 2,068.81 |
| 条件M（121問・1,024 MiB・6,000万訪問） | 最終（`f0558ed9`） | 121 / 0 / 0 | 119 | 119 | 65 / 54 / 2 | 0 | 380,436,863 | 142,021,650 | 0 | 2,064.12 |
| 条件T（121問・1,024 MiB・1問5分） | 基準（`6ba7768b`） | 121 / 0 / 0 | 120 | 120 | 65 / 54 / 2 | 1 | 411,517,823 | 148,198,979 | 0 | 1,799.35 |
| 条件T（121問・1,024 MiB・1問5分） | 最終（`f0558ed9`） | 121 / 0 / 0 | 120 | 120 | 65 / 54 / 2 | 0 | 409,244,543 | 148,067,500 | 0 | 1,804.99 |

訪問数固定の条件C2、条件L、および条件Mでは、所要時間を除く統計12項目、`mate-shortest`の全判定欄、復元済みの本手順（`line=restored`）、`mate-cook`の全判定欄、および復元済みの余詰手順が全局面・全問で基準ビルドと完全に一致した。
訪問数上限に達して未復元の上界手順（`line=upper_bound`）で終わった項目（条件C2の8局面と条件Mの2問）のうち、基準ビルドで末尾の受け方応手が同じ高さの王手放置になっていたものが条件C2で5局面（`sp_0021_d11`、`sp_0097_d11`、`sp_0104_d5`、`sp_0105_d11`、`sp_0109_d11`）、条件Mで2問（`sm48`、`kh62`）あった。
最終ビルドではこれらすべてについて、手数および末尾2手を除く手順（接頭辞）を保ったまま末尾が王手回避手に置き換わり、末尾の王手回避違反が0件になった（完了条件の項目7を達成）。

最後に、1問5分の時間制限つき条件Tでは、基準ビルドが240秒以内に到達した各工程（初回詰み`exists` 121問、最短手数確定`shortest` 120問、本手順復元`main_line` 120問、余詰検査`cooks` 119問）のすべてを最終ビルドでも1件も欠かさず達成した。
240秒以内に余詰検査まで到達しなかった残りの2問は、基準ビルドでも300秒の制限時間で打ち切られた`sm48`と`kh62`の2問であり、全121問の最短確定120問、余詰あり65問、および余詰なし54問も基準と完全に一致した（完了条件の項目8を達成）。

## 結論

最終ビルド（コミット`f0558ed9`）は設計書が定める測定の完了条件（項目2から項目8まで）をすべて満たし、既定の目標`any`でも「摩天楼」を約21.6秒で3,271手の詰み裁定手順まで解くとともに、全11条件で従来の確定結論・最短手数・余詰判定と訪問数固定条件での探索訪問数を維持したまま末尾の王手回避違反を0件にしたため、本マイルストーンの全変更を採用とする。
