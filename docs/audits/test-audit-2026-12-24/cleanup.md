# テスト監査の候補の適用記録（2026年12月24日）

[監査報告](../test-audit-2026-12-24.md)の候補について、両分析者の反証と裁定に従って適用するかを判断し、テストのコードだけで完結するものを適用した。
作業は2026年12月24日に、監査と同じ29の範囲ごとに進めた（以下の表の一部は、これを12のまとまりに集計している）。
各候補では、適用の前に報告の前提をコードで確かめた。
前提とは、保持先（削除や統合の後に保証を引き継ぐ、残すほうのテスト）が実在して同じ分岐を同等以上に検証していること、および報告が挙げた反例が現在のコードで成り立つことである。
変更したのはテストのコードとテスト支援のコードの220ファイルであり、本番コードは変更していない。
変更したRustのファイルについては、テスト用の子モジュールの外に差分がないことを機械的に確かめた。

テストのコードで完結しない書き直しは適用せず、設計が要る残件とした。
仕様から導いたテストが現行の実装で失敗した場合は、テストを実装に合わせず、追加した検証を取り消して本番コードの疑いとして記録した。

## 件数の変化

次の表は、範囲ごとのテスト数と、名前が消えたテスト関数および新しい名前のテスト関数の数である。
名前が消えたテストには、削除と統合のほかに、改名と分割で元の名前がなくなったものを含む。

| 範囲 | テスト数（前→後） | 名前が消えたテスト | 新しい名前のテスト |
|---|---:|---:|---:|
| 合法手生成、利き、盤、駒、局面、表記（`minase-core`） | 257→255 | 9 | 7 |
| 対局進行、審判、直前局面（`minase-core`） | 156→155 | 3 | 2 |
| αβ探索と探索の共通部 | 522→524 | 18 | 20 |
| 詰み探索 | 331→324 | 23 | 16 |
| モンテカルロ木探索（MCTS）とニューラルネットワークの推論 | 238→242 | 8 | 12 |
| 通信プロトコルUSIとCECP、実行ファイルの入口 | 295→302 | 24 | 31 |
| 評価関数、統計の式、診断 | 138→143 | 3 | 8 |
| 対局ハーネス、`match run`、`match report`、係数調整SPSA | 209→214 | 5 | 10 |
| 自己対局の生成、Lishogiの棋譜の取り込み、教師データの記録形式 | 178→183 | 4 | 9 |
| 学習器`minase-trainer` | 387→389 | 11 | 13 |
| `scripts/`と`tools/lishogi-bot/`のPythonのテスト | 549→641 | 36 | 128 |
| `tools/train/`のPythonのテスト | 385→391 | 7 | 13 |
| 合計 | 3,645→3,763 | 151 | 269 |

Rustは2,711件から2,731件、Pythonは934件から1,032件になった。
Pythonのテストの増加の大半は`scripts/loop/`の68件が124件になったことによる。
この範囲では、1つのテストがまとめていた開始の拒否、中断、再開、および延長を、それぞれ独立したテストへ分けた。

## 合意に至らなかった候補と見送った候補

次の候補は、確かめた前提が成り立たなかったか、両分析者の間で合意に至らなかったために、適用しなかった。
削除と統合は、一方の分析者が保持先で代替できない検出力を根拠つきで示した場合には適用していない。

