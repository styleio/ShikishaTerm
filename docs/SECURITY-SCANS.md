# Security scans (SAST and DAST)

How to have an AI look for vulnerabilities in your own product: **SAST** (static analysis), which reads the code,
and **DAST** (dynamic analysis), which attacks the running site, both done in an AI tab of SHIKISHA-TERM.

The AI runs Semgrep (a SAST tool) and ZAP (a DAST tool), reads the code behind every finding, decides which are
real vulnerabilities and which are false alarms, and writes a report with the file, the line and the fix for each.
Scanners report a great deal that *may* be a flaw; picking out what really needs fixing is the AI's part.

This page takes the **Sakura AI Engine** model `preview/GLM-5.3-Flash` as its example and goes in order from
issuing a token to the first report. The first time takes 30 minutes to an hour. With another service's model,
or with Claude Code signed in as usual, the steps are the same: only 1 and 2 change.

## First: scan only what is yours

ZAP **really attacks** the site it is given: it sends SQL injection, script injection, command injection and more
to every page it finds. Where the site has a flaw, the attack really runs on it, and data may be changed or deleted.

- Point ZAP only at an environment **you manage and can afford to break** — usually your own staging environment.
- **Never at a production site, and never at anyone else's.** Attacking someone else's site is a crime.
- Do not scan a staging environment that holds production data, such as your customers' personal data.

Semgrep only reads files and is safe on any code you have.

## The steps at a glance

| Step | What | Where |
|---|---|---|
| 1 | Issue an account token on the Sakura AI Engine | Sakura's control panel |
| 2 | Register the token in SHIKISHA-TERM | SHIKISHA-TERM's settings |
| 3 | Install Docker and fetch the scanners | This PC |
| 4 | Install Claude Code or OpenCode and make an AI tab | This PC and SHIKISHA-TERM |
| 5 | Ask for the scan | The AI tab |

## 1. Issue an account token on the Sakura AI Engine

The **account token** is the key to the Sakura AI Engine's models: whoever has it can use them on your contract.
Treat it as you would a password.

