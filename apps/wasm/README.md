# minase 中将棋

同じリポジトリにある中将棋エンジン [minase](../../crates/minase) を WebAssembly にコンパイルし、ブラウザ内だけで動かす中将棋の対局アプリである。
公開先は [GitHub Pages](https://stepney141.net/minase/wasm/) である。

対局には WebAssembly の実行を一時中断できる JavaScript Promise Integration（JSPI）に対応したブラウザが必要である。
Linux 版と Android 版の Chrome は 137 以降、Linux 版の Firefox は 153 以降に対応する。
Edge 137 以降と Safari 27 以降（iOS 27 以降）も JSPI に対応するが、対局の動作は未検証である。

対局画面は日本語と英語で表示できる。
URL の引数 `lang=ja` または `lang=en` で言語を指定でき、指定がない場合はブラウザの優先言語のうち最初に対応するものを使い、どちらにも当たらなければ英語にする。
見出しの横のボタンで切り替えるとページを読み込み直すため、対局中は切り替えられない。
`/script/`、`/deep/`、`/preview/` の確認用ページは日本語だけである。

パソコンでは左に盤、右に「対局」「棋譜・解析」「ログ」の3タブを表示し、狭い画面ではヘッダーのすぐ下に盤を表示する。
「対局」タブで手番と対局相手の思考時間を選べる。
「新規対局」で対局を始めると、「棋譜・解析」または直前に見ていた対局用のタブへ切り替わる。
「詳細設定…」では時間方式、対局規則、開始局面、評価関数などを変更できる。
投了は確認画面で承認すると実行される。
盤の下には対局状態と盤の反転、対局記録のコピーがある。

「棋譜・解析」タブでは、棋譜を1手ずつ進めながら探索情報と評価値グラフを確認できる。
終局後に「局面解析」をオンにすると、表示中の局面をリアルタイムで解析する。
解析は局面を移動するたびに追従し、最大32本の候補手と、候補に含まれる場合は実戦手の順位を表示する。

盤、棋譜、評価値グラフなどの画面部品は [`packages/chushogi-ui/`](../../packages/chushogi-ui) にあり、デスクトップ版と共有する。
ページの組み立て、対局の進行、およびバックグラウンドでエンジンを動かす Worker との通信は `apps/wasm/` が担う。

## 手元でのビルド

Rust は `rustup` で管理し、`apps/wasm/rust-toolchain.toml` の Rust 1.100.0 と `wasm32-unknown-unknown` を使う。
Node.js はルートの `.node-version` に記載した 24 系を使う。
リポジトリのルートで次を実行する。

```sh
(cd apps/wasm && rustup show && cargo install wasm-bindgen-cli --version 0.2.130 --locked)
npm ci
(cd apps/wasm && RUSTFLAGS="" cargo nextest run --locked --workspace)
npm run build:wasm --workspace apps/wasm
npm run fetch:net --workspace apps/wasm
npm run typecheck --workspace apps/wasm
npm test --workspace apps/wasm
npm run build --workspace apps/wasm
npm run preview --workspace apps/wasm
```

`build:wasm` は `apps/wasm/` で `RUSTFLAGS=""` を指定して Cargo を実行するため、親ディレクトリのコンパイル設定を引き継がない。
`RUSTFLAGS` より優先される `CARGO_ENCODED_RUSTFLAGS` が定義されていると、空文字列であっても `build:wasm` はビルドを始めずにエラーで終わるので、先に設定を解除する。

`fetch:net` は [`apps/standard-net.json`](../standard-net.json) に記載したリビジョンの評価ネットを取得し、ファイル長とハッシュ値（SHA-256）が一致した場合だけ `apps/wasm/site/public/nets/` に保存する。
ビルドしたサイトは `apps/wasm/site/dist/` に出力される。
差分更新型のニューラルネットワーク評価関数（NNUE）を選んだ Worker は、評価ネットを同じサイトから読み込む。
駒位置表と2駒関係補正（PST＋FM）を選んだ Worker は WebAssembly に埋め込まれた重みを使い、評価ネットを取得しない。

## ブラウザでの確認

[`/script/`](http://localhost:4173/minase/wasm/script/) は、時刻つきの将棋エンジン通信プロトコル（USI）の台本で、探索中の指示に対する応答の順序を確かめる。
`stop` に対する応答の遅延、`ponderhit` の後の締切の超過、および WebAssembly の線形メモリの大きさも測る。
URL の引数 `evaluation=nnue` または `evaluation=pst` で台本と応答時間の測定に使う評価関数を指定する。
既定は `nnue` である。
`pollIntervalMs` と `byoyomiMarginMs`（0〜999）で測定時の設定を上書きできる。
線形メモリの測定では、NNUE と PST＋FM の両方で置換表を再設定し、NNUE、PST＋FM、NNUE の順に Worker を作り直す。

[`/deep/`](http://localhost:4173/minase/wasm/deep/) は、探索の調整用の WebAssembly で深さ 19 まで探索し、照会した手数、各深さのノード数、および最善手を記録する。
既定の台本は 473 手目まで進める `site/public/deep/deep-recursion-k473.usi` である。
474 手目まで進める台本は、URL の引数 `script=deep/deep-recursion.usi` で指定できる。
別の台本を `site/public/` に置くと、URL の引数 `script=deep/other.usi` などで、配信先のルートからの相対パスを指定できる。
台本には `isready` を含め、最終行を `go depth 19` にする。
完了まで数分かかることがある。

[`/preview/`](http://localhost:4173/minase/wasm/preview/) は、9,998 手の棋譜をプレビューし、局面の照会で画面のスレッドが塞がる時間を 10 回測る。
`/script/`、`/deep/`、`/preview/` の各ページには、結果をコピーできる JSON 欄がある。

ビルド後、次のコマンドを実行すると、ローカルのプレビューが立ち上がり、Linux の `google-chrome-stable` または `firefox` を、画面を表示しないヘッドレスモードで起動してページを開く。
結果は標準出力に JSON 形式で出す。

```sh
npm run --silent check:browsers --workspace apps/wasm -- --page script --browser chrome --query evaluation=nnue
npm run --silent check:browsers --workspace apps/wasm -- --page script --browser firefox --query evaluation=pst
npm run --silent check:browsers --workspace apps/wasm -- --page deep --browser chrome
npm run --silent check:browsers --workspace apps/wasm -- --page deep --browser firefox
npm run --silent check:browsers --workspace apps/wasm -- --page preview --browser chrome
npm run --silent check:browsers --workspace apps/wasm -- --page preview --browser firefox
npm run --silent check:browsers --workspace apps/wasm -- --page no-jspi --browser chrome
npm run --silent check:browsers --workspace apps/wasm -- --page no-jspi --browser firefox
```

Firefox の `no-jspi` は `javascript.options.wasm_js_promise_integration` をオフにし、WebAssembly 自体は使える状態で、対局画面の代わりに非対応の理由が表示されることを確かめる。
Chrome の `no-jspi` は JSPI だけを無効にできないため、WebAssembly を無効にして同じ表示を確かめる。

### ブラウザでの自動対局試験

ビルド後に `npm run --silent e2e:play --workspace apps/wasm` を実行すると、プレビューで配信した対局画面を `lang=ja` で開き、手番を選んで詳細設定を変更し、WebAssembly で動くエンジンと自動で対局する。
人間側は盤に表示された合法な移動先から、シード付きの乱数で着手を選ぶ。

```sh
npm run --silent e2e:play --workspace apps/wasm -- --browser chrome --evaluation nnue
npm run --silent e2e:play --workspace apps/wasm -- --browser firefox --evaluation pst --seat white --ponder --multipv 3
npm run --silent e2e:play --workspace apps/wasm -- --browser firefox --mode switch --evaluation nnue
npm run --silent e2e:play --workspace apps/wasm -- --browser firefox --evaluation nnue --time byoyomi --main-seconds 0 --byoyomi-seconds 1 --ponder --games 20 --limit-seconds 600
```

| 引数 | 指定値 |
| --- | --- |
| `--browser` | 必須。`chrome` または `firefox` |
| `--evaluation` | `nnue`（既定）または `pst` |
| `--seat` | 人間の手番。`black`（既定）または `white` |
| `--time` | `movetime`（既定）は固定思考時間。`--movetime-ms` の既定は 25 ms |
| | `clock` は秒読みなし。`--main-seconds` の既定は 300 秒 |
| | `byoyomi` は秒読みあり。`--main-seconds` の既定は 0 秒、`--byoyomi-seconds` の既定は 1 秒 |
| `--ponder` | 先読みを有効にする |
| `--multipv` | 読み筋の本数。既定は 1 |
| `--games` | `play` の局数。既定は 1 |
| `--rules` | `lishogi`（既定）、`JCSA`、`hachu` のいずれか |
| `--seed` | 0 以上 2³² 未満の整数。既定は 1。2 局目以降は 1 ずつ増やす |
| `--limit-seconds` | 1 局あたりの上限。既定は 300 秒 |

`--mode play`（既定）は同じ評価関数で続けて対局する。
`--mode switch` は 1 局目を終えた画面で評価関数を切り替え、2 局目を指す。
結果は標準出力に JSON 形式で記録し、時間切れやエラーが検出された場合は終了コード 1 を返す。
`--limit-seconds` の上限に達して投了した局は `cutoff` と記録し、完了した局には数えない。

```sh
npm run --silent e2e:play --workspace apps/wasm -- --browser chrome --mode restart
xvfb-run -a npm run --silent e2e:play --workspace apps/wasm -- --browser firefox --mode background
```

`--mode restart` は、投了（先読みの有無）および人間側の時間切れの直後に同じ画面で再戦し、接続ログと棋譜を照合する。
投了する場合は確認画面での承認から再戦開始までを同じブラウザタスク内で操作する。
`--mode background` は、先読みが始まった人間の手番で別のタブを前面にし、持ち時間を過ぎてから対局のタブに戻す。
このモードでは `--main-seconds`（既定は 10 秒）を変えられる。
実際にタブを切り替えるため、画面を表示するブラウザを使い、ディスプレイのない環境では上のように `xvfb-run` で起動する。
接続ログに終局後の `bestmove` がなければエンジン側で破棄されたと記録し、届いたときは区切りまでに着手やエラーになっていないことを確認する。

## 棋譜の動画出力

`npm run --silent replay:video --workspace apps/wasm` の末尾に USI の `position` コマンドを渡すと、その手順を1手ずつ再生した動画を GIF または MP4 で出力する。
`position` コマンドは、空白で区切った複数の引数としても、引用符で囲んだ1つの引数としても渡せる。
盤は対局画面と同じく、盤を描くライブラリの shogiground と駒の画像で描き、直前の着手の升に色を付ける。
実行には、`build:wasm` で作った規則照会用の WebAssembly、Linux の `google-chrome-stable`、および `ffmpeg` が必要である。

```sh
npm run --silent replay:video --workspace apps/wasm -- --out game.gif position startpos moves 7i7h 6d6e 7j7i
npm run --silent replay:video --workspace apps/wasm -- --out falcon.mp4 --rules JCSA+exhaustion:none --orientation white --ms-per-move 500 \
  "position sfen 11k/12/12/12/6P5/6+H5/12/12/12/12/12/K11 b - 1 moves 6e6d+ 1a2a 6f6g6f"
```

| 引数 | 指定値 |
| --- | --- |
| `--out` | 必須。出力先のファイル。拡張子の `.gif` または `.mp4` で形式が決まる |
| `--rules` | 着手の合法性を判定する、英語表記の規則オプション。既定は `JCSA`。プリセット名だけでも、`lishogi+exhaustion:none` や `lishogi+no-royal-capture-only` のように差分だけを加えても、完全指定を書いてもよい。表記は [競技規則書](../../docs/rules/chu-shogi.md)の第33条で定める |
| `--orientation` | 盤の手前に置く側。`black`（先手、既定）または `white`（後手） |
| `--ms-per-move` | 1手を表示する時間。20〜60000 ms の整数で、既定は 800 ms |

動画は開始局面の静止画から始まり、1手ごとに静止画が1枚進む。
各静止画は幅 684 ピクセル、高さ 744 ピクセルで、駒が滑る動きは含まない。
MP4 は H.264 で符号化し、同じ静止画のフレームを複製して毎秒30フレームにそろえる。
手順に非合法な着手があるとき、規則指定が不正なとき、または `--out` の拡張子が `.gif` と `.mp4` のどちらでもないときは、動画を出力せずにエラーで終了する。

描画に使う `site/replay/` のページは公開するサイトのビルドには含めず、コマンドが実行のたびに開発用のサーバーを起動して配信する。

## ライセンス

ブラウザ版のライセンスは GPL-3.0-or-later である。
全文は [LICENSE](LICENSE) にある。
