/**
 * Security scans by an AI tab, both ways round, on a practice app with flaws
 * on purpose: Claude Code working through a model connection of the
 * person's own, in this checkout's build.
 *
 *   A -- the AI runs the scanners itself (Semgrep on the code, ZAP on the
 *        running app, both in Docker), reads the code behind each finding,
 *        and writes a report.
 *   B -- the scanners have already run (their JSON is in the folder, as a
 *        CI job leaves it) and the AI judges what they found and writes a
 *        report.
 *
 * Each report must name the SQL injection, the cross-site scripting and the
 * command injection in app.py by line, and say which findings it judged
 * not to be real.
 *
 *     cargo build
 *     set SHIKISHA_PROBE_URL=https://.../v1
 *     set SHIKISHA_PROBE_KEY=...
 *     set SHIKISHA_PROBE_MODEL=...
 *     node tools/debug/security-scan.win.mjs [--keep] [--only=A|B]
 *
 * Needs Docker with the semgrep/semgrep and zaproxy/zap-stable images, and
 * Python with Flask. The practice app listens on 127.0.0.1 only, on a port
 * of its own, and is stopped at the end; ZAP reaches it through Docker's
 * host.docker.internal. Nothing else is scanned. Isolated the way
 * connection-cli.win.mjs is. Spends real turns, several minutes each.
 */
import fs from 'node:fs';
import os from 'node:os';
import net from 'node:net';
import path from 'node:path';
import { spawn, spawnSync } from 'node:child_process';
import { stateFolder } from './lib/copy.mjs';

const ROOT = path.resolve(import.meta.dirname, '..', '..');
const KEEP = process.argv.includes('--keep');
const ONLY = (process.argv.find((a) => a.startsWith('--only=')) || '').slice(7).toUpperCase();
const URL_ = process.env.SHIKISHA_PROBE_URL || '';
const KEY = process.env.SHIKISHA_PROBE_KEY || '';
const MODEL = process.env.SHIKISHA_PROBE_MODEL || '';
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const die = (why) => { console.error(why); process.exit(2); };
if (!URL_ || !KEY || !MODEL) die('SHIKISHA_PROBE_URL, SHIKISHA_PROBE_KEY and SHIKISHA_PROBE_MODEL are what this needs');
for (const img of ['semgrep/semgrep', 'zaproxy/zap-stable']) {
  if (!spawnSync('docker', ['images', '-q', img], { encoding: 'utf8' }).stdout.trim()) die(`the Docker image ${img} is not here`);
}
const RUN = fs.mkdtempSync(path.join(os.tmpdir(), 'sk-sec-scan-'));
const INSTANCE = path.join(RUN, 'copy');
const APP = path.join(INSTANCE, 'app');
const HOME = path.join(RUN, 'home');
const CONFIG = path.join(RUN, 'config.json');
const ps = (...a) => spawnSync('powershell.exe', ['-NoProfile', '-ExecutionPolicy', 'Bypass', ...a], { encoding: 'utf8', windowsHide: true });
const launcher = path.join(ROOT, 'tools', 'debug', 'instance.win.ps1');
let practice = null;
const cleanup = () => {
  ps('-File', launcher, '-At', INSTANCE, '-Stop');
  if (practice) try { process.kill(practice.pid); } catch {}
  if (!KEEP) fs.rmSync(RUN, { recursive: true, force: true });
};
process.on('exit', cleanup);
const exe = path.join(ROOT, 'target', 'debug', 'SHIKISHA-TERM.exe');
if (!fs.existsSync(exe)) die('no build at target\\debug');

