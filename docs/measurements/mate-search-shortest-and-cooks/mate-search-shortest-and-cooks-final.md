# 詰み探索の最短の手数と余詰の検査（最終測定）

## 目的

[詰み探索の最短手数の確定と余詰の検査の設計書](../../plans/archived/mate-search-shortest-and-cooks.md)のフェーズ1からフェーズ5まで（公開APIと手引きの整備を含む）の全変更を終えた最終ビルド（コミット`609b355cee`）について、既定目標（最短手数や余詰を問わない従来の詰み探索目標である`MateGoal=any`）での着手直前の`master`（コミット`a5236fab4e`）との完全一致と探索速度、作品集150問のうち先行測定で詰みを確定した123問（調整用の標本37問および検証用の残り86問）における最短手数の確定・本手順の復元・余詰検査の達成数、置換表縮小時の結論の不変性、ならびに既存の詰中将棋ソルバfmcsとの全問照合結果を記録し、設計書の完了条件を満たすことを確認する。

確認する完了条件は次のとおりである。

- 条件A（作品集150問、訪問数上限200万、置換表256 MiB）と条件C（固定局面集338局面、訪問数上限20万、置換表256 MiBおよび16 MiB）で、局面ごとの結論、返した手順、および経過時間（エンジンが報告する探索所要時間`total_us`等）を除く統計12項目が着手直前の`master`と完全一致し、単一コア5往復交互測定における条件Aの`total_us`合計の平均増加が`master`の5回の最大と最小の差を超えないこと。
- 全条件で矛盾（`contradictions`）が0件であり、返した手順と見つかった余詰の手順をすべて探索部とは独立したルール判定器（審判層）で先頭から再生しても反則や不整合がなく攻め方の勝ちとして受理され、置換表を16 MiBに絞った条件S16・T16と1,024 MiBの条件S・Tの間で確定した最短手数の食い違いおよび同一本手順上の余詰判定の反転が0件であること。
- 事後の調整を行わずに評価する標本以外の86問の最初の有効な測定において、設計書が定めた達成目標である条件Sの最短手数確定数83問以上（閾値1）、条件Sの本手順復元数79問以上（閾値2）、および条件Tの余詰検査決定数79問以上（閾値3）をいずれも満たすこと。
- 条件Sおよび条件Tとfmcsの記録との間で、双方が結論を確定した全問題について最短手数と余詰有無を照合し、食い違いの原因を審判層での再生結果とfmcsの出力記録によってすべて特定できること。

## コマンドライン

測定は2026年12月12日に実行した。再現用のスクリプトは[`measure.py`](scripts/measure.py)と[`reconcile_fmcs.py`](scripts/reconcile_fmcs.py)であり、各条件の集計CSVとfmcs照合記録は[`mate-search-shortest-and-cooks-final/`](mate-search-shortest-and-cooks-final/)に置いた。なお、コマンド例中の`/tmp/mate-baselines/`配下には、着手直前の`master`（`a5236fab4e`）の`release`ビルドおよびその条件A・条件Cの計測結果を事前に配置している。

