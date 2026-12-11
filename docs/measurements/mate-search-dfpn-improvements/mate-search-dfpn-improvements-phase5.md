# 詰み探索の改良（フェーズ5：不詰の検証での経路上の局面へ戻る手の扱い）の条件A、条件B、および条件Cの測定

## 目的

[詰み探索の改良の設計書](../../plans/archived/mate-search-dfpn-improvements.md)のフェーズ4の条件Bで、問題`sm06`がフェーズ5の実施条件（探索核が不詰`core=nomate`を返し、検証が時間切れで未完了となり、既存の詰中将棋ソルバfmcsによる上限255手の測定が不詰と判定していること）に該当したため、フェーズ5を実装して評価する。
フェーズ4採用版（[フェーズ4の測定記録](mate-search-dfpn-improvements-phase4.md)）および現行の`master`（[比較測定](../adhoc/go-mate-vs-fmcs-tsume-collection.md)）と比べ、次の採否基準を満たすかを判定する。

- フェーズ5の実施条件に該当した`sm06`が、条件B（重複を除いた作品集144問、1問あたり制限時間5分、置換表1,024 MiB）で検証を通過して不詰（`verified=nomate`）と確定すること。
- 条件A（作品集150問、1問あたり訪問数上限200万、置換表256 MiB）および条件C（固定局面集338局面、1局面あたり訪問数上限20万、置換表256 MiBおよび16 MiB）の双方で、フェーズ4採用版が確定した結論が不明（`unknown`）へ後退した問題・局面が0件であり、詰みと不詰の入れ替わりおよび矛盾（`contradictions`）も0件であること。
- 条件Bで検証後の詰みが120問以上かつ不詰が19問以上であり、矛盾とフェーズ4採用版からの詰み・不詰の入れ替わりが0件であること（あわせて必須回帰18局面の一致、fmcs上限255手との結論照合、および現行の`master`が詰みを確定した89問の詰み確定と総訪問数を確認する）。
- 小さな局面群での参照探索との照合テストにおいて、参照探索が確定結論を返したすべての局面で結果が一致すること。

## コマンドライン

測定は2026年12月11日に実行した。
再現用のスクリプトは[measure.py](scripts/measure.py)であり、各条件の結果CSVは[mate-search-dfpn-improvements-phase5/](mate-search-dfpn-improvements-phase5/)に置いた。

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
  --prev-json data/mate-search-dfpn-improvements/phase4/cond-a.json \
  --out-csv $WT/docs/measurements/mate-search-dfpn-improvements/mate-search-dfpn-improvements-phase5/cond-a-256mib.csv \
  --out-json data/mate-search-dfpn-improvements/phase5/cond-a.json

# 条件C：固定局面集338局面、訪問数上限20万、置換表256 MiBおよび16 MiB
PYTHONDONTWRITEBYTECODE=1 python3 $WT/docs/measurements/mate-search-dfpn-improvements/scripts/measure.py corpus \
  --engine $WT/target/release/minase \
  --eval-file $EVAL \
  --corpus docs/measurements/mate-search/mate-search-corpus-v1/corpus.json \
  --nodes 200000 \
  --hash-mibs 256,16 \
  --core 0 \
  --two-royals-enabled \
  --prev-json data/mate-search-dfpn-improvements/phase4/cond-c.json \
  --out-json data/mate-search-dfpn-improvements/phase5/cond-c.json \
  --out-csv-prefix $WT/docs/measurements/mate-search-dfpn-improvements/mate-search-dfpn-improvements-phase5/cond-c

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
  --prev-json data/mate-search-dfpn-improvements/phase4/cond-b.json \
  --out-csv $WT/docs/measurements/mate-search-dfpn-improvements/mate-search-dfpn-improvements-phase5/cond-b-1024mib.csv \
  --out-json data/mate-search-dfpn-improvements/phase5/cond-b.json
