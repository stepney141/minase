# 数千手の詰め中将棋に向けた詰み探索の改良の最終測定

## 目的

本測定は、[数千手の詰め中将棋を既定の置換表で解く詰み探索の改良の設計書](../../plans/archived/mate-search-long-mates.md)のフェーズ1からフェーズ5（rustdoc整備までを含む最終コードコミット`101e63d0b9`）のビルドを、起案時点の基準ビルド（コミット`b7c340d3`）およびフェーズ0の試作結果と比較し、設計書が定める測定に関する完了条件（項目2から項目9まで）をすべて満たすかどうかを判定する。

## コマンドライン

測定は2026年12月14日に実施した。
再現用の測定・照合スクリプトは[`measure_final.py`](mate-search-long-mates-final/measure_final.py)であり、局面文字列（SFEN）を除いた各条件のCSVおよび完了条件の自動照合結果（[`final-summary.json`](mate-search-long-mates-final/final-summary.json)）とあわせて本記録と同名のディレクトリ[`mate-search-long-mates-final/`](mate-search-long-mates-final/)に置いてある。
「摩天楼」と300手超の長編7作品からなる入力ファイルは、[フェーズ0の監査報告](../../audits/mate-search-long-mates-2026-12-14.md)の`run_phase0.py prepare-long`で原典のHTMLから生成し、古典詰め中将棋作品集3冊の`positions.csv`（150問）と`problems.csv`（重複を除いた144問）は[既存の詰中将棋ソルバfmcsとの比較測定](../adhoc/go-mate-vs-fmcs-aligned-conditions.md)の手順で用意した。