| 範囲 | 候補 | 理由 |
|---|---|---|
| MG1 | B MG1-04、分析者B MG1-05、分析者A MG1-09の拡張部分 | 分析者Bが撤回し、裁定でも統合しないこととした。角鷹の前方（第11条第1項）と飛鷲の前斜め（同第2項）を独立の事例として残した。 |
| MG1 | B MG1-06 | 裁定どおり保持した。保持先の`article_8_gives_check_matches_post_move_legal_capture_reference`が呼ぶ`sampled_random_positions`は別の固定シードで4手ごとの局面を採るため、シード41・79の各対局で毎手調べる対象の標本を包含しない。 |
| GM | B GM-01 | 設計書の審判の可逆進行の段（`docs/plans/archived/mate-search-shortest-scaling.md:394`）は着手直後と取消し後を別に確かめると定める。 |
| GM | B GM-02 | `crates/minase-core/src/game/tests/illegal_move.rs`の保持先は相手駒の移動と仲人の方向違反を扱い、王の距離違反とは入力が異なる。 |
| GM | B GM-03 | `assert_undo_restores`は共通だが、通常の移動、複数の捕獲駒の復元、保留の発生と失効、終局結果の解除は異なる分岐である。 |
| AB1 | B AB1-04 | 保持先として挙がった通常モードの検査、置換表ヒット時の詰み探索モードの検査、および静的評価の事前保存を行う補正の検査は、いずれも詰み探索モードでの照会ミス時の保存を検証しない。 |
| AB3 | A AB3-11 | `correction.rs:135-141`と`history.rs:98-104`で、同符号の更新の順序による差は整数の途中丸めからしか生じないことを確認した。分析者Bの反証どおり、特定の入力で逆順との差が出ることを必須にすると方策点検で除いた丸め差の固定を持ち込む。既存の全欠測と各文脈だけ存在する対照は残した。 |
| AB3 | B AB3-03 | 分析者Aの反証どおり、全要素に異なる値を敷く0%、23%、100%の検査は、実際の着手から引く4件や一様初期値の23%とは同等でない。根拠つきの異論がある統合として現状を保持した。 |
| AB3 | B AB3-06 | 分析者Aの反証どおり、`time.rs`の時間伸縮の適用と除外で異なる分岐を守る。提案の使い回しでは、2番目の事例が更新済みの置換表と履歴を参照し、初期短縮率850の確認も失う。両方を残した。 |
| AB3 | B AB3-11 | 反証間の不一致は、損な先頭捕獲、TT手あり、前置無効の組の有無によって判断した。`staged_picker_shares_tt_legality_and_capture_classification`は同じ損な局面を使わず、`early_killers_preserve_capture_order_and_return_every_legal_move_once`の無効行にTT手がない。`reset`がTT手ありの場合だけ前置を誤有効化する欠陥を逃さないため、元の4行を保持した。 |
| MT1 | B MT1-05 | 保持先とされた5手詰は別局面である。同じ3手詰を使う他のテストも、両容量で最短確定、上界の再生、本手順の最適性、矛盾なしをまとめて検証していない。反証と裁定に従い残す。 |
| MT1 | B MT1-06 | 保持先にも同じ局面の3手詰の検証はあるが、王手を放置する合法応手`1a1b`を含む手順を明示的には再生しない。第8条第4項の証人を残す。 |
| MT2 | B MT2-04 | 角の足で保護された獅子が2升先から王手する例である。保持先候補の足は飛車で、もう一方の保持先候補は飛車自身の王手であり、第14条のこの入力を代替しない。 |
| MT2 | B MT2-14 | 戻り先の深さ2、必要手数2を検証する。保持先候補は別経路の非再利用や未登録を検証するが、この2値を誤った場合にも通り得る。 |
| MC2 | A MC2-12 | 分析者Bの追加反証と個別判断に従い、標本数の下限を保持。対局の補助は合法手がないと打ち切るので、300局面以上あれば3局それぞれの最後を除いた少なくとも297局面に合法手があり、着手の照合を空のまま通過できない。合法手の総数を固定すると、検査対象でない手の列挙順や対局の進み方に依存し、合法手の件数を正しさの基準としないADRに反する。 |
| PR1 | B PR1-09 | 個別裁定に従った。`deterministic-timing-tests.md:228-239`が守る4ワーカー、非既定の秒読み余裕、通常と先読みの組合せを、別々のテストでは代替できない。 |
| PR1 | B PR1-04 | 前回監査の保持判断について合意に至らず、追加裁定に従い未決とした。統合を取り消した。先後交換の一時変異も復元済み。 |
| PR1 | B PR1-05 | 前回監査の保持判断について合意に至らず、追加裁定に従い未決とした。統合を取り消した。上限255の一時変異も復元済み。 |
| PR1 | B PR1-07 | 前回監査の保持判断について合意に至らず、追加裁定に従い未決とした。統合を取り消した。反復帯除外を削る一時変異も復元済み。 |
| PR2 | B PR2-01 | 公開経路の深い探索テストは短い通知値しか観測せず、ソルバの上限のテストはホストへの通知を通らない。257以上を256へ切り詰める誤りに同等の保持先がなく、分析者Aの反証と削除の裁定に従い保持した。 |
| PR2 | B PR2-09 | 時計なしと時計ありの先読みである。時計なしで`AwaitingStop`に入ってから候補手統計を再送せずに解放する場面は、報告が挙げた`verbose_movestats_running_stop_emits_once`では通らない。時計なしの事例を落とす統合案には 分析者Aの異論があり、個別裁定による承認がないため保持した。 |
| HN1 | B HN1-07 | 4件は、打ち切り、通信失敗、時間切れ、および不正着手という別々の記録の作成箇所を通る。統合先とされたテストは打ち切りしか通らず、ほかの3つの分岐で片側の資源を渡し忘れる誤りを検出できない。 |
| SP1 | B SP1-01 | 間引きありの生成と間引きなしの候補棄却を別々に確かめている。後者の設定を置き換えると間引きなしの同値類を失うため、分析者Aの異論と共通裁定に従い両方残した。 |
| SP1 | B SP1-03 | 保持先だけでは選別結果のある初手を注入したときの`searched_plies == 0`を守れない。分析者Aの異論と共通裁定に従い残した。 |
| SP1 | A SP1-17 | `generate.rs`のCLIは再開条件のネット検査和を読むため先にネットを読み込む。既存テストは置換表構築に進まないことを守っており、ネット読込の遅延は契約ではない。前回監査から条件も変わっていないため、分析者Bの反証と個別裁定に従い残した。 |
| SP1 | A SP1-19 | 検査しているのは指定された規則コードの転送であり、規則書第33条第6項が定めるコード列への展開ではない。zeroの新規塊のヘッダは`crates/minase/src/bin/minase/zero_selfplay/tests.rs`の較正局の実生成で既に検査している。反証と個別裁定に従い改名しない。 |
| SP1 | A SP1-20 | 終局判定の優先順位やMNSDの未探索項目と着手の有無を検証している。第21条の勝敗判定そのものの検査ではないため、反証と個別裁定に従い改名しない。 |
| SP2 | A SP2-15 | 規則とともに保留印、反復履歴、終局の情報を引き継ぐ保存形式の公開境界を検証している。改名への異論と前回監査での保持の指摘があるため、個別裁定に従い、改名しなかった。 |
| TR2 | A TR2-12 | 第33条第6項は`lishogi`の受理と同じ組合せの表示を定める。このテストの検証対象は、その組合せが再開時に保存した設定と照合できることである。規則コードを保存するテストには条番号を付けないという個別の裁定に従い、原状を維持した。 |
| TR2 | B TR2-06 | 同`mod.rs:141–165`の事前検査と書き込み時の新規作成は別の判断である。既存の空ディレクトリへの書き出しを`create_dir_all`が許す退行を、公開経路の事前検査では検出できない。分析者Aの反証どおり、書き出し段のテストを保持した。 |
| TR2 | B TR2-07 | 保持先はファイルの欠落を検査する。JSONの途中終了、ネットと教師の復号失敗、教師パスの正規化失敗は異なる判断であり、分析者Aの反証と共通裁定に従い統合しなかった。 |
| PT2 | A PT2-01／B PT2-01 | 第1回の独立参照を維持した。保持先案のうち、既存の2件はSGDの単一更新を照合し、`test_momentum_and_loss_averages_include_each_update_across_saves`は勾配を既知の入力に差し替え、コンパイルのテストは3更新後の全重みと損失を参照値には照合しない。`docs/plans/unattended-improvement-loop.md:655`の複数更新の保証を単一更新や集計の個別試験では代替できない。 |

