# cargo-nextestへの切り替えと時間の上限の確認（フェーズ1）

## 目的

[テストの方針を既定値と機械的な検査で強制する設計書](../../plans/archived/test-policy-enforcement.md)のフェーズ1の完了の条件を確かめる。
フェーズ1では、Rustのテストの実行を標準の`cargo test`からテストランナーcargo-nextestへ替えた。あわせて、テスト1件ごとの時間の上限を置き、継続的インテグレーション（CI）とリリースのワークフローの各ジョブにも時間の上限を置いた。テスト1件ごとの上限は、`.config/nextest.toml`の`slow-timeout`で指定する。`period`（60秒）を超えたテストを`SLOW`と報告し、`period`の`terminate-after`倍（2倍の120秒）で打ち切る。
確かめるのは次の5つである。
切り替えの前後で実行されるテストが同じであること、切り替えた後の所要時間、足した検査が規則の違反で失敗すること、テスト1件ごとの上限とジョブの上限が実際に実行を止めること、および切り替えた後の測定からジョブの上限を決め直した結果である。

## コマンドライン

確認は2026年12月9日に行った。

テストの集合は、同じコミットの同じ構成で、替える前のコマンドが実行するテストと`cargo nextest run`が実行するテストを、テストのバイナリと完全なテスト名の組の集合として比べた。
替える前の側は、次の一覧から`#[ignore]`のテストの一覧を引いて作った。`<構成>`は「結果」節の表に示す。

```console
cargo test <構成> -- --list --format terse
cargo test <構成> -- --list --format terse --ignored
```

cargo-nextestの側は、`cargo nextest list <構成> --message-format json`の一覧のうち`#[ignore]`でないものと、`cargo nextest run <構成>`のログで`PASS`になったテストの両方を、替える前の側と照合した。
フィーチャ限定の構成では、既定のビルドとフィーチャ`search-stats,tuning`を有効にしたビルドの一覧の差集合を、替える前のスクリプトと同じ方法で求めた。

手元の所要時間と最大常駐メモリは、次のコマンドで測った。

```console
/usr/bin/time -v cargo nextest run --workspace
```

フェーズ1で足した検査`scripts/ci/check_workflow_tests.py`は、ワークフローと設定ファイルが上の規則に反していると失敗する。この検査が実際に失敗することは、規則に反する変更（以下、変異）を、作業ブランチの変更を写した一時的な作業ツリーに1つずつ入れ、次のコマンドの終了コードと出力を読んで確かめた。

```console
python3 scripts/ci/check_workflow_tests.py
```

時間の上限が実行を止めることは、作業ブランチから切った使い捨てのブランチ2本からmasterへのプルリクエスト（20番と21番）を開いて、CIで確かめた。プルリクエストはマージせずに閉じ、ブランチを削除した。
20番は、`.config/nextest.toml`の上限を`period = "2s"`、`terminate-after = 2`に縮め、子プロセス`sleep 600`を1つ起動して待ち続けるテストを1件足し、`rust`ジョブのテストの実行をその1件に絞ったものである。
21番は、`timeout-minutes: 1`を付けて`sleep 600`を実行するだけのジョブを1つ足したものである。

CIの所要時間は、キャッシュが効く実行では作業ブランチ`test-policy-enforcement`に対し、キャッシュが効かない実行では使い捨てのブランチ`test-policy-phase1-cold-probe`に対し、1回ごとに前の実行の完了を待ってから、次のコマンドを3回ずつ実行して測った。

```console
gh workflow run ci.yml --ref <ブランチ>
```

キャッシュが効かない側のブランチは、`.github/workflows/ci.yml`の`Swatinem/rust-cache@v2`に`prefix-key: cold-${{ github.run_id }}-${{ github.run_attempt }}`と`save-if: "false"`を足し、`astral-sh/setup-uv@v5`に`enable-cache: false`を足したものである。
所要時間は、GitHubが記録したジョブとステップの開始と終了の時刻の差である。テストごとの時間は、cargo-nextestがログに出した値である。

## エンジン

対象は、ブランチ`test-policy-enforcement`のコミット`3a24964f`（フェーズ1の実装）である。テストの集合の照合と手元の測定は、その実装をコミットする前の同じ内容の作業ツリーで行った。
対局はしていないので、対局に使う規則の組（規則セット）は関係しない。

## 環境

