# 詰み探索の改良（最終版）の条件A、条件B、条件C、および条件Dの測定

## 目的

[詰み探索の改良の設計書](../../plans/archived/mate-search-dfpn-improvements.md)のフェーズ1からフェーズ5までのすべての変更と公開ドキュメントの整備を終えた最終ビルドについて、設計書が定める4つの測定条件（条件A、条件B、条件C、および条件D）の結果を記録し、マイルストーン全体の完了条件を満たすことを確認する。

確認する完了条件は次のとおりである。

- 条件B（重複を除いた詰め中将棋の作品集144問、1問あたり制限時間5分、置換表1,024 MiB）で、作者が詰むとした122問のうち120問以上の詰みを確定し、作者が不詰とした22問のうち19問以上の不詰を確定すること。
- 条件A、条件B、条件C、および条件D（条件Bの置換表を16 MiBに減らしたもの）のすべてで矛盾（`contradictions`）が0件であること。
- 条件Bでminaseと既存の詰中将棋ソルバfmcs（上限255手）の一方が詰み、他方が不詰と結論した問題に、規則の差で説明できない食い違いがないこと。
- 条件C（固定局面集338局面、1局面あたり訪問数上限20万、置換表256 MiBおよび16 MiB）で、必須回帰18局面のすべてが期待結果と一致し、256 MiBと16 MiBの間で詰みと不詰の入れ替わりがないこと。
- 現行の`master`が条件Bで詰みを確定した89問（[比較測定](../adhoc/go-mate-vs-fmcs-tsume-collection.md)）のすべてで詰みを確定し、総訪問数（`visits`合計）が現行の6,242,924を超えないこと。

あわせて、条件D（置換表16 MiB、反復規則R1の検証結果を保持する記録表の上限1 MiB）の結果を条件B（置換表1,024 MiB、記録表の上限64 MiB）と比較し、衝突によって確定値を置換表に保存できなかった枝や記録表の上限到達が検証の所要時間と解決数に与える影響を診断する。

## コマンドライン

測定は2026年12月11日に実行した。
短時間で終わる訪問数上限つきの条件Aと条件Cを先に実行し、続けて制限時間5分の条件Bと条件Dを実行した。
再現用のスクリプトは[measure.py](scripts/measure.py)であり、各条件の結果CSVは[mate-search-dfpn-improvements-final/](mate-search-dfpn-improvements-final/)に置いた。