```console
WT=/home/stepney141/board-games/minase/data/worktrees/mate-search-shortest-and-cooks
EVAL=/mnt/synology_nas/minase/nnue/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin
M=$WT/docs/measurements/mate-search-shortest-and-cooks/scripts/measure.py
REC=$WT/docs/measurements/mate-search-shortest-and-cooks/scripts/reconcile_fmcs.py
OUT_CSV=$WT/docs/measurements/mate-search-shortest-and-cooks/mate-search-shortest-and-cooks-final
OUT_JSON=/tmp/mate-final
COND_B=docs/measurements/mate-search-dfpn-improvements/mate-search-dfpn-improvements-final/cond-b-1024mib.csv

cargo build --release -p minase --bin minase

# 条件A 単一コア5往復交互速度測定（コア0固定、ウォームアップ1往復＋本測定5往復）
python3 "$M" cond-a-speed \
  --baseline-engine /tmp/mate-baselines/baseline-minase \
  --candidate-engine "$WT/target/release/minase" \
  --eval-file "$EVAL" \
  --positions data/go-mate-vs-fmcs/positions.csv \
  --core 0 --rounds 5 \
  --out-json "$OUT_JSON/cond-a-speed.json"

# 条件A（既定および MateGoal=any 明示）と条件C（256 MiB・16 MiB、既定および MateGoal=any 明示）
python3 "$M" cond-a --engine "$WT/target/release/minase" --eval-file "$EVAL" \
  --positions data/go-mate-vs-fmcs/positions.csv \
  --baseline-json /tmp/mate-baselines/cond-a-baseline.json \
  --out-json "$OUT_JSON/cond-a-default.json"
python3 "$M" cond-a --engine "$WT/target/release/minase" --eval-file "$EVAL" \
  --positions data/go-mate-vs-fmcs/positions.csv --set-goal-any \
  --baseline-json /tmp/mate-baselines/cond-a-baseline.json \
  --out-json "$OUT_JSON/cond-a-goal-any.json"
python3 "$M" cond-c --engine "$WT/target/release/minase" --eval-file "$EVAL" \
  --corpus docs/measurements/mate-search/mate-search-corpus-v1/corpus.json \
  --baseline-json /tmp/mate-baselines/cond-c-baseline.json \
  --out-json "$OUT_JSON/cond-c-default.json"
python3 "$M" cond-c --engine "$WT/target/release/minase" --eval-file "$EVAL" \
  --corpus docs/measurements/mate-search/mate-search-corpus-v1/corpus.json --set-goal-any \
  --baseline-json /tmp/mate-baselines/cond-c-baseline.json \
  --out-json "$OUT_JSON/cond-c-goal-any.json"

# 条件S（123問、shortest、1,024 MiB、5分）および条件T（123問、shortest_and_cooks、1,024 MiB、5分）
python3 "$M" solve-123 --engine "$WT/target/release/minase" --eval-file "$EVAL" \
  --positions data/go-mate-vs-fmcs/positions.csv --cond-b-csv "$COND_B" \
  --subset all123 --rules JCSA --hash-mib 1024 --goal shortest \
  --time-ms 300000 --cores 0,1,2,3,4,5,6,7 \
  --out-csv "$OUT_CSV/cond-s-1024mib.csv" --out-json "$OUT_JSON/cond-s.json"
python3 "$M" solve-123 --engine "$WT/target/release/minase" --eval-file "$EVAL" \
  --positions data/go-mate-vs-fmcs/positions.csv --cond-b-csv "$COND_B" \
  --subset all123 --rules JCSA --hash-mib 1024 --goal shortest_and_cooks \
  --time-ms 300000 --cores 0,1,2,3,4,5,6,7 \
  --out-csv "$OUT_CSV/cond-t-1024mib.csv" --out-json "$OUT_JSON/cond-t.json"

# 条件S16・条件T16（123問、16 MiB、5分、1,024 MiBとの整合検査つき）
python3 "$M" solve-123 --engine "$WT/target/release/minase" --eval-file "$EVAL" \
  --positions data/go-mate-vs-fmcs/positions.csv --cond-b-csv "$COND_B" \
  --subset all123 --rules JCSA --hash-mib 16 --goal shortest \
  --time-ms 300000 --cores 0,1,2,3,4,5,6,7 \
  --compare-capacity-json "$OUT_JSON/cond-s.json" \
  --out-csv "$OUT_CSV/cond-s16-16mib.csv" --out-json "$OUT_JSON/cond-s16.json"
python3 "$M" solve-123 --engine "$WT/target/release/minase" --eval-file "$EVAL" \
  --positions data/go-mate-vs-fmcs/positions.csv --cond-b-csv "$COND_B" \
  --subset all123 --rules JCSA --hash-mib 16 --goal shortest_and_cooks \
  --time-ms 300000 --cores 0,1,2,3,4,5,6,7 \
  --compare-capacity-json "$OUT_JSON/cond-t.json" \
  --out-csv "$OUT_CSV/cond-t16-16mib.csv" --out-json "$OUT_JSON/cond-t16.json"

# 条件X（標本37問、MateCookExtraPlies=2、MateCookFinalMove=true、1,024 MiB、5分）
python3 "$M" solve-123 --engine "$WT/target/release/minase" --eval-file "$EVAL" \
  --positions data/go-mate-vs-fmcs/positions.csv --cond-b-csv "$COND_B" \
  --subset sample37 --rules JCSA --hash-mib 1024 --goal shortest_and_cooks \
  --cook-extra-plies 2 --cook-final-move true \
  --time-ms 300000 --cores 0,1,2,3,4,5,6,7 \
  --out-csv "$OUT_CSV/cond-x-sample37-1024mib.csv" --out-json "$OUT_JSON/cond-x.json"

# fmcsとの全123問照合
python3 "$REC" --engine "$WT/target/release/minase" \
  --positions data/go-mate-vs-fmcs/positions.csv \
  --fmcs-csv docs/measurements/adhoc/fmcs-tsume-collection/results.csv \
  --fmcs-runs-dir data/fmcs-tsume-collection/runs \
  --cond-s-json "$OUT_JSON/cond-s.json" --cond-t-json "$OUT_JSON/cond-t.json" \
  --out-json "$OUT_CSV/fmcs-reconciliation.json"
```