```bash
SCRIPT=docs/measurements/mate-search-long-mates/mate-search-long-mates-final/measure_final.py
OUT_DIR=docs/measurements/mate-search-long-mates/mate-search-long-mates-final
TMP_JSON=/tmp/mate-long-mates-final/json
mkdir -p "$OUT_DIR" "$TMP_JSON"

BASE_BIN=/tmp/mate-long-mates-final/minase-base
FINAL_BIN=target/release/minase
EVAL_FILE=/mnt/synology_nas/minase/nnue/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin
LONG_DATA=/tmp/mate-search-long-mates-data
ALIGN_DATA=data/go-mate-vs-fmcs-aligned-conditions
CORPUS=docs/measurements/mate-search/mate-search-corpus-v1/corpus.json

# 1. 時間制限つきの4条件（S, B, D, T）：他の負荷がない状態で測定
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

# 2. 訪問数上限の7条件（V, N, A, C, C2, L, M）
python3 "$SCRIPT" run --cond cond-v --engine "$FINAL_BIN" --eval-file "$EVAL_FILE" \
  --matenro-json "$LONG_DATA/matenro.json" --cores 0 \
  --out-csv "$OUT_DIR/cond-v.csv" --out-json "$TMP_JSON/cand-cond-v.json"

python3 "$SCRIPT" run --cond cond-n --engine "$FINAL_BIN" --eval-file "$EVAL_FILE" \
  --long-problems "$LONG_DATA/long_problems.csv" --cores 0,1,2,3,4,5,6 \
  --out-csv "$OUT_DIR/cond-n-256mib.csv" --out-json "$TMP_JSON/cand-cond-n.json"

python3 "$SCRIPT" run --cond cond-a --engine "$BASE_BIN" --eval-file "$EVAL_FILE" \
  --positions "$ALIGN_DATA/positions.csv" --cores 0,1,2,3,4,5,6,7 \
  --out-csv "$OUT_DIR/cond-a-baseline-256mib.csv" --out-json "$TMP_JSON/base-cond-a.json"
python3 "$SCRIPT" run --cond cond-a --engine "$FINAL_BIN" --eval-file "$EVAL_FILE" \
  --positions "$ALIGN_DATA/positions.csv" --cores 0,1,2,3,4,5,6,7 \
  --out-csv "$OUT_DIR/cond-a-256mib.csv" --out-json "$TMP_JSON/cand-cond-a.json"

python3 "$SCRIPT" run --cond cond-c --engine "$BASE_BIN" --eval-file "$EVAL_FILE" \
  --corpus "$CORPUS" --cores 0 \
  --out-csv "$OUT_DIR/cond-c-baseline.csv" --out-json "$TMP_JSON/base-cond-c.json"
python3 "$SCRIPT" run --cond cond-c --engine "$FINAL_BIN" --eval-file "$EVAL_FILE" \
  --corpus "$CORPUS" --cores 0 \
  --out-csv "$OUT_DIR/cond-c.csv" --out-json "$TMP_JSON/cand-cond-c.json"

python3 "$SCRIPT" run --cond cond-c2 --engine "$BASE_BIN" --eval-file "$EVAL_FILE" \
  --corpus "$CORPUS" --cores 0,1,2,3,4,5,6,7 \
  --out-csv "$OUT_DIR/cond-c2-baseline-256mib.csv" --out-json "$TMP_JSON/base-cond-c2.json"
python3 "$SCRIPT" run --cond cond-c2 --engine "$FINAL_BIN" --eval-file "$EVAL_FILE" \
  --corpus "$CORPUS" --cores 0,1,2,3,4,5,6,7 \
  --out-csv "$OUT_DIR/cond-c2-256mib.csv" --out-json "$TMP_JSON/cand-cond-c2.json"

python3 "$SCRIPT" run --cond cond-l --engine "$BASE_BIN" --eval-file "$EVAL_FILE" \
  --problems "$ALIGN_DATA/problems.csv" --cores 0,1,2,3,4 \
  --out-csv "$OUT_DIR/cond-l-baseline-1024mib.csv" --out-json "$TMP_JSON/base-cond-l.json"
python3 "$SCRIPT" run --cond cond-l --engine "$FINAL_BIN" --eval-file "$EVAL_FILE" \
  --problems "$ALIGN_DATA/problems.csv" --cores 0,1,2,3,4 \
  --out-csv "$OUT_DIR/cond-l-1024mib.csv" --out-json "$TMP_JSON/cand-cond-l.json"

python3 "$SCRIPT" run --cond cond-m --engine "$BASE_BIN" --eval-file "$EVAL_FILE" \
  --problems "$ALIGN_DATA/problems.csv" --cores 0,1,2,3,4,5,6,7 \
  --out-csv "$OUT_DIR/cond-m-baseline-1024mib.csv" --out-json "$TMP_JSON/base-cond-m.json"
python3 "$SCRIPT" run --cond cond-m --engine "$FINAL_BIN" --eval-file "$EVAL_FILE" \
  --problems "$ALIGN_DATA/problems.csv" --cores 0,1,2,3,4,5,6,7 \
  --out-csv "$OUT_DIR/cond-m-1024mib.csv" --out-json "$TMP_JSON/cand-cond-m.json"

# 3. 完了条件（項目2〜9）の一括照合
python3 "$SCRIPT" verify --mode final \
  --cand-s "$TMP_JSON/cand-cond-s.json" \
  --cand-v "$TMP_JSON/cand-cond-v.json" \
  --cand-n "$TMP_JSON/cand-cond-n.json" \
  --base-a "$TMP_JSON/base-cond-a.json" --cand-a "$TMP_JSON/cand-cond-a.json" \
  --base-b "$TMP_JSON/base-cond-b.json" --cand-b "$TMP_JSON/cand-cond-b.json" \
  --base-c "$TMP_JSON/base-cond-c.json" --cand-c "$TMP_JSON/cand-cond-c.json" \
  --base-d "$TMP_JSON/base-cond-d.json" --cand-d "$TMP_JSON/cand-cond-d.json" \
  --base-c2 "$TMP_JSON/base-cond-c2.json" --cand-c2 "$TMP_JSON/cand-cond-c2.json" \
  --base-l "$TMP_JSON/base-cond-l.json" --cand-l "$TMP_JSON/cand-cond-l.json" \
  --base-m "$TMP_JSON/base-cond-m.json" --cand-m "$TMP_JSON/cand-cond-m.json" \
  --base-t "$TMP_JSON/base-cond-t.json" --cand-t "$TMP_JSON/cand-cond-t.json" \
  --out-json "$OUT_DIR/final-summary.json"
```

## 対象

比較した2つのビルドと、11の測定条件の入力および設定は次のとおりである。
コマンドラインで指定した`EvalFile`オプションは、USI（Universal Shogi Interface）の初期化コマンド`isready`が評価ネットのファイルを要求する仕様を満たすための指定であり、詰み探索自体は評価ネットも乱数も使わない。