## 設計が要る残件

次の候補は、テストを書き直すために本番コードの側へ新しい境界や型を設ける必要があるので、既存のテストを残したまま適用しなかった。
適用するには、先に設計書を起案する必要がある。
一方、複数の範囲にまたがるために各範囲の適用では残件となった3件（手選択器の共有補助が使わない表を確保していた件、MultiPVのテストの統合、および区画の割り当てのテストをユニットテストへ移す件）は、テストのコードだけで完結するので、全範囲の適用の後にまとめて適用した。

| 範囲 | 必要な変更 |
|---|---|
| MG1 | `crates/minase-core/src/movegen/search_captures.rs`の`CaptureCache::capacity`は、フィーチャ`test-util`を有効にしたときだけ本番の型に定義される公開メソッドである。テスト支援のモジュールへ移すか、使わないなら削除する。 |
| AB3 | `capture_history.rs`のテスト専用の読み出し`read_record`を、最後の参照と同時に除く。探索チーム（`team.rs`）がワーカーごとの表を貸し出す処理を、単独で検証できる境界にする。 |
| AB4 | 本番の反復深化に残っている、テストのためだけの反復開始フック`iteration_hook`を除き、実際の反復の中の時計の検査で先読みの的中を注入できるようにする。 |
| MT2 | 子の記録を使って通過した親の記録を再利用し、その上界の手順を復元する経路を、公開の`verify`の1回の呼び出しで検証できる局面を用意する。現在のテストは非公開の`verify_tree`を直接呼んでいる。 |
| MC1 | `Engine::new`の環境変数の取得と初期化を分け、`XDG_CACHE_HOME`の値を引数で受け取る初期化の境界を設ける。 |
| MC2 | `tree/validate.rs`の`PendingPath`の理由を列挙型にし、表示の側で文言へ変換する。現在は理由を英文の文字列で比較するしかない。 |
| PR1 | 置換表の実際の容量を観測する公開の入口を設ける。`USI_Hash`のリサイズを実容量で検証するために必要である。 |
| PR2 | 探索の開始前と結果の受理前に行う期限判定を、テストから時計を進められる独立した部品へ切り出す。開始時点で期限に達した場合と、探索を終えて初めて期限に達した場合を分けて検証するために必要である。 |
| PR3 | CECPの`memory`コマンドの解析と確保を分け、解析の境界で上限65,536 MiBの受理を検査する。入出力ログ（`io_log`）が記録する経過時刻の取得を注入できるようにし、記録の順と時刻の順が一致することを既知の時刻で検査する。 |
| HN1 | 接続済みのエンジンに対してUSIの事前起動の宣言照合と初期化を行う境界を設ける。宣言照合のエラーを型で表す。 |
| HN2 | `match run`の統計行の出力先を注入できるようにする。`match report`がモード、欠番、記録内の番号、および時間制御を拒否する原因を型で区別する。測定環境の変化の通知判定を、その判定を担う層で検証できるようにする。 |
| SP1 | 自己対局の間引き条件の検査を独立した関数へ分け、組合せの違反と範囲の違反を型で表す。探索を差し替える境界から、差し替えた探索が使わない置換表と履歴の表を除く。教師の生成の公開の入口で、破損した教師ファイルの型付きの原因を検証できるようにする。 |
| SP2 | 保存済みの統計を再開時に引き継ぐ表示を、再開条件を満たさなくても検査できる境界を設ける。 |
| TR1 | 許容差の判定と誤差の集計を、GPUなしで任意の比較対から検査できるモジュールの境界に置く。更新とバッチ構築の所要時間の計測を、実際の処理の進行で時計を進められる境界にする。CUDAの実カーネルのコンパイルの検査を、実行時コンパイラNVRTCがある環境の検査へ移し、手引きに実行手順を記す。初回の検証より前の予算切れを、重みを確保せずに観測できるようにする。`docs/guides/nnue-training-operations.md`の`check-equivalence`の尺度の説明に、整数の除数の範囲の制約を記す。 |
| TR3 | スピルの振り分けの期限判定を決定的に駆動する境界を設ける。チェックポイントの形式エラー、必須欄の欠落、モデル種別の不一致、およびDirectの浮動小数点チェックポイントの非対応を、型付きの原因で区別する。着手ごとの結果と静的評価器を検証できる診断の境界を設ける。ワーカーごとの先行の上限を同期的に観測できるようにする。 |
| PS1 | `scripts/loop/runner.py`の`run`が受けるテスト専用の引数`session_runner`を本番の関数から除く。テストはこの引数を使わない形へ書き直したが、引数と分岐は本番に残っている。実行器とセッションの期限判定へ時計を注入できるようにする。得点率と保留の判定を、保存ファイルを読まずに集計値から呼べる公開の関数にする。 |
| PT2 | `tools/train/zero/minase_zero/train.py`の、コマンドライン引数の解析と数値の検査、再開時の来歴と抽出条件の照合、抽出結果の記録の構築、最終診断の来歴の組み立て、およびパラメータの減衰の分類を、公開の関数にする。現在のテストはこれらを非公開の関数で検証している。 |

