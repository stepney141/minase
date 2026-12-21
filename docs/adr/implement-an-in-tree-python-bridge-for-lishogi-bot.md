# lishogiのBot用ブリッジをPython標準ライブラリで新規実装し、`tools/lishogi-bot/`へ統合する

## ステータス

承認済み。決定日は2026年12月21日。

## コンテキスト

`minase`をオンライン対局サイトlishogiのBotアカウントとして公開運用するには、lishogiのHTTPによるBot APIと`minase`の標準入出力によるUSIを仲介するブリッジおよびDockerの配備定義が要る。
従来は、`TheYoBots/Lishogi-Bot`（AGPL-3.0）のフォークと配備用の別リポジトリ`minase-lishogi-bot`をエンジン本体とは別に管理していた。
しかし、汎用ブリッジである`Lishogi-Bot`には、他の将棋変種、XBoard系のエンジン通信規約であるCECP（Chess Engine Communication Protocol）、定跡、および複数の対局サイトへの対応の層が重なっていた。
そのため、中将棋の秒読み換算、再接続時の時計復元、先読みの直列制御、および起動時に一斉に届く通信対局の再開通知に対して不具合（対局`50YypZq3`での残り時間の圧縮や`cvhZnb5v`での再接続後の時間切れ）が繰り返し発生していた。
加えて、フォーク側がAGPL-3.0であるため、[ライセンス区分のADR](license-library-under-mit-and-engine-under-gpl.md)に従いMITの`minase-core`とGPL-3.0-or-laterの`minase`を収める単一リポジトリへそのまま取り込めなかった。
[専用ブリッジ統合の設計書](../plans/archived/lishogi-bot-bridge.md)が整理したとおり、テストと継続的インテグレーション（CI）も3つのリポジトリへ分散していた。

## 決定

エンジンの開発者は、上流`Lishogi-Bot`のフォークと別リポジトリ`minase-lishogi-bot`を廃止し、中将棋と`minase`に必要な機能だけを持つ専用ブリッジをPython 3.11の標準ライブラリのみで新規実装して、Dockerの配備定義および自動テストとともに本リポジトリの`tools/lishogi-bot/`へ置く。
本番Dockerイメージは、crates.ioに公開済みの版数を固定した`minase`を運用機上でビルドする段階と、Hugging Face Hub上の固定リビジョンからSHA-256を照合して評価ネットを取得する段階の2段階構成とし、`crates/minase`本体にはBot APIの知識を持ち込まない。

## 検討した代案

`Lishogi-Bot`のフォークを別リポジトリのまま改修し続ける案は、AGPL-3.0の分離運用とテストの分散が残り、使わない機能層の上で状態遷移の競合を根絶しにくいため棄却した。
`crates/minase`の実行ファイルへBot APIのHTTPクライアントを直接組み込む案は、USIエンジンとしての責務境界を壊し、crates.ioで配布するクレートに不要なTLSやHTTPの依存クレートを持ち込むため棄却した。
ブリッジを別クレートとしてRustで実装する案は、同時4局程度の低頻度なテキストストリーム中継に対してTLS、HTTPストリーム、および再接続処理を導入する負担が大きく、外部依存ゼロのPython 3.11標準ライブラリで十分な決定性と保守性が得られるため棄却した。
Dockerビルド時に`master`の最新コミットを直接取得してビルドする旧設計書の案は、未リリースの変更が意図せず公開Botへ混入し、稼働中の版数の追跡も曖昧になるため棄却し、crates.ioの固定版数とSHA-256で固定した評価ネットを組にする方式を採った。

## 結果

ブリッジ、Dockerの配備定義、ユニットテスト、および実際の`minase`バイナリとの統合テストが単一リポジトリのCIで一括検証され、外部Pythonパッケージの更新やAGPL-3.0コードへの依存がなくなった。
認証トークンは環境変数`LISHOGI_BOT_TOKEN`だけで注入し、エンジンや評価ネットの更新は`tools/lishogi-bot/Dockerfile`に記した版数とSHA-256の書き換え、およびオフライン自己検査（`--self-check`）で完結する。