- 基準ビルド：起案時点の`master`であるコミット`b7c340d3`（`rustc 1.100.0`の`release`ビルド、バイナリSHA-256 `ab9a4bf87e09cb463c30912d4a70a475dae8ce80dc83a02cd8efa848bae79fb0`）である。詰み探索の最大手数は256手、探索核の反復判定は3本のスライスの線形走査、専用置換表は16バイト直接マップ方式（48ビット照合キー、16ビット世代番号、打ち切り残り手数9ビット）であり、検証器は反復規則`R1`（同一局面4回目の出現で継続攻撃側の負けまたは引き分け）の上限なし詰み検証でも経路上の先祖局面へ戻る既知候補を展開する。
- 最終ビルド：ブランチ`mate-search-long-mates`のコミット`101e63d0b9`（`rustc 1.100.0`の`release`ビルド、バイナリSHA-256 `cb382faf41d45591ee2577f834b68d0a4e9e42efd6edbd4530b94f50d878dffa`）である。フェーズ1（コミット`7f1cba82bf`）で探索核の反復判定をキーをそのまま使う経路表へ置き換え、フェーズ2（コミット`016621c991`）で詰み探索の最大手数を8,192手（打ち切り残り手数を14ビット）へ広げた。続いてフェーズ3（コミット`f0b6084c7c`）で根より前に履歴がない`R1`の上限なし詰み検証における先祖局面への既知候補の見送りを実装し、フェーズ4（コミット`c9e4fc5525`）で専用置換表を4連想方式（50ビット照合キー、14ビット世代番号）へ改め、フェーズ5（コミット`101e63d0b9`）で公開APIの英語rustdocを更新した。
- 「摩天楼」（条件S・条件V）と長編集合の7作品（条件N）：3,257手詰の「摩天楼」および同じ作者の300手超の7作品（第10図483手、第12図1,009手、第20図455手、第30図365手、第60図1,343手、第70図307手、第90図315手）であり、規則セットは日本中将棋連盟ルール`JCSA`（[chu-shogi.md](../../rules/chu-shogi.md)第33条の規則コードで`L0,P0,R1,E0`）を使う。条件Sは試行ごとに新規プロセスを起動し、`USI_Hash`（既定256 MiB）と`MateGoal`（既定`any`）の`setoption`を送らず既定値のまま`go mate 60000`（60秒制限）を送る連続3試行である。条件Vは置換表256 MiB・64 MiB・16 MiBの3容量で訪問数上限1,000万、条件Nは置換表256 MiBで訪問数上限2,000万とする。
- 作品集の150問（条件A）、重複を除いた144問（条件B・条件D）、詰み作品121問（条件M・条件T）、および長手数5問（条件L）：144問のうち作品集の注記が詰むとする122問から初回の詰み発見だけで5分の大半を費やす`kh01`を除いたものが121問であり、そのうち従来の実装が5分以内に本手順を復元できなかった5問（`kh31`、`sm48`、`sns09`、`sns21`、`sm44`）が長手数5問である。いずれも規則セット`JCSA`を使う。条件A（256 MiB、訪問数上限200万）、条件B（1,024 MiB、1問5分）、および条件D（16 MiB、1問5分）は探索目標`MateGoal=any`（最初の詰みまたは不詰の検証）とする。一方、条件L（長手数5問、1,024 MiB、訪問数上限3億）、条件M（121問、1,024 MiB、訪問数上限6,000万）、および条件T（121問、1,024 MiB、1問5分）は`MateGoal=shortest_and_cooks`（最短手数の確定・本手順の復元・余詰検査。延長手数`MateCookExtraPlies=0`、最終手別解`MateCookFinalMove=false`）とする。
- 固定局面集の338局面（条件C・条件C2）：[詰み探索の固定局面集](../mate-search/mate-search-corpus-v1.md)の338局面であり、各局面に定められた規則セットと着手履歴をそのまま使う。条件Cは目標`any`で置換表256 MiBと16 MiB、条件C2は目標`shortest`（最短手数の確定と本手順の復元）で置換表256 MiBとし、いずれも訪問数上限20万とする。

## 環境