```

探索に乱数は使わないため、シードの指定はない。
コマンドの`--eval-file`（USIオプション`EvalFile`）はUSIの`isready`を通すために指定しており、詰み探索では使われない。

## 対象

比較したビルドは次の3つである。

- 現行（`master`）：コミット`3f7fb45b`相当（[比較測定](../adhoc/go-mate-vs-fmcs-tsume-collection.md)および[固定局面集の測定](../mate-search/mate-search-corpus-v1.md)の記録値）。
- フェーズ4採用版：作業ブランチ`mate-search-dfpn-improvements`のコミット`f228361985`（バイナリのSHA-256 `48d700c2f09515a135e4ffcf1606f7676009b7ceff5657fa1ccaf69892db9408`、[フェーズ4の測定記録](mate-search-dfpn-improvements-phase4.md)）。
- フェーズ5候補版：同ブランチのコミット`c3323865ca`（`rustc 1.100.0`、`cargo build --release -p minase --bin minase`、バイナリのSHA-256 `cdf14f1f3f926c1c3d9a871fbbddc7175c8e86e8fa3c48af0f8b5eb7c6a6d49e`）。

フェーズ5候補版は、フェーズ4採用版に対して次の変更を加えたものである。

- 対象は、反復規則がR1であり、主張が反証（`Claim::Disproof`）であり、かつ根を含む固定履歴が根の局面だけ（長さ1）である検証に限る。この検証では、審判（`Game`）で1手指して対局が継続し（最大手数未満）、かつ探索キーと局面全体（盤面、手番、先獅子の状態、および成り権の保留）が積んである枠のいずれかと一致し、キー衝突枠もない着手を「戻る手」とみなす。戻る手については枠を積まず、必要な残り手数を1として通過する。戻る手は記録表からの再利用ではないため`reuses`には数えない。
- 上記の検証における記録表への登録では、通過に使った子から最も浅い戻り先の深さを集めて親へ伝える。そのうえで、積んである枠の中に既出の枠がなく、かつ集めた戻り先がすべて登録対象の枠自身かそれより深い枠である（または戻り先を持たない）場合に限り記録表へ登録する。また、この検証では反復の裁定が働いても反証の論証が成り立つため、再利用の条件から「積んだ時点で記録表とキーが重なっていた枠がないこと」を除く。

実装にあたっては、検証器の単体テストおよび小さな局面群での参照探索との照合テストを通した。
照合テストでは、確定結論を返した6局面すべてで結果が一致し、深さ制限で参照探索が不明を返した1局面を一致数から除外することを検証している。
さらに、有効化の3条件、戻り先深さの境界、深さの受け渡し（配線）、盤面の完全一致、最大手数の境界、既出枠での禁止などの条件を1つずつ変えた12通りの変更（変異）を加えた一時コピーを作成し、それぞれでテストを実行して、すべての変更でテストが失敗することを確認した。

## 環境

- マシン：Linux 6.18.65-1-lts x86_64
- CPU：Intel Core Ultra 7 265KF（性能コア8個：論理CPU 0〜7、効率コア12個：論理CPU 8〜19）
- メモリ：30 GiB
- 並列数と実行時の負荷：条件Aと条件Bは性能コア0〜7に1問ずつ固定して8並列で実行し、条件Cは性能コア0に固定して1並列で実行した。測定中はビルド、テスト、およびその他のジョブをすべて止め、他の負荷を置かなかった。

## 結果

### 条件A（作品集150問、訪問数上限200万、置換表256 MiB）

条件Aの全体経過時間（実時間）は22.2秒であり、異常終了やタイムアウト等の異常は0件だった。

| 指標 | 現行 | フェーズ4 | フェーズ5 |
|---|---:|---:|---:|
| 探索核が結論を出せない問題（`core=unknown`） | 43 | 3 | 3 |
| 検証後の詰み（`verified=mate`） | 94 | 126 | 126 |
| 検証後の不詰（`verified=nomate`） | 3 | 16 | 21 |
| 検証後の不明（`verified=unknown`） | 53 | 8 | 3 |
| 矛盾（`contradictions`合計） | 0 | 0 | 0 |
| 再利用回数（`reuses`合計） | - | 44,477 | 34,979 |
| 総訪問数（`visits`合計） | 120,257,331 | 31,250,609 | 19,134,216 |
| 探索核の展開節点数（`nodes`合計） | 60,722,107 | 18,327,270 | 17,010,885 |
| 再探索の展開節点数（`research_nodes`合計） | - | 1,687,465 | 371,080 |
| 検証器の訪問局面数（`verifier_positions`合計） | 59,535,224 | 12,922,723 | 2,122,725 |
| 再探索の回数（`researches`合計） | 0 | 557,968 | 3,051 |
| 保存失敗（`store_failures`合計） | 47,211 | 7,286 | 3,034 |
| エンジン報告の総所要時間（`total_us`合計、秒） | - | 127.97 | 93.64 |

フェーズ4と詰み・不詰が入れ替わった問題、および確定から不明へ後退した問題はどちらも0問だった。
フェーズ4では探索核が不詰を返しながら検証中に200万訪問の上限に達して未完了に終わっていた5問（`kh46`、`kh49`、`sm06`、`sm43`、および`sns05`）がすべて不詰として確定し、探索核が結論を出した147問のすべてが200万訪問以内で検証を通過した。

### 条件B（重複除去後の作品集144問、制限時間5分、置換表1,024 MiB）

条件Bの全体経過時間（実時間）は276.8秒であり、異常は0件だった。

| 指標 | 現行 | フェーズ4 | フェーズ5 |
|---|---:|---:|---:|
| 検証後の詰み（`verified=mate`） | 89 | 123 | 123 |
| 検証後の不詰（`verified=nomate`） | 2 | 20 | 21 |
| 検証後の不明（`verified=unknown`） | 53 | 1 | 0 |
| 作者が詰むとした122問の詰み確定数 | 89 | 122 | 122 |
| 同122問のうち1秒以内の確定数 | 84 | 111 | 111 |
| 同122問のうち10秒以内の確定数 | 89 | 120 | 120 |
| 同122問のうち60秒以内の確定数 | 89 | 121 | 121 |
| 同122問の確定所要時間の中央値 / 最大値（秒） | 0.117 / 9.43 | 0.086 / 262.21 | 0.098 / 260.36 |
| 作者が不詰とした22問の確定数（不詰 + 詰み） | 2（2 + 0） | 21（20 + 1） | 22（21 + 1） |
| 同22問の不詰のうち1秒以内の確定数 | 2 | 12 | 19 |
| 同22問の不詰のうち10秒以内の確定数 | 2 | 16 | 21 |
| 同22問の不詰の所要時間の中央値 / 最大値（秒） | - | 0.720 / 121.69 | 0.477 / 8.607 |
| 矛盾（`contradictions`合計） | 0 | 0 | 0 |
| 再利用回数（`reuses`合計） | - | 47,620 | 35,801 |
| 総訪問数（`visits`合計） | - | 354,840,248 | 63,600,618 |
| 検証器の訪問局面数（`verifier_positions`合計） | - | 275,120,561 | 4,763,926 |
| 再探索の回数（`researches`合計） | - | 13,723,999 | 3,351 |
| 現行が詰みを確定した89問の詰み確定数 | 89 | 89 | 89 |
| 同89問の総訪問数（`visits`合計） | 6,242,924 | 4,953,116 | 4,953,116 |
| エンジン報告の総所要時間（`total_us`合計、秒） | - | 1,005.48 | 358.01 |

フェーズ5の実施条件に該当していた`sm06`は、フェーズ4では299.845秒（157,134,848訪問、検証器訪問局面数147,867,151）で時間切れとなっていたのに対し、フェーズ5では0.687秒（220,013訪問、検証器訪問局面数6,561、再利用712回）で不詰として検証を通過した。
これにより、重複を除いた作品集144問は全問が5分以内に確定し（詰み123問、不詰21問、不明0問）、不詰21問の最大所要時間も121.69秒から8.607秒（`kh24`）へ短縮された。
また、144問のうちfmcs（上限255手）と詰み・不詰が食い違った問題は0問であり（fmcsが上限255手で未解決だった`kh01`を詰みと確定し、残る143問はすべてfmcsと同じ結論となった）、現行が詰みを確定した89問もすべて詰み確定かつ総訪問数4,953,116を維持した。

### 条件C（固定局面集338局面、訪問数上限20万、置換表256 MiBおよび16 MiB）

条件Cのエンジン外計測による経過時間（`wall_us`合計）は256 MiBで13.01秒、16 MiBで12.78秒であり、異常は0件だった。

| 指標 | 現行（256 MiB） | フェーズ4（256 MiB） | フェーズ5（256 MiB） | フェーズ4（16 MiB） | フェーズ5（16 MiB） |
|---|---:|---:|---:|---:|---:|
| 検証後の詰み（`verified=mate`） | 206 | 228 | 228 | 228 | 228 |
| 検証後の不詰（`verified=nomate`） | 98 | 100 | 100 | 100 | 100 |
| 検証後の確定合計（詰み + 不詰） | 304 | 328 | 328 | 328 | 328 |
| 検証後の不明（`verified=unknown`） | 32 | 8 | 8 | 8 | 8 |
| 前提外エラー（`invalid_defender_royals` / `no_legal_moves`） | 2 | 2 | 2 | 2 | 2 |
| 必須回帰18局面の一致数 | 18 / 18 | 18 / 18 | 18 / 18 | 18 / 18 | 18 / 18 |
| 矛盾（`contradictions`合計） | 0 | 0 | 0 | 0 | 0 |
| 再利用回数（`reuses`合計） | - | 4,175 | 4,175 | 3,905 | 3,905 |
| 総訪問数（`visits`合計） | 5,976,976 | 1,790,717 | 1,790,673 | 1,806,643 | 1,806,599 |
| 探索核の展開節点数（`nodes`合計） | 3,663,832 | 1,086,767 | 1,086,763 | 1,135,989 | 1,135,985 |
| 再探索の展開節点数（`research_nodes`合計） | - | 143,217 | 143,213 | 102,603 | 102,599 |
| 検証器の訪問局面数（`verifier_positions`合計） | 2,313,144 | 703,890 | 703,850 | 670,578 | 670,538 |
| 保存失敗（`store_failures`合計） | 1,094 | 37 | 37 | 1,945 | 1,945 |
| エンジン報告の総所要時間（`total_us`合計、秒） | - | 5.11 | 5.09 | 5.08 | 5.08 |

固定局面集の実戦局面は大半が開始局面からの着手履歴（固定履歴の長さ2以上）を持つためフェーズ5の対象外となり、256 MiBと16 MiBの双方で確定328局面（フェーズ4からの入れ替わり0件、不明への後退0件、必須回帰18局面すべて一致）を維持した。

## 結論

フェーズ5の変更は、単体テスト、小さな局面群での参照探索との照合テスト、および12通りの変更（変異）によるテストの検出力確認を通過したうえで、すべての採否基準を満たしたため採用する。
実施条件の対象だった`sm06`は条件Bでは0.687秒で不詰と確定し、条件Bの144問は全問確定（詰み123問、不詰21問、矛盾0件、fmcs上限255手との不一致0件）となり、条件A（詰み126問、不詰21問）および条件C（256 MiB・16 MiBとも確定328局面）でもフェーズ4からの後退や入れ替わりは0件だった。
続けてフェーズ6（公開APIのrustdocとUSI独自拡張の手引きの点検・更新、設計書に定める条件Dを含む最終測定、設計判断のADRへの切り出し、およびマージ前の検査）へ進む。
