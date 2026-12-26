# 詰み探索の探索核は、受け方の王駒が1枚または2枚の局面を対象に、子へ渡す閾値に余裕を持たせたdf-pnを行い、経路上の局面を再現する攻め方の手を候補から除く

## ステータス

置き換え済み。決定日は2026年12月25日。[詰み探索の探索核は、受け方の王駒が1枚または2枚の局面を対象に、閾値に余裕を持たせたdf-pnを行い、攻め方の戻り手を除き、王手の範囲を詰み探索の規則で選ぶ](../solve-check-only-mates-up-to-two-defending-royals-by-df-pn-with-threshold-margins-excluding-returning-attacks-under-a-selectable-check-condition.md)によって置き換えられた。

## コンテキスト

[従来の探索核のADR](solve-check-only-mates-up-to-two-defending-royals-by-df-pn-with-threshold-margins.md)は、詰み探索の探索核（`crates/minase/src/search/mate/dfpn.rs`）を、深さ優先証明数探索（df-pn）で作ると定めた。
対象は受け方の王駒が1枚または2枚の局面であり、攻め方の候補手は王手と全王駒捕獲に限り、証明数または反証数が最小の子へ渡す閾値には余裕を持たせる。
同ADRは、同一局面の反復を規則コードごとに近似していた。
`R2`では、規則どおりに、同一局面を再現する手を除いた。
`R1`と`R3`では、2回目の出現を、攻め方が勝てない結果とみなした。
後の[従来の経路表のADR](track-first-occurrence-depths-in-the-mate-core-path-table-and-store-disproofs-whose-cycles-close-at-or-below-the-node.md)と[従来の最短手数と余詰のADR](determine-shortest-mate-and-cooks-with-bounded-df-pn-verified-upper-bound-handoff-stepwise-restoration-and-lower-bounds-shared-across-stages.md)は、手数の上限つきの`R1`の探索に限り、攻め方が経路上の局面を再現する手を通常の子として展開する例外を置いた。

エンジンの開発者は、[詰み探索の反復の裁定を固定する設計書](../../plans/archived/mate-search-tsume-repetition.md)で、詰み探索の反復の裁定を、問題図以降の同一局面の再出現を攻め方の失敗とする規則に固定した（[詰み探索用の審判のADR](../adjudicate-recurrence-since-the-diagram-as-the-attackers-failure-in-a-mate-search-referee-wrapping-the-game.md)）。
探索核の反復の扱いも、規則コードごとの近似からこの規則へ改める必要があった。

## 決定

エンジンの開発者は、[従来の探索核のADR](solve-check-only-mates-up-to-two-defending-royals-by-df-pn-with-threshold-margins.md)を置き換える。
次の5点は引き継ぐ。
対象とする局面、攻め方と受け方の候補手、および最小の子の値を`pn1`、2番目に小さい子の値を`pn2`とする閾値の式`min(親の閾値, pn2 + 1 + pn1 / 10)`は変えない。
探索核が判定する終端（残る王駒すべての捕獲、合法手の有無、受け方の王手放置、および最大手数への到達）と、駒枯れや裸玉などの即時の裁定を省いて検証器に委ねる扱いも変えない。
改めるのは、反復の扱いである。

探索核は、規則コードによらず、問題図から現在の節点までの経路上の局面を再現する手（以下、戻り手）を次のように扱う。
攻め方の戻り手は、手数の上限の有無によらず候補から除く。
その節点は、戻り手が再現する局面の深さを持ち、節点の不詰がその局面への復帰に依存することを親へ伝える。
受け方の戻り手は、手数の上限の有無によらず、攻め方の失敗になる子として残す。
このため、探索核は、受け方の節点に戻り手が1つでもあれば、ほかの全応手が王駒を取られる手であっても、その節点を詰みと裁定しない。
経路の深さの原点と、不詰を置換表へ保存する条件は、[経路表のADR](../track-diagram-relative-depths-in-the-mate-core-path-table-and-store-disproofs-whose-returns-close-at-or-below-the-node.md)が定める。

確定した結論は、[詰み探索用の審判](../adjudicate-recurrence-since-the-diagram-as-the-attackers-failure-in-a-mate-search-referee-wrapping-the-game.md)による検証を通過したものに限る。

## 検討した代案

上限つきの探索で、攻め方の戻り手を通常の子として展開する従来の例外を続ける案は採らなかった。
問題図以降の再出現を攻め方の失敗とする規則では、その手自体が攻め方の失敗である。
同じ検証器のもとで、戻り手を残した版と除いた版の総訪問数を比べた。
古典詰め中将棋の作品集121問を余詰の検査まで解く条件では、残した版が81,135,707、除いた版が71,466,187だった。
2,507手詰の作品では、残した版が9,353,612、除いた版が8,205,381だった（[フェーズ0の測定記録](../../measurements/mate-search-tsume-repetition/mate-search-tsume-repetition-phase0.md)）。

受け方の戻り手が、王駒を取られる状態を放置する手である場合に、その手を逃れとみなさず、審判と同じく詰みと裁定する案は採らなかった。
探索核をこの裁定に合わせるには、上限なしの探索に、受け方の節点での詰みの裁定、王駒2枚の同時捕獲の判定、および最大手数での展開を足す必要があり、変更の範囲が広い。
戻り手を逃れとみなす近似が外れた場合は、検証器が統計行の理由値`approx_repetition`で候補を棄却する。
結論は未決になるが、誤った結論は返されない。
固定局面集、古典作品集、および2,507手詰の作品で、この理由による棄却は0件だった。

従来のADRが退けた代案も、引き続き採らない。
閾値`pn2 + 1`、閾値の式の除数10を実行時の設定項目にする案、無限ループ対策のTCA（threshold controlling algorithm）、子の集計に弱証明数を使う案や和から最大値へ切り替える案、王駒2枚のうち1枚への利きを王手とする案、および王駒2枚の局面を不詰と近似する案である。

## 結果

探索核の反復の扱いは、`RuleSet`の反復規則によらなくなった。
`R2`で受け方の戻り手を除く分岐と、`R1`と`R3`を区別した近似はなくなった。

探索核の置換表にある詰みは、経路を見ずに保存される。
このため、別の経路から引いたときに、その詰みの手順が既出局面を通ることがある。
置換表の詰みは候補であり、検証器が詰み探索用の審判で確かめる。
既出局面を通る候補は`approx_repetition`で棄却し、ほかの候補を試す。

最終の版の測定では、全条件で、探索核の結論と検証結果の矛盾は0件だった（[最終測定記録](../../measurements/mate-search-tsume-repetition/mate-search-tsume-repetition-final.md)）。
