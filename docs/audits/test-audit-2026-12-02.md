# テストの棚卸し監査（2026年12月2日）

[テストの一般原則](https://github.com/stepney141/minase/blob/de5d9b58d2a583ac932eea057fdea30805911726/docs/guides/testing-general-principles.md)と[minaseのテストの手引き](../guides/testing-minase-rules.md)に照らして、Rustの全テスト2,124件とPythonのテスト959件を精査し、統合または削除できるテストと、方針に反するので書き直すべきテストを527件の候補に整理した。
候補のうち、テストを丸ごと削除するものは19件、複数のテストを1つへまとめる統合は92件、テストを残して重複したassertや入力だけを削る一部削除は108件、書き直しは308件である。
各候補には、対象のテストとその位置、根拠、保持先、削除によって失う検出力、推奨、および適用方法を記した。
保持先とは、削除や統合の後にその保証を引き継ぐ、残すほうのテストである。

監査の対象は2026年12月2日時点の`master`、コミット`0d955818`である。
範囲はワークスペースの3つのcrate（`minase-core`、`minase`、`minase-trainer`）の`#[test]`、`scripts/`と`tools/train/`のPythonのテスト、および`docs/`の測定記録と監査報告に同梱されたPythonのテストである。
別リポジトリを指すシンボリックリンク（`minase-gui`、`minase-lishogi-bot`、`minase-chushogi-wasm`、`minase-chushogi-ui`）、`target/`、および`data/`のworktreeは対象外とした。
精査はソースと規範文書を静的に突き合わせて行った。
範囲を12に分け、範囲ごとに前回の[2026年10月4日の監査](test-audit-2026-10-04.md)とその[適用結果](test-audit-2026-10-04/cleanup.md)を確かめた。
前回の監査で保持としたテストは、状況が変わった場合を除いて再び候補に挙げていない。
候補の適用結果は[適用の記録](test-audit-2026-12-02/cleanup.md)にある。

| 範囲 | テスト数 | 候補数 | 全一覧 |
|---|---:|---:|---|
| 合法手生成、利き、盤、駒、局面（`minase-core`） | 172 | 29 | [MG01〜MG29](test-audit-2026-12-02/movegen.md) |
| 対局進行、審判、規則コード、表記、直前局面（`minase-core`） | 180 | 30 | [GM01〜GM30](test-audit-2026-12-02/game.md) |
| αβ探索のうち、枝刈り、根局面の探索、negamax、静止探索、置換表、時間管理 | 278 | 56 | [AB01〜AB56](test-audit-2026-12-02/alphabeta-pruning.md) |
| αβ探索のうち、上記以外、静的交換評価（SEE）、評価値の補正、時間予算、3手詰め | 262 | 42 | [AC01〜AC42](test-audit-2026-12-02/alphabeta-other.md) |
| モンテカルロ木探索（MCTS） | 185 | 43 | [MC01〜MC43](test-audit-2026-12-02/mcts.md) |
| 通信プロトコルUSIとCECP、および関連する統合テスト | 225 | 44 | [PR01〜PR44](test-audit-2026-12-02/protocol.md) |
| 評価関数、推論、統計、診断 | 176 | 39 | [EV01〜EV39](test-audit-2026-12-02/eval-nn.md) |
| 対局ハーネス、サブコマンド`match run`と`match report`、係数調整SPSA、棋譜の形式 | 223 | 53 | [HN01〜HN53](test-audit-2026-12-02/harness.md) |
| 自己対局の生成、Lishogiの棋譜の取り込み | 112 | 39 | [SP01〜SP39](test-audit-2026-12-02/selfplay.md) |
| 学習器`minase-trainer` | 311 | 57 | [TR01〜TR57](test-audit-2026-12-02/trainer.md) |
| `scripts/`と`docs/`に同梱されたPythonのテスト | 573 | 45 | [PS01〜PS45](test-audit-2026-12-02/python-scripts.md) |
| `tools/train/`のPythonのテスト | 386 | 50 | [PT01〜PT50](test-audit-2026-12-02/python-tools.md) |
| 合計 | 3,083 | 527 | |

テスト数は、Rustではソース上の`#[test]`の数、Pythonでは`def test_`の数である。
Rustの合計は、ワークスペース全体を`rg -c '#\[test\]'`で数えた2,124件と一致する。
1つの候補が削除と書き直しのように複数の変更を含む場合は、主な分類1つに数えた。

## 削除の判断の基準と前提

削除の対象にしたテストは、機能が削除されて陳腐化したもの、検証内容が他のテストと重なるもの、および守るべき挙動を持たないものに限った。
重複とした候補では、保持先のテストを読み、同じ分岐を同等以上の強さで検証していることを確かめた。
実行時間と「最近落ちていない」ことは、削除の理由にしていない。

`cargo test`では、自crateを指す開発依存（`crates/minase/Cargo.toml:70-76`、`crates/minase-core/Cargo.toml:28-35`）によってフィーチャ`invariants`が常に有効になり、着手と取消しのたびに`Position::validate`と、Zobristハッシュを計算し直しての照合が走る。
この検査の直後に置いた同じ照合の明示的なassertは重複として扱った。
一方、局面が内部で整合していることと、取消しの後に元の局面へ戻ったことは別の保証なので、局面の復元を比べるassertは削除の対象にしていない。

## 先に直すべき問題

次のテストは、通っていても名前が示す挙動を守っていない、または本来の検査に到達していない。

| 対象 | 問題 | 候補 |
|---|---|---|
| `docs/measurements/alphazero-rl-2/alphazero-rl-2-routine-scripts/test_scripts.py`の`OutputTests`9件 | 照合スクリプト`check_outputs.py`が`--nn-cp-per-logit`を必須にした後、テストの共通の準備が追随せず、9件とも引数の解析で`SystemExit`になる。 | PS01、PS02 |
| `crates/minase/tests/match_runner.rs:158` `minase_cecp_match_is_failure_free_and_matches_usi` | 標準出力に出る共通の開始手順と勝敗だけを比べており、開始手順の後に別の合法手を指しても通る。 | HN01 |
| `crates/minase/tests/match_runner.rs:180` `resume_fills_the_lowest_gap_and_preserves_later_records` | 必須の統計行を`Option`同士で比べるので、両方の出力から行が消えると`None == None`で通る。 | HN02 |
| `minase-trainer`の`cuda_sources_compile_or_report_missing_nvrtc` 2件 | CUDAの実行時コンパイラNVRTCによるコンパイルの成功と、NVRTCがないことを示す`CompilerUnavailable`の両方を無条件に受け入れる。NVRTCのある環境でも、常に後者を返す退行を検出しない。 | TR05 |
| `crates/minase/src/search/alphabeta/tests/pruning.rs:2520` `reverse_futility_exclusions_search_children` | テストの表の深さ19の行が、詰み探索で使う上限5で枝刈りを止めており、通常の上限18を検証していない。 | AB01 |
| `tools/train/zero/tests/`の347件 | 手引きに標準コマンドはあるが（`docs/guides/dev-container.md:101-108`）、CIとマージ前の検査に入っていない。CIがすべて成功しても、この347件については何も分からない。 | PT01〜PT50の一覧の範囲全体の所見 |
| `tools/train/zero/tests/test_net.py:145` `onnx_policy_matches_rounded_forward_logits` | PythonのONNX Runtimeが環境になければ推論の検査を丸ごと飛ばし、`pyproject.toml`と`uv.lock`にその依存がない。 | PT01 |

## 統合・削除できるテスト

テストを丸ごと削除する候補は次の19件である。
保持先と根拠は各範囲の一覧にある。

| 分類 | 候補 |
|---|---|
| 他のテストとの重複 | AB24、AB28、AB41、AC01、AC06、GM03、GM04、GM05、MC18、PR26、PS02、PT32、PT35 |
| 前の層（ユニットテスト）で検証済みの統合テスト | HN46（該当する事例のみ）、PR01、PR02、PR03、PR04、TR19 |

統合92件と一部削除108件は、同じ準備と同じ分岐を複数のテストが繰り返しているもの、`invariants`が自動で行う照合の繰り返し、旧実装との比較、および統合テストのうちユニットテストで検証済みの入力の組合せである。
統合では、元のテストに固有のケースやassertを保持先へ移すことを条件にした。
規則の条文に対応するテストは、同じ条文の同じ分岐を同じ強さで二重に守っている場合に限って統合の対象にした。

## 書き直しの主な類型

書き直しの候補308件の多くは、次の類型に当たる。

- 期待値を実装と同じ関数や式から求めており、実装の誤りに期待値が連動する。規則コードの文字列との往復（GM15）、USIで「じっと」を表す着手の補完する升（GM16）、補正の重み付き和（AC18）などである。
- `is_err()`、非空、`Option`同士の比較のような弱い検証で、テスト名が想定する誤りを実装に入れても通る。
- 調整済みの係数や学習済みの重みに依存した値を期待値にしているか、反対に、係数が0なので検証したい項が効いていない。
- 実時間の経過や時計を読んだ回数に依存しており、負荷で落ちるか、正しくない実装でも通る。
- 公開関数で検証できるのに、内部の補助関数や、本番の型に`#[cfg(test)]`で付けたメソッドを直接検証している。

## 前回の監査の判断を変えた候補

前回の監査で保持としたテストのうち、次の5件は状況が変わったので再び候補に挙げた。
S06とS10は前回の監査の候補の番号である。

| 候補 | 前回の判断 | 変わった点 |
|---|---|---|
| GM02 | 仮想着手を含む11手の唯一の検査として保持した。 | 同じ条件を`Game::play`で作り、公開APIを通して検証するテストが加わった。 |
| PR01 | 入出力のログの統合テストとして保持した。 | 同じ入力の分岐を区別するユニットテストと、実際のログの代表事例ができた。 |
| AC05 | テストに置いた指し手の順序の参照実装との照合が、置換表の捕獲手を含むか不明として保持した（S06）。 | 捕獲と静かな手を別々に選んで照合するテストが加わった。 |
| AC22 | 持ち越した履歴を探索が読むことを確かめる唯一のテストとして保持した。 | 現在のテストは、探索を始める前に停止した探索器の集まりから表を手で組み立てており、持ち越しの経路を通らない。 |
| AC24 | 先読み中の反復を管理する本番の処理を通る唯一の検査なので、許容幅を緩めて保持した（S10）。 | テストが`ponder_iteration`を直接代入しており、本番の代入を外しても通る。 |

## 候補の間の依存

範囲をまたいで保持先を指す候補は、まとめて適用する必要がある。

- AC03は、`corrected_static_eval`の飽和の検査を、AB範囲の`pruning.rs:2924`の表へ移す。表への2行の追加はAB範囲の作業になる。
- PR05は、廃止した起動引数を拒否する検査を`crates/minase/src/bin/minase/main.rs`のテストへ移す。このファイルは対局ハーネスの範囲（HN）にも属する。
- HN21とHN51は、移設先が自己対局の範囲（SP）の`zero_selfplay/tests.rs`と、評価関数、推論、統計、診断の範囲（EV）の`training/records.rs`にある。

## 検証の方法

監査は静的な照合で行い、テストの実行と、実装へ意図的に誤りを入れてテストが失敗するかを確かめる変異の検査はしていない。
例外として、PS01で指摘した問題は`python3 docs/measurements/alphazero-rl-2/alphazero-rl-2-routine-scripts/test_scripts.py`を実行して確かめ、14件中9件が`SystemExit: 2`のエラーになった。
PS02はPS01と同じファイルの2件の統合であり、実行による確認はPS01と共通である。
各候補の「この誤りでも通る」という記述は、コードから導いた反例である。
