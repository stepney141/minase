# minase-chushogi-ui

`@stepney141/minase-chushogi-ui` は、デスクトップアプリの `apps/desktop` とブラウザ対局アプリの `apps/wasm` が共有する中将棋の画面部品である。
盤、棋譜、評価値グラフ、探索情報、対局の状態、接続ログ、開始局面の編集のほか、対局情報のタブ、時間設定、規則設定、確認ダイアログ、日英の文言、CSS、駒の画像を収める。

## アプリからの参照

このパッケージは、リポジトリのルートの npm workspaces に登録したワークスペースの1つである。
npm のレジストリには公開せず、`version` は `0.0.0` のままとする。
利用するアプリの `package.json` で次のように指定し、リポジトリのルートで `npm ci` を実行すると、アプリから共通部品を参照できる。

```json
"@stepney141/minase-chushogi-ui": "0.0.0"
```

盤の描画に使う `shogiground` は `^0.10.3`、評価値グラフに使う Chart.js（`chart.js`）は `^4.5.1` を `peerDependencies` で指定しているので、アプリがそれぞれの範囲に合う版を自分の依存として入れる。
Vite の `resolve.dedupe` にも `shogiground` と `chart.js` を指定し、アプリと共通部品が同じ実体を使うようにする。

```ts
resolve: { dedupe: ["shogiground", "chart.js"] },
```

## アプリの入口で読み込むもの

アプリの入口で `@stepney141/minase-chushogi-ui/i18n` の `setLanguage` を1回だけ呼ぶ。
規則の表や各部品の文言は、それらを参照・描画する時点の言語で生成する。
言語を設定する前に `language()` や `tr()` を呼ぶと例外になり、同じ言語でも2回目の `setLanguage` は例外になる。
URL やブラウザの設定を使って言語を選ぶ場合も、その判断はアプリが行う。

CSS もアプリの入口で読み込む。

```ts
import "./language";
import "@stepney141/minase-chushogi-ui/styles.css";
```

盤を作る `@stepney141/minase-chushogi-ui/board` の `createBoardView` には、第4引数に移動先を照会する関数 `DestinationQuery` を渡す。
関数は SFEN の盤面部分とクリックした升名（例: `5f`）を受け取り、移動先の升名の一覧を `Promise<readonly string[]>` で返す。
必要なら第5引数に盤の入力を処理する `BoardInputHandlers` を渡す。

`@stepney141/minase-chushogi-ui/board-panel` の `createBoardPanel(root, initialSfen, orientation, queryDestinations, input?, onReturnLive?)` も同じ照会関数を使う。ただし、人間の手番中にその側の駒を選んだ場合は合法手ドットのみを表示する。
`boardPanelTemplate()` が上下の対局者バー、状態見出し、終局結果、コピーボタンを含む。独立した `statusCardTemplate()` は使わず、盤面パネルを描画した後に `createStatusCard(root)` でこれらを更新する。
`bindBoardControls()` で盤の反転と過去局面からの復帰を配線し、復帰処理は第6引数 `onReturnLive` に渡す。棋譜の表示局面が変わるたびに `panel.render(kifu)` を呼ぶ。
人間対AIでは、`createBoardInput` のオプションに `onSecondStepChange: panel.renderSecondStep` を指定すると、2段階移動の案内が盤面の下に出る。

開始局面を編集する場合は、パネルの `editPosition` または `@stepney141/minase-chushogi-ui/position-editor` の `createPositionEditor` に渡すオプションの `preview` に、`PositionPreviewQuery` を指定する。
この型は `@stepney141/minase-chushogi-ui/position-preview` から読み込める。
関数は起点の SFEN、USI の着手列、規則の指定文字列を受け取り、着手を適用した後の局面の SFEN（`sfen`）と着手ごとの盤面の列（`boards`）を `Promise<PositionPreview>` で返す。
`PositionPreview.canonicalMoves` には、実戦手と解析候補の照合に使う正規化済み着手を入力順に格納する。

