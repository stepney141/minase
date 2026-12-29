# 規則コードの英語オプション表記への移行

## 先に読む要約

本マイルストーンは、中将棋（12×12盤の大型将棋）の対局エンジンminaseにおいて、`L0`や`E0`のような英字1文字と番号で表していたローカルルールの記号（規則コード）を廃止し、規則の働きを英語で説明する規則オプション表記へ置き換える。
各規則の下での合法手生成、終局判定、評価値、および探索の挙動は一切変えず、規則の指定文法、内部および公開の識別子、ならびに保存形式だけを更新する。
中将棋には文献や対局サイトごとに異なるローカルルールがあり、minaseはこれまで選択可能な19個の規則コード（規則書に記録だけがある未実装の千日手規則`R0`を除く`L0`〜`L4`、`P0`〜`P6`、`R1`〜`R3`、`E0`〜`E3`）をコンマで並べた文字列（例として`L0,P0,R1,E0`）またはプリセット（定番の組み合わせに付けた短い別名）で対局規則を受け取ってきたが、番号つきの記号だけではどの規則が有効かを読み取れなかった。
新しい表記では、先獅子（獅子という強力な駒を取られた直後の取り返し制限）、駒の成り、同一局面の反復、および終盤の駒枯れの4つの排他群（それぞれ3つの選択肢から必ず1つを選ぶ群）をコロン区切りの`キー:値`（例として`exhaustion:standard`や`exhaustion:none`）、任意に追加する7つの修飾規則をコロンなしの英語名（例として`royal-capture-only`）で表し、それらをプラス記号`+`で連結する。
あわせて、これまで別コード`L4`で表していた「足（味方の他の駒による守り）を条件とする先獅子制限を獅子以外の駒による捕獲だけに限定する修飾」を先獅子排他群の3択へ統合し、プリセットは既存の`JCSA`と`lishogi`に先行の中将棋エンジンHaChuの既定規則を表す`hachu`を加えた3種類とする。
変更対象は、規則と合法手生成のライブラリ`minase-core`、エンジン`minase`の通信プロトコル（将棋用のUSI（Universal Shogi Interface）とチェス系GUI用のCECP（Chess Engine Communication Protocol））およびコマンドライン補助ツール、学習器（評価関数の重みを調整するプログラム）`minase-trainer`、Pythonとシェルの補助スクリプト、競技規則書`docs/rules/chu-shogi.md`と開発文書一式、ならびに関連する4つの別リポジトリをリリース後に追従させる計画である。
さらに、自己対局の局面と評価値を保存する学習データ形式MNSDおよび駒種と升ごとの評価重みを保存する形式MNPTは、ファイル先頭の管理領域（ヘッダ）にある規則欄が32バイト固定で79〜295バイトの新しい英語文字列が収まらないため、ヘッダ全長を保ったまま規則を5バイトの二進表現（数値とビットによる符号化）で格納する版4（第4版）へ上げる。
あわせて、既存の版3学習ファイルを元ファイルを書き換えずに別パスへ変換する一時スクリプトを用意して検証する（実データの変換時期は着手時に決める）。
デスクトップ対局GUIのXBoard 4.9.1には文字列型オプションの内部保存領域を越えてメモリへ書き込むXBoard本体の不具合が見つかったため、XBoard接続時はその保存処理を通らずエンジンへ直接行を送る初期化引数`-firstInitString`で規則を渡す手順へ案内を改める。
完了条件は、有効な規則の組み合わせ全10,368通り（4つの3択排他群と7つの有無を選ぶ修飾規則の積`3^4 × 2^7`）が文字列と二進表現の双方で欠損なく変換でき19要素すべての個別対応が検証されること、旧規則コードが入力として拒否され本番コードと現行規範文書から除去されること、固定局面集の探索診断`bench`と乱数対局の結果が変更前と一致すること、および全自動検査を通過しXBoardで最長295バイト規則列の実機動作確認を終えることである。

## 状態

本書は完了時点で凍結した記録であり、以後の変更を反映しない。現行の仕様はコードのコメントに、設計判断は[docs/adr/](../../adr/README.md)にある。
状態は完了（採用）であり、2026年12月12日に起案し、2026年12月29日に利用者の指示で着手して、同日にフェーズ0からフェーズ4までを完了した。
番号つきの規則コードを廃止して英語の規則オプションへ移行し、獅子規則を排他3択にまとめ、プリセット`hachu`を加え、MNSDとMNPTを、規則セットを二進表現で記録する版4へ改めた。
[移行の前後を比べた記録](../../measurements/english-rule-options/english-rule-options-behaviour-unchanged.md)により、固定の局面集の探索結果と、12の規則セットについて固定シードでランダムに合法手を選ぶ対局3,600局の結果が移行の前後で一致すること、およびXBoard 4.9.1で最長295バイトの規則セットが対局の開始を告げる最初のコマンド`new`より前にエンジンへ届くことを確かめた。
既存の教師データを本マイルストーンの中で変換することは2026年12月29日に利用者が決め、そのうち後続の計画が入力に使う2組（2,095本）を版4へ変換して別のディレクトリへ書き出した（[変換の記録](../../measurements/english-rule-options/english-rule-options-mnsd-conversion.md)）。
設計判断は、[規則オプションのADR（設計判断の記録）](../../adr/archive/express-rule-sets-as-english-options-over-three-way-exclusive-groups.md)、[二進表現のADR](../../adr/record-rule-sets-as-five-binary-bytes-in-chained-game-mnsd-and-mnpt.md)、および[学習器の受け入れ検査のADR](../../adr/accept-only-lishogi-mnsd-in-the-zero-trainer-by-comparing-decoded-rules.md)へ移した。規則オプションの定義は[競技規則書](../../rules/chu-shogi.md)第20版へ、公開APIの契約は`crates/minase-core/src/rules/`の英語のrustdocへ、32バイトの規則欄の配置は`crates/minase/src/binary_rules.rs`のコメントへ移した。
完了の時点で、`master`へのマージ、他の計画との実施順序の確定、および「関連リポジトリの追従計画」節の作業は行っておらず、その扱いは[ROADMAP](../../ROADMAP.md)の「現在地」に記した。

## 目的

本マイルストーンは、次の4点を達成する。

- 通信プロトコル、コマンドライン引数、出力ログ、Rustの公開型とフィールド名、および競技規則書から`L0`や`E0`のような番号つきの規則コードをなくし、規則の働きを直接読み取れる英語の識別子に統一する。
- 旧`L4`（足条件つきの先獅子制限を獅子以外の駒による捕獲に限る修飾）を獅子規則の排他3択へ統合し、群をまたぐ特別な併用禁止検査をなくして、すべての競合エラーを「同じ排他群の複数指定」に単純化する。
- 32バイトの文字列長制限を持つ二進保存形式（学習データ形式MNSDおよび駒位置評価形式MNPT）を、ヘッダ全長を変えずに検証済みの規則型`Rules`を5バイトで直接符号化する版4へ移行し、既存の学習データ資産を破壊せずに別パスへ変換できる手段を整える。
- 関連する3つの別リポジトリ（共通画面部品`minase-chushogi-ui`、ブラウザ対局アプリ`minase-chushogi-wasm`、および開発用GUI`minase-gui`）ならびに本リポジトリ内のオンライン対局Bot配備一式`tools/lishogi-bot/`について、正式リリース前のリリース候補による動作確認と、正式リリース後に依存する版を固定する手順を確定する。

本マイルストーンは規則の表現、解析、および保存形式だけを変更し、各規則の下での合法手生成、終局裁定、評価値、および探索木の挙動は変えない。
したがって、自己対局の逐次確率比検定（SPRT）による棋力測定は行わない。

## 適用範囲

`minase`リポジトリ内では、次の作業を行う。

- [競技規則書](../../rules/chu-shogi.md)を第19版から第20版へ改訂する。第29条から第33条までの規則識別子と組み合わせ表記を新しい英語オプション表記へ書き換え、第33条第7項にプリセット`hachu`の定義を加え、本文各条（第8条、第15条、第19条、第21条、第22条、第25条、第27条第4項、および第11章）の旧記号を更新し、付則に第19版以前と第20版の対応表を新設する。
- `crates/minase-core/src/rules/`を再編する。`LionRule`、`PromotionRule`、`RepetitionRule`、`ExhaustionRule`、`MoveRules`、`Rules`、`RuleGroup`、および`RuleOption`（旧`RuleCode`）を新名称へ改め、文字列からの解析入口を`FromStr for Rules`と単一のエラー型`RuleSetParseError`に統合し、`Rules::HACHU`を追加する。
- `minase-core`内の全参照箇所（合法手生成、成り判定、局面更新、与えられた局面の1手前にあり得た局面を逆算する直前局面生成、局面の文字列表記である拡張SFEN（Shogi Forsyth-Edwards Notation）のエラー文言、審判層`Game`、内部モジュール名と型名、および576通りの規則関係テストを含む全テスト）を新APIと新名称へ移行する。
- `minase`クレートのプロトコル層（`Engine`、`UsiProtocol`、`CecpProtocol`）、公開型`SearchRepetition`、探索部と詰み探索、ランダム対局診断、対局ハーネス（自己対局管理サブコマンド`match run`と集計`match report`、実行条件ファイル`manifest.json`の版8から版9への更新）、および探索係数の同時摂動確率近似調整（`spsa`）を更新する。
- `minase`クレートの学習データの生成と検査のサブコマンド群（`data selfplay generate`、`data selfplay inspect`、`data zero-selfplay`、`data lishogi games`、`data lishogi validation`）、学習データ形式MNSD版4（`crates/minase/src/training/records.rs`）、ならびに駒位置評価形式MNPT版4（`crates/minase/src/eval/pst/format.rs`と同梱の3ファイル`crates/minase/nets/{pst,pst-init,nnue-epoch0-pst}.bin`）を更新する。
- `UsiProtocol`の`setoption`で`RuleSet`を設定する際、`name RuleSet`と`value`の間や`value <値>`の後に余分な語がある入力をエラーとして拒否し、`CecpProtocol`の`option RuleSet=<値>`でも改行（`\r`と`\n`）以外の末尾空白を残したまま解析器へ渡して拒否する。
- `minase-trainer`クレートの全モジュール（入力識別`identity.rs`、MNSD読み込みと較正、駒位置評価PSTと2駒関係補正FMおよび同時学習の規則一致検査と書き出し、差分更新型ニューラルネットワーク評価関数NNUE（Efficiently Updatable Neural Network）の学習引数とチェックポイント検証、各種診断）を更新する。
- `tools/train/zero/`（独立CargoワークスペースのRust拡張`mnsd_reader`、AlphaZero型モンテカルロ木探索（MCTS）用のPython学習器`minase_zero`、テスト、および同梱フィクスチャ`fixtures/zero-selfplay-small.mnsd`）と`scripts/`配下の補助スクリプト（クラウドGPUサービスvast.aiでの生成と調整用の`vast/`、外部の中将棋エンジンhaitaka接続用の`haitaka/`、`hachu/`、`match/`、`bench/`）を新表記とMNSD版4へ更新する。
- 作業機およびNAS上の既存MNSD版3ファイルを別パスへ非破壊で版4へ変換して検証する一時スクリプト`scripts/migrate_mnsd_v3_to_v4.py`（および単体テスト`scripts/test_migrate_mnsd_v3_to_v4.py`）を作成し、対象資産の変換と台帳記録を終えてからマージ前までに削除する（資産変換を別時期に行う場合は、合成データでの検証までを本ブランチで終えて削除する）。
- 現行の規範文書および開発文書（`README.md`、`crates/minase/README.md`、`CONTRIBUTING.md`、`CLAUDE.md`、`docs/README.md`、`docs/guides/`配下の各手引き、`docs/research/usi-lishogi.md`、`docs/research/xboard-4-9-1.md`、起案中または進行中の`docs/plans/*.md`、未凍結の`docs/proposals/*.md`、および[開発ロードマップ](../../ROADMAP.md)）を更新し、完了時に本書の判断事項を設計判断記録（Architecture Decision Record、以下ADR）として[docs/adr/](../../adr/README.md)へ移す。

