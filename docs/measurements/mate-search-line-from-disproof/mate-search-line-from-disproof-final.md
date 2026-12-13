# 詰み探索の本手順の復元で不詰の再検証を省く変更の最終測定

## 目的

本書は、[詰み探索の本手順の復元で不詰の再検証を省く設計書](../../plans/archived/mate-search-line-from-disproof.md)のフェーズ1とフェーズ2の実装を終えた最終ビルド（コミット`4f680d72`）を、基準のビルド（タグ`v3.4.0`、コミット`d20cf221`）と同じ条件で比較し、設計書が定める測定に関する完了条件（項目2から項目9まで。項目1はテストとマージ前の検査、項目10は設計判断と手引きへの移し替えである）をすべて満たすかどうかを確かめた測定記録である。

中将棋エンジンminaseの詰み探索（将棋エンジンの通信規格USIの`go mate`）は、攻め方（探索を始める局面の手番側）の手を、王手と、相手の王駒（王将、玉将、および太子）をすべて取る手に限って詰みの有無を調べる。
最短の詰み手数の確定、攻め方が最短で詰め、受け方が最長で逃げる1本の手順（以下では「本手順」と呼ぶ）の復元、および本手順から分岐する別の詰み手順（余詰）の検査は、4つの工程で進む。
工程1は最初の詰みを検証して手数の上界を得て、工程2はそれより短い手数の上限では詰まないことを検証して最短の手数を確定し、工程3は本手順を1手ずつ復元し、工程4は本手順上の攻め方の手番で余詰を検査する。
各工程は、詰みまたは不詰の候補を探す探索核と、対局規則の裁定を担う審判`Game`で手順を再生して主張を確かめる検証器を組み合わせる。

従来の工程3は、本手順の受け方の手番ごとに「残り手数より1手短い上限では詰まない」ことを探索核と検証器で最初から確かめ直していたため、長手数の問題では直前の不詰の検証と同じ局面・同じ履歴・同じ上限の検証を繰り返して訪問数（探索核と検証器が局面を訪れた回数の合計）と時間の大半を費やしていた（[原因の調査報告](../../audits/mate-search-long-ply-2026-12-13.md)）。
最終ビルドは、[フェーズ0の試作の監査報告](../../audits/mate-search-line-from-disproof-2026-12-13.md)で採用した方式を実装したものである。
検証器は上限つきの不詰の検証で、探索した局面の結果を保持する置換表の確定値と検証済みの上界の手順を目印にして根から1本の着手の列（以下では「列」と呼ぶ）を追い、列の上の受け方の節点で検証を通過した応手を記録して返す。
工程3の復元では、直前の攻め方の手が列と一致しているあいだ受け方の応手をこの記録から受け取ることで、不詰の照会を省く。

本測定で確認する測定に関する完了条件（項目2から項目9まで。条件A・条件C・条件C2・条件L・条件M・条件Tの定義は「対象」節に示す）は次のとおりである。

- 項目2：すべての測定条件で検証の矛盾（`contradictions`）が0件であり、返した手順および余詰の手順を探索とは別プロセスの審判で再生したときの失敗が0件であること。
- 項目3：詰みの有無だけを調べる既定の探索目標（USIオプション`MateGoal=any`）を測る条件Aと条件Cで、全問の返した手順と、所要時間を除く統計12項目が基準と最終ビルドで一致すること。
- 項目4：最短手数の確定まで行う条件Mと条件C2で、最短の手数を確定した問題の集合が基準と最終ビルドで一致し、その各問題で確定した最短の手数と、最短の手数を受理した時点（`info string mate-stage name=shortest`の出力時点）の累積の訪問数が一致すること。
- 項目5：条件Mで、基準が本手順を復元した問題のすべてで最終ビルドも本手順を復元し、最終ビルドの本手順の復元数が118問以上であること。
- 項目6：条件Lの長手数5問すべてで本手順を復元し、各問の工程3の訪問数が設計書の上限を下回り、5問の合計が5,000万以下であること。
- 項目7：条件Tで、基準が5分以内に本手順を復元した問題のすべてで最終ビルドも本手順を復元し、長手数5問のうち4問以上で本手順を復元すること。
- 項目8：条件C2で、基準が本手順を復元した局面のすべてで最終ビルドも本手順を復元すること。
- 項目9：条件Mで、基準と最終ビルドの双方が本手順を復元し、その本手順が一致するすべての問題で、基準が余詰の有無を確定していれば最終ビルドも確定して結論が一致すること。あわせて、本手順が異なる問題があれば最初に異なる位置と余詰の結論の変化を記録し、新しく本手順を復元した問題の本手順と余詰の結論を記録すること。

