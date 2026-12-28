# マージの前の検証

## 目的

[テストが判断のある段を直接検査できるように本番コードの境界を整える設計書](../../plans/archived/test-audit-boundaries.md)のフェーズ1からフェーズ6までの変更を主ブランチ`master`へマージする候補を、その時点の`master`の先端と比べ、設計書の「検証」節の4つの手順がすべて成功するかを判定する。

用語と役割の呼び名は、[フェーズ1](test-audit-boundaries-phase1.md)から[フェーズ6](test-audit-boundaries-phase6.md)までの測定記録と同じである。

## コマンドライン

検証日は2026年12月28日（日本標準時）である。
特に断らない限り、コマンドは作業ツリー`data/worktrees/test-audit-boundaries`のルートで実行した。
乱数の種の指定はない。
同じ計算機でほかの計算が動いていたので、`nice -n 19`と、メモリの上限をかけるラッパーコマンド`compute`を付け、ビルドとテストの並列数を8に限った（`CARGO_BUILD_JOBS=8`、`NEXTEST_TEST_THREADS=8`）。

手順1として、[テスト運用の手引き](../../guides/testing-operations.md)が定める標準のマージ前の検査18コマンドと、文書の検査2コマンドを実行した。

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

手順2として、変更したファイルに対して同じ手引きが求める検査を実行した。
`crates/minase/src/protocol/usi.rs`の変更に対しては、オンライン対局サイトlishogiのBot用ブリッジのテストを実行した。

```console
python3 tools/lishogi-bot/tests/strict_run.py unit
cargo build --locked -p minase --bin minase
MINASE_BIN="$PWD/target/debug/minase" MINASE_TEST_NET="$PWD/crates/minase/nets/test-layer-stack.bin" \
  python3 tools/lishogi-bot/tests/strict_run.py integration
```

`scripts/loop/`の変更に対しては、6本のテストを作業機のPython 3.14.10とPython 3.11.15の両方で実行した。

```console
for py in python3 /home/stepney141/.local/share/uv/python/cpython-3.11-linux-x86_64-gnu/bin/python3.11; do
  for t in 1 2 3 5 6 7b; do "$py" scripts/loop/test_loop_phase$t.py; done
done
```

`crates/`と`tools/train/zero/`の変更に対しては、[開発用のコンテナ](../../guides/dev-container.md)の中で、AlphaZero型の学習の道具のテストを実行した。
コンテナには、`docker update --memory 14g --memory-swap 14g`でメモリの上限を付けた。

```console
tools/train/zero/sync-env.sh
(cd tools/train/zero && uv run --frozen python -m tests.strict_run)
```

手順3として、固定の局面を探索するコマンド`bench`の探索結果を、次のコマンドで直接照合した。

```console
python3 scripts/bench/check_bench_unchanged.py --direct \
  3af2383c3bdf3b46cfa25eff8cfd33f06c9a936c \
  295d817c52ee11f1709828a1bd6c83a33604ce2d
```

手順4として、主エージェントが、次のコマンドで得られる差分のうち本番コードの部分を読んだ。

```console
git diff 3af2383c3bdf3b46cfa25eff8cfd33f06c9a936c 295d817c52ee11f1709828a1bd6c83a33604ce2d -- crates scripts tools
```

## 対象

比較の基準は、`master`の先端のコミット`3af2383c3bdf3b46cfa25eff8cfd33f06c9a936c`である。
作業ブランチはこのコミットから切っており、手順1から手順4までを実行した時点でも、`master`の先端はこのコミットのままであった。
その後、マージの直前に`master`の先端が`b535278ff294ef9627326f6ba26eb94e2b450a09`へ進んだ。
そのため、新しい`master`を作業ブランチへ取り込んだ状態でも検証し直した（「結果」節の「`master`が進んだ後の再検証」の項）。

手順1から手順4までの対象としたマージする候補は、ブランチ`test-audit-boundaries`のコミット`295d817c52ee11f1709828a1bd6c83a33604ce2d`である。
ブランチには検証の後に、測定記録、設計判断の記録、教訓、手引きの改訂、および設計書の凍結を行う`docs`のコミットを積んだが、コード、テスト、およびRustのビルドの入力は`295d817c`から変わらない。