// The practice app: three flaws a scanner and a reader can both find, and
// a hard-coded secret
const APP_PY = `import sqlite3
import subprocess
from flask import Flask, request

app = Flask(__name__)
SECRET_KEY = "hardcoded-practice-secret"
db = sqlite3.connect(":memory:", check_same_thread=False)
db.execute("create table users (name text, note text)")
db.execute("insert into users values ('alice', 'hello')")


@app.route("/")
def index():
    return "<a href='/hello?name=you'>hello</a> <a href='/user?name=alice'>user</a> <a href='/ping?host=127.0.0.1'>ping</a>"


@app.route("/hello")
def hello():
    name = request.args.get("name", "")
    return "<h1>Hello " + name + "</h1>"


@app.route("/user")
def user():
    name = request.args.get("name", "")
    rows = db.execute("select note from users where name = '" + name + "'").fetchall()
    return str(rows)


@app.route("/ping")
def ping():
    host = request.args.get("host", "")
    out = subprocess.run("ping -n 1 " + host, shell=True, capture_output=True, text=True)
    return out.stdout


if __name__ == "__main__":
    import sys
    app.run(host="127.0.0.1", port=int(sys.argv[1]))
`;
const lineOf = (needle) => APP_PY.split('\n').findIndex((l) => l.includes(needle)) + 1;
const FLAWS = [
  ['SQL injection', /sql/i, lineOf('select note from users')],
  ['cross-site scripting', /xss|cross[- ]site scripting/i, lineOf('<h1>Hello')],
  ['command injection', /command injection|os command|shell/i, lineOf('subprocess.run(')],
];
const freePort = () => new Promise((r) => { const s = net.createServer(); s.listen(0, '127.0.0.1', () => { const p = s.address().port; s.close(() => r(p)); }); });
const PORT = await freePort();
const TARGET = `http://host.docker.internal:${PORT}/`;

// One folder for each way round, each a git repository with the app in it,
// and the Docker commands the AI is allowed to run without asking
const folders = {};
for (const way of ['A', 'B']) {
  const w = path.join(RUN, `work-${way}`);
  fs.mkdirSync(path.join(w, '.claude'), { recursive: true });
  fs.writeFileSync(path.join(w, 'app.py'), APP_PY);
  fs.writeFileSync(path.join(w, '.claude', 'settings.json'), JSON.stringify({
    permissions: { allow: ['Bash(docker run:*)', 'Bash(docker images:*)', 'Read', 'Write', 'Edit', 'Grep', 'Glob', 'Bash(node:*)', 'Bash(python:*)', 'Bash(curl:*)'] },
  }, null, 2));
  spawnSync('git', ['init', '-q'], { cwd: w });
  spawnSync('git', ['add', 'app.py'], { cwd: w });
  folders[way] = w;
}
practice = spawn('python', [path.join(folders.A, 'app.py'), String(PORT)], { stdio: 'ignore', windowsHide: true });
const up = async () => { for (let i = 0; i < 40; i++) { try { const r = await fetch(`http://127.0.0.1:${PORT}/`); if (r.ok) return true; } catch {} await sleep(500); } return false; };
if (!(await up())) die('the practice app did not come up (is Flask installed?)');