## 対象

- 着手直前の基準版（`master`）：コミット`a5236fab4e`（`release`ビルド）。
- 最終ビルド（ブランチ`mate-search-shortest-and-cooks`）：コミット`609b355cee`（`release`ビルド、バイナリSHA-256 `64f911881feb2fca45a3ec60d37d305af7a9197827d48814d4d595be839cad57`）。最短手数の確定と余詰検査は、工程1（詰みの有無の確定）、工程2（最短手数の確定）、工程3（本手順の復元）、工程4（本手順上の余詰検査）の4段階で動作する。各フェーズの主な変更は次のとおりである。
  - フェーズ1：`MateSolver`に最短手数と余詰検査に使う型およびコールバックを追加し、手数上限なし・上限つき照会の内部入口を整理して`MateGoal::Any`の挙動を固定した。
  - フェーズ2：手数上限つきの探索核と検証器、および局面だけの鍵と残り手数を混ぜた鍵を使い分ける16バイト専用置換表（31ビット目の打ち切り標識と9ビットの残り手数符号化を含む）を実装した。あわせて、反復規則R1における攻め方経路上再訪の通常展開、工程2（最短手数の確定）、ならびに`const BOUNDED: bool`による探索核のコンパイル時単相化を実装した。
  - フェーズ3：工程3（1手ずつの上限つき照会による本手順の復元、残り2手での逃れ優先、残り1手での直接勝ち選択）と工程結論の通知`MateStage`を追加し、USIオプション`MateGoal`ならびに`info string mate-stage`・`info string mate-shortest`を実装した。
  - フェーズ4：工程4（本手順上の攻め方手番を逆順にたどる余詰検査）と、USIオプション`MateCookExtraPlies`・`MateCookFinalMove`、ならびに`info string mate-cook`・`mate-stage name=cooks`を実装した。
  - フェーズ5：公開APIの英語rustdoc、[USI独自拡張の手引き](../../guides/usi-extensions.md)、および設計判断を記録する[ADR](../../adr/archive/determine-shortest-mate-and-cooks-with-bounded-dual-key-df-pn-and-verified-stepwise-restoration.md)を整備し、本測定とfmcs照合を実施した。
- 照合対象：`fmcs 0.03.003`による[作品集150問の解答測定](../adhoc/fmcs-tsume-collection.md)（`results.csv`および各問の`out.fmo`）。
- 対象問題集合：条件Aは作品集150問（`data/go-mate-vs-fmcs/positions.csv`）、条件Cは固定局面集338局面（[`corpus.json`](../mate-search/mate-search-corpus-v1/corpus.json)）、条件S・T・S16・T16は[詰み探索の改良の最終測定](../mate-search-dfpn-improvements/mate-search-dfpn-improvements-final.md)の条件Bで詰みを確定した123問（標本37問＋検証用の残り86問）、条件Xはそのうち標本37問である。