To start you need (from Sakura Internet's [how-to](https://manual.sakura.ad.jp/cloud/ai-engine/02-howto.html)):

- a Sakura Internet **member ID** and a Sakura Cloud **project** (Sakura's "getting started with Sakura Cloud"
  says how to make them),
- **phone verification** of who you are,
- a **credit card** registered for payment.

Then issue the token:

1. Open the Sakura AI Engine [control panel](https://secure.sakura.ad.jp/ai/) in a browser.
2. The first time, agree to the Sakura AI Engine's terms and choose a plan.
3. Choose **アカウントトークン** (account tokens) in the menu on the left, and press **アカウントトークンを作成**
   (create an account token) at the top right.
4. Give it a name that says what it is for, such as `shikisha-term`, under **アカウントトークン名**, and press
   **作成する** (create).
5. The token is shown: **a UUID and a secret joined by a colon**, like `12345678-abcd-...:ABCDEFG...`.
   **It is shown only this once.** You paste it into SHIKISHA-TERM in the next step, so keep the page open or
   keep the token in a password manager.

**On the free plan's limits.** Sakura says the free plan allows 3,000 chat calls a month, after which calls are
limited. An AI tab calls the model each time it reads a file or runs a tool, so one scan can take dozens of calls or
more. If you mean to scan every day, check your plan.

## 2. Register the token in SHIKISHA-TERM

The token goes under **AI providers** in SHIKISHA-TERM's settings. It is kept encrypted and never shown again, and
it is written neither into the CLI's settings files nor onto a command line.

1. Open SHIKISHA-TERM's settings, choose **AI agents** in the list on the left, and open **AI providers**.
2. Press **+ Add a connection**.
3. Under **Model to use**, choose **さくらのAI Engine** (Sakura AI Engine). The name (`sakura`), the endpoint URL
   (`https://api.ai.sakura.ad.jp/v1`), the API (**Anthropic-compatible (Messages)**) and the model name
   (`preview/GLM-5.3-Flash`) are filled in.
4. Paste the token from 1 into **API key**, as it is: `UUID:secret`.
5. Press **Try the connection**. Within seconds it says how fast the service answered and how many tokens the model
   holds in one conversation (1048576), and fills in **Conversation length (tokens)**.
6. Press **Save** under the connection's fields. The token is saved there, and the fields close.
7. **Last, press Save at the top right of the settings page.** The connection itself (name, URL, model) is saved
   only then: close the settings without it, and the connection is not there, nor on the tab's settings in 4.

If it says no API answered, check that the token was pasted whole, with nothing before or after it and nothing
missing around the colon.

**Another service.** One on the **Model to use** list works the same way. For one that is not, write its endpoint
URL, API key and model name yourself and press **Try the connection**: it finds which API the service speaks and
fills in **API**. Claude Code needs a connection whose API is **Anthropic-compatible (Messages)**.

## 3. Install Docker and fetch the scanners

Semgrep and ZAP run in **Docker**, which runs a tool inside a box of fixed contents (a container) instead of
installing it on the PC: nothing of the scanners is installed, and removing them is easy.

1. Open [Docker Desktop](https://www.docker.com/products/docker-desktop/), download it for your OS and install it as
   the installer says. On Windows, choose WSL 2 when asked and restart if asked.
2. Start Docker Desktop. When **Engine running** shows at the bottom left, it is ready. (A Docker account is not
   needed.)
3. Open a terminal tab in SHIKISHA-TERM (PowerShell, for instance) and run these two lines one at a time to fetch
   the scanners. ZAP is about 1 GB and takes a few minutes.

   ```text
   docker pull semgrep/semgrep
   docker pull zaproxy/zap-stable
   ```

## 4. Make an AI tab

The scan is done by an AI CLI, **Claude Code** or **OpenCode**. SHIKISHA-TERM starts the one you choose working
through the Sakura model you registered in 2.

1. Install Claude Code or OpenCode, as their own guides say
   ([Claude Code](https://docs.claude.com/en/docs/claude-code/setup), [OpenCode](https://opencode.ai/docs/)).
   To work through the Sakura model, Claude Code needs no sign-in.
2. In SHIKISHA-TERM, open the folder of the project to scan and press `Ctrl+B`, then `t`. **Add a tab** opens;
   the tab does not start until you press its **Add**.
3. Under **Kind**, choose **AI**; under **AI to use**, choose **Claude Code** or **OpenCode**.
4. Under **Connection**, choose **sakura/preview/GLM-5.3-Flash**.
   - If it is missing for Claude Code, the connection was not saved, or its API is not Anthropic-compatible: check
     steps 7 and 3 of 2.
5. For Claude Code, **clear** **Run without asking for approval**. Choosing Claude Code ticks it, and while it is
   ticked the AI runs any command without asking (see "Having the AI ask before it runs a command" below).
6. Press **Add**.

The tab starts the CLI on the Sakura model. The first time Claude Code works through such a connection, it may show
a notice of its own about its auto mode and wait for Enter: read it and press Enter.

### Having the AI ask before it runs a command

A scan runs `docker run` a few times. It is safer to have the AI ask you before it runs a command: when it asks,
look at what it will run and allow it.

- **Claude Code:** with **Run without asking for approval** cleared in step 5, it asks for each command.
- **OpenCode:** left as it is, OpenCode **runs commands without asking**. Make a file named `opencode.json` in the
  project's folder with this in it, so that commands starting with `docker run` run without asking and every other
  command asks:

  ```json
  { "permission": { "bash": { "*": "ask", "docker run *": "allow" } } }
  ```

For Claude Code to run `docker run` without asking too, write this in `.claude/settings.json` in the project's
folder:

```json
{ "permissions": { "allow": ["Bash(docker run:*)", "Read", "Write", "Grep", "Glob"] } }
```

Either lets **every** command that starts with `docker run` run without asking, and `docker run` can give a
container any folder of the PC: it hands the AI a good deal. Until you are used to it, allowing `docker run` each
time is the safer way: leave out OpenCode's `"docker run *": "allow"`, and do not make Claude Code's
`.claude/settings.json`.

## 5. Ask for the scan

### A — the AI runs the scanners itself

Paste this into the AI tab and send it, with your staging environment's address (such as
`https://staging.example.com/`) for `STAGING_URL`:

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
```

The AI runs Semgrep, then ZAP, which takes about ten minutes. When it is done, the project's folder holds:

- `SECURITY-REPORT.md` — the report: each real vulnerability with where it is (`file:line`), why it is real and how
  to fix it, then the findings judged not real, each with why.
- `semgrep.json` and `zap.json` — what each scanner found, as it found it.

**The address to give ZAP.** A staging environment on the network is its usual address. For **a site running on
your own PC**, `localhost` does not reach it, since ZAP runs inside Docker:

- Docker Desktop (Windows, macOS): give `http://host.docker.internal:PORT/`.
- Docker Engine on Linux: add `--network host` to ZAP's `docker run` and give `http://localhost:PORT/`.

### B — the AI judges results that are already there

If a CI job (GitHub Actions, say) already runs Semgrep and ZAP, the AI need only read their JSON. Put
`semgrep.json` and `zap.json` in the project's folder and send the AI tab:

```text
Semgrep and ZAP have already scanned this project: their results are semgrep.json and
zap.json in this folder. Do not run the scanners. For every finding of both, read the code
behind it and decide whether it is real. Write SECURITY-REPORT.md: each real vulnerability
with its file:line, why it is real and how to fix it; then the findings you judged not real,
each with why.
```

To run the scanners by hand, run this in the project's folder (in a Linux or macOS shell or PowerShell; in the
Command Prompt write `%CD%` for `${PWD}`, and in Git Bash start each line with `MSYS_NO_PATHCONV=1 `):

```sh
docker run --rm -v "${PWD}:/src" semgrep/semgrep semgrep scan --config auto --metrics=off --json -o /src/semgrep.json /src
docker run --rm -v "${PWD}:/zap/wrk:rw" zaproxy/zap-stable zap-full-scan.py -t STAGING_URL -m 5 -J zap.json -I
```

### Every night, by itself

Under **Settings → Scheduled prompts**, have B's prompt sent to that AI tab at a set time every night, after the CI
job has finished. The report is there in the morning.

## Reading the report

A scanner reports what *may* be a flaw; the report says which are. Expect it to set aside, for instance, a missing
security header on a page that serves no HTML, or MD5 used for something that is not security, such as a cache tag.

The AI can be wrong. Before closing a finding, read the reason it gives and check it against the code: the reason
says what to check.

## Small and large code bases

The prompt is the same for both; what changes is how much the AI reads at a time.

- **Small** (a service, a few thousand lines): the results and the code fit in one conversation. Nothing more is
  needed.
- **Large** (a monorepo, hundreds of findings):
  - **Set the conversation length.** With **Conversation length (tokens)** filled in by **Try the connection** in 2,
    Claude Code and OpenCode fold a long scan up before the conversation runs out.
  - **Have it read the results in parts.** End the prompt with *"Group the findings by file and work through one
    group at a time, adding to the report as you go."* The AI then reads the JSON a slice at a time.
  - **Scan what changed.** For a pull request, add `--baseline-commit origin/main` to Semgrep: it reports only what
    is new against that branch.
  - **Split it across tabs.** One AI tab per part of the repository (`/src/api`, `/src/web`), each with the same
    prompt in its own folder, run side by side.

## When something goes wrong

- **Try the connection says no API answered.** Usually the token is pasted with something missing or extra, or the
  Sakura AI Engine's terms and plan have not been done yet.
- **"429" or "Too Many Requests" partway.** Sakura's limit on calls has been reached. Wait a few minutes and send
  "continue". If the month's free calls are used up, check your plan.
- **Sakura is not in the Connection list.** Check that Save at the top right of the settings page was pressed at
  the end of 2; for Claude Code, also that the connection's API is **Anthropic-compatible (Messages)**.
- **ZAP cannot connect.** Check that a site on your own PC was not given as `localhost` (see "The address to give
  ZAP"); for a staging environment, check that this PC's browser opens it.
- **Docker's command is not found.** Check that Docker Desktop is running (**Engine running**).