詰み探索の問題図を編集する場合は、`@stepney141/minase-chushogi-ui/position-editor` から読み込める `createMatePositionEditor` を使う。
通常対局用の `createPositionEditor` は、先手と後手の双方に王駒（王将、玉将、または太子）が1枚以上あることを要求する。
これに対し、`createMatePositionEditor` は着手を適用した後の手番の相手（受け方）の王駒が1枚または2枚であることを検査し、攻め方の王駒がない片玉図面を受け付ける。
座席ごとの王駒の枚数を数える `royalCounts` と、受け方の王駒の枚数を検査する `mateDefenderRoyalError` は、`@stepney141/minase-chushogi-ui/start-position` から読み込める。

`./analysis` は、棋譜から解析対象を求め、探索結果をまとめて実戦手の順位を判定する関数を提供する。
`./analysis-panel` は、解析操作と結果の表示を担う。
探索情報カードと組み合わせる場合は、`searchInfoTemplate(seats, { analysis: true })` で解析欄を配置し、`createAnalysisPanel(root, handlers)` で操作を配線する。

## 対局情報のタブ

`@stepney141/minase-chushogi-ui/game-tabs` の `gameTabsTemplate()` で「対局」「棋譜・解析」「ログ」の3タブを配置する。
対局設定は `#settings-slot`、探索情報は `#search-slot`、接続ログは `#log-slot` に入れる。
`createGameTabs(root, onShowKifu)` で操作を配線し、アプリからタブを指定する場合は `select(id)` を呼ぶ。
対局開始時に `selectPlayTab()` を呼ぶと、最後に選んだ「棋譜・解析」または「ログ」が表示され、どちらも未選択なら「棋譜・解析」が表示される。

「棋譜・解析」を表示した直後に呼ばれる `onShowKifu` では、`EvalGraph.resize()` と `KifuPanel.revealDisplayed()` を呼ぶ。
`revealDisplayed()` は、非表示中に表示手数が変わるかスクロールのリセットが指定されたときに、表示中の手が見える位置までスクロールする。
表示手数が同じでリセットの指定もないときは、手動で調整したスクロール位置を保つ。

`.game-tabs` では、コンテナクエリでタブの内幅に応じて探索情報と接続ログの列数を切り替える。
2席の表示は内幅が 540 px 未満なら1列、540 px 以上なら2列になり、`.single-seat` の1席表示は常に1列になる。

## 時間設定

`@stepney141/minase-chushogi-ui/time-settings` の `quickTimeTemplate(label)` を基本操作欄に、`timeSettingsTemplate(engineSeats, movetimeLabel)` を詳細設定ダイアログに置く。
`engineSeats` にはエンジンを割り当てる1席または2席を指定し、`movetimeLabel` は座席ごとの固定思考時間欄のラベルを返す。
両方のテンプレートを含む `root` を `createTimeSettings(root, engineSeats, { onChange })` に渡すと、簡易切替と詳細入力が同期する。
`onChange` で `formatSummary()` を呼べば、時間設定の変更を1行の要約に反映できる。

`read()` は現在の時間設定を `TimeControl` で返す。
持ち時間制で分、秒、秒読みのいずれかが空欄または非負整数の条件を満たさないときは、対応する `mainTimeMs` または `byoyomiMs` に `NaN` を返す。
`initialize(timeControl, true)` に固定思考時間の初期値を渡すと、選択中の時間方式と編集済みの固定思考時間を保持する。
`setLocked(locked)` で時間に関する操作を一括で無効化または有効化できる。
座席構成の変更などで入力欄を作り直すときは、`readClockDraft()` と `restoreClockDraft(draft)` で分、秒、秒読みの入力を空欄も含めて文字列のまま引き継げる。

## 規則設定と確認ダイアログ