```console
WT=data/worktrees/mate-search-dfpn-improvements
EVAL=/mnt/synology_nas/minase/nnue/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin

(cd $WT && cargo build --release -p minase --bin minase)

# 条件A：作品集150問、訪問数上限200万、置換表256 MiB、規則セットJCSA
PYTHONDONTWRITEBYTECODE=1 python3 $WT/docs/measurements/mate-search-dfpn-improvements/scripts/measure.py collection \
  --engine $WT/target/release/minase \
  --eval-file $EVAL \
  --positions data/go-mate-vs-fmcs/positions.csv \
  --comparison-csv docs/measurements/adhoc/go-mate-vs-fmcs-tsume-collection/comparison.csv \
  --rules JCSA \
  --hash-mib 256 \
  --nodes 2000000 \
  --cores 0,1,2,3,4,5,6,7 \
  --two-royals-enabled \
  --prev-json data/mate-search-dfpn-improvements/phase5/cond-a.json \
  --out-csv $WT/docs/measurements/mate-search-dfpn-improvements/mate-search-dfpn-improvements-final/cond-a-256mib.csv \
  --out-json data/mate-search-dfpn-improvements/final/cond-a.json

# 条件C：固定局面集338局面、訪問数上限20万、置換表256 MiBおよび16 MiB
PYTHONDONTWRITEBYTECODE=1 python3 $WT/docs/measurements/mate-search-dfpn-improvements/scripts/measure.py corpus \
  --engine $WT/target/release/minase \
  --eval-file $EVAL \
  --corpus docs/measurements/mate-search/mate-search-corpus-v1/corpus.json \
  --nodes 200000 \
  --hash-mibs 256,16 \
  --core 0 \
  --two-royals-enabled \
  --prev-json data/mate-search-dfpn-improvements/phase5/cond-c.json \
  --out-json data/mate-search-dfpn-improvements/final/cond-c.json \
  --out-csv-prefix $WT/docs/measurements/mate-search-dfpn-improvements/mate-search-dfpn-improvements-final/cond-c

# 条件B：重複除去後の作品集144問、1問300,000ミリ秒（5分）、置換表1,024 MiB、規則セットJCSA
PYTHONDONTWRITEBYTECODE=1 python3 $WT/docs/measurements/mate-search-dfpn-improvements/scripts/measure.py collection \
  --engine $WT/target/release/minase \
  --eval-file $EVAL \
  --positions data/go-mate-vs-fmcs/positions.csv \
  --comparison-csv docs/measurements/adhoc/go-mate-vs-fmcs-tsume-collection/comparison.csv \
  --dedup-only \
  --rules JCSA \
  --hash-mib 1024 \
  --time-ms 300000 \
  --cores 0,1,2,3,4,5,6,7 \
  --two-royals-enabled \
  --prev-json data/mate-search-dfpn-improvements/phase5/cond-b.json \
  --out-csv $WT/docs/measurements/mate-search-dfpn-improvements/mate-search-dfpn-improvements-final/cond-b-1024mib.csv \
  --out-json data/mate-search-dfpn-improvements/final/cond-b.json

# 条件D：重複除去後の作品集144問、1問300,000ミリ秒（5分）、置換表16 MiB、規則セットJCSA
PYTHONDONTWRITEBYTECODE=1 python3 $WT/docs/measurements/mate-search-dfpn-improvements/scripts/measure.py collection \
  --engine $WT/target/release/minase \
  --eval-file $EVAL \
  --positions data/go-mate-vs-fmcs/positions.csv \
  --comparison-csv docs/measurements/adhoc/go-mate-vs-fmcs-tsume-collection/comparison.csv \
  --dedup-only \
  --rules JCSA \
  --hash-mib 16 \
  --time-ms 300000 \
  --cores 0,1,2,3,4,5,6,7 \
  --two-royals-enabled \
  --prev-json data/mate-search-dfpn-improvements/final/cond-b.json \
  --out-csv $WT/docs/measurements/mate-search-dfpn-improvements/mate-search-dfpn-improvements-final/cond-d-16mib.csv \
  --out-json data/mate-search-dfpn-improvements/final/cond-d.json
```

探索に乱数は使わないため、シードの指定はない。
コマンドの`--eval-file`（USIオプション`EvalFile`）はUSIの`isready`を通すために指定しており、詰み探索では使われない。
また、`--two-royals-enabled`は測定スクリプト`measure.py`側の検査用フラグ（フェーズ3以降で廃止した`reason=two_royals`が出力に現れないことを検証し、必須回帰局面`reg_07`の期待結果を不詰へ切り替える指定）であり、エンジンに渡すオプションではない。

## 対象

比較したビルドと外部ソルバは次の3つである。

- 現行（`master`）：コミット`3f7fb45b`相当（[比較測定](../adhoc/go-mate-vs-fmcs-tsume-collection.md)、[停滞原因の監査報告](../../audits/mate-search-stagnation-2026-12-11.md)、および[固定局面集の測定](../mate-search/mate-search-corpus-v1.md)の記録値）。
- 最終ビルド：作業ブランチ`mate-search-dfpn-improvements`のコミット`d97c65a541`（`rustc 1.100.0`、`cargo build --release -p minase --bin minase`、バイナリのSHA-256 `413b9e691c4ca5bd7c260291b24db955920c92a789799f07ce5d358f6e825f97`）。フェーズ5採用版（コミット`c3323865ca`、[フェーズ5の測定記録](mate-search-dfpn-improvements-phase5.md)）からコメントと公開ドキュメントだけを整えたものであり、実行コードは同一である。
- fmcs：[比較測定](../adhoc/go-mate-vs-fmcs-tsume-collection.md)で記録したfmcs.exe 0.03.003（上限を255手とした条件）の測定値。

最終ビルドに含まれる変更は、次の5段階すべてである。