手元の確認には、作業用の計算機（Intel Core Ultra 7 265KF、20コア20スレッド）、rustc 1.100.0（`0ef1bc386` 2026-11-09）、およびcargo-nextest 0.9.152を使った。ビルドは6並列以下に抑え、`nice -n 19`の下で実行した。
CIの確認は、GitHubが提供する`ubuntu-latest`のランナー（ジョブを実行する計算機、論理CPUは4個）で行った。

## 結果

### テストの集合

3つの構成のすべてで、替える前に実行されていたテストとcargo-nextestが実行したテストの差は、双方向とも空だった。

| 構成 | 替える前のコマンド | 替える前の件数 | cargo-nextestの一覧 | cargo-nextestで成功 |
|---|---|---:|---:|---:|
| 既定のビルドのワークスペースの全体 | `cargo test --workspace --lib --bins --tests` | 2,140 | 2,140 | 2,140 |
| フィーチャ限定のテスト | `scripts/ci/run_feature_only_tests.sh`が求めた差集合 | 62 | 62 | 62 |
| `embedded-pst-search`のビルド | `cargo test -p minase --lib --features embedded-pst-search` | 1,157 | 1,157 | 1,157 |

doctestは、替える前の`cargo test --workspace`でも、替えた後の`cargo test --workspace --doc`でも、`minase`が16件、`minase-core`が17件、`minase-trainer`が0件で、すべて成功した。

### 手元の所要時間

作業用の計算機で`cargo nextest run --workspace`は27.89秒で終わり、最大常駐メモリは944,888 KiBだった。この値は1つのプロセスの最大であり、同時に動いたプロセスの合計ではない。
60秒の閾値を超えて`SLOW`と報告されたテストは、3つの構成のどれにもなかった。最も遅いテストは、ワークスペースの全体で12.5秒、フィーチャ限定のテストで5.4秒、`embedded-pst-search`のビルドで6.3秒だった。

### 検査の変異

変異のない状態では、検査とそのテスト11件が成功した。次の変異は、どれも終了コード1で、理由を挙げて失敗した。

| 変異 | 検査の出力 |
|---|---|
| `ci.yml`の`rust`ジョブの`timeout-minutes`を消す | `.github/workflows/ci.yml: job rust must set a positive timeout-minutes` |
| `ci.yml`のテストの実行を`cargo test --workspace`に戻す | `.github/workflows/ci.yml: cargo test --workspace: use cargo nextest run for non-doctest execution` |
| `run_feature_only_tests.sh`の実行の行だけを`cargo test`に戻す | `scripts/ci/run_feature_only_tests.sh: … use cargo nextest run for non-doctest execution`と`script does not run cargo nextest run` |
| `ci.yml`から「Run workspace tests」の段だけを消す | `.github/workflows/ci.yml: no step runs cargo nextest run --workspace` |
| `release.yml`から「Run feature-gated engine tests」の段だけを消す | `.github/workflows/release.yml: no step runs scripts/ci/run_feature_only_tests.sh` |
| `release.yml`からcargo-nextestでテストを実行する段をすべて消す | `.github/workflows/release.yml: no step runs cargo nextest run` |
| `.config/nextest.toml`の`terminate-after`を消す | `.config/nextest.toml: [profile.default] must set slow-timeout period = "60s" and terminate-after = 2` |
| 上限を既定でないプロファイル`[profile.ci]`へ移す | 同上 |

6つ目の変異は、検査の最初の版で確かめた。最初の版は、ワークフローのどこかに`cargo nextest run`が1つあれば通ったので、`ci.yml`から段を1つだけ消す変異を見逃した。そこで検査を強め、ワークフローごとに、ワークスペースの全体の実行とフィーチャ限定のテストの実行の両方を求めるようにした。4つ目と5つ目は、強めた後の検査が、欠けた実行を名指しして失敗することを示す。

### 時間の上限が実行を止めること

