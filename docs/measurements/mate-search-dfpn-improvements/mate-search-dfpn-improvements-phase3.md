# 詰み探索の改良（フェーズ3：受け方の王駒が2枚ある局面）の条件A、条件B、および条件Cの測定

## 目的

[詰み探索の改良の設計書](../../plans/archived/mate-search-dfpn-improvements.md)のフェーズ3として、受け方の王駒（王将、玉将、および太子）が2枚ある局面を探索と検証ならびに参照探索の対象に含め、未完了理由`two_royals`を廃止した版を評価する。
フェーズ2採用版（[フェーズ2の測定記録](mate-search-dfpn-improvements-phase2.md)）および現行の`master`（[比較測定](../adhoc/go-mate-vs-fmcs-tsume-collection.md)）と比べ、次の採否基準を満たすかを判定する。

- 条件A（詰め中将棋の作品集150問、1問あたり訪問数上限200万、置換表256 MiB）：検証後の詰みが121問以上かつ不詰が15問以上であること。
- 条件B（重複を除いた作品集144問、1問あたり制限時間5分、置換表1,024 MiB）：検証後の詰みが120問以上かつ不詰が19問以上であること。
- 条件C（固定局面集338局面、1局面あたり訪問数上限20万、置換表256 MiBおよび16 MiB）：検証後の確定が326局面以上あり、かつ必須回帰18局面（新しい期待結果へ改めた`reg_07_defender_promotes_prince_two_royals`を含む）のすべてが期待結果と一致すること。

さらに、条件Bでminaseと既存の詰中将棋ソルバfmcs（上限255手）の一方が詰み、他方が不詰と結論した問題について、規則の差で説明できない食い違いがないことを確かめる。
あわせて、現行が条件Bで詰みを確定した89問のすべてで詰みを確定し総訪問数の合計が6,242,924を超えないこと、ならびにすべての条件で矛盾（`contradictions`）およびフェーズ2からの詰みと不詰の入れ替わりが0件であることを確認する。

## コマンドライン

測定は2026年12月11日に実行した。
再現用のスクリプトは[measure.py](scripts/measure.py)であり、問題ごとおよび局面ごとの結果CSVは[mate-search-dfpn-improvements-phase3/](mate-search-dfpn-improvements-phase3/)に置いた。
`measure.py`に`--two-royals-enabled`を指定して実行することで、出力に`reason=two_royals`が現れないことを検査し、必須回帰局面`reg_07_defender_promotes_prince_two_royals`の期待結果（`verified`、`verification`、`reason`）を`("nomate", "passed", "none")`へ切り替えた。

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
  --prev-json data/mate-search-dfpn-improvements/phase2/cond-a.json \
  --out-csv $WT/docs/measurements/mate-search-dfpn-improvements/mate-search-dfpn-improvements-phase3/cond-a-256mib.csv \
  --out-json data/mate-search-dfpn-improvements/phase3/cond-a.json

# 条件C：固定局面集338局面、訪問数上限20万、置換表256 MiBおよび16 MiB
PYTHONDONTWRITEBYTECODE=1 python3 $WT/docs/measurements/mate-search-dfpn-improvements/scripts/measure.py corpus \
  --engine $WT/target/release/minase \
  --eval-file $EVAL \
  --corpus docs/measurements/mate-search/mate-search-corpus-v1/corpus.json \
  --nodes 200000 \
  --hash-mibs 256,16 \
  --core 0 \
  --two-royals-enabled \
  --prev-json data/mate-search-dfpn-improvements/phase2/cond-c.json \
  --out-json data/mate-search-dfpn-improvements/phase3/cond-c.json \
  --out-csv-prefix $WT/docs/measurements/mate-search-dfpn-improvements/mate-search-dfpn-improvements-phase3/cond-c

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
  --prev-json data/mate-search-dfpn-improvements/phase2/cond-b.json \
  --out-csv $WT/docs/measurements/mate-search-dfpn-improvements/mate-search-dfpn-improvements-phase3/cond-b-1024mib.csv \
  --out-json data/mate-search-dfpn-improvements/phase3/cond-b.json
