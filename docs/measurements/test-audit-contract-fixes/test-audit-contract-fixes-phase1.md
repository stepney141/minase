# 転送記録が読めないときの借用機の後始末と読み込み検査の修正（フェーズ1）

## 目的

[テストの棚卸し監査が見つけた契約違反を修正する設計書](../../plans/archived/test-audit-contract-fixes.md)のフェーズ1（項目C01）として、時間単位で借りるGPUつきの計算機を扱う処理の修正版を着手時点の主ブランチ`master`と比べ、回帰テストの検出力、マージ前の検査一式、および固定の局面を探索するコマンド`bench`の探索結果の一致によってフェーズ1の完了条件を満たすかを判定する。

本記録では、時間単位で借りるGPUつきの計算機を**借用機**、借用機との送受信の上限と累計を書き出すJSONファイル（`transfers.json`）を**転送記録**、借用機上の成果物を手元へ受信する処理を**回収**と呼ぶ。
借用機の課金を止める操作のうち、計算を止めて時間の課金だけを終え、保存領域の課金は残す操作を**停止**、借用機自体を返却してすべての課金を終える操作を**削除**と呼ぶ。

## コマンドライン

検証日は2026年12月26日（日本標準時）である。
すべてのコマンドは、リポジトリの作業ツリー`data/worktrees/test-audit-contract-fixes`のルートで実行した。

最初に、本番コードの修正を一時的に外すと項目C01の回帰テストが失敗し、修正を戻すと通過することを次の手順で確かめた。

```console
git checkout 38bb8ea5db2883ad8425c0aa86c6fbed5e9955ff -- scripts/vast/zero/rental.py scripts/vast/zero/zero_vast.py
python3 scripts/vast/zero/test_vast_zero.py
python3 scripts/loop/test_loop_phase5.py -k unreadable_transfer_journal
git checkout c36b3dea30fadad417a38fe71e498e4d42b059dc -- scripts/vast/zero/rental.py scripts/vast/zero/zero_vast.py
python3 scripts/vast/zero/test_vast_zero.py
python3 scripts/loop/test_loop_phase5.py
```

次に、[テスト運用の手引き](../../guides/testing-operations.md)が定める標準のマージ前の検査18コマンドと文書検査2コマンドを実行した。
Rustのビルドとテストを伴うコマンドは、メモリ上限をかけるラッパーコマンド`compute`のもとで順に実行した。

```console
cargo fmt --all --check
~/.cache/minase-clock-lint/bin/python scripts/ci/check_clock_exceptions.py
cargo nextest run --workspace
scripts/ci/run_feature_only_tests.sh
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -p minase-core
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -p minase
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -p minase --lib --no-default-features
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -p minase --lib --no-default-features --features embedded-pst-search
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -p minase --features embedded-pst-search,search-stats
cargo test --workspace --doc
cargo test --doc -p minase --no-default-features
cargo test --doc -p minase --no-default-features --features embedded-pst-search
cargo test --doc -p minase --features embedded-pst-search,search-stats
scripts/ci/check_msrv.sh minase-core
scripts/ci/check_msrv.sh minase
python3 scripts/ci/check_workflow_tests.py
python3 scripts/ci/check_engine_launches.py
python3 scripts/ci/check_cfg_test.py
python3 scripts/ci/check_doc_links.py
python3 scripts/ci/check_research_archive.py
```

続けて、変更範囲に対応する`scripts/vast/`のテスト5本と`scripts/loop/`のテスト6本を、手元の作業機に入っているPython 3.14.10とPython 3.11.15の両方で実行した。

```console
for py in python3 /home/stepney141/.local/share/uv/python/cpython-3.11-linux-x86_64-gnu/bin/python3.11; do
  "$py" scripts/vast/common/test_common.py
  "$py" scripts/vast/nnue/test_teacher_generation.py
  "$py" scripts/vast/nnue/test_generation_chain.py
  "$py" scripts/vast/spsa/test_spsa.py
  "$py" scripts/vast/zero/test_vast_zero.py
  "$py" scripts/loop/test_loop_phase1.py
  "$py" scripts/loop/test_loop_phase2.py
  "$py" scripts/loop/test_loop_phase3.py
  "$py" scripts/loop/test_loop_phase5.py
  "$py" scripts/loop/test_loop_phase6.py
  "$py" scripts/loop/test_loop_phase7b.py
done
```