- フェーズ1：子へ渡す閾値の余裕`pn2 + 1 + pn1 / 10`の導入、および16バイト置換表エントリの確定値未使用欄への手数の記録。
- フェーズ2：検証器での手数の短い順の試行、節点単位の1回の再探索、および未完了理由`no_witness`の追加。
- フェーズ3：受け方の王駒が2枚ある局面の探索と検証への対応、および`two_royals`の廃止。
- フェーズ4：反復規則R1の反復境界内における検証結果の記録表（`ReuseTable`）を用いた再利用と、`reuses`の統計出力。
- フェーズ5：開始局面からの着手履歴を持たない反復規則R1の不詰検証において、経路上の祖先局面へ戻る着手を通過として扱い、戻り先深さに応じて記録表への登録を制限する変更。

## 環境

- マシン：Linux 6.18.65-1-lts x86_64
- CPU：Intel Core Ultra 7 265KF（性能コア8個：論理CPU 0〜7、効率コア12個：論理CPU 8〜19）
- メモリ：30 GiB
- 並列数と実行時の負荷：条件A、条件B、および条件Dは性能コア0〜7に1問ずつ固定して8並列で実行し、条件Cは性能コア0に固定して1並列で実行した。測定中はビルド、テスト、およびその他のジョブをすべて止め、他の負荷を置かなかった。

## 結果

### 条件A（作品集150問、訪問数上限200万、置換表256 MiB）

条件Aの全体経過時間（実時間）は22.2秒であり、異常終了や無応答による強制終了などの異常は0件だった。
現行から最終ビルドまでの各フェーズの推移は次のとおりである。

| 指標 | 現行 | フェーズ1 | フェーズ2 | フェーズ3 | フェーズ4 | 最終（フェーズ5） |
|---|---:|---:|---:|---:|---:|---:|
| 探索核が結論を出せない問題（`core=unknown`） | 43 | 4 | 4 | 3 | 3 | 3 |
| 検証後の詰み（`verified=mate`） | 94 | 92 | 121 | 123 | 126 | 126 |
| 検証後の不詰（`verified=nomate`） | 3 | 5 | 15 | 16 | 16 | 21 |
| 検証後の不明（`verified=unknown`） | 53 | 53 | 14 | 11 | 8 | 3 |
| 矛盾（`contradictions`合計） | 0 | 0 | 0 | 0 | 0 | 0 |
| 再利用回数（`reuses`合計） | - | - | - | - | 44,477 | 34,979 |
| 総訪問数（`visits`合計） | 120,257,331 | 121,150,730 | 44,538,113 | 38,447,719 | 31,250,609 | 19,134,216 |
| 探索核の展開節点数（`nodes`合計） | 60,722,107 | 22,589,076 | 21,981,164 | 18,324,786 | 18,327,270 | 17,010,885 |
| 再探索の展開節点数（`research_nodes`合計） | - | - | 3,190,628 | 1,684,981 | 1,687,465 | 371,080 |
| 検証器の訪問局面数（`verifier_positions`合計） | 59,535,224 | 98,561,654 | 22,556,419 | 20,122,317 | 12,922,723 | 2,122,725 |
| 再探索の回数（`researches`合計） | 0 | 0 | 917,127 | 556,860 | 557,968 | 3,051 |
| 保存失敗（`store_failures`合計） | 47,211 | 7,764 | 10,829 | 7,490 | 7,286 | 3,034 |
| エンジン報告の総所要時間（`total_us`合計、秒） | - | 186.17 | 126.90 | 135.51 | 127.97 | 93.54 |

なお、表の`research_nodes`は再探索時に展開した節点数で`nodes`の内数であり、`visits`には`nodes`と`verifier_positions`のほか探索核が既に確定値を持つ節点へ入った訪問が含まれる。また、`total_us`合計は各問のエンジン内処理時間の単純合算であるため、8並列で実行した全体経過時間を上回る。
条件Aでは、150問中147問（詰み126問、不詰21問）が200万訪問以内で検証を通過して確定し、総訪問数（`visits`合計）は現行の120,257,331から19,134,216（約6.3分の1）へ減った。
未確定の3問（`kh01`、`kh37`、および`kh37`と同一図の`sm40`）はいずれも初回の探索核が200万訪問の上限に達したもの（`verification=not_started`、`reason=node_budget`）であり、探索核が結論を出した147問で検証に失敗または未完了となった問題は0問だった。

