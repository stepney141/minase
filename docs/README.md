# 開発ドキュメントの構成

開発ドキュメントの汎用的な書式、分類の判定順、および凍結などのライフサイクルは、`docs-driven-dev` スキルの `references/overview.md` に従う。
このスキルを導入していない環境では、公開リポジトリ [`docs-driven-dev`](https://github.com/stepney141/docs-driven-dev) の `references/overview.md` を参照する。
`docs/` 直下に置くファイルは本書と [ROADMAP.md](ROADMAP.md) の2つだけとし、各ディレクトリの `README.md` には索引、用語、および本プロジェクト（minase）に固有の規則だけを置く。

正式な情報の置き場（正）は3つに分け、進捗は [ROADMAP.md](ROADMAP.md) の状態表、仕様はコードとそのコメント、設計判断は [adr/](adr/README.md) に置くADR（設計判断の記録）を正とする。

| ディレクトリ | 置く文書と固有規則 |
|---|---|
| [user/](user/README.md) | 一般利用者向けの導入、設定、および規則セットのガイド。英語（`user/en/`）と日本語（`user/ja/`）にディレクトリを分けて併設する。 |
| [rules/](rules/) | 中将棋の競技規則とローカルルールの規則書 [chu-shogi.md](rules/chu-shogi.md)（旧名 `RULES.md`）。条文番号と規則オプションを他の文書と実装が参照するため、改版時は版数と変更点を本文に記す。 |
| [plans/](plans/README.md) | マイルストーンを進めるための一時的な設計書。完了時に有効な内容をコードのコメント、ADR、規則書、および手引きへ移したうえで、以後の更新を止めて凍結し、`plans/archived/` へ移す。 |
| [adr/](adr/README.md) | 設計判断の記録（ADR）。1つの決定につき1ファイルで置き、置き換えられた旧ADRは `adr/archive/` へ移す。 |
| [measurements/](measurements/) | 棋力測定、速度測定、学習、および診断について、1回ごとに作成して凍結する記録。計画した設計書ごとの `<設計書名>/` または単発用の `adhoc/` に置き、固有規則は [plans/README.md](plans/README.md#測定記録) で定める。 |
| [loop/](loop/README.md) | minaseを無人で改善するループについて、1回の実行ごとに作成する振り返り（結果のまとめ）と測定記録。`loop/<実行の名前>/` に置き、置いた後は凍結して書き換えない。 |
| [training/](training/README.md) | 1つの初期ネットワークから続く学習の系列（強化学習のサイクルや、差分更新可能なニューラルネットワーク評価関数であるNNUEの世代反復）ごとに作成する記録と進捗図。系列が進むたびに上書きし、系列が終わったら凍結する。 |
| [lessons/](lessons/README.md) | 作業で詰まった箇所から得た汎用的な教訓。1つの教訓につき1ファイルで置く。 |
| [guides/](guides/README.md) | 人間とエージェントが手順どおりに実行する操作の手引きに加え、本プロジェクトでは外部プロトコルやファイル形式の参照資料と、評価関数の技術解説も置く。個々のファイル形式や実装上の契約はコードのコメントを正とする。 |
| [audits/](audits/README.md) | ある時点のコード、テスト、棋譜、教師データ、重み、または文書を対象にした監査報告と原因の調査報告。作成後は凍結する。 |
| [research/](research/README.md) | 他エンジンのソースコード、論文、および公開の記録を調べた先行研究の調査メモ。外部の一次資料の事実だけを記録した調査メモは検討の決着後も現役として残し、本プロジェクトの診断や候補案は `audits/` または `proposals/` へ分ける。外部の事実自体が陳腐化して参照されなくなったメモと、過去の前提が全項目と切り離せない旧メモで検討が決着したものだけを凍結して `research/archived/` へ移す。 |
| [proposals/](proposals/README.md) | 調査メモや監査報告を根拠に、試す候補と順序を示す提案。未決の候補がなくなったら凍結して `proposals/archived/` へ移す。 |

`plans/archived/`、`proposals/archived/`、`research/archived/`、および `adr/archive/` に置かれた文書は過去の凍結記録であり、現行の仕様や未決の検討対象としては扱わない。
新しい調査、提案、または設計を行うときは、凍結されていない現役の文書、現行のコード、および承認済みのADRを参照し、凍結記録はADRや設計書から過去の根拠を辿るときにだけ読む。

## 文書の整合性検査

Markdown文書を移動または改名したときは、その文書を指すリンクと文書内の相対リンクを同じコミットで修正する。
リンク先の文書が存在するかは `python3 scripts/ci/check_doc_links.py` で検査でき、継続的インテグレーション（CI）およびpush前のgitフック（`.githooks/pre-push`）も同じ検査を実行する。
このフックは、クローンごとに一度 `git config core.hooksPath .githooks` を実行して有効にする。

調査メモの分類と索引の整合性は `python3 scripts/ci/check_research_archive.py` で検査でき、CIでも自動実行される。
この検査は、現役の調査メモに本プロジェクト固有の診断や候補案の節が混在していないか、過去の前提と切り離せない旧メモが決着時に `docs/research/archived/` へ移されているか、および配置された調査メモが [docs/research/README.md](research/README.md) の索引と一致しているかを確かめる。
