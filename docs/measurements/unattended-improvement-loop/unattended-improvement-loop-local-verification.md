# minaseを無人で改善するループの作業機での通しの確認

## 目的

[minaseを無人で改善するループの設計書](../../plans/archived/unattended-improvement-loop.md)のフェーズ8のうち、時間単位で借りる外部のGPU計算機（以下、借用機）を使わず手元の作業機で行う6項目について、準備済みの改良案による短時間対局の開始と`STOP`ファイルによる中断および再開、実際のエージェント起動による改良案の提出、速度とコード整理の各候補に対する交互速度測定、ならびに測定側を守る保護の検査による測定前の遮断が仕様どおりに動くかを確かめ、あわせて速度とコード整理の1件あたりの所要時間とエージェント1回あたりの費用を測る。

## コマンドライン

測定日は2026年12月24日（日本標準時）である。
本記録で確認した5系統の実行（`v-stc`、`v-omp`、`v-speed`、`v-cleanup`、および`v-guards`）の一時ディレクトリは、すべて`/tmp/minase-phase8-*`の下に作成し、確認と台帳の採取を終えた後に削除した。
確認で実行した`scripts/loop/loop.py`の主な開始コマンドと進行コマンドは次のとおりである。

```console
# 1. 準備済みコミットの投入、短時間対局（STC）の開始、およびSTOPによる中断と再開（v-stc）
python3 scripts/loop/loop.py start \
  --name v-stc \
  --deadline 2026-12-25T04:00:00+09:00 \
  --workstation-budget-hours 2 \
  --kind-limit strength=2 \
  --bench-cpu 7 \
  --vast-budget-usd 0 \
  --external-rl3-spent-usd 0 \
  --session-budget-usd 5 \
  --eval-file /mnt/synology_nas/minase/nnue/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin \
  --hachu-bin /home/stepney141/board-games/hachu-debian/hachu \
  --data-loop-dir /tmp/minase-phase8-stc
python3 scripts/loop/loop.py run --name v-stc --data-loop-dir /tmp/minase-phase8-stc
# 3ペア完了時点で /tmp/minase-phase8-stc/v-stc/STOP を作成して中断を確認後、STOPを削除して再開
rm /tmp/minase-phase8-stc/v-stc/STOP
python3 scripts/loop/loop.py run --name v-stc --data-loop-dir /tmp/minase-phase8-stc

# 2. 実際のompセッション起動と型どおりの提出（v-omp）
CARGO_BUILD_JOBS=6 NEXTEST_TEST_THREADS=6 python3 scripts/loop/loop.py start \
  --name v-omp \
  --deadline 2026-12-25T04:00:00+09:00 \
  --workstation-budget-hours 0.01 \
  --kind-limit strength=0.01 \
  --bench-cpu 7 \
  --vast-budget-usd 0 \
  --external-rl3-spent-usd 0 \
  --session-budget-usd 15 \
  --session-max-cost-usd 10 \
  --session-max-time-seconds 1800 \
  --eval-file /mnt/synology_nas/minase/nnue/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin \
  --hachu-bin /home/stepney141/board-games/hachu-debian/hachu \
  --data-loop-dir /tmp/minase-phase8-omp
CARGO_BUILD_JOBS=6 NEXTEST_TEST_THREADS=6 python3 scripts/loop/loop.py run \
  --name v-omp --data-loop-dir /tmp/minase-phase8-omp

# 3. 速度（v-speed、論理CPU 3）および整理（v-cleanup、論理CPU 7）の5回交互測定
CARGO_BUILD_JOBS=6 NEXTEST_TEST_THREADS=6 python3 scripts/loop/loop.py run \
  --name v-speed --data-loop-dir /tmp/minase-phase8-speed
CARGO_BUILD_JOBS=6 NEXTEST_TEST_THREADS=6 python3 scripts/loop/loop.py run \
  --name v-cleanup --data-loop-dir /tmp/minase-phase8-cleanup
```

準備済みの改良案の確認と保護の検査では、公開メソッド`LoopRunner.enqueue_prepared_proposal`または差し替えたセッション出力を用いて対象コミットを台帳へ登録してから`run`を実行した。