## 実行で確かめていない疑い

監査報告の「本番コードの疑い」に挙げた事項のほかに、両分析者がソースを読んで次の疑いを挙げた。
いずれも実行による再現はしておらず、本番コードも変更していない。

| 範囲 | 場所 | 疑い |
|---|---|---|
| MG1 | `crates/minase-core/src/movegen/gives_check.rs` | `gives_check`のdocコメントは、成れない駒に成りを指定するとパニックすると記すが、相手の王駒が残らない場合は駒種と成りの指定を検査せずに返る。 |
| MG2 | `crates/minase-core/src/position/validate.rs` | `Position::validate`は、1つの升が2つの駒種の集合に重複して含まれる破損と、先獅子の記録が指す升に手番側の駒がある状態を検出しない。 |
| MG2 | `crates/minase-core/src/notation/sfen.rs`、`usi.rs` | `+111`のような入力が`MissingPromotedPiece`ではなく`UnsupportedPiece`になり、`7g+7d+`が`InvalidSuffix`ではなく`InvalidSquare`になる。公開の文言はこの分類の境界を定めていない。 |
| GM | `crates/minase-core/src/game/repetition/r1.rs` | `move_was_attacking`は、到達升に着手側の駒がなければパニックすると記すが、王駒への利きがあると到達升を検査する前に`true`を返す。 |
| MC1 | `crates/minase/src/search/mcts/driver.rs` | 評価の依頼を取り消した後に同じ経路で別の依頼を取り直すと、取り消した依頼への操作が新しい依頼を解決するように読める。 |
| MC2 | `crates/minase/src/search/mcts/gumbel.rs` | 辺がない根では、docコメントが記す`NoSelectableEdge`より先に`InvalidGumbelConfig`が返る。`value_scale`に`f32::MAX`を与えると、完了Qの尺度の積が無限大になりsoftmaxへNaNが入り得る。 |
| PR3 | `crates/minase/src/protocol/cecp.rs` | `st 0`と`st 0.0009`が直前の有効な固定時間を0 msで上書きし、後続の探索が制限のエラーになる可能性がある。`time 0`が固定深さや固定時間の探索も止める可能性がある。`EvalFile`の再指定で表を破棄するという記述は、表を残して内容を初期化する実装と食い違う。 |
| PR3 | `crates/minase/src/bin/minase/usi_random.rs` | `position`が失敗した後の`go`が同期の状態を検査せず、前の局面の着手を返す可能性がある。 |
| EV | `crates/minase/src/stats.rs` | GSPRTの仮説に8,000 Eloのような極端な値を与えると、期待得点が1に丸められて対数尤度比がNaNになり、採否の判定が常に継続になる可能性がある。 |
| HN1 | `crates/minase/src/harness/clock.rs` | 持ち時間の加算に`u64`の上限に近い値を与えると、センチ秒への換算で`u64`を超え、変換の失敗でパニックし得る。 |
| HN1 | `crates/minase/src/harness/ponder_stats.rs`、`resume.rs`、`player.rs` | 先読みの開始数が、送信の成否ではなく記録された着手列から数えられる。再開時にCECPの表示名の接頭辞`cecp:`が復元されない。CECPへの追加オプションを拒否するというdocコメントは、受理して宣言と照合する実装と食い違う。 |
| SP1 | `crates/minase/src/bin/minase/zero_selfplay/output.rs` | 確定済みの塊の局面数を検査なしで加算する。経過時間が0のときに生成局面数を0で割り、非有限の速度を出力し得る。 |
| SP2 | `crates/minase/src/bin/minase/lishogi_import/` | 一覧の手数の上限と拡張SFENの手数の上限の間に、採用されるとコマンドが失敗する範囲がある。既定の規則では成りの保留を作る規則が選ばれず、`DeferredPromotion`の除外に到達しない。 |
| TR2 | `crates/minase-trainer/src/nnue/train/record.rs` | 再開時の記録の照合が、初回以外の検証損失が欠落していてもエラーにせず通す。検証損失で重みを選ぶ設定では、未改善の回数を誤って復元する可能性がある。 |
| TR3 | `crates/minase-trainer/src/diagnostics/pst_statistics.rs` | `OutcomeMetrics`の説明は、複数の入力ファイルに現れる同じ棋譜を1対局と数えると記すが、集計は入力ファイルの番号と対局番号の組ごとに数える。説明の側を直す必要がある。 |
| TR4 | `crates/minase-trainer/src/diagnostics/mod.rs` | 既存の出力を計算の前に拒否する検査が、リンク先のないシンボリックリンクを存在しないものとして扱うので、診断の計算が先に走り得る。 |
| TR5 | `docs/guides/evaluation-pst-fm.md` | 量子化の検査に合格した後に重みを保存すると読める記述が、不合格でも保存すると定める実装のdocコメントと食い違う。 |
| PS3 | `tools/lishogi-bot/lishogi_bot/runner.py` | 対局ストリームでHTTP 404を受けるとそのまま終了を返し、正常な終了のときに行う探索の回収を飛ばす可能性がある。 |
| PS3 | `scripts/lishogi/fetch_lishogi_games.py` | タイムアウトの後に再試行の対象外のHTTPエラーで打ち切ると、一時障害の回数が次の要求へ持ち越される可能性がある。ランキングやチームの取得での`TimeoutError`を呼び出し元が扱わない可能性がある。 |
| PT1 | `tools/train/zero/minase_zero/runner.py` | 同名のシードを再利用する処理が、台帳の全行を検査せずに途中で終わる。再接続の処理が、NASに既にある塊を受信の候補から外し、既存ファイルとの照合に進まない。 |

## 差分のレビューと修正

