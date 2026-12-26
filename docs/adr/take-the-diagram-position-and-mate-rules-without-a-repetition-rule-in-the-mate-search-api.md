# 詰み探索の公開APIは、対局の`Game`ではなく、問題図の局面と、反復規則を持たない詰み探索用の規則を受け取る

## ステータス

承認済み。決定日は2026年12月25日。

## コンテキスト

詰み探索の公開API（`MateSolver::solve`と`MateSolver::solve_with_callbacks`、[公開APIのADR](archive/expose-iterative-mate-search-up-to-8192-plies-across-native-and-wasm-usi-behind-isready.md)）は、対局の審判を担う型`Game`を入力に取っていた。
`Game`は、局面のほかに、対局の履歴と、対局の規則`Rules`を持つ。
`Rules`は、USIのオプション`RuleSet`で選んだ規則コードの組を表す型であり、その中に反復規則を含む。

エンジンの開発者は、[詰み探索の反復の裁定を固定する設計書](../plans/archived/mate-search-tsume-repetition.md)で、詰み探索の反復の裁定を[chu-shogi.md](../rules/chu-shogi.md)第34条に固定した（[詰み探索用の審判のADR](adjudicate-recurrence-since-the-diagram-as-the-attackers-failure-in-a-mate-search-referee-wrapping-the-game.md)）。
同条は、探索を始める局面（問題図）以降に同一局面が再び現れたら、その手順を攻め方の失敗とする。
この規則のもとでは、問題図より前の履歴と対局の反復規則は、詰み探索の結論に関わらない。
`Game`を入力にしたままでは、結論に関わらない情報が入力に残るので、公開APIの入力の型を決め直す必要があった。

## 決定

エンジンの開発者は、詰み探索の公開APIの入力を、問題図の局面`Position`と、詰み探索用の規則`MateRules`にする。
問題図は、盤面と手番に加えて、先獅子と成り権の保留の状態を含む完全な局面として渡す。
`MateRules`は、着手規則、駒枯れの規則、および規則コード`E1`（詰みでは終局せず、最後の王駒が取られるまで続ける規則）の有無だけを持ち、反復規則を持たない。
`MateRules`は、`Rules`から反復規則を捨てる変換（`From<Rules>`）で作れる。

USIの`go mate`は、獅子、成り、駒枯れ、および`E1`の規則を決めるために、引き続き`RuleSet`の指定を必須とする。
`go mate`を受けた時点の`Game`から、現在の局面と`MateRules`を取り出して詰み探索へ渡す。
USIの層が詰み探索の要求を表すのに使う型`MateRequest`も、`Game`ではなく、局面と`MateRules`を持つ。

## 検討した代案

`Game`のまま受け取る案と、局面に加えて`Rules`を丸ごと受け取り、反復規則の欄だけを無視する案は、どちらも採らなかった。
どちらの案でも、詰み探索が使わない履歴や反復規則が入力の型に残り、呼び出し側は、それらが結論に関わるのかどうかを型から読み取れない。

## 結果

この変更には後方互換性がない。
`Game`を渡していた呼び出しは、`game.position()`と`MateRules::from(game.rules())`を渡す形に改める必要がある。
入力が`Game`から局面に変わったので、入力の`Game`が終局していることを表すエラー`MateSolveError::GameOver`は削除した。
一方、受け方の王駒の数と、攻め方の合法手の有無を確かめる入力の検査は変わらない。

USIの`position ... moves`で与えた着手列は、従来どおり、反復規則を含む`RuleSet`の規則に従って再生される。
反復規則が禁じる着手を含む着手列は、`position`の時点で拒否される。
着手列が受け付けられて問題図が決まった後は、着手列は詰み探索に渡されず、反復規則は`go mate`の結果を変えない。
通常の`go`が受け取る`Game`は変わらず、履歴を保つ。

`go mate`が出力する統計行`mate-stats`の16項目と並びは変わらない。

別リポジトリのminase-guiは、`minase-core`の`Game`を使って、詰みの手順を履歴つきで再生している。
この再生は、問題図からの再生に改める必要がある。