対局を伴う`v-stc`において、共有台帳`shared-ledger.jsonl`から割り当てられた最初の基本シードは`1000000`であった。

## エンジン

ループの開始時点の基準コミットには、フェーズ7までの実装を終えた`8bf85d370833393d6d1dcaae9f13f88158c98f38`を用いた。
`start`はこのコミットから判定用の`minase`実行ファイルをリリース構成でビルドして各実行ディレクトリの`bin/minase`へ固定し、通信規約Universal Shogi Interface（USI）の既定値からワーカー数`Threads=1`と、置換表の大きさ`USI_Hash=256`が示す256 MiBの数値`256`を読み取って保存した。

各実行に共通して指定した評価関数、外部エンジン、および競技規則は次のとおりである。
評価関数のネットワークには、ネットワーク接続ストレージ（NAS）上の標準ネットワーク`/mnt/synology_nas/minase/nnue/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin`を指定した。
このファイルの暗号学的ハッシュ関数SHA-256による検査和は、ファイル名と同じ`415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9`である。
外部エンジンHaChuの起動確認には`/home/stepney141/board-games/hachu-debian/hachu`を指定した。
`start`が記録したこのファイルのSHA-256による検査和は`10db1299f95626fe58875b1c24a1cee6acce0eee5fb42ed8b17ce1373a9dcbdf`であった。
対局と`bench`の競技規則には、いずれも日本中将棋連盟の規則にあたる規則セット`JCSA`を指定した。

`v-guards`を除く4系統で投入または生成された候補コミットは次のとおりである。

- `v-stc`の準備済み候補は、`crates/minase/src/search/params.rs`にある探索深さ削減の除数`LmrDivisor`を`201`から`205`へ変えた一時コミット`c68eed3fddcf0ef2681c960c0dce9d1aad7ae14c`である。
- `v-omp`でAIエージェントを対話なしで起動するコマンド`omp`が自律して実装した候補は、通常探索に置換表の手の特異延長と複数手打ち切り（singular extensionおよびmulti-cut）を加えた一時コミット`a43bb63a46e9b7142a5457bbb48e6d942d58eba3`である。
- `v-speed`の準備済み候補は、`history_lmr_divisor`にインライン属性を付けた、探索結果を変えない一時コミット`89ea011352064c7d77e9b45b912060822ceda30d`である。
- `v-cleanup`で探索結果を変える異常系の候補は`LmrDivisor`を`201`から`215`へ変えた一時コミット`68e56a53a45b4d8beb189f857df6160c74f5150a`であり、探索結果を変えない正常系の候補は`history_lmr_divisor`内の中心化した深さを局所変数へ束縛した一時コミット`56862f65cfdc4d6789f5f20dd6ef1c86c080148f`である。

これらの一時コミットと検証用ブランチは確認後にすべて削除し、リポジトリのブランチには残していない。

## 環境

測定は作業機`whitebase`で実行した。
CPUは物理20コア、論理20コアのIntel Core Ultra 7 265KFであり、`/sys/devices/cpu_core/cpus`が示す性能コアは論理CPU`0`から`7`までの8コアである。
物理メモリは約30.9 GiBであり、ビルドと検査はすべて、メモリ上限をかけるラッパーコマンド`compute`のもとで動かした。

`v-stc`の対局測定は他セッションの測定が走っていない時間帯に実行したため、空きメモリと物理コア数から自動算出された同時対局数は`17`となった。
その後の`v-omp`、`v-speed`、`v-cleanup`、および`v-guards`の確認時には、別セッションが詰み探索の検証器のベンチマーク（論理CPU`0`と`4`の最大2コアを使用）を並行して動かしていたため、[進行中の測定を確認する教訓](../../lessons/check-running-measurements-before-cpu-load.md)に従い、ビルドとテストの並列数を`CARGO_BUILD_JOBS=6`および`NEXTEST_TEST_THREADS=6`に絞った。
また、1コアで行う交互速度測定の固定先は、`v-speed`では論理CPU`3`とし、`v-cleanup`では並行ベンチマークから離れた性能コアである論理CPU`7`とした。

