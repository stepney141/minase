# 固定時間（movetime）の探索に関する先行実装調査

本書は、将棋のUSIやチェスのUCIにおける`go movetime <ms>`、およびXBoard系の通信規約CECPにおける`st`のように、1手の思考時間を固定して探索させる指定の先行実装をソースで確かめた調査メモである。
具体的には、Stockfish、YaneuraOu、およびHaChuが探索をいつ止め、打ち切った反復の結果をどう扱うかと、対局管理ツールのcutechessおよびfastchessが時間切れをどう判定するかを調べた。
調査日は2026年10月25日である。
当時のminase 2.5.0の挙動とlishogiの通信対局ログの集計は[固定時間（movetime）の探索に関するminase 2.5.0の扱いとlishogi通信対局での思考時間集計](../audits/lishogi-correspondence-movetime-usage-2026-10-25.md)に、採用した設計は[固定時間（movetime）の探索の締切と途中結果](../plans/archived/movetime-deadline.md)および設計判断の記録（ADR）「[時計と併用しない固定時間の探索も締切まで反復を始め、締切で打ち切った反復の途中結果で指す](../adr/search-movetime-only-limits-to-the-deadline-and-play-partial-results.md)」にある。

## 要点

StockfishとYaneuraOuは、固定時間の探索では反復の境界で止める時間管理を使わず、経過時間が指定値に達した時点で探索を打ち切る。
打ち切った反復で読み終えた手が直前の最善手を上回っていれば、その手を指す。
ただし、どちらも打ち切った反復の負けの評価値を信用せず前の反復の結果へ戻す処理を持ち、YaneuraOuは詰みを読み切ると時間管理と無関係に反復を打ち切る。
一方、HaChuの固定時間モードは、経過時間が残り時間の0.16倍を超えると次の反復を始めないため、1手の時間を使い切らない。
対局ツールのcutechessとfastchessは、1手固定時間を`go movetime`でエンジンへ送り、思考時間が指定値と`timemargin`（既定値0）の和を超えた手を時間切れとする。

## StockfishとYaneuraOuの固定時間の探索

参照した版は、Stockfishがコミット5c4cef0b（2026年10月13日）、YaneuraOuがコミットc1b80eaa（2026年9月14日）である。

Stockfishは、時間管理を使うかを持ち時間の有無だけで決める（`src/search.h:183`の`use_time_management()`は`time[WHITE] || time[BLACK]`を返す）。
`movetime`だけを指定した探索では、反復の完了時に止めるかを判断するブロック（`src/search.cpp:590`から始まる`totalTime`の判定）を通らない。
探索を止めるのは`check_time`だけであり、経過時間が`movetime`に達した時点で停止フラグを立てる（`src/search.cpp:2158-2159`）。
反復の完了時の判定ブロックにある、3手以内の詰みを見つけたときの早期終了と、合法手が1つのときに思考時間を500 msに抑える上限も、`movetime`では働かない。

打ち切った反復の結果を使う専用の機構はなく、根の手の表（`rootMoves`）の更新規則がその働きを担う。
反復の開始時に各手の評価値を前回の値として保存し（`src/search.cpp:358-363`）、根で手を読み終えるたびに評価値を更新する。
ただし停止の要求が出ていれば、その手の評価値を更新せずに探索から戻る（`src/search.cpp:1468`）。
最初の手と、αを更新した手だけが新しい評価値を持ち、それ以外の手は最低値になる（`src/search.cpp:1538`）。
aspiration windowsが根の探索に与える評価値の下限と上限を窓と呼ぶ。
窓ごとに根の手の表を安定ソートしてから停止を確かめる（`src/search.cpp:420, 425, 514`）。
このため、打ち切られた反復で直前の最善手を読み終え、後の手がそれを上回っていれば、その手が先頭に来て指される。
直前の最善手を読み終える前に打ち切られた場合は、前の反復の結果が先頭に残る。
例外として、打ち切られた反復で先頭の手が負けの確定値を持つ場合と、前の反復で見つけた詰みの評価値を失った場合は、前の反復の最善手と評価値へ戻す（`src/search.cpp:526-560`）。
複数スレッドの結果は、各スレッドの先頭の手について評価値の投票で選び、投票に完了深さは掛けない（`src/thread.cpp:354-367`）。

YaneuraOuは、`movetime`、深さ、ノード数、詰み探索、または無制限の指定があれば時間管理を使わない（`source/search.h:198`）。
`movetime`の探索では、最小、目安、上限の各時間をすべて`movetime`にし（`source/timeman.cpp:189-191`）、深さ1の完了後に経過時間が`movetime`に達した時点で打ち切る（`source/engine/yaneuraou-engine/yaneuraou-search.cpp:5541-5549`）。
根の手の表の扱いはStockfishと同じであり、`yaneuraou-search.cpp`の1592行（前回の評価値の保存）、4083行（停止時に更新せず戻る）、4171行（αを更新しない手を最低値にする）、1729行と1806行（安定な整列）が対応する。
打ち切られた反復で先頭の手が負けの評価値を持つ場合は、前の反復の最善手と評価値へ戻す（`yaneuraou-search.cpp:1864`）。
また、YaneuraOuは、詰みまたは詰まされる評価値を得たうえで、詰みまでの手数に対して十分な深さまで反復した場合に、時間管理の有無と無関係に反復を打ち切る（`yaneuraou-search.cpp:1900-1914`）。
複数スレッドの投票には、評価値に完了深さを掛けた値を使う（`yaneuraou-search.cpp:599-621`）。

## HaChuの1手固定時間

中将棋のエンジンHaChuは、Debianのhachuパッケージのソース（コミット822d512）で確かめた。
CECPの`st`は`timePerMove`を設定して固定時間のモードに入るだけであり（`hachu.c:3030`）、探索に使う時間は`time`で通知された残り時間から決まる（`hachu.c:2876, 2937`）。
固定時間のモードでは、反復の開始を許す時間をその残り時間の0.16倍、探索の打ち切りを約0.98倍とする（`hachu.c:2816-2819`）。
完了した反復の後、経過時間が前者を超えていれば次の反復を始めず（`hachu.c:2397`）、後者を超えると探索を打ち切る（`hachu.c:2903`）。
呼び出し側が`st`の値と同じ時間を`time`で通知する場合、これはStockfishやYaneuraOuと異なり、1手の時間を使い切らない方式である。
打ち切った反復の結果の扱いは確かめていない。

## 対局ツールの1手固定時間

参照した版は、cutechessがコミット5e84232（2026年7月14日）、fastchessがコミットebfd64c（2026年10月11日）である。

cutechessは、1手固定時間（`st`）の対局で`go movetime <残り時間>`を送り（`projects/lib/src/uciengine.cpp:274`）、残り時間は毎手`st`の値に戻す（`projects/lib/src/timecontrol.cpp:224-225, 365-366`）。
思考時間が残り時間と`timemargin`の和を超えた手を時間切れとする（`projects/lib/src/timecontrol.cpp:362`）。
`timemargin`の既定値は0である（`projects/lib/src/timecontrol.cpp:55, 72`）。

fastchessも、1手固定時間で`go movetime`を送り（`app/src/engine/uci_engine.cpp:134-135`）、思考時間を引いた残り時間が`-timemargin`を下回った手を時間切れとする（`app/src/game/timecontrol/timecontrol.cpp:46-49`）。
`timemargin`の既定値は0であり（`app/src/game/timecontrol/timecontrol.hpp:27`）、1手固定時間と持ち時間は併用できない（`app/src/cli/sanitize.cpp:124`）。
