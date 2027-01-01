# minase 中将棋

中将棋エンジン [minase 3.8.0](https://github.com/stepney141/minase/tree/v3.8.0)（[crates.io](https://crates.io/crates/minase/3.8.0)）を WebAssembly にコンパイルし、ブラウザ内だけで動かす中将棋の対局アプリです。
現在開発中で、[GitHub Pages](https://stepney141.net/minase-chushogi-wasm/) で準備中のページを公開します。

対局には WebAssembly の JSPI に対応するブラウザが必要です。
Linux 版と Android 版の Chrome は 137 以降、Linux 版の Firefox は 153 以降に対応します。
Edge 137 以降と Safari 27 以降（iOS 27 以降）も JSPI に対応しますが、対局の動作は未検証です。

対局画面は日本語と英語で表示できます。
URL の引数 `lang=ja` または `lang=en` で言語を指定でき、指定がない場合はブラウザの優先言語のうち最初に対応するものを使い、どちらにも当たらなければ英語にします。
見出しの横のボタンで切り替えるとページを読み込み直すため、対局中は切り替えられません。
`/script/`、`/deep/`、`/preview/` の確認用ページは日本語だけです。

パソコンでは左に盤、右に「対局」「棋譜・解析」「ログ」の3タブを表示し、狭い画面ではヘッダーのすぐ下に盤を表示します。
「対局」タブで手番と AI の思考時間を選べ、「新規対局」で対局を始めると「棋譜・解析」または直前に見ていた対局用のタブへ切り替わります。
「詳細設定…」では時間方式、対局規則、開始局面、評価関数などを変更できます。
投了は確認画面で承認すると実行されます。
盤の下には対局状態と盤の反転、対局記録のコピーがあります。

「棋譜・解析」タブでは、棋譜を1手ずつ進めながら探索情報と評価値グラフを確認できます。
終局後に「局面解析」をオンにすると、表示中の局面をリアルタイムで解析します。
解析は局面を移動するたびに追従し、最大32本の候補手と、候補に含まれる場合は実戦手の順位を表示します。

人間対 AI の画面と規則照会は [minase-gui の `dc03a6c`](https://github.com/stepney141/minase-gui/tree/dc03a6c52bcc2013718c8cfa150ba2613426946f) から移植しました。
盤、棋譜、評価値グラフなどの共通の画面部品は minase-gui と共有しており、[minase-chushogi-ui](https://github.com/stepney141/minase-chushogi-ui) のコミットを `package.json` に SHA で指定して取り込んでいます。
共通の画面部品の変更は、この SHA を更新して取り込みます。
ページの組み立て、設定、対局の進行、および Worker の接続は、このリポジトリだけのコードです。
版の更新手順は [minase-chushogi-ui の README](https://github.com/stepney141/minase-chushogi-ui#手元での同時編集と-sha-の更新) にあります。

## 手元でのビルド

Rust は `rustup` で管理し、`rust-toolchain.toml` の Rust 1.100.0 と `wasm32-unknown-unknown` を使います。
Node.js は `.node-version` に記載した 25.8.2 を使います。
リポジトリのルートで次を実行します。

```sh
rustup show
cargo install wasm-bindgen-cli --version 0.2.130 --locked
npm ci
cargo test --locked -p minase-wasm-rules
npm run build:wasm
npm run fetch:net
npm run typecheck
npm test
npm run build
npm run preview
```

`npm run fetch:net` は `net.json` に記載したリビジョンの NNUE 評価ネットを取得し、ファイル長と SHA-256 が一致した場合だけ `site/public/nets/` に保存します。
ビルドしたサイトは `site/dist/` に出力され、NNUE を選んだ Worker は評価ネットを同じサイトから読み込みます。
PST＋FM を選んだ Worker は wasm に埋め込まれた重みを使い、評価ネットを取得しません。

## ブラウザでの確認

[`/script/`](http://localhost:4173/minase-chushogi-wasm/script/) は、時刻つきの USI の台本で、探索中の指示に対する応答の順序を確かめます。
`stop` に対する応答の遅延、`ponderhit` の後の締切の超過、および wasm の線形メモリの大きさも測ります。
URL の引数 `evaluation=nnue` または `evaluation=pst` で台本と応答時間の測定に使う評価関数を指定します。
既定は `nnue` です。
`pollIntervalMs` と `byoyomiMarginMs`（0〜999）で測定時の設定を上書きできます。
線形メモリの測定では、NNUE と PST＋FM の両方で置換表を再設定し、NNUE、PST＋FM、NNUE の順に Worker を作り直します。

[`/deep/`](http://localhost:4173/minase-chushogi-wasm/deep/) は、探索の調整用の wasm で深さ 19 まで探索し、照会した手数、各深さのノード数、および最善手を記録します。
既定の台本は 473 手目まで進める `site/public/deep/deep-recursion-k473.usi` です。
474 手目まで進める台本は、URL の引数 `script=deep/deep-recursion.usi` で指定できます。
別の台本を `site/public/` に置くと、URL の引数 `script=deep/other.usi` などで、配信先のルートからの相対パスを指定できます。
台本は `isready` を含み、最終行を `go depth 19` にしてください。
完了まで数分かかることがあります。

[`/preview/`](http://localhost:4173/minase-chushogi-wasm/preview/) は、9,998 手の棋譜をプレビューし、局面の照会で画面のスレッドが塞がる時間を 10 回測ります。
各ページに、結果をコピーできる JSON 欄があります。

ビルド後、次のコマンドを実行すると、ローカルのプレビューが立ち上がり、Linux の `google-chrome-stable` または `firefox` がヘッドレスでページを開きます。
結果の JSON は標準出力に出ます。

```sh
npm run --silent check:browsers -- --page script --browser chrome --query evaluation=nnue
npm run --silent check:browsers -- --page script --browser firefox --query evaluation=pst
npm run --silent check:browsers -- --page deep --browser chrome
npm run --silent check:browsers -- --page preview --browser chrome
npm run --silent check:browsers -- --page preview --browser firefox
npm run --silent check:browsers -- --page no-jspi --browser chrome
npm run --silent check:browsers -- --page no-jspi --browser firefox
```

Firefox の `no-jspi` は `javascript.options.wasm_js_promise_integration` をオフにし、WebAssembly 自体は使える状態で、対局画面の代わりに非対応の理由が表示されることを確かめます。
Chrome の `no-jspi` は JSPI だけを無効にできないため、WebAssembly を無効にして同じ表示を確かめます。

### 対局の E2E 確認

ビルド後に `npm run --silent e2e:play` を実行すると、プレビューで配信した対局画面を `lang=ja` で開き、手番を選んで詳細設定を変更し、本物の wasm と対局します。
人間側は盤に表示された合法な移動先から、シード付きの乱数で着手を選びます。

```sh
npm run --silent e2e:play -- --browser chrome --evaluation nnue
npm run --silent e2e:play -- --browser firefox --evaluation pst --seat white --ponder --multipv 3
npm run --silent e2e:play -- --browser firefox --mode switch --evaluation nnue
npm run --silent e2e:play -- --browser firefox --evaluation nnue --time byoyomi --main-seconds 0 --byoyomi-seconds 1 --ponder --games 20 --limit-seconds 600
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
| `--rules` | `lishogi`（既定）、`federation`、`hachu` のいずれか |
| `--seed` | 0 以上 2³² 未満の整数。既定は 1。2 局目以降は 1 ずつ増やす |
| `--limit-seconds` | 1 局あたりの上限。既定は 300 秒 |

`--mode play`（既定）は同じ評価関数で続けて対局します。
`--mode switch` は 1 局目を終えた画面で評価関数を切り替え、2 局目を指します。
結果は標準出力の JSON に記録し、時間切れやエラーが検出された場合は終了コード 1 を返します。
上限に達して投了した局は `cutoff` と記録し、完了した局には数えません。

```sh
npm run --silent e2e:play -- --browser chrome --mode restart
xvfb-run -a npm run --silent e2e:play -- --browser firefox --mode background
```

`--mode restart` は、投了（先読みの有無）および人間側の時間切れの直後に同じ画面で再戦し、接続ログと棋譜を照合します。
投了する場合は確認画面での承認から再戦開始までを同じブラウザタスク内で操作します。
`--mode background` は、先読みが始まった人間の手番で別のタブを前面にし、持ち時間を過ぎてから対局のタブに戻します。
このモードでは `--main-seconds`（既定は 10 秒）を変えられます。
実際にタブを切り替えるため、画面を表示するブラウザを使い、ディスプレイのない環境では上のように `xvfb-run` で起動します。
接続ログに終局後の `bestmove` がなければエンジン側で破棄されたと記録し、届いたときは区切りまでに着手やエラーになっていないことを確認します。

## 棋譜の動画出力

`npm run --silent replay:video` の末尾に USI の `position` コマンドを渡すと、その手順を1手ずつ再生した動画を GIF または MP4 で出力します。
`position` コマンドは、空白で区切った複数の引数としても、引用符で囲んだ1つの引数としても渡せます。
盤は対局画面と同じく、盤を描くライブラリの shogiground と駒の画像で描き、直前の着手の升に色を付けます。
実行には、`npm run build:wasm` で作った規則照会の wasm、Linux の `google-chrome-stable`、および `ffmpeg` が必要です。

```sh
npm run --silent replay:video -- --out game.gif position startpos moves 7i7h 6d6e 7j7i
npm run --silent replay:video -- --out falcon.mp4 --rules L0,P0,R1,E2 --orientation white --ms-per-move 500 \
  "position sfen 11k/12/12/12/6P5/6+H5/12/12/12/12/12/K11 b - 1 moves 6e6d+ 1a2a 6f6g6f"
```

| 引数 | 指定値 |
| --- | --- |
| `--out` | 必須。出力先のファイル。拡張子の `.gif` または `.mp4` で形式が決まる |
| `--rules` | 着手の合法性を判定する規則コードをコンマで区切って指定する。既定は `L0,P0,R1,E0`。コードの定義は [minase の規則書](https://github.com/stepney141/minase/blob/v3.8.0/docs/rules/chu-shogi.md)の第33条にある |
| `--orientation` | 盤の手前に置く側。`black`（先手、既定）または `white`（後手） |
| `--ms-per-move` | 1手を表示する時間。20〜60000 ms の整数で、既定は 800 ms |

動画は開始局面の静止画から始まり、1手ごとに静止画が1枚進みます。
各静止画は幅 684 px、高さ 744 px で、駒が滑る動きは含みません。
MP4 は H.264 で符号化し、同じ静止画のフレームを複製して 30 fps にそろえます。
手順に非合法な着手があるとき、規則コードが不正なとき、または `--out` の拡張子が `.gif` と `.mp4` のどちらでもないときは、動画を出力せずにエラーで終了します。

描画に使う `site/replay/` のページは公開するサイトのビルドには含めず、コマンドが実行のたびに開発用のサーバーを起動して配信します。

## ライセンス

本リポジトリのライセンスは GPL-3.0-or-later です。全文は [LICENSE](LICENSE) を参照してください。