## コマンドライン

測定は2026年12月13日に実行した。
条件Aと条件Cの実行には[最短の手数と余詰の検査の測定スクリプト](../mate-search-shortest-and-cooks/scripts/measure.py)を使い、それらの審判再生ならびに条件C2・条件L・条件M・条件Tの実行と完了条件の自動照合には[`measure_final.py`](mate-search-line-from-disproof-final/measure_final.py)を使った。
作品集の局面（`positions.csv`の150問と`problems.csv`の144問）はリポジトリに含めないため、[既存の詰中将棋ソルバfmcsとの比較測定](../adhoc/go-mate-vs-fmcs-aligned-conditions.md)の「コマンドライン」節の手順で事前に生成したものを読み取り、リポジトリ内の[`mate-search-line-from-disproof-final/`](mate-search-line-from-disproof-final/)には局面の文字列（SFEN）を含まない集計CSVと[`final-summary.json`](mate-search-line-from-disproof-final/final-summary.json)だけを保存した。

```console
WT=/home/stepney141/board-games/minase/data/worktrees/mate-search-line-from-disproof
BASE_BIN=/home/stepney141/board-games/minase/data/go-mate-vs-fmcs-aligned-conditions/bin/minase-v3.4.0
CAND_BIN=$WT/target/release/minase
EVAL=/mnt/synology_nas/minase/nnue/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin
POS_150=/home/stepney141/board-games/minase/data/go-mate-vs-fmcs-aligned-conditions/positions.csv
PROBLEMS_144=/home/stepney141/board-games/minase/data/go-mate-vs-fmcs-aligned-conditions/problems.csv
CORPUS=$WT/docs/measurements/mate-search/mate-search-corpus-v1/corpus.json
SHORTEST_M=$WT/docs/measurements/mate-search-shortest-and-cooks/scripts/measure.py
OUT_DIR=$WT/docs/measurements/mate-search-line-from-disproof/mate-search-line-from-disproof-final
FINAL_M=$OUT_DIR/measure_final.py
TMP_JSON=/tmp/mate-line-final-json

(cd "$WT" && cargo build --release -p minase --bin minase)
mkdir -p "$TMP_JSON"

# 条件A（150問、MateGoal既定およびMateGoal=any明示、256 MiB、訪問数200万）
python3 "$SHORTEST_M" cond-a --engine "$BASE_BIN" --eval-file "$EVAL" \
  --positions "$POS_150" --cores 0,1,2,3,4,5,6,7 --out-json "$TMP_JSON/base-cond-a.json"
python3 "$SHORTEST_M" cond-a --engine "$CAND_BIN" --eval-file "$EVAL" \
  --positions "$POS_150" --cores 0,1,2,3,4,5,6,7 \
  --baseline-json "$TMP_JSON/base-cond-a.json" --out-json "$TMP_JSON/cand-cond-a-default.json"
python3 "$SHORTEST_M" cond-a --engine "$CAND_BIN" --eval-file "$EVAL" \
  --positions "$POS_150" --set-goal-any --cores 0,1,2,3,4,5,6,7 \
  --baseline-json "$TMP_JSON/base-cond-a.json" --out-json "$TMP_JSON/cand-cond-a-any.json"

# 条件C（固定局面集338局面、256 MiBおよび16 MiB、訪問数20万）と審判再生
python3 "$SHORTEST_M" cond-c --engine "$BASE_BIN" --eval-file "$EVAL" \
  --corpus "$CORPUS" --core 0 --out-json "$TMP_JSON/base-cond-c.json"
python3 "$SHORTEST_M" cond-c --engine "$CAND_BIN" --eval-file "$EVAL" \
  --corpus "$CORPUS" --core 0 \
  --baseline-json "$TMP_JSON/base-cond-c.json" --out-json "$TMP_JSON/cand-cond-c-default.json"
python3 "$SHORTEST_M" cond-c --engine "$CAND_BIN" --eval-file "$EVAL" \
  --corpus "$CORPUS" --set-goal-any --core 0 \
  --baseline-json "$TMP_JSON/base-cond-c.json" --out-json "$TMP_JSON/cand-cond-c-any.json"
python3 "$FINAL_M" verify-cond-ac --referee-engine "$CAND_BIN" \
  --positions "$POS_150" --corpus "$CORPUS" \
  --cond-a-json "$TMP_JSON/cand-cond-a-default.json" \
  --cond-c-json "$TMP_JSON/cand-cond-c-default.json" --out-dir "$OUT_DIR"

# 条件C2（固定局面集338局面、MateGoal=shortest、256 MiB、訪問数20万）
python3 "$FINAL_M" cond-c2 --engine "$BASE_BIN" --referee-engine "$CAND_BIN" \
  --eval-file "$EVAL" --corpus "$CORPUS" --hash-mib 256 --nodes 200000 \
  --cores 0,1,2,3,4,5,6,7 \
  --out-csv "$OUT_DIR/cond-c2-baseline-256mib.csv" --out-json "$TMP_JSON/base-cond-c2.json"
python3 "$FINAL_M" cond-c2 --engine "$CAND_BIN" --referee-engine "$CAND_BIN" \
  --eval-file "$EVAL" --corpus "$CORPUS" --hash-mib 256 --nodes 200000 \
  --cores 0,1,2,3,4,5,6,7 \
  --out-csv "$OUT_DIR/cond-c2-256mib.csv" --out-json "$TMP_JSON/cand-cond-c2.json"

# 条件L（長手数5問、MateGoal=shortest_and_cooks、1,024 MiB、訪問数3億）
python3 "$FINAL_M" solve --engine "$BASE_BIN" --referee-engine "$CAND_BIN" \
  --eval-file "$EVAL" --problems "$PROBLEMS_144" --set long5 \
  --hash-mib 1024 --goal shortest_and_cooks --nodes 300000000 --cores 0,1,2,3,4 \
  --out-csv "$OUT_DIR/cond-l-baseline-1024mib.csv" --out-json "$TMP_JSON/base-cond-l.json"
python3 "$FINAL_M" solve --engine "$CAND_BIN" --referee-engine "$CAND_BIN" \
  --eval-file "$EVAL" --problems "$PROBLEMS_144" --set long5 \
  --hash-mib 1024 --goal shortest_and_cooks --nodes 300000000 --cores 0,1,2,3,4 \
  --out-csv "$OUT_DIR/cond-l-1024mib.csv" --out-json "$TMP_JSON/cand-cond-l.json"

# 条件M（121問、MateGoal=shortest_and_cooks、1,024 MiB、訪問数6,000万）
python3 "$FINAL_M" solve --engine "$BASE_BIN" --referee-engine "$CAND_BIN" \
  --eval-file "$EVAL" --problems "$PROBLEMS_144" --set m121 \
  --hash-mib 1024 --goal shortest_and_cooks --nodes 60000000 --cores 0,1,2,3,4,5,6,7 \
  --out-csv "$OUT_DIR/cond-m-baseline-1024mib.csv" --out-json "$TMP_JSON/base-cond-m.json"
python3 "$FINAL_M" solve --engine "$CAND_BIN" --referee-engine "$CAND_BIN" \
  --eval-file "$EVAL" --problems "$PROBLEMS_144" --set m121 \
  --hash-mib 1024 --goal shortest_and_cooks --nodes 60000000 --cores 0,1,2,3,4,5,6,7 \
  --out-csv "$OUT_DIR/cond-m-1024mib.csv" --out-json "$TMP_JSON/cand-cond-m.json"

# 条件T（121問、MateGoal=shortest_and_cooks、1,024 MiB、1問5分）
python3 "$FINAL_M" solve --engine "$BASE_BIN" --referee-engine "$CAND_BIN" \
  --eval-file "$EVAL" --problems "$PROBLEMS_144" --set m121 \
  --hash-mib 1024 --goal shortest_and_cooks --time-ms 300000 --cores 0,1,2,3,4,5,6,7 \
  --out-csv "$OUT_DIR/cond-t-baseline-1024mib.csv" --out-json "$TMP_JSON/base-cond-t.json"
python3 "$FINAL_M" solve --engine "$CAND_BIN" --referee-engine "$CAND_BIN" \
  --eval-file "$EVAL" --problems "$PROBLEMS_144" --set m121 \
  --hash-mib 1024 --goal shortest_and_cooks --time-ms 300000 --cores 0,1,2,3,4,5,6,7 \
  --out-csv "$OUT_DIR/cond-t-1024mib.csv" --out-json "$TMP_JSON/cand-cond-t.json"

# 完了条件の項目2〜9の一括検査
python3 "$FINAL_M" verify-criteria \
  --base-a "$TMP_JSON/base-cond-a.json" \
  --cand-a-default "$TMP_JSON/cand-cond-a-default.json" \
  --cand-a-any "$TMP_JSON/cand-cond-a-any.json" \
  --base-c "$TMP_JSON/base-cond-c.json" \
  --cand-c-default "$TMP_JSON/cand-cond-c-default.json" \
  --cand-c-any "$TMP_JSON/cand-cond-c-any.json" \
  --base-c2 "$TMP_JSON/base-cond-c2.json" --cand-c2 "$TMP_JSON/cand-cond-c2.json" \
  --base-l "$TMP_JSON/base-cond-l.json" --cand-l "$TMP_JSON/cand-cond-l.json" \
  --base-m "$TMP_JSON/base-cond-m.json" --cand-m "$TMP_JSON/cand-cond-m.json" \
  --base-t "$TMP_JSON/base-cond-t.json" --cand-t "$TMP_JSON/cand-cond-t.json" \
  --out-json "$OUT_DIR/final-summary.json"
```

