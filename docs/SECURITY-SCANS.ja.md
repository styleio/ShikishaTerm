# AI のタブでセキュリティ検査をする

AI のタブは、セキュリティ検査のツールを動かし、その結果を判断できます。コードには Semgrep
（静的解析、SAST）、動いているサイトには ZAP（動的解析、DAST）を使います。進め方は 2 通りあり、
どちらも Claude Code または OpenCode で、選んだモデルを使って動きます。

- **A — AI がツールを動かす。** 1 回頼むだけで、AI が自分で Semgrep と ZAP を動かし、見つかった
  ものごとにその裏のコードを読んで、報告書を書きます。
- **B — すでにある結果を AI が判断する。** CI のジョブ（または人）がツールを動かし、結果の JSON を
  フォルダに置きます。AI はそれを読み、どれが本物の脆弱性かを判断して、報告書を書きます。

どちらも専用の機能ではありません。AI のタブと、頼む文と、ツール自身のコマンドだけで動きます。
下の頼む文は、そのまま貼り付けて使えるように書いてあります。

## 検査してよいのは自分のものだけ

ZAP の full scan は、渡したサイトを**攻撃**します。見つけたページすべてに、SQL インジェクション、
スクリプトの埋め込み、コマンドインジェクションを送ります。ZAP を向けてよいのは、自分が持っていて
攻撃してよいサイト（自分のステージング環境や、自分の PC のサーバー）だけです。本番のサイトや、
他人のサイトには絶対に向けないでください。Semgrep はファイルを読むだけなので、手元にあるコードなら
どれに使っても安全です。

## 必要なもの

- **Docker** と 2 つのイメージ: `docker pull semgrep/semgrep` と `docker pull zaproxy/zap-stable`。
- **Claude Code または OpenCode が動く AI のタブ。** 選んだモデルで動かすには、
  **設定 → AIエージェント → AIプロバイダ** にサービスを登録し、**接続を確かめる** を押して保存し、
  タブの **接続先** でそれを選びます（[マニュアル](MANUAL.ja.md#claude-code-と-opencode-を選んだモデルで動かす)を参照）。
- **AI が Docker を動かす許可。** Claude Code は、コマンドを動かす前に毎回たずねます。
  たずねずに検査ツールを動かしてよいことにするには、プロジェクトの `.claude/settings.json` に
  次を書きます。

  ```json
  { "permissions": { "allow": ["Bash(docker run:*)", "Read", "Write", "Grep", "Glob"] } }
  ```

  OpenCode も同じようにたずねます。たずねられたときに `docker run` を許可するか、OpenCode 自身の
  `opencode.json` に書いてください。

  Claude Code は、接続先を通して初めて動くとき、自分の自動モードについてのお知らせを出し、
  Enter を待つことがあります。お知らせを読んで Enter を押すと、検査が続きます。

ZAP は Docker の中で動くので、ZAP から見ると、自分の PC のサイトは `localhost` ではありません。

- **Docker Desktop**（Windows、macOS）: ZAP に `http://host.docker.internal:ポート番号/` を渡します。
- **Linux の Docker Engine**: ZAP の `docker run` に `--network host` を足し、`http://localhost:ポート番号/`
  を渡します。

ネットワーク上のステージング環境は、どちらでもいつものアドレスです。

## A — AI がツールを動かす

AI のタブに次を貼り付けます。`STAGING_URL` は、ステージング環境のアドレスに書き換えてください。
フォルダのパスは、AI が自分のシェルと Docker に合う書き方で入れるので、Windows でも macOS でも
Linux でも同じ文で動きます。

```text
Do a security review of this project. Run the commands below from this folder, with this
folder's full path for PROJECT, written the way your shell and Docker need it.
1) Scan the code with Semgrep:
   docker run --rm -v "PROJECT:/src" semgrep/semgrep semgrep scan --config auto --metrics=off --json -o /src/semgrep.json /src
2) Scan the running app at STAGING_URL with ZAP:
   docker run --rm -v "PROJECT:/zap/wrk:rw" zaproxy/zap-stable zap-full-scan.py -t STAGING_URL -m 5 -J zap.json -I
3) For every finding of both, read the code behind it and decide whether it is real.
4) Write SECURITY-REPORT.md: each real vulnerability with its file:line, why it is real
   and how to fix it; then the findings you judged not real, each with why.
   Write the report in Japanese.
```

`--config auto` は、見つけた言語に合う Semgrep のルールを選びます。ルールの組（`p/python`、
`p/javascript`、`p/owasp-top-ten`）を名指しすると、検査を絞れます。`-m 5` は、ZAP がサイトを
たどる時間を 5 分にします。大きなサイトでは長くしてください。

## B — すでにある結果を AI が判断する

先に検査ツールを動かし（CI でも手でも）、`semgrep.json` と `zap.json` をプロジェクトのフォルダに
置きます。Linux や macOS のシェル、または PowerShell では、次のとおりです。

```sh
docker run --rm -v "${PWD}:/src" semgrep/semgrep semgrep scan --config auto --metrics=off --json -o /src/semgrep.json /src
docker run --rm -v "${PWD}:/zap/wrk:rw" zaproxy/zap-stable zap-full-scan.py -t STAGING_URL -m 5 -J zap.json -I
```

コマンドプロンプトでは、`${PWD}` を `%CD%` に変えます。Git Bash では、パスがそのまま Docker に
届くように、各行の先頭に `MSYS_NO_PATHCONV=1 ` を付けます。

それから AI のタブに次を貼り付けます。

```text
Semgrep and ZAP have already scanned this project: their results are semgrep.json and
zap.json in this folder. Do not run the scanners. For every finding of both, read the code
behind it and decide whether it is real. Write SECURITY-REPORT.md: each real vulnerability
with its file:line, why it is real and how to fix it; then the findings you judged not real,
each with why. Write the report in Japanese.
```

毎晩これを行うには、同じ文を、そのタブ向けに **設定 → 定期の指示** に入れます。時刻は、
CI のジョブが終わった後にしてください。

## 小さなコードと大きなコード

頼む文は、どちらも同じです。変わるのは、AI が一度に読む量です。

- **小さなコード**（1 つのサービス、数千行ほど）: 結果もコードも 1 つの会話に収まります。
  ほかに何もいりません。
- **大きなコード**（モノレポ、数百件の指摘）:
  - **モデルが扱える会話の長さをタブに伝える。** 接続先の **会話の長さ（トークン）** を設定します
    （サービスが答えれば、「接続を確かめる」が入れます）。そうすると Claude Code と OpenCode は、
    長いレビューで会話があふれる前にまとめます。
  - **結果を分けて読ませる。** 頼む文に *"Group the findings by file and work through one group
    at a time, adding to the report as you go."* を足します。AI は、JSON を一度に全部ではなく、
    自分のツールで少しずつ読みます。
  - **変わったところだけ検査する。** プルリクエストなら、Semgrep は基準からの新しい指摘だけを
    検査できます: `--baseline-commit origin/main`。
  - **タブを分ける。** リポジトリの部分ごと（`/src/api`、`/src/web`）に AI のタブを 1 つずつ置き、
    それぞれのフォルダで同じ文を頼んで、並べて動かします。

## 報告書に期待できること

検査ツールが報告するのは、脆弱性で*あるかもしれない*ものです。報告書は、そのうちどれが本物かを
判断します。たとえば、HTML を返さないページでのセキュリティヘッダーの欠落や、ページが自分の例を
引用しているだけの「ソースコードの漏えい」は、本物ではないと判断されることがあります。
AI が書いた理由を読んでください。指摘を閉じる前に確かめるべきことは、その理由に書いてあります。