最後に、コミット件名の種別による照合の省略を使わず（`--direct`）、基準と候補の2コミット間で`bench`の探索結果を直接照合し、あわせてテストを除く本番コードの差分を検査した。

```console
python3 scripts/bench/check_bench_unchanged.py --direct \
  38bb8ea5db2883ad8425c0aa86c6fbed5e9955ff \
  c36b3dea30fadad417a38fe71e498e4d42b059dc
git diff 38bb8ea5db2883ad8425c0aa86c6fbed5e9955ff..c36b3dea30fadad417a38fe71e498e4d42b059dc -- ':(exclude)*test_*'
```

単体テストと`bench`の照合は固定の入力と差し替えた外部境界だけを使うため、乱数のシードの指定はない。

## 対象

比較の基準は、着手時点の`master`の先端コミット`38bb8ea5db2883ad8425c0aa86c6fbed5e9955ff`である。
マージする候補のコードと回帰テストのコミットは、ブランチ`test-audit-contract-fixes`の`c36b3dea30fadad417a38fe71e498e4d42b059dc`である。
ブランチにはこの後に、本記録の追加ならびに設計書と開発ロードマップの状態更新だけを行う`docs`コミットを積むが、本番コード、テストコード、およびRustのビルド入力（`crates/`、`Cargo.toml`、`Cargo.lock`、`.cargo/config.toml`）は`c36b3dea30fadad417a38fe71e498e4d42b059dc`から変わらない。

本番コードの変更は次の2か所に限られる。

1. `scripts/vast/zero/rental.py`の`TransferJournal.load`と`scripts/vast/zero/zero_vast.py`の`TransferTracker`では、転送記録の4欄（`upload_bytes_cap`、`download_bytes_cap`、`uploaded`、`downloaded`）が過不足なく揃っていること、各欄の値が真偽値を除く0以上の整数であること、および送受信の累計がそれぞれの上限以下であることを検査するように改めた。
2. `scripts/vast/zero/rental.py`の`run_branch`では、強化学習のサイクル終了直後または後始末の時点で転送記録を読めなかった場合に回収を行わないように改めた。借用機上でジョブを始める前なら削除と予約上限（借りる前に確保した送受信枠の上限）での転送料の精算を行い、ジョブを始めた後なら既存の失敗理由や中断理由を保持したまま停止と通知だけを行って借用機と費用の予約を残す。

`scripts/loop/runner.py`の再開時の回収処理は、`TransferJournal.load`の検査強化によって既存の分岐のまま契約（設計書が定める振る舞い）を満たすことを確認したため変更していない。

## 環境

検証は作業機`whitebase`で実行した。
CPUは1ソケット、物理20コア、論理20コアのIntel Core Ultra 7 265KFであり、物理メモリは約30 GiB、スワップ領域は約35 GiBである。

Rustツールチェーンには`rustc 1.101.0`とテストランナー`cargo-nextest 0.9.152`を用いた。
最小対応Rust版（Minimum Supported Rust Version、以下MSRV）の検査では、`minase-core`に`rustc 1.88.0`、`minase`に`rustc 1.92.0`を用いた。
Pythonの処理系には、作業機の既定であるPython 3.14.10に加え、借用機および継続的インテグレーション（Continuous Integration、以下CI）の実行環境に揃えたPython 3.11.15を用いた。

検証の実行中、同じ計算機で並行して動いていた棋力測定や係数調整はなかった。
標準のマージ前の検査一式は`compute`によるメモリ制限のもとで既定の並列数で実行し、`check_bench_unchanged.py`内部のリリースビルドは同スクリプトの設定どおり`nice -n 19`かつ並列数6（`-j 6`）で実行した。