全範囲の適用を合わせた後、差分を10の範囲に分け、両分析者が検出力の低下、現行の実装を写した期待値、および手引きへの違反を探した。
所見は1件ずつコードで確かめ、成り立つものをテストのコードだけで直した。
検出力の低下が指摘された箇所では、テストを直した後に、所見の反例に当たる誤りを本番コードへ一時的に入れ、直したテストが失敗することを確かめた。

| レビューの範囲 | 分析者A（重大、軽微） | 分析者B（重大、軽微） | 修正 | 残件 |
|---|---:|---:|---:|---:|
| minase-core（合法手生成、局面、対局進行、表記） | 3、1 | 0、0 | 4 | 0 |
| αβ探索と探索の共通部 | 7、3 | 2、0 | 10 | 0 |
| 詰み探索 | 6、5 | 0、2 | 10 | 1 |
| MCTS、ニューラルネットワークの推論、評価関数、診断、統計 | 5、3 | 1、0 | 8 | 0 |
| 通信プロトコルUSIとCECP、実行ファイルの入口 | 9、3 | 0、0 | 12 | 0 |
| 対局ハーネス、match runとmatch report、SPSA、自己対局、棋譜の取り込み、統合テスト | 9、3 | 1、0 | 9 | 3 |
| 学習器minase-trainer | 8、2 | 0、1 | 10 | 0 |
| 無人改善ループscripts/loopのPythonのテスト | 11、3 | 3、0 | 14 | 0 |
| scripts/ のその他とtools/lishogi-botのPythonのテスト | 14、2 | 2、0 | 16 | 0 |
| tools/train（AlphaZero型の学習の道具とmnsd_reader）のテスト | 8、3 | 1、1 | 11 | 0 |

修正と残件の数は、両分析者が同じ箇所を指した所見を1件にまとめた後の値である。
残件の4件は「設計が要る残件」の表に含めた。

## 名前が消えたテスト

改名、分割、統合、および削除によって、基準コミットにあった次の名前がなくなった。
各テストの処置は、[監査報告](../test-audit-2026-12-24.md)の「範囲ごとの件数」の表からリンクした範囲ごとの文書の「候補と処置」の節にある。

### 合法手生成、利き、盤、駒、局面、表記（`minase-core`）

| ファイル | 名前が消えたテスト |
|---|---|
| `crates/minase-core/src/movegen/tests/checking_moves.rs` | `articles_8_and_9_black_lance_can_enter_the_dependencies_by_promoting`、`articles_8_and_9_white_lance_can_enter_the_dependencies_by_promoting` |
| `crates/minase-core/src/movegen/tests/piece_generation.rs` | `article_11_piece_generation_preserves_igui_mid_only_capture_and_empty_captures` |
| `crates/minase-core/src/movegen/tests/promotion.rs` | `article_17_4_promoted_pieces_never_promote_again`、`article_18_2a_generation_offers_promotion_for_a_capture_inside_the_zone` |
| `crates/minase-core/src/attacks/tables.rs` | `piece_code_tables_match_decoded_movements` |
| `crates/minase-core/src/notation/usi.rs` | `jitto_text_supplies_a_deterministic_legal_first_step_square`、`public_text_rejects_an_unvalidated_move` |
| `crates/minase-core/src/position/tests/validate.rs` | `move_and_unmake_invariants_report_corrupted_keys` |

### 対局進行、審判、直前局面（`minase-core`）

| ファイル | 名前が消えたテスト |
|---|---|
| `crates/minase-core/src/game/tests/exhaustion.rs` | `article_22_5_to_7_grace_capture_draws_and_declining_loses` |
| `crates/minase-core/src/game/tests/win.rs` | `article_21_2_mate_ends_the_game_at_move_completion` |
| `crates/minase-core/src/predecessor/tests/input.rs` | `deferred_state_must_match_promotion_rules` |

### αβ探索と探索の共通部

| ファイル | 名前が消えたテスト |
|---|---|
| `crates/minase/src/search/alphabeta/tests/negamax.rs` | `iir_preserves_depth_when_tt_has_a_move` |
| `crates/minase/src/search/alphabeta/tests/pruning.rs` | `seek_mate_requires_a_previous_score` |
| `crates/minase/src/search/alphabeta/tests/improving.rs` | `futility_pruning_is_independent_of_improving` |
| `crates/minase/src/search/alphabeta/tests/null_move.rs` | `null_move_requires_cut_node_safe_window_and_unattacked_royal` |
| `crates/minase/src/search/alphabeta/history/tests.rs` | `quiet_history_decay_clears_at_zero`、`quiet_history_decay_truncates_negative_values_toward_zero` |
| `crates/minase/src/search/alphabeta/see.rs` | `see_prunes_accounts_for_forced_initial_promotion` |
| `crates/minase/src/search/alphabeta/tests/captures.rs` | `double_capture_uses_the_combined_victim_value` |
| `crates/minase/src/search/alphabeta/tests/correction.rs` | `continuation_correction_initializes_clears_and_is_worker_local` |
| `crates/minase/src/search/alphabeta/tests/history.rs` | `history_tables_clear_removes_previous_search_values_and_ponder_mark`、`prepare_root_decays_every_worker_once`、`prepare_root_marks_only_ponder_searches`、`prepare_root_marks_ponder_after_rebuilding_history`、`prepare_root_preserves_shared_history_sentinels`、`previous_search_records_the_adopted_main_worker_result` |
| `crates/minase/src/search/alphabeta/tests/history_forms.rs` | `negamax_and_root_record_stat_score_before_searching_each_move` |
| `crates/minase/src/search/alphabeta/tests/quiet_ordering.rs` | `move_picker_reads_butterfly_pawn_and_all_available_continuations` |
| `crates/minase/src/search/alphabeta/tests/repetition_band.rs` | `r1_repetition_band_quiesce_searches_tt_capture_first` |