次の項目は対象外とする。

- 旧規則コード（`L0`から`E3`まで）やコンマ区切り表記を別名として受け付ける後方互換経路の実装。開発規約に従い、エンジン、ライブラリ、対局ハーネス、および診断スクリプトのすべてで旧表記は受理しない。
- USIおよびCECPで規則群ごとに個別の`combo`型や`check`型のオプションを追加すること。理由は「設計判断」節に記す。
- 凍結済みの過去の設計書（`docs/plans/archived/`）、測定記録（`docs/measurements/`）、学習系列の過去ログ（`docs/training/`）、監査報告（`docs/audits/`）、および変更履歴（`CHANGELOG.md`、`crates/minase-core/CHANGELOG.md`）に当時の事実として記録されている旧規則コードの書き換え。
- 置き換え対象でない承認済みADRの本文中に現れる旧規則コードの一括書き換え。承認済みADRは本文を不変とし、`docs/adr/README.md`の用語節と関係するADRのステータス行注記で対応を示す。
- リポジトリ外（`data/pst-fm-joint-training/`など）に残る過去のPST/FM実験用のMNPT版3ファイル、旧規則文字列を記録した既存の学習器較正JSONファイル、完了済み自己対局ディレクトリの`config.json`、および移行前に保存されたNNUE学習チェックポイント`latest.npz`の変換。現行の探索評価は先行の将棋評価関数実装tataraに倣った形式のNNUEを使っており、過去のMNPT実験資産を再利用する予定はない。また進行中の学習とチェックポイントを用いた実数診断は、いずれも移行前または移行後のどちらか一方の版だけで完結させるためである。
- 関連3リポジトリ（`minase-chushogi-ui`、`minase-chushogi-wasm`、`minase-gui`）への本マイルストーン内での直接コミット。`minase-chushogi-wasm`および`minase-gui`はcrates.ioの公開版を参照しているため、実際のコミットは本マイルストーンの`master`マージに伴うリリース工程で「関連リポジトリの追従計画」節の手順に従って実施する。

## 依存関係

