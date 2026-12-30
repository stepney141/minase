# 規則セット

[English](../en/rule-sets.md) | 日本語

Minaseで対局を始めるには、`RuleSet`または`RulesFile`で規則セットを指定する必要があります。このページでは、用意されているプリセット、規則セットの書き方、および各規則オプションと修飾規則の意味をまとめています。厳密な定義や文献上の典拠については、[中将棋統合競技規則案](../../rules/chu-shogi.md)の第29条から第33条を参照してください。

## プリセット

プリセット名とオプション名は、どちらもASCIIの大文字と小文字を区別しません。

| プリセット | 概要 | 等価なオプション列 |
|---|---|---|
| `JCSA` | 日本中将棋連盟の競技規則のうち、千日手規則を`repetition:fourfold-draw`に置き換えた構成 | `lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard` |
| `lishogi` | lishogiで使われている規則 | `lion-counter:unconditional-non-lion+kirin-promotion-recapture+promotion:standard+lance-last-rank-rescue+repetition:fourfold-draw+exhaustion:immediate-bare-king+royal-capture-only` |
| `hachu` | HaChuの既定設定（"Okazaki rule" 無効、"Promote on entry" 有効、"Allow repeats" 無効） | `lion-counter:unconditional-non-lion+per-step-protection+promotion:standard+deferred-pawn-last-rank-only+forced-last-rank-promotion+repetition:forbid-any+exhaustion:none+royal-capture-only` |

## 規則セットの書き方

`RuleSet`には次の3通りの形式で指定できます。

### 1. プリセット

`JCSA`、`lishogi`、`hachu`のいずれかをそのまま指定します。

### 2. プリセットの差分指定

先頭にプリセット名を置き、変えたい点だけを`+`でつないで指定します。

- 4群のオプション（`キー:値`）を書くと、その群の選択が置き換わります。
- 修飾規則を書くと、その修飾規則が有効になります。
- 修飾規則の前に`no-`を付けて書くと、プリセットで有効になっているその修飾規則が外れます。

たとえば、`lishogi+exhaustion:none`はlishogi規則から裸玉の裁定を外した構成に、`lishogi+no-kirin-promotion-recapture`は修飾規則を1つ外した構成になります。すでに有効な修飾規則をもう一度足す`lishogi+royal-capture-only`のようにプリセットの内容を変えない指定、同じ群や修飾規則の重複、先頭にプリセットを置かない`no-`指定はいずれもエラーになります。

### 3. 完全指定

プリセットを使わず、4群（`lion-counter:`、`promotion:`、`repetition:`、`exhaustion:`）それぞれからオプションをちょうど1つずつ選び、必要に応じて修飾規則を加えて`+`でつなぎます。並び順は自由です。たとえば、`lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard`は`JCSA`と同じ意味になります。

## 規則ファイル（`RulesFile`）

`+`でつなぐ代わりに、上の3通りのいずれの形式でも、1行に1項目（プリセット、群オプション、修飾規則のいずれか）を書いたテキストファイルで規則セットを定義できます。ファイル内では`#`以降がコメントになります。このファイルを使うときは、`RuleSet`の代わりに、USIでは`setoption name RulesFile value /path/to/rules.txt`を、CECPでは`option RulesFile=/path/to/rules.txt`を指定してください。

```text
# lishogiから裸玉の裁定を除く
lishogi
exhaustion:none
```

## 4つの規則群

どの規則セットも、以下の4つの群からそれぞれ1つずつオプションを選びます。

### 先獅子（`lion-counter:`）

| オプション | 内容 |
|---|---|
| `lion-counter:protected` | 獅子以外の駒で獅子を取られた直後、相手に残る獅子に足があればすぐに取り返せませんが、足がなければ取り返せます（日本中将棋連盟・岡崎ルール）。 |
| `lion-counter:protected-non-lion` | 足の有無の条件は`lion-counter:protected`と同じですが、取り返しの禁止を獅子以外の駒による捕獲だけに限定します。獅子で獅子を取る手には通常の獅子捕獲規則が適用されます（HaChuで "Okazaki rule" を有効にした設定）。 |
| `lion-counter:unconditional-non-lion` | 獅子以外の駒で獅子を取られた直後は、足の有無にかかわらず、獅子以外の駒で獅子を取り返せません。獅子で獅子を取る手には通常の獅子捕獲規則が適用されます（lishogi・HaChuの既定設定）。 |

### 成り（`promotion:`）

