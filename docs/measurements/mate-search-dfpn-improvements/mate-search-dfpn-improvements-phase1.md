# 詰み探索の改良（フェーズ1：探索核の閾値と確定値の手数）の条件Aおよび条件C測定

## 目的

[詰み探索の改良の設計書](../../plans/archived/mate-search-dfpn-improvements.md)のフェーズ1として、子へ渡す閾値に余裕を持たせる変更（1+εトリック、`pn2 + 1 + pn1/10`）と置換表の確定値への手数の記録を加えた版を基準となる現行の`master`と比べ、条件A（詰め中将棋の作品集150問、訪問数上限200万、置換表256 MiB）で探索核が結論を出せない問題が4問以下になること、ならびに条件Aおよび条件C（固定局面集338局面、訪問数上限20万、置換表256 MiBおよび16 MiB）で矛盾と、詰みおよび不詰の結論の入れ替わりが生じないことを判定する。

## コマンドライン

測定は2026年12月11日に実行した。
測定用のスクリプトは[scripts/measure.py](scripts/measure.py)に、問題および局面ごとの結果と理由を置換表の容量ごとに保存したCSVは[mate-search-dfpn-improvements-phase1/](mate-search-dfpn-improvements-phase1/)に置いた。
詰め中将棋の作品集150問の局面ファイル`data/go-mate-vs-fmcs/positions.csv`はリポジトリに含めず、[比較測定](../adhoc/go-mate-vs-fmcs-tsume-collection.md)の手順で生成したものを用いた。
固定局面集338局面は、[固定局面集の測定](../mate-search/mate-search-corpus-v1.md)で抽出した[corpus.json](../mate-search/mate-search-corpus-v1/corpus.json)を再抽出せずにそのまま用いた。
詰み探索は乱数を使わないため、乱数のシードの指定はない。

```console
WT=data/worktrees/mate-search-dfpn-improvements
S=$WT/docs/measurements/mate-search-dfpn-improvements/scripts/measure.py
OUT=$WT/docs/measurements/mate-search-dfpn-improvements/mate-search-dfpn-improvements-phase1
NET=/mnt/synology_nas/minase/nnue/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin

# 基準（master e0534240）の条件Aと条件C
PYTHONDONTWRITEBYTECODE=1 python3 $S collection \
  --engine target/release/minase --eval-file $NET \
  --positions data/go-mate-vs-fmcs/positions.csv \
  --comparison-csv data/go-mate-vs-fmcs/comparison.csv \
  --rules JCSA --hash-mib 256 --nodes 2000000 --cores 0,1,2,3,4,5,6,7 \
  --out-csv data/mate-search-dfpn-improvements/baseline/cond-a.csv \
  --out-json data/mate-search-dfpn-improvements/baseline/cond-a.json

PYTHONDONTWRITEBYTECODE=1 python3 $S corpus \
  --engine target/release/minase --eval-file $NET \
  --corpus docs/measurements/mate-search/mate-search-corpus-v1/corpus.json \
  --nodes 200000 --hash-mibs 256,16 \
  --out-json data/mate-search-dfpn-improvements/baseline/cond-c.json

# フェーズ1（d53474fa）の条件Aと条件C
PYTHONDONTWRITEBYTECODE=1 python3 $S collection \
  --engine $WT/target/release/minase --eval-file $NET \
  --positions data/go-mate-vs-fmcs/positions.csv \
  --comparison-csv data/go-mate-vs-fmcs/comparison.csv \
  --rules JCSA --hash-mib 256 --nodes 2000000 --cores 0,1,2,3,4,5,6,7 \
  --prev-json data/mate-search-dfpn-improvements/baseline/cond-a.json \
  --out-csv $OUT/cond-a-256mib.csv \
  --out-json data/mate-search-dfpn-improvements/phase1/cond-a.json

PYTHONDONTWRITEBYTECODE=1 python3 $S corpus \
  --engine $WT/target/release/minase --eval-file $NET \
  --corpus docs/measurements/mate-search/mate-search-corpus-v1/corpus.json \
  --nodes 200000 --hash-mibs 256,16 \
  --prev-json data/mate-search-dfpn-improvements/baseline/cond-c.json \
  --out-csv-prefix $OUT/cond-c \
  --out-json data/mate-search-dfpn-improvements/phase1/cond-c.json
```

