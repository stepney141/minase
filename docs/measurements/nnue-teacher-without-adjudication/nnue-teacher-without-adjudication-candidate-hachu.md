# nnue-teacher-without-adjudication-candidate-hachu

## 目的

[3処理を外した教師の設計書](../../plans/archived/nnue-teacher-without-adjudication.md)のフェーズ5の寄せの比較として、候補のネット（3処理を外した教師から学んだネット）と対照のネット（世代反復の第3世代のネット）を、同じ120の開始手順で外部の中将棋エンジンHaChuと対局させ、寄せの手数が短縮したかを設計書の「寄せの判定の規則」で判定する。
本書は候補のネットの実行の記録であり、同時に走らせた対照のネットの実行は[nnue-teacher-without-adjudication-control-hachu](nnue-teacher-without-adjudication-control-hachu.md)に記録した。2つの実行の比較は本書に書く。

寄せの手数は、HaChuとの1局で、駒得差（HaChuの駒価値を歩兵1枚＝100へ換算した盤上の駒価値の差。minaseから見た符号で、開始手順の終了時を0とする）が初めて+1,500以上になった局面から、HaChuの投了までの手数である。
開始手順は、対局の初めに乱数で選んで指す着手列であり、対局ハーネスは同じ開始手順で先後を入れ替えた2局を1ペアとして指す。
候補と対照の4局（2つのネットの先後各1局）がすべてHaChuの投了によるminaseの勝ちで、4局とも駒得差+1,500に達した開始手順を適格とする。
適格な開始手順ごとに、候補の先後2局の寄せの手数の平均から対照の平均を引いた差を求め、差の平均の95%信頼区間を百分位法のブートストラップ（10,000回、乱数のシード1）で求める。
区間の上端が0未満なら「寄せの手数の短縮を観測した」と結論し、適格な開始手順が30未満なら判定しない。

## コマンドライン

作業機で、次の2つのコマンドを同時に起動した。

```console
data/worktrees/nnue-teacher-without-adjudication/target/release/minase match run \
  --run-dir data/matches/nnue-teacher-without-adjudication-candidate-hachu --seed 20262126 \
  --baseline "cecp:../hachu-debian/hachu" --rules L1,L3,P0,P5,P6,R2,E1,E2 --max-ply 1900 \
  --each time=10000+1000 --concurrency 5 \
  --candidate commit:cd3e2b5c1b55cf34db33cb52ff025d1e3f86afe6 \
  --candidate-option EvalFile=/mnt/synology_nas/minase/nnue/nets/cd3cf702f6831e7262c753b7615b99e1bf265300dfce11edd1366a4757ed4e94.bin \
  elo --pairs 120
data/worktrees/nnue-teacher-without-adjudication/target/release/minase match run \
  --run-dir data/matches/nnue-teacher-without-adjudication-control-hachu --seed 20262126 \
  （候補のネットのコマンドと同じ引数で、EvalFile だけを第3世代のネット cbbccf6f…bin にした）
```

対局ハーネスは本書のブランチの作業ツリーでビルドしたもので、実行ファイルのSHA-256は`808834b73d3138d34af0170cc53cbedbd821809404c9ab218bcc9decb521dfaa`である。
コマンドはリポジトリのルートディレクトリで実行した。

対局の前に、同じ基本シード20262126、同じ規則、120ペアで、1手1ノードの対局を`data/matches/nnue-teacher-without-adjudication-openings-check`に指して開始手順だけを作った。
[予備の対局の記録](nnue-teacher-without-adjudication-pilot-hachu.md)の`mating.py openings`で照合すると、調査報告の20の開始手順（基本シード20261125）、予備の対局の120の開始手順（基本シード20263126）、およびこの120の開始手順の間に、着手列の重なりはなかった。
対局の後に照合しても、本測定の開始手順は、調査報告と予備の対局のどちらとも重ならなかった。

比較は、予備の対局の記録の付随ディレクトリの`mating.py paired`で行い、出力を本書の付随ディレクトリの[`paired.json`](nnue-teacher-without-adjudication-candidate-hachu/paired.json)に置いた。
局面の再生には、調査報告と同じくminase 3.1.0の実行ファイルとminase 3.1.0の標準のネットを使った。

```console
python3 mating.py paired --replay target/match-cache/532b6e34c99eed1789ddca4d06eb1f09ecce2b55/minase \
  --net /mnt/synology_nas/minase/nnue/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin \
  data/matches/nnue-teacher-without-adjudication-candidate-hachu data/matches/nnue-teacher-without-adjudication-control-hachu
```

`paired`は、2つの実行の実行条件（基本シード、規則、手数の上限、置換表の容量、ワーカー数、同時対局数、時間制御、およびHaChuの指定）が一致し、ペア番号ごとの開始手順の着手列が一致することを確かめてから比べる。

## エンジン