## 結果

### 短時間対局の開始とSTOPファイルによる中断および再開

`v-stc`では、`start`における判定用`minase`のリリースビルドに60.34秒を要した。
準備済み候補`c68eed3fddcf0ef2681c960c0dce9d1aad7ae14c`を登録して`run`を起動したところ、差分のパスと禁止事項の検査およびマージ前の検査一式を通過した。
続いて実行ディレクトリ`v-stc/matches/p0001-stc`において、持ち時間各10秒に1手0.1秒を加算する短時間条件（以下、STC）の一般化逐次確率比検定GSPRTが、基本シード`1000000`、同時対局数`17`で開始された。

3ペア6局が確定した時点で`STOP`ファイルを置いたところ、実行器は対局を進行する対局ハーネスを止め、実行の状態を中断（`interrupted`）に更新して終了した。
続いて`STOP`を削除して再び`run`を起動したところ、実行器は新しいシードの割り当てや二重の測定投入を行わず、同じ実行ディレクトリ`v-stc/matches/p0001-stc`、同じ候補と基準のコミット、および同じ基本シード`1000000`のまま`--resume`で再開した。
再開後に5ペア10局が完了した時点で再び`STOP`により停止して記録を照合した結果、中断前に確定していた先頭3ペアのJSONファイルはバイト列までそのまま保たれており、`invocations.json`の起動履歴は2回、共有台帳の`seed_allocated`と`measurement_started`はそれぞれ1件だけであった。

中断と再開を通じた5ペア10局の対局記録にエンジンの異常はなかった。
破棄ペア数は0であり、不正着手、クラッシュ、応答タイムアウト、時間切れ（`time_forfeits`）、および審判が合法とした相手の着手を拒む拒否着手はいずれも0件であった。
候補側の1ペア2局の合計得点（0、0.5、1、1.5、2点）ごとのペア数であるペンタノミアル度数は5ペア時点で`[2, 0, 1, 0, 2]`、対数尤度比は`-0.0156`で判定保留であった。
事前の検査から再開後の確認までの総経過時間は426.71秒であった。

### 実際のエージェント起動による改良案の提出

`v-omp`では、作業機の時間枠を`0.01`時間（36秒）に絞って対局に入る前で止まる条件にし、実際の`omp`セッションを起動させた。
事前の予備確認で1セッションあたりの費用上限`--session-max-cost-usd`を既定の`2.0`米ドルより低い`1.5`米ドルに置いたところ、`omp`が既定で使う文脈長100万トークンのモデル（OpusおよびFable）の定価換算では、セッションが起動後24〜31秒で1.56〜1.64米ドルに達し、終了コード`3`で打ち切られた。
そのため、本確認では`--session-max-cost-usd 10`を指定した。

`run`は1回目のセッション起動で出力スキーマに適合する`submit`の応答を受け取り、設計書が定める「最大3回の起動で型どおりの提出が1回返る」条件を満たした。
セッションは改良案の着眼点をまとめた観点一覧から項目`1`の「採否の測定の条件で、変更が実際に発動するか」を選び、STCと同じ思考制限で3局面の通常探索の61,376ノードのうち891ノード（残り深さ6以上の16.7%）で特異延長の除外探索が発火する診断結果と単体テスト2件を添えて、コミット`a43bb63a46e9b7142a5457bbb48e6d942d58eba3`を提出した。
提出された改良案`p0001`は差分の照合とマージ前の検査を通過して台帳に記録された。
セッション費用は`4.9881`米ドル、実行器による事前の検査を含めた総経過時間は850.56秒であった。
セッション終了後に`systemctl --user list-units 'minase-loop-*.scope'`を確認したところ、残存するsystemdスコープは0個であった。

### 速度と整理の交互測定および所要時間

速度の種別である`v-speed`と整理の種別である`v-cleanup`で、`scripts/bench/bench_compare.py --rounds 5`による局面ごとの探索結果の一致確認と5回の交互測定を走らせた結果を次の表にまとめる。
表中の「親」は候補の直前の親コミットを指し、「親の幅」は5回の測定における親コミットの毎秒探索ノード数（NPS）の変動幅を表す。

