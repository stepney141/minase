# デスクトップアプリを独立タグdesktop-vX.Y.Zでリリースし、全OSともCPU別の.zipアーカイブ6系統に標準評価ネットと許諾文書を別ファイルで同梱して配布する

## ステータス

承認済み。決定日は2027年1月1日。

## コンテキスト

デスクトップアプリをWindows、macOS、およびLinuxの各x86_64環境とARM64環境へ有償のコード署名やApple公証を使わずに配布することは、エンジンの開発者が2026年12月18日に決めた（[統括計画](../plans/desktop-distribution.md)）。
[6実行環境でのビルドと配布形式の測定記録](../measurements/desktop-architecture-verification/cross-platform-tauri-and-engine-modes.md)で比較した結果、Linuxの`.AppImage`は圧縮後で約83〜89 MB（展開後で約283〜292 MB）に膨らみ、実行時にユーザー空間ファイルシステムのFUSEを要するほか、システムの共有ライブラリを約167〜168本同梱するためLGPLライセンスに基づく対応ソースコード提供の運用負荷が生じる。
これに対し、システム側のWebKitGTK 4.1を利用するアーカイブ配布は約7.0〜10.7 MB（標準評価ネットを同梱した本番見込みでも約8.3〜12.0 MB）に収まった。
先行する本将棋のGUIであるShogiHome（`v1.31.0`）のリリース構成を確認したところ、macOSでは開発者証明書を使わないアドホック署名を付けた`.app`入りの`.dmg`と許諾文書をさらに外側の`.zip`へまとめ、全OSの配布拡張子を`.zip`に統一していた。
加えて、エンジン単体のリリースタグ`vX.Y.Z`は`scripts/release/release_checks.py`で`crates/minase`の版数と照合されるため、アプリには独自の識別情報とタグ体系を設ける必要があった。
配布物の構成についても、GPLの第3版以降（GPL-3.0-or-later）を適用するアプリ本体と、クリエイティブ・コモンズのCC BY 4.0による評価ネットやCC BY-SA 4.0による駒画像をどう組み合わせて同梱するかを定める必要があった。

## 決定

デスクトップアプリの表示名は`Minase`、GUI実行ファイル名は`minase-desktop`、バンドル識別子は`net.stepney141.minase`とし、エンジン単体の`vX.Y.Z`とは分離した独立タグ`desktop-vX.Y.Z`のpushを契機にGitHub Actionsで下書きリリースを作成する。
配布パッケージはエンジンの開発者の決定により、Windows、macOS、およびLinuxのそれぞれでx86_64版とARM64版を分けた計6系統とし、全OSとも外側のアーカイブ形式を`.zip`に統一する。
具体的には、Windowsは展開してすぐ起動できるディレクトリ一式の`.zip`とし、macOSは`MACOSX_DEPLOYMENT_TARGET=11.0`でビルドして`codesign --force --sign - --deep`のアドホック署名を付けた`Minase.app`入りの`.dmg`と許諾文書を収めた`.zip`とする。
Linuxは、ZIPヘッダの`create_system = 3`によってUnixの実行権限`0o755`を保持したディレクトリ一式の`.zip`とし、glibc 2.39以降かつWebKitGTK 4.1が導入済みのUbuntu 24.04相当を最低動作環境とする。
アプリ本体のライセンスはGPL-3.0-or-laterとし、CC BY 4.0の標準評価ネットは実行ファイルへ埋め込まず別ファイルとして同梱して、アプリの起動前にファイルの存在とSHA-256を検査する。
全アーカイブには、`COPYING`（GPL-3.0-or-laterの本文）、`LICENSE-MIT-minase-core`、`cargo-about`とnpmの依存情報から生成した第三者の許諾文書、SVG形式の駒画像のCC BY-SA 4.0に基づく帰属と改変の表示、および標準評価ネットの帰属表示を同梱する。
あわせて、GPL第3版第6条d項に基づく対応するソースコードのタグの案内も、[エンジン単体配布の許諾文書を同梱するADR](bundle-generated-third-party-license-texts-and-name-the-source-tag-in-binary-archives.md)と同じ形式で全アーカイブへ含める。

## 検討した代案

Linuxで`.AppImage`を配布形式に加える案は、アーカイブのサイズが約8〜10倍に増え、FUSEが導入されていない環境での起動制約と、同梱する約168本の共有ライブラリに対するLGPLの対応ソースコード提供の負担が生じるため採らなかった。

Linuxを`.tar.gz`にしたりmacOSの`.dmg`を外側の`.zip`なしで直接配布したりする案は、OSごとに外側のファイル形式や展開の案内手順が分かれるため採らなかった。

macOSでx86_64とARM64を1つに束ねたUniversal Binaryにする案は、子プロセス用の別バイナリ（sidecar）として同梱するエンジンの本数がARM64用の1本とx86_64用の2本で異なり、Apple Silicon環境の利用者にも不要なx86_64バイナリを配ることになるため採らなかった。

エンジンの`vX.Y.Z`タグをアプリと共有する案は、GUIだけの修正でもエンジンの版数を上げる必要が生じるため採らなかった。

評価ネットを実行ファイルへ埋め込む案は、GPL-3.0-or-laterとCC BY 4.0の著作物を単一のバイナリへ結合することの懸念と、評価ネットを単独で差し替えにくくなることから採らなかった。

## 結果

どのOSの利用者も、自身のOSとCPUに合う`.zip`を1つ選ぶだけで、標準エンジン、標準評価ネット、およびすべての許諾表示が揃った状態でアプリを使い始められる。
有償の署名とApple公証を使わないため、OSの実行保護機能であるWindowsのSmartScreenとmacOSのGatekeeperを通過する初回起動の手順を案内文書で示す必要がある。
また、Tauri v2のmacOS実装（`StartingBinary::has_symlink`）は起動パスの途中にシンボリックリンクを含む`.app`のリソース解決を拒否するため、`/Applications`などの実体パスへ配置して起動する案内と最初の公開前の実機確認が必要になる。