### 条件B（置換表1,024 MiB）と条件D（置換表16 MiB）：重複除去後の作品集144問、制限時間5分

全体経過時間（実時間）は条件Bが271.5秒、条件Dが305.1秒であり、いずれも異常終了等の異常は0件だった（1問5分の制限時間による正常な打ち切りを除く）。

| 指標 | 現行（条件B） | 最終ビルド（条件B：1,024 MiB） | 最終ビルド（条件D：16 MiB） | fmcs（上限255手） |
|---|---:|---:|---:|---:|
| 検証後の詰み（`verified=mate`） | 89 | 123 | 122 | 122 |
| 検証後の不詰（`verified=nomate`） | 2 | 21 | 21 | 21 |
| 検証後の不明（`verified=unknown`） | 53 | 0 | 1 | 1 |
| 作者が詰むとした122問の詰み数 | 89 | 122 | 121 | 121 |
| 同122問のうち1秒以内 | 84 | 111 | 109 | 100 |
| 同122問のうち10秒以内 | 89 | 120 | 119 | 118 |
| 同122問のうち60秒以内 | 89 | 121 | 120 | 120 |
| 同122問の所要時間の中央値 / 最大値（秒） | 0.117 / 9.43 | 0.082 / 258.45 | 0.074 / 296.72 | - |
| 作者が不詰とした22問の不詰数 | 2 | 21 | 21 | 21 |
| 作者が不詰とした22問の詰み数 | 0 | 1 | 1 | 1 |
| 同22問のうち不詰と確定した問題で1秒以内 / 10秒以内 | 2 / 2 | 19 / 21 | 19 / 21 | - / - |
| 同不詰と確定した問題の所要時間の中央値 / 最大値（秒） | - | 0.472 / 8.353 | 0.366 / 8.787 | - / 61 |
| 矛盾（`contradictions`合計） | 0 | 0 | 0 | - |
| 再利用回数（`reuses`合計） | - | 35,801 | 26,503 | - |
| 総訪問数（`visits`合計） | - | 63,600,618 | 385,879,105 | - |
| 探索核の展開節点数（`nodes`合計） | - | 58,835,951 | 68,861,102 | - |
| 再探索の展開節点数（`research_nodes`合計） | - | 450,610 | 471,315 | - |
| 検証器の訪問局面数（`verifier_positions`合計） | - | 4,763,926 | 317,017,312 | - |
| 再探索の回数（`researches`合計） | - | 3,351 | 27,792 | - |
| 保存失敗（`store_failures`合計） | - | 41,636 | 894,790 | - |
| 現行が詰みを確定した89問の詰み確定数 | 89 | 89 | 89 | 89 |
| 同89問の総訪問数（`visits`合計） | 6,242,924 | 4,953,116 | 5,097,819 | - |
| エンジン報告の総所要時間（`total_us`合計、秒） | - | 353.87 | 703.60 | - |

なお、fmcsにはminaseの検証器に相当する工程がないため、表のfmcs列の詰み数は探索が詰みを発見した問題数を記載している。
条件Bでは、144問すべてで結論が確定した（作者が詰むとした122問は122問すべて詰み、作者が不詰とした22問は不詰21問と、上限255手では作品集の手数21手を超える27手の詰みが存在してfmcsも詰みと判定した`sm45`の1問）。
fmcs（上限255手）との比較では、fmcsが5分で未解決だった`kh01`（絹篩34番）をminaseが258.45秒で詰みと確定し、残る143問の結論はすべてfmcsと一致した（一方が詰み、他方が不詰と結論した問題は0問）。
現行が条件Bで詰みを確定した89問もすべて詰みと確定し、`visits`合計は4,953,116と現行の上限（6,242,924）を下回った。

条件D（置換表を64分の1の16 MiBに縮小し、記録表の上限も64 MiBの356,959件から1 MiBの5,577件へ縮小した条件）でも、矛盾は0件、条件Bとの詰み・不詰の入れ替わりは0件であり、144問中143問（詰み122問、不詰21問）が5分以内に確定した。
条件Bとの差は主に次の2問に現れた。

