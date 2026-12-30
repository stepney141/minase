# ビルド済みバイナリ

[English](../en/prebuilt-binaries.md) | 日本語

[GitHub Releases](https://github.com/stepney141/minase/releases)の各リリースページで、9種類のターゲット向けビルド済みバイナリを配布しています。お使いのOSとCPUに合うアーカイブを選んでください。

| OS | x86-64（標準ビルド） | x86-64（AVX2ビルド） | ARM64（aarch64） |
|---|---|---|---|
| Windows 10以降（ARM64版はWindows 11で動作確認済み） | `windows-x86_64-sse42` | `windows-x86_64-avx2` | `windows-aarch64` |
| macOS 11以降 | `macos-x86_64-sse42`（Intel） | `macos-x86_64-avx2`（Intel） | `macos-aarch64`（Apple Silicon） |
| Linux（glibc 2.28以降） | `linux-x86_64-sse42` | `linux-x86_64-avx2` | `linux-aarch64` |

## `avx2`と`sse42`の選び方

x86-64環境では、CPUがx86-64-v3命令セット（AVX2、BMI1、BMI2、FMA）に対応していれば`avx2`を、非対応の場合や分からない場合は`sse42`を選んでください。`sse42`ビルドはx86-64-v2水準（SSE4.2、POPCNT）を対象にしています。[実測記録](../../measurements/cross-platform-binary-release/x86-64-v2-v3-bench-speed.md)では`avx2`ビルドのほうが探索速度で約2%速い程度なので、`sse42`を選んでも速度面の損はほとんどありません。

## チェックサムの確認と展開

アーカイブをダウンロードしたら、同じリリースにある`SHA256SUMS.txt`でチェックサムを確認してから展開してください。各アーカイブには、細かいCPU要件とエンジン起動に必要な最小設定をまとめた`README-BINARY.txt`を同梱しています。なお、アーカイブに評価ネットワークは入っていないので、[エンジンの使い方](engine-usage.md)の手順に従って別途ダウンロードしてください。

## 初回起動時の警告

WindowsやmacOSでは初回起動時に警告が出ることがあります。

- WindowsのSmartScreenで「認識されないアプリ」と警告が出た場合は、「詳細情報」を選んでから「実行」を押してください。
- macOSでは、展開したディレクトリで`xattr -d com.apple.quarantine ./minase`を実行するか、システム設定の「プライバシーとセキュリティ」から実行を許可してください。

## リリース時テストの対象範囲

ビルド済みバイナリのリリース時テストは、USIとCECP経由でNNUEネットワークを使う既定のαβ探索だけを対象にしています。バイナリにはAlphaZero型の探索（実行時にONNX Runtimeを読み込みます）や開発用のサブコマンド（対局・調整・データ生成など）も含まれていますが、これらはリリース時テストの対象外なので注意してください。