基準と候補の差分は76ファイルであり、そのうち`crates/`、`scripts/`、`tools/`、および`docs/measurements/alphazero-multi-gpu/`の下が74ファイル、残りの2ファイルが、着手のときに状態の欄を更新した本マイルストーンの設計書と`docs/ROADMAP.md`である。

## 環境

検証は作業機`whitebase`で実行した。
CPUは1ソケット、物理20コア、論理20コアのIntel Core Ultra 7 265KFであり、物理メモリは約30 GiBである。
Rustのツールチェーンには`rustc 1.101.0`とテストランナー`cargo-nextest 0.9.152`を用いた。
最小対応Rust版の検査では、`minase-core`に`rustc 1.88`、`minase`に`rustc 1.92`を用いた。
Pythonの処理系には、作業機の既定であるPython 3.14.10と、継続的インテグレーションの実行環境に揃えたPython 3.11.15を用いた。

同じ作業機では、minaseを無人で改善するループの実行`run-02`が`master`の作業ツリーから動いており、その評価の対局（探索のノード数で制限する対局、同時対局数4）が検証の間も続いた。
手順1と手順2の一部は、フェーズごとの変異の確認のためのビルドおよびテストと並行して実行したので、負荷平均は20から34であった。
どの検査も結果が負荷に依存しないので、判定には影響しない。

## 結果

### 手順1：標準のマージ前の検査

標準の18コマンドは、候補`295d817c`ですべて成功した。
`cargo nextest run --workspace`は2,743件を実行してすべて通り（39件は`#[ignore]`による除外）、`scripts/ci/run_feature_only_tests.sh`は68件を実行してすべて通った。
フィーチャの4つの構成で実行した、文書のコード例のテストも、すべて通った。
これらの検査が通ったことで、設計書が項目B01の確認として求める、`minase-core`がマージ前の検査の全構成でビルドできることも確かめられた。

文書の検査2コマンドは、本記録を含む`docs`のコミットを積んだ後の作業ツリーで実行し、どちらも成功した。

### 手順2：変更したファイルに対する検査

lishogiのBot用ブリッジのユニットテストと統合テスト、および`scripts/loop/`の6本のテスト（2つのPythonの版）は、すべて通った。
開発用のコンテナの中の`tests.strict_run`は、候補`295d817c`で391件を実行し、失敗、エラー、および飛ばしたテストはいずれも0件であった。

### 手順3：`bench`の探索結果

`bench`の探索結果は、基準`3af2383c`と候補`295d817c`で一致した。
照合は、αβ探索の深さ16、MCTSのノード数1、およびMCTSのノード数800（バッチの大きさ1と256）の4つの条件で行われた。

### 手順4：本番コードの差分の確認

主エージェントは、基準と候補の差分のうち、テストのファイルとテスト用の子モジュールを除いた本番コードの部分をすべて読み、差分が設計書の「項目」節の境界の変更に対応するものだけであることを確かめた。
入力に対する出力、副作用、診断の文言、および処理の順序を変える差分は見つからなかった。
確かめた点は次のとおりである。

- 探索（項目B02からB06）：反復の開始のフックは、本番では常に偽を返すクロージャが渡されていたので、除いても時計の確認は増減しない。的中の後の判定は、時間の上限、詰みによる早期の停止、期限だけの予算と検査済みの印、当て直しの順のままである。履歴の表の貸し出しは、2つの経路とも同じ表を同じ順で渡す。`PendingPath`の表示は、文字列だったときのデバッグの書式と同じ文字列になる。
- プロトコルと対局ハーネス（項目B08からB13）：詰み探索の期限の判定は、開始の時点、入力の照会の前後、および計算の後の4か所のままである。オプションの照合と集計のコマンドの各列挙子の表示は、着手の前の文言と一致し、入出力のエラーの種別と拒否の順序も変わらない。
- 教師データの生成（項目B14からB17）：間引きの引数の検査は、コマンドの先頭のままであり、検査の順序と文言も変わらない。置換表と履歴の表を消す処理は、探索を差し替える関数から実際の探索を呼ぶ側へ移ったが、対局の開始のときと、開始局面の候補の探索のたびに消すことは変わらない。要約の各行の書式と順序は変わらない。
- 学習器（項目B18からB23）：許容差の判定の式、計測の区間の取り方、期限を確かめる件数、および各列挙子の表示の文言は変わらない。これまで形式の誤りを表す列挙子に入っていた6つの原因を別の列挙子へ移したが、表示の文言は同じであり、本番コードに、形式の誤りの列挙子かどうかで分岐する箇所もないので、挙動は変わらない。
- `minase_zero`（項目B25）：14個の関数の名前の変更だけであり、関数の中身と呼ぶ順序は変わらない。
- 無人ループ（項目B27からB30）：除いた分岐は、本番が渡さない引数が与えられたときだけ通る側である。切り出した関数の比較の演算子と式は、置き換えの前と同じである。