## 対象

比較した2つのビルドと、6つの測定条件の入力は次のとおりである。
コマンドラインで指定した`EvalFile`オプションは、USIの初期化コマンド`isready`が評価ネットのファイルを要求する仕様を満たすための指定であり、詰み探索自体は評価ネットを使わず、探索に乱数も使わない。

- 基準のビルド：タグ`v3.4.0`（コミット`d20cf221`、`rustc 1.100.0`の`release`ビルド、バイナリSHA-256 `a372076843a05d27b8bf0cea97e78fc350a5989e58b6328406962cde2ee9bdf3`）。本手順の受け方の手番（残り手数が2手以上の箇所）ごとに、1手短い上限で不詰の照会を実行する。
- 最終ビルド：ブランチ`mate-search-line-from-disproof`のコミット`4f680d72`（`rustc 1.100.0`の`release`ビルド、バイナリSHA-256 `4956767e05874e9f5cd1b23ecd586bcea5269b4411150cd6fb189742ab7e09c9`）。フェーズ1（コミット`77920835`）で検証器（`crates/minase/src/search/mate/verifier.rs`）に上限つきの不詰の検証での列の記録を実装し、フェーズ2（コミット`4f680d72`）で本手順と余詰手順の復元（`crates/minase/src/search/mate/mod.rs`）を、残り手数が3手以上の受け方の手番で記録済みの列から応手を受け取る形へ改めた（残り2手の受け方の手番では、王手を避ける応手を先に試す従来の手順末尾の選び方を保つため従来どおり照会を行う）。探索核（`dfpn.rs`）と置換表（`tt.rs`）は変更していない。
- 作品集の150問（条件A）：既存の詰中将棋ソルバfmcsに付属する古典作品集3本（『中将棊指南抄』、『中将棊作物』、および『中将棊絹篩』）の全150問であり、規則セットは連盟ルール`JCSA`（[chu-shogi.md](../../rules/chu-shogi.md)第33条の規則コードで`L0,P0,R1,E0`）を使う。
- 作品集の121問（条件M・条件T）と長手数5問（条件L）：150問から重複を除いた144問のうち作品集の注記が詰むとしている122問から、工程1の詰みの発見と検証だけで5分の大半を使う`kh01`を除いた121問である。条件Lはそのうち基準のビルドが1問5分以内に本手順を復元できなかった長手数の5問（`kh31`、`sm48`、`sns09`、`sns21`、および`sm44`）である。余詰検査の延長手数を定める`MateCookExtraPlies`（既定`0`：最短手数を超える余詰を数えない）と最終手の別解の扱いを定める`MateCookFinalMove`（既定`false`：1手詰を除き最終手だけの別解を数えない）は既定値のままにした。
- 固定局面集の338局面（条件C・条件C2）：[詰み探索の固定局面集](../mate-search/mate-search-corpus-v1.md)（[`corpus.json`](../mate-search/mate-search-corpus-v1/corpus.json)）の338局面であり、局面ごとに定められた規則セットと着手履歴をそのまま使う。この局面集は本設計書の方式選択に使っていないため、方式選択に使った作品集以外の入力で後退がないことを確かめる検証になる。

