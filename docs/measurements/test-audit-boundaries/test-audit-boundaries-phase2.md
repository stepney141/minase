# プロトコルと対局ハーネスの7項目の境界の整理の検証（フェーズ2）

## 目的

[テストが判断のある段を直接検査できるように本番コードの境界を整える設計書](../../plans/archived/test-audit-boundaries.md)のフェーズ2（項目B07からB13）として、エンジンと対局ソフトの通信（`crates/minase/src/protocol/`）、2つのエンジンを対局させる対局ハーネス（`crates/minase/src/harness/`）、および測定と集計のコマンド（`minase match run`と`minase match report`）の変更をフェーズの開始のコミットと比べ、書き直したテストが設計書の挙げる変異を検出するか、および固定の局面を探索するコマンド`bench`の探索結果が一致するかを判定する。
あわせて、設計書が項目B12に求める、集計のコマンドが対象を拒否する箇所の一覧を記録する。

本記録では、テストが働くことを確かめるために本番コードへ一時的に入れる誤りを**変異**と呼ぶ。
**USI**と**CECP**は、エンジンと対局ソフトが行単位の文字列で通信する規約である。
**GSPRT**は、候補と基準の対局の結果から採否を逐次に判定する検定であり、対数尤度比はその統計量である。
作業の役割の呼び名（主エージェント、実装役、および差分のレビューを行う分析役）は、設計書の「前提の知識」節と「実装フェーズ」節に従う。

## コマンドライン

検証日は2026年12月28日（日本標準時）である。
特に断らない限り、コマンドは作業ツリー`data/worktrees/test-audit-boundaries`のルートで実行した。
乱数の種の指定はない。
`cargo`のコマンドには`nice -n 19`と、メモリの上限をかけるラッパーコマンド`compute`を付けた。

フェーズの変更に関わるテストは、次のコマンドで実行した。

```console
cargo fmt --all --check
cargo nextest run -p minase -j 8 --status-level fail
```

`bench`の探索結果は、次のコマンドで直接照合した。

```console
python3 scripts/bench/check_bench_unchanged.py --direct \
  57d6cf183f2d657c55857c3ea3d6bceef2bd55f0 \
  6cb47d3b16e63562285b57407afa29882915798e
```

変異は、対象のコミットを`git worktree add --detach`で`/tmp`の下へ取り出した別の作業ツリーに1つずつ入れ、ビルドの出力先を`CARGO_TARGET_DIR`で`/tmp`の下へ向けて、次の形のコマンドで確かめた。

```console
cargo nextest run -p minase -j 6 --no-fail-fast \
  --config 'profile.dev.package.minase.opt-level=0' \
  --lib -E 'test(/<対象のモジュールの正規表現>/)'    # match_runnerとmatch_reportは --bin minase
```

## 対象

フェーズの開始のコミットは`57d6cf183f2d657c55857c3ea3d6bceef2bd55f0`であり、フェーズの終わりのコミットは`68cf30ed14f97fc701b824da0a42f3d55a1e5ef4`である。

| コミット | 項目 | 変更 |
|---|---|---|
| `6cb47d3b` | B07からB13 | 項目B08からB13の本番コードの境界を整え、項目B07からB13のテストを書き直した。 |
| `68cf30ed` | B08、B10、B11、B12 | 差分のレビューの指摘を受けて、テストを強めた。本番コードは変えていない。 |

`6cb47d3b`の本番コードの変更は次の6つであり、項目B07は本番コードを変えていない。

- B08：詰み探索の時間の上限の判定を、時計、停止の印、上限、入力の照会、および計算のクロージャを受け取る`with_mate_deadline`（`protocol/usi/mate.rs`）へ切り出した。探索器の構築の失敗は、これまでどおり期限の判定より先に返る。
- B09：CECPの`memory`の引数の解析と、1 MiB以上65,536 MiB以下という範囲の検査を、`parse_memory`（`protocol/cecp.rs`）へ切り出した。
- B10：USIのエンジンが宣言するオプションと指定の値の照合の失敗を、`UsiOptionError`と10個の列挙子を持つ`UsiOptionRejection`で表し、接続済みのエンジンを受け取って照合と初期化を行う`probe_usi_defaults`を、子プロセスの起動から分けた（`harness/engine/probe.rs`）。
- B11：逐次の統計の行の出力先を、`integrate_pair_statistics`（`match_runner/summary.rs`）の引数にした。本番の2つの呼び出し元は標準出力を渡す。
- B12：集計のコマンドの拒否の原因を、35個の列挙子を持つ`ReportError`（`match_report/report.rs`）で表した。文言へ変えるのは、コマンドが標準エラー出力へ書くときだけである。
- B13：測定の環境が前回の起動から変わったかを返す`invocation_changed`（`harness/environment.rs`）を、通知の出力から分けた。