## 結果

### 項目C01の判定と回帰テストの失敗および通過の確認

項目C01の結果は「修正した」である。
[無人で改善するループの設計書](../../plans/archived/unattended-improvement-loop.md)の転送料の契約と、契約違反を修正する設計書の項目C01に基づき、`scripts/vast/zero/test_vast_zero.py`に5件の回帰テストを追加して既存の1件（旧名`test_corrupt_transfer_journal_uses_reserved_cost_even_if_notification_fails`）をジョブ開始後の契約に合わせて書き直し、`scripts/loop/test_loop_phase5.py`に費用の台帳で予約が保持されることと再開時の回収に関する4件の回帰テストを追加した。

本番コードを直す前の`38bb8ea5db2883ad8425c0aa86c6fbed5e9955ff`で、初回にまとめて作成した回帰テストを実行したところ、すべてのテストメソッドが検証文（期待値と実際の値を比べる文）の不一致または負の累計による台帳の例外で失敗することを観測した。
その後、差分レビューを受けて、既存の失敗理由や中断理由が転送記録の読み込み失敗で上書きされないことを確かめる5つのサブテストを追加した。
この追加分も、該当する本番修正を入れる前に実行し、5つすべてが検証文の不一致で失敗することを観測した。

完成した`c36b3dea30fadad417a38fe71e498e4d42b059dc`から本番コード2ファイルだけを着手前の`38bb8ea5db2883ad8425c0aa86c6fbed5e9955ff`に差し替えて実行すると、`test_vast_zero.py`はサブテストを含む34件のテストメソッドで失敗28件とエラー5件になり、`test_loop_phase5.py`の`-k unreadable_transfer_journal`は4件中4件が失敗した。
本番コード2ファイルを再び`c36b3dea30fadad417a38fe71e498e4d42b059dc`に戻すと、Python 3.14.10とPython 3.11.15の双方で`test_vast_zero.py`の全34件および`test_loop_phase5.py`の全27件が、失敗0件かつスキップ0件で通過した。

### 変異による検出力の確認

修正した本番コードの分岐に対し、仕様上の振る舞いを変える12種類の変異（テストの検出力を確かめるために一時的に入れる誤り）を主エージェントが1つずつ独立に入れて`test_vast_zero.py`を実行した結果を次の表に示す。

| 番号 | 対象ファイル | 入れた変異の内容 | 検出結果 |
|---|---|---|---|
| M1 | `rental.py` | `TransferJournal.load`から4欄のキー集合の完全一致検査を除く | 失敗として検出 |
| M2 | `zero_vast.py` | `type(value) is not int`を`not isinstance(value, int)`に緩めて真偽値を通す | 失敗として検出 |
| M3a | `zero_vast.py` | 非負検査`value < 0`を`value < -1`に緩めて`-1`を通す | 失敗として検出 |
| M3b | `zero_vast.py` | 非負検査`value < 0`を`value <= 0`に変えて境界値`0`を拒否する | 失敗として検出 |
| M4a | `zero_vast.py` | 上限比較`>`を`>=`に変えて上限ちょうどの累計を拒否する | 失敗として検出 |
| M4b | `zero_vast.py` | 受信累計の上限超過検査`self.downloaded > self.download_bytes_cap`を除く | 失敗として検出 |
| M5 | `rental.py` | 回収の条件から`journal_error is None`を外し、読み込み失敗時も回収へ進む | 失敗として検出 |
| M6 | `rental.py` | 削除の条件に`or journal_error is not None`を足し、ジョブ開始後も削除する | 失敗として検出 |
| M7 | `rental.py` | 読み込み失敗時の開始前削除で転送料を予約上限ではなく`0.0`で精算する | 失敗として検出 |
| M8 | `rental.py` | 読み込み失敗時の利用者への通知呼び出しを除く | 失敗として検出 |
| M9 | `rental.py` | サイクル終了直後の再読み込み失敗で`journal_error`の保持を省く | 失敗として検出 |
| M10 | `rental.py` | 後始末より前に記録されていた失敗理由や中断理由を`journal_message`で無条件に上書きする | 失敗として検出 |