## 環境

- マシン：Linux 6.18.65-1-lts x86_64
- CPU：Intel Core Ultra 7 265KF（性能コア8個が論理CPUの0〜7、効率コア12個が8〜19）
- メモリ：30 GiB
- 並列数と負荷：条件Cの単一コア実行は性能コア0に固定し、条件Lは性能コア0〜4の5並列、条件A・条件C2・条件M・条件Tは性能コア0〜7に1プロセスずつ固定した8並列で実行した。制限時間で打ち切る条件Tおよび基準と続けて比較した条件L・条件Mは、同じ機械で動いていたビルド、テスト、および自己対局のプロセスがすべて終了していることを確かめてから計測した。

## 結果

すべての測定条件（最終ビルドの条件Aの2通り計300実行、条件Cの4組計1,352実行、条件C2の338実行、条件Lの5実行、条件Mの121実行、および条件Tの121実行の合計2,237実行、ならびに基準のビルドの条件Aの150実行、条件Cの2組計676実行、条件C2の338実行、条件Lの5実行、条件Mの121実行、および条件Tの121実行の合計1,411実行）において、検証の矛盾（`contradictions`）は0件だった。
返されたすべての詰み手順（本手順、上界の手順、および余詰の手順）は、探索とは別プロセスのエンジンの`position`コマンドと`state`コマンドによる審判再生をすべて通過し、1手手前まで対局継続（`ongoing`）であり申告された手数でちょうど攻め方の勝ちになることを確認した（完了条件の項目2を達成）。

