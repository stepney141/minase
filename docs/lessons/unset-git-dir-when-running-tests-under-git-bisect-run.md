# `git bisect run`でgitを呼ぶテストを実行するときは、`GIT_DIR`を外す

## 症状

`master`の作業ツリーで失敗するテストの原因のコミットを探すために、`/tmp`に作った作業用のworktreeで`git bisect run`から無人ループのテスト（`scripts/loop/test_loop_phase1.py`）を実行した。
その後、リポジトリの`.git/config`の`core.bare`が`true`に変わり、`master`の作業ツリーでは`git status`が`fatal: this operation must be run in a work tree`で失敗するようになった。
テストが一時ディレクトリの偽のリポジトリに作るはずのブランチ`loop/r-crash`も、実際のリポジトリに作られていた。
`master`の作業ツリーから無人ループの実行が動いている時間帯であり、5分ほどの間、ループが呼ぶgitのコマンドも失敗し得る状態だった。

## 原因

リンクされたworktreeの中でgitがコマンドを起動するとき、gitは環境変数`GIT_DIR`にそのworktreeの管理ディレクトリ（`.git/worktrees/<名前>`）を入れて子プロセスへ渡す。
`git bisect run`が起動するスクリプトも、この`GIT_DIR`を受け継ぐ。
テストは一時ディレクトリへ移ってから`git`を呼んで偽のリポジトリを作るが、`GIT_DIR`があるとgitは作業ディレクトリを見ずに`GIT_DIR`のリポジトリを操作するので、テストの操作が実際のリポジトリへ向かった。

## 以後の規則

`git bisect run`、gitのフック、およびgitのエイリアス（コマンドの別名）から、内部で`git`を呼ぶテストやスクリプトを実行するときは、`env -u GIT_DIR -u GIT_WORK_TREE -u GIT_PREFIX`を付けて起動する。
gitが子プロセスへ渡すこれら3つの環境変数は、どれもテストの中のgitの操作先を実際のリポジトリへ変え得るからである。
実行の後には、`git config --get core.bare`が`false`であることと、`git for-each-ref --sort=-creatordate`の先頭に身に覚えのない参照がないことを確かめる。

## 出典

[テストの棚卸し監査が見つけた契約違反を修正する設計書のマージ前の検証の記録](../measurements/test-audit-contract-fixes/test-audit-contract-fixes-merge.md)。