`@stepney141/minase-chushogi-ui/rules` の `applyRulePreset(name)` は、規則セットに付けた名前であるプリセット（`JCSA`、`lishogi`、`hachu`）から、規則の選択状態 `RuleSelection` を作る。
`formatRulesExpression(selection)` は、選択中の規則を所定の順に `+` で連結し、小文字の完全指定文字列として返す。
以下では、この文字列を正準表記と呼ぶ。
`parseCanonicalRules(expression)` は正準表記だけを受け付け、プリセット名や、プリセットからの差分だけを指定する表記は例外にする。
`matchingPreset(selection)` は、一致するプリセット名または `"custom"` を返す。
`describeRuleDifferences(selection)` は、`JCSA`（日本中将棋連盟の標準規則のうち千日手だけを4回反復の裁定に置き換えた構成）との差分を、規則ごとの名称と説明文の配列で返す。

確定した規則を表示するには、`@stepney141/minase-chushogi-ui/rule-summary` の `createRuleSummary(host)` で要約部品を作り、その `render(selection)` に `RuleSelection` を渡す。
要約には、プリセット名と、`JCSA` から変更した規則が表示される。
プリセット名を別の場所に置きたいときは、第2引数に `{ presetHost }` を渡す。

規則を編集するには、`@stepney141/minase-chushogi-ui/rule-settings-view` の `createRuleEditor(container, { initial, onChange, onCopy })` で編集部品を作る。
`initial` は初期値であり、`onChange` と `onCopy` は省略できる。
`read()` は編集中の選択状態を返し、`set(selection)` は `onChange` を呼ばずに選択状態と表示を更新する。
`onChange` を渡すと、利用者が規則を変更するたびに、変更後の選択状態が渡される。
`onCopy` を渡すとコピーボタンが置かれ、押したときに現在の正準表記が渡される。
`setDisabled(true)` はプリセットと個別規則の入力を無効にするが、規則のカテゴリを切り替えるタブと正準表記の表示は引き続き使える。
この編集部品はダイアログや適用ボタンを持たないため、変更を確定する時点はアプリが決める。

`@stepney141/minase-chushogi-ui/confirm-dialog` の `confirmDialogTemplate()` をページに1つ置き、`createConfirmDialog(root)` の戻り値を保持する。
`open({ title, description, confirmLabel, onAccept })` で表示する。承認時はダイアログを閉じてから同じタスク内で `onAccept()` を呼ぶ。取消や `close()` では呼ばない。
対局が終了・中止・異常停止へ遷移したときは、アプリから `close()` を呼ぶ。

詳細設定ダイアログには `.modal`、操作列には `.modal-actions`、タブ列やセグメント切替には `.tab-list` や `.segment-control`、小型の状態表示には `.pill` を使える。

## TypeScript の型検査とビルド

パッケージは TypeScript のソースをそのまま配るため、取り込む側の TypeScript がアプリと同じ設定でソースを検査する。
共通部品がまだ満たしていない型検査の条件はアプリで先に有効にせず、パッケージ側を先に対応させる。
`skipLibCheck` は型定義ファイルにしか効かず、パッケージの `.ts` に出るエラーは省けない。

アプリのビルド時に Vite が共通部品のソースとスタイルシートを直接処理するため、共通部品を事前にビルドする必要はない。
そのため、パッケージの `scripts` には `typecheck` と `test` だけを置く。

## ライセンス

コードと CSS には GPL-3.0-or-later が適用される。GPL-3.0 の本文は [LICENSE](LICENSE) にある。
`pieces/` の駒の画像には CC BY-SA 4.0 が適用される。作者と出典は[駒のライセンス文](pieces/ryoko_1kanji/LICENSE.md)に記載している。
`package.json` の SPDX 式 `(GPL-3.0-or-later AND CC-BY-SA-4.0)` はパッケージに両方のライセンスが適用されるファイルが入っていることを示し、個々のファイルが二重ライセンスであることを意味しない。
