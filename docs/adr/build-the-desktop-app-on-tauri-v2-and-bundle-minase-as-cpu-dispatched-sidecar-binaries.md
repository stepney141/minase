# デスクトップアプリをTauri v2で構築し、同梱するminaseはsidecar方式でCPUの命令セット別に自動選択して起動する

## ステータス

承認済み。決定日は2027年1月1日。

## コンテキスト

一般向けのデスクトップアプリでは、ブラウザ版の`minase-chushogi-wasm`や開発用の`minase-gui`と共有している画面部品`@stepney141/minase-chushogi-ui`を引き続き40桁のコミットSHAで取り込みつつ、手元の計算資源を活かした複数スレッドでの探索と外部エンジンとの接続を実現する必要がある（[統括計画](../plans/desktop-distribution.md)）。
デスクトップアプリの基盤であるTauri v2へ標準の`minase`を組み込む方式には、エンジンの単体バイナリを`externalBin`設定で同梱して子プロセスとして起動するsidecar方式（案B）と、GUIの実行ファイル自身へ`minase`クレートをリンクして専用引数で自分自身を子プロセスとして起動する単一バイナリへの内包方式があった。
後者の内包方式については、`native`フィーチャを有効にした案A-nativeと、最小フィーチャに絞った案A-minimalの2通りを候補とした。
[事前検証の設計書](../plans/archived/desktop-architecture-verification.md)に基づき、3つのOSの各x86_64とARM64からなる6種類のGitHub Actions実行環境でビルドした計9系統と、手元の作業機でこの3構成を比較した。
その結果、[OS別のビルドと動作の測定記録](../measurements/desktop-architecture-verification/cross-platform-tauri-and-engine-modes.md)、[探索速度の測定記録](../measurements/desktop-architecture-verification/whitebase-allocator-and-index-speed.md)、および[ビルド時間の測定記録](../measurements/desktop-architecture-verification/whitebase-build-times-and-monorepo-ci.md)のとおり、メモリアロケータの`mimalloc`を有効にすれば案Bと案Aの間に有意な探索速度の差はなく、x86_64の単一アーカイブ内での命令セットの自動選択とGUI単体の再ビルド時間では案Bが優位であることを確認した。
あわせて、現行の`crates/minase`における対局用の通信規約USIの実装をデスクトップアプリ側の機能要件と照合した結果、αβ探索と詰み探索に必要な機能はすべて揃っており、エンジン本体のプロトコル改修は不要であることも確認した。

## 決定

デスクトップアプリは、Tauri v2、OS標準のブラウザ描画部品であるWebView（WindowsのWebView2、macOSのWKWebView、およびLinuxのWebKitGTK 4.1）、ならびに`@stepney141/minase-chushogi-ui`で構築する。
標準で同梱する`minase`は、エンジンの開発者の決定により、Tauriの`externalBin`を使うsidecar方式（案B）で組み込む。
x86_64向けの配布物には`x86-64-v2`用の`minase-v2`と`x86-64-v3`用の`minase-v3`の2本を、ARM64向けの配布物には`minase` 1本を同梱し、x86_64では起動時に`x86-64-v3`と`x86-64-v2`が要求するすべてのCPU命令フラグとOSによるAVXレジスタの状態保存（CPUフラグOSXSAVEおよび制御レジスタXCR0）を検査して最適なバイナリを選ぶ。
CPUが必須命令を満たさない場合や選択したバイナリの起動に失敗した場合は、別のバイナリへ黙って切り替えず、エラーを示して起動を拒否する。

子プロセスの起動権限はRustバックエンドだけに持たせる。
Windowsでは、`CREATE_NO_WINDOW`でコンソール表示を抑止するとともに、ウィンドウを作る前にレジストリでWebView2の有無を検査し、未導入であれば`MessageBoxW`で導入を案内する。
アプリの終了時と管理ハンドルの`Drop`時には、`quit`の送信から強制停止、`wait`、および出力を読むスレッドの`join`までを実行して子プロセスを回収する。

## 検討した代案

Electronを採る案は、ChromiumとNode.jsの同梱によって配布サイズとメモリ消費が大きく増えるため採らなかった。
RustネイティブのGUIフレームワークを採る案は共通の画面部品を再利用できなくなるため採らず、ローカルWebサーバーと既定のブラウザの起動を組み合わせる案はブラウザのウィンドウを閉じる操作とプロセスの寿命が一致しないため採らなかった。

同一プロセス内で`minase`をライブラリとして別スレッドで動かす案は、探索中の異常終了で編集中の棋譜ごとGUIが落ち、外部のUSIエンジンとの通信経路も二重になるため採らなかった。

単一バイナリへの内包方式（案A-nativeおよび案A-minimal）は、1つの実行ファイル内でGUIを`x86-64`に保ったままエンジンだけを`x86-64-v2`と`x86-64-v3`に最適化して出し分けることができず、フロントエンドを変更したときのreleaseビルドの再実行時間も案Bより長いうえ、標準入出力の待受処理や`--io-log`の再実装が要るため採らなかった。

案AでOS標準アロケータをそのまま使う案は、`mimalloc`有効時と比べて探索速度が約4%低下したため採らなかった。

## 結果

[エンジン単体を9系統で配布するADR](distribute-prebuilt-engine-binaries-for-nine-targets-built-with-explicit-cpu-baselines.md)と同じビルド設定および検証済みのバイナリ構成をそのままデスクトップアプリに再利用でき、x86_64の利用者はCPUの世代を意識せずに1種類のアーカイブを選べばよく、対応するCPUではAVX2による最適化も自動で有効になる。
エンジン本体のUSI改修は不要である一方、GUIのバックエンドは、1プロセスにつき同時探索を1件に絞ること、`stop`の送信後は古い`bestmove`を受け取って読み捨ててから次の局面やオプションを送ること、および終局後の検討では先に`gameover`を送ってエンジンの終局状態を解除することを守って状態機械を実装する必要がある。
また、この状態機械は、詰み探索（`go mate`）を実行するとαβ探索の通常の置換表が解放されることと、起動引数`--search mcts`で選ぶモンテカルロ木探索のPV-MCTSが`go depth`を拒否し、複数の候補手を並べる`MultiPV`を探索完了時にしか出力しないことも織り込む必要がある。
