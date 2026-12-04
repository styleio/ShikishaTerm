# セキュリティ検査（SAST・DAST）

自分のプロダクトに脆弱性がないかを、AI に調べてもらう方法です。SHIKISHA-TERM の AI のタブで、次の 3 つのやり方ができます。

| やり方 | 何をするか | 用意するもの |
|---|---|---|
| **AI だけで点検する**（SAST） | AI がコードを自分で読み、脆弱性を探します | AI のタブだけ |
| **A: AI が検査ツールを動かす**（SAST・DAST） | AI が Semgrep（コードの検査ツール）と ZAP（動いているサイトの検査ツール）を動かし、見つかったものを 1 件ずつコードと照らし合わせます | AI のタブと Docker |
| **B: 先に出した検査結果を AI に判断させる**（SAST・DAST） | CI などで出した Semgrep と ZAP の結果を、AI が 1 件ずつ判断します | AI のタブと、検査ツールの結果 |

どのやり方でも、AI は最後に報告書（`SECURITY-REPORT.md`）を書きます。本物の脆弱性ごとに、場所（ファイル名と行番号）、
本物だと考える理由、直し方が書かれ、そのあとに、怪しく見えても本物ではないものとその理由が並びます。
**初めてなら、AI だけで点検するやり方から始めてください。** Docker も検査ツールも要りません。

このページでは、**さくらの AI Engine** のモデル（`preview/GLM-5.3-Flash`）で動かす場合を例に、トークンの発行から
最初の報告書が出るまでを、順番に説明します。かかる時間は、初めてなら 20〜30 分ほどです。

**なぜ、さくらの AI Engine のモデルを使うのか。** AI によっては、脆弱性の調べ方や攻撃の文字列についての依頼を、
攻撃の手伝いと取り違えて断ることがあります。SHIKISHA-TERM では、Claude Code や OpenCode の頭脳だけを、
自分で選んだ AI サービスのモデルに差し替えられます。断られて検査が止まるときは、このページの手順で別のモデルに
差し替えてください。ほかのサービスのモデルでも、手順は同じです（1 と 2 が変わるだけです）。

## はじめに: 検査してよいのは自分のものだけ

DAST の ZAP は、渡したサイトを**本当に攻撃します**。見つけたページすべてに、SQL インジェクション、
スクリプトの埋め込み、コマンドインジェクションなどを送ります。サイトに脆弱性があれば、その攻撃はサイトの上で
実際に動きます。データが書き換わったり消えたりすることもあります。

- ZAP を向けてよいのは、**自分が管理していて、壊れてもよい環境**だけです。ふつうは自社のステージング環境です。
- **本番のサイトと、他人のサイトには、絶対に向けないでください。** 他人のサイトへの攻撃は、法律で罰せられます。
- ステージング環境に、本番のデータ（お客様の個人情報など）を入れたまま検査しないでください。

AI だけで点検するやり方と Semgrep は、ファイルを読むだけです。手元にあるコードなら、どれに使っても安全です。

## 全体の流れ

| 順番 | やること | どこで |
|---|---|---|
| 1 | さくらの AI Engine で、アカウントトークンを発行する | さくらのコントロールパネル |
| 2 | トークンを SHIKISHA-TERM に登録する | SHIKISHA-TERM の設定 |
| 3 | Claude Code か OpenCode を入れ、AI のタブを作る | この PC と SHIKISHA-TERM |
| 4 | AI だけで点検する | AI のタブ |
| 5 | （必要なら）Docker を入れ、Semgrep と ZAP で検査する | この PC と AI のタブ |

## 1. さくらの AI Engine でアカウントトークンを発行する

**アカウントトークン**は、さくらの AI Engine のモデルを使うための鍵です。これがあれば、だれでもあなたの契約で
モデルを使えてしまいます。パスワードと同じように扱ってください。