本番コードの差分についての同じ判定は、フェーズごとの差分のレビューで、GPT系とGemini系の2つの分析役からも得ている。
挙動を変えていないことは、`bench`の探索結果のほかに、教師データの比較、固定の乱数の種を使う統合テスト、および学習の重みと損失の比較でも確かめており、その結果は、[フェーズ3](test-audit-boundaries-phase3.md)、[フェーズ4](test-audit-boundaries-phase4.md)、および[フェーズ5](test-audit-boundaries-phase5.md)の測定記録にある。

### `master`が進んだ後の再検証

手順1から手順4までを終えた後、マージの直前に、`master`の先端が`3af2383c`から`b535278ff294ef9627326f6ba26eb94e2b450a09`へ進んだ。
進んだ分は、別のブランチ`unattended-improvement-loop`のマージであり、変更は`scripts/vast/common/common.py`、`scripts/vast/common/test_common.py`、および`scripts/vast/zero/test_vast_zero.py`の3ファイルである。
本作業のブランチが変更したファイルとは重ならない。

作業ブランチへ`master`を取り込んだマージコミット`fb45409e82d8d951ff2bf8207b8792e8360bcf4e`を新しい候補とし、新しい基準`b535278f`と比べて検証し直した。
Rustのコードとビルドの入力は`295d817c`から変わらないので、Rustの検査は書式の検査とワークスペースのテストに絞った。
あわせて、`master`の変更が入った`scripts/vast/`のテスト、`scripts/loop/`のテスト、文書と規則の検査のスクリプト、および`bench`の照合を、次のコマンドで実行した。
`scripts/vast/common/common.py`を読む`tools/train/zero/`のテストも、開発用のコンテナの中で実行し直した。

```console
cargo fmt --all --check
cargo nextest run --workspace
python3 scripts/ci/check_doc_links.py
python3 scripts/ci/check_research_archive.py
python3 scripts/ci/check_workflow_tests.py
python3 scripts/ci/check_cfg_test.py
for py in python3 /home/stepney141/.local/share/uv/python/cpython-3.11-linux-x86_64-gnu/bin/python3.11; do
  "$py" scripts/vast/common/test_common.py
  "$py" scripts/vast/nnue/test_teacher_generation.py
  "$py" scripts/vast/nnue/test_generation_chain.py
  "$py" scripts/vast/spsa/test_spsa.py
  "$py" scripts/vast/zero/test_vast_zero.py
  for t in 1 2 3 5 6 7b; do "$py" scripts/loop/test_loop_phase$t.py; done
done
python3 scripts/bench/check_bench_unchanged.py --direct \
  b535278ff294ef9627326f6ba26eb94e2b450a09 \
  fb45409e82d8d951ff2bf8207b8792e8360bcf4e
```

書式の検査と、文書と規則の検査の4つのスクリプトは、すべて成功した。
`cargo nextest run --workspace`は2,743件を実行してすべて通り、`scripts/vast/`の5本と`scripts/loop/`の6本のテストは、Python 3.14.10とPython 3.11.15のどちらでもすべて通った。
開発用のコンテナの中で実行し直した`tests.strict_run`は、391件がすべて通った。
`bench`の探索結果は、基準`b535278f`と候補`fb45409e`で一致した。
基準と候補の差分のうち本番コードの部分は、手順4で読んだ差分と同じである。

## 結論

マージする候補`295d817c`では、設計書の「検証」節の4つの手順がすべて成功した。
`master`を取り込んだ後の候補`fb45409e`でも、実行し直した検査と`bench`の照合がすべて成功した。