### 条件Aと条件C（既定の動作の基準との一致）

条件A（作品集150問、置換表256 MiB、訪問数上限200万）と条件C（固定局面集338局面、置換表256 MiBおよび16 MiB、訪問数上限20万）では、最終ビルドで`MateGoal`を指定しない既定の実行と`setoption name MateGoal value any`を明示した実行の両方を行い、基準のビルドと突き合わせた。

| 条件 | 置換表 | 対象数 | 検証後の詰み / 不詰 / 不明 | 総訪問数（`visits`） | 展開節点数（`nodes`） | 検証器訪問局面数 | 再利用回数 | 矛盾 | 基準との12項目・手順不一致 |
|---|---|---:|---|---:|---:|---:|---:|---:|---:|
| 条件A（既定・`any`共通） | 256 MiB | 150 | 126 / 21 / 3 | 19,134,216 | 17,010,885 | 2,122,725 | 34,979 | 0 | 0 |
| 条件C（既定・`any`共通） | 256 MiB | 338 | 228 / 100 / 10 | 1,790,673 | 1,086,763 | 703,850 | 4,175 | 0 | 0 |
| 条件C（既定・`any`共通） | 16 MiB | 338 | 228 / 100 / 10 | 1,806,599 | 1,135,985 | 670,538 | 3,905 | 0 | 0 |

すべての問題と局面で、返した`checkmate`の手順と、所要時間を除く統計12項目（`verified`、`core`、`verification`、`reason`、`visits`、`nodes`、`research_nodes`、`verifier_positions`、`store_failures`、`researches`、`contradictions`、および`reuses`）が基準のビルドと1問残らず一致した（完了条件の項目3を達成）。
固定局面集338局面のなかに規則と検証の境界事例として手作りの期待結果と終了理由を固定している必須回帰18局面も、256 MiBと16 MiBの双方で18局面すべて期待結果と一致し、容量間の詰みと不詰の反転も0件だった。

### 条件C2（固定局面集338局面での最短手数の確定と本手順の復元）

方式の選択に使っていない固定局面集338局面を、各局面の規則セットと着手履歴のまま`MateGoal=shortest`、置換表256 MiB、訪問数上限20万で解いた条件C2の結果は次のとおりである。

| 指標 | 基準（`v3.4.0`） | 最終ビルド（`4f680d72`） |
|---|---:|---:|
| 検証後の詰み / 不詰 / 不明 | 228 / 100 / 10 | 228 / 100 / 10 |
| 最短手数の確定（`status=exact`） | 220 | 220 |
| 本手順の復元（`line=restored`） | 220 | 220 |
| 上界の手順の保持（`line=upper_bound`） | 8 | 8 |
| 復元した220局面の工程3の訪問数合計 | 221,496 | 43,729 |
| 総訪問数（`visits`合計） | 3,714,526 | 3,536,759 |
| 探索核の展開節点数（`nodes`合計） | 2,223,077 | 2,174,517 |
| 検証器の訪問局面数（`verifier_positions`合計） | 1,491,384 | 1,362,177 |
| 矛盾（`contradictions`合計） | 0 | 0 |
| エンジン報告の総所要時間（`total_us`合計を秒へ換算） | 12.29 | 11.51 |

