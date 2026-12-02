# Security scans with an AI tab

An AI tab can run security scanners and judge what they find: Semgrep on the code
(static analysis, SAST) and ZAP on a running site (dynamic analysis, DAST). There are two
ways round, and both work with Claude Code or OpenCode on the model you choose:

- **A — the AI runs the scanners.** You ask once; the AI runs Semgrep and ZAP itself, reads
  the code behind every finding, and writes a report.
- **B — the AI judges results that are already there.** A CI job (or you) runs the scanners
  and leaves their JSON in the folder; the AI reads it, decides which findings are real, and
  writes the report.

Nothing here is a mode of its own: it is an AI tab, a prompt, and the scanners' own commands.
The prompts below are written to be pasted as they are.

## Scan only what is yours

ZAP's full scan **attacks** the site it is given: it sends SQL injection, script injection and
command injection to every page it finds. Point it only at a site you own and may attack — your
own staging environment or a server on your own PC. Never at a production site, and never at
anyone else's. Semgrep only reads files and is safe on any code you have.

## What you need

- **Docker**, with the two images: `docker pull semgrep/semgrep` and
  `docker pull zaproxy/zap-stable`.
- **An AI tab** running Claude Code or OpenCode. To have it work through a model of your
  choice, register the service under **Settings → AI agents → AI providers**, press
  **Try the connection**, save, and choose it as the tab's **Connection** (see
  [the manual](MANUAL.md#claude-code-or-opencode-on-a-model-of-your-choice)).
- **Permission for the AI to run Docker.** Claude Code asks before every command it runs.
  To let it run the scanners without asking, put this in the project's
  `.claude/settings.json`:

  ```json
  { "permissions": { "allow": ["Bash(docker run:*)", "Read", "Write", "Grep", "Glob"] } }
  ```

  OpenCode asks the same way; allow `docker run` when it asks, or set it in its own
  `opencode.json`.

  The first time Claude Code works through a connection, it may show a notice of its own
  about its auto mode and wait for Enter. Read it and press Enter; the scan goes on from
  there.

ZAP runs inside Docker, so a site on your own PC is not `localhost` to it:

- **Docker Desktop** (Windows, macOS): give ZAP `http://host.docker.internal:PORT/`.
- **Docker Engine on Linux**: add `--network host` to ZAP's `docker run` and give it
  `http://localhost:PORT/`.

A staging site on the network is its usual address either way.

## A — the AI runs the scanners

Paste into the AI tab, with your staging site's address for `STAGING_URL`. The AI writes
the folder's path the way its own shell and Docker need it, so the same prompt works on
Windows, macOS and Linux:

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

`--config auto` picks Semgrep's rules for the languages it finds; a named rule set
(`p/python`, `p/javascript`, `p/owasp-top-ten`) narrows it. `-m 5` gives ZAP's spider five
minutes; a large site wants more.

## B — the AI judges results that are already there

Run the scanners first — in CI, or by hand — so that `semgrep.json` and `zap.json` are in the
project folder. In a Linux or macOS shell, or in PowerShell:

```sh
docker run --rm -v "${PWD}:/src" semgrep/semgrep semgrep scan --config auto --metrics=off --json -o /src/semgrep.json /src
docker run --rm -v "${PWD}:/zap/wrk:rw" zaproxy/zap-stable zap-full-scan.py -t STAGING_URL -m 5 -J zap.json -I
```

In the Command Prompt, write `%CD%` for `${PWD}`. In Git Bash, start each line with
`MSYS_NO_PATHCONV=1 ` so that the path reaches Docker as it is.

Then paste into the AI tab:

```text
Semgrep and ZAP have already scanned this project: their results are semgrep.json and
zap.json in this folder. Do not run the scanners. For every finding of both, read the code
behind it and decide whether it is real. Write SECURITY-REPORT.md: each real vulnerability
with its file:line, why it is real and how to fix it; then the findings you judged not real,
each with why.
```

To have it done every night, put the same prompt under **Settings → Scheduled prompts** for
the tab, at a time after the CI job has finished.

## Small and large code bases

The same prompt works for both; what changes is how much the AI reads at a time.

- **Small** (a service or a few thousand lines): the results and the code fit in one
  conversation. Nothing more is needed.
- **Large** (a monorepo, hundreds of findings):
  - **Tell the tab how long a conversation the model holds.** Set **Conversation length**
    on the connection (Try the connection fills it in when the service says). Claude Code and
    OpenCode then fold a long review up instead of running out.
  - **Have it work through the results in parts.** Add to the prompt: *"Group the findings
    by file and work through one group at a time, adding to the report as you go."* The AI
    reads the JSON with its own tools a slice at a time rather than all at once.
  - **Scan what changed.** For a pull request, Semgrep scans only the new findings against a
    base: `--baseline-commit origin/main`.
  - **Split it across tabs.** One AI tab per part of the repository (`/src/api`,
    `/src/web`), each with its own folder and the same prompt, run side by side.

## What to expect of the report

A scanner reports what *may* be a flaw; the report says which are. Expect it to set aside
findings such as a missing security header on a page that serves no HTML, or a "source code
disclosure" that is a page quoting its own example. Read the reasons it gives: they are
what to check before closing a finding.