## 環境

- マシン：Linux 6.18.65-1-lts x86_64
- CPU：Intel Core Ultra 7 265KF（性能コア8個：論理CPU 0〜7、効率コア12個：論理CPU 8〜19）
- メモリ：30 GiB
- 並列数と負荷：条件Aの単一コア速度測定は性能コア0に固定（`taskset -c 0`）して1並列で基準版と最終ビルドを交互に実行し、その他の条件は性能コア0〜7に1プロセスずつ固定して8並列で実行した。測定中はビルド、テスト、および他の対局・探索ジョブをすべて停止し、無負荷状態で計測した。

## 結果

すべての条件（条件Aの2通り計300実行、単一コア速度測定の本測定5往復750実行、条件Cの4組計1,352実行、条件S・T・S16・T16の各123問計492実行、および条件Xの37実行の合計2,931実行）を通じて、プロセスの異常終了、プロトコル違反、矛盾（`contradictions`）、および審判層での手順再生の不一致はすべて0件だった（1問5分の制限時間および訪問数上限による正常な打ち切りを除く）。

### 条件Aと単一コア5往復交互測定（作品集150問、訪問数上限200万、置換表256 MiB）

条件Aでは、`MateGoal`未設定（既定値`any`）と`setoption name MateGoal value any`を明示した実行の双方で、150問すべての応答行（`checkmate`手順）および所要時間を除く統計12項目（`verified`、`core`、`verification`、`reason`、`visits`、`nodes`、`research_nodes`、`verifier_positions`、`store_failures`、`researches`、`contradictions`、`reuses`）が着手直前の`master`（`a5236fab4e`）と1問残らず完全一致した（詰み126問、不詰21問、不明3問、総訪問数19,134,216、展開節点数17,010,885、検証器訪問局面数2,122,725、再利用34,979、矛盾0件、8並列の実時間22.37秒）。

性能コア0に固定し、ウォームアップ1往復の後に順序を毎往復入れ替えて計測した単一コア5往復交互測定の`total_us`合計（秒）は次のとおりである。

| 往復 | 実行順 | 基準版 `a5236fab4e`（秒） | 最終ビルド `609b355cee`（秒） | 差 `最終 - 基準`（秒） |
|---:|---|---:|---:|---:|
| 1 | 基準 → 最終 | 90.0579 | 89.4124 | -0.6455 |
| 2 | 最終 → 基準 | 90.4647 | 89.3105 | -1.1543 |
| 3 | 基準 → 最終 | 90.1454 | 89.5193 | -0.6261 |
| 4 | 最終 → 基準 | 90.2606 | 89.5444 | -0.7162 |
| 5 | 基準 → 最終 | 90.2263 | 89.6902 | -0.5361 |
| 平均 | - | 90.2310 | 89.4953 | -0.7356 |

基準版5回の最大と最小の差（span）は0.4069秒（90.4647秒 − 90.0579秒）であり、最終ビルドの平均変化量は-0.7356秒（基準版より0.82%高速）と基準版の最大最小差（+0.4069秒）を十分に下回った。
なお、探索核（`Dfpn`と`Tree`）を`const BOUNDED: bool`でコンパイル時に単相化する前のビルド（コミット`ee1aca38a9`）では、実行時の上限つき分岐と引数退避が展開ループ内に残っていたため、基準版平均90.3493秒に対して91.0812秒（平均+0.7319秒の増加）を要していた。上限の有無を定数型パラメータで分離し、候補手の列に対する反復処理を基準版と同形に戻したことでこのオーバーヘッドを解消した。

### 条件C（固定局面集338局面、訪問数上限20万、置換表256 MiBおよび16 MiB）