最短の手数を確定した220局面の集合、各局面の確定手数、および最短の手数を受理した時点（`info string mate-stage name=shortest`）の累積の訪問数は、220局面すべてで基準と1訪問の差もなく一致した（完了条件の項目4の条件C2側を達成）。
基準が本手順を復元した220局面は最終ビルドでもすべて本手順を復元し（完了条件の項目8を達成）、復元した220局面の本手順そのものもすべて基準と一致したうえで、工程3の訪問数合計は221,496から43,729へ80.3%減少した。

### 条件L（長手数5問、置換表1,024 MiB、訪問数上限3億）

制限時間5分の条件では基準のビルドが本手順を復元できなかった長手数の5問について、時間制限を設けず`MateGoal=shortest_and_cooks`、置換表1,024 MiB、訪問数上限3億で解いた条件Lの結果を示す（時間制限のない条件Lでは基準のビルドも3億訪問以内で本手順の復元と余詰検査まで完了する）。
表中の「完了条件6の上限」は、設計書の完了条件の項目6で問題ごとに定められた基準値（従来の工程3が最初の受け方の手番の照会だけで消費していた訪問数）である。

| 問題 | 確定最短手数 | 基準の工程3の訪問数 | 完了条件6の上限 | 最終ビルドの工程3の訪問数 | 最終ビルドの本手順復元時点の累積訪問数 | 最終ビルドの総訪問数 | 余詰の結論（基準・最終共通） |
|---|---:|---:|---:|---:|---:|---:|---|
| `kh31` | 29 | 75,264,671 | 27,171,711 | 27,474 | 41,114,248 | 60,325,905 | `found` |
| `sm48` | 31 | 71,024,378 | 24,119,857 | 48,592 | 66,212,036 | 158,384,600 | `none` |
| `sns09` | 31 | 33,424,546 | 19,539,679 | 186,908 | 29,288,386 | 29,289,261 | `found` |
| `sns21` | 47 | 51,312,090 | 15,078,313 | 5,913,118 | 22,231,302 | 22,517,995 | `found` |
| `sm44` | 71 | 79,039,625 | 18,232,790 | 9,221,083 | 27,755,956 | 27,756,114 | `found` |
| 合計 | 209 | 310,065,310 | 50,000,000 | 15,397,175 | 186,601,928 | 298,273,875 | `found` 4 / `none` 1 |

最終ビルドは5問すべてで本手順の復元と余詰の確定まで完了し、各問の工程3の訪問数は完了条件の項目6の上限をそれぞれ下回り、5問の工程3の訪問数合計は310,065,310から15,397,175（95.0%減、上限5,000万以下）へ減少した（完了条件の項目6を達成）。
また、5問の工程1の訪問数合計（1,024,303）と工程2の訪問数合計（170,180,450）は基準と完全に一致し、復元した本手順と余詰の結論も5問すべてで基準と一致した。
なお、各問の訪問数は[フェーズ0の監査報告](../../audits/mate-search-line-from-disproof-2026-12-13.md)で採用した試作（上界の手順併用）の測定値とも1訪問の差もなく一致しており、`kh31`、`sm48`、および`sns09`の3問では工程3の受け方の手番の不詰の照会が0回となった。

### 条件Mと条件T（作品集121問、置換表1,024 MiB、訪問数上限6,000万および1問5分）

作品集の121問を`MateGoal=shortest_and_cooks`、置換表1,024 MiBで解いた条件M（訪問数上限6,000万）と条件T（制限時間1問5分）の集計を並べて示す。