| オプション | 内容 |
|---|---|
| `promotion:standard` | 日本中将棋連盟の標準の成り規則です。敵陣に入るときに成れるほか、不成にした駒は敵陣内または敵陣から出る捕獲や、敵陣への再入時に成れます（不成の歩兵が最奥段へ進むときに非捕獲で成れる救済を含みます）。 |
| `promotion:one-move-recovery` | 不成にした駒は、もう1回動かしたあと、次の非捕獲の手でも成れるようになります。ただし、不成・回復のための移動・回復後の成りのいずれも、到達升が敵陣内にある手に限ります（George Hodges『Middle Shogi Manual』方式）。 |
| `promotion:zone-with-entry-delay` | 移動元または移動先が敵陣である非捕獲の手でも成れます。ただし敵陣外から敵陣に入って不成を選んだ駒は、次の1手番だけ非捕獲での成りが禁止されます（捕獲を伴う成りは可能、HaChuで "Promote on entry" を無効にした設定）。 |

### 千日手・反復（`repetition:`）

| オプション | 内容 |
|---|---|
| `repetition:fourfold-draw` | 対局開始または直前の不可逆手から可逆手が先後合計12手以上続いた状態で、同一局面が4回出現したときに裁定します。原則は引き分けですが、反復区間を通じて一方の着手だけがすべて攻撃的着手だった場合は、その攻撃側が負けになります（lishogi方式）。 |
| `repetition:forbid-any` | 同じ手番の既出局面を再現する着手をすべて禁止（不合法）とします（HaChuの既定設定）。 |
| `repetition:forbid-fourth` | 同じ手番の既出局面の4回目の出現になる着手だけを禁止とし、2回目・3回目の再現は合法とします。 |

なお、日本中将棋連盟の仕掛け側変更義務による千日手（規則書の`repetition:initiator-obligation`）は、Minaseでは選択できません。

### 駒枯れ・裸玉（`exhaustion:`）

| オプション | 内容 |
|---|---|
| `exhaustion:standard` | 日本中将棋連盟の標準の駒枯れ規則です。最奥段で動けない歩兵・香車を除いて、双方に王駒が1枚ずつ残り、片方だけに余分な駒が1枚ある場合、王駒だけの側（裸玉側）が原則負けになります。余分な駒が歩兵・仲人の場合は成るまで決着せず、裸玉側が手番で余分な駒か相手の最後の王駒を次の1手で取れる場合は1手の猶予があります。双方とも裸玉で互いに取れない状態なら引き分けです。 |
| `exhaustion:none` | 駒枯れによる裁定を行いません。詰み・王駒捕獲・反復・合法手なしのみで決着します（HaChuの既定設定）。 |
| `exhaustion:immediate-bare-king` | lishogiの裸玉即時裁定です。裸玉側に対し、相手が王駒を含めて価値ある駒（歩兵・仲人・最奥段の動けない香車を除く）を2枚以上持ち、裸玉側が次の手で相手の王駒を取れず、さらに相手の価値ある駒が3枚以上あるかどれも裸玉に隣接していない場合に、裸玉側の負けとします。双方とも裸玉で互いに取れない状態なら引き分けです。 |

## 修飾規則

修飾規則は、どの規則セットにも追加できるオプションです（プリセットから外す場合は先頭に`no-`を付けます）。

| 修飾規則 | 内容 |
|---|---|
| `kirin-promotion-recapture` | 麒麟が獅子を取って獅子に成った直後、その新しい獅子を取り返す手を認めます（lishogi）。 |
| `per-step-protection` | 獅子の2段階移動で1段階目に歩兵または仲人を取った場合、その駒の利きが消えた盤面で足の有無を判定し、それが唯一の足だったなら2段階目で獅子を取る手を認めます（HaChu）。 |
| `lance-last-rank-rescue` | 不成にした香車にも、歩兵と同じく最奥段へ進むときに非捕獲で成る追加機会を与えます（lishogi・日本中将棋連盟の通信対局特例）。 |
| `go-between-last-rank-rescue` | 不成にした仲人にも、歩兵と同じく最奥段へ進むときに非捕獲で成る追加機会を与えます（岡崎ルール）。 |
| `deferred-pawn-last-rank-only` | 標準規則にある最奥段での歩兵の救済を置き換えます。敵陣進入時に不成を選んだ歩兵は、成れる手のうち最奥段へ進む手でしか成れず、その際は強制成りになります（HaChu）。 |
| `forced-last-rank-promotion` | 前方にしか進めない駒（歩兵と香車）は、成れる手で最奥段へ進むとき不成を選べず強制成りになります（HaChu）。 |
| `royal-capture-only` | 詰みだけでは終局せず、最後の王駒が実際に取られるまで対局を続けます（lishogi・HaChu）。 |