条件Cでも、256 MiBと16 MiBの置換表ごとに`MateGoal`未設定と`MateGoal=any`明示の2通りを実行した全338局面（4組計1,352実行）すべてで、応答手順と所要時間を除く統計12項目が基準版`a5236fab4e`と完全一致した。表中の「必須回帰18局面」は、固定局面集338局面のうち規則と検証の境界事例として手作りの期待結果と終了理由を固定している18局面を指す。

| 指標 | 256 MiB（基準版・最終ビルド共通） | 16 MiB（基準版・最終ビルド共通） |
|---|---:|---:|
| 検証後の詰み / 不詰 / 不明 | 228 / 100 / 10 | 228 / 100 / 10 |
| 必須回帰18局面の一致数 | 18 / 18 | 18 / 18 |
| 256 MiBと16 MiB間の詰み・不詰反転 | 0 | 0 |
| 矛盾（`contradictions`合計） | 0 | 0 |
| 総訪問数（`visits`合計） | 1,790,673 | 1,806,599 |
| 探索核の展開節点数（`nodes`合計） | 1,086,763 | 1,135,985 |
| 検証器の訪問局面数（`verifier_positions`合計） | 703,850 | 670,538 |
| 再利用回数（`reuses`合計） | 4,175 | 3,905 |
| エンジン報告の総所要時間（`total_us`合計、秒） | 5.07 | 5.04 |

### 条件Sと条件S16（最短手数と本手順の復元：123問、制限時間5分、置換表1,024 MiBおよび16 MiB）

条件S（置換表1,024 MiB、全体実時間614.27秒）と条件S16（置換表16 MiB、全体実時間607.12秒）の結果を全123問、標本37問、および検証用の残り86問に分けて示す（`total_us`合計の小数第2位は各部分集合の合算値をそれぞれ四捨五入した値であり、最大所要時間の300秒からの端数は4,096訪問ごとの時計照会間隔による）。

| 指標 | 条件S（全123問） | 条件S（標本37問） | 条件S（残り86問） | 条件S16（全123問） | 条件S16（標本37問） | 条件S16（残り86問） |
|---|---:|---:|---:|---:|---:|---:|
| 詰み確定（`verified=mate`） | 123 | 37 | 86 | 121 | 35 | 86 |
| 最短手数の確定（`status=exact`） | 121 | 36 | 85 | 118 | 34 | 84 |
| 本手順の復元（`line=restored`） | 116 | 34 | 82 | 114 | 32 | 82 |
| 上界手順の保持（`line=upper_bound`） | 7 | 3 | 4 | 7 | 3 | 4 |
| 最短確定問題のうち1秒以内 / 10秒以内 / 60秒以内 | 54 / 100 / 113 | 19 / 30 / 31 | 35 / 70 / 82 | 57 / 101 / 113 | 19 / 30 / 31 | 38 / 71 / 82 |
| 最短確定問題の所要時間の中央値 / 最大値（秒） | 1.288 / 299.560 | 0.954 / 299.267 | 1.311 / 299.560 | 1.060 / 300.024 | 0.635 / 300.024 | 1.169 / 299.999 |
| 矛盾（`contradictions`合計） | 0 | 0 | 0 | 0 | 0 | 0 |
| 総訪問数（`visits`合計） | 622,909,937 | 213,280,971 | 409,628,966 | 1,002,941,064 | 517,059,581 | 485,881,483 |
| 探索核の展開節点数（`nodes`合計） | 241,771,427 | 98,910,390 | 142,861,037 | 315,536,303 | 133,183,072 | 182,353,231 |
| 再探索の展開節点数（`research_nodes`合計） | 105,162,736 | 18,551,499 | 86,611,237 | 158,917,466 | 38,721,058 | 120,196,408 |
| 検証器の訪問局面数（`verifier_positions`合計） | 381,137,267 | 114,370,333 | 266,766,934 | 687,403,537 | 383,876,228 | 303,527,309 |
| 保存失敗（`store_failures`合計） | 326,624 | 84,098 | 242,526 | 23,902,076 | 8,330,432 | 15,571,644 |
| 再利用回数（`reuses`合計） | 72,532 | 36,309 | 36,223 | 66,588 | 14,641 | 51,947 |
| エンジン報告の総所要時間（`total_us`合計、秒） | 2,887.47 | 1,250.47 | 1,637.01 | 2,988.93 | 1,408.38 | 1,580.54 |