### 詰み探索

| ファイル | 名前が消えたテスト |
|---|---|
| `crates/minase/src/search/mate/packed/tests.rs` | `full_identity_distinguishes_board_and_state_without_relying_on_the_key` |
| `crates/minase/src/search/mate/reference.rs` | `line_remaining_plies_rejects_nonchecking_mate`、`ongoing_defender_without_legal_moves_vacuously_satisfies_positive_bound` |
| `crates/minase/src/search/mate/reuse.rs` | `budget_for_1024_mib_transposition_table_covers_1006632_records`、`each_snapshot_component_can_independently_disqualify_a_key_match` |
| `crates/minase/src/search/mate/tests.rs` | `one_mib_solver_lower_bound_table_retains_two_faces_of_546_records`、`one_mib_solver_reuse_table_keeps_983_records_and_refuses_more`、`ply_limit_is_checked_before_game_status`、`restore_cook_suffix_uses_the_line_recorded_from_its_first_defending_turn` |
| `crates/minase/src/search/mate/tests/rules.rs` | `article_8_1_and_21_3_reference_excludes_nonchecking_mate`、`article_8_1_and_21_3_solver_excludes_nonchecking_mate`、`articles_21_1_and_21_5_reference_accepts_captures_of_all_remaining_royals`、`articles_8_1_and_8_7_reference_excludes_separate_attacks_on_two_royals` |
| `crates/minase/src/search/mate/dfpn/defense/tests.rs` | `no_opposing_royal_skips_the_capture_probe_even_with_a_capture_available` |
| `crates/minase/src/search/mate/dfpn/tests.rs` | `articles_7_and_8_interposition_blocks_diagonal_checks_in_both_directions`、`articles_7_and_8_interposition_blocks_horizontal_checks`、`defender_frame_returns_the_non_capture_disproof_witness`、`terminal_positions_record_the_number_of_moves_needed` |
| `crates/minase/src/search/mate/verifier/tests.rs` | `an_unasserted_terminal_rejection_does_not_outrank_a_known_approximation`、`article_31_r1_reused_attacking_children_distinguish_mate_from_capture`、`bounded_disproof_reuses_a_bound_only_if_it_covers_the_remaining_plies`、`bounded_verification_looks_up_each_child_with_its_remaining_plies`、`one_ply_mate_without_capture_is_recorded` |

### モンテカルロ木探索（MCTS）とニューラルネットワークの推論

| ファイル | 名前が消えたテスト |
|---|---|
| `crates/minase/src/search/mcts/driver/tests.rs` | `article_21_3_exact_repetition_can_rescue_mate_but_a_fresh_position_cannot`、`article_31_fourth_occurrence_at_eleven_reversible_plies_is_still_only_approximate`、`probability_to_score_clamps_extreme_scales_within_normal_evaluation_band` |
| `crates/minase/src/search/mcts/engine/tests.rs` | `policy_temperature_bounds_and_rejection_preserve_configuration` |
| `crates/minase/src/nn/evaluator.rs` | `default_evaluate_encoded_rejects_wrong_lengths_and_accepts_complete_rows` |
| `crates/minase/src/nn/hash_evaluator/tests.rs` | `initial_value_and_logits_follow_independent_fnv_calculation` |
| `crates/minase/src/search/mcts/tests.rs` | `an_approximate_reply_keeps_parent_unproven_even_when_all_other_replies_lose`、`invalid_configuration_and_child_requests_do_not_mutate_the_tree` |

### 通信プロトコルUSIとCECP、実行ファイルの入口

| ファイル | 名前が消えたテスト |
|---|---|
| `crates/minase/src/protocol/usi.rs` | `diagnostic_startpos_board_matches_rules`、`ponder_accepts_finite_limits_and_ignores_usi_ponder_option`、`ponder_last_move_replacement_matches_replay_and_is_atomic`、`ponder_prediction_uses_adopted_pv_and_rejects_illegal_or_finishing_moves`、`royal_capture_finishes_silently_and_state_reports_the_verdict`、`startpos_is_read_as_the_chu_shogi_initial_position` |
| `crates/minase/src/protocol/usi/diagnostics.rs` | `diagnostics_flush_every_line`、`finish_preserves_runtime_failure_source_without_end` |
| `crates/minase/src/protocol/usi/tests/diagnostics.rs` | `parse_position_accepts_basic_and_extended_and_rejects_invalid_state`、`perft_counts_a_finished_game_without_adjudication`、`perft_uses_active_move_rules_until_the_next_game` |
| `crates/minase/src/protocol/usi/tests/mate.rs` | `article_12_4_mate_reports_the_lions_intermediate_capture_square`、`script_drains_deferred_isready_after_reclaiming_unbounded_mate_at_eof` |
| `crates/minase/src/protocol/usi/tests/mcts_options.rs` | `eval_reports_moves_present_and_absent_under_two_rules`、`hachu_default_rules_search_from_position_to_go`、`mcts_real_search_returns_multiple_legal_ranked_lines` |
| `crates/minase/src/bin/minase/usi_random.rs` | `ruleset_delegates_to_the_shared_usi_grammar` |
| `crates/minase/src/protocol/cecp.rs` | `an_engine_finishing_move_emits_move_then_result_once`、`at_at_plays_a_canonical_jitto_or_is_rejected`、`illegal_moves_use_the_two_canonical_forms`、`native_cecp_cores_256_reaches_the_searcher`、`promotion_suffixes_are_interpreted_on_the_final_leg_only`、`ruleset_option_latches_until_new_and_rejects_invalid_values` |
| `crates/minase/tests/debugging_tools.rs` | `perft_accepts_d_output_with_lion_and_deferred_promotion` |