切り出した関数と型は、どれも非公開か、親のモジュールに限った可視性であり、crateの外から使える項目は変えていない。
診断の文言、入出力のエラーの種別、および検査の順序も変えていない。

## 環境

検証は作業機`whitebase`で実行した。
CPUは1ソケット、物理20コア、論理20コアのIntel Core Ultra 7 265KFであり、物理メモリは約30 GiBである。
Rustのツールチェーンには`rustc 1.101.0`とテストランナー`cargo-nextest 0.9.152`を用いた。

同じ作業機では、minaseを無人で改善するループの実行`run-02`の評価の対局（探索のノード数で制限する対局、同時対局数4）と、本作業のほかのフェーズのビルドとテストが並行して動いていた。
本フェーズが判定する変異の検出と`bench`の探索結果の一致は、作業機の負荷に依存しない。
ただし、変異の確認では、最適化を切ったビルドと負荷が重なり、変異と関係のないテスト1件（`rejected_openings_resume_and_concurrency_preserve_bytes_and_statistics`）が、テスト1件ごとの時間の上限である120秒で打ち切られた。
この打ち切りは検出に数えていない。

## 結果

### 変異による検出力の確認

設計書が挙げる11個の変異は、テストを強めた後の状態で確かめ直すために、フェーズ1から4までの変更を含むコミット`7c6828bd`のコードへ、実装とは別に起動したエージェントが主エージェントの指示で一時的に入れ、すべてテストの検証文の不一致で検出された。
`7c6828bd`のうち本フェーズが変更したファイルは、フェーズの終わりのコミット`68cf30ed`と同じ内容である。

| 項目 | 入れた変異 | 失敗したテスト |
|---|---|---|
| B07 | 設定の値を変えて内容も消すが、置換表の実際の容量を元のままにする | `hash_rejects_invalid_sizes_and_resizes_without_changing_the_game`ほか2件 |
| B08 | 開始の時点の期限の判定を除く | `deadline_sets_stop_before_computation_at_the_limit` |
| B08 | 計算の後の期限の判定を除く | `deadline_rechecks_after_computation_without_a_poll` |
| B09 | 上限を65,535にする | `memory_parses_only_sizes_from_one_through_65536` |
| B09 | 0を受理する | `memory_parses_only_sizes_from_one_through_65536`、`memory_rejects_invalid_values_without_changing_capacity` |
| B10 | 重複した宣言の検査を除く | `usi_declaration_names_are_exact_and_unique` |
| B10 | 範囲の外の指定の値を受理する | `usi_declaration_values_are_validated_by_type`、`probe_does_not_initialize_after_invalid_options` |
| B11 | 有効なペアを取り込む前の集計を出す | `statistics_show_updated_counts_only_for_valid_gsprt_pairs` |
| B12 | 時間制御の不一致をモードの不一致として返す | `report_rejects_movetime_and_fixed_limits` |
| B13 | 実行ファイルの識別だけの変化を無視する | `invocation_changes_when_runner_hash_or_cpu_changes` |
| B13 | CPUだけの変化を無視する | `invocation_changes_when_runner_hash_or_cpu_changes` |

設計書が挙げる変異のほかに、実装役が切り出した処理の主な分岐について次の変異を入れ、すべて検出を報告した。

| 項目 | 入れた変異 | 失敗したテスト |
|---|---|---|
| B08 | 入力の照会の前の期限の判定を除く | `deadline_checks_both_sides_of_host_poll` |
| B08 | 入力の照会の後の期限の判定を除く | `deadline_checks_both_sides_of_host_poll` |
| B08 | `MateRequest::solve`が時間の上限を渡さない | `mate_request_preserves_table_failure_before_expired_deadline` |
| B09 | 上限を65,537にする | `memory_parses_only_sizes_from_one_through_65536` |
| B10 | 範囲の宣言の下限と上限の順序の判定を反転する | `unusable_usi_declarations_reject_requested_values` |
| B10 | 選択肢の型の判定を反転する | `usi_declaration_values_are_validated_by_type` |
| B10 | 真偽の型が`True`を受理する | `usi_declaration_values_are_validated_by_type` |
| B10 | 初期化から得た評価ネットの識別の値を捨てる | `usi_resource_probe_parses_exact_spin_option_defaults` |
| B10 | 照合の拒否を、別の入出力のエラーの種別で返す | `probe_does_not_initialize_after_invalid_options` |
| B11 | 固定の局数の測定でも逐次の行を出す | `statistics_show_updated_counts_only_for_valid_gsprt_pairs` |
| B11 | 破棄されたペアでも逐次の行を出す | `statistics_show_updated_counts_only_for_valid_gsprt_pairs` |