```

探索に乱数は使わないため、シードの指定はない。
コマンドの`--eval-file`（USIオプション`EvalFile`）はUSIの`isready`を通すために指定しており、詰み探索では使われない。

## 対象

比較したビルドは次の3つである。

- 現行（基準）：`master`のコミット`e0534240`（条件Aの数値は[フェーズ1の測定記録](mate-search-dfpn-improvements-phase1.md)で計測した値、条件Bの数値は[比較測定](../adhoc/go-mate-vs-fmcs-tsume-collection.md)の記録値）。
- フェーズ2：ブランチ`mate-search-dfpn-improvements`のコミット`3993080813`（[フェーズ2の測定記録](mate-search-dfpn-improvements-phase2.md)）。
- フェーズ3：同ブランチのコミット`b255a7fd7e`から`cargo build --release -p minase --bin minase`（`rustc 1.100.0 (0ef1bc386 2026-11-09)`）でビルドしたバイナリ（SHA-256 `ee0ef55ed531bfc3ac354786aa145a8c9907d8846261d9f688d991d4adb83d50`）。測定の前に、設計書の検証節が定める王駒2枚の自動テスト一式が通過していることを確かめた。

条件Bにおけるfmcs（上限255手）の参照値には[比較測定](../adhoc/go-mate-vs-fmcs-tsume-collection.md)の記録値を用いる。

## 環境

測定機はIntel Core Ultra 7 265KF（性能コア8個、効率コア12個）、メモリ30 GiB、OSはLinux 6.18.65-1-lts x86_64である。
条件Aと条件Bは1問ごとに新しいUSIプロセスを起動し、性能コア0〜7に1プロセスずつ固定して最大8並列で実行した。
条件Cは性能コア0に固定した1プロセスで338局面を順に実行した。
各測定の実行中は、他のビルド、テスト、および背景で動作する重い処理を動かさず、性能コアに競合する負荷を置かなかった。

## 結果

### 条件A（作品集150問、訪問数上限200万、置換表256 MiB）

| 指標 | 現行（`e0534240`） | フェーズ2（`3993080813`） | フェーズ3（`b255a7fd7e`） |
|---|---:|---:|---:|
| 対象問題数 | 150 | 150 | 150 |
| 探索核 `mate` / `nomate` / `unknown` | 97 / 10 / 43 | 124 / 22 / 4 | 126 / 21 / 3 |
| 検証後 `mate` / `nomate` / `unknown` | 94 / 3 / 53 | 121 / 15 / 14 | 123 / 16 / 11 |
| 検証後の確定合計 | 97 | 136 | 139 |
| 矛盾（`contradictions`）合計 | 0 | 0 | 0 |
| 総訪問数（`visits`） | 113,124,347 | 39,656,068 | 38,447,719 |
| 展開節点数（`nodes`） | 99,735,568 | 19,847,620 | 18,324,786 |
| 再探索展開節点数（`research_nodes`） | 7,763,998 | 1,690,572 | 1,684,981 |
| 検証器訪問局面数（`verifier_positions`） | 13,387,924 | 19,806,897 | 20,122,317 |
| 保存失敗数（`store_failures`） | 152,244 | 10,011 | 7,490 |
| エンジン総時間（`total_us`合計、秒） | 339.53 | 140.28 | 135.51 |

条件Aでは、フェーズ2で未解決だった王駒2枚に関わる3問（`kh24`、`kh69`、`sm45`）がすべて200万訪問以内で検証を通過し、検証後の確定は136問から139問（詰み123問で基準121問以上、不詰16問で基準15問以上）へ増えた。
フェーズ2から不明へ後退した問題は0件、詰みと不詰が入れ替わった問題も0件だった。
残る未確定11問はすべて訪問数上限（`node_budget`）によるものであり、内訳は探索核の上限到達が3問（`kh01`、その重複図`kh35`、および`kh37`）、詰み検証の上限到達が3問（`kh18`、`sns19`、および`sns19`の重複図`kh28`）、不詰検証の上限到達が5問（`kh46`、`sm06`、`sm13`、`sm43`、`sns05`）である。

### 条件B（重複除去後の作品集144問、1問5分、置換表1,024 MiB）とfmcsとの照合

| 指標 | 現行（比較測定） | フェーズ2（`3993080813`） | フェーズ3（`b255a7fd7e`） | fmcs（上限255手、参考） |
|---|---:|---:|---:|---:|
| 作者が詰むとした122問のうち詰みを確定（fmcsは詰み発見） | 89 | 121 | 122 | 121 |
| うち1秒以内 / 10秒以内 / 60秒以内 | 84 / 89 / 89 | 106 / 118 / 120 | 107 / 119 / 121 | 100 / 118 / 120 |
| 作者が不詰とした22問の不詰確定 / 詰み確定 | 2 / 0 | 19 / 0 | 20 / 1 | 21 / 1 |
| 検証後の確定合計（144問中） | 91 | 140 | 143 | — |
| 矛盾（`contradictions`）合計 | 0 | 0 | 0 | — |
| fmcs（上限255手）との詰みと不詰の不一致件数 | 0 | 0 | 0 | — |
| 現行が詰み確定した89問の詰み確定数 | 89 | 89 | 89 | — |
| 上記89問の総訪問数合計 | 6,242,924 | 5,157,217 | 5,157,217 | — |
| 上記89問の所要時間合計（秒） | — | 21.78 | 21.86 | — |
| 実経過時間（8並列、秒） | — | 317.40 | 308.47 | — |

なお、fmcsは検証器を持たないため詰みを見つけた発見数を示している。
条件Bでは、作者が詰むとした122問のすべてで詰みを確定した。
また、作者が不詰と注記した22問のうち20問で不詰を確定し、実際には王駒2枚を経由する詰み手順が存在する`sm45`ではfmcs（上限255手）と同じく詰みを確定したため、144問中143問（詰み123問、不詰20問）で結論が確定した。
残る未確定の1問は`sm06`（作者が不詰と注記し、fmcsが不詰と判定した問題）であり、探索核が不詰（`core = nomate`）を返した後に不詰検証が5分の時間制限（`timeout`）に達した（162,705,408訪問）。
条件B全体で、minaseとfmcs（上限255手）の一方が詰み、他方が不詰と結論した問題は0件だった。
現行が条件Bで詰みを確定した89問はすべて詰みとして確定し、その総訪問数の合計はフェーズ2と同じ5,157,217（現行の6,242,924以下）、所要時間の合計は21.86秒（フェーズ2は21.78秒）だった。
王駒1枚のままで推移する問題の訪問数と速度に悪化はなかった。

設計書で記録対象に定めた王駒2枚に関わる3問（`kh24`、`kh69`、`sm45`）の条件Bでの結果と、フェーズ2からの変化は次のとおりである。

| 問題 | 作者分類 / fmcs（上限255手） | フェーズ2の結果（理由） | フェーズ3の結果 | フェーズ3の訪問数（展開 / 検証器） | フェーズ3の所要時間（秒） | 1秒あたり訪問数（フェーズ2 → フェーズ3） |
|---|---|---|---|---:|---:|---:|
| `kh24` | 不詰 / 不詰 | 不明（`two_royals`） | 不詰（検証通過） | 1,741,247（1,208,799 / 532,440） | 11.71 | 161,436 → 148,668 |
| `kh69` | 詰み / 詰み | 不明（`two_royals`） | 詰み（検証通過） | 261,013（69,590 / 191,423） | 0.53 | 577,634 → 495,522 |
| `sm45` | 不詰 / 詰み（27手） | 不明（`timeout`） | 詰み（検証通過） | 580,736（412,325 / 168,411） | 2.03 | 468,960 → 285,387 |

`sm45`は、フェーズ2では受け方の醉象が太子に成る手を探索核が即時の反証とみなしていたために不詰を誤って主張し、検証が終わらず5分の時間切れになっていた。
フェーズ3では王駒2枚の局面を探索し、王駒を1枚取ってから残りを詰める手順を2.03秒で確定した。
また、`kh24`は王駒2枚の局面を含めて探索したうえで不詰として確定した。

なお、フェーズ4（検証結果の再利用）では、対象3問の条件Bにおける検証器訪問局面数（`verifier_positions`）の合計をフェーズ3の10分の1以下に抑えることが採否基準となる。
そのもとになるフェーズ3の値は、`kh18`が43,531,387（38.08秒）、`kh60`が1,821,599（1.64秒）、`sns19`が2,751,177（2.45秒）で合計48,104,163であり、フェーズ4の上限は4,810,416以下となる。

### 条件C（固定局面集338局面、訪問数上限20万、置換表256 MiBおよび16 MiB）

| 指標 | フェーズ2 256 MiB | フェーズ3 256 MiB | フェーズ2 16 MiB | フェーズ3 16 MiB |
|---|---:|---:|---:|---:|
| 評価局面数 | 338 | 338 | 338 | 338 |
| 探索核 `mate` / `nomate` / `unknown` | 228 / 108 / 2 | 228 / 108 / 2 | 228 / 107 / 3 | 228 / 107 / 3 |
| 検証後 `mate` / `nomate` / `unknown` | 227 / 99 / 12 | 227 / 100 / 11 | 227 / 99 / 12 | 227 / 100 / 11 |
| 検証後の確定合計 | 326 | 327 | 326 | 327 |
| 必須回帰18局面の不一致数 | 0 | 0 | 0 | 0 |
| 256 MiBと16 MiBの間の確定結論の反転 | 0 | 0 | 0 | 0 |
| 矛盾（`contradictions`）合計 | 0 | 0 | 0 | 0 |
| 総訪問数（`visits`） | 1,939,759 | 1,939,748 | 1,943,804 | 1,943,793 |
| 展開節点数（`nodes`） | 1,081,271 | 1,081,272 | 1,135,908 | 1,135,909 |
| 検証器訪問局面数（`verifier_positions`） | 858,428 | 858,416 | 807,820 | 807,808 |
| エンジン総時間（`total_us`合計、秒） | 5.38 | 5.33 | 5.37 | 5.32 |

条件Cでは、受け方の醉象が太子に成って逃れる必須回帰局面`reg_07_defender_promotes_prince_two_royals`が256 MiBと16 MiBの両方で新しい期待結果どおり不詰（`verified = nomate`、`verification = passed`、`reason = none`）として確定した。
これにより、確定合計は326局面から327局面（基準326局面以上）へ増えた。
その他の337局面の結論に変化はなく、必須回帰18局面の不一致、置換表容量（256 MiBと16 MiB）の間の結論の反転、および矛盾はいずれも0件だった。

## 結論

フェーズ3の変更は、すべての条件で矛盾0件かつ採否基準を満たした。
条件Aでは詰み123問と不詰16問、条件Bでは詰み123問と不詰20問（fmcsとの詰みと不詰の不一致0件、現行89問すべて詰み確定かつ総訪問数5,157,217）、条件Cでは256 MiBと16 MiBの双方で確定327局面（必須回帰18局面すべて一致）を達成したため、この変更を採用してフェーズ4へ進む。