12件の変異はすべてテストの失敗として検出され、生き残った変異は0件であった。
確認の後に、基準コミットとの差分が候補コミット`c36b3dea30fadad417a38fe71e498e4d42b059dc`のものと一致することを`git diff`で照合し、入れた変異がすべて取り除かれて元の修正コードに戻っていることを確かめた。

### マージ前の検査と検証4項目の結果

設計書の「検証」節が定める4項目の結果は次のとおりである。

1. 標準のマージ前の検査一式は全18コマンドが失敗0件で成功し、総経過時間は242秒であった。内訳は、`cargo fmt --all --check`に1秒、4構成のclippyと実時刻の取得を許可した時計例外124件を照合する`check_clock_exceptions.py`に41秒、理由つき除外37件を除いて実行対象2,595件を走らせる`cargo nextest run --workspace`に100秒、フィーチャ限定の66件を走らせる`run_feature_only_tests.sh`に37秒、5構成の`cargo doc`に計2秒、4構成のdoctest延べ76件に計17秒、`minase-core`の4構成を検査する`check_msrv.sh minase-core`に7秒、`minase`の7構成を検査する`check_msrv.sh minase`に36秒、およびCI静的検査3本に計1秒である。あわせて実行した`check_doc_links.py`と`check_research_archive.py`も成功した。
2. 変更範囲に対応するPythonテストでは、`scripts/vast/`の5ファイル計280件と`scripts/loop/`の6ファイル計144件を合わせた合計424件が、Python 3.14.10とPython 3.11.15の双方で失敗0件かつスキップ0件で通過した。総経過時間はPython 3.14.10が80秒、Python 3.11.15が75秒であった。ファイル別の件数は、`test_common.py`が26件、`test_teacher_generation.py`が45件、`test_generation_chain.py`が140件、`test_spsa.py`が35件、`test_vast_zero.py`が34件、`test_loop_phase1.py`が48件、`test_loop_phase2.py`が17件、`test_loop_phase3.py`が15件、`test_loop_phase5.py`が27件、`test_loop_phase6.py`が21件、および`test_loop_phase7b.py`が16件である。
3. `bench`の探索結果の比較では、`check_bench_unchanged.py --direct`が基準コミット`38bb8ea5db2883ad8425c0aa86c6fbed5e9955ff`のリリースバイナリをビルドし、深さ16のαβ探索と3条件のモンテカルロ木探索（1ノード、800ノードかつバッチ1、および800ノードかつバッチ256）の計4条件を実行した。そのうえで、候補コミット`c36b3dea30fadad417a38fe71e498e4d42b059dc`はRustのビルド入力が基準と同一であることを確認し、経過時間110秒、`search results match`で成功した。
4. 本番コードの差分の照合では、基準と候補の差分4ファイル（591行追加、28行削除）を確認した。本番コードの変更は2ファイルだけで、`scripts/vast/zero/rental.py`が25行追加と12行削除、`scripts/vast/zero/zero_vast.py`が8行追加であり、すべて設計書の項目C01の契約に対応する変更であった。なお、差分レビューでは、転送記録の4欄が単体では整合しているものの上限欄の値だけが費用の台帳の予約値（`rental["transfer"]`）より大きく書き換わっていた場合に、台帳と照合して拒否すべきかが論点になった。この照合は転送記録単体の4欄を検査する項目C01の明示仕様の外にあるため、設計書の項目に対応する変更だけを入れる本検証項目の規則に従い、今回の変更範囲には含めなかった。

## 結論

項目C01を修正し、修正前後での回帰テストの失敗と通過、12種類の変異による検出力の確認、および設計書の「検証」節が定める4項目の通過によってフェーズ1の完了条件をすべて満たしたため、本フェーズは利用者の許可を得て`master`へマージできると判定した。