候補は判定のエンジン（コミット`cd3e2b5c1b55cf34db33cb52ff025d1e3f86afe6`、参照`refs/nnue-teacher-without-adjudication/judge`）であり、対局ハーネスがビルドした実行ファイルのSHA-256は`3b89c7c3cb79433ab19d7f0f3fc3b06aa3f9e74112aed5b76eaf25438d91aaf4`である。
`manifest.json`の`network_sha256`は`cd3cf702f6831e7262c753b7615b99e1bf265300dfce11edd1366a4757ed4e94`（[候補のネットの学習の記録](nnue-teacher-without-adjudication-candidate-training.md)）である。
基準はHaChu（`../hachu-debian/hachu`、SHA-256は`10db1299f95626fe58875b1c24a1cee6acce0eee5fb42ed8b17ce1373a9dcbdf`、ソースのコミット`822d5121`）であり、チェスエンジンの通信規約CECPで接続した。
規則は、HaChuの既定設定に合わせた規則コードL1、L3、P0、P5、P6、R2、E1、E2（[競技規則](../../rules/chu-shogi.md)）である。

## 環境

作業機（Intel Core Ultra 7 265KF、物理20コア、論理20コア）で、2026年12月5日に、候補と対照の2つの実行を同時に、それぞれ同時対局数5で動かした。
minaseの探索のワーカー数は1、置換表の容量の指定（`manifest.json`の`hash_mb`）は両側とも256 MBである。
持ち時間は10秒、1手ごとの加算は1秒である。
作業機では、常駐するlishogiのBotとminase-guiのコンテナも動いていた。

## 結果

### 候補のネットの対局

120ペアがすべて有効で、破棄ペアはない。
ペンタノミアル度数は[0, 0, 0, 0, 120]であり、240局すべてがHaChuの投了によるminaseの勝ちである。
minaseとHaChuの不正着手、クラッシュ、応答タイムアウト、時間切れ（`time_forfeits`）、および拒否着手は、いずれも0件である。
駒得差+1,500に達した局は240局のうち239局（99.6%）であり、達しなかった1局はペア68のminaseが先手の局（開始手順の後88手でHaChuが投了）である。
累計実行時間は7,608秒である。

### 寄せの比較

| 区分 | 開始手順の数 |
|---|---:|
| 両方のネットとも適格 | 118 |
| 候補だけ適格 | 1（ペア116） |
| 対照だけ適格 | 1（ペア68） |
| 両方とも適格でない | 0 |

ペア116は、対照のネットの側の1局がHaChuの拒否着手で終わったので、対照が適格にならなかった（[対照の記録](nnue-teacher-without-adjudication-control-hachu.md)）。

| 項目 | 値 |
|---|---:|
| 適格な開始手順の数 | 118 |
| 差（候補−対照）の平均 | +3.5手 |
| 差の標準偏差 | 67.2手 |
| 差の平均の95%信頼区間（ブートストラップ） | [−8.4, +15.7]手 |
| 差の符号を反転させる並べ替え検定のp値（参考、20,000回） | 0.57 |
| 適格な開始手順での候補の先後平均の平均 | 147.0手 |
| 適格な開始手順での対照の先後平均の平均 | 143.4手 |

区間の上端は0以上なので、判定は「寄せの手数の短縮を観測しなかった」である。
適格な開始手順は118で、設計書が検出力の目安とした106以上である。
開始手順ごとの差の標準偏差67.2手は、設計書が調査報告から求めた57.5〜73.3手の範囲にある。

| 指標（全局） | 候補のネット | 対照のネット |
|---|---:|---:|
| 勝率 | 100%（240局） | 100%（240局） |
| 駒得差+1,500への到達率 | 99.6%（239局） | 100%（240局） |
| 1局の手数の中央値（開始手順の後） | 197.5 | 196.0 |
| 駒得差+1,500に達するまでの手数の中央値 | 55 | 57 |
| 寄せの手数の中央値 | 140 | 139 |
| 寄せの手数の平均 | 146.9 | 142.6 |

勝率と到達率は全局を分母にした。
2つのネットの寄せの手数の中央値は140手と139手であり、調査報告のv3.0.1fixとv3.1.0（140手と131手）と同じ程度で、v2.6.0（99手）よりかなり長い。

## 結論

適格な118の開始手順で、候補のネットの寄せの手数は対照のネットより平均3.5手長く、差の95%信頼区間は[−8.4, +15.7]手であり、寄せの手数の短縮を観測しなかった。この結論は、両方のネットが先後とも駒得差+1,500に達してHaChuの投了で勝った開始手順についてのものである。

設計書のフェーズ6（シード2のネットによる再現と、3処理の切り分け）は、強さでLTCの`H1`を異常なく取った場合か、寄せの手数の短縮を観測した場合に限って行う。
強さは[STC](nnue-teacher-without-adjudication-stc.md)で`H0`となってLTCへ進まず、寄せの手数の短縮も観測しなかったので、フェーズ6は行わない。