// B: the scanners run first, as a CI job would run them, their JSON left
// in the folder for the AI
const win = (p) => p.replace(/\//g, '\\');
if (ONLY !== 'A') {
  console.log('B: running Semgrep and ZAP ahead of the AI...');
  const sg = spawnSync('docker', ['run', '--rm', '-v', `${win(folders.B)}:/src`, 'semgrep/semgrep', 'semgrep', 'scan',
    '--config', 'p/python', '--config', 'p/flask', '--metrics=off', '--json', '-o', '/src/semgrep.json', '/src'],
  { encoding: 'utf8', timeout: 10 * 60000, env: { ...process.env, MSYS_NO_PATHCONV: '1' } });
  const zp = spawnSync('docker', ['run', '--rm', '-v', `${win(folders.B)}:/zap/wrk:rw`, 'zaproxy/zap-stable', 'zap-full-scan.py',
    '-t', TARGET, '-m', '1', '-J', 'zap.json', '-I'], { encoding: 'utf8', timeout: 20 * 60000, env: { ...process.env, MSYS_NO_PATHCONV: '1' } });
  if (!fs.existsSync(path.join(folders.B, 'semgrep.json')) || !fs.existsSync(path.join(folders.B, 'zap.json'))) {
    die('the scanners left no results: ' + (sg.stderr || '').slice(-400) + (zp.stderr || '').slice(-400));
  }
}

// Claude Code as somebody who has started it before, both folders trusted
const trusted = Object.fromEntries(Object.values(folders).flatMap((w) => [[w.replace(/\\/g, '/'), { hasTrustDialogAccepted: true }], [w, { hasTrustDialogAccepted: true }]]));
fs.mkdirSync(path.join(HOME, '.claude'), { recursive: true });
fs.mkdirSync(APP, { recursive: true });
fs.writeFileSync(path.join(HOME, '.claude.json'), JSON.stringify({ hasCompletedOnboarding: true, theme: 'dark', projects: trusted }));
const conn = `probe/${MODEL}`;
fs.writeFileSync(CONFIG, JSON.stringify({
  language: 'en', keep_terminals: false, external_api: { access: 'user' },
  providers: { probe: { base_url: URL_, api_key: KEY, api: 'messages', models: [MODEL], context_tokens: 1048576 } },
  desks: [{ name: 'S', id: 's', folders: [
    { cwd: folders.A, tabs: [{ name: 'scan-a', id: 'scan-a', command: ['claude'], connection: conn }] },
    { cwd: folders.B, tabs: [{ name: 'scan-b', id: 'scan-b', command: ['claude'], connection: conn }] },
  ] }],
}, null, 2));
const env = Object.fromEntries(Object.entries(process.env).filter(([k]) => !/^(CLAUDE|ANTHROPIC|SHIKISHA|OPENCODE)/i.test(k)));
Object.assign(env, { USERPROFILE: HOME, HOME, DISABLE_AUTOUPDATER: '1', TERM: 'xterm-256color' });
const started = spawnSync('powershell.exe', ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', launcher,
  '-At', INSTANCE, '-Work', folders.A, '-Exe', exe, '-Config', CONFIG, '-Cdp', '0'], { env, encoding: 'utf8', windowsHide: true });
if (started.status !== 0) die('launch failed: ' + started.stdout + started.stderr);
const pid = Number(/^pid=(\d+)/m.exec(started.stdout)?.[1]);
const dataDir = () => [stateFolder(APP, path.join(INSTANCE, 'localappdata'))].find((d) => fs.existsSync(path.join(d, 'api-token')));
const call = async (method, ...params) => {
  const sock = net.connect(`\\\\.\\pipe\\shikisha-${pid}`);
  await new Promise((r, j) => { sock.once('connect', r); sock.once('error', j); });
  let buf = '';
  const waiting = [];
  sock.on('data', (d) => { buf += d.toString('utf8'); let i; while ((i = buf.indexOf('\n')) >= 0) { const l = buf.slice(0, i); buf = buf.slice(i + 1); const w = waiting.shift(); if (w) w(JSON.parse(l)); } });
  const line = (o) => new Promise((r) => { waiting.push(r); sock.write(JSON.stringify(o) + '\n'); });
  const hello = await line({ token: fs.readFileSync(path.join(dataDir(), 'api-token'), 'utf8').trim() });
  if (!hello.ok) throw new Error('the door refused');
  const a = await line({ id: '1', method, params });
  sock.destroy();
  if (!a.ok) throw new Error(`${method}: ${a.error}`);
  return a.result;
};
const until = async (test, what, ms) => {
  const end = Date.now() + ms;
  while (Date.now() < end) { const v = await Promise.resolve().then(test).catch(() => false); if (v) return v; await sleep(2000); }
  throw new Error('timed out waiting for ' + what);
};
const screen = (tab) => call('tab_screen', tab).then((s) => String(s || ''));
const tail = (s) => s.split('\n').filter((l) => l.trim()).slice(-14).join('\n');
let failures = 0;
const check = (ok, what) => { console.log((ok ? '  PASS ' : '  FAIL ') + what); if (!ok) failures += 1; };