## エンジン

フェーズ1の候補は、ブランチ`mate-search-dfpn-improvements`のコミット`d53474fa`を`cargo build --release -p minase --bin minase`（`rustc 1.100.0`）でビルドしたバイナリである。
比較基準は、分岐元の`master`のコミット`e0534240`を同じ手順でビルドしたバイナリである。
このフェーズの変更は、深さ優先の証明数探索df-pn（depth-first proof-number search）を行う探索核で証明数が最小の子（AND節点では反証数が最小の子）へ渡す閾値を`pn2 + 1`から`pn2 + 1 + pn1/10`（`pn1`は選んだ子の値、`pn2`は2番目に小さい子の値）へ広げたことと、16バイトの専用置換表の確定値に手数を記録して検証器への助言に含めて返すようにしたことの2点である。
検証器はまだ手数を受け取るだけであり、候補を試す順序と再探索の方法は変えていない。
USI（Universal Shogi Interface）の`isready`が評価ネットを要求するため`EvalFile`に第3世代のA型ネット（SHA-256 `415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9`）を指定したが、詰み探索は評価ネットを参照しない。
最大手数は`go mate`の固定値である256手である。

## 環境

測定機はIntel Core Ultra 7 265KF（性能コア8個、効率コア12個、計20論理CPU）、メモリ30 GiB、Linux 6.18.65-1-lts x86_64である。
条件Aは1問ごとに新しいUSIプロセスを起動し、性能コア0〜7に1問ずつ固定して8問を並列に解いた。
条件Cは置換表の容量ごとに1つのUSIプロセスを起動し、338局面を直列に解いた。
条件Aと条件Cはいずれも訪問数の上限で打ち切る決定的な条件であり、探索核および検証器の結果と訪問数は計算機の負荷に左右されない。

## 結果

### 条件A（作品集150問、訪問数上限200万、置換表256 MiB、規則セット`JCSA`）

全150問で探索開始前の前提検査による対象外エラー（受け方の王駒枚数不正や合法手なし）および異常終了は0件、探索核の主張が既知の近似によらずに検証器で棄却された矛盾（統計の項目`contradictions`）も0件だった。
以下の表で括弧内に示した英字は、`info string mate-stats`が出力する統計の項目名である。

| 指標 | 基準（`e0534240`） | フェーズ1（`d53474fa`） |
|---|---:|---:|
| 評価対象の問題数 | 150 | 150 |
| 探索核の内訳（`mate` / `nomate` / `unknown`） | 97 / 10 / 43 | 124 / 22 / 4 |
| 検証後の内訳（`mate` / `nomate` / `unknown`） | 94 / 3 / 53 | 114 / 5 / 31 |
| 検証後の確定数 | 97 | 119 |
| 矛盾の件数（`contradictions`） | 0 | 0 |
| 総訪問数（`visits`） | 113,124,347 | 73,500,598 |
| 展開節点数（`nodes`） | 99,735,568 | 36,600,242 |
| うち再探索の展開節点数（`research_nodes`） | 7,763,998 | 18,443,194 |
| 検証器の訪問局面数（`verifier_positions`） | 13,387,924 | 36,897,441 |
| 確定値の保存失敗回数（`store_failures`） | 152,244 | 26,674 |
| 再探索の回数（`researches`） | 140,352 | 1,055,793 |
| `solve`全体の所要時間合計（`total_us`を秒に換算） | 339.535 秒 | 203.272 秒 |
| 実経過時間（8並列） | 52.629 秒 | 32.310 秒 |

探索核が結論を出せなかった問題は43問から4問（`kh01`、その重複図`kh35`、`kh37`、および`sm45`）へ減り、フェーズ1の採否基準（4問以下）を満たした。
探索核の内訳、検証後の内訳、および総訪問数は、[試作の監査報告](../../audits/mate-search-dfpn-improvements-2026-12-11.md)で閾値の余裕だけを有効にした行の値（探索核`124 / 22 / 4`、検証後`114 / 5 / 31`、総訪問数`73,500,598`）と一致した。
基準とフェーズ1の間で詰みと不詰の結論が入れ替わった問題は0件であり、基準で確定していた97問（詰み94問、不詰3問）に不明へ変わった問題もなかった。
この97問の総訪問数の合計は、基準の`7,124,347`から`6,206,595`へ減った。
検証後に不明となった31問のうち、探索核が結論を出せなかった4問を除く27問（探索核が詰みとした10問と不詰とした17問）は、すべて検証の途中で訪問数上限の200万に達したものであり、フェーズ2以降で扱う検証器が候補を試す順序と再探索の改良対象である。

