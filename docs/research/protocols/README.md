# プロトコル調査文書の索引

本ディレクトリは、[プロトコル層の設計書](../../plans/archived/protocol-layer.md)のフェーズ1で作成した仕様調査の成果物を収める。各文書は、RULES.mdと同じ様式で参照日付きの典拠を明記した永続的な参照資料であり、2026年8月10日の同書のフェーズ2の設計確定はこれらを正として行った。3文書の初版の参照日はいずれも2026年8月10日である。

## 各文書の範囲

[cecp.md](cecp.md) は、CECPプロトコルの正典仕様とWinBoardの変則将棋拡張を扱う。コマンド体系、feature交渉、複数レグ指し手表記、12×12盤と変則chuの指定、feature optionによるオプション公開、局面設定の形式を記録し、仕様に明文がない事項を未確認一覧に集約する。設計書の調査対象「CECPプロトコル仕様とWinBoardの変則将棋拡張」に対応する。

[hachu.md](hachu.md) は、中将棋エンジンHaChuのソースコードを扱う。CECPでの中将棋対局の実装例として、起動時のfeature送信、指し手表記の実際の送受信（じっとの`@@@@`転用を含む）、setboardの受理形式と駒文字表、規則実装とRULES.mdの規則コードとの対応、仕様文書と実装の乖離を記録する。設計書の調査対象「HaChuのソースコード」に対応する。

[usi-lishogi.md](usi-lishogi.md) は、USI原典仕様とlishogi系の中将棋表記を扱う。USIのコマンド体系、option宣言とsetoptionの仕様、shogiopsとscalashogiの座標系・駒種文字・SFEN4欄構文・指し手表記、lishogi-botによる接続経路、2026年8月10日時点の`parse_sfen`との照合結果を記録する。設計書の調査対象「USI原典仕様とlishogi系拡張」に対応し、[ランダム対局検証ハーネスの設計書](../../plans/archived/random-play.md)のフェーズ2の`to_sfen`が参照する表記規範である。

[xboard-4-9-1.md](xboard-4-9-1.md) は、人間がXBoard 4.9.1およびWinBoard 4.9.1上で対局するために必要なCECP実装の細部を扱う（参照日は2026年12月10日）。`feature highlight=1`の有効条件とクリック状態遷移、同一升を1段階（1レグ）として送るじっと（空升往復の手待ち手）入力、エンジンからGUIへ送る2段階移動の1行送信、`undo`と`remove`、思考出力、および`-firstOptions`のコンマ区切り制限を、XBoard 4.9.1、HaChu 0.21（Debian収録の原作者版）、Fairy-Stockfish、およびcutechessのソースとXBoard実機で確認して記録する。

## 文書間の分担

CECPの仕様そのものはcecp.mdが、フォーク版HaChu（0.23）の実装はhachu.mdが、XBoard 4.9.1およびDebian収録の原作者版HaChu（0.21）の実装と実機挙動はxboard-4-9-1.mdが持つ。2026年8月10日の初版作成時にcecp.mdとhachu.mdの間で確認結果が異なった事項はhachu.mdを優先する。一方、2026年12月10日の追加調査で判明したXBoard 4.9.1および原作者版HaChu 0.21の事実（移動元の升自身のハイライトによる同一升1レグのじっと入力や、1行形式の2レグ`move`受理など）はxboard-4-9-1.mdを正とし、cecp.mdとhachu.mdから参照している。
