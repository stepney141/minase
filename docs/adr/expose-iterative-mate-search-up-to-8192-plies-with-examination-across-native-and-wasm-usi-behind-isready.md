# 詰み探索は`native`に依存しない上限8,192手の反復深さ優先の公開APIとして提供し、スレッド駆動と単一スレッドの双方で`isready`を必須としたうえで、検討を含む探索目標と王手の条件を選べるUSIの`go mate`を公開する

## ステータス

承認済み。決定日は2026年12月27日。

## コンテキスト

`minase`はネイティブのUSI（Universal Shogi Interface）エンジンとしてだけでなく、ブラウザ上でも動作する。そのためにホストOSに依存するコードを`native`フィーチャの下へ分離しており（[ホスト依存分離のADR](gate-host-dependent-code-behind-the-default-native-feature.md)）、ブラウザ上では`wasm32-unknown-unknown`ターゲット向けの単一スレッドUSIセッション`LocalUsiSession`とJSPI（JavaScript Promise Integration）の一時中断コールバック`yield_to_host`を介して動作する。
あわせて、ワークスペース全体のlintによって`Instant::now`や`thread::sleep`などを用いた直接的な時刻取得と待機処理が禁止されている。そのため、外部からライブラリとして利用する経路や固定局面集を用いた測定の実行経路も、本番のUSI経路と同じ制約のもとで一致させる必要がある。

初版の公開設計（[旧ADR](archive/expose-iterative-mate-search-across-native-and-wasm-usi-behind-isready.md)）は、これらの要件を満たす反復深さ優先の公開APIと`go mate`を定めた際、詰み探索の最大手数を通常の対局探索の深さ上限`search::MAX_PLY`（256手）と共用して固定していた。
しかし、詰め中将棋には256手を大きく超える長編作品が存在し、最長手数の「摩天楼」（3,257手詰）や307手から1,343手までの作品群では、256手の上限によって詰みの証明に必要な深さまで探索核も検証器も到達できなかった（[原因調査の監査報告](../audits/mate-search-matenro-2026-12-13.md)）。
通常のαβ探索は深さ上限に比例する固定長配列をスレッドのコールスタック上に持つため、`search::MAX_PLY`自体を引き上げるとスタック溢れの危険がある。これに対し、詰み探索は探索核も検証器もヒープ上の`Vec`に探索フレームを積む設計になっていた。さらに、既存の作品集150問と固定局面集338局面を監査したところ、深さ256手で探索を打ち切る葉ノードは1回も使われていなかった（[フェーズ0の監査報告](../audits/mate-search-long-mates-2026-12-14.md)）。
これらの調査と試作による測定を踏まえ、[従来の公開のADR](archive/expose-iterative-mate-search-up-to-8192-plies-across-native-and-wasm-usi-behind-isready.md)は、詰み探索専用の深さ上限を8,192手と定めた（[凍結した設計書](../plans/archived/mate-search-long-mates.md)）。

同ADRは、最短の詰み手数`N`に延長手数`extra_plies`を足した範囲を、余詰の検査の範囲として公開していた。
その後、エンジンの開発者は、余詰の検査を、変化と余詰を全件調べる検討に置き換え（[検討のADR](examine-a-shortest-mate-by-expanding-the-best-line-graph-classifying-alternatives-by-merging-and-selecting-the-main-line-by-the-finishing-position.md)）、攻め方の王手の範囲を選べるようにした（[探索核のADR](solve-check-only-mates-up-to-two-defending-royals-by-df-pn-with-threshold-margins-excluding-returning-attacks-under-a-selectable-check-condition.md)）。
公開APIとUSIが受け付ける目標と設定も、これに合わせて改める必要があった。

## 決定

エンジンの開発者は、従来の公開のADRを置き換える。
詰み探索モジュール`minase::search::mate`は、引き続き`native`フィーチャに依存しない公開APIとして提供し、探索核、検証器、および検討の工程を、Rustの関数再帰を使わないヒープ上の明示的な探索スタック（`Vec`）による反復深さ優先探索で実装する。
通常の探索の`minase::search::MAX_PLY`（256手）とは別に、詰み探索専用の公開定数`minase::search::mate::MAX_PLY`を8,192手として定義する。
8,192手の上限は、`MateSolver::solve`と`MateSolver::solve_with_callbacks`が受け付ける`max_ply`に適用する。
検討が、確定した最短の詰み手数`N`より長い余詰を探す範囲`N + extra_plies`（`extra_plies`は延長手数）にも、同じ上限を適用する。
USIの`go mate`がソルバへ固定で渡す最大手数も8,192手とする。
`N + extra_plies`が8,192手を超えるときは、範囲を切り詰めずに、長い余詰の照会を行わなかったことを理由つきで返す。

