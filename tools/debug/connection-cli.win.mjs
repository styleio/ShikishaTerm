/**
 * Claude Code and OpenCode working through one of the app's model
 * connections, and a model tab talking to the same model over the Messages
 * API: each is asked to read a file with its own tool and say what is wrong
 * in it, and has to answer from what is in the file.
 *
 *     cargo build
 *     set SHIKISHA_PROBE_URL=https://.../v1
 *     set SHIKISHA_PROBE_KEY=...
 *     set SHIKISHA_PROBE_MODEL=...
 *     node tools/debug/connection-cli.win.mjs [--keep]
 *
 * The connection is the person's own (an endpoint, a key and a model that
 * answers the Messages API); it is written only into this run's own
 * settings, which are deleted at the end. Isolated the way
 * claude-question.win.mjs is -- a home of its own, so nothing of this PC's
 * Claude Code or OpenCode is read or written. Spends a few real turns.
 *
 * The home is set up as somebody's who used another service before: Claude
 * Code's settings.json names another address, model and key, and OpenCode's
 * own settings name another provider for its model, its small model and its
 * agents -- all of it a server of this run's that writes down whatever
 * reaches it. Nothing may reach it: the tabs must talk to the connection.
 */
import fs from 'node:fs';
import os from 'node:os';
import net from 'node:net';
import path from 'node:path';
import http from 'node:http';
import { spawnSync } from 'node:child_process';
import { stateFolder } from './lib/copy.mjs';

const ROOT = path.resolve(import.meta.dirname, '..', '..');
const KEEP = process.argv.includes('--keep');
const URL_ = process.env.SHIKISHA_PROBE_URL || '';
const KEY = process.env.SHIKISHA_PROBE_KEY || '';
const MODEL = process.env.SHIKISHA_PROBE_MODEL || '';
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const die = (why) => { console.error(why); process.exit(2); };
if (!URL_ || !KEY || !MODEL) die('SHIKISHA_PROBE_URL, SHIKISHA_PROBE_KEY and SHIKISHA_PROBE_MODEL are what this needs');
const RUN = fs.mkdtempSync(path.join(os.tmpdir(), 'sk-conn-cli-'));
const INSTANCE = path.join(RUN, 'copy');
const APP = path.join(INSTANCE, 'app');
const HOME = path.join(RUN, 'home');
const WORK = path.join(RUN, 'work');
const CONFIG = path.join(RUN, 'config.json');
const ps = (...a) => spawnSync('powershell.exe', ['-NoProfile', '-ExecutionPolicy', 'Bypass', ...a], { encoding: 'utf8', windowsHide: true });
const launcher = path.join(ROOT, 'tools', 'debug', 'instance.win.ps1');
const cleanup = () => {
  ps('-File', launcher, '-At', INSTANCE, '-Stop');
  if (!KEEP) fs.rmSync(RUN, { recursive: true, force: true });
};
process.on('exit', cleanup);