| 指標 | 条件M：基準（`v3.4.0`） | 条件M：最終ビルド（`4f680d72`） | 条件T：基準（`v3.4.0`） | 条件T：最終ビルド（`4f680d72`） |
|---|---:|---:|---:|---:|
| 詰みの確定（`verified=mate`） | 121 | 121 | 121 | 121 |
| 最短手数の確定（`status=exact`） | 119 | 119 | 120 | 120 |
| 本手順の復元（`line=restored`） | 115 | 119 | 115 | 120 |
| 余詰検査の決定合計（`found + none`） | 115 | 119 | 115 | 119 |
| 余詰の内訳（`found` / `none` / `unknown`） | 61 / 54 / 6 | 65 / 54 / 2 | 61 / 54 / 6 | 65 / 54 / 2 |
| 工程1の訪問数合計 | 15,778,480 | 15,778,480 | 15,778,480 | 15,778,480 |
| 工程2の訪問数合計 | 321,337,797 | 321,337,797 | 327,233,209 | 320,347,833 |
| 工程3の訪問数合計 | 207,002,800 | 19,917,540 | 238,583,228 | 19,966,132 |
| 工程4の訪問数合計 | 11,481,840 | 30,540,075 | 11,481,840 | 61,135,224 |
| 総訪問数（`visits`合計） | 555,600,917 | 387,573,892 | 593,076,757 | 417,227,669 |
| 探索核の展開節点数（`nodes`合計） | 185,805,698 | 143,379,882 | 200,816,714 | 149,046,426 |
| 再探索の展開節点数（`research_nodes`合計） | 94,060,007 | 57,693,685 | 106,934,905 | 61,596,091 |
| 検証器の訪問局面数（`verifier_positions`合計） | 369,793,980 | 244,192,771 | 392,258,798 | 268,180,002 |
| 矛盾（`contradictions`合計） | 0 | 0 | 0 | 0 |
| エンジン報告の総所要時間（`total_us`合計を秒へ換算） | 2,872.91 | 1,921.02 | 2,646.12 | 1,932.11 |
| 8並列の全体実時間（秒） | 608.01 | 548.33 | 534.85 | 458.74 |

条件Mでは、最短の手数を確定した119問（`sm48`と`kh62`を除く全問）の集合、確定手数、および`shortest`を受理した時点の累積の訪問数が119問すべてで基準と完全に一致した（完了条件の項目4の条件M側を達成）。
本手順の復元数は基準の115問すべてを含んだまま119問へ増え、完了条件の項目5の閾値（118問以上）を達成した。
121問全体の工程3の訪問数合計は207,002,800から19,917,540へ90.4%減少し、新たに4問が工程4の余詰検査へ進んだために工程4の訪問数が11,481,840から30,540,075へ増えた分を含めても、総訪問数は555,600,917から387,573,892へ30.2%減少した。

条件T（1問5分）では、基準が5分以内に本手順を復元した115問すべてで最終ビルドも復元を維持したうえ、これまで時間内に復元できなかった長手数の5問（`kh31`、`sm48`、`sns09`、`sns21`、および`sm44`）のすべてで5分以内の復元に成功し、復元数は115問から120問へ増加した（完了条件の項目7の「長手数の5問のうち4問以上」を全問で達成）。
長手数5問の条件Tにおける最終ビルドの所要時間（`total_us`）は、`sm44`（71手）が142.74秒、`kh31`（29手）が172.00秒、`sns09`（31手）が187.77秒、`sns21`（47手）が225.67秒であり、この4問は5分以内に工程4の余詰検査（すべて`found`）まで完了した。
残る`sm48`（31手）も累積訪問数66,212,036（工程3の訪問数48,592）で本手順の復元を完了し、その後の工程4の余詰検査の途中で5分の制限時間に達した（`line=restored`、`cook=unknown`、所要時間299.88秒）。
条件Tの121問のうち本手順の復元に至らなかった残る1問は、工程2の途中で5分の制限時間に達した`kh62`（上界47手）だけである（なお、条件Tの工程2の訪問数合計が基準とわずかに異なるのは、時間制限で工程2が打ち切られた`kh62`の5分時点の到達訪問数の差によるものであり、最短の手数を確定した120問の`shortest`受理時点の累積訪問数はすべて一致している）。

### 条件Mにおける本手順と余詰の照合、および新規復元4問の手順

完了条件の項目9に従い、条件Mにおける基準と最終ビルドの本手順および余詰の結論を照合した。
基準と最終ビルドの双方が本手順を復元した115問では、115問すべてで返した本手順が先頭から末尾まで一致し、本手順が異なる問題は0問だった。
その115問の余詰の結論もすべて基準と最終ビルドで一致した（`found`が61問、`none`が54問）。

