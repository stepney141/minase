# minase v3.2.0とHaChuの時間ハンデ対局およびNPS比較

## 目的

[README.md](../../../README.md)に掲載する外部エンジン比較の根拠として、minase v3.2.0（標準の第3世代A型NNUEネットワーク）と中将棋エンジンHaChu 0.21の強さおよび探索速度（NPS、1秒あたり探索ノード数）を同一の機械と規則の下で測定する。
強さはHaChuの持ち時間を60秒＋1手1秒加算に固定した時間ハンデ4条件（1/1、1/16、1/32、1/64）で固定100ペア（200局）ずつ測り、探索速度は`bench`の15局面を共通のテストセットとして測る。
本測定は公開資料用の基準記録であり、機能の採否判定には使わない。

## エンジンとネットワーク

候補はminase v3.2.0（タグ`v3.2.0`、コミット`0a45cadc7b82d733400e6a656753440018515bac`）であり、評価関数には標準の第3世代A型NNUEネットワーク（Hugging Face Hubの`nnue/a/minase-nnue-sfnn_a_256x16x32_psqt-lishogi-20261124-41502087.nnue`と同一ファイル）を指定した。
基準はH. G. Muller作のHaChu（Debian版`0.21-29-gdf26f4a-4`、上流コミット`df26f4a`、`gcc -O2`でビルド）であり、CECP（Chess Engine Communication Protocol）経由で接続した。
規則セットはHaChuの既定設定（“Okazaki rule”無効、“Promote on entry”有効、“Allow repeats”無効）に合わせた`L1,L3,P0,P5,P6,R2,E1,E2`（[競技規則](../../rules/chu-shogi.md)）を審判層とminase側の双方へ与えた。

| 対象 | パス | SHA-256 |
|---|---|---|
| minase v3.2.0 | `target/match-cache/0a45cadc7b82d733400e6a656753440018515bac/minase` | `a1e6cb372f27f3e1e1ba544edfdfd64e74b235fc2a7e373874d7ece73c464806` |
| HaChu 0.21 | `../hachu-debian/hachu` | `10db1299f95626fe58875b1c24a1cee6acce0eee5fb42ed8b17ce1373a9dcbdf` |
| NNUEネット | `/mnt/synology_nas/minase/nnue/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin` | `415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9` |

## 環境

測定機はIntel Core Ultra 7 265KF（物理20コア、論理20コア）、OSはLinuxであり、2026年12月8日に実施した。
置換表の容量はすべての測定で両エンジンとも256 MBに統一した。
対局測定ではminaseのワーカー数を1、同時対局数を16、手数上限を4,096手、応答タイムアウトを120秒とした。
NPS測定では他の重い計算が走っていない状態で各構成を単独実行した。

## コマンドライン

### NPS測定

`crates/minase/src/diagnostics/bench.rs`の`BENCH_POSITIONS` 15局面を共通のテストセットとした。
HaChu 0.21の`setboard`は手番フィールドを含む空白区切り文字列を受理しないため、後手番の6局面を盤面180度回転と先後反転により数学的に同型な先手番局面へ正規化し、両エンジンへ同一の15局面を与えた。
各局面で置換表を初期化したうえで、HaChuは`st 10`および`time 1000`、minaseは`go movetime 3000`で探索させ、15局面の総ノード数を総経過時間で割ってNPSを算出した。
実行スクリプトと生データは付随ディレクトリの[measure_nps.py](hachu-v320-benchmark/measure_nps.py)および[nps_results.json](hachu-v320-benchmark/nps_results.json)にある。

```console
python3 docs/measurements/adhoc/hachu-v320-benchmark/measure_nps.py \
  --hachu ../hachu-debian/hachu \
  --minase target/match-cache/0a45cadc7b82d733400e6a656753440018515bac/minase \
  --eval-file /mnt/synology_nas/minase/nnue/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin \
  --out docs/measurements/adhoc/hachu-v320-benchmark/nps_results.json --reps 2
```

### 時間ハンデ対局

4条件のすべてで同じ対局ハーネス（masterの`target/release/minase`）を使い、条件ごとに重複しない基本シードを与えた。
以下は1/32条件の例であり、他の条件は`--run-dir`、`--seed`、および`--candidate-limit`（1/1は`--each time=60000+1000`）だけを変えた。