使い始めるには、次のものが必要です（さくらインターネットの[利用手順](https://manual.sakura.ad.jp/cloud/ai-engine/02-howto.html)より）。

- さくらインターネットの**会員 ID** と、さくらのクラウドの**プロジェクト**
  （作り方は、さくらインターネットの「さくらのクラウド ご利用開始手順」にあります）
- 本人確認のための**電話認証**
- 支払いのための**クレジットカード**の登録

用意ができたら、トークンを発行します。

1. ブラウザで、さくらの AI Engine の[コントロールパネル](https://secure.sakura.ad.jp/ai/)を開きます。
2. 初めてのときは、さくらの AI Engine の利用規約に同意し、プランを選びます。
3. 左のメニューから **アカウントトークン** を選び、右上の **アカウントトークンを作成** を押します。
4. **アカウントトークン名** に、何に使うかが分かる名前（例: `shikisha-term`）を入れて、**作成する** を押します。
5. トークンが表示されます。`12345678-abcd-...:ABCDEFG...` のように、**UUID とシークレットがコロン（`:`）で
   つながった形**です。**この表示は一度きりです。** 次の手順ですぐに SHIKISHA-TERM に貼るので、
   画面を閉じずにおくか、パスワード管理ソフトに保存してください。

**無償プランの回数について。** さくらの案内では、無償で使えるチャットの呼び出しは毎月 3,000 回までで、
それを超えると回数の制限がかかります。AI のタブで検査を頼むと、AI はファイルを読むたび、ツールを動かすたびに
モデルを呼び出すので、1 回の検査で数十回以上の呼び出しになることがあります。毎日検査するなら、
プランを確かめておいてください。

## 2. トークンを SHIKISHA-TERM に登録する

トークンは、SHIKISHA-TERM の設定の **AIプロバイダ** に登録します。登録したトークンは暗号化して保存され、
二度と画面には出ません。AI の CLI の設定ファイルにも、コマンドラインにも書かれません。

1. 左の列のいちばん下にある歯車を押して設定を開き、左の一覧から **AIエージェント** を選びます。
   下のほうに **AIプロバイダ** の欄があります。
2. **＋ 接続先を追加** を押します。**接続先の追加** の画面が開きます。
3. **利用したいモデル** で **さくらのAI Engine** を選びます。名前（`sakura`）、エンドポイントURL
   （`https://api.ai.sakura.ad.jp/v1`）、モデル名（`preview/GLM-5.3-Flash`）、API（**Anthropic 互換（Messages）**）が
   自動で入ります。
4. **APIキー** の欄に、1 で発行したトークンを、`UUID:シークレット` の形のまま貼り付けます。欄には ● だけが出ます。
5. **接続を確かめる** を押します。数秒で、3 つの API それぞれに「✓ 〇〇 ミリ秒で答えました」と出て、
   **会話の長さ（トークン）** の欄に `1048576` が入ります。

   ![接続先の追加の画面。さくらのAI Engine を選び、APIキーを貼り、接続を確かめるを押したところ](images/security-scans/provider.ja.webp)

6. 画面の下の **保存** を押します。トークンが保存され、画面が閉じます。AIプロバイダの一覧に `sakura` が並びます。
7. **最後に、設定の画面の右上の保存を押します。** このとき保存ボタンには ● が付いています。
   接続先そのもの（名前・URL・モデル）は、ここで初めて保存されます。押さずに設定を閉じると接続先が登録されず、
   3 のタブの設定に出てきません。

   ![AIプロバイダの一覧に sakura が並び、右上の保存に ● が付いているところ](images/security-scans/saved.ja.webp)

「どの API も答えませんでした」と出たときは、トークンを貼り間違えていないか（前後の空白や、コロンの前後の
欠け）を確かめてください。

**ほかのサービスを使う場合。** 「利用したいモデル」の一覧にあるサービスなら同じ手順です。一覧に無いサービスは、
エンドポイントURL・APIキー・モデル名を自分で入れて、**接続を確かめる** を押してください。どの API で話せるかを
調べて、**API** の欄に入れます。Claude Code で使うには、API が **Anthropic 互換（Messages）** の接続先が必要です。

## 3. AI のタブを作る

検査は、**Claude Code** か **OpenCode** という AI の CLI が行います。SHIKISHA-TERM は、選んだ CLI を、
2 で登録したさくらのモデルにつないで起動します。

1. Claude Code か OpenCode を入れます。入れ方は、それぞれの公式の案内にあります
   （[Claude Code](https://docs.claude.com/en/docs/claude-code/setup)、[OpenCode](https://opencode.ai/docs/)）。
   さくらのモデルで動かすなら、Claude Code にサインインする必要はありません。
   入れたら、タブを作る前に、下の「AI がコマンドを動かす前にたずねるようにする」の設定ファイルを作っておきます。
   CLI は、この設定ファイルを起動したときにだけ読むからです。
2. SHIKISHA-TERM で、検査したいプロジェクトのフォルダを開き、`Ctrl+B` に続けて `t` を押します。
   **タブを追加** の画面が開きます。タブは、この画面の **追加** を押すまで動き出しません。
3. **種類** で **AI** を選び、**使うAI** で **Claude Code** か **OpenCode** を選びます。
4. **接続先** で **sakura/preview/GLM-5.3-Flash** を選びます。
   - 一覧に出ないのは、接続先が保存されていないか、Claude Code のときに接続先の API が Anthropic 互換に
     なっていないときです。2 の手順 7 と手順 3 を確かめてください。
5. Claude Code を選んだときは、**確認なしで自動実行する** のチェックを**外します**。Claude Code を選ぶと、
   このチェックは最初から入っています。入ったままだと、AI はどんなコマンドも、たずねずに動かします
   （下の「AI がコマンドを動かす前にたずねるようにする」）。
6. **追加** を押します。

   ![タブを追加の画面。種類は AI、使う AI は Claude Code、接続先は sakura/preview/GLM-5.3-Flash、確認なしで自動実行するは外したところ](images/security-scans/addtab.ja.webp)

タブが開くと、CLI がさくらのモデルで起動します。Claude Code は、このような接続先で初めて動くときに、
自分の「自動モード」についてのお知らせを出して Enter を待つことがあります。読んで Enter を押してください。

### AI がコマンドを動かす前にたずねるようにする

AI がコマンドを動かす前に、動かしてよいかをあなたにたずねるようにしておくと安全です。
たずねられたら、中身を見て許可してください。

- **Claude Code:** 上の手順 5 で **確認なしで自動実行する** のチェックを外すと、Claude Code は自分の決まりで動きます。
  いまの Claude Code の決まりは「自動モード」で、操作ごとに危なさを見て、危なくないものは動かし、危ないものは
  たずねるか止めます。**コマンドの前にたずねさせる**には、プロジェクトのフォルダの
  `.claude/settings.json` に次のように書きます（フォルダが無ければ作ります）。

  ```json
  { "permissions": { "defaultMode": "default" } }
  ```

  こうしても、Claude Code は、ファイルを読むだけのコマンドと、あなたが許可済みにしたコマンドは、たずねずに動かします。
- **OpenCode:** OpenCode は、何も設定しないと、**コマンドをたずねずに動かします**。プロジェクトのフォルダに
  `opencode.json` という名前のファイルを作り、次のように書きます。すべてのコマンドをたずねるようになります。

  ```json
  { "permission": { "bash": "ask" } }
  ```

どちらの CLI も、この設定ファイルを起動したときにだけ読みます。タブをもう作ってあるときは、
ファイルを書いたあとで、そのタブを閉じて、もう一度追加してください。

## 4. AI だけで点検する

AI のタブの入力欄に、次の文を貼り付けて送ります。

```text
Review this project's code for security vulnerabilities by reading it yourself. Do not run
any program or command. Look at every place where input from outside (requests, files,
environment variables, command-line arguments) reaches a database query, a shell command,
HTML output, a file path, a redirect or deserialization, and at secrets, authentication,
access control and cryptography. For each problem you find, read enough of the code around
it to decide whether it can really be exploited. Write SECURITY-REPORT.md: each real
vulnerability with its file:line, why it is real and how to fix it; then what looked risky
but is not, each with why. Write the report in Japanese.
```

AI への頼みは英語で書いてあります（AI は英語の指示のほうが正確に従うためです）。最後の行で、報告書は日本語で
書くように頼んでいます。

AI はプロジェクトのファイルを 1 つずつ読み、外から入ってくる値（ブラウザから送られる値など）が、データベースへの
問い合わせ、コマンド、画面に出す HTML などにそのまま届いていないかを追いかけます。ファイルを読むことと、
報告書を書くことのほかには、何もしません。AI が `SECURITY-REPORT.md` を作ってよいかを
たずねたときは、**Yes** を選んでください。

数百行のプロジェクトなら、数分で終わります。終わると、プロジェクトのフォルダに `SECURITY-REPORT.md` ができます。

![AI のタブ。Claude Code がさくらのモデルでコードを読み、報告書を書き終えたところ](images/security-scans/review.ja.webp)

**検査ツールとの違い。** AI だけの点検は、コードの意味を読んで判断するので、検査ツールの決まりに無い種類の
脆弱性（権限の確かめ忘れなど）も見つけられます。その一方で、読み落としがないとは言い切れません。
大事なプロジェクトでは、5 の検査ツールと組み合わせてください。動いているサイトへの攻撃（DAST）は、
AI だけではできません。5 の ZAP を使います。

## 5. Semgrep と ZAP で検査する（A と B）

### Docker を入れ、検査ツールを用意する

Semgrep と ZAP は、**Docker** の中で動かします。Docker は、ツールを PC にインストールせずに、
決まった中身の箱（コンテナ）の中で動かす仕組みです。検査ツールを PC に直接入れなくて済み、消すのも簡単です。

1. [Docker Desktop](https://www.docker.com/products/docker-desktop/) を開き、自分の OS 用のものをダウンロードして、
   画面の案内どおりにインストールします。Windows では、途中で WSL 2 を使う設定を選び、再起動を求められたら再起動します。
2. Docker Desktop を起動します。画面の左下に **Engine running** と出れば準備完了です
   （Docker のアカウントでのサインインは、なくても使えます）。
3. SHIKISHA-TERM でターミナルのタブ（PowerShell など）を開き、次の 2 行を 1 行ずつ実行して、検査ツールを取ってきます。
   ZAP は 1 GB ほどあるので、数分かかります。

   ```text
   docker pull semgrep/semgrep
   docker pull zaproxy/zap-stable
   ```

検査では、AI が `docker run` を何度か動かします。たずねられたら、中身を見て許可してください。
`docker run` だけはたずねずに動かしたいときは、次のように書きます。

- **Claude Code:** プロジェクトのフォルダの `.claude/settings.json` を次のようにします（3 の `defaultMode` と同じ
  `permissions` の中に並べます）。

  ```json
  { "permissions": { "defaultMode": "default", "allow": ["Bash(docker run:*)", "Read", "Write", "Grep", "Glob"] } }
  ```

- **OpenCode:** `opencode.json` を次のようにします。`docker run` で始まるコマンドだけをたずねずに動かし、
  ほかのコマンドはすべてたずねます。

  ```json
  { "permission": { "bash": { "*": "ask", "docker run *": "allow" } } }
  ```

ただし、どちらも `docker run` で始まるコマンドを**すべて**、たずねずに動かしてよいという意味です。
`docker run` は PC のどのフォルダでもコンテナにつなげるので、AI に任せる範囲が広くなります。
慣れるまでは、たずねられるたびに許可するほうが安全です。

### A — AI が自分で検査ツールを動かす

AI のタブの入力欄に、次の文を貼り付けて送ります。`STAGING_URL` は、検査するステージング環境のアドレス
（例: `https://staging.example.com/`）に書き換えてください。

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

AI は Semgrep を動かし、続けて ZAP を動かします。ZAP は 10 分ほどかかります。終わると、プロジェクトのフォルダに
次のファイルができます。

- `SECURITY-REPORT.md` — 報告書。
- `semgrep.json` と `zap.json` — 検査ツールそれぞれの結果そのもの。

**ZAP に渡すアドレス。** ステージング環境がネットワークの上にあるなら、いつものアドレスです。
**自分の PC で動かしているサイト**を検査するときは、ZAP が Docker の中で動くので、`localhost` では届きません。

- Docker Desktop（Windows、macOS）: `http://host.docker.internal:ポート番号/` を渡します。
- Linux の Docker Engine: ZAP の `docker run` に `--network host` を足し、`http://localhost:ポート番号/` を渡します。

### B — 先に出した検査結果を、AI に判断させる

CI（GitHub Actions など）で毎回 Semgrep と ZAP を動かしているなら、その結果の JSON を AI に読ませるだけで済みます。
`semgrep.json` と `zap.json` をプロジェクトのフォルダに置き、AI のタブに次の文を送ります。

```text
Semgrep and ZAP have already scanned this project: their results are semgrep.json and
zap.json in this folder. Do not run the scanners. For every finding of both, read the code
behind it and decide whether it is real. Write SECURITY-REPORT.md: each real vulnerability
with its file:line, why it is real and how to fix it; then the findings you judged not real,
each with why. Write the report in Japanese.
```

検査ツールを手で動かすときは、プロジェクトのフォルダで次を実行します（Linux・macOS のシェルか PowerShell の場合。
コマンドプロンプトでは `${PWD}` を `%CD%` に、Git Bash では各行の先頭に `MSYS_NO_PATHCONV=1 ` を付けます）。

```sh
docker run --rm -v "${PWD}:/src" semgrep/semgrep semgrep scan --config auto --metrics=off --json -o /src/semgrep.json /src
docker run --rm -v "${PWD}:/zap/wrk:rw" zaproxy/zap-stable zap-full-scan.py -t STAGING_URL -m 5 -J zap.json -I
```

## 毎晩、自動で検査する

**設定 → 定期の指示** で、4 や B の文をその AI のタブに、毎晩決まった時刻に送るようにできます。
B を使うときは、時刻を CI の検査が終わったあとにしてください。朝には報告書ができています。

## 報告書の読み方

報告書の前半は、本物だと判断した脆弱性です。後半は、怪しく見えても本物ではないと判断したものです。
たとえば、HTML を返さないページでのセキュリティヘッダーの欠落や、セキュリティに関係のない用途の MD5
（キャッシュの目印など）は、本物ではないと判断されることがあります。

AI の判断は間違えることもあります。直す前、または指摘を閉じる前に、AI が書いた理由を読み、
その理由がコードと合っているかを確かめてください。理由には、確かめるべきことが書いてあります。

## 小さなコードと大きなコード

頼む文は、どちらでも同じです。変わるのは、AI が一度に読む量です。

- **小さなコード**（1 つのサービス、数千行ほど）: 結果もコードも、1 回の会話に収まります。何も足す必要はありません。
- **大きなコード**（モノレポ、数百件の指摘）:
  - **会話の長さを設定しておく。** 2 の **接続を確かめる** で **会話の長さ（トークン）** が埋まっていれば、
    Claude Code と OpenCode は、長い検査の途中で会話があふれる前に、それまでの内容をまとめます。
  - **少しずつ進めさせる。** 頼む文の最後に *"Work through one folder (or one group of findings) at a time,
    adding to the report as you go."* を足します。AI は、全部を一度に読まず、少しずつ読んで報告書に書き足します。
  - **変わったところだけ検査する。** プルリクエストの検査なら、Semgrep に `--baseline-commit origin/main` を足すと、
    元のブランチから増えた指摘だけを出します。AI だけの点検なら、変わったファイルを頼む文の最後に
    *"Review only these files: src/api/orders.py, src/web/search.py."* のように並べます。変わったファイルの一覧は、
    ターミナルのタブで `git diff --name-only origin/main` を実行すると出ます。
  - **タブを分ける。** リポジトリの部分ごと（`/src/api`、`/src/web` など）に AI のタブを 1 つずつ置き、
    それぞれのフォルダで同じ文を頼んで、並べて動かします。

## うまくいかないとき

- **「接続を確かめる」で「どの API も答えませんでした」と出る。** トークンの貼り間違い（前後の空白、一部の欠け）か、
  さくらの AI Engine で利用規約の同意やプランの選択が済んでいないことが多いです。
- **途中で「429」や「Too Many Requests」と出る。** さくらの回数の制限にかかっています。数分待ってから、
  「続けて」と送ってください。毎月の無償の回数を使い切った場合は、プランを確かめてください。
- **接続先の一覧に、さくらが出ない。** 2 の最後に、設定の画面の右上の保存を押したかを確かめてください。
  Claude Code のときは、接続先の API が **Anthropic 互換（Messages）** になっているかも確かめてください。
- **AI が「その依頼には応じられません」と断る。** タブの接続先が、さくらのモデルになっているかを確かめてください。
  接続先が空のときは、CLI がふだんサインインしているサービスのモデルで動いています。
- **ZAP が「接続できない」と言う。** 自分の PC のサイトを `localhost` で渡していないかを確かめてください
  （5 の「ZAP に渡すアドレス」）。ステージング環境なら、この PC からブラウザで開けるかを確かめてください。
- **Docker のコマンドが「見つからない」と言う。** Docker Desktop が起動しているか（**Engine running**）を確かめてください。