### 差分のレビューを受けた追加の修正

差分のレビューは、GPT系とGemini系の2つの分析役に同じ差分を渡して行った。
2つの分析役は、本番コードに挙動を変える差分はないと判定し、テストの検出力について次の5点を指摘した。
5点とも採り、コミット`68cf30ed`でテストを強めた。

- B10とB12：原因を列挙子で検査する形へ移したので、表示の実装が別の原因の文言を返す誤りを見つけるテストがなくなっていた。着手の前のコードの診断の文言を期待値として、`UsiOptionRejection`の10個の列挙子と`ReportError`の35個の列挙子の表示を、表の形で1つずつ検査するテストを足した。
- B12：必須の欄の欠落のテストが、欠けた欄の名前を確かめなくなっていた。保持している元のエラーが対象の欄の名前を示すことを確かめるようにした。
- B08：入力の照会を渡さない場合に、計算の途中で期限を確かめる経路の事例と、期限に達しないまま計算を終える事例がなかった。両方を足した。
- B08：USIの入力を現在のスレッドで処理する経路（`protocol/usi/local/`）のテストの後半が、時計を読むたびに時刻を進める補助に頼っていた。計算の後の再判定は切り出した関数で直接検査するようになったので、この補助を除き、開始の時点で期限に達している代表例を残した。
- B11：対称な仮説と中央の区分の1ペアでは、取り込みの前後で対数尤度比も判定も変わらないので、取り込む前の値を出す誤りを区別できなかった。3ペア目で判定が保留から採用へ変わる入力にし、行の全体を期待値と比べるようにした。期待する対数尤度比`0.0461213991`は、本番の関数を使わない十進の計算で求めた。

追加の後に、実装役が次の変異を入れ、すべて検出を報告した。

| 入れた変異 | 失敗したテスト |
|---|---|
| 入力の照会がないときは、期限を確かめる照会を計算へ渡さない | `deadline_polls_during_computation_without_a_host_callback` |
| 計算の後に、常に期限切れを返す | `deadline_does_not_stop_early_or_unbounded_computation` |
| B10の未宣言と重複の診断の文言を入れ替える | `usi_option_rejections_preserve_probe_diagnostics` |
| B12の欠けた欄を、常に別の欄として報告する | `report_rejects_missing_required_engine_fields` |
| B12のモードの不一致と時間制御の不一致の診断の文言を入れ替える | `report_errors_preserve_calibration_diagnostics` |
| 対数尤度比の値を出力しない | `statistics_show_updated_counts_only_for_valid_gsprt_pairs` |
| 取り込む前の度数で対数尤度比を出す | `statistics_show_updated_counts_only_for_valid_gsprt_pairs` |
| 更新の前の判定を出す | `statistics_show_updated_counts_only_for_valid_gsprt_pairs` |

分析役の1つは、詰み探索の期限のテストが、探索の側にある共有の手動の時計を使わずに、テスト用の子モジュールに最小の時計を置いていることも指摘した。
共有の手動の時計は探索のモジュールの中に限った可視性であり、使うには本番コードの可視性を広げる必要があるので、この指摘は採っていない。

### テストを削った項目の検出力

項目B10と項目B09では、重い資源を使うテストを軽い形へ替えるか絞るかしたが、替える前に確かめていた内容は引き続き検査している。
項目B10では、接続を通す2つのテストが使っていたPythonの子プロセスとログのファイルを、台本どおりに応答する既存のテスト用の接続に替えた。
替える前のテストが確かめていた、成功のときに初期化まで進むことと、拒否のときに何も送らないことは、替えた後も検査している。
項目B09では、実際の置換表を確保して拒否を確かめる事例を、0の1例に絞り、残りの値は切り出した解析の関数`parse_memory`で検査している。

### 項目B12の拒否の箇所の一覧

次の表は、着手の前の`crates/minase/src/bin/minase/match_report/`の拒否の箇所と、割り当てた列挙子である。
行の番号は着手の前のファイルのものであり、`{…}`は実行のときに入る値である。
表は、同じ列挙子に当たる複数の箇所（`Io`の5か所と`CpuTimeOverflow`の2か所）をまとめて、40か所を35行（35個の列挙子）で示している。
40か所のすべてに列挙子を割り当てたので、漏れはないと判定した。