```console
./target/release/minase match run \
  --run-dir data/matches/readme-hachu-v320-time1of32 --seed 2026120832 \
  --candidate commit:0a45cadc7b82d733400e6a656753440018515bac \
  --candidate-option EvalFile=/mnt/synology_nas/minase/nnue/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin \
  --candidate-limit time=1875+31 \
  --baseline "cecp:../hachu-debian/hachu" --baseline-limit time=60000+1000 \
  --rules L1,L3,P0,P5,P6,R2,E1,E2 --candidate-hash 256 --baseline-hash 256 \
  --concurrency 16 --max-ply 4096 --response-timeout 120 elo --pairs 100
```

## 結果

### 時間ハンデ対局

4条件のすべてで100ペア（200局）が有効となり、破棄ペアは0件であった。
minase側の不正着手、クラッシュ、応答タイムアウト、時間切れ（`time_forfeits`）、および拒否着手はいずれの条件でも0件であった。

| 時間比 | minaseの持ち時間 | シード | ペンタノミアル度数 | 勝敗（W-D-L） | 勝率（95%信頼区間） | 推定Elo（95%信頼区間） | 経過時間 |
|---|---|---:|---|---|---:|---|---:|
| 1/1（等時間） | 60s + 1s | 2026120801 | `[0, 0, 0, 0, 100]` | 200-0-0 | 100.0% | +inf | 3,113.4秒 |
| 1/16 | 3.75s + 0.062s | 2026120816 | `[0, 0, 3, 0, 97]` | 197-0-3 | 98.5%（96.8%〜100.0%） | +726.9（+593.9〜+inf） | 2,400.7秒 |
| 1/32 | 1.875s + 0.031s | 2026120832 | `[1, 0, 16, 0, 83]` | 182-0-18 | 91.0%（86.9%〜95.1%） | +401.9（+330.0〜+511.9） | 3,170.6秒 |
| 1/64 | 0.937s + 0.016s | 2026120864 | `[15, 0, 54, 0, 31]` | 116-0-84 | 58.0%（51.5%〜64.5%） | +56.1（+10.7〜+103.4） | 2,989.5秒 |

1/64条件ではHaChu側に不正着手が3件発生した（ペア51第2局、ペア67第1局、ペア94第1局）。
規約どおり反則負けとして得点へ算入したが、これら3局をすべてHaChuの勝ちへ振り替えた感度計算でもminaseは113勝87敗（勝率56.5%）となり、64倍の時間ハンデでの勝ち越しという結論は変わらない。

### 探索速度（NPS）

2回の反復の差はいずれの構成でも1%未満であり、測定は安定していた。
minaseのノード数定義（探索中の着手適用回数）とHaChuのノード数定義（探索関数入口での計数）の差は実用上無視できることが既に確認されている（[探索ノード数の定義と既存エンジンとの照合](../../audits/node-count-definition-2026-09-19.md)）。

| エンジン | スレッド数 | 評価関数 | 1回目 NPS | 2回目 NPS | 平均 NPS | minase 1T比 |
|---|---:|---|---:|---:|---:|---:|
| HaChu 0.21 | 1 | 手書き評価 | 1,315,721 | 1,310,178 | 1,312,950 | 1.44× |
| minase v3.2.0 | 1 | NNUE | 909,570 | 909,705 | 909,638 | 1.00× |
| minase v3.2.0 | 4 | NNUE | 3,456,579 | 3,472,863 | 3,464,721 | 3.81× |
| minase v3.2.0 | 8 | NNUE | 6,907,254 | 6,883,190 | 6,895,222 | 7.58× |
| minase v3.2.0 | 16 | NNUE | 12,205,761 | 12,327,626 | 12,266,693 | 13.48× |

## 結論

minase v3.2.0は、1スレッドではNNUE推論の計算負荷により手書き評価のHaChuより約31%少ないNPS（約91万対131万）で動作しながら、等時間では200戦全勝、1/16時間で+726.9 Elo（勝率98.5%）、1/32時間で+401.9 Elo（勝率91.0%）、1/64時間でも+56.1 Elo（勝率58.0%）と有意に勝ち越した。
加えて、単一スレッド専用のHaChuに対し、minaseはLazy SMPによって16スレッド時に約1,227万NPS（1スレッド比13.5倍）まで並列に伸びる。
これらの結果から、[generate_svgs.py](hachu-v320-benchmark/generate_svgs.py)を用いてREADME掲載用のライトおよびダーク対応SVGを`docs/assets/`へ生成した。
