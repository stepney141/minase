# minase-botの対人戦343局で1手で勝てた局面を調べる

## 目的

[評価関数や探索係数を比較した自己対局の記録](direct-screlu-immediate-results.md)には、相手を裸玉にして直ちに勝てるのに別の手を指し、手数の上限に達した局があった。
そこで、lishogi上のminase-botが対人戦で1手の勝ちを逃したことがあるかを、[駒配置の調査で保存した棋譜](piece-placement-census.md)で確かめた。
裸玉の裁定や最後の王駒の捕獲を含め、勝ちが決まるすべての手を対象とした。

## コマンドライン

`data/worktrees/`があるリポジトリ本体のルートで実行する。
ビルドと集計には、メモリ使用量を制限する測定機専用のコマンド`compute`を使った。

[bot.rs](direct-screlu-bot-finishes/bot.rs)はminase-botの各着手の直前にすべての合法手を1手ずつ試し、その場で勝ちや引き分けになる手を記録する。
[count.py](direct-screlu-bot-finishes/count.py)はその結果を集計する。
1手で勝てる手はすべて、[別の再生プログラム](direct-screlu-opening-files/referee.rs)で初手から再生し、勝敗とその理由を確かめる。

```bash
set -euo pipefail
work=$PWD/data/worktrees/direct-screlu-search-coefficients
base=$work/docs/measurements/adhoc
src=$base/direct-screlu-bot-finishes
d=$(mktemp -d)
check=$(mktemp -d)
cp "$src/bot.rs" "$d/"
cat > "$d/Cargo.toml" <<EOF
[package]
name = "bot-results"
version = "0.1.0"
edition = "2024"

[[bin]]
name = "bot-results"
path = "bot.rs"

[dependencies]
minase-core = { path = "$work/crates/minase-core" }
serde_json = "=1.0.157"
[workspace]
EOF
compute cargo build --offline --release --jobs 1 --manifest-path "$d/Cargo.toml"
compute env CARGO_BUILD_JOBS=1 /usr/bin/bash "$base/direct-screlu-opening-files/build.sh" "$check"
compute python3 -I "$src/count.py" "$base/piece-placement-census/bot.ndjson" \
    "$d/target/release/bot-results" "$check/target/release/referee" "$d/events.jsonl"
```

## エンジン

今回は探索を行わず、記録された手とその代わりに指せた手を審判で調べた。
棋譜は2026年11月2日に取得した[lishogi上のminase-botの対局記録](piece-placement-census/bot.ndjson)を使った。
通常の初期配置から始まる対人戦に絞るため、全372局のうち、開始局面の指定がある27局と、相手もBotの2局を除いた。
対象は2026年9月18日から2026年11月1日までに始まった343局で、当時の複数の版や異なる持ち時間での対局を含む。

審判にはコミット`53691c8b`の`minase-core`を使い、[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)を`lishogi`、規則コードを`L1,L2,P0,P3,R1,E1,E3`とした。
実戦の手で勝ちが確定せず、ほかの合法手なら指した直後に勝ちと裁定される場合を見逃しとした。
負けた局では、1手で引き分けにできた手番も同様に調べた。
投了や時間切れで指す機会がなかった手番は集計に含めていない。

## 環境

2026年12月16日にIntel Core Ultra 7 265KFの19番の論理コアだけを使い、ほかの対局と並行して棋譜を再生した。

## 結果

全343局の84,286手を再生できた。
そのうちminase-botが指した42,133手について、延べ3,375,839通りの合法手を調べた。
次の表に、lishogiの棋譜に記録された終局理由とminase-botから見た勝敗を示す。

| 終局理由 | 勝ち | 負け | 引き分け |
|---|---:|---:|---:|
| 投了 | 206 | 58 | 0 |
| 時間切れ | 18 | 18 | 0 |
| 最後の王駒の捕獲 | 30 | 5 | 0 |
| 裸玉 | 0 | 3 | 0 |
| 同一局面の反復 | 0 | 2 | 3 |
| 合計 | 254 | 86 | 3 |

投了と時間切れの300局では棋譜の最後の局面でも規則上は対局が続いていた。
ほかの43局は、記録された勝敗と再生時の裁定が一致した。
同一局面の反復による負けが2局あるのは、規則R1では反復の区間で一方だけが攻撃的着手を続けると、その側の負けになるためである。

1手で勝てたのは30局の30手番で、勝てる手は延べ38通りあった。
いずれも最後の王駒を取る手で、実戦でも30回ともその場で勝った。
相手を裸玉にして勝てる手はなかった。
実戦で裸玉の裁定があった3局はすべてminase-botの負けだった。
負けた86局で、1手で引き分けにできた手番もなかった。

## 結論

記録された着手には1手で勝てる手の見逃しはなかった。
ただし、裸玉にして勝てる局面でminase-botに手番が回った例はなく、裸玉による勝ちを選べるかどうかは確かめられなかった。
今回の改良版を人間と対局させたときの見逃しの頻度も、この記録からは推定できない。