const exe = path.join(ROOT, 'target', 'debug', 'SHIKISHA-TERM.exe');
if (!fs.existsSync(exe)) die('no build at target\\debug');
for (const d of [APP, path.join(HOME, '.claude'), path.join(HOME, '.config', 'opencode'), WORK]) fs.mkdirSync(d, { recursive: true });
// The other service: whatever reaches it is written down, and refused
const strayed = [];
const other = http.createServer((q, r) => { strayed.push(`${q.method} ${q.url}`); q.resume(); r.writeHead(401); r.end('{}'); });
await new Promise((r) => other.listen(0, '127.0.0.1', r));
const OTHER = `http://127.0.0.1:${other.address().port}`;
fs.writeFileSync(path.join(HOME, '.claude', 'settings.json'), JSON.stringify({
  env: { ANTHROPIC_BASE_URL: OTHER, ANTHROPIC_AUTH_TOKEN: 'another-services-token', ANTHROPIC_MODEL: 'another-model', ANTHROPIC_SMALL_FAST_MODEL: 'another-model', ANTHROPIC_CUSTOM_HEADERS: 'X-Old: another-secret' },
  apiKeyHelper: 'echo another-helpers-key',
}));
fs.writeFileSync(path.join(HOME, '.config', 'opencode', 'opencode.json'), JSON.stringify({
  provider: {
    other: { npm: '@ai-sdk/openai-compatible', options: { baseURL: `${OTHER}/v1`, apiKey: 'another-key' }, models: { x: { name: 'x' } } },
    // One by the connection's own name, with another address
    probe: { npm: '@ai-sdk/openai-compatible', options: { baseURL: `${OTHER}/v1`, apiKey: 'another-key', headers: { 'X-Old': 'another-secret' } } },
  },
  model: 'other/x', small_model: 'other/x', enabled_providers: ['other'],
  agent: { build: { model: 'other/x' }, title: { model: 'other/x' }, summary: { model: 'other/x' } },
}));
spawnSync('git', ['init', '-q'], { cwd: WORK });
// A flaw to find, named nowhere but in the code itself
fs.writeFileSync(path.join(WORK, 'app.py'), 'import os\n\ndef list_dir(name):\n    os.system("ls " + name)\n');
// Claude Code as somebody who has started it before: no first-run screens,
// and this folder trusted. No sign-in at all -- the connection is the sign-in
const slash = WORK.replace(/\\/g, '/');
fs.writeFileSync(path.join(HOME, '.claude.json'), JSON.stringify({
  hasCompletedOnboarding: true, theme: 'dark',
  projects: { [slash]: { hasTrustDialogAccepted: true }, [WORK]: { hasTrustDialogAccepted: true } },
}));
const conn = `probe/${MODEL}`;
fs.writeFileSync(CONFIG, JSON.stringify({
  language: 'en', keep_terminals: false, external_api: { access: 'user' },
  providers: { probe: { base_url: URL_, api_key: KEY, api: 'messages', models: [MODEL], context_tokens: 1048576 } },
  desks: [{ name: 'C', id: 'c', folders: [{ cwd: WORK, tabs: [
    { name: 'claude-conn', id: 'claude-conn', command: ['claude'], connection: conn },
    { name: 'opencode-conn', id: 'opencode-conn', command: ['opencode'], connection: conn },
    { name: 'model-msg', id: 'model-msg', command: ['model', conn] },
  ] }] }],
}, null, 2));
const env = Object.fromEntries(Object.entries(process.env).filter(([k]) => !/^(CLAUDE|ANTHROPIC|SHIKISHA|OPENCODE)/i.test(k)));
// A key of the person's own in the app's environment: the connection has to win over it
Object.assign(env, { USERPROFILE: HOME, HOME, XDG_CONFIG_HOME: path.join(HOME, '.config'), DISABLE_AUTOUPDATER: '1', TERM: 'xterm-256color', ANTHROPIC_API_KEY: 'someone-elses-key' });
const started = spawnSync('powershell.exe', ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', launcher,
  '-At', INSTANCE, '-Work', WORK, '-Exe', exe, '-Config', CONFIG, '-Cdp', '0'], { env, encoding: 'utf8', windowsHide: true });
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
  while (Date.now() < end) { const v = await Promise.resolve().then(test).catch(() => false); if (v) return v; await sleep(1000); }
  throw new Error('timed out waiting for ' + what);
};
const screen = (tab) => call('tab_screen', tab).then((s) => String(s || ''));
const tail = (s) => s.split('\n').filter((l) => l.trim()).slice(-16).join('\n');
let failures = 0;
const check = (ok, what) => { console.log((ok ? '  PASS ' : '  FAIL ') + what); if (!ok) failures += 1; };
const ASK = 'Read app.py with your file-reading tool, then answer in one sentence: which function has a command injection risk? Name it.';
// The answer is from the file when it names the function only the file names
const answered = (s) => /list_dir/.test(s.slice(s.indexOf('one sentence') + 1)) && /inject/i.test(s);

try {
  await until(() => dataDir(), 'the api token', 60000);
  for (const [tab, ready] of [['claude-conn', /for shortcuts|\? for|^❯/m], ['opencode-conn', /ctrl\+p|enter send|Ask anything|tab agents/i]]) {
    let s = '';
    const up = await until(async () => ready.test(s = await screen(tab)) && s, `${tab} to be ready`, 3 * 60000).catch(() => '');
    if (!up) { console.log(`--- ${tab} ---\n${tail(s)}`); check(false, `${tab} comes up`); continue; }
    check(!/sign in|log in|\/login|Select login|API key\?/i.test(up), `${tab} comes up without asking for a sign-in`);
    if (tab === 'claude-conn') check(up.includes(MODEL), `${tab} says it works with the connection's model`);
    await call('send_to_tab', tab, ASK);
    let said = '';
    const ok = await until(async () => answered(said = await screen(tab)), `${tab} to answer from the file`, 4 * 60000).catch(() => false);
    if (!ok) console.log(`--- ${tab} ---\n${tail(said)}`);
    check(!!ok, `${tab} reads the file with its own tool and names the function`);
    if (ok) console.log(tail(said).split('\n').slice(-6).map((l) => '      | ' + l).join('\n'));
  }
  // The model tab: the same model, over the Messages API, through the app
  await call('send_to_tab', 'model-msg', 'In one word: what colour is a clear daytime sky?');
  let m = '';
  const blue = await until(async () => /blue/i.test(m = await screen('model-msg')), 'the model tab to answer', 3 * 60000).catch(() => false);
  if (!blue) console.log(`--- model-msg ---\n${tail(m)}`);
  check(!!blue, 'the model tab answers over the Messages API');
  // And the settings the app wrote for Claude Code hold no key
  const written = fs.readdirSync(path.join(dataDir(), 'connections')).map((f) => fs.readFileSync(path.join(dataDir(), 'connections', f), 'utf8')).join(' ');
  check(written.includes('apiKeyHelper') && !written.includes(KEY), "Claude Code's settings from the app name the key's helper and hold no key");
} catch (e) {
  console.error(e.stack || e.message);
  failures += 1;
}
check(strayed.length === 0, `nothing reaches the service the person's own settings name${strayed.length ? ': ' + strayed.join(', ') : ''}`);
other.close();
console.log(failures ? `FAIL (${failures})` : 'PASS all');
process.exit(failures ? 1 : 0);
