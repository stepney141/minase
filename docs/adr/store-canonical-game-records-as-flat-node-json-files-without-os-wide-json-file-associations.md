# デスクトップアプリの正準棋譜を平坦なノード配列の.jsonファイルで保存し、OS全体の.json拡張子の関連付けは登録しない

## ステータス

承認済み。決定日は2027年1月1日。

## コンテキスト

デスクトップアプリでは、[最初の公開版](../plans/archived/desktop-app-mvp.md)から分岐編集、一括解析、しおり、および詰み探索との連携を加える[後続の機能拡張](../plans/desktop-app-study-and-play.md)まで、破壊的変更なく使える正準棋譜の形式を定める必要があった（[事前検証の設計書](../plans/archived/desktop-architecture-verification.md)）。
中将棋の棋譜は数千手に及び得るため、分岐木を入れ子のJSONオブジェクトで表すと、再帰的なデシリアライズでスタックを使い切る危険がある。
加えて、採用規則をプリセット名で保存したり非正準の指し手表記を許したりすると、将来の定義変更や表記揺れで同一棋譜の再現性が崩れる。
詰み探索についても、[詰み探索の反復規則のADR](adjudicate-recurrence-since-the-diagram-as-the-attackers-failure-in-a-mate-search-referee-wrapping-the-game.md)に従い問題図以降の同一局面の初回再出現を攻め方の失敗として扱い、[詰み探索の検討出力のADR](expose-iterative-mate-search-up-to-8192-plies-with-examination-across-native-and-wasm-usi-behind-isready.md)が定める8種類の検討ノートを返すため、対局の着手木とは独立した検証規則を持つ記録欄が要る。
ファイル拡張子については事前検証で独自拡張子（`.mchu`）も候補に挙げたが、エンジンの開発者は、中身がJSONである以上は標準の`.json`拡張子を使って複雑さを最小に抑え、他のJSONファイルの既定アプリを奪わないようOS全体のダブルクリックによる関連付けは登録しない方針を選んだ。

## 決定

正準棋譜ファイルは拡張子を`.json`とし、識別用のヘッダ欄（`"format": "minase-chu-kifu"`および整数の`"schema_version": 1`）を先に検査してから、未知のフィールドと全階層の重複キーを拒否して読み込む平坦なノード配列のJSON形式とする。
採用規則は`minase_core::Rules::to_string()`が出力する正準文字列との完全一致だけを、開始局面は局面表記のSFENを5欄に拡張した`to_extended_sfen`と一致する文字列（`SetupPosition::restore_position()`で先獅子と成り保留を復元）だけを受理する。
`nodes`配列は添字`0`を着手なしの根とし、添字`1`以上を`parent < index`かつ親ごとに一意な対局用の通信規約であるUSIの正準な指し手文字列としたうえで、`minase_core::Game::play_with_undo`と`unplay`による非再帰の走査で全分岐の合法性と終局後に子ノードがないことを検証する。
評価値は通常の評価値を表す`cp`と詰み手数を表す符号つきの`mate`（`+0`と`-0`を区別）を別バリアントで持ち、読み筋`pv`は読込時にUSIの構文だけを検査して分岐として取り込むときに`Game`で合法性を検証する。
独立した`mate_records`欄では、問題図からの初回の再出現の拒否、王手の条件、および8種類の`mate_notes`を検証する。
また、利用者のパソコン内にある他の`.json`ファイルとの衝突を避けるためTauriの`fileAssociations`は登録せず、棋譜ファイルはファイル選択ダイアログ、履歴一覧、ウィンドウへのドラッグ＆ドロップ、および起動引数で開く。

[最初の公開版の実装](../plans/archived/desktop-app-mvp.md)で`apps/desktop/`を実装した後は棋譜モジュールのソースコメントを各欄の仕様の正とし、実装前の基準となる最小の有効例と代表的な拒否例を次に示す。

```json
{
  "format": "minase-chu-kifu",
  "schema_version": 1,
  "rules": "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard",
  "start_sfen": "lfcsgekgscfl/a1b1txot1b1a/mvrhdqndhrvm/pppppppppppp/3i4i3/12/12/3I4I3/PPPPPPPPPPPP/MVRHDNQDHRVM/A1B1TOXT1B1A/LFCSGKEGSCFL b - 1 -",
  "nodes": [
    { "parent": null, "usi": null },
    {
      "parent": 0,
      "usi": "7i7h",
      "elapsed_ms": 1200,
      "comment": "初手",
      "evaluations": [
        {
          "score": { "kind": "cp", "value": 35 },
          "bound": "exact",
          "perspective": "black",
          "depth": 12,
          "nodes": 48210,
          "multipv": 1,
          "pv": ["6d6e", "6i6h"],
          "engine": "minase 4.0.0",
          "net_sha256": "546d2085eeadd7bf54f4e2d3dbe777cdbf6e77698ce3187377b17a2cf3f483c7"
        }
      ]
    },
    { "parent": 0, "usi": "6i6h" }
  ],
  "metadata": { "played_at_ms": 1798761600000, "black": "先手", "white": "後手", "result": "black_win", "title": "例題" },
  "bookmarks": [{ "node": 1, "label": "検討開始" }],
  "mate_records": []
}
```

```json
// 拒否例1：未知のschema_version、プリセット名や旧規則コードのrules、または5欄に満たないstart_sfen
{ "format": "minase-chu-kifu", "schema_version": 2, "rules": "JCSA", "start_sfen": "... b - 1", "nodes": [{ "parent": null, "usi": null }] }
// 拒否例2：parent < index違反、同一親での同一着手重複、非正準の指し手表記（"7i7h="）、終局後の子ノード、または不合法手
{ "parent": 1, "usi": "7i7h=" }
```

## 検討した代案

`.mchu`などの独自拡張子や`.minase.json`のような二重拡張子を導入する案は、中身が標準的なJSONであるにもかかわらず拡張子と関連付けの管理を増やすため、複雑さを最小にするエンジンの開発者の決定により採らなかった。

`.json`拡張子のままOS全体のファイル関連付け（`fileAssociations`）を登録する案は、利用者の環境にある無関係なJSONファイルの既定アプリを奪うため採らなかった。

分岐木を入れ子の子配列で表す案は、長い手数の棋譜で再帰処理によるスタックの枯渇を招くため採らなかった。
規則をプリセット名で保存する案はプリセットの定義が変わったときに棋譜の意味が変わるため採らず、評価値を単一の整数で表す案は`mate +0`と`mate -0`を区別できなくなるため採らなかった。

## 結果

正準棋譜は標準のJSONツールやテキストエディタでそのまま扱え、読込境界を通過した時点で全分岐の合法性と表記の一意性が保証される。
ダブルクリックによるOS全体の自動関連付けは行わないため、[エンジン管理とカスタマイズの設計書](../plans/desktop-app-engines-and-customization.md)で扱うOS統合では、ウィンドウへのドラッグ＆ドロップとコマンドラインの起動引数（OSの「このアプリで開く」からの起動を含む）による読込を整える。