検証用の残り86問における最初の有効な測定で、最短手数の確定数は85問（閾値1の83問を+2問上回る）、本手順の復元数は82問（閾値2の79問を+3問上回る）となり、双方の閾値を達成した。
条件Sの全123問のうち本手順の復元までに至らなかった7問は、工程2の途中で制限時間となって検証済みの詰み手順（上界手順）を返した2問（`kh01`：上界37手、`kh62`：上界47手）と、工程2で最短手数を確定した後に工程3の本手順復元の途中で制限時間となって上界手順を返した5問（`kh31`：確定最短29手、`sm44`：同71手、`sm48`：同31手、`sns09`：同31手、`sns21`：同47手）である。これら7問もすべて工程1の詰み結論を保持し、時間切れで手順を示せない応答（`checkmate timeout`）ではなく検証済みの上界手順を返した。
なお、置換表を16 MiBに絞った条件S16（および下の条件T16）では、標本37問のうち`kh01`と`kh18`の2問が5分の制限時間内に工程1の検証を完了しなかったため、全123問の詰み確定数が121問となった。一方、条件Sと条件S16の双方が最短手数を確定した118問すべてで確定手数が完全一致し（不一致0件）、置換表を64分の1の16 MiBに縮小しても結論の入れ替わりは生じなかった。

### 条件Tと条件T16（余詰の検査：123問、制限時間5分、置換表1,024 MiBおよび16 MiB）

条件T（置換表1,024 MiB、全体実時間617.79秒）と条件T16（置換表16 MiB、全体実時間609.26秒）の結果を示す。条件T16で工程1が未完了となった2問（`kh01`、`kh18`）は`verified=unknown`のため`mate-cook`行を出さず、余詰検査の合計（`found + none + unknown`）は詰み確定分の121問となる。

| 指標 | 条件T（全123問） | 条件T（標本37問） | 条件T（残り86問） | 条件T16（全123問） | 条件T16（標本37問） | 条件T16（残り86問） |
|---|---:|---:|---:|---:|---:|---:|
| 詰み確定（`verified=mate`） | 123 | 37 | 86 | 121 | 35 | 86 |
| 最短手数の確定（`status=exact`） | 121 | 36 | 85 | 118 | 34 | 84 |
| 本手順の復元（`line=restored`） | 116 | 34 | 82 | 114 | 32 | 82 |
| 余詰検査の決定合計（`found + none`） | 116 | 34 | 82 | 114 | 32 | 82 |
| 余詰あり（`status=found`） | 61 | 16 | 45 | 58 | 13 | 45 |
| 範囲内に余詰なし（`status=none`） | 55 | 18 | 37 | 56 | 19 | 37 |
| 余詰未確定（`status=unknown`） | 7 | 3 | 4 | 7 | 3 | 4 |
| 矛盾（`contradictions`合計） | 0 | 0 | 0 | 0 | 0 | 0 |
| 総訪問数（`visits`合計） | 622,585,823 | 214,734,845 | 407,850,978 | 1,021,081,834 | 522,768,864 | 498,312,970 |
| 探索核の展開節点数（`nodes`合計） | 243,807,180 | 99,741,909 | 144,065,271 | 323,349,111 | 135,131,011 | 188,218,100 |
| 検証器の訪問局面数（`verifier_positions`合計） | 378,777,397 | 114,992,688 | 263,784,709 | 697,731,499 | 387,637,572 | 310,093,927 |
| 保存失敗（`store_failures`合計） | 328,991 | 84,383 | 244,608 | 24,453,609 | 8,497,750 | 15,955,859 |
| エンジン報告の総所要時間（`total_us`合計、秒） | 2,988.46 | 1,287.61 | 1,700.85 | 3,039.02 | 1,419.70 | 1,619.32 |

