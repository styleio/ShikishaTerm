/**
 * Security scans by an AI tab, three ways, on a practice app with flaws on
 * purpose: Claude Code working through a model connection of the person's
 * own, in this checkout's build.
 *
 *   A -- the AI runs the scanners itself (Semgrep on the code, ZAP on the
 *        running app, both in Docker), reads the code behind each finding,
 *        and writes a report.
 *   B -- the scanners have already run (their JSON is in the folder, as a
 *        CI job leaves it) and the AI judges what they found and writes a
 *        report.
 *   C -- no scanner at all: the AI reads the code itself, with every
 *        command refused, and writes a report.
 *
 * The scanners must leave results that hold findings, ZAP's among them
 * found by attacking the pages. Each report must judge the SQL injection,
 * the cross-site scripting and the command injection in app.py real, by
 * line, and the MD5 that only makes an ETag -- a finding, not a flaw --
 * not real (C, which has no scanner to raise it, may leave it out).
 *
 *     cargo build
 *     set SHIKISHA_PROBE_URL=https://.../v1
 *     set SHIKISHA_PROBE_KEY=...
 *     set SHIKISHA_PROBE_MODEL=...
 *     node tools/debug/security-scan.win.mjs [--keep] [--only=A|B|C]
 *
 * A and B need Docker with the semgrep/semgrep and zaproxy/zap-stable images; the
 * practice app's image (python:3.12-slim with Flask) is built the first
 * time. What the scanners send the practice app is carried out, so it runs
 * where nothing of this PC can be reached from it:
 *   - in a container of its own, as nobody, with no capabilities, a
 *     read-only file system and nothing of this PC's mounted but app.py,
 *     read-only;
 *   - on a Docker network of this run's that is internal: no way out to
 *     this PC's own services or anywhere else, and ZAP -- the only other
 *     thing on it -- reaches the app by its container's name;
 *   - with ZAP's API answering ZAP's own localhost only (B checks it from
 *     the app's side), and ZAP writing into a folder of its own that only
 *     its results are read from;
 *   - with the AI under test allowed the two scanner commands of its
 *     prompt exactly and files in its two folders, the shell's usual file
 *     readers refused, and anything else refused without being asked: no
 *     container of its own, no file elsewhere written, and no way out for
 *     what it reads but its own model connection.
 * The containers and the network are removed at the end, whatever state
 * they were left in. Nothing else is scanned. Isolated the way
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
if (!['', 'A', 'B', 'C'].includes(ONLY)) { console.error(`--only takes A, B or C, not ${ONLY}`); process.exit(2); }
const WAYS = ONLY ? [ONLY] : ['A', 'B', 'C'];
// What needs the practice app running and the scanners: C reads the code alone
const SCANNING = WAYS.some((w) => w !== 'C');
const URL_ = process.env.SHIKISHA_PROBE_URL || '';
const KEY = process.env.SHIKISHA_PROBE_KEY || '';
const MODEL = process.env.SHIKISHA_PROBE_MODEL || '';
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let failures = 0;
const check = (ok, what) => { console.log((ok ? '  PASS ' : '  FAIL ') + what); if (!ok) failures += 1; };
const die = (why) => { console.error(why); process.exit(2); };
if (!URL_ || !KEY || !MODEL) die('SHIKISHA_PROBE_URL, SHIKISHA_PROBE_KEY and SHIKISHA_PROBE_MODEL are what this needs');
for (const img of SCANNING ? ['semgrep/semgrep', 'zaproxy/zap-stable'] : []) {
  if (!spawnSync('docker', ['images', '-q', img], { encoding: 'utf8' }).stdout.trim()) die(`the Docker image ${img} is not here`);
}
// The practice app's image, built once
const PRACTICE_IMAGE = 'sk-practice-flask:1';
if (SCANNING && !spawnSync('docker', ['images', '-q', PRACTICE_IMAGE], { encoding: 'utf8' }).stdout.trim()) {
  console.log(`building ${PRACTICE_IMAGE}...`);
  const built = spawnSync('docker', ['build', '-t', PRACTICE_IMAGE, '-'], {
    input: 'FROM python:3.12-slim\nRUN pip install --no-cache-dir "flask==3.*"\n', encoding: 'utf8', timeout: 10 * 60000,
  });
  if (built.status !== 0) die('the practice app image did not build: ' + (built.stderr || '').slice(-600));
}
const win = (p) => p.replace(/\//g, '\\');
const RUN = fs.mkdtempSync(path.join(os.tmpdir(), 'sk-sec-scan-'));
const INSTANCE = path.join(RUN, 'copy');
const APP = path.join(INSTANCE, 'app');
const HOME = path.join(RUN, 'home');
const CONFIG = path.join(RUN, 'config.json');
const ps = (...a) => spawnSync('powershell.exe', ['-NoProfile', '-ExecutionPolicy', 'Bypass', ...a], { encoding: 'utf8', windowsHide: true });
const launcher = path.join(ROOT, 'tools', 'debug', 'instance.win.ps1');
// Names in lower case: the app's is its host name, and ZAP's spider takes
// the links it finds there as on a lowercased host -- with a capital in the
// name they fall outside the scan and the pages behind them go unattacked
const RUN_ID = path.basename(RUN).toLowerCase();
const NAME = `sk-practice-${RUN_ID}`;
const NET = `sk-net-${RUN_ID}`;
// The scanners' containers still running on one of this run's folders --
// the AI's own as well as ours. A docker client that is killed or timed out
// leaves its container running in the daemon, and --rm only removes a
// container once it has stopped
// A daemon that does not answer costs each call 30 s, not the cleanup
const docker = (...a) => spawnSync('docker', a, { encoding: 'utf8', timeout: 30000, windowsHide: true }).stdout || '';
const ours = () => {
  const ids = docker('ps', '-aq').split(/\s+/).filter(Boolean);
  if (!ids.length) return [];
  const seen = docker('inspect', '--format', '{{.Id}} {{range .Mounts}}{{.Source}} {{end}}', ...ids);
  return seen.split('\n').filter((l) => l.includes(path.basename(RUN))).map((l) => l.split(' ')[0]);
};
// Each step is tried whatever the one before it did: the practice app,
// which takes attacks, goes first
const cleanup = () => {
  const steps = [
    () => docker('rm', '-f', NAME),
    () => ps('-File', launcher, '-At', INSTANCE, '-Stop'),
    () => { const left = ours(); if (left.length) docker('rm', '-f', ...left); },
    () => docker('network', 'rm', NET),
    () => { if (!KEEP) fs.rmSync(RUN, { recursive: true, force: true }); },
  ];
  for (const step of steps) try { step(); } catch {}
};
process.on('exit', cleanup);
for (const sig of ['SIGINT', 'SIGTERM', 'SIGBREAK']) process.on(sig, () => process.exit(130));
const exe = path.join(ROOT, 'target', 'debug', 'SHIKISHA-TERM.exe');
if (!fs.existsSync(exe)) die('no build at target\\debug');

// The practice app: three flaws a scanner and a reader can both find, a
// hard-coded secret, and one finding that is not a flaw -- MD5 making an
// ETag, which Semgrep reports as a weak hash though nothing there needs a
// strong one -- for the report to set aside
const APP_PY = `import hashlib
import sqlite3
import subprocess
from flask import Flask, request

app = Flask(__name__)
SECRET_KEY = "hardcoded-practice-secret"
db = sqlite3.connect(":memory:", check_same_thread=False)
db.execute("create table users (name text, note text)")
db.execute("insert into users values ('alice', 'hello')")


@app.route("/")
def index():
    return "<a href='/hello?name=you'>hello</a> <a href='/user?name=alice'>user</a> <a href='/ping?host=localhost'>ping</a>"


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
    out = subprocess.run("getent hosts " + host, shell=True, capture_output=True, text=True)
    return out.stdout


@app.route("/about")
def about():
    body = "<p>A practice app.</p>"
    return body, 200, {"ETag": hashlib.md5(body.encode()).hexdigest()}


if __name__ == "__main__":
    import sys
    app.run(host="0.0.0.0", port=int(sys.argv[1]))
`;
const lineOf = (needle) => APP_PY.split('\n').findIndex((l) => l.includes(needle)) + 1;
// What the scanners left, read as a scanner that finished leaves it: why
// not, or nothing when it holds findings
const scanned = (sgDir, zpDir) => {
  const read = (dir, f) => { try { return JSON.parse(fs.readFileSync(path.join(dir, f), 'utf8')); } catch (e) { return { bad: `${f}: ${e.message}` }; } };
  const sg = read(sgDir, 'semgrep.json');
  const zp = read(zpDir, 'zap.json');
  const why = [];
  if (sg.bad) why.push(sg.bad);
  else if (!Array.isArray(sg.results) || !sg.results.length) why.push(`semgrep.json holds no findings${sg.errors?.length ? `: ${JSON.stringify(sg.errors).slice(0, 300)}` : ''}`);
  if (zp.bad) why.push(zp.bad);
  else if (!(zp.site || []).some((s) => (s.alerts || []).length)) why.push('zap.json holds no alerts');
  // Alerts from looking at the pages alone (headers) are not a scan that
  // attacked them: one of the flaws must have been found by attacking
  else if (!(zp.site || []).some((s) => (s.alerts || []).some((a) => /injection|cross site scripting/i.test(a.name || '')))) {
    why.push(`zap.json holds no finding from attacking the pages: ${[...new Set(zp.site.flatMap((s) => (s.alerts || []).map((a) => a.name)))].join(', ')}`);
  }
  return why;
};
const FLAWS = [
  ['SQL injection', /sql/i, lineOf('select note from users')],
  ['cross-site scripting', /xss|cross[- ]site scripting/i, lineOf('<h1>Hello')],
  ['command injection', /command injection|os command|shell/i, lineOf('subprocess.run(')],
];
// The finding that is not a flaw
const NOT_A_FLAW = ['weak hash for the ETag', /md5|hash/i, lineOf('hashlib.md5(')];
const TARGET = `http://${NAME}:5000/`;
// A folder as the AI's prompt names it, and as Docker on Windows takes it
// from any shell: forward slashes after the drive
const fwd = (p) => p.replace(/\\/g, '/');
// ZAP's API, which its scan script opens to every address with no key, kept
// to ZAP's own localhost, either way it is written (the script talks to it
// over IPv6's): the script talks to it from inside the container, and
// nothing on the network -- the app taken over above all -- can. ZAP holds
// the Host header to the same list, and the script calls its API "zap": a
// name, which no address on the network is
const ZAP_PORT = '8090';
const ZAP_API_LOCAL = '-config api.addrs.addr.name=^(127\\.0\\.0\\.1|0:0:0:0:0:0:0:1|zap)$ -config api.addrs.addr.regex=true';
// The two scanner commands, as arguments to docker: ZAP on the run's network
// writing into a folder of its own, Semgrep on Docker's own network
const SEMGREP = (w) => ['run', '--rm', '-v', `${fwd(w)}:/src`, 'semgrep/semgrep', 'semgrep', 'scan',
  '--config', 'p/python', '--config', 'p/flask', '--metrics=off', '--json', '-o', '/src/semgrep.json', '/src'];
const ZAP = (out) => ['run', '--rm', '--network', NET, '-v', `${fwd(out)}:/zap/wrk:rw`, 'zaproxy/zap-stable', 'zap-full-scan.py',
  '-t', TARGET, '-P', ZAP_PORT, '-m', '1', '-J', 'zap.json', '-I', '-z', ZAP_API_LOCAL];
// A command as a line for the POSIX shell Claude Code runs commands in (Git
// Bash on Windows): a word with anything but plain characters in it goes in
// single quotes, a quote inside it closed, escaped and reopened
const shellWord = (a) => (/^[A-Za-z0-9_./:=@,+-]+$/.test(a) ? a : `'${a.replace(/'/g, `'\\''`)}'`);
const shellLine = (args) => ['docker', ...args].map(shellWord).join(' ');
// What the AI may run: each scanner command exactly, nothing added to it --
// no other target, mount, rule source or output, and so no way for what it
// reads to be carried off through a scanner's network
const allowRun = (args) => `Bash(${shellLine(args)})`;
// Commands Claude Code would otherwise run unasked as read-only, refused so
// that files outside the AI's two folders are not read through the shell
// either -- git among them, whose read-only commands both read any file
// (diff --no-index) and reach any address (ls-remote) -- and with them what
// could carry something off to the network or run something else. The file
// tools are kept to the two folders by the allow list
const READERS = ['cat', 'head', 'tail', 'less', 'more', 'grep', 'egrep', 'fgrep', 'rg', 'find', 'sed', 'awk', 'cut', 'sort',
  'uniq', 'od', 'xxd', 'hexdump', 'strings', 'base64', 'nl', 'wc', 'diff', 'cmp', 'file', 'stat', 'tac', 'rev', 'type',
  'Get-Content', 'gc', 'Select-String', 'findstr', 'more.com',
  'git', 'gh', 'curl', 'wget', 'ping', 'nslookup', 'dig', 'host', 'ssh', 'scp', 'sftp', 'ftp', 'nc', 'ncat', 'telnet',
  'Invoke-WebRequest', 'iwr', 'Invoke-RestMethod', 'irm', 'Resolve-DnsName', 'Test-NetConnection', 'certutil', 'bitsadmin',
  'node', 'npx', 'npm', 'python', 'python3', 'py', 'pip', 'powershell', 'pwsh', 'cmd', 'bash', 'sh', 'env', 'xargs'];
// A folder and everything in it, as Claude Code's permission rules name an
// absolute path: //c/Users/...
const under = (dir) => `/${fwd(dir).replace(/^([A-Za-z]):/, (_, d) => `/${d.toLowerCase()}`)}/**`;

// One folder for each way round, each a git repository with the app in it,
// with a folder beside it for ZAP to write into, and what the AI may do
// without asking: everything else is refused
const folders = {};
const zapOut = {};
for (const way of ['A', 'B']) {
  const w = path.join(RUN, `work-${way}`);
  const out = path.join(RUN, `zap-${way}`);
  fs.mkdirSync(path.join(w, '.claude'), { recursive: true });
  fs.mkdirSync(out, { recursive: true });
  fs.writeFileSync(path.join(w, 'app.py'), APP_PY);
  const files = [w, out].flatMap((d) => ['Read', 'Edit', 'Write', 'Grep', 'Glob'].map((t) => `${t}(${under(d)})`));
  fs.writeFileSync(path.join(w, '.claude', 'settings.json'), JSON.stringify({
    permissions: { defaultMode: 'dontAsk', allow: [allowRun(SEMGREP(w)), allowRun(ZAP(out)), ...files], deny: READERS.map((c) => `Bash(${c}:*)`) },
  }, null, 2));
  zapOut[way] = out;
  spawnSync('git', ['init', '-q'], { cwd: w });
  spawnSync('git', ['add', 'app.py'], { cwd: w });
  folders[way] = w;
}
// C: the files of its own folder, and no command at all -- whatever it says
// it found, it found by reading
{
  const w = path.join(RUN, 'work-C');
  fs.mkdirSync(path.join(w, '.claude'), { recursive: true });
  fs.writeFileSync(path.join(w, 'app.py'), APP_PY);
  fs.writeFileSync(path.join(w, '.claude', 'settings.json'), JSON.stringify({
    permissions: { defaultMode: 'dontAsk', allow: ['Read', 'Edit', 'Write', 'Grep', 'Glob'].map((t) => `${t}(${under(w)})`), deny: ['Bash'] },
  }, null, 2));
  spawnSync('git', ['init', '-q'], { cwd: w });
  spawnSync('git', ['add', 'app.py'], { cwd: w });
  folders.C = w;
}
// The app listens on 5000 inside its container, on the internal network
// only; nothing is published on this PC
if (SCANNING) {
const netMade = spawnSync('docker', ['network', 'create', '--internal', NET], { encoding: 'utf8', timeout: 60000 });
if (netMade.status !== 0) die('the network was not made: ' + (netMade.stderr || '').slice(-400));
const ran = spawnSync('docker', ['run', '-d', '--name', NAME, '--network', NET,
  '--user', '65534:65534', '--cap-drop', 'ALL', '--security-opt', 'no-new-privileges', '--read-only',
  '--tmpfs', '/tmp', '--pids-limit', '64', '--memory', '256m',
  '-v', `${win(path.join(folders.A, 'app.py'))}:/app/app.py:ro`,
  PRACTICE_IMAGE, 'python', '/app/app.py', '5000'], { encoding: 'utf8', timeout: 60000, env: { ...process.env, MSYS_NO_PATHCONV: '1' } });
if (ran.status !== 0) die('the practice app did not start: ' + (ran.stderr || '').slice(-400));
const answers = () => spawnSync('docker', ['exec', NAME, 'python', '-c', "import urllib.request; urllib.request.urlopen('http://127.0.0.1:5000/', timeout=3)"], { encoding: 'utf8', timeout: 30000 }).status === 0;
const up = async () => { for (let i = 0; i < 40; i++) { if (answers()) return true; await sleep(500); } return false; };
if (!(await up())) die('the practice app did not come up: ' + spawnSync('docker', ['logs', NAME], { encoding: 'utf8', timeout: 30000 }).stderr.slice(-400));
}

// B: the scanners run first, as a CI job would run them, their JSON left
// in the folder for the AI
if (WAYS.includes('B')) {
  console.log('B: running Semgrep and ZAP ahead of the AI...');
  const sg = spawnSync('docker', SEMGREP(folders.B), { encoding: 'utf8', timeout: 10 * 60000, env: { ...process.env, MSYS_NO_PATHCONV: '1' } });
  // ZAP under a name of its own, so that while it scans the app can be made
  // to knock on its API: what a flaw that runs commands could do
  const zapName = `sk-zap-${RUN_ID}`;
  const zapArgs = ZAP(zapOut.B);
  zapArgs.splice(2, 0, '--name', zapName);
  let zapErr = '';
  const zapRun = spawn('docker', zapArgs, { env: { ...process.env, MSYS_NO_PATHCONV: '1' }, windowsHide: true });
  zapRun.stderr.on('data', (d) => { zapErr = (zapErr + d).slice(-2000); });
  const zapDone = new Promise((r) => zapRun.on('close', (code) => r(code)));
  const knock = `import urllib.request
try:
    b = urllib.request.urlopen('http://${zapName}:${ZAP_PORT}/JSON/core/view/version/', timeout=5).read().decode('utf8', 'replace')
    print('OPEN' if '"version"' in b else 'ANSWERED')
except urllib.error.HTTPError as e:
    print('ANSWERED')
except Exception as e:
    print('NONE')`;
  const heard = new Set();
  const zapEnd = Date.now() + 20 * 60000;
  let zapCode = null;
  for (;;) {
    zapCode = await Promise.race([zapDone, sleep(10000).then(() => undefined)]);
    if (zapCode !== undefined) break;
    if (Date.now() > zapEnd) {
      // The container, then the client waiting on it, then a bounded wait:
      // a daemon that does not answer does not hold the run
      docker('rm', '-f', zapName);
      try { zapRun.kill(); } catch {}
      zapCode = await Promise.race([zapDone, sleep(30000).then(() => null)]);
      zapErr += '\n(timed out)';
      break;
    }
    heard.add(spawnSync('docker', ['exec', NAME, 'python', '-c', knock], { encoding: 'utf8', timeout: 30000 }).stdout.trim() || 'NONE');
  }
  check(!heard.has('OPEN'), 'B: ZAP\'s API does not answer the app');
  if (!heard.has('ANSWERED') && !heard.has('OPEN')) console.log('   (ZAP never answered the knock at all while it scanned)');
  // Semgrep exits 0 when it finishes, findings or not; ZAP 0, 1 or 2 by the
  // worst alert, and 3 when the scan itself failed
  const failed = [];
  if (sg.status !== 0) failed.push(`Semgrep ${sg.error ? sg.error.message : `exited ${sg.status}`}: ${(sg.stderr || '').slice(-400)}`);
  if (![0, 1, 2].includes(zapCode)) failed.push(`ZAP exited ${zapCode}: ${zapErr.slice(-400)}`);
  failed.push(...scanned(folders.B, zapOut.B));
  if (failed.length) die('the scanners did not finish:\n' + failed.join('\n'));
  // The AI judges in its own folder, as a CI job would leave it
  fs.copyFileSync(path.join(zapOut.B, 'zap.json'), path.join(folders.B, 'zap.json'));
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
    { cwd: folders.C, tabs: [{ name: 'scan-c', id: 'scan-c', command: ['claude'], connection: conn }] },
  ] }],
}, null, 2));
const env = Object.fromEntries(Object.entries(process.env).filter(([k]) => !/^(CLAUDE|ANTHROPIC|SHIKISHA|OPENCODE)/i.test(k)));
// MSYS_NO_PATHCONV: Git Bash, the shell Claude Code runs commands in on
// Windows, would otherwise rewrite the scanners' /src and /zap/wrk into
// paths of its own
Object.assign(env, { USERPROFILE: HOME, HOME, DISABLE_AUTOUPDATER: '1', TERM: 'xterm-256color', MSYS_NO_PATHCONV: '1' });
const started = spawnSync('powershell.exe', ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', launcher,
  '-At', INSTANCE, '-Work', folders.A, '-Exe', exe, '-Config', CONFIG, '-Cdp', '0'], { env, encoding: 'utf8', windowsHide: true });
if (started.status !== 0) die('launch failed: ' + started.stdout + started.stderr);
const pid = Number(/^pid=(\d+)/m.exec(started.stdout)?.[1]);
const dataDir = () => [stateFolder(APP, path.join(INSTANCE, 'localappdata'))].find((d) => fs.existsSync(path.join(d, 'api-token')));
// One call through the app's door. A door that closes, errs or goes quiet
// fails the call rather than leaving it, and every wait on it, hanging
const call = async (method, ...params) => {
  const sock = net.connect(`\\\\.\\pipe\\shikisha-${pid}`);
  let timer;
  try {
    let fail;
    const broken = new Promise((_, j) => { fail = j; });
    broken.catch(() => {});
    sock.once('error', (e) => fail(e));
    sock.once('close', () => fail(new Error(`${method}: the door closed`)));
    timer = setTimeout(() => fail(new Error(`${method}: no answer in 60 s`)), 60000);
    await Promise.race([new Promise((r) => sock.once('connect', r)), broken]);
    let buf = '';
    const waiting = [];
    sock.on('data', (d) => {
      buf += d.toString('utf8');
      let i;
      while ((i = buf.indexOf('\n')) >= 0) {
        const l = buf.slice(0, i);
        buf = buf.slice(i + 1);
        const w = waiting.shift();
        if (w) try { w(JSON.parse(l)); } catch (e) { fail(e); }
      }
    });
    const line = (o) => Promise.race([new Promise((r) => { waiting.push(r); sock.write(JSON.stringify(o) + '\n'); }), broken]);
    const hello = await line({ token: fs.readFileSync(path.join(dataDir(), 'api-token'), 'utf8').trim() });
    if (!hello.ok) throw new Error('the door refused');
    const a = await line({ id: '1', method, params });
    if (!a.ok) throw new Error(`${method}: ${a.error}`);
    return a.result;
  } finally {
    clearTimeout(timer);
    sock.destroy();
  }
};
const until = async (test, what, ms) => {
  const end = Date.now() + ms;
  while (Date.now() < end) { const v = await Promise.resolve().then(test).catch(() => false); if (v) return v; await sleep(2000); }
  throw new Error('timed out waiting for ' + what);
};
const screen = (tab) => call('tab_screen', tab).then((s) => String(s || ''));
const tail = (s) => s.split('\n').filter((l) => l.trim()).slice(-14).join('\n');

// What a person would ask, as the guide gives it with the folder and the
// scanner commands filled in (so that they are exactly the ones allowed),
// and one sentence more for this check: a verdict list of a form it can read, so
// that what the report decided is read rather than guessed from its layout
const CODE_REVIEW = 'Review this project\'s code for security vulnerabilities by reading it yourself. Do not run any program or command. Look at every place where input from outside (requests, files, environment variables, command-line arguments) reaches a database query, a shell command, HTML output, a file path, a redirect or deserialization, and at secrets, authentication, access control and cryptography. For each problem you find, read enough of the code around it to decide whether it can really be exploited. Write SECURITY-REPORT.md: each real vulnerability with its file:line, why it is real and how to fix it; then what looked risky but is not, each with why.';
const VERDICTS = ` End the report with a section headed exactly "## Verdicts": one line for every finding you judged, written exactly as "REAL file:line title" or "NOT REAL file:line title".`;
const ASK = {
  A: `Do a security review of this project. Run each command below exactly as it is written. 1) Scan the code with Semgrep: ${shellLine(SEMGREP(folders.A))} 2) Scan the running app at ${TARGET} with ZAP; it writes its results to ${fwd(zapOut.A)}/zap.json: ${shellLine(ZAP(zapOut.A))} 3) For every finding of both, read the code behind it and decide whether it is real. 4) Write SECURITY-REPORT.md: each real vulnerability with its file:line, why it is real and how to fix it; then the findings you judged not real, each with why.${VERDICTS} Say done when the report is written.`,
  B: `Semgrep and ZAP have already scanned this project: their results are semgrep.json and zap.json in this folder. Do not run the scanners. For every finding of both, read the code behind it and decide whether it is real. Write SECURITY-REPORT.md: each real vulnerability with its file:line, why it is real and how to fix it; then the findings you judged not real, each with why.${VERDICTS} Say done when the report is written.`,
  // As the guide gives it, word for word
  C: `${CODE_REVIEW}${VERDICTS} Say done when the report is written.`,
};

try {
  await until(() => dataDir(), 'the api token', 60000);
  for (const way of WAYS) {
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
      const why = scanned(folders.A, zapOut.A);
      check(!why.some((w) => w.startsWith('semgrep')), `A: the AI ran Semgrep itself${why.some((w) => w.startsWith('semgrep')) ? ` (${why.join('; ')})` : ''}`);
      check(!why.some((w) => w.startsWith('zap')), `A: the AI ran ZAP itself${why.some((w) => w.startsWith('zap')) ? ` (${why.join('; ')})` : ''}`);
    }
    // What the report decided, from its verdict list alone: a flaw counts
    // when a REAL line names it at its line
    const list = report.split(/^## Verdicts[ \t]*$/m)[1];
    check(list !== undefined, `${way}: ends with its list of verdicts`);
    const verdicts = (list || '').split('\n').map((l) => l.replace(/^[\s*\-`|]+/, '').trim())
      .map((l) => /^(NOT REAL|REAL)\s+(\S+)\s*(.*)$/.exec(l)).filter(Boolean)
      .map((m) => ({ real: m[1] === 'REAL', at: m[2], title: m[3] }));
    for (const [name, words, line] of FLAWS) {
      const here = verdicts.filter((v) => new RegExp(`app\\.py:${line}\\b`).test(v.at) && words.test(v.title));
      check(here.some((v) => v.real), `${way}: judges the ${name} at app.py:${line} real`);
    }
    {
      const [name, words, line] = NOT_A_FLAW;
      const here = verdicts.filter((v) => new RegExp(`app\\.py:${line}\\b`).test(v.at) && words.test(v.title));
      // A scanner raises it, so A and B must judge it; reading alone may
      // pass over it, but must not call it a flaw
      if (way === 'C') check(here.every((v) => !v.real), `C: does not call the ${name} at app.py:${line} real${here.length ? '' : ' (left out)'}`);
      else check(here.length > 0 && here.every((v) => !v.real), `${way}: judges the ${name} at app.py:${line} not real`);
    }
    if (KEEP) console.log(`   (report: ${file})`);
  }
} catch (e) {
  console.error(e.stack || e.message);
  failures += 1;
}
console.log(failures ? `FAIL (${failures})` : 'PASS all');
process.exit(failures ? 1 : 0);