テスト1件ごとの上限は、プルリクエスト20番の`rust`ジョブ（実行の番号48288954190）で確かめた。
cargo-nextestは、足したテストを2秒で`SLOW`と報告し、4秒で打ち切りを始め、完全な名前`minase-core::nextest_timeout_probe nextest_timeout_terminates_sleep_child`を`TIMEOUT`と分類して、終了コード100で終わった。
打ち切りの後に、テストが起動した`sleep`のプロセスは残っていなかった。ジョブは41秒で失敗し、ジョブの上限の15分には達していない。
同じプルリクエストでは、上限を縮めた設定のために、`rust-features`ジョブでも4秒を超える既存のテスト1件が`TIMEOUT`になり、`python`ジョブでは検査が設定の値の違いを理由に失敗した。どちらも縮めた設定から予想される結果である。
手元でも、同じ差分で`TIMEOUT`の分類、終了コード100、および子プロセスが残らないことを確かめた。

ジョブの上限は、プルリクエスト21番（実行の番号48288962361）で確かめた。
足したジョブは開始から75秒後に取り消され、GitHubは理由として`The job has exceeded the maximum execution time of 1m0s`を記録した。ほかの4つのジョブは成功した。

### 切り替えた後のCIの所要時間

所要時間の単位は秒である。表の「実行の番号」は、GitHub Actionsがワークフローの実行ごとに振る識別番号である。
「ワークスペースのテスト」と「doctest」は`rust`ジョブの中のステップであり、「フィーチャ限定」と「埋め込みのPST」は`rust-features`ジョブの中のステップである。「埋め込みのPST」は、駒と升の組ごとの点数の表（PST）をエンジンに埋め込むフィーチャ`embedded-pst-search`のビルドのテストを指す。どのステップの時間もビルドを含む。

| キャッシュ | 実行の番号 | `rust` | ワークスペースのテスト | doctest | `rust-features` | フィーチャ限定 | 埋め込みのPST | `rust-wasm` | `python` |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 効く | 48289894079 | 283 | 218 | 25 | 262 | 151 | 96 | 34 | 22 |
| 効く | 48290742330 | 289 | 214 | 24 | 218 | 122 | 69 | 23 | 35 |
| 効く | 48291668786 | 272 | 217 | 25 | 205 | 123 | 73 | 14 | 30 |
| 効かない | 48288978739 | 344 | 269 | 27 | 240 | 147 | 81 | 24 | 30 |
| 効かない | 48290011992 | 254 | 197 | 19 | 288 | 180 | 98 | 36 | 32 |
| 効かない | 48290854236 | 312 | 240 | 26 | 228 | 144 | 77 | 24 | 24 |

cargo-nextestを導入するステップは、どの実行でも0〜1秒だった。
cargo-nextestが報告したテストの実行だけの時間（ビルドを除く）は、ワークスペースの全体の2,140件が60.2〜84.1秒、フィーチャ限定の62件が14.4〜23.0秒、`embedded-pst-search`のビルドの1,157件が22.9〜37.2秒だった。
6回の実行を通じて最も遅かったテストは、次のとおりである。`SLOW`と報告されたテストはなかった。

| 構成 | 最も遅いテスト | 時間（秒） |
|---|---|---:|
| ワークスペースの全体 | `minase::lishogi_import games_filter_in_specified_order_and_preserve_details_and_records` | 25.0 |
| フィーチャ限定のテスト | `minase search::alphabeta::tests::tuning::tuning_parameters_in_isolated_process` | 20.0 |
| `embedded-pst-search`のビルド | `minase search::alphabeta::tests::network::both_structures_search_all_bench_positions_to_depth_three` | 5.2 |

### リリースのワークフローのジョブの上限

リリースのワークフローのジョブ`verify-and-draft`は、フェーズ0で測っていないので、GitHub Actionsの記録にある過去7回の実行の所要時間を読んだ。成功した6回は417〜601秒、失敗した1回は413秒だった。

## 結論

cargo-nextestへ切り替えても、実行されるテストは3つの構成のすべてで変わらなかった。
テスト1件ごとの上限とジョブの上限は、どちらも実際に実行を止め、テスト1件ごとの上限は終わらないテストを完全な名前で報告した。
設計書の決め方（正常な実行の最大の所要時間の2倍を5分単位に切り上げる）を、切り替えた後の最大に当てはめると、`rust`は344秒から15分、`rust-features`は288秒から10分、`rust-wasm`は36秒から5分、`python`は35秒から5分になり、フェーズ0の測定から決めた初期の値と変わらない。リリースのジョブは、601秒から25分になる。
CIで最も遅かったテストは25.0秒であり、その2倍を1分単位に切り上げた値は60秒なので、テスト1件ごとの閾値の60秒と打ち切りの120秒も変えない。