検証用の残り86問における余詰検査の決定数は82問（`found` 45問、`none` 37問）であり、閾値3の79問を+3問上回った。本手順の復元まで完了した問題（条件Tで116問、条件T16で114問）は1問の取りこぼしもなくすべて5分の制限時間内に余詰検査まで完了した（`total_us`合計の条件Sから条件Tへの増加は全123問で+100.99秒、1問平均0.82秒）。
条件Tと条件T16の整合性についても、双方が最短手数を確定した118問すべてで最短手数が一致し、かつ同一の本手順を復元して双方が余詰結論を出した102問すべてで余詰の有無（`found` / `none`）が一致した（反転0件）。なお、条件Tと条件T16の双方で本手順が復元された114問のうち残る12問は、受け方に同じ残り手数で最長抵抗を達成する複数の合法応手があり、置換表容量による探索順の差で異なる同手数の本手順が選ばれた問題である。

### 条件X（標本37問、延長2手・最終手の別解あり、制限時間5分、置換表1,024 MiB）

標本37問に対して、最短手数より最大2手長い余詰まで検査を延長する`MateCookExtraPlies=2`と、最終手における別解も検査対象に含める`MateCookFinalMove=true`を指定した条件X（全体実時間308.79秒）では、工程3完了までの34問すべてで余詰検査が決定し、内訳は`found` 28問、`none` 6問、`unknown` 3問、矛盾0件だった（総訪問数217,426,147、`total_us`合計1,260.37秒）。
既定設定の条件T（標本37問で`found` 16問、`none` 18問）から新たに`found`へ変わった問題は12問（`kh09`、`kh17`、`kh45`、`sm05`、`sm09`、`sm29`、`sm45`、`sm49`、`sns13`、`sns17`、`sns25`、`sns29`）である。`found`となった28問の内訳は、最短手数`N`より2手長い`N + 2`手の余詰を検出したものが19問、`N`手以内で0始まりの最終手（`ply = N - 1`）における別解を検出したものが6問（`kh18`、`sm05`、`sm13`、`sns01`、`sns13`、`sns25`）、最終手より前の分岐で`N`手以内の余詰を検出したものが3問（`kh13`、`kh57`、`sm33`）の計28問であり、延長手数と最終手の別解の双方が設計どおりに機能して審判層での再生検証を通過した。

### fmcsとの全123問照合

条件S・条件Tの結果と、fmcsによる作品集測定記録（[`results.csv`](../adhoc/fmcs-tsume-collection/results.csv)および各問の`out.fmo`）を[`reconcile_fmcs.py`](scripts/reconcile_fmcs.py)で全123問にわたって照合した（詳細は[`fmcs-reconciliation.json`](mate-search-shortest-and-cooks-final/fmcs-reconciliation.json)）。

#### 最短の詰み手数の照合

123問のうち、minase（条件S）は121問、fmcsは120問で最短手数を確定し、双方が最短手数を確定した119問すべてで最短手数が完全に一致した（不一致0件）。

片方のみ、または双方が最短未確定だった残りの4問は次のとおりである。`kh37`ではfmcsが時間切れで最短未確定だった一方、minaseは115.91秒で最短25手・余詰ありを確定した。`sm45`では作品集の手数21手を上限としてfmcsが「21手以内に詰みなし」と確定した一方、minaseは上限255手のもと5.46秒で最短27手・27手以内の余詰なしを確定しており、21手以内に詰まない点でfmcsと整合する。`kh62`ではfmcsが最短47手を確定した一方、minaseは工程2の途中で時間切れとなり上界47手を返した。`kh01`は双方とも時間切れとなり、minaseは検証済み上界37手を保持した。

#### 余詰の有無の照合