競技規則の定義は[中将棋統合競技規則案](../../rules/chu-shogi.md)（現行第19版、本マイルストーンで第20版へ改訂）にある。
規則を排他群ごとの列挙型で表し着手規則`MoveRules`と対局規則`Rules`の2層に分ける構造は[規則型のADR](../../adr/archive/represent-rule-sets-as-algebraic-data-types.md)に、規則の既定値を持たず起動後のプロトコルで`RuleSet`の指定を必須とする契約は[規則必須指定のADR](../../adr/require-the-rule-set-through-the-protocol-and-keep-no-default.md)に、次局の規則を最初の局面設定で確定する状態遷移は[規則確定時期のADR](../../adr/commit-pending-rules-on-first-position.md)にある。
保存する各ファイル形式の版を常に1つだけに保ち常設の変換コマンドを作らない原則は[単一形式版のADR](../../adr/keep-one-version-per-saved-format-and-allow-run-private-scratch-files.md)が定める。
獅子規則と成り規則の差を576通りの着手規則どうしの関係として検査する枠組みは[規則関係テストのADR](../../adr/check-rule-code-differences-as-relations-between-rule-sets.md)が定める。
テストの層と判断のある段での検査は[テストの手引き](../../guides/testing-minase-rules.md)に、マージ前の検査一覧は[テスト運用の手引き](../../guides/testing-operations.md#マージ前の検査)に、リリース候補による外部リポジトリ追従確認と版数規則は[リリースの手引き](../../guides/release.md)に従い、公開クレートの英語rustdocは[英語rustdocのADR](../../adr/write-public-rustdoc-in-english-and-hide-internal-modules.md)に従う。
従う教訓は、[外部入力でパニックしない](../../lessons/no-panic-on-external-input.md)、[不正状態を作れる公開型を避ける](../../lessons/checked-constructors-for-public-types.md)、[エラーを文字列へ失わない](../../lessons/typed-errors-over-strings.md)、[テストは判断のある段で、その段の入力で検査する](../../lessons/test-each-decision-at-the-stage-that-makes-it.md)、[移動だけの再編は出力と試験名の一致で確かめる](../../lessons/verify-move-only-reorganization.md)、[参照実装の手元の複製は未コミットの改変を確認してから引用する](../../lessons/verify-reference-checkout-is-pristine.md)、および[文書の引用には版を固定した出所と元のライセンスを書く](../../lessons/cite-quotes-with-pinned-source-and-license.md)である。

起案中、進行中、または待機中の他のマイルストーンおよび提案とは、次の順序と整合を守る。

- [旧30本学習ネットの対局診断と第3世代教師によるHalfKP_vmの棋力・寄せ評価](../nnue-halfkp-vm-gen3-evaluation.md)は、フェーズ0とフェーズ2の双方で過去のタグ`v2.6.0`を相手に旧表記`L1,P0,P3,R1,E1,E2`（外部の中将棋エンジンhaitakaに近い規則組）で100ペアずつの固定対局診断を行う。対局ハーネスは同じ`--rules`原文を候補と基準の両エンジンへ送るため、旧表記しか知らない`v2.6.0`と新表記しか受理しない移行後エンジンは、両者が共通に持つプリセット`lishogi`（`v2.6.0`のもう1つのプリセット名は`engine-default`であり`JCSA`を持たない）以外の規則では直接対戦できない。したがって、当該`v2.6.0`対局診断は本マイルストーンのマージ前に完了するか、またはハーネスと候補側エンジンの双方を移行直前の同一コミットに固定して実行する（重みファイルだけを差し替える評価なので移行直前バイナリでも探索結果は同一である）。またNNUEチェックポイント`latest.npz`は保存時の規則文字列を読み込み時（`--resume`および`diag nnue-removal --float`）に解析するため、同計画の学習から実数診断までは移行前か移行後のどちらかに統一して通して実行し、移行後に学習する場合は版4へ変換した第3世代の教師データ129本（35.55 GiB）を入力に使う。
- [学習済みネットを拡張して行う3回目の強化学習](../alphazero-rl-3.md)は、第2回の強化学習データ（`cycles-rl2-az`）の教師ファイルと集計JSONを書き換えずにハードリンクとファイル全体のSHA-256ハッシュ値で不変性を照合する。本マイルストーンの資産変換は元の`cycles-rl2-az`に一切触れず別ディレクトリへ版4の`.mnsd`ファイルを出力する。同計画が本マイルストーンより先に開始された場合はその完了まで本マイルストーンの`master`マージを待ち、本マイルストーンを先に完了した場合は変換後の版4ファイル群と変換台帳のSHA-256および元の集計JSONを参照元`cycles-rl3-base`の基礎とするよう同計画を更新する。
- [XBoardでの人間対局に向けたCECP機能追加と文書整備](../cecp-xboard-human-play.md)は、コンマ区切りの旧`RuleSet`、XBoardの`-firstOptions`とEngine Settingsダイアログによる規則変更、ならびに本マイルストーンが廃止する`Engine::active_rule_codes()`と`pending_rule_codes()`を前提に書かれている。本マイルストーンを先に実施する場合は、同計画の手戻し設計を`Engine::active_rules()`と`pending_rules()`（`Rules`型）へ、XBoardでの`RuleSet`指定と完了条件を`-firstInitString`へ合わせて書き直す。逆にもし同計画に先着手する場合は、XBoard 4.9.1のヒープ領域外への書き込みを踏まえて`RuleSet`に`-firstOptions`とEngine Settingsを使わない修正を先に反映する。
- [早期投了の導入判定](../match-early-resignation.md)は記録量の蓄積を待つ待機中の計画であり、`scripts/match/resign_diagnosis.py`が`data/matches/`内の`manifest.json`から`canonical_rules`を照合して集計する。本マイルストーンでは後方互換禁止規約に従い`resign_diagnosis.py`を版9の正準文字列だけに更新するため、移行前に蓄積した版8の実行ディレクトリを含めて診断する場合は移行前のスクリプトを使い、移行後は版9の記録を蓄積して集計対象とする。
- [規則書の読みの提案](../../proposals/rulebook-readings.md)が本マイルストーンより先に採用された場合は、その改訂版数を第20版とし、本マイルストーンの規則書改訂を第21版へ繰り上げる。また将来[R0千日手裁定の提案](../../proposals/r0-repetition-adjudication.md)が採用されて反復規則の列挙子が4種に増える場合は、その時点でMNSDとMNPTの版を5へ上げて二進値4を割り当てる。

## 設計判断

次の表に、採る方式と退けた代案およびその根拠をまとめる。
「利用者の決定」と記した項目が利用者の確定した決定事項であり、それ以外はコードと先行実装の調査に基づく設計判断である。

| 項目 | 採る方式と理由 | 退けた代案と理由 |
|---|---|---|
| 単一`RuleSet`内での英語`key:value`表記（利用者の決定、2026年12月12日） | USIの`setoption name RuleSet value <値>`、CECPの`option RuleSet=<値>`、コマンドライン（CLI）の`--rules <値>`、および現在の採用規則と盤面状態を1行で返すUSI独自照会コマンド`state`の出力（`state rules <値> ...`）のすべてで単一の`RuleSet`文字列を維持し、排他4群を動作説明ベースの英語`キー:値`、任意の修飾規則7種を英語フラグ名で表す。これにより「規則の既定値を持たず未設定の`isready`や`new`で即座に失敗する」契約と、1回のオプション設定で次局規則を原子的に更新する状態機械をそのまま維持できる。 | USIとCECPのオプション自体を規則ごとの個別`combo`型4個と`check`型7個の計11個へ分割する案は、USIの`combo`と`check`が既定値宣言を必須とするため「規則の既定値なし」契約と衝突し、複数コマンド送信途中の不完全状態を扱う別の状態機械とCLI用の文字列文法の二重管理を生むため採らない。全19要素を区切り記号なしのフラットな英語トークン列にする案は、排他群のキーと選択値の対応関係が読み取りにくいため採らない。規則の出典著者名を中心にした命名（岡崎史明氏の`okazaki`やGeorge Hodges氏の`hodges`など）も、予備知識なしに規則の動作が分からないため採らない。 |
| 区切り文字`:`と`+`の採用（利用者の決定、2026年12月12日） | キーと値の区切りにコロン`:`、要素どうしの連結にプラス`+`を使う（例として`lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard`）。CECPの`option RuleSet=<値>`や対局ハーネスの`--candidate-option NAME=VALUE`で`=`が二重に現れず、POSIXシェルのメタ文字や空白を含まないためクォート不要の1語として扱える。先行実装のFairy-Stockfish、やねうら王、cutechess-cli、fastchess、Lishogi-Bot（PyYAML 6.0.2）、Ayane、およびShogiHomeのいずれでも`:`、`+`、`-`はエスケープなしでそのまま届く（やねうら王の`engine_options.txt`は行内の`=`を空白へ置換するため、`:`のほうが安全でもある）。また、`:`の有無だけで必須の排他群（4種）と任意の修飾フラグ（7種）を視覚的に区別でき、競技規則書第33条の`＋`表記とも一致する。 | `key=value`をコンマ`,`で区切る案は、CECPの`option RuleSet=lion-counter=protected,...`で`=`が重なって読みにくく、XBoardの`-firstOptions`が`,`で値を切り詰める制約にも引っかかるため採らない。空白区切りやセミコロン`;`区切りは、USIの空白分割、`state rules <\S+>`の1語契約、およびシェルのコマンド区切りと衝突するため採らない。 |
| 旧`L4`の排他3択への統合と`hachu`プリセットの追加（利用者の決定、2026年12月12日） | 旧`L4`（足条件つき先獅子の禁止を非獅子による捕獲だけに限定する修飾）を独立フラグから外し、`LionRule`を`Protected`（`lion-counter:protected`）、`ProtectedNonLion`（`lion-counter:protected-non-lion`）、`UnconditionalNonLion`（`lion-counter:unconditional-non-lion`）の排他3択にする。あわせて既存の`JCSA`と`lishogi`に加え、競技規則書第33条第7項のHaChu既定構成を表すプリセット`hachu`（`Rules::HACHU`）を追加する。これにより旧`L1`と旧`L4`の併用だけを特別に弾いていた排他検査が消え、すべての競合が同一排他群内の複数指定に統一される。また外部エンジンHaChuとの対局測定を`--rules hachu`で簡潔に指定できる。 | 旧`L4`を修飾フラグのまま残す案は、`lion-counter:unconditional-non-lion`との組み合わせ禁止という群をまたぐ特例検査が残り、共通画面部品`minase-chushogi-ui`がすでに画面内部の選択値として`"L0"`、`"L0+L4"`（送出時に`"L0,L4"`へ変換していた内部表現）、`"L1"`の3択ラジオボタンで扱っている構造とも揃わないため採らない。 |
| 対象4領域の同時移行と旧表記の完全廃止（利用者の決定、2026年12月12日） | `minase-core`におけるRustの公開型、列挙子、および構造体フィールド名、競技規則書、ヘッダ全長152バイトを保つMNSD版4二進形式と既存教師変換手段、ならびに関連4リポジトリの追従計画をすべて対象に含め、旧規則コード`L0`〜`E3`の別名受理やフォールバックは一切残さない。 | 外部文字列だけを英語化してRustの列挙子（`ExhaustionRule::E0`）やフィールド（`Rules::e1`）に旧記号を残す案、および旧規則コードを別名として受理し続ける案は、新旧2系統の語彙をコードベースに永続させ開発規約（後方互換と別名の禁止）に反するため採らない。また対局ハーネスに候補側と基準側で別々の`RuleSet`原文を送るスイッチを新設する案も、旧コミット対戦用の互換経路をハーネスに恒久追加することになるため採らない。 |
| `minase-core::rules`の文字列解析入口の単一化 | 文字列からの解析を`impl FromStr for Rules`（エラー型`RuleSetParseError`）の1段階に統合し、従来の2段階関数`parse_rule_set`と`Rules::from_codes`および`From<Rules> for Vec<_>`を廃止する。`RuleOption`（19列挙子）は`ALL`、`Display`、`Rules::options()`、およびエラーの要素型として公開し、`FromStr for RuleOption`は公開しない。これに合わせ`Engine::new(Rules)`を失敗しない構築関数に、`EngineCommand::SetRules(Rules)`を検証済み型を受ける形に簡素化する（規則未設定状態は現行どおり`UsiProtocol`と`CecpProtocol`が持つ`Option<Engine>`の`None`で表す）。本番の全呼び出し元が字句解析の直後に意味検証を呼んでおり、未検証の中間ベクタを公開する実需がないためである。 | 未検証の`Vec<RuleOption>`を返す関数と`Rules::from_options`の2段公開を残す案は、呼び出し元に不要な2段階呼び出しと重複したエラー変換を強いるうえ、[不正状態を作れる公開型を避ける教訓](../../lessons/checked-constructors-for-public-types.md)の趣旨からも検証済み`Rules`を直接返すほうが優れるため採らない。逆に`RuleOption`列挙型自体を非公開にする案は、正準順の定義と重複や競合エラーの構造化表示が失われるため採らない。 |
| 大小文字規則、空白拒否、およびプロトコル入力の厳格化 | プリセット名（`JCSA`、`lishogi`、`hachu`）と個別オプションのどちらも現行どおりASCIIの大小文字を区別せずに受理し、前後の空白、途中の空白、および非ASCII文字は`trim`せず`RuleSetParseError::UnknownOption`で拒否する。正準出力（`Display for Rules`）は常に小文字の正準順（各排他群の直後にその修飾を並べ、`royal-capture-only`を末尾に置く順）で出力し、プリセット名へは短縮しない。さらに`UsiProtocol`の`setoption`では`name RuleSet`の直後が`value`でありその後に値がちょうど1語だけ続く形を要求し、`CecpProtocol`の`option RuleSet=<値>`でも行末の`\r`と`\n`だけを除いて末尾空白をそのまま拒否する。 | 現行の空白区切り読取関数`token_after`のまま直後の1語だけを読む案やCECP受信行の`trim_end()`で末尾空白まで削る案は、誤って空白を入れた`setoption name RuleSet value JCSA + royal-capture-only`や`option RuleSet=JCSA `が黙って`JCSA`として受理され、フォールバック禁止方針に反するため採らない。個別オプションを小文字厳密一致に変える案も、USI仕様原案（第5.3節）がオプション名と値で大小文字を区別しない仕様を掲げており、プリセットだけ区別しない非対称な規則を増やすため採らない。 |
| MNSD版4に加えてMNPTも版4の共通5バイト二進符号化へ更新 | MNSD（ヘッダ152バイト中`8..40`の32バイト区画）に加え、同じ32バイト規則欄を持つMNPT（ヘッダ80バイト中`16..48`の32バイト区画）も版3から版4へ上げ、区画の先頭5バイトに`Rules`を直接符号化し（0〜3バイト目に4排他群の1〜3、4バイト目の下位7ビットに修飾7種）、残り27バイトを0埋め必須とする。`records::Header`、`Pst`、および`minase-trainer`の`pst::Base`は文字列ではなく検証済みの`Rules`を保持し、学習器の規則照合も`Rules`の等値比較で行う。ヘッダ全長が変わらないためMNSDの対局データ開始位置（152）もMNPTの本体検査和（`48..80`、オフセット80以降のSHA-256）も変わらない。 | ヘッダに可変長または長尺のUTF-8文字列欄を新設する案（正準文字列は最短79バイト、最長295バイト）は、ヘッダ長が変わってオフセット計算とMNPTのサイズ式が崩れるため採らない。19ビット集合に詰める案は排他群の未選択や複数選択の検証が別途要り、27バイトの余白がある中で節約の利益がないため採らない。MNPTを版3の32バイト文字列のまま残す案は、`pst train`等が新しい正準文字列（79〜295バイト）を書き出す際に32バイト上限で失敗するため採らない。 |
| 既存MNSD版3資産の別パス非破壊変換と一時スクリプトの撤去 | 作業機とNASにある既存のMNSD版3ファイルは、元ファイルを直接書き換えず（in-place禁止）、一時スクリプト`scripts/migrate_mnsd_v3_to_v4.py`で152バイトヘッダ全体を事前検証したうえで別ディレクトリへ版4ファイルを書き出し、オフセット40以降のバイト完全一致、`inspect`が出力する`rule_set`行と対応表期待値の一致および全対局再生、ならびに入出力SHA-256台帳で検証する。変換スクリプトは旧規則コードの有限対応表を持つため、対象資産の変換（または合成データ検証）完了後にマージ前に削除し、[単一形式版のADR](../../adr/keep-one-version-per-saved-format-and-allow-run-private-scratch-files.md)の「常設の変換コマンドを作らず版を1つに保つ」原則を守る。 | 元ファイルをin-placeで先頭152バイトだけ書き換える案は、[第3回強化学習計画](../alphazero-rl-3.md)が前提とするハードリンク共有元の不変性とSHA-256照合、および過去の学習記録に残る入力ファイルSHA-256との対応を壊すため採らない。[P型からA型への改名ADR](../../adr/rename-the-p-type-input-features-to-a.md)でも変換前のファイルをNASに残して別ファイルへ変換している。また変換機能を`minase`の常設サブコマンドにする案は、[単一形式版のADR](../../adr/keep-one-version-per-saved-format-and-allow-run-private-scratch-files.md)に反し本番バイナリに旧規則コード表が残り続けるため採らない。 |
| 対局ハーネス`manifest.json`の版9更新と正準性検査 | `minase match run`の`manifest.json`の`format_version`を8から9へ上げ、`canonical_rules`欄を従来の入力順`Vec<String>`から、`Rules::to_string()`が返す正準順の単一`String`へ改める。再開（`--resume`）時には`rules_source.parse::<Rules>()?.to_string() == canonical_rules`の整合も検査する。SPSAの`manifest.json`も同じく`canonical_rules: String`とし、再開時に同じ整合検査を行う（`spsa apply`は係数設定だけを読む既存契約を維持する）。 | `format_version`を8のままにする案は、版番号で旧実行ディレクトリを明示的に拒否する`match_runner/storage.rs`の契約に反するため採らない。また従来の`Vec<String>`は明示指定時に入力順のまま保存されており正準形になっていなかったため、`Rules`の正準文字列1本に統一して`rules_source`との一致を検査するほうが堅牢である。 |
| XBoard 4.9.1のヒープ領域外への書き込みに対する案内変更 | XBoard 4.9.1（およびWinBoard 4.9.1）では、`RuleSet`の指定に`-firstOptions`とEngine Settingsダイアログを案内せず、プリセット名を含め`-firstInitString`で`new`より前に`option RuleSet=<規則>`を送る手順へ`README.md`、`docs/guides/debugging.md`、および`docs/plans/cecp-xboard-human-play.md`を統一する。`EvalFile`は`-file`型でありXBoardの複写不具合を通らないため、引き続き`-firstOptions "EvalFile=<パス>"`で指定できる。 | `feature option="RuleSet -string "`の行末に300個以上の空白やダミー要素を付けてXBoard内部の`strdup`確保長を水増しする案は、外部GUI側のメモリ破壊バグに合わせてエンジンの標準CECP出力を歪める場当たり的な対処にあたるため採らない。 |

## 各論

### 用語

- **規則オプション（rule option）**：対局で採用する個々の規則選択を表す英語の要素表記である。排他群の選択を表すコロン区切りの`キー:値`（12種）と、追加の修飾規則を表すコロンなしのフラグ名（7種）の計19種からなる（競技規則書第31条の記録専用識別子`repetition:initiator-obligation`を除く）。旧称の「規則コード」に代えてこの語を使う。
- **規則セット（rule set）**：4つの排他群（各3種）から1つずつ選び、7種の修飾規則の採否を決めた完全な対局規則の組（Rustの`Rules`型、`3^4 × 2^7 = 10,368`通り）である。文字列表記では有効な規則オプションを`+`で連結した列、または単独のプリセット名で表す。そのうち着手と合法手生成だけに関わる部分（獅子排他3種、成り排他3種、および着手修飾6種の積`3 × 3 × 2^6 = 576`通り）を着手規則`MoveRules`と呼ぶ。
- **プリセット（preset）**：よく使う規則セットに付けた単独の別名であり、`JCSA`（日本中将棋連盟の規則のうち千日手だけを機械裁定可能な4回反復裁定に置き換えた構成）、`lishogi`（オンライン対局サイトLishogiの構成）、および`hachu`（先行の中将棋エンジンHaChuの既定構成）の3種を定める。
- **王駒（royal piece）**：王将、玉将、および醉象が敵陣で成った太子の総称である（競技規則書第20条）。王駒がすべて取られるか詰まされると敗北となる。
- **先獅子（lion counter-capture restriction）**：獅子以外の駒が相手の獅子を取った直後の1手に限り、相手側が獅子を取り返す着手を制限する規則（競技規則書第15条および第29条）である。常に適用される第14条（獅子で足のある非隣接獅子を取れない規則）と区別するため、英語キー名を`lion-counter`とする。
- **足（protection）と付け喰い**：足とは、対象となる獅子のいた升に味方の他の駒の利き（守りの制御）がついている状態をいう（競技規則書第13条第7〜9項は、直後に実際に取り返す手が先獅子等で禁じられる場合とも区別してこの守りの有無を定める）。付け喰いとは、1手で2段階移動できる駒（獅子、角鷹、および飛鷲）が第1段階で歩兵と仲人以外の駒を取り、続けて第2段階で獅子を取る着手であり、足条件つきの先獅子よりも優先して認められる（第16条）。
- **敵陣と最奥段の救済（last-rank rescue）**：相手陣側の奥4段を敵陣、最も奥の1段を最奥段と呼ぶ。最奥段の救済とは、成らないまま最奥段へ到達する前進駒（標準規則では歩兵、修飾規則では香車や仲人）に、相手駒を取らない着手でも成る機会を追加で認める規則（第19条および第30条）である。
- **駒枯れ（exhaustion）と裸玉（bare king）**：駒枯れは双方の王駒が1枚ずつで一方にだけ余分な駒が1枚残った終盤の勝敗と引き分けの裁定（第22条）であり、裸玉は盤上の有効な駒が王駒1枚だけになった側に対する即時裁定（第32条）である。

### 規則オプションの文法と全要素の対応

規則セットの入力文字列は、次のいずれかの形をとる。

1. プリセット名単独：`JCSA`、`lishogi`、または`hachu`（ASCIIの大小文字を区別しない）。プリセット名と`+`による他要素の連結（例として`JCSA+royal-capture-only`）は認めない。
2. `+`で連結した規則オプション列：4つの排他群（`lion-counter`、`promotion`、`repetition`、`exhaustion`）からそれぞれちょうど1つを含み、任意の修飾規則（7種）を各0回または1回含む列である。入力時の要素の並び順は自由とし、ASCIIの大小文字を区別しない。空文字列、先頭や末尾の`+`、連続する`++`、空白文字、および非ASCII文字はすべて拒否する。

全19個の規則オプションと競技規則書記録専用の1識別子、対応するRustの型とフィールド、および第19版までの旧規則コードの対応を次の表に定める。
表の並び順を`RuleOption::ALL`および`Display for Rules`の**正準順**とする。
正準順では、各排他群の選択の直後にその群に属する修飾規則を並べ、勝敗条件全体に関わる`royal-capture-only`を末尾に置く。
`Display for Rules`はプリセットに一致する規則セットであってもプリセット名へ短縮せず、常に小文字の正準順オプション列を`+`区切りで出力する。

| 正準順 | 区分 | 規則オプション表記 | `minase-core`の表現 | 第19版の旧表記 | 規則の要点（競技規則書の条文） |
|---|---|---|---|---|---|
| 1 | 獅子（排他） | `lion-counter:protected` | `LionRule::Protected` | `L0` | 非獅子による獅子捕獲の直後1手は、付け喰いを除き、足のある相手獅子をどの駒でも取れない（第15条、第16条、第29条） |
| 2 | 獅子（排他） | `lion-counter:protected-non-lion` | `LionRule::ProtectedNonLion` | `L0,L4` | 足条件つき先獅子の禁止を非獅子による捕獲だけに限定し、獅子による捕獲は第14条と第16条に従う（第29条） |
| 3 | 獅子（排他） | `lion-counter:unconditional-non-lion` | `LionRule::UnconditionalNonLion` | `L1` | 非獅子による獅子捕獲の直後1手は、足の有無を問わず非獅子で相手獅子を取れない（第29条） |
| 4 | 獅子（修飾） | `kirin-promotion-recapture` | `MoveRules::kirin_promotion_recapture` | `L2` | 麒麟が獅子を取って同じ着手で成った新獅子への直後の取り返しを認める（第29条） |
| 5 | 獅子（修飾） | `per-step-protection` | `MoveRules::per_step_protection` | `L3` | 2段階移動の第1段階で唯一の足である歩兵または仲人を取った直後に足消滅と判定する（第29条） |
| 6 | 成り（排他） | `promotion:standard` | `PromotionRule::Standard` | `P0` | 入陣時、敵陣内または出陣時の捕獲、再入陣、および歩兵の最奥段救済からなる標準の成り（第17〜19条、第30条） |
| 7 | 成り（排他） | `promotion:one-move-recovery` | `PromotionRule::OneMoveRecovery` | `P1` | 敵陣内で不成を選んだ後、敵陣内へもう1回動くと次の敵陣内非捕獲移動で成り権が回復する（第30条） |
| 8 | 成り（排他） | `promotion:zone-with-entry-delay` | `PromotionRule::ZoneWithEntryDelay` | `P2` | 始点または終点が敵陣なら非捕獲でも成れるが、入陣不成の直後1手番だけ非捕獲成りを待つ（第30条） |
| 9 | 成り（修飾） | `lance-last-rank-rescue` | `MoveRules::lance_last_rank_rescue` | `P3` | 香車にも最奥段での非捕獲による成りの機会を与える（第30条） |
| 10 | 成り（修飾） | `go-between-last-rank-rescue` | `MoveRules::go_between_last_rank_rescue` | `P4` | 仲人にも最奥段での非捕獲による成りの機会を与える（第30条） |
| 11 | 成り（修飾） | `deferred-pawn-last-rank-only` | `MoveRules::deferred_pawn_last_rank_only` | `P5` | 歩兵の最奥段非捕獲救済を廃し、入陣不成の歩兵は最奥段への成れる着手でのみ強制的に成る（第30条） |
| 12 | 成り（修飾） | `forced-last-rank-promotion` | `MoveRules::forced_last_rank_promotion` | `P6` | 歩兵と香車が成れる着手で最奥段へ到達するときは不成を認めず強制成りとする（第30条） |
| 対象外 | 反復（記録専用） | `repetition:initiator-obligation` | （提供しない） | `R0` | 日本中将棋連盟式千日手の仕掛け側変更義務。仕掛け側判定の条文上の曖昧さをコードで補わない方針（[R0不実装のADR](../../adr/do-not-implement-r0-repetition.md)）により規則書第31条の記録専用とし、`minase`は受理しない |
| 13 | 反復（排他） | `repetition:fourfold-draw` | `RepetitionRule::FourfoldDraw` | `R1` | 可逆手（成り、不成の歩香移動、および捕獲以外の着手）12手以上を前提に同一局面4回目で原則引き分け、片方のみ継続攻撃なら負けと裁定する（第31条） |
| 14 | 反復（排他） | `repetition:forbid-any` | `RepetitionRule::ForbidAny` | `R2` | 同じ手番の既出局面を再現する着手を不合法とする（第31条） |
| 15 | 反復（排他） | `repetition:forbid-fourth` | `RepetitionRule::ForbidFourth` | `R3` | 同じ手番の既出局面の4回目の出現を生じさせる着手だけを不合法とする（第31条） |
| 16 | 駒枯れ（排他） | `exhaustion:standard` | `ExhaustionRule::Standard` | `E0` | 王駒1枚ずつと余分な1枚での1手取り返し猶予および歩仲人成り要件つき駒枯れ裁定（第22条、第32条） |
| 17 | 駒枯れ（排他） | `exhaustion:none` | `ExhaustionRule::None` | `E2` | 駒枯れおよび裸玉による裁定を行わない（第32条） |
| 18 | 駒枯れ（排他） | `exhaustion:immediate-bare-king` | `ExhaustionRule::ImmediateBareKing` | `E3` | 各着手完了時に第32条の条件（相手王駒への直後の捕獲脅威がなく、相手駒を取り返して相裸玉になる余地もないこと等）を満たす裸玉側の敗北と双方裸玉の引き分けを即時裁定する（第32条） |
| 19 | 終局（修飾） | `royal-capture-only` | `Rules::royal_capture_only` | `E1` | 詰みでは終局を裁定せず、最後の王駒が実際に取られるまで対局を続ける（第32条） |

正準出力文字列の最短長は79バイト（`lion-counter:protected+promotion:standard+repetition:forbid-any+exhaustion:none`）、最長は295バイト（各排他群の最長表記`lion-counter:unconditional-non-lion`、`promotion:zone-with-entry-delay`、`repetition:fourfold-draw`、`exhaustion:immediate-bare-king`の4個と全修飾7個の計11要素を`+`10個で連結した文字列）である。
3つのプリセット定数とその正準出力文字列（バイト長）は次のとおりである。

- `Rules::JCSA`（プリセット名`JCSA`、86バイト）：
  `lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard`
- `Rules::LISHOGI`（プリセット名`lishogi`、178バイト）：
  `lion-counter:unconditional-non-lion+kirin-promotion-recapture+promotion:standard+lance-last-rank-rescue+repetition:fourfold-draw+exhaustion:immediate-bare-king+royal-capture-only`
- `Rules::HACHU`（プリセット名`hachu`、187バイト）：
  `lion-counter:unconditional-non-lion+per-step-protection+promotion:standard+deferred-pawn-last-rank-only+forced-last-rank-promotion+repetition:forbid-any+exhaustion:none+royal-capture-only`

### `minase-core`の公開型とエラー分類

`crates/minase-core/src/rules/`の公開項目を次のとおり定める。

```rust
pub enum LionRule {
    Protected,
    ProtectedNonLion,
    UnconditionalNonLion,
}

pub enum PromotionRule {
    Standard,
    OneMoveRecovery,
    ZoneWithEntryDelay,
}

pub enum RepetitionRule {
    FourfoldDraw,
    ForbidAny,
    ForbidFourth,
}

pub enum ExhaustionRule {
    Standard,
    None,
    ImmediateBareKing,
}

pub enum RuleGroup {
    LionCounter,
    Promotion,
    Repetition,
    Exhaustion,
}

pub enum RuleOption {
    LionCounterProtected,
    LionCounterProtectedNonLion,
    LionCounterUnconditionalNonLion,
    KirinPromotionRecapture,
    PerStepProtection,
    PromotionStandard,
    PromotionOneMoveRecovery,
    PromotionZoneWithEntryDelay,
    LanceLastRankRescue,
    GoBetweenLastRankRescue,
    DeferredPawnLastRankOnly,
    ForcedLastRankPromotion,
    RepetitionFourfoldDraw,
    RepetitionForbidAny,
    RepetitionForbidFourth,
    ExhaustionStandard,
    ExhaustionNone,
    ExhaustionImmediateBareKing,
    RoyalCaptureOnly,
}

pub struct MoveRules {
    pub lion: LionRule,
    pub kirin_promotion_recapture: bool,
    pub per_step_protection: bool,
    pub promotion: PromotionRule,
    pub lance_last_rank_rescue: bool,
    pub go_between_last_rank_rescue: bool,
    pub deferred_pawn_last_rank_only: bool,
    pub forced_last_rank_promotion: bool,
}

pub struct Rules {
    pub moves: MoveRules,
    pub repetition: RepetitionRule,
    pub exhaustion: ExhaustionRule,
    pub royal_capture_only: bool,
}
```

- `MoveRules::standard()`は`LionRule::Protected`と`PromotionRule::Standard`を持ち全修飾を`false`とした定数関数として維持し、`Rules`には`Rules::JCSA`、`Rules::LISHOGI`、`Rules::HACHU`の3定数と、正準順で有効なオプションを返す`Rules::options(self) -> Vec<RuleOption>`および`Rules::adopts(self, RuleOption) -> bool`を置く。
- `RuleGroup`の`Display`は入力のキー名に合わせて`lion-counter`、`promotion`、`repetition`、`exhaustion`を返す。
- `FromStr for Rules`のエラー型`RuleSetParseError`は、次の5列挙子を持つ単一の公開列挙型とする（旧`RuleCodeParseError`と`RulesError`は削除する）。
  1. `UnknownOption { input: String }`：空入力、`+`で分割した要素が空（先頭や末尾の`+`および`++`）、空白や非ASCIIを含む要素、未知のキーや値、フラグに`:`を付けた要素、および未提供の`repetition:initiator-obligation`に対して、該当要素（空入力時は`""`）の原文を保持して返す。
  2. `PresetMustBeAlone { preset: &'static str }`：`+`を含む入力の要素にプリセット名が現れた場合に、正準プリセット名（`"JCSA"`、`"lishogi"`、`"hachu"`）を返す。
  3. `Duplicate(RuleOption)`：同じオプションが2回以上現れた場合に返す。複数の重複があるときは、左から走査して2回目の出現が最も早く現れたオプションを返す（例として`a+b+b+a`では`b`）。
  4. `Conflicting { first: RuleOption, second: RuleOption }`：同じ`RuleGroup`に属する異なる排他オプションが複数指定された場合に返す。同一群に3つすべてが指定されたときは、`RuleOption::ALL`の正準順で最初の2つを`first`と`second`（`first < second`）とする。
  5. `Missing(RuleGroup)`：4つの`RuleGroup`のうち指定されていない群がある場合に返す。
- 複数の誤りを含む入力に対してエラー報告を決定的に保つため、検証順序は（1）左から順の各要素の字句とプリセット混在の検査、（2）2回目の出現位置が最も早い重複`Duplicate`、（3）`RuleGroup`順（`LionCounter`、`Promotion`、`Repetition`、`Exhaustion`）で最初に現れる同一群内の競合`Conflicting`、（4）同じ`RuleGroup`順で最初に現れる欠落`Missing`の順とする。
- `minase`クレート側では、探索で使う反復規則の種類を表す公開型`SearchRepetition`（`crates/minase/src/search/snapshot.rs`）の列挙子を`FourfoldDraw`、`ForbidAny`、`ForbidFourth`へ改名する。プロトコル非依存の対局状態機械`Engine`（`crates/minase/src/protocol/engine.rs`）の構築と規則変更は`Engine::new(Rules) -> Self`および`EngineCommand::SetRules(Rules)`へ簡素化し、`active_rule_codes`、`pending_rule_codes`、`canonical_rules_text`、および`RejectReason::InvalidRules`を削除して、独自照会`state`は`engine.active_rules()`の`Display`を出力する（`RuleSet`未設定状態は現行と同じく`UsiProtocol`と`CecpProtocol`の`engine: Option<Engine>`が`None`であることで表す）。
- 合法手生成の規則関係テスト（`crates/minase-core/src/movegen/tests/relations/`）では、旧`L4`の排他3択への統合に伴い、`relations/lion.rs`の条件分岐を3択へ移すとともに、獅子規則を変えても非獅子捕獲と共通移動形の成否が変わらないことを確かめる不変関係`F2`（`relations/frames.rs`）で、`LionRule`の3列挙子間の3対すべて（`(Protected, ProtectedNonLion)`、`(Protected, UnconditionalNonLion)`、`(ProtectedNonLion, UnconditionalNonLion)`）を「排他群内の1選択変更」に含める（成り規則を変えても移動形の集合が変わらないことを確かめる関係`F1`が`PromotionRule`の3対すべてを検査しているのと同じ扱い）。獅子修飾2種が`2^2 = 4`通り、成り規則が`3 × 2^4 = 48`通りあるため、獅子排他の1対あたり`4 × 48 = 192`対、獅子修飾1種の真偽反転あたり`3 × 2 × 48 = 288`対となり、`F2`の検査対数は従来の960対（`192 × 2 + 288 × 2`）から192対増えて1,152対（`192 × 3 + 288 × 2`）になる。内部モジュール名や型名に残る旧記号（4回反復裁定履歴の`game/repetition/r1.rs`と`R1History`、拡張SFENのエラー文言における旧成りコード名など）もすべて新名称へ改める。

### 二進形式（MNSD版4とMNPT版4）および対局記録（manifest版9）

MNSD（`crates/minase/src/training/records.rs`、ヘッダ全長152バイト中オフセット`8..40`）とMNPT（`crates/minase/src/eval/pst/format.rs`、ヘッダ全長80バイト中オフセット`16..48`、オフセット`4..8`が版番号`u32`、オフセット`48..80`がオフセット80以降の本体SHA-256）の双方で、`FORMAT_VERSION`を`3`から`4`へ引き上げ、それぞれの32バイト規則区画を次の共通二進レイアウトに変更する。

| 区画内の相対位置 | 型 | 内容と有効値 | 拒否する値 |
|---|---|---|---|
| `0` | `u8` | `LionRule`：`1`＝`Protected`、`2`＝`ProtectedNonLion`、`3`＝`UnconditionalNonLion` | `0`、または`4`以上 |
| `1` | `u8` | `PromotionRule`：`1`＝`Standard`、`2`＝`OneMoveRecovery`、`3`＝`ZoneWithEntryDelay` | `0`、または`4`以上 |
| `2` | `u8` | `RepetitionRule`：`1`＝`FourfoldDraw`、`2`＝`ForbidAny`、`3`＝`ForbidFourth` | `0`、または`4`以上 |
| `3` | `u8` | `ExhaustionRule`：`1`＝`Standard`、`2`＝`None`、`3`＝`ImmediateBareKing` | `0`、または`4`以上 |
| `4` | `u8` | 修飾ビット集合：`bit 0`（`0x01`）＝`kirin_promotion_recapture`、`bit 1`（`0x02`）＝`per_step_protection`、`bit 2`（`0x04`）＝`lance_last_rank_rescue`、`bit 3`（`0x08`）＝`go_between_last_rank_rescue`、`bit 4`（`0x10`）＝`deferred_pawn_last_rank_only`、`bit 5`（`0x20`）＝`forced_last_rank_promotion`、`bit 6`（`0x40`）＝`royal_capture_only` | `bit 7`（`0x80`）が1 |
| `5..32` | `u8[27]` | 予約領域（すべて`0`） | 1バイトでも非`0` |

- 符号化と復号の関数は`crates/minase/src/`内の非公開共通モジュールに置き、列挙子の暗黙の判別値キャスト（`as u8`）に依存せず明示的な`match`で相互変換する。先頭5バイトの既知値は、`Rules::JCSA`が`[0x01, 0x01, 0x01, 0x01, 0x00]`、`Rules::LISHOGI`が`[0x03, 0x01, 0x01, 0x03, 0x45]`（`0x45 = 0x01 + 0x04 + 0x40`）、`Rules::HACHU`が`[0x03, 0x01, 0x02, 0x02, 0x72]`（`0x72 = 0x02 + 0x10 + 0x20 + 0x40`）となる。
- `records::Header::new`は第1引数を`String`から`Rules`へ変更し、`Header::rule_set(&self) -> &str`ならびに文字列解析由来のエラー列挙子（`InvalidRuleSetName`、`InvalidEncodedRuleSetName`、`RuleSetParse`、`Rules`）を廃止し、二進規則欄の不正値を表す専用エラー（未定義の群番号、未定義の修飾ビット、非0予約バイト）へ置き換える。`minase data selfplay inspect`、`minase-trainer/src/identity.rs`、および`tools/train/zero/mnsd_reader`（MCTS用Python学習器にMNSDを読み込ませるRust拡張モジュール）の辞書出力は、表示キー名`rule_set`を保ったまま`header.rules().to_string()`の正準文字列を出力する（版4では入力時にプリセット名で指定した場合も保存時に`Rules`へ正規化されるため、読み出し時は常に正準文字列が返る）。
- `Pst::from_weights`および`Pst::from_weights_with_fm`も規則引数を`&str`から`Rules`へ変更し、`Pst::rules(&self) -> Rules`を返すように改める。`minase-trainer`の`pst::Base`（`crates/minase-trainer/src/pst/base.rs`）も`Rules`を保持し、PST、FM、および同時学習における教師データとの規則一致検査は`header.rules() != base.rules()`の型比較で行い、`fm/convert.rs`の`ScaleReport::format_version`も`4`へ更新する。
- リポジトリ同梱の`crates/minase/nets/{pst,pst-init,nnue-epoch0-pst}.bin`（いずれも現行ヘッダに`L0,P0,R1,E0`が記録されている）は版番号`4..8`を`4`に、規則欄`16..48`を`Rules::JCSA`の32バイト表現に更新する（オフセット80以降の本体と`48..80`の本体SHA-256は不変である）。また`tools/train/zero/fixtures/zero-selfplay-small.mnsd`（現行ヘッダに`L1,L2,P0,P3,R1,E1,E3`が記録されている32局、訓練対象4,401局面、終局時の項目を含めた総項目数`entry_count = 4,433`の試験ファイル）も先頭40バイトを版4の`Rules::LISHOGI`表現へ更新し、`docs/guides/file-formats.md`と`docs/guides/pst-training.md`の由来記述にヘッダ版4変換の事実を追記する。
- `scripts/vast/nnue/generation_chain.py`の直接二進ヘッダ読取関数は、MNSD版4の版番号`4`と`8..40`が`Rules::LISHOGI`の固定32バイト定数と一致することを検査する形に改める。一方、`inspect`のテキスト出力を`scripts/vast/common/common.py`経由で照合する`generation_chain.py`および`teacher_generation.py`の期待値辞書は、`Rules::LISHOGI`の新しい正準文字列に更新する。
- `minase match run`の`manifest.json`（`crates/minase/src/bin/minase/match_runner/storage.rs`）は`FORMAT_VERSION`を`9`へ引き上げ、`canonical_rules`の型を`Vec<String>`から`String`（`rules.to_string()`の正準文字列）へ変更し、再開（`--resume`）時に`rules_source.parse::<Rules>()?.to_string() == canonical_rules`を検証して不一致を専用エラーで拒否する。`minase spsa`の`manifest.json`（`spsa_runner/storage.rs`）も同じく`canonical_rules: String`とし、再開時のエンジン起動前に同じ一致検査を行う。`scripts/match/resign_diagnosis.py`の抽出条件および`scripts/haitaka/haitaka_usi.py`の`RuleSet`検証（重複を黙って潰していた`frozenset`比較を廃止し、重複や未知要素を拒否する厳密解析へ変更）も新表記へ更新する。

作業機とNASにある既存のMNSD版3ファイル群の変換は、次の安全条件を満たす一時Pythonスクリプト`scripts/migrate_mnsd_v3_to_v4.py`で行う。

1. **事前全件152バイト検証と容量確認**：書き込みを一切始める前に、指定された全入力ファイルについて（a）入力パスと出力パスが異なる実体であり出力確定先のパスにまだファイルが存在せず出力先同士も重複しないこと、（b）先頭152バイトの版3ヘッダ全体（`MNSD`マジック、版番号3、NUL埋め規則に従う32バイト規則文字列が既知の有限対応表に含まれること、40桁16進ASCIIの生成コミット、`0..=2`の教師種別、`113..120`の7バイト全0予約領域、および探索なし教師での検査和と探索規模の全0制約）が妥当であること、（c）出力先ファイルシステムの空き容量が入力総バイト数を上回ることを確かめる。1件でも違反があれば1ファイルも書かずに終了コード非0で停止する。
2. **既存ファイルを上書きしない原子的出力と個別規則照合**：ファイルごとに同一出力ディレクトリ内の一時ファイルへ版4ヘッダとオフセット40以降の本体を書き出し、（a）出力バイト長が入力と等しいこと、（b）オフセット`40..EOF`のSHA-256が入力の`40..EOF`と一致すること、（c）新しい`minase data selfplay inspect`が終了コード0で完走し、その出力の`rule_set:`行が対応表で変換した期待正準文字列と完全一致し、`games:`および`entries:`（終局項目込みの`entry_count`）がヘッダ値と一致することを検証する。検証通過後に`fsync`し、既存パスを上書きしないハードリンク確定操作（`os.link`後に一時ファイルを`os.unlink`）で確定ファイル名へ切り替える。途中失敗時は一時ファイルを消去し、確定済みファイルは残したうえで失敗箇所を報告する。変換後ディレクトリには変換した`.mnsd`ファイル群と変換台帳だけを置き、旧規則文字列を持つ生成時の`config.json`は複製しない。
3. **変換台帳とマージ前の撤去**：各ファイルの入力パス、入力全体SHA-256、出力パス、出力全体SHA-256、期待正準規則文字列、対局数`game_count`、および終局時の着手なし項目を含む総項目数`entry_count`を台帳（`docs/measurements/english-rule-options/`配下）へ記録する。旧規則コード表を含む本スクリプトと単体テストはマージ前に削除する。もし実データの変換を別マイルストーンの着手直前へ延期する場合は、合成版3ファイルでの変換検証記録を`docs/measurements/english-rule-options/`へ保存するとともに、削除直前のコミットハッシュならびにスクリプトの取得と実行の手順を新規のMNSD版4 ADRの「結果」節に記録する。

### CECPおよびXBoard 4.9.1の文字列オプション越境への対処

事前調査でDebian収録のXBoard 4.9.1一次ソース（`https://salsa.debian.org/games-team/xboard`、タグ`upstream/4.9.1`、コミット`346867ba8253b949d393f64ebb0d509adde68bac`）を確認した結果、XBoardおよびWinBoardの文字列型エンジンオプション処理に確保したヒープ領域を越えて書き込む不具合があることが確定した。

- XBoardのオプション宣言解析関数`StringFeature`（`backend.c` 17,166〜17,181行）は、エンジンから`feature option="RuleSet -string "`を単独行で受信した際、`option="`直後から行末までの文字列（`RuleSet -string "`の17バイト＋終端NULの計18バイト）だけをC標準関数`strdup`でヒープに確保し、既定値の位置ポインタ`opt->textValue`を同じ18バイト領域内のオフセット16（残り容量2バイト）に設定する。
- その後、起動引数`-firstOptions "RuleSet=<値>"`（`ParseOption`、`backend.c` 17,254〜17,265行）またはGUIメニューのEngine Settingsダイアログ（Linux GTK版は`dialogs.c` 170〜179行、Windows用WinBoard版は`winboard/wsettings.c` 381〜418行）で値を設定すると、XBoardは領域を再確保しないまま、メッセージバッファ長定数`MSG_SIZ`（512バイト）から`RuleSet -string `の16バイトを引いた496バイトを上限として、既存の18バイト領域内の残り2バイトしかない`opt->textValue`へ終端NUL込みで`safeStrCpy`で書き込む。
- その結果、長さ`L`バイト（終端NUL込み`L + 1`バイト）の値を設定すると、残り容量2バイトとの差である`L - 1`バイトだけ確保要求長を越えて書き込む。x86-64のglibcメモリアロケータでは18バイト要求で実際に使えるユーザ領域が24バイトになるため、従来の`JCSA`（4バイト、3バイト越境）では隣接領域の破壊が表面化しなかったと推論されるが、79〜295バイトの新しい正準文字列では78〜294バイト越境して確実にヒープを破壊する（なお同じ理由で`feature`行末に空白等を足して回避しようとすると約300バイトもの水増しが必要になり不適切である）。さらにGTK版のEngine Settings入力欄は既定で205文字に制限されており（`gtk/xoptions.c` 1,458行、1,516行）、最長295バイトの正準文字列を入力できない。
- 一方、評価関数ファイルのパスを指定する`-file`型オプションの`EvalFile`は`ParseOption`の`switch (opt->type)`に分岐がなく（`backend.c` 17,259〜17,272行）、`opt->textValue`への複写自体が行われないまま最初の`new`より前に`option EvalFile=<パス>`が送信される。またXBoardが毎局の開始位置でエンジン標準入力へそのまま送る初期化文字列引数`-firstInitString`（既定値はCECPの対局開始コマンド`new`と着手に乱数で揺らぎを加える`random`コマンドを並べた`"new\nrandom\n"`、`common.h` 214行および`backend.c` 10,852行`InitChessProgram`）は、`ParseOption`も`opt->textValue`も一切通らない。さらにUCI/USIエンジンをCECPへ仲介する外部アダプターUCI2WB 4.1（Debian `4.1+git200714`）はGUIからの受信行を254バイト固定バッファで切り詰めるため、最長295バイトの正準文字列を扱えない。

以上に基づき、minaseのCECP出力自体は標準仕様どおり`feature option="RuleSet -string "`を維持したうえで、文書と検証を次のとおり改める。

- `docs/research/xboard-4-9-1.md`に上記のヒープ領域外への書き込み、GTK版205文字上限、およびUCI2WB 254バイト制限の事実（版、ファイル名、および行番号つき）を追記する。
- `README.md`、`docs/guides/debugging.md`、および起案中の`docs/plans/cecp-xboard-human-play.md`におけるXBoardおよびWinBoardの起動案内を、`EvalFile`は`-firstOptions "EvalFile=<パス>"`、`RuleSet`はプリセット名か明示オプション列かを問わず`-firstInitString`で`new`の前に`option RuleSet=<規則>`を置く形（POSIXシェルでは`-firstInitString $'option RuleSet=<規則>\nnew\n'`、シェル展開を使わない設定ファイルやWinBoard引数ファイルでは改行区切り文字列。minaseはCECPの`random`を無視するため省略してよい）に改め、XBoard 4.9.1では`RuleSet`に`-firstOptions`とEngine Settingsダイアログを使わない旨の注意書き、およびUCI2WB経由は対象外である旨を明記する。

### 文書とADRの更新方針

1. **競技規則書`docs/rules/chu-shogi.md`（第20版）**
   - 表題を第20版に更新する（前述のとおり規則書の読みの提案が先に採用された場合は第21版とする）。
   - 第29条の表を排他3択（`lion-counter:protected`、`lion-counter:protected-non-lion`、`lion-counter:unconditional-non-lion`）と修飾2種（`kirin-promotion-recapture`、`per-step-protection`）に再構成し、表見出しの「コード」を「規則オプション」へ改める。第29条末尾にある参照資料記号「E1およびE2の原文」は第11章の英語文献`［E1］`と`［E2］`を指す書誌記号であり旧規則コード`E1`や`E2`とは無関係なため、角括弧付きの`［E1］および［E2］`に表記を揃えて区別を明確にする。
   - 第30条、第31条（記録専用の`repetition:initiator-obligation`を含む）、および第32条の表と本文を新しい規則オプション名へ改める。
   - 第33条の見出しを「規則オプションとプリセットの表示」へ改め、`キー:値`とフラグを`+`で連結する文法、排他4群の必須明示、正準順、大小文字を区別しないこと、3つのプリセット（第5項`JCSA`、第6項`lishogi`、第7項`hachu`）、第3項の文章中略記（ハイフンを含むオプション名と紛れないよう`－`記号の略記を廃止して「標準規則で千日手を`repetition:fourfold-draw`に置き換え`lance-last-rank-rescue`を加えた構成」のように言葉または`＋`追加だけで書く形へ整理する）、および第8項の岡崎規則例を更新する。
   - 第8条、第15条、第19条、第21条、第22条、第25条、第27条第4項、第11章（詰み探索）、および第12章（参考文献）にある旧規則コードの言及を新名称へ更新する。
   - 末尾の付則として「第19版までの規則コードと第20版の規則オプションの対応表」を加え、凍結済みの過去文書を読む手がかりを残す（`L1`は第7版まで駒種無限定の禁止であり第8版で非獅子限定へ訂正されたこと、および`R2`は第8版まで4回目出現禁止の緩和方式を含み第9版で`R3`へ分離されたことの版数注記を添える）。

2. **規範文書、手引き、設計書、および提案**
   - ルートの`README.md`、`crates/minase/README.md`、`CONTRIBUTING.md`、`CLAUDE.md`、`docs/README.md`を更新する。
   - `docs/guides/file-formats.md`（MNSD版4、MNPT版4、対局ハーネス`manifest.json`版9、およびフィクスチャ由来注記）、`docs/guides/usi-extensions.md`、`docs/guides/usi-commands.md`、`docs/guides/testing-minase-rules.md`、`docs/guides/testing-operations.md`、`docs/guides/debugging.md`（`random-play`の代表規則セット一覧へ`lion-counter:protected-non-lion`と`hachu`を追加）、`docs/guides/sprt.md`と`docs/guides/sprt-reference.md`（HaChu戦の`--rules hachu`化、および旧コミットとの対戦では両版に共通するプリセット（v3.0.0以降との対戦では`JCSA`と`lishogi`、v2.6.0との対戦では`lishogi`）だけがそのまま使え、非プリセット規則での比較は移行前の同一基準で測る旨の記載）、`docs/guides/alphazero-training.md`、`docs/guides/alphazero-training-reference.md`、`docs/guides/nnue-training.md`、`docs/guides/nnue-training-operations.md`、`docs/guides/pst-training.md`、ならびに`docs/research/usi-lishogi.md`を更新する。
   - 起案中、進行中、または待機中の設計書（`docs/plans/`直下の全ファイル）および未凍結の提案（`docs/proposals/`直下の該当ファイル）に現れる現行仕様としての規則表記と依存記述を更新する。

3. **ADRの整理（マイルストーン完了時、1決定1ファイル）**
   - 置き換え1：既存の[規則型のADR](../../adr/archive/represent-rule-sets-as-algebraic-data-types.md)を`docs/adr/archive/`へ移し、着手規則`MoveRules`と対局規則`Rules`の2層代数的データ型構造を引き継ぎつつ、`LionRule`の排他3択統合、英語`key:value`＋`+`文法、`hachu`を含む3プリセット、および`FromStr for Rules`への解析入口単一化を定める新ADRを作成する。
   - 置き換え2：既存の[MNSD連鎖形式のADR](../../adr/archive/record-teacher-data-and-unsearched-games-as-chained-games.md)（版3の文字列規則欄を規定）を`docs/adr/archive/`へ移し、対局単位の連鎖構造を引き継ぎつつMNSD版4とMNPT版4の共通5バイト二進`Rules`符号化および既存版3資産の別パス一度限り変換を定める新ADRを作成する。
   - 置き換え3：既存の[Zero学習器のlishogi限定ADR](../../adr/archive/read-lishogi-mnsd-into-the-zero-trainer-and-build-control-planes-in-a-rust-extension.md)（MNSDから名前と旧コード列の双方を受理すると規定）を`docs/adr/archive/`へ移し、MNSD版4の二進復号後の`Rules::LISHOGI`一致検査へ改めた新ADRを作成する。
   - ステータス行注記：[R0不実装のADR](../../adr/do-not-implement-r0-repetition.md)（旧記号表記の注記）および[規則必須指定のADR](../../adr/require-the-rule-set-through-the-protocol-and-keep-no-default.md)（XBoard起動案内を`-firstOptions`から`-firstInitString`へ変更した注記）のステータス行に参照注記を追記し、`docs/adr/README.md`の「用語」節と索引を更新する。

### 関連リポジトリの追従計画

現在公開済みの版は`minase-core 0.6.1`と`minase 3.9.0`であるため、[リリースの手引き](../../guides/release.md)の版数規則（0.x系のライブラリは互換性を壊す変更でマイナー版上げ、1.x以降のエンジンはメジャー版上げ）に従い、次期公開版は`minase-core 0.7.0`および`minase 4.0.0`となる。
crates.ioへの公開は取り消せないため、公開前の疎通確認と公開後の依存版確定を次の2段階に分けて進める。

1. **正式公開前の追従実装とリリース候補確認**
   - **`minase-chushogi-ui`**：`src/rules.ts`の`RuleSelection`型を`lion: "protected" | "protected-non-lion" | "unconditional-non-lion"`、`promotion: "standard" | "one-move-recovery" | "zone-with-entry-delay"`、`repetition: "fourfold-draw" | "forbid-any" | "forbid-fourth"`、`exhaustion: "standard" | "none" | "immediate-bare-king"`、`extras: readonly RuleExtra[]`（7種の修飾フラグ名）へ変更し、`PRESETS`と`serializeRuleSet`の出力をRust側の`Display for Rules`と完全一致する`+`区切り正準文字列へ更新する。`parseRuleSet`は3プリセットと`+`区切りオプション列をASCIIの大小文字を区別せずに解析し、大小文字変換の前に空白と非ASCII文字を拒否する（Unicodeの`ſ`や`K`がASCIIへ畳み込まれるのを防ぐため）。あわせてコンマ分割や`+`から`,`への置換を直接行っている`src/rule-settings-view.ts`を`+`区切りへ書き換え、URLクエリ文字列を扱う箇所ではWHATWG URL仕様でクエリ内の生の`+`が空白へ復号されるのを防ぐため必ず`URLSearchParams`を通して`%2B`と`%3A`へ符号化する。全単体テストを更新してコミットSHAを確定する。
   - **`minase-gui`と`tools/lishogi-bot/`での公開前手動確認**：`minase`の`master`マージ後にリリース候補またはローカルの`[patch.crates-io]`と対象バイナリを用意し、`minase-gui`（`src/main.rs`の`parse::<Rules>()`化、`minase-chushogi-ui`の新SHA取り込み、Webテストと`web/e2e/launcher.test.ts`の更新）から候補バイナリをUSIで起動して、`state rules`の照合と1局以上の対局進行を確認する。あわせて、`tools/lishogi-bot/`の統合テストおよびコンテナ内の`--self-check`でも、`RuleSet`に`lishogi`を指定した握手（接続直後の初期通信）と`EvalFile`の読み込みが通ることを確認する。

2. **crates.io正式公開後の依存版固定と配備反映**
   - `minase-core 0.7.0`と`minase 4.0.0`をcrates.ioへ公開した後、`minase-chushogi-wasm`（`Cargo.toml`の`minase = "=4.0.0"`と`minase-core = "=0.7.0"`、`package.json`の`minase-chushogi-ui`新SHA、`crates/rules/src/queries.rs`の`rules.parse::<Rules>()`化、`site/`と`site/public/deep/*.usi`更新、およびRustの`Display for Rules`とTypeScriptの`serializeRuleSet`の全組み合わせ一致テスト追加）、`minase-gui`（`Cargo.toml`の`minase-core = "0.7"`と`Dockerfile`の`ARG MINASE_VERSION=v4.0.0`更新）、および本リポジトリの`tools/lishogi-bot/`（`Dockerfile`で取得するエンジン版数の更新）への変更を順次コミットする。

## 実装フェーズ

各フェーズの完了時点でワークスペース全体および独立Rust拡張`mnsd_reader`のビルドとテストが通る状態を保つ。
`minase-core`の`Display for Rules`出力を先に英語化すると、MNSD版3とMNPT版3の32バイト制限に引っかかって下流クレートが失敗するため、二進形式の版4化を文字列切替より先に行う。

### フェーズ0：競技規則書第20版とXBoard調査メモの改訂

- `docs/rules/chu-shogi.md`を第20版へ改訂し、第29〜33条の規則オプション定義、`hachu`プリセット、本文各条の参照、および付則の新旧対応表を整備する。
- `docs/research/xboard-4-9-1.md`へXBoard 4.9.1の文字列型オプション越境、GTK版205文字上限、およびUCI2WB 254バイト制限の調査事実を追記する。
- **完了条件**：`python3 scripts/ci/check_doc_links.py`が通り、両文書の推敲を終えていること。

### フェーズ1：MNSD版4とMNPT版4の二進符号化導入および一時変換スクリプト作成

- `crates/minase/src/`に、移行前の`Rules`型（この時点では`LionRule::L0 { l4 }`と`LionRule::L1`で3状態を表現）に対する5バイト＋0埋め予約27バイトの二進符号化と復号の共通モジュールを実装し、`training/records.rs`（MNSD版4、`Header::new(Rules, ...)`）、`eval/pst/format.rs`（MNPT版4、`Pst::rules(&self) -> Rules`）、`minase-trainer`（`pst::Base`の`Rules`化、`fm/convert.rs`の`format_version: 4`化、および任意文字列を格納していた旧MNPTテストの更新）、ならびに`tools/train/zero/`（`mnsd_reader`とPython側の合成MNSD生成ヘルパーおよび入力原文保持を前提にしていたテストの正準出力期待値への更新）を切り替える（この時点では`Rules::Display`自体はまだ旧正準文字列のまま保つ）。
- リポジトリ同梱の`crates/minase/nets/{pst,pst-init,nnue-epoch0-pst}.bin`と`tools/train/zero/fixtures/zero-selfplay-small.mnsd`、および`scripts/vast/nnue/generation_chain.py`の直接二進ヘッダ読取部を版4へ更新し、`docs/guides/file-formats.md`のMNSDとMNPTの行および由来記述を版4へ更新する。
- 既存MNSD版3ファイルを別パスへ非破壊変換して検証する一時スクリプト`scripts/migrate_mnsd_v3_to_v4.py`とその単体テスト`scripts/test_migrate_mnsd_v3_to_v4.py`を作成する。
- **完了条件**：共通二進モジュールの全10,368通り往復テスト、各排他値と各修飾ビット単独の既知バイト列テスト（`Rules::JCSA`、`Rules::LISHOGI`、およびHaChu相当構造体リテラルを含む）、境界値拒否テスト、同梱バイナリ読込テスト、変換スクリプトの単体テスト（既存出力パスの上書き拒否を含む）、`cargo nextest run --workspace`、`cargo test --manifest-path tools/train/zero/mnsd_reader/Cargo.toml`、および`tools/train/zero`の`tests.strict_run`がすべて通ること。

### フェーズ2：`minase-core`公開API、英語オプション文法、および全コードと直結仕様文書の一括切替

- 最初に`crates/minase-core/src/rules/`の型名、列挙子名、フィールド名、`LionRule`の排他3択統合、および`Rules::HACHU`を導入して`minase-core`（関係テスト`relations/lion.rs`および`F2`の1,152対を含む）と下流クレートの型参照を更新し、続けて`RuleOption`、`RuleGroup`、`FromStr for Rules`、`RuleSetParseError`、および新しい英語`key:value`＋`+`文字列文法へ切り替えて旧`RuleCode`、`parse_rule_set`、`Rules::from_codes`を削除する。
- `minase`全体（`Engine::new(Rules)`、`UsiProtocol`の余剰語拒否、`CecpProtocol`の改行限定除去、`SearchRepetition`、`match_runner`の`manifest.json`版9と再開時の正準一致検査、`spsa_runner`、各データ生成器、公開英語rustdoc）、`minase-trainer`全体（学習引数検査テストからの不要な実学習ステップ分離を含む）、`tools/train/zero/`、`scripts/`全体（`vast/`のテキスト期待値、`haitaka_usi.py`の厳密検査、`resign_diagnosis.py`、`hachu/`、`bench/`）、ならびに非公開モジュール名、内部型名、テスト関数名、および内部コメントの旧記号を更新する。
- コード変更と同じコミットで整合が必要な仕様文書（`docs/guides/file-formats.md`の`manifest.json`版9行、`docs/guides/usi-extensions.md`、`docs/guides/usi-commands.md`、`docs/research/usi-lishogi.md`、`crates/minase/README.md`）を更新する。
- **完了条件**：全10,368通りの文字列往復テスト、19要素それぞれの個別対応テスト、576通りの規則関係テスト、全クレートのテストとdoctest、`mnsd_reader`のRustテスト、Python全テスト、`check_bench_unchanged.py --direct`によるαβ探索およびPV-MCTS（方策と価値のニューラルネットワークを用いるモンテカルロ木探索）の`bench`一致、複数規則での固定シード`random-play`一致、ならびに一時変換スクリプト2ファイルを除いた全コード上の旧識別子残存検査を通過すること。

### フェーズ3：残りの開発文書、手引き、他設計書、およびXBoard実機疎通の確認

- `README.md`、`CONTRIBUTING.md`、`CLAUDE.md`、`docs/README.md`、`docs/guides/`の残りの手引き（`testing-minase-rules.md`、`testing-operations.md`、`debugging.md`、`sprt.md`、`sprt-reference.md`、`alphazero-training.md`、`alphazero-training-reference.md`、`nnue-training.md`、`nnue-training-operations.md`、`pst-training.md`）、起案中や進行中および待機中の`docs/plans/*.md`、未凍結の`docs/proposals/*.md`、ならびに`docs/ROADMAP.md`を更新する。
- XBoard 4.9.1実機（または仮想フレームバッファ上の実プロセス）で`-firstOptions "EvalFile=..."`と`-firstInitString`による最長295バイトの明示規則オプション列を組み合わせて`EvalFile`と`RuleSet`が最初の`new`より前に届き、対局開始と1手以上の着手が異常終了なく進むことを確認する。
- **完了条件**：`python3 scripts/ci/check_doc_links.py`、XBoard疎通確認、および更新した全文書の推敲を終えていること。

### フェーズ4：既存MNSD版3資産の変換（または延期記録）、一時スクリプト削除、およびADR移し替えと凍結

- 利用者が本マイルストーン内での資産変換を指示した場合は、対象となる作業機とNAS上の既存MNSD版3ファイル群を`scripts/migrate_mnsd_v3_to_v4.py`で別パスへ版4変換し、全件`inspect`再生検証とSHA-256台帳を測定記録`docs/measurements/english-rule-options/`へ保存する（別マイルストーンの着手直前へ延期する場合は、合成版3ファイルでの検証記録を同ディレクトリへ保存し、削除直前のコミットハッシュならびに取得と実行の手順を新規のMNSD版4 ADRの「結果」節に記録する）。
- `scripts/migrate_mnsd_v3_to_v4.py`と`scripts/test_migrate_mnsd_v3_to_v4.py`を削除し、コードと対象文書全体の最終旧規則コード残存検査を通す。
- 設計判断を3本の置き換えADR、2本の既存ADRステータス行注記、および`docs/adr/README.md`へ移し替え、本設計書を凍結して`docs/plans/archived/english-rule-options.md`へ移し、`docs/ROADMAP.md`を更新する。
- **完了条件**：「完了条件」節の全項目を満たすこと。

## 検証

[テストの手引き](../../guides/testing-minase-rules.md)の「判断のある段で検査する」原則に従い、各判断をその判断が存在する最小の段で検査し、評価ネットワーク、256 MiBの置換表、履歴表、子プロセス起動、または実学習ステップを不要な段に持ち込まない。
層2（統合テスト）へテストを置くのは、実ファイルへの永続化と再開の境界、外部拡張ワークスペースとの結合、およびファイル上書き防止の検査に限る。

- **`Rules::from_str`と`Rules::Display`（層1：ユニットテスト、局面および探索資源なし）**：
  - 全10,368通り（`3^4 × 2^7`）の`rules.to_string().parse::<Rules>() == Ok(rules)`往復一致、最短79バイトと最長295バイトの長さ確認、3プリセット（`JCSA`、`lishogi`、`hachu`）の大小文字混在入力と正準出力（86バイト、178バイト、187バイト）の一致、および入力要素の順序入れ替え正規化を検査する。
  - 符号化と復号の対称な取り違えを防ぐため、競技規則書第20版の表から導いた全19個のオプション文字列それぞれについて、対応する`Rules`の列挙子または真偽フィールドだけが変化することを個別に検査する。
  - 拒否入力として、空文字列、先頭`+`、末尾`+`、`a++b`、前後または途中の空白、非ASCII文字（全角`＋`や`：`、Unicodeの`K`や`ſ`）、旧規則コード（`L0`、`E0`、`L0,P0,R1,E0`、`L0+P0+R1+E0`）、未提供の`repetition:initiator-obligation`、未知キー、既知キーの未知値、修飾フラグへの`:true`付与、プリセットと他要素の`+`連結、重複指定（`a+b+b+a`で`Duplicate(b)`になる順序を含む）、同一排他群の2要素および3要素競合（正準順で最初の2要素が返ること）、必須排他群の欠落、ならびに複数エラー混在時の優先順位を網羅する。
- **合法手生成の規則関係テスト（層1：ユニットテスト、探索資源なし）**：
  - `MoveRules`全576通り（`3 × 3 × 2^6`）に対する既存の関係テスト一式（`F2`の1,152対および`relations/lion.rs`の3択条件を含む）を実行し、固定した証人（各関係が実際に発火する具体局面）の件数が一致し、関係不変条件がすべて成り立つことを確かめる。
- **プロトコル状態機械とCLI引数検査（層1：ユニットテスト、メモリ入出力、ネットと置換表および子プロセスなし）**：
  - `UsiProtocol`で`setoption name RuleSet value <正準文字列およびプリセット>`の受理、未設定時の`isready`エラー、不正値時の`info string error:`と旧設定保持、`name RuleSet`と`value`の間または`value <値>`の後に余分な語がある入力のエラー拒否、および`state rules <正準文字列>`出力を検査する。
  - `CecpProtocol`で`option RuleSet=<正準文字列およびプリセット>`の受理と、末尾空白つき`option RuleSet=JCSA `を含む不正値時の`Error (invalid option value): <行>`応答を検査する。
  - `match run`、SPSA、および`minase-trainer`の`--rules`引数における新表記受理と旧表記拒否を、各引数解析と設定検査の関数で直接検査する（規則照合のためだけに実学習を1ステップ走らせていた既存テストは、学習前の規則照合関数の検査と学習成果物の検査へ分離する）。
- **共通5バイト二進符号化（層1）およびファイルの保存と再開の境界（層2：最小寸法の実ファイル統合テスト）**：
  - 層1（共通32バイト符号化モジュール、ファイルI/Oなし）：全10,368通りの往復一致、各排他群の値`1..=3`および各修飾ビット`bit 0`〜`bit 6`を1つずつ立てた既知5バイト列との一致、ならびに不正値（`0`、`4`、`255`、4バイト目の`0x80`、5〜31バイト目の各位置の非0バイト）の専用エラー拒否を検査する。
  - 層2（ファイル形式と再開の永続化境界）：最小データのMNSD版4とMNPT版4の実ファイル書き出しと再読込および旧版3ヘッダ（`MNSD\x03`、`MNPT\x03`）の版不一致拒否、独立ワークスペース`tools/train/zero/mnsd_reader`のRust単体テスト（`cargo test --manifest-path tools/train/zero/mnsd_reader/Cargo.toml`）とPython往復、同梱の`nets/{pst,pst-init,nnue-epoch0-pst}.bin`と`fixtures/zero-selfplay-small.mnsd`の復号、`match_runner`の`manifest.json`版9およびSPSAの`manifest.json`の保存と再開ならびに正準不一致拒否と旧版拒否（エンジン子プロセス起動なし）、さらに一時変換スクリプトの152バイト事前検査と既存出力パス上書き拒否を隔離一時ディレクトリの実ファイルで検査する。
- **旧規則コードの正規表現による残存検査**：
  - `crates/`、`tools/`、`scripts/`、`README.md`、`crates/minase/README.md`、`CONTRIBUTING.md`、`CLAUDE.md`、`docs/README.md`、`docs/rules/chu-shogi.md`（付則の対応表節を除く）、`docs/guides/`、`docs/research/usi-lishogi.md`、凍結ディレクトリを除く`docs/plans/*.md`、および凍結ディレクトリを除く`docs/proposals/*.md`を対象に、次の3検査を行う。
    1. 旧公開および内部識別子`\b(RuleCode|RuleCodeParseError|RulesError|RuleSetParse|InvalidRuleSetName|InvalidEncodedRuleSetName|R1History|parse_rule_set|canonical_rule_codes|canonical_rules_text|active_rule_codes|pending_rule_codes)\b`ならびに`Rules::from_codes`の一致が0件であること（無関係な駒コード関数`position_from_codes`等を誤検出しないよう`from_codes`には型修飾を含める）。
    2. 日本語文字に隣接する箇所も取りこぼさないASCII前後否定パターン`(?<![A-Za-z0-9_])(L[0-4]|P[0-6]|R[0-3]|E[0-3])(?![A-Za-z0-9_])`で走査し、旧表記拒否テストの入力リテラル、SFEN盤面文字列、NNUE層名（`L1`、`L2`）、GPU型番（`L4`）、書誌記号（`［E1］`〜`［E6］`）、および過去版`v2.6.0`等への明示的な歴史言及として列挙した許容箇所を除き、一致が0件であること。
    3. `crates/`内のモジュール名、型名、フィールドアクセス、および条文テスト名について`(?<![a-z0-9])(r1_history|mod r1|\.(l[2-4]|p[3-6]|e1)\b|article_[0-9_]+_[lpre][0-6]\b)`の一致が0件であること。
- **マージ前の全自動検査、探索と乱数対局の不変確認、およびXBoard疎通**：
  - [テスト運用の手引き](../../guides/testing-operations.md#マージ前の検査)の「マージ前の検査」に定められた全コマンド（`cargo fmt --all --check`、`check_clock_exceptions.py`、`cargo nextest run --workspace`、`run_feature_only_tests.sh`、全フィーチャ組み合わせの`cargo doc`と`cargo test --doc`、`check_msrv.sh minase-core`、`check_msrv.sh minase`、`check_workflow_tests.py`、`check_engine_launches.py`、`check_cfg_test.py`、`check_doc_links.py`）、直前局面生成の完全性とオラクル照合（`predecessor_completeness`と`predecessor_oracle`）、`mnsd_reader`単体テスト、`tools/train/zero`の`tests.strict_run`、および`scripts/`配下のPython単体テストをすべて通す。
  - `python3 scripts/bench/check_bench_unchanged.py --direct <移行前コミット> <移行後コミット>`を固定NNUEネット（`crates/minase/nets/test-layer-stack.bin`）およびMCTS固定ネットの両条件で実行し、αβ探索とPV-MCTSの探索深さ、ノード数、最善手、および評価値が変更前と完全一致することを確かめる。あわせて`debugging.md`の代表規則セット群（`JCSA`、`lishogi`、`hachu`、`lion-counter:protected-non-lion`、各成りと反復および駒枯れの分岐を含む組）で固定シードのUSI `random-play`を実行し、移行前後で終局手数と勝敗集計が完全一致することを確かめる。
  - XBoard 4.9.1で`-firstOptions "EvalFile=crates/minase/nets/test-layer-stack.bin"`と`-firstInitString`による最長295バイトの明示規則オプション列を渡して対局を開始し、`--io-log`で`EvalFile`と`RuleSet`の両方が最初の`new`より前に受理され1手以上の着手が異常終了なく進むことを確認する。

## 完了条件

1. [競技規則書](../../rules/chu-shogi.md)が改訂され、全19個の規則オプション、記録専用の`repetition:initiator-obligation`、3つのプリセット（`JCSA`、`lishogi`、`hachu`）、および付則の旧規則コードとの対応表が定義されていること。
2. `minase-core`の規則APIが新名称と`FromStr for Rules`に統一され、全10,368通りの文字列と二進の往復テスト、全19要素および各二進値の個別対応テスト、ならびに`MoveRules`全576通りの規則関係テスト（`F2`の1,152対を含む）が通ること。
3. 旧規則コード（`L0`〜`E3`）およびコンマ区切り規則列が`Rules::from_str`、USI、CECP、CLIの`--rules`、および`haitaka_usi.py`で拒否され、「検証」節に定めた3系統の残存検査で許容対象外の旧規則コードと旧識別子が0件であること。
4. MNSD版4、MNPT版4（同梱3ファイルを含む）、Rust製Python拡張`mnsd_reader`（Pythonモジュール名`minase_mnsd_reader`、同梱フィクスチャを含む）、および対局ハーネス`manifest.json`版9とSPSA再開検査への移行が完了し、一時変換スクリプト2ファイルが削除された最終ツリーでワークスペース、`mnsd_reader`、およびPythonの全テストを通過すること（実データ変換を実施した場合は変換台帳と全件`inspect`照合記録が測定記録に保存されていること）。
5. `check_bench_unchanged.py --direct`による移行前後比較でαβ探索およびPV-MCTSの全条件の出力が一致し、代表規則セット群での固定シード`random-play`集計も移行前後で一致すること。
6. [テスト運用の手引き](../../guides/testing-operations.md#マージ前の検査)のマージ前検査の全項目、リンク検査、XBoard 4.9.1での最長295バイト規則列を用いた`-firstInitString`疎通確認、設計判断のADR（置き換え3本、注記2本、索引更新）への移し替え、および更新した全文書の推敲が完了していること。

## 参考資料

- [中将棋統合競技規則案](../../rules/chu-shogi.md)
- [規則セットを排他群ごとの列挙型で表し、着手規則と対局規則の2層に分ける](../../adr/archive/represent-rule-sets-as-algebraic-data-types.md)
- [規則セットは起動後のプロトコルで必ず指定させ、エンジンは既定値を持たない](../../adr/require-the-rule-set-through-the-protocol-and-keep-no-default.md)
- [標準規則の千日手をR1に置き換えた規則セットをJCSAと名づける](../../adr/name-the-standard-rule-set-jcsa.md)
- [保存するファイル形式の版は1つにし、実行専用の一時ファイルだけは独自の配置を認める](../../adr/keep-one-version-per-saved-format-and-allow-run-private-scratch-files.md)
- [教師データと探索を行わない対局の記録を、対局単位の連鎖で記録するMNSDの1形式にまとめる](../../adr/archive/record-teacher-data-and-unsearched-games-as-chained-games.md)
- [王の位置で条件付けない入力特徴集合の名前をP型からA型へ改め、重みファイルの構造記述の名前も`A`にする](../../adr/rename-the-p-type-input-features-to-a.md)
- [XBoard 4.9.1およびWinBoard 4.9.1のCECP実装調査](../../research/xboard-4-9-1.md)（Debian `https://salsa.debian.org/games-team/xboard`、タグ`upstream/4.9.1`、コミット`346867ba8253b949d393f64ebb0d509adde68bac`、`backend.c`、`dialogs.c`、`gtk/xoptions.c`、`winboard/wsettings.c`、GPL-3.0-or-later、2026年12月12日参照）
- UCI2WB（Debian `https://sources.debian.org/src/uci2wb/4.1%2Bgit200714-1/`、版`4.1+git200714`、GPL-3.0-or-later、2026年12月12日参照）
- Tord Romstad「The Universal Shogi Interface, draft 1 (2007-01-24)」（`http://web.archive.org/web/20150525174702/http://www.glaurungchess.com/shogi/usi.html`、第2節および第5.1〜5.3節、2026年12月12日参照）
- Fairy-Stockfish（`https://github.com/fairy-stockfish/Fairy-Stockfish`、コミット`4779441312a5ddfbee5e340ce46a6b95d23cd421`、`src/uci.cpp`、`src/ucioption.cpp`、`src/xboard.cpp`、GPL-3.0、2026年12月12日参照）
- やねうら王（`https://github.com/yaneurao/YaneuraOu`、タグ`v9.40`、コミット`717da871e7a620702b8b9433bd8f9f181710435a`、`source/usioption.cpp`、GPL-3.0、2026年12月12日参照）
- Ayane（`https://github.com/yaneurao/Ayane`、コミット`5fc6afda8118353e5254b3d7403a5584620ef5`、`source/shogi/Ayane.py`、Apache-2.0、2026年12月12日参照）
- ShogiHome（`https://github.com/sunfish-shogi/shogihome`、タグ`v1.30.0`、コミット`21c75d714b94f59df6cb10402ba3044891e6c4c9`、`src/command/usi-csa-bridge/index.ts`、`src/background/usi/engine.ts`、MIT、2026年12月12日参照）
- HaChu（Debian `https://salsa.debian.org/games-team/hachu`、版0.21、コミット`df26f4a`、`hachu.c`、パブリックドメイン）
- cutechess（`https://github.com/cutechess/cutechess`、タグ`v1.5.1`、コミット`45e923949e43570886c0ad3392f514e743839c6b`、`projects/cli/src/main.cpp`、`projects/lib/src/uciengine.cpp`、`projects/lib/src/xboardengine.cpp`、GPL-3.0-or-later、2026年12月12日参照）
- fastchess（`https://github.com/Disservin/fastchess`、タグ`v1.8.3-alpha`、コミット`d7b47e8dec6b564aaf4cbb2922ab37e6c6761e75`、`app/src/cli/cli.hpp`、`app/src/engine/uci_engine.cpp`、MIT、2026年12月12日参照）
- Lishogi-Bot（`https://github.com/TheYoBots/Lishogi-Bot`、コミット`17c16bc73b22fa6d56e0a412174c7c44993e619d`、`engine_ctrl/usi.py`、AGPL-3.0、2026年12月12日参照）およびPyYAML（`https://github.com/yaml/pyyaml`、タグ`6.0.2`、`lib/yaml/scanner.py`、`lib/yaml/resolver.py`、MIT、2026年12月12日参照）
- WHATWG URL Standard（`https://url.spec.whatwg.org/`、2026年12月8日版、CC BY 4.0、2026年12月12日参照）
