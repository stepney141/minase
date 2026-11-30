# 深い再帰の探索がブラウザのスタックに収まることの確認

## 目的

探索が延長で `MAX_PLY`（256）の近くまで再帰し、その深さでJSPI（WebAssembly JavaScript Promise Integration、wasmの実行を一時中断してブラウザのイベントループへ戻す機能）による中断と再開を繰り返しても、ブラウザ上のエンジンのwasmが異常終了しないことを確かめる。あわせて、探索がnativeの探索（8 MiBのスタックを持つ探索スレッドで走る）と同じノード数で進むことを、対象ブラウザのそれぞれで確かめる。これは設計書の検証4に当たる。

## コマンドライン

出発点は、[SPSAの調整の記録](../adhoc/nnue-gen3-search-retune.md)の「クラッシュ」の節の条件である。SPSAは、探索の係数の組を正負の両向きへ同時にずらした2つのエンジンを対局させ、勝敗から係数を調整する方法である。`data/spsa/nnue-gen3-search-retune` の反復2（適用6、ペア番号14）で負の向きへずらした係数の組 θ−（`values.minus`、103個）と、その局の474手（開局の12手と462回の応答）を、規則セット `L1,L2,P0,P3,R1,E1,E3` の台本にした。係数は `Tune_<名前>` のUSIオプションで与えるので、エンジンはフィーチャ `tuning` を有効にしてビルドした。

この474手の後の局面を `tuning` のビルドで、`USI_Hash` 32、照会の間隔0、`go depth 19` で探索すると、照会は193回あったが最大のplyは26で、200 ply以上の照会はなかった。そこで同じ局の300手目から474手目までの局面を同じ係数で探索した。探索にはnativeの [plyprobe](phase2-deep-recursion/plyprobe-main.rs) を使った。これはローカルセッション `LocalUsiSession` を照会の間隔0で駆動し、照会のたびにplyを記録する道具である。200 ply以上の照会が起きたのは463〜465手目と467〜473手目の局面だった。このうち元の局面に最も近い473手目の局面（白番）を固定した。台本は [deep-recursion-k473.usi](phase2-deep-recursion/deep-recursion-k473.usi) である。

ブラウザでは、新リポジトリ `minase-chushogi-wasm` の試験用のページ `/deep/` で、`tuning` を付けたエンジンのwasmを `USI_Hash` 32（Web版の上限）、照会の間隔0で動かし、この台本を流した。Linuxの2つのブラウザは新リポジトリの `npm run check:browsers -- --page deep` でヘッドレスに、Androidの実機は公開URL `https://stepney141.net/minase-chushogi-wasm/deep/` を利用者が開いて測った。

nativeの比較は、minaseのコミット `0383a9cf` を `--features tuning` でreleaseビルドした実行ファイル（探索は8 MiBのスレッドで走る）に、同じ台本へ `EvalFile` と `USI_Hash 32` を足して流した（[出力](phase2-deep-recursion/native-threaded.out)）。

## エンジン

ブラウザのエンジンは、minaseのコミット `0383a9cf4c6a72ec18b08b9353ca9655291a465e`（Linuxの2つ）と `2215f4c5f915f16be5c4140ab94524613d2776cb`（Android、LinuxのChromeの再実行）を、Rust 1.100.0、wasm-bindgen 0.2.130でビルドした。シャドースタックは8 MiBである。評価関数はA型ネット（SHA-256 `415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9`）である。このネットは、SPSAの調整で使った第3世代のネット（SHA-256 `cbbccf6f…`）の入力特徴集合の名前を `P` から `A` へ改めただけのファイルである。

## 環境

2026年11月29日に測った。Linuxのデスクトップ（Arch Linux、Intel Core Ultra 7 265KF）のChrome 158.0.8127.88とFirefox 161.0、およびAndroidの実機（Galaxy Z Fold7）のChrome 158である。nativeの比較は同じLinuxのデスクトップで行った。

## 結果

3つのブラウザのすべてで異常終了せず、照会は2,461回、そのうち200 ply以上の照会は1,034回、最大のplyは255だった。探索は深さ19の反復まで進み、`bestmove 5b5c ponder 7f7g` を返した。nativeのplyprobeの照会の回数と最大のplyも同じだった。

深さ1〜19の各反復のノード数は、3つのブラウザ、nativeのローカルセッション（plyprobe）、およびnativeの8 MiBのスレッドの経路のすべてで次の値に一致した。

```text
100, 830, 1014, 1517, 4427, 5101, 10894, 24704, 28500, 43491,
43953, 64493, 70991, 78341, 90473, 131610, 210732, 8062626, 10076969
```

| 実行 | 経過時間（ms） |
|---|---:|
| Linux Chrome 158 | 30,174 |
| Linux Firefox 161 | 30,416 |
| Android Chrome 158 | 68,298 |
| native（8 MiBのスレッド、`Threads=1`） | 10,927 |

LinuxのChromeは、PST＋FMの評価源を含むコミット `2215f4c5` のwasmでも同じ結果だった。各ブラウザの結果の全体は [linux-chrome.json](phase2-deep-recursion/linux-chrome.json)、[linux-firefox.json](phase2-deep-recursion/linux-firefox.json)、[android-chrome.json](phase2-deep-recursion/android-chrome.json) にある。

## 結論

探索が255 plyまで再帰し、その深さでJSPIによる中断と再開を繰り返しても、対象の3つのブラウザでスタックは溢れず、探索はnativeと同じノード数で進んだ。設計書の「探索のスタック」の節が溢れた場合に備えて挙げた対策（シャドースタックの拡大と、大きいフレームの局所変数のヒープへの移動）は要らない。