- マシン：Linux 6.18.65-1-lts x86_64
- CPU：Intel Core Ultra 7 265KF（性能コア8個が論理CPUの0〜7、効率コア12個が8〜19）
- メモリ：30 GiB
- 並列数と負荷：条件S、条件V、および条件Cは性能コア0に固定した単一プロセスで、条件Lは性能コア0〜4の5並列で、条件Nは性能コア0〜6の7並列で、条件A・条件B・条件D・条件C2・条件M・条件Tは性能コア0〜7に1プロセスずつ固定した8並列で実行した。全11条件は、同一マシン上でビルド・テスト・自己対局などの他プロセスが動いていない無負荷状態で計測した。また、時間制限条件（条件B・条件D・条件T）を含む比較条件は、すべて基準ビルドと最終ビルドを連続して計測した。

## 結果

全11条件の延べ3,087回（基準ビルド1,537回、および条件S・条件V・条件Nの計13回を含む最終ビルド1,550回）の試行において、探索核と審判層の矛盾（`contradictions`）は0件であり、エンジン異常も0件だった。
返されたすべての詰み手順（目標`any`の検証済み手順、目標`shortest`および`shortest_and_cooks`の本手順と上界手順、ならびに余詰手順）を、探索とは別プロセスで起動したエンジンの`position`コマンドと`state`コマンドを使って先頭から再生した。その結果、再生の失敗は0件であり、すべて最終手の直前まで対局継続（`ongoing`）で、申告手数ちょうどで攻め方の勝ちになることを確認した（完了条件の項目2を達成）。
なお、以下の各表における「再探索回数」は検証中に探索核を呼び直した回数、「保存失敗」は置換表の組に空きがなく確定値を保存できなかった回数、「再利用回数」は検証済みの部分木を記録表から再利用して再生を省いた回数を指す。

### 条件S・条件V・条件N（「摩天楼」および長編集合の7作品）

最終ビルドに対する最初の連続3回の試行として計測した条件S（「摩天楼」、既定の置換表256 MiB・目標`any`、制限時間60秒、性能コア0固定）と、置換表容量を変えた条件V（「摩天楼」、訪問数上限1,000万、性能コア0固定）の結果を次の表に示す。

| 条件と試行・容量 | 置換表 | 検証後の結論 | 訪問数（`visits`） | 展開節点数（`nodes`） | 再探索の展開節点数（割合） | 検証器の訪問局面数 | 再探索回数 | 保存失敗 | 再利用回数 | エンジン総時間（秒） | 実経過時間（秒） |
|---|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 条件S（試行1） | 256 MiB | 詰み | 4,814,153 | 2,956,542 | 0（0.00%） | 1,856,933 | 0 | 0 | 662 | 21.351 | 21.396 |
| 条件S（試行2） | 256 MiB | 詰み | 4,814,153 | 2,956,542 | 0（0.00%） | 1,856,933 | 0 | 0 | 662 | 21.670 | 21.709 |
| 条件S（試行3） | 256 MiB | 詰み | 4,814,153 | 2,956,542 | 0（0.00%） | 1,856,933 | 0 | 0 | 662 | 21.425 | 21.466 |
| 条件V（256 MiB） | 256 MiB | 詰み | 4,814,153 | 2,956,542 | 0（0.00%） | 1,856,933 | 0 | 0 | 662 | 21.831 | 21.919 |
| 条件V（64 MiB） | 64 MiB | 詰み | 4,821,626 | 2,959,543 | 0（0.00%） | 1,861,405 | 0 | 0 | 128 | 21.651 | 21.704 |
| 条件V（16 MiB） | 16 MiB | 詰み | 4,926,494 | 3,088,855 | 38（0.00%） | 1,836,864 | 16 | 630 | 40 | 22.091 | 22.135 |

条件Sでは最初の連続3試行すべてが約21.4〜21.7秒（制限60秒の約36%）で検証済みの詰みを返し（完了条件の項目3を達成）、条件Vでも256 MiB、64 MiB、および16 MiBの3容量すべてが500万訪問未満（約21.7〜22.1秒）で検証済みの詰みを返した（完了条件の項目4を達成）。

続いて、「摩天楼」以外の300手超の7作品を置換表256 MiB・訪問数上限2,000万で解いた条件Nの結果を示す。表中の検証の状態は、`passed`（`none`）が検証完了、`incomplete`（`node_budget`）が訪問数上限による打ち切りを表す。