### 条件C（固定局面集338局面、訪問数上限20万、置換表256 MiBおよび16 MiB）

全338局面（手作りの必須回帰局面18局面を含む）で探索開始前の前提検査による対象外エラーおよび異常終了は0件、両容量とも`contradictions`は0件であり、必須回帰18局面はすべて期待した結果と判定理由に一致した。
置換表の容量を256 MiBと16 MiBの間で変えても、確定した詰みと不詰が入れ替わった局面は0件だった。

| 指標 | 基準 256 MiB | フェーズ1 256 MiB | 基準 16 MiB | フェーズ1 16 MiB |
|---|---:|---:|---:|---:|
| 評価対象の局面数 | 338 | 338 | 338 | 338 |
| 探索核の内訳（`mate` / `nomate` / `unknown`） | 220 / 102 / 16 | 228 / 108 / 2 | 220 / 101 / 17 | 228 / 107 / 3 |
| 検証後の内訳（`mate` / `nomate` / `unknown`） | 218 / 86 / 34 | 220 / 86 / 32 | 218 / 86 / 34 | 220 / 85 / 33 |
| 検証後の確定数 | 304 | 306 | 304 | 305 |
| 必須回帰18局面の不一致 | 0 | 0 | 0 | 0 |
| 矛盾の件数（`contradictions`） | 0 | 0 | 0 | 0 |
| 総訪問数（`visits`） | 5,993,581 | 5,592,694 | 5,994,330 | 5,790,411 |
| 展開節点数（`nodes`） | 4,851,192 | 2,575,993 | 5,049,516 | 2,719,572 |
| うち再探索の展開節点数（`research_nodes`） | 1,423,455 | 1,632,445 | 1,548,187 | 1,686,188 |
| 検証器の訪問局面数（`verifier_positions`） | 1,142,380 | 3,016,516 | 944,799 | 3,070,607 |
| 確定値の保存失敗回数（`store_failures`） | 1,094 | 67 | 1,909 | 7,011 |
| 再探索の回数（`researches`） | 44,192 | 123,725 | 36,567 | 139,327 |
| `solve`全体の所要時間合計（`total_us`を秒に換算） | 14.988 秒 | 13.606 秒 | 15.971 秒 | 13.884 秒 |

基準とフェーズ1の間で詰みと不詰の結論が入れ替わった局面は、256 MiBでも16 MiBでも0件だった。
256 MiBでは、基準で確定していた304局面のすべてが同じ結論で確定し、新たに2局面（`li_0245_d11`と`sp_0049_d11`）が詰みとして確定した。

16 MiBでは、同じく2局面が新たに詰みとして確定した一方、基準で不詰として確定していた`li_0189_d11`（lishogi保存棋譜の終局11手前、規則セット`lishogi`）の1局面だけが、検証中の訪問数上限への到達（判定理由`node_budget`）により不明へ変わった。
`li_0189_d11`を単独で調べると、フェーズ1の256 MiBでは探索核の初回探索が698節点の展開（`store_failures = 0`）で反証を返し、検証器が再探索0回、訪問276局面（総訪問数974）で不詰を確定している。
これに対し16 MiB（1,048,576エントリ）では、探索核の初回探索で700節点を展開する間に直接マップ置換表のスロット衝突で確定値の保存失敗が2回（`store_failures = 2`）起き、反証木のAND節点で逃れの手の確定値が置換表に残らなかった。
その結果、検証器で405回の再探索（`research_nodes = 173,310`）が走って訪問数上限の20万を使い切った。
この再探索は子ごとに予算を分割する従来の方式によるもので、フェーズ1ではまだ変更しておらず、原因はフェーズ2で置き換えるこの再探索方式にある。

## 結論

フェーズ1の変更は、条件Aで探索核が結論を出せない問題を43問から4問へ減らして採否基準（4問以下）を満たし、条件Aと条件Cの両方で矛盾および詰みと不詰の入れ替わりが0件だったため、採用してフェーズ2へ進む。
