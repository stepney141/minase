# 最短の詰み手数・本手順の特定と余詰の検査は、局面ごとに上界と下界を持つ置換表を引く上限つきdf-pn、検証済みの上界の受け渡し、工程をまたいで共有する検証済みの下界、および検証済みの記録からの手順復元で行う

## ステータス

置き換え済み。[最短の詰み手数と本手順の特定、および余詰の検査は、上限つきdf-pn、検証済みの上界の受け渡し、工程をまたいで共有する下界、および記録からの手順復元で行い、既出局面への復帰を攻め方の失敗として扱う](../determine-shortest-mate-and-cooks-with-bounded-df-pn-verified-upper-bound-handoff-stepwise-restoration-and-shared-lower-bounds-under-recurrence-as-the-attackers-failure.md)によって置き換えられた。

## コンテキスト

[従来の最短手数と余詰のADR](determine-shortest-mate-and-cooks-with-bounded-df-pn-over-per-position-bounds-verified-upper-bound-handoff-and-stepwise-restoration.md)（以下、旧ADR）は、最短の詰み手数と本手順を求める目標`MateGoal::Shortest`と、余詰まで検査する目標`MateGoal::ShortestAndCooks`を4つの工程で構成し、置換表の鍵、第1工程から第2工程への検証済みの上界の受け渡し、および上限つきの不詰の検証の扱いを定めた。
旧ADRは、第3工程（本手順の復元）と第4工程（余詰の検査）が本手順の途中の局面から行う検証について、根より前に本手順の履歴を持つので戻る手の短絡も下界の再利用も行わないと定め、第3工程の攻め方の手番では残り手数以内の詰みを毎回照会して検証すると定めていた。

最短手数を確定した後の工程の訪問数は、この2つの扱いが大半を生んでいた。
古典詰め中将棋の作品集121問を余詰の検査まで解く条件では、総訪問数の61.4%を第4工程が使い、探索時間の62.0%を検証器が占めた。
300手を超える長編の第90図では、最短手数の確定までが8,050,485訪問であるのに対し、第3工程が93,764,102訪問を使った（[検証器の軽量化に先立つ診断](../../measurements/mate-search-verifier-lightening/mate-search-verifier-lightening-phase0.md)）。

エンジンの開発者は、[検証器の軽量化の設計書](../../plans/archived/mate-search-verifier-lightening.md)で、検証器が審判層`Game`で再生する局面数を減らす候補を1件ずつ測り、採用の条件を満たしたものを重ねた（[候補を単独で比べた測定](../../measurements/mate-search-verifier-lightening/mate-search-verifier-lightening-candidates.md)、[重ね合わせた最終測定](../../measurements/mate-search-verifier-lightening/mate-search-verifier-lightening-final.md)）。
本ADRは旧ADRを置き換える。

## 決定

目標ごとの4工程の構成、各工程の内容、置換表を局面だけの鍵で引く扱い、第2工程から第4工程の間は置換表の世代を進めない扱い、第1工程から第2工程への検証済みの上界の受け渡し、および上限つきの探索核が攻め方の経路上の反復手を展開から除外しない扱いは、旧ADRのまま保つ。
旧ADRから改めるのは、次の2点である。

1点目は上限つきの不詰の検証である。
戻る手の短絡と下界表による再利用は、検証の根より前に履歴がない場合に限らず、反復規則が`R1`で、元の開始局面より前に履歴がなく、元の開始局面から検証の根までの局面がすべて相異なる場合に行う。
下界表は第2工程の開始前にだけ消し、第2工程から第4工程まで共有する。
条件と根より前の局面への再訪の扱いは、[不詰の戻り枝と下界表のADR](close-back-edges-in-distinct-history-r1-bounded-disproof-verification-and-share-verified-lower-bounds-across-shortest-restoration-and-cook-stages.md)が定める。

2点目は第3工程と余詰手順の復元での攻め方の手である。
初手を除く攻め方の手番では、直近の詰み検証が登録した記録表の記録、その検証が返した上界手順、残り手数以内の詰みの照会の順に手を探す。
どの手も審判層で指して成立を確かめる点は変わらない。
条件は[本手順復元のADR](restore-principal-mate-lines-from-recorded-defending-replies-and-attacking-moves-of-the-latest-proof-verification.md)が定める。

## 検討した代案

第3工程と第4工程の検証を従来どおり履歴つきの独立した検証として扱い、短絡も再利用も行わない案は、上に述べた訪問数の偏りが残るので採らなかった。
下界表の寿命と攻め方の手の取り方についての代案は、上に挙げたそれぞれのADRに記した。

探索核の側で攻め方の節点の1手詰めを先読みして余詰の検査の訪問数を減らす案は、[前の設計書](../../plans/archived/mate-search-untried-techniques.md)の測定で、最短手数の確定までの訪問数を減らした一方で古典作品集の1問の余詰の検査が訪問数の上限を超えたので採っていない。
本決定の後は余詰の検査の訪問数そのものが減っているので、この案を再び測る余地はあるが、本ADRの範囲には含めない。

旧ADRが退けた代案（第1工程の探索核の値の持ち越し、上界の手順の全局面への上界の書き込み、上限の二分探索、および攻め方の経路上の反復手の除外）は引き続き採らない。

## 結果

既定の目標`MateGoal::Any`は第2工程以降を通らないので、動作は変わらない。
目標`MateGoal::Shortest`と`MateGoal::ShortestAndCooks`では、この2点の変更は最短手数を確定するまでの進捗を変えず、その後の工程の訪問数を減らす。
数値は[重ね合わせた最終測定](../../measurements/mate-search-verifier-lightening/mate-search-verifier-lightening-final.md)にある。

下界表の記録が第4工程の終わりまで残るので、余詰の検査まで行う探索の最大常駐メモリは、下界表の容量の上限 $H/8$ の範囲で増える。
置換表、記録表、および下界表の合計容量の上限 $21H/16$ は変わらない。

千手を超える作品の最短手数を確定できない点と、余詰の検査範囲が本手順上の攻め方の分岐と指定した延長手数に限られる点は、旧ADRと同じである。
最短手数の確定そのものは訪問数の大半を探索核が使っており、本決定では短くならない。