探索目標`MateGoal`は、最初の詰みまたは不詰の検証で止まる`Any`、最短手数と本手順を求める`Shortest`、および最短手数と本手順に加えて検討を行う`Examine { extra_plies }`の3つとする。
攻め方の王手の範囲は、詰み探索の規則`MateRules`が持つ`MateCheck`で渡す。
USIでは、目標をオプション`MateGoal`（`any`、`shortest`、または`examine`）、延長手数を`MateCookExtraPlies`、王手の範囲を`MateCheck`（`all_royals`または`any_royal`）で選び、`go mate`を受理した時点の値を使う。
検討の結果は、`checkmate`の行の前に、注記1件につき1行の`info string mate-note ...`と、集計1行の`info string mate-notes ...`で返す。

ソルバ自身はOSの時計やタイマースレッドを持たない。代わりに、探索ノードの総訪問回数に応じたコールバック呼び出し（4,096回ごとに`on_poll`、65,536回ごとに`on_progress`）、最大手数（上限8,192手）、呼び出し元の`AtomicBool`停止フラグ、および引数で渡される`&dyn SearchClock`（時計不要時は`ZeroClock`）の組み合わせだけで動作する。
USIの`go mate`は、スレッド駆動のセッション処理`run_channel`と単一スレッドの`LocalUsiSession`の双方で提供し、追加の深さ上限オプションは設けず、どちらも通常の`go`と同様に`isready`による準備完了を必須とする。また、総訪問回数の上限を指定する`nodes <N>`引数と、応答の`checkmate`行の直前に出力する統計行`info string mate-stats ...`を`go mate`自体に備え、本番利用と測定で同じ実行経路を使う。

## 検討した代案

次の代案も検討したが、いずれも採用しなかった。
まず、詰み探索の最大手数を256手のまま据え置く案は、300手を超える詰め中将棋の長編作品を原理的に解けないため採らなかった。
次に、通常の探索と共有している`minase::search::MAX_PLY`自体を8,192手へ引き上げる案は、αβ探索のスタック配列が数MiB規模に膨らみ、既定のスレッドスタックやJSPIスタックが溢れるおそれがあるため採らなかった。
深さの上限そのものを撤廃する案も検討したが、上限つきの探索で使う16バイトの置換表エントリは残り手数を固定ビット幅で符号化しているため（[4連想置換表のADR](archive/use-a-four-way-16-byte-generational-mate-transposition-table-with-subtree-heights-and-14-bit-remaining-plies.md)）、上限を撤廃するとこの符号化が成り立たなくなり、ヒープ上の探索フレーム数の上限も失われることから不採用とした。8,192手は既知の最長作品（3,257手）の2倍以上の余裕を持ち、かつ残り手数を14ビット（最大16,383）に収められる2の冪である。
さらに、最大手数をUSIオプションとして利用者に設定させる案は、既存の作品集や固定局面集で256手の打ち切りが1回も使われておらず、既定値8,192手で従来の結論からの後退もないため、設定項目を増やす利点がないと判断した。
なお、詰み探索を`native`限定または非公開にする案、Rustの関数再帰で実装する案、`isready`未実行での`go mate`を許す案、および測定専用サブコマンド`dev mate`を別途設ける案を採らない判断は[旧ADR](archive/expose-iterative-mate-search-across-native-and-wasm-usi-behind-isready.md)から変わらない。

従来の目標`shortest_and_cooks`、`mate-cook`の行、およびオプション`MateCookFinalMove`を残して、新しい目標と行を並べる案は採らなかった。
同じ問いに2つの答え方が残り、後方互換の層を保守することになるからである。
検討の結果を1行にまとめて返す案は採らなかった。
注記の数は作品によって数十件になり、注記ごとに手順を添えるので、1件1行のほうが呼び出し側が読み取りやすいからである。

## 結果

`minase::search::mate`とUSIの`go mate`は、ネイティブと`wasm32-unknown-unknown`の双方でコールスタックの深さを一定に保ったまま最大8,192手までの詰み探索と検証を実行できる。
「摩天楼」（3,257手詰、探索核の最大到達深さ3,422手）を既定の`USI_Hash = 256` MiBで解いた際のプロセスの最大常駐メモリ使用量（RSS）は約1,031 MiBにとどまり、ヒープ上の探索フレームによるメモリ増加が実用範囲に収まることを確認した（[フェーズ0の監査報告](../audits/mate-search-long-mates-2026-12-14.md)）。
また、「摩天楼」の3,257手の詰み手順を検証完了まで求めたことに加え、300手超の長編7作品のうち5作品を検証完了まで解けるようになり、既存の作品集および固定局面集における結論の後退も0件だった（[最終測定記録](../measurements/mate-search-long-mates/mate-search-long-mates-final.md)）。

目標`shortest_and_cooks`、`info string mate-cook ...`の行、およびオプション`MateCookFinalMove`はなくなった。
これらを使う開発用GUIアプリのminase-guiなどの呼び出し側は、目標`examine`と、`mate-note`および`mate-notes`の行へ移る必要がある。
行とオプションの定義は、[USI独自拡張の手引き](../guides/usi-extensions.md)の「`go mate`」節にある。
