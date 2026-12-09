# 変更後のCIのジョブの所要時間（フェーズ1と2）

## 目的

[lintの抑制の理由、最小対応版、および学習器のunsafeの範囲を検査で強制する設計書](../../plans/archived/lint-reasons-msrv-and-trainer-unsafe.md)のフェーズ1と2の完了の条件として、clippyの構成を1つから4つに増やした後の継続的インテグレーション（CI）のジョブ`rust`の所要時間と、足した2つのジョブ`msrv-minase-core`と`msrv-minase`の所要時間を測る。
変更前の値は[フェーズ0の記録](lint-reasons-msrv-and-trainer-unsafe-phase0-rust-job-time.md)にある。
設計書は、MSRV（宣言した最小対応版）のジョブが最長のジョブ`rust`より短ければCIの全体の待ち時間は延びないとし、長ければ構成の数を減らすかどうかを利用者が決めると定めている。

## コマンドライン

測定は2026年12月9日に行った。
キャッシュが効く実行では、作業ブランチ`lint-reasons-msrv-and-trainer-unsafe`に対し、1回ごとに前の実行の完了を待ってから、次のコマンドを3回実行した。

```console
gh workflow run ci.yml --ref lint-reasons-msrv-and-trainer-unsafe
```

キャッシュが効かない実行では、作業ブランチから切った使い捨てのブランチ`lint-reasons-msrv-phase1-cold`に対し、同じコマンドを3回実行した。
このブランチは、`.github/workflows/ci.yml`の`Swatinem/rust-cache@v2`に`prefix-key: cold-${{ github.run_id }}-${{ github.run_attempt }}`と`save-if: "false"`を足したものである。実行ごとにキャッシュのキーが変わるので、既存のキャッシュを使わず、保存もしない。
2つのMSRVのジョブは、どちらのブランチでもキャッシュを使わない。
所要時間は、GitHubが記録したジョブとステップの開始と終了の時刻の差である。

## エンジン

測定の対象は、作業ブランチのコミット`e1231bdd`（フェーズ1から3の実装を含む）である。フェーズ3は学習器のlintの設定と属性だけを変え、CIのジョブとステップの構成を変えない。
本測定はCIの所要時間だけを測り、対局はしていないので、対局に使う規則の組（規則セット）は関係しない。

## 環境

実行環境は、GitHubが提供する`ubuntu-latest`のランナー（ジョブを実行する計算機）であり、論理CPUは4個である。
ツールチェーンは安定版のRust 1.100.0であり、`msrv-minase-core`はこれに加えてRust 1.88を、`msrv-minase`はRust 1.92を導入する。

## 結果

所要時間の単位は秒である。表の「実行の番号」は、GitHub Actionsがワークフローの実行ごとに振る識別番号である。
「clippyの4構成」は、`rust`ジョブの中でclippyを実行する4つのステップの合計であり、`rust`の列の内数である。`rust-features`、`rust-wasm`、および`python`は、同じワークフローのほかのジョブである。

| キャッシュ | 実行の番号 | `rust` | clippyの4構成 | `rust-features` | `rust-wasm` | `python` | `msrv-minase-core` | `msrv-minase` |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| 効く | 48280700990 | 443 | 70 | 293 | 28 | 36 | 28 | 78 |
| 効く | 48282053838 | 384 | 49 | 253 | 31 | 32 | 26 | 52 |
| 効く | 48283264953 | 324 | 42 | 205 | 17 | 32 | 31 | 88 |
| 効かない | 48284335148 | 352 | 53 | 236 | 31 | 35 | 24 | 54 |
| 効かない | 48285365523 | 342 | 51 | 286 | 27 | 33 | 26 | 79 |
| 効かない | 48286384543 | 410 | 61 | 222 | 28 | 30 | 20 | 66 |

clippyのステップごとの所要時間は、変更前からある`--workspace --all-targets`が18〜40秒、足した3つのうち`--workspace --lib --bins`が5〜7秒、`-p minase --all-targets --features search-stats,tuning`が9〜12秒、`-p minase --all-targets --features embedded-pst-search`が9〜12秒だった。

## 結論

変更後の`rust`ジョブの所要時間は324〜443秒であり、変更前の313〜411秒と比べた差は、実行ごとのゆらぎと同じ程度である。clippyの合計は、変更前の25〜32秒から42〜70秒に増えた。
`msrv-minase-core`は20〜31秒、`msrv-minase`は52〜88秒であり、どちらも最長のジョブ`rust`より短い。ジョブは並行に走るので、CIの全体の待ち時間は延びていない。構成の数を減らす判断は要らない。
2つのMSRVのジョブの時間の上限は、[テストの方針を既定値と機械的な検査で強制する設計書](../../plans/archived/test-policy-enforcement.md)の決め方（正常な実行の最大の2倍を5分単位に切り上げる）をこの測定の値に当てはめて、どちらも5分にした。測定の時点では20分を付けていた。