| 作品識別子 | 図番号 | 作意の手数 | フェーズ0試作2の結論（訪問数） | 最終ビルドの結論 | 検証の状態（理由） | 訪問数（`visits`） | 展開節点数（`nodes`） | 検証器の訪問局面数 | 保存失敗 | 再利用回数 | エンジン総時間（秒） |
|---|---|---:|---|---|---|---:|---:|---:|---:|---:|---:|
| `tumechu10` | 第10図 | 483 | 詰み（64,031） | 詰み | `passed`（`none`） | 64,031 | 35,358 | 28,673 | 0 | 1 | 0.168 |
| `tumechu12` | 第12図 | 1,009 | 不明（20,000,000） | 不明 | `incomplete`（`node_budget`） | 20,000,000 | 16,885,478 | 3,111,210 | 10 | 12,222 | 118.413 |
| `tumechu20` | 第20図 | 455 | 詰み（546,702） | 詰み | `passed`（`none`） | 546,702 | 293,330 | 253,336 | 0 | 1,585 | 1.877 |
| `tumechu30` | 第30図 | 365 | 詰み（101,330） | 詰み | `passed`（`none`） | 101,330 | 87,375 | 13,517 | 0 | 34 | 0.373 |
| `tumechu60` | 第60図 | 1,343 | 不明（20,000,000） | 不明 | `incomplete`（`node_budget`） | 20,000,000 | 10,712,410 | 9,287,583 | 0 | 5,554 | 65.113 |
| `tumechu70` | 第70図 | 307 | 詰み（42,583） | 詰み | `passed`（`none`） | 42,583 | 8,742 | 33,811 | 0 | 1 | 0.088 |
| `tumechu90` | 第90図 | 315 | 詰み（3,198,058） | 詰み | `passed`（`none`） | 3,198,058 | 1,686,239 | 1,511,819 | 0 | 717 | 13.244 |

フェーズ0の試作2が確定した5作品（`tumechu10`、`tumechu20`、`tumechu30`、`tumechu70`、および`tumechu90`）は、最終ビルドでもすべてフェーズ0の試作2と完全に同じ訪問数で詰みを確定した（完了条件の項目5を達成）。

### 条件A・条件B・条件C・条件D（目標`any`の回帰測定）

既存の作品集および固定局面集における目標`any`の比較結果を次の表にまとめる。

| 条件（置換表・打ち切り） | ビルド | 対象数 | 詰み / 不詰 / 不明 | 総訪問数（`visits`） | 展開節点数（`nodes`） | 再探索の展開節点数 | 検証器の訪問局面数 | 保存失敗 | 再探索回数 | 再利用回数 | エンジン総時間合計（秒） |
|---|---|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 条件A（256 MiB・200万訪問） | 基準（`b7c340d3`） | 150 | 126 / 21 / 3 | 19,134,216 | 17,010,885 | 371,080 | 2,122,725 | 3,034 | 3,051 | 34,979 | 97.35 |
| 条件A（256 MiB・200万訪問） | 最終（`101e63d0b9`） | 150 | 126 / 21 / 3 | 19,067,066 | 16,921,382 | 439,502 | 2,144,919 | 0 | 2,996 | 34,933 | 95.09 |
| 条件B（1,024 MiB・1問5分） | 基準（`b7c340d3`） | 144 | 123 / 21 / 0 | 63,600,618 | 58,835,951 | 450,610 | 4,763,926 | 41,636 | 3,351 | 35,801 | 357.21 |
| 条件B（1,024 MiB・1問5分） | 最終（`101e63d0b9`） | 144 | 123 / 21 / 0 | 63,088,553 | 58,339,209 | 439,502 | 4,748,603 | 3 | 2,996 | 35,656 | 367.08 |
| 条件C（256 MiB・20万訪問） | 基準（`b7c340d3`） | 338 | 228 / 100 / 10 | 1,790,673 | 1,086,763 | 143,213 | 703,850 | 37 | 46,177 | 4,175 | 5.20 |
| 条件C（256 MiB・20万訪問） | 最終（`101e63d0b9`） | 338 | 228 / 100 / 10 | 1,786,316 | 1,094,683 | 142,855 | 691,583 | 0 | 45,048 | 4,029 | 4.84 |
| 条件C（16 MiB・20万訪問） | 基準（`b7c340d3`） | 338 | 228 / 100 / 10 | 1,806,599 | 1,135,985 | 102,599 | 670,538 | 1,945 | 45,255 | 3,905 | 5.16 |
| 条件C（16 MiB・20万訪問） | 最終（`101e63d0b9`） | 338 | 228 / 100 / 10 | 1,786,555 | 1,094,683 | 142,855 | 691,822 | 0 | 45,048 | 3,987 | 4.70 |
| 条件D（16 MiB・1問5分） | 基準（`b7c340d3`） | 144 | 121 / 21 / 2 | 385,208,472 | 68,492,444 | 471,297 | 316,715,336 | 885,288 | 27,783 | 26,147 | 708.43 |
| 条件D（16 MiB・1問5分） | 最終（`101e63d0b9`） | 144 | 121 / 21 / 2 | 450,360,872 | 65,646,365 | 482,781 | 384,713,767 | 122,632 | 4,469 | 37,855 | 685.74 |