条件Mで最終ビルドが新しく本手順を復元した4問（`kh31`、`sm44`、`sns09`、および`sns21`）もすべて6,000万訪問以内に余詰の有無を確定した。
このうち`kh31`は、条件Mでは累積訪問数57,876,867で余詰の存在と最短手数（開始局面を0として数えた位置`ply=8`、着手`8e3e`、29手詰み、`plies_status=exact`）を確定したものの、その余詰手順の続きを復元する途中で6,000万訪問の上限に達したため、余詰手順としては検証済みの上界手順（`cook_line_status=upper_bound`）を返した。
一方、訪問数上限が3億の条件Lおよび制限時間5分の条件Tでは、累積訪問数60,325,905で余詰手順の復元まで終えた（`cook_line_status=restored`）。
4問の確定手数、余詰の結論（分岐位置`ply`は0始まりの手目）、および復元した本手順（USI表記）は次のとおりである。

- `kh31`（確定最短29手、余詰`found`：`ply=8`の別手`8e3e`で29手詰み）の本手順：`2f4d 4e4d 3e8e 6c5c 1g4d+ 5c4d 2a2b 4d5c 2b3c 5c6b 3c4d 6b6a 8e2e 5a5b 4d4a 6a6b 2e5b 6b7c 5b7d 7c8b 7d8d 8b9b 4a9f 9b8a 8d5a 7b6a 5a6a 8a8b 9f9a`
- `sm44`（確定最短71手、余詰`found`：`ply=68`の別手`11f10f`で71手詰み）の本手順：`4k4l 5l4l 5i4j 4l5l 12g7l 6j7l 3k5k 7l5k 11k5k 5l6l 4j6j 6l7l 5k7k 7l8l 6j8j 8l9l 11l10l 9l10l 8j10j 10l9l 7k9k 9l8l 10j8j 8l7l 9k7k 7l6l 8j6j 6l5l 7k5k 5l4l 6j4j 4l3l 2f2l 3l2l 4j2j 2l3l 5k3k 3l4l 2j4j 4l5l 3k5k 5l6l 4j6j 6l7l 5k7k 7l8l 6j8j 8l9l 7k9k 9l10l 8j10j 10l11l 9k9l 11l10k 9l10l 10k11j 12i12j 11j10i 10j10h 10i11h 12j11j 11h10g 10h8h 9h10h 10l10h 10g9f 11j11f 10c10f 10h10f 9f8g 11f11g`
- `sns09`（確定最短31手、余詰`found`：`ply=26`の別手`9a10b`で31手詰み）の本手順：`4a5a 7c6d 2d3c4b 4c4b 5a4b 6d6e 4b4g 6e7f 7j5h 7f8e 4g10g 8e9d 5h7f 9d10c 10g9f8e 10c11b 7f9d 11b11a 7a9a 9b9a 12d9a 11a12b 9d7b+ 9c9b 7b9b 7e10b 9b10b 10d10b 9a10b 12b12c 8e10c`
- `sns21`（確定最短47手、余詰`found`：`ply=18`の別手`7g7e`で47手詰み）の本手順：`10e11e 12d11e 11g10f 11e12d 10f11e 12d11e 11f10f 11e12d 10f11e 12d11d 11e12d+ 11d10d 12d11e 10d9c 7e8d 10b8d 6d8d 9c8d 4b7e 7b7e 7g7e 8d7e 4f6d+ 7e6d 3b5c 6d5c 4g9g 8e8f 9g8f 5c4c 8f4b 4c3d 4b3c 3d4e 3c3e 4e5f 3e5g 5f4e 5g4f 4e3d 4f3e 3d2c 3e3c 2c1b 3c3b 1b1a 2d3c`

以上により、完了条件の項目9をすべて満たした。

## 結論

最終ビルド（コミット`4f680d72`）は、既定目標`any`の条件A・条件Cで基準（`v3.4.0`）と全問の手順および統計12項目が一致し、工程2までの確定集合・最短手数・累積訪問数も条件M（119問）と条件C2（220局面）の全件で1訪問の差もなく一致した。
そのうえで、工程3の訪問数合計は条件Lの長手数5問で310,065,310から15,397,175（95.0%減、上限5,000万以下）、条件Mの121問で207,002,800から19,917,540（90.4%減）、条件C2の220局面で221,496から43,729（80.3%減）へ減少し、本手順の復元数は条件Mで115問から119問（閾値118問以上）、1問5分の条件Tで115問から120問（長手数5問すべてを5分以内に復元、閾値4問以上）へ向上した。
全条件を通じて矛盾と審判再生の失敗は0件であり、[設計書](../../plans/archived/mate-search-line-from-disproof.md)の測定に関する完了条件（項目2から項目9まで）をすべて達成したため、本変更を採用する。