| 着手の前の箇所 | 着手の前の診断 | 列挙子 |
|---|---|---|
| `report.rs:185,279,280,295`、`run_dir.rs:120` | 元の入出力のエラーの文言 | `Io` |
| `report.rs:186–190` | `run directory is still active: {error}` | `ActiveDirectory` |
| `report.rs:197–203` | `match_report requires format version {FORMAT_VERSION}, found {found}` | `FormatVersion` |
| `report.rs:207–212` | `invalid calibration manifest: {error}` | `InvalidManifest` |
| `report.rs:226–229` | `calibration manifest is missing {pointer}` | `MissingManifestField` |
| `report.rs:233–236` | `calibration report requires fixed-pair Elo mode` | `ModeMismatch` |
| `report.rs:241–244` | `calibration report requires equal time controls for both engines` | `TimeControlMismatch` |
| `report.rs:250` | `candidate limit is missing` | `MissingCandidateLimit` |
| `report.rs:255` | `baseline limit is missing` | `MissingBaselineLimit` |
| `report.rs:259` | `manifest must be an object` | `ManifestNotObject` |
| `report.rs:263` | 元の直列化のエラーの文言 | `SerializeCpu` |
| `report.rs:267–270` | `an interrupted or active run cannot calibrate throughput` | `IncompleteRun` |
| `report.rs:273–276` | `active wall time is zero` | `ZeroWallTime` |
| `report.rs:281–283` | `pair filename is not UTF-8` | `NonUtf8PairFilename` |
| `report.rs:301–304` | `unexpected entry in pair record directory: {name}` | `UnexpectedPairEntry` |
| `report.rs:309–312` | `run contains no pair records` | `NoPairRecords` |
| `report.rs:326–329` | `pair records are not continuous at {expected_number}` | `MissingPairNumber` |
| `report.rs:333–339` | `pair filename {file_number} contains record {record_number}` | `PairNumberMismatch` |
| `report.rs:343–346` | `pair {file_number} does not swap candidate colors` | `UnswappedCandidateColors` |
| `report.rs:352–355` | `pair {file_number} category contradicts its game results` | `PairCategoryMismatch` |
| `report.rs:358–360` | `pair category is outside 0..=4` | `PairCategoryOutOfRange` |
| `report.rs:378–380,423` | `total CPU time overflow` | `CpuTimeOverflow` |
| `report.rs:394–396` | `game peak RSS overflow` | `GameRssOverflow` |
| `report.rs:415–418` | `run has no valid pairs` | `NoValidPairs` |
| `report.rs:425–428` | `total CPU time is zero` | `ZeroCpuTime` |
| `report.rs:447–450` | `pair score variance is zero` | `ZeroPairVariance` |
| `report.rs:471–473` | `physical core count is missing` | `MissingPhysicalCores` |
| `report.rs:474–479` | `physical memory size is missing` | `MissingPhysicalMemory` |
| `report.rs:481` | `concurrency does not fit u64` | `ConcurrencyOutOfRange` |
| `report.rs:484–486` | `concurrent RSS overflow` | `ConcurrentRssOverflow` |
| `report.rs:491–496` | `thread count does not fit usize` | `ThreadCountOutOfRange` |
| `report.rs:497–499` | `search core count overflow` | `SearchCoreCountOverflow` |
| `run_dir.rs:98–100` | `invocations must not be empty` | `EmptyInvocations` |
| `run_dir.rs:101–105` | `measurement machines differ across invocations` | `MixedMachines` |
| `run_dir.rs:121–126` | `invalid JSON in {path}: {error}` | `InvalidJson` |

主エージェントは、`report.rs`と`run_dir.rs`の差分を読み、各列挙子の表示が着手の前の文言と一致することと、拒否の順序が変わっていないことを確かめた。

### 挙動を変えていないことの確認

`bench`の探索結果は、フェーズの開始のコミット`57d6cf18`と、本番コードの変更を終えたコミット`6cb47d3b`で一致した。
フェーズの終わりのコミット`68cf30ed`は、`6cb47d3b`にテストだけの変更を加えたものである。

### テスト

`cargo fmt --all --check`は成功した。
`cargo nextest run -p minase`は、フェーズ3の実装が同じ作業ツリーで並行して進んでいたので、フェーズ3の変更を含む状態で実行し、本フェーズのテストを含む1,965件がすべて通った（1件は`#[ignore]`による除外）。
フェーズの終わりのコミットを含むマージの候補での結果は、[マージの前の検証の記録](test-audit-boundaries-merge.md)にある。

## 結論

フェーズ2は、項目B07からB13のそれぞれの変異の検出と、`bench`の探索結果の一致によって、設計書のフェーズの完了の条件を満たした。