条件Aで基準ビルドが確定した147問と、条件C（256 MiB・16 MiBの2通り）で基準ビルドが確定した各328局面は、最終ビルドでもすべて同じ結論で確定し、この3通りすべてで保存失敗は0件になった（完了条件の項目6のうち条件A・条件Cの分を達成）。
制限時間5分（300秒）の条件Bでは、制限時間近くの測定揺れを除く設計書の規則により基準ビルドの`total_us`が240秒を超えた1問（`kh01`、基準261.77秒）を判定対象から除外した。ただし、判定対象の143問に加えて除外対象の`kh01`（最終273.84秒）を含む全144問すべてが基準と同じ結論（詰み123問、不詰21問）で確定し、保存失敗は41,636件から3件へ減少した。
同じ制限時間5分・小容量16 MiBの条件Dでは、基準ビルドが確定した142問すべてが240秒以内に収まっており（除外0件）、最終ビルドでも同じ142問すべてが同じ結論（詰み121問、不詰21問）で確定した。保存失敗は885,288件から122,632件へ、再探索回数は27,783回から4,469回へ減少しており（制限時間に達した未確定2問で検証の進行速度が上がったため総訪問数は増えた一方、エンジン総時間合計は708.43秒から685.74秒へ短縮）、条件B・条件Dのいずれも詰みと不詰の入れ替わりは0件だった（完了条件の項目7を達成）。

### 条件C2・条件L・条件M・条件T（最短手数の確定、本手順の復元、および余詰の検査）

手数上限つきの探索と検証を使う目標（`shortest`・`shortest_and_cooks`）の4条件（条件C2、条件L、条件M、および条件T）の比較結果を次の表に示す。

| 条件（対象数・置換表・打ち切り） | ビルド | 詰み / 不詰 / 不明 | 最短手数の確定（`exact`） | 本手順の復元（`restored`） | 余詰（`found` / `none` / `unknown`） | 総訪問数（`visits`） | 展開節点数（`nodes`） | 再探索の展開節点数 | 保存失敗 | エンジン総時間合計（秒） |
|---|---|---|---:|---:|---|---:|---:|---:|---:|---:|
| 条件C2（338局面・256 MiB・20万訪問） | 基準（`b7c340d3`） | 228 / 100 / 10 | 220 | 220 | 対象外 | 3,536,759 | 2,174,517 | 296,535 | 313 | 10.91 |
| 条件C2（338局面・256 MiB・20万訪問） | 最終（`101e63d0b9`） | 228 / 100 / 10 | 220 | 220 | 対象外 | 3,514,082 | 2,176,812 | 289,816 | 0 | 10.76 |
| 条件L（長手数5問・1,024 MiB・3億訪問） | 基準（`b7c340d3`） | 5 / 0 / 0 | 5 | 5 | 4 / 1 / 0 | 298,273,875 | 79,117,041 | 50,577,142 | 121,208 | 1,058.78 |
| 条件L（長手数5問・1,024 MiB・3億訪問） | 最終（`101e63d0b9`） | 5 / 0 / 0 | 5 | 5 | 4 / 1 / 0 | 304,192,752 | 79,571,302 | 50,106,423 | 0 | 1,143.18 |
| 条件M（121問・1,024 MiB・6,000万訪問） | 基準（`b7c340d3`） | 121 / 0 / 0 | 119 | 119 | 65 / 54 / 2 | 387,573,892 | 143,379,882 | 57,693,685 | 271,084 | 1,791.97 |
| 条件M（121問・1,024 MiB・6,000万訪問） | 最終（`101e63d0b9`） | 121 / 0 / 0 | 119 | 119 | 65 / 54 / 2 | 380,436,863 | 142,021,650 | 57,052,402 | 0 | 1,923.68 |
| 条件T（121問・1,024 MiB・1問5分） | 基準（`b7c340d3`） | 121 / 0 / 0 | 120 | 120 | 65 / 54 / 2 | 420,537,237 | 149,255,552 | 61,805,217 | 271,147 | 1,907.63 |
| 条件T（121問・1,024 MiB・1問5分） | 最終（`101e63d0b9`） | 121 / 0 / 0 | 120 | 120 | 65 / 54 / 2 | 394,953,599 | 147,133,107 | 60,109,305 | 0 | 1,899.60 |