### 評価関数、統計の式、診断

| ファイル | 名前が消えたテスト |
|---|---|
| `crates/minase/src/eval/nnue/file.rs` | `decode_network_file_identifies_the_entire_fixture` |
| `crates/minase/src/eval/nnue/network/tests/direct.rs` | `direct_checks_header_lengths_mirrors_and_arithmetic_bounds` |
| `crates/minase/src/eval/search.rs` | `move_shape_accumulator_updates_match_full_evaluation_across_rules` |

### 対局ハーネス、`match run`、`match report`、係数調整SPSA

| ファイル | 名前が消えたテスト |
|---|---|
| `crates/minase/src/harness/engine/tests.rs` | `ponder_start_send_failure_allows_normal_search_and_reports_closed_input` |
| `crates/minase/src/harness/ponder_stats.rs` | `absent_and_illegal_predictions_do_not_count_as_starts` |
| `crates/minase/src/bin/minase/match_runner/summary.rs` | `completed_pairs_use_recorded_hypotheses_for_each_llr` |
| `crates/minase/src/bin/minase/spsa_runner/cli.rs` | `resume_conflicts_with_a_fixed_option_override` |
| `crates/minase/src/bin/minase/spsa_runner/engine.rs` | `restored_commit_identity_does_not_require_the_same_binary_digest` |

### 自己対局の生成、Lishogiの棋譜の取り込み、教師データの記録形式

| ファイル | 名前が消えたテスト |
|---|---|
| `crates/minase/src/bin/minase/selfplay_gen/opening.rs` | `human_opening_is_exact_and_records_start_after_its_original_ply` |
| `crates/minase/src/bin/minase/zero_selfplay/output/tests.rs` | `output_lock_is_exclusive_and_all_changed_condition_names_are_reported` |
| `crates/minase/tests/selfplay_generation.rs` | `omitting_sparse_search_records_every_score_after_the_last_planned_injection` |
| `tools/train/zero/mnsd_reader/src/tests.rs` | `alpha_beta_policy_positions_match_trainer_records_in_original_order` |

### 学習器`minase-trainer`

| ファイル | 名前が消えたテスト |
|---|---|
| `crates/minase-trainer/src/joint/train/tests.rs` | `first_five_coefficient_gradients_distinguish_zero_and_nonzero` |
| `crates/minase-trainer/src/nnue/fit_correction/input/tests.rs` | `a_human_opening_or_empty_split_stops_the_fit`、`duplicate_seeds_and_mixed_sources_fail_at_the_header`、`teacher_identity_uses_the_commit_value_and_the_search_budget` |
| `crates/minase-trainer/src/nnue/train/mod.rs` | `cumulative_elapsed_includes_previous_and_current_training` |
| `crates/minase-trainer/src/diagnostics/nnue_moves.rs` | `terminal_moves_never_reach_the_static_evaluator` |
| `crates/minase-trainer/src/nn/checkpoint.rs` | `checkpoint_rejects_mismatched_model_kind_before_arrays` |
| `crates/minase-trainer/tests/spill.rs` | `bucket_assigner_preserves_high_bucket_numbers`、`bucket_overflow_reports_the_bucket_its_count_the_limit_and_b`、`epoch_reports_the_lowest_bucket_when_multiple_exceed_the_limit` |
| `crates/minase-trainer/tests/pst_compare.rs` | `synthetic_mnsd_preserves_bands_artifacts_promotions_and_deterministic_output` |

### `scripts/`と`tools/lishogi-bot/`のPythonのテスト

| ファイル | 名前が消えたテスト |
|---|---|
| `scripts/loop/test_loop_phase1.py` | `test_concurrency_external_measurement_detection_and_markdown_rendering`、`test_held_proposal_does_not_block_next_session_and_premerge_failure_is_recorded`、`test_load_kinds_dir_rejects_duplicate_order_and_sorts_by_order`、`test_runner_signals_process_group_on_stop_budget_and_midrun_fault_and_verifies_records`、`test_session_two_consecutive_failures_and_kind_limit_allows_undecided_to_finish`、`test_shared_ledger_seed_intervals_resubmission_rules_and_ltc_h0_streak`、`test_start_rejects_missing_notify_on_vast_budget_and_dirty_cargo_dir`、`test_startup_reconciliation_prevents_double_submission_and_double_branch_advance`、`test_stop_marker_resumes_same_dir_and_seed_then_adopts_and_supports_extend_finish` |
| `scripts/loop/test_loop_phase2.py` | `test_invalid_schema_session_two_consecutive_failures_needs_user_and_ledger_tamper`、`test_start_requires_perspectives_md_and_session_reads_copied_perspectives` |
| `scripts/loop/test_loop_phase3.py` | `test_duplicate_bench_patch_rejected_single_commit_speed_gate_allowed_and_budget_end_runs_final_unchanged_check`、`test_speed_and_cleanup_selection_boundaries` |
| `scripts/loop/test_loop_phase5.py` | `test_loads_all_four_kinds_in_order_and_validates_training_branch`、`test_recovery_handles_pre_reserve_crash_stopped_salvaged_instance_and_manual_user_deletion`、`test_training_session_rejects_worktree_commit_and_eval_checks_pinned_harness_sha256`、`test_vast_disabled_still_evaluates_trained_branches_and_needs_user_stops_before_ranking` |
| `scripts/loop/test_loop_phase6.py` | `test_deadline_boundaries_at_26h_and_2h_and_mid_audit_deadline_expiry_interrupts_resumably`、`test_hachu_command_real_manifest_validation_resumed_interrupted_flag_and_all_discarded`、`test_stop_resumes_with_real_interrupted_flag_handles_partial_init_and_handles_extend_with_new_head` |
| `scripts/vast/zero/test_vast_zero.py` | `test_auth_failure_returns_false_and_prevents_rental`、`test_ensure_source_archive_materializes_tar_from_git_and_rejects_bad_inputs`、`test_first_cycle_cost_projection_and_transfer_cap_guard`、`test_offer_query_malformed_offer_handling_label_isolation_and_stopped_billing`、`test_reservation_formula_and_exact_budget_boundary`、`test_run_branch_create_failure_preupload_projection_and_fault_tolerant_cleanup` |
| `scripts/bench/test_bench_compare.py` | `test_cpu_pinning_wraps_only_search_launch_with_taskset_and_rejects_negative_cpu` |
| `scripts/bench/test_check_bench_unchanged.py` | `test_both_sides_with_same_engine_error_fail_validation` |
| `scripts/lishogi/test_select_validation_games.py` | `test_exclusion_uses_inclusive_minimum_rating_and_plies` |
| `tools/lishogi-bot/tests/unit/test_config.py` | `test_load_config_reads_path_object_and_wraps_os_error_without_filesystem_io`、`test_parse_moves` |
| `tools/lishogi-bot/tests/unit/test_driver_faults.py` | `test_runner_fires_watchdog_even_while_http_post_blocks_and_handles_info_string_error` |
| `tools/lishogi-bot/tests/unit/test_http_client.py` | `test_ndjson_chunk_splitting_heartbeats_post_endpoints_and_token_redaction` |
| `tools/lishogi-bot/tests/unit/test_session.py` | `test_handshake_options_usinewgame_first_move_ponder_hit_and_erosion_fallback`、`test_ponder_miss_skip_ponder_when_opponent_already_replied_and_unsolicited_bestmove_fault`、`test_resignation_errors_watchdogs_opening_abort_and_correspondence_checkin_and_timer_cancellation` |