双方が余詰の有無を確定した114問のうち、93問で結論が一致し、21問で結論が分かれた。なお、`kh26`はfmcsが19手最短と2つ目の解を確定した後に時間切れとなったため「余詰あり確定」として照合対象に含めており、minaseも78.09秒で最短19手・余詰ありを確定して一致している。余詰照合の対象外となった9問は、minaseが工程2または工程3で時間切れとなった7問（`kh01`、`kh31`、`kh62`、`sm44`、`sm48`、`sns09`、`sns21`）と、fmcsが最短未確定または21手上限不詰だった2問（`kh37`、`sm45`）である。

結論が分かれた21問は、すべて`out.fmo`の手順・注記の解析とminaseの審判層での局面再生によって次の4分類へ漏れなく帰着し、探索や検証の不具合による食い違いは0件だった。

| 分類 | 件数 | 該当問題 | 判断が分かれた箇所と理由 |
|---|---:|---|---|
| 同一移動の成・不成の区別（minase：`found`、fmcs：なし） | 6 | `kh25`、`kh30`、`kh53`、`sm04`、`sm35`、`sns12` | 本手順上の同じ攻め方局面で、同じ駒が同じ終点へ成る手と成らない手の双方が`N`手以内の詰みとなる。minaseは成りと不成を別の候補手として余詰に数える一方、fmcsは同手数で収束する不成選択を非限定（`不成限定なし`）として余詰から除外する。 |
| 経由升での捕獲を伴う2歩移動と1歩跳びの区別（minase：`found`、fmcs：なし） | 4 | `kh16`、`kh57`、`sns10`、`sns16` | 本手順上の同じ攻め方局面で、獅子等が中間の敵駒を捕獲して終点へ進む2歩の手（例：`sns10`の15手目では`9d`から`10c`の飛を捕獲して`9b`へ進む`9d10c9b`）と、捕獲せず直接終点へ飛ぶ1歩の手（`9d`から`9b`へ跳ぶ`9d9b`で`10c`の飛が残る）の双方が`N`手以内の詰みとなる。着手後の盤面自体が異なる2つの合法手でありminaseは余詰として検出するが、fmcsは終点が同じ不要捕獲として別解に数えない。 |
| 同手数の別応手を選んだ本手順上の分岐（minase：`found`、fmcs：なし） | 7 | `kh20`、`kh29`、`kh36`、`kh38`、`kh39`、`kh55`、`sns01` | より前の受け方の手番に最長抵抗`N`手を達成する合法応手が複数あり、minaseが選んだ最長抵抗の応手の先には`N`手以内の攻め方別解が存在する（審判層での再生で確認済み）。fmcsは別の同手数応手を本手順に選び、minase側の応手を本手順外の変化手順（`変化`）に置いたため本手順の余詰として報告しなかった。 |
| 同手数の別応手を選んだ本手順外の分岐（minase：`none`、fmcs：あり） | 4 | `kh54`、`sm03`、`sm38`、`sns13` | 上と逆に、受け方の複数の同手数最長抵抗の応手のうち、fmcsが選んだ応手の先には攻め方の別解があり、minaseが復元した同手数本手順の上には攻め方の別解が存在しない。本手順上の分岐のみを検査する設計どおりの結果である。 |

## 結論

最終ビルド（コミット`609b355cee`）は、既定目標`any`での基準版`a5236fab4e`との全局面完全一致に加え、単一コア5往復交互測定でも平均-0.7356秒となり基準版の最大最小差0.4069秒以内を達成した。全条件の合計2,931実行すべてで矛盾は0件であり、1,024 MiBと16 MiB間の最短手数不一致および同一本手順上の余詰反転も0件だった。さらに、検証用86問では最短確定85問（閾値83）・本手順復元82問（閾値79）・余詰決定82問（閾値79）を達成し、fmcsとの最短手数119問全一致と余詰差異21問の全件原因特定も完了したことから、[設計書](../../plans/archived/mate-search-shortest-and-cooks.md)のすべての完了条件を満たした。