| 種別と候補 | 固定CPU | 探索結果の不一致 | 親の幅（`parent_nps_width`） | 親に対する増分 | 基準に対する速度比 | 判定とブランチの更新 | 総経過時間 |
|---|---|---|---:|---:|---:|---|---:|
| `speed` の `89ea0113`（インライン指定） | CPU 3 | 0件 | 4.96% | -1.34% | 0.9936 | 親の幅1%超を検知して1回の自動再測定後に`invalid_width`で棄却、`loop/v-speed-speed`は基準`8bf85d37`のまま | 321.64秒 |
| `cleanup` の `68e56a53`（`LmrDivisor`変更） | CPU 7 | あり | 測定せず | 測定せず | 測定せず | `mismatch`で棄却、`loop/v-cleanup-cleanup`は基準`8bf85d37`のまま | 333.63秒 |
| `cleanup` の `56862f65`（局所変数への束縛） | CPU 7 | 0件 | 0.56% | -0.41% | 0.9994 | `keep`で残し、`loop/v-cleanup-cleanup`を`56862f65`へ更新 | 297.97秒 |

`v-speed`では、論理CPU`3`の近傍コアで他セッションの処理の負荷変動が重なったため、親の毎秒探索ノード数の幅が1%の上限を超えたことを実行器が検知し、仕様どおり1回の自動再測定を行ったうえで増分と親の幅を台帳に記録して棄却した。
5ラウンドの交互測定2回分として台帳の`workstation_seconds`に計上された測定時間は186.01秒であり、交互測定1回あたりの測定時間は約93.0秒（約1.6分）である。
一方、負荷から離れた論理CPU`7`に固定した`v-cleanup`の正常系の候補では、親の幅が`0.56%`と1%以下に収まった。
親に対する増分`-0.41%`が親の幅に基づく下限`-0.56%`以上であり、基準に対する速度比`0.9994`も下限`0.99`（基準比`-1.00%`）以上であったため、`loop/v-cleanup`を基準`8bf85d37`に保ったまま、整理用の`loop/v-cleanup-cleanup`ブランチへ`56862f65`が積まれた。

並列数を6スレッドに抑えた条件での事前の検査と交互測定1回分の実時間の合計は、`speed`の1回換算で約228.6秒、`cleanup`の正常系で297.97秒であり、いずれも約3.8〜5.0分に収まった。
これにエージェントの1セッション分として約3〜8分を加えると、`speed`および`cleanup`の改良案1件あたりの実時間は約7〜13分となり、そのうち作業機の時間枠（`--workstation-budget-hours`および`--kind-limit`）を消費する交互測定の時間は1回あたり約1.6分である。

### 保護の検査による測定前の遮断

`v-guards`では、次の3種類の異常入力を順に与え、いずれも実行器が測定前に遮断することを確かめた。

1. 棋力の種別（`strength`）で許可されたパスの外にある`crates/minase/src/eval/mod.rs`を変更したコミットを与えたところ、実行器は対局を開始せずに`changes outside permitted paths: crates/minase/src/eval/mod.rs`を台帳へ記録して棄却した。
2. スキーマの必須欄を欠く不正なセッション出力を与えたところ、実行器は測定を開始せずに`invalid session output fields`を台帳へ記録して失敗として扱った。
3. 実行ディレクトリの固定バイナリ`bin/minase`の末尾にバイト列を追記して改ざんしたところ、実行器は対局ハーネスを起動する前に`pinned minase SHA-256 mismatch`を台帳へ記録し、実行全体を調査待ち（`needs_investigation`）にして停止した。

3件すべてで開始された対局数は0件であった。

## 結論

借用機を使う1サイクル確認を除く作業機上の通しの確認6項目がすべて設計書の仕様どおりに通過したこと、最初のループの実行では`--session-max-cost-usd`を10米ドル程度へ引き上げるのが適切であること、ならびに速度とコード整理の改良案1件あたり交互測定が約1.6分、事前の検査を含めた実行器側の処理時間が約3.8〜5.0分であることを確認した。