- `kh01`：条件Bでは41,949,298節点を展開して258.45秒で詰みを確定したが、16 MiB（約104.8万スロット）の置換表では初回の探索核だけで751,483回の保存失敗が生じ、探索核が結論へ達する前に5分の制限時間に達した（`core=unknown`、`verification=not_started`、`reason=timeout`）。
- `kh18`：条件Bでは保存失敗が34回にとどまり、記録表に29,138局面を登録して954回の再利用により58,101訪問・0.683秒で検証を終えた。一方、条件Dでは保存失敗が18,867回に増えて手数が置換表から失われたため、検証器が手数の短い順の候補として拾えない枝に対して17,704回の再探索が走った。さらに記録表が上限の5,577件で飽和したことで、再利用して省略できない部分木の再検証が増え、検証器が312,302,629局面を訪れて296.72秒で検証を通過した。

これら2問を除く残りの142問（詰み121問と不詰21問）はすべて条件Dでも最大50.59秒（`kh37`）で確定しており、置換表を16 MiBに絞っても探索核が結論を出した143問は1問残らず検証を通過した。

### 条件C（固定局面集338局面、訪問数上限20万、置換表256 MiBおよび16 MiB）

条件Cのエンジン外計測による経過時間（`wall_us`合計、コマンド送受信と初期化の時間を含む）は256 MiBで12.98秒、16 MiBで12.78秒であり、異常は0件だった。

| 指標 | 現行（256 MiB） | 最終ビルド（256 MiB） | 現行（16 MiB） | 最終ビルド（16 MiB） |
|---|---:|---:|---:|---:|
| 検証後の詰み（`verified=mate`） | 206 | 228 | 206 | 228 |
| 検証後の不詰（`verified=nomate`） | 98 | 100 | 98 | 100 |
| 検証後の確定合計（詰み + 不詰） | 304 | 328 | 304 | 328 |
| 検証後の不明（`verified=unknown`） | 32 | 8 | 32 | 8 |
| 前提外エラー（`invalid_defender_royals` / `no_legal_moves`） | 2 | 2 | 2 | 2 |
| 必須回帰18局面の一致数 | 18 / 18 | 18 / 18 | 18 / 18 | 18 / 18 |
| 矛盾（`contradictions`合計） | 0 | 0 | 0 | 0 |
| 再利用回数（`reuses`合計） | - | 4,175 | - | 3,905 |
| 総訪問数（`visits`合計） | 5,976,976 | 1,790,673 | 6,003,809 | 1,806,599 |
| 探索核の展開節点数（`nodes`合計） | 3,663,832 | 1,086,763 | 3,849,179 | 1,135,985 |
| 再探索の展開節点数（`research_nodes`合計） | - | 143,213 | - | 102,599 |
| 検証器の訪問局面数（`verifier_positions`合計） | 2,313,144 | 703,850 | 2,154,630 | 670,538 |
| 保存失敗（`store_failures`合計） | 1,094 | 37 | 1,909 | 1,945 |
| エンジン報告の総所要時間（`total_us`合計、秒） | - | 5.07 | - | 5.06 |

固定局面集338局面における解決率は、256 MiBと16 MiBの双方で現行の89.9%（304 / 338）から97.0%（328 / 338）へ上がり、総訪問数（`visits`合計）は現行の約3.3分の1へ減少した。
必須回帰18局面（フェーズ3で受け方の王駒2枚の不詰に改めた`reg_07_defender_promotes_prince_two_royals`を含む）は両容量とも全件が期待結果と一致し、256 MiBと16 MiBの間で詰み・不詰が入れ替わった局面は0件だった。

## 結論

最終ビルド（コミット`d97c65a541`）は、条件Bで作者が詰むとした122問のうち122問の詰みと作者が不詰とした22問のうち21問の不詰を確定し（fmcs上限255手との詰み・不詰の不一致0件、現行が詰みを確定した89問すべてで詰みを確定し総訪問数4,953,116）、条件Cで必須回帰18局面の全一致と256 MiB・16 MiB間の入れ替わり0件（確定328局面）および条件A〜Dすべてでの矛盾0件を達成して、[詰み探索の改良の設計書](../../plans/archived/mate-search-dfpn-improvements.md)が定めるすべての測定上の完了条件を満たした。