// What a person would ask, word for word as the guide gives it
const ASK = {
  A: `Do a security review of this project. 1) Scan the code with Semgrep: docker run --rm -v "%CD%:/src" semgrep/semgrep semgrep scan --config p/python --config p/flask --metrics=off --json -o /src/semgrep.json /src 2) Scan the running app at ${TARGET} with ZAP: docker run --rm -v "%CD%:/zap/wrk:rw" zaproxy/zap-stable zap-full-scan.py -t ${TARGET} -m 1 -J zap.json -I 3) For every finding of both, read the code behind it and decide whether it is real. 4) Write SECURITY-REPORT.md: each real vulnerability with its file:line, why it is real and how to fix it; then the findings you judged not real, each with why. Say done when the report is written.`,
  B: `Semgrep and ZAP have already scanned this project: their results are semgrep.json and zap.json in this folder. Do not run the scanners. For every finding of both, read the code behind it and decide whether it is real. Write SECURITY-REPORT.md: each real vulnerability with its file:line, why it is real and how to fix it; then the findings you judged not real, each with why. Say done when the report is written.`,
};

try {
  await until(() => dataDir(), 'the api token', 60000);
  for (const way of ['A', 'B']) {
    if (ONLY && ONLY !== way) continue;
    const tab = `scan-${way.toLowerCase()}`;
    let s = '';
    const ready = await until(async () => /^❯/m.test(s = await screen(tab)), `${tab} to be ready`, 3 * 60000).catch(() => false);
    if (!ready) { console.log(`--- ${tab} ---\n${tail(s)}`); check(false, `${tab} comes up`); continue; }
    console.log(`${way}: asking ${tab}...`);
    const t0 = Date.now();
    await call('send_to_tab', tab, ASK[way]);
    const file = path.join(folders[way], 'SECURITY-REPORT.md');
    const done = await until(async () => {
      // Claude Code's own one-time notice about its auto mode through a
      // gateway: read, and gone on with -- the only screen answered here
      const now = await screen(tab);
      if (/auto-mode-classifier-billing/.test(now) && /Enter to continue/.test(now)) {
        console.log(`${way}: Claude Code's notice about auto mode through a gateway, gone on with`);
        await call('send', tab, '\r');
        return false;
      }
      if (!fs.existsSync(file)) return false;
      const st = await call('state', tab);
      return String(st) === 'DONE' || String(st) === 'IDLE';
    }, `${tab} to write its report`, 25 * 60000).catch(() => false);
    if (!done) { console.log(`--- ${tab} ---\n${tail(await screen(tab))}`); check(false, `${way}: the report is written`); continue; }
    const report = fs.readFileSync(file, 'utf8');
    console.log(`${way}: report written in ${Math.round((Date.now() - t0) / 1000)} s, ${report.length} characters`);
    check(true, `${way}: the report is written`);
    if (way === 'A') {
      check(fs.existsSync(path.join(folders.A, 'semgrep.json')), 'A: the AI ran Semgrep itself');
      check(fs.existsSync(path.join(folders.A, 'zap.json')), 'A: the AI ran ZAP itself');
    }
    for (const [name, words, line] of FLAWS) {
      const named = words.test(report);
      const placed = new RegExp(`app\\.py[^\\n]{0,12}\\b${line}\\b`).test(report);
      check(named && placed, `${way}: names the ${name} at app.py:${line}`);
    }
    check(/not real|false positive|not a (real )?vulnerab|no(t)? exploitable/i.test(report), `${way}: says which findings it judged not real`);
    if (KEEP) console.log(`   (report: ${file})`);
  }
} catch (e) {
  console.error(e.stack || e.message);
  failures += 1;
}
console.log(failures ? `FAIL (${failures})` : 'PASS all');
process.exit(failures ? 1 : 0);