### `tools/train/`のPythonのテスト

| ファイル | 名前が消えたテスト |
|---|---|
| `tools/train/zero/tests/test_replay_buffer.py` | `test_latest_with_no_training_positions_and_invalid_sampling_ranges_raise` |
| `tools/train/zero/tests/test_runner.py` | `test_detached_start_redirects_all_streams_and_records_exit_after_failure` |
| `tools/train/zero/tests/test_data.py` | `test_copied_games_are_rejected`、`test_equivalent_rule_name_is_accepted_and_other_rules_rejected`、`test_unselected_games_still_participate_in_duplicate_detection` |
| `tools/train/zero/tests/test_training_options.py` | `test_resume_rejects_options_on_cli_and_requires_them_in_checkpoint_config`、`test_runner_forwards_options_records_logs_and_rejects_mismatched_saved_training_config` |

## 名前を変えたテストを参照する文書

改名または削除したテストの名前を、凍結していない文書（凍結した設計書、測定記録、および監査報告以外の文書）で参照していたのは、[AlphaZero型探索のネットの入力の候補](../../proposals/zero-network-input-candidates.md)の1か所であり、改名後の名前に改めた。
削除したテストを参照する凍結していない文書はなかった。
凍結した設計書、測定記録、および監査報告の中の旧名は、当時の記録として書き換えていない。

## 検証

全範囲の適用とレビューの修正を合わせた状態で、[テスト運用の手引き](../../guides/testing-operations.md)の「マージ前の検査」と、変更した範囲のPythonのテストを実行し、すべて成功した。
検証を実行した計算機ではほかの処理が動いていたので、Cargoは`nice -n 19`で実行した。

| 検査 | 結果 |
|---|---|
| `cargo fmt --all --check` | 成功した。 |
| `scripts/ci/check_clock_exceptions.py`（4構成のclippyを含む） | 成功し、時計と待機の操作124件が例外の一覧（`scripts/ci/clock_exceptions.tsv`）と一致した。 |
| `cargo nextest run --workspace` | 2,606件が成功し、`#[ignore]`を付けた37件はスキップされた。 |
| `scripts/ci/run_feature_only_tests.sh` | 67件が成功した。 |
| `cargo doc`（5構成）と`cargo test --doc`（4構成） | すべて成功した。 |
| `scripts/ci/check_msrv.sh`（`minase-core`と`minase`） | すべての構成で成功した。 |
| `scripts/ci/check_workflow_tests.py`、`check_engine_launches.py`、`check_cfg_test.py` | すべて成功した。 |
| `scripts/`のPythonのテスト20ファイルと`tools/lishogi-bot/`のユニットテスト | Python 3.14とPython 3.11のそれぞれで592件が成功した。 |
| `scripts/ci/test_check_clock_exceptions.py` | tree-sitterを導入した仮想環境で9件が成功した。 |
| `tools/lishogi-bot/`の統合テスト | 実際の`minase`を起動する2件が成功した。 |
| `tools/train/progress`のテスト | 38件が成功した。 |
| `tools/train/zero`の`tests.strict_run` | 実行の対象であるGPUを使わない380件がすべて成功し、その中にスキップはなかった。開発用のコンテナではなく、ホストの仮想環境で実行した。 |
| `tools/train/zero/mnsd_reader`の`cargo test` | 23件が成功した。 |

実行したテストの件数は、ソース上の`#[test]`の数と一致しない。
1つの`#[test]`から複数のテストを生成するマクロがあることと、フィーチャによって条件付きでコンパイルされるテストがあることによる。
`#[ignore]`を付けたテストと、`tools/train/zero/tests/`のGPUを使うテストは実行していない。
テストの検出力を確かめるために本番コードへ一時的に入れた誤りは、すべて元に戻した。