4条件すべてで確定値の保存失敗は0件になった。
条件C2で基準が確定した328局面（詰み228、不詰100）は最終ビルドでもすべて同じ結論で確定し（完了条件の項目6の残りを達成）、最短手数を確定して本手順を復元した220局面は確定手数も復元した本手順も220局面すべて基準と一致した。
条件Lの長手数5問（`kh31`が29手、`sm48`が31手、`sns09`が31手、`sns21`が47手、`sm44`が71手）も、5問すべてで最短手数、復元した本手順、および余詰の結論が基準と一致した。

条件Mの121問でも、基準ビルドが達成した結果（詰み確定121問、最短手数確定119問、本手順復元119問）は最終ビルドでもすべて維持され、確定した最短手数も全件一致した。
本手順を復元した119問のうち112問では本手順そのものも基準と一致し、その112問すべてで余詰の有無の結論が基準と一致した（完了条件の項目8を達成）。
残る7問は、置換表の4連想化によって保存失敗がなくなったことで同手数の別の最善応手・攻め手が選ばれ、基準と異なる同手数の本手順が復元された。設計書の定めに従い、この7問について最初に分岐した手数（括弧内は手順配列の0始まり添字）と余詰の有無を次の表に記録する。7問すべてで余詰の有無に変化はなかった。

| 問題識別子 | 確定最短手数 | 最初に異なる位置 | 基準の着手 | 最終ビルドの着手 | 基準の余詰有無 | 最終ビルドの余詰有無 |
|---|---:|---:|---|---|---|---|
| `sns06` | 33 | 11手目（添字10） | `5d6e5e` | `5d5e` | `found` | `found` |
| `sns19` | 39 | 28手目（添字27） | `6f7g` | `6f6g` | `found` | `found` |
| `sm22` | 33 | 23手目（添字22） | `8d8c` | `8d8b` | `found` | `found` |
| `sm31` | 29 | 14手目（添字13） | `3h4h` | `3h4i` | `none` | `none` |
| `kh18` | 53 | 9手目（添字8） | `3k3j` | `3k2j` | `found` | `found` |
| `kh40` | 35 | 32手目（添字31） | `3i3h` | `3i2h` | `found` | `found` |
| `kh60` | 39 | 32手目（添字31） | `8h9h` | `8h9i` | `found` | `found` |

最後に、制限時間5分の条件Tでは、基準ビルドが本手順を復元した120問すべてで復元完了時の進捗通知（`info string mate-stage name=main_line`）までの経過時間が240秒以内に収まっており（除外0件）、最終ビルドでもその120問すべてで基準と同じ最短手数で本手順を復元した（完了条件の項目9を達成）。

## 結論

最終ビルド（コミット`101e63d0b9`）は設計書が定める測定に関する完了条件（項目2から項目9まで）をすべて満たし、既定の置換表256 MiBのまま3,257手詰の「摩天楼」を約21.5秒（16 MiBでも約22.1秒）で検証完了まで解き、既存の全回帰条件でも基準ビルドの結論をすべて維持したため、本マイルストーンの全変更を採用とする。
