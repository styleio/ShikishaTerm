/**
 * The pictures of the security-scan guide (docs/SECURITY-SCANS*.md), taken
 * from the real screens of this checkout's build, in each language, by doing
 * what the guide says:
 *
 *   provider  -- Settings > AI agents > AI providers > + Add a connection,
 *                the Sakura AI Engine picked, the token pasted, Try the
 *                connection pressed
 *   saved     -- the settings page with the connection on its list, before
 *                its Save at the top right is pressed
 *   addtab    -- Ctrl+B t: Kind AI, Claude Code, the connection, Run without
 *                asking cleared
 *   review    -- the tab once it has read the code and written its report
 *                (the guide's "AI alone" prompt, sent to the real model)
 *
 *     cargo build
 *     set SHIKISHA_PROBE_KEY=<a Sakura AI Engine account token>
 *     node tools/debug/security-scan-shots.win.mjs [--lang=ja|en]
 *
 * Nothing secret is in a picture: the token is typed into a password field,
 * which shows dots, and is never written anywhere but the copy's own secrets
 * file, thrown away with the copy. The project the AI reads sits under
 * SHOTS_ROOT (default D:\sk-shot\security), so that the folder a picture shows
 * is nobody's. Claude Code runs with a home of its own there, as somebody who
 * has started it before, and can read and write that folder's files and
 * nothing else: every command is refused.
 */
import fs from 'node:fs';
import os from 'node:os';
import net from 'node:net';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { connectCdp } from './chrome.mjs';
import { stateFolder } from './lib/copy.mjs';

const ROOT = path.resolve(import.meta.dirname, '..', '..');
const KEY = process.env.SHIKISHA_PROBE_KEY || '';
const LANGS = (process.argv.find((a) => a.startsWith('--lang=')) || '--lang=ja,en').slice(7).split(',');
const SHOTS_ROOT = process.env.SHOTS_ROOT || 'D:\\sk-shot\\security';
const OUT = path.join(ROOT, 'docs', 'images', 'security-scans');
const MODEL = 'preview/GLM-5.3-Flash';
const CONNECTION = `sakura/${MODEL}`;
const exe = path.join(ROOT, 'target', 'debug', 'SHIKISHA-TERM.exe');
const launcher = path.join(ROOT, 'tools', 'debug', 'instance.win.ps1');
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const die = (why) => { console.error(why); process.exit(2); };
if (!KEY) die('SHIKISHA_PROBE_KEY (a Sakura AI Engine account token) is what this needs');
if (!fs.existsSync(exe)) die('no build at target\\debug');
fs.mkdirSync(OUT, { recursive: true });

// The guide's prompt for the AI alone, word for word, and the line the
// Japanese page adds
const REVIEW = 'Review this project\'s code for security vulnerabilities by reading it yourself. Do not run any program or command. Look at every place where input from outside (requests, files, environment variables, command-line arguments) reaches a database query, a shell command, HTML output, a file path, a redirect or deserialization, and at secrets, authentication, access control and cryptography. For each problem you find, read enough of the code around it to decide whether it can really be exploited. Write SECURITY-REPORT.md: each real vulnerability with its file:line, why it is real and how to fix it; then what looked risky but is not, each with why.';
const IN_JAPANESE = ' Write the report in Japanese.';

// A small shop's back end with the flaws a review should find
const APP_PY = `import hashlib
import sqlite3
import subprocess
from flask import Flask, request

app = Flask(__name__)
db = sqlite3.connect("shop.db", check_same_thread=False)


@app.route("/search")
def search():
    word = request.args.get("q", "")
    return "<h1>Results for " + word + "</h1>"


@app.route("/order")
def order():
    number = request.args.get("id", "")
    rows = db.execute("select item, total from orders where id = '" + number + "'").fetchall()
    return str(rows)


@app.route("/label")
def label():
    code = request.args.get("code", "")
    out = subprocess.run("print-label " + code, shell=True, capture_output=True, text=True)
    return out.stdout


@app.route("/about")
def about():
    body = "<p>About this shop.</p>"
    return body, 200, {"ETag": hashlib.md5(body.encode()).hexdigest()}
`;

const forward = (p) => p.replace(/\\/g, '/');
const under = (dir) => `/${forward(dir).replace(/^([A-Za-z]):/, (_, d) => `/${d.toLowerCase()}`)}/**`;
const save = async (cdp, name, lang, clip) => {
  const r = await cdp.send('Page.captureScreenshot', { format: 'webp', quality: 82, ...(clip ? { clip: { ...clip, scale: 1 }, captureBeyondViewport: true } : {}) });
  const file = path.join(OUT, `${name}.${lang}.webp`);
  fs.writeFileSync(file, Buffer.from(r.data, 'base64'));
  console.log(`  ${path.relative(ROOT, file)}`);
};

// What a run in progress has to undo; set while one is
let putAway = null;

async function take(lang) {
  console.log(`${lang}:`);
  const at = fs.mkdtempSync(path.join(os.tmpdir(), 'sk-shots-'));
  const work = path.join(SHOTS_ROOT, 'shop-app');
  const home = path.join(SHOTS_ROOT, 'home');
  for (const d of [work, home]) fs.rmSync(d, { recursive: true, force: true });
  fs.mkdirSync(path.join(work, '.claude'), { recursive: true });
  fs.mkdirSync(path.join(home, '.claude'), { recursive: true });
  // The window's WebView2 does not start under a home without these
  for (const d of ['Local', 'Roaming']) fs.mkdirSync(path.join(home, 'AppData', d), { recursive: true });
  fs.writeFileSync(path.join(work, 'app.py'), APP_PY);
  fs.writeFileSync(path.join(work, '.claude', 'settings.json'), JSON.stringify({
    permissions: { allow: ['Read', 'Edit', 'Write', 'Grep', 'Glob'].map((t) => `${t}(${under(work)})`), deny: ['Bash'] },
  }, null, 2));
  spawnSync('git', ['init', '-q'], { cwd: work });
  const trusted = { [forward(work)]: { hasTrustDialogAccepted: true }, [work]: { hasTrustDialogAccepted: true } };
  fs.writeFileSync(path.join(home, '.claude.json'), JSON.stringify({ hasCompletedOnboarding: true, theme: 'dark', projects: trusted }));
  const config = path.join(at, 'config.json');
  fs.writeFileSync(config, JSON.stringify({
    language: lang, keep_terminals: false,
    desks: [{ name: 'Shop', id: 'shop', folders: [{ name: 'shop-app', cwd: work, tabs: [{ name: 'terminal', id: 'terminal', command: 'cmd.exe' }] }] }],
  }));
  const instance = path.join(at, 'copy');
  const env = Object.fromEntries(Object.entries(process.env).filter(([k]) => !/^(CLAUDE|ANTHROPIC|SHIKISHA|OPENCODE)/i.test(k)));
  Object.assign(env, { USERPROFILE: home, HOME: home, DISABLE_AUTOUPDATER: '1', WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=0' });
  const ps = (...a) => spawnSync('powershell.exe', ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', launcher, '-At', instance, ...a], { env, encoding: 'utf8', windowsHide: true, timeout: 120000 });
  const sockets = [];
  putAway = () => {
    putAway = null;
    for (const ws of sockets) try { ws.close(); } catch {}
    ps('-Stop');
    fs.rmSync(at, { recursive: true, force: true });
  };
  const started = ps('-Work', work, '-Exe', exe, '-Config', config, '-Cdp', '0');
  if (started.status !== 0) { putAway(); die('launch failed: ' + started.stdout + started.stderr); }
  const pid = Number(/^pid=(\d+)/m.exec(started.stdout)?.[1]);
  const app = path.join(instance, 'app');
  const local = path.join(instance, 'localappdata');
  const fail = (why) => { throw new Error(why); };
  try {
    const until = async (test, what, ms = 30000) => {
      const end = Date.now() + ms;
      while (Date.now() < end) { const v = await Promise.resolve().then(test).catch(() => false); if (v) return v; await sleep(300); }
      throw new Error('timed out waiting for ' + what);
    };
    const targets = async (name) => {
      const file = path.join(local, 'ShikishaTerm', 'webview2', name, 'EBWebView', 'DevToolsActivePort');
      const port = Number(fs.readFileSync(file, 'utf8').split(/\r?\n/)[0]);
      return (await (await fetch(`http://127.0.0.1:${port}/json/list`)).json()).filter((t) => t.type === 'page');
    };
    const attach = async (target) => { const c = await connectCdp(target, { timeout: 30000 }); sockets.push(c.ws); await c.send('Page.enable'); return c; };
    // The same size for every picture, and sharp on a high-resolution screen
    const size = (c, width, height) => c.send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 2, mobile: false });

    const board = await attach(await until(async () => (await targets('shell'))[0], 'the board', 60000).catch((e) => {
      const list = (d) => { try { return fs.readdirSync(d, { recursive: true }).filter((f) => /DevToolsActivePort$/.test(f)).join(', '); } catch (x) { return x.message; } };
      throw new Error(`${e.message} (DevTools ports under the copy: ${list(local)}; launcher said: ${started.stdout.replace(/token[^\n]*/gi, '')})`);
    }));
    await size(board, 1280, 760);
    await until(() => board.run('typeof S !== "undefined" && S.tabs?.some(t => t.id === "terminal") && !!document.querySelector("#strip .snew")'), 'the board drawn');

    // 1. The connection
    await board.run('openSettings("ai"); true');
    const settingsPage = async (test) => attach(await until(async () => (await targets(path.join('profiles', 'default'))).find((t) => test.test(t.url)), 'the settings page'));
    let cfg = await settingsPage(/section=ai/);
    await size(cfg, 1100, 1500);
    await until(() => cfg.run('!!document.querySelector("#ai-providers button")'), 'the AI providers card');
    await cfg.run(`[...document.querySelectorAll("#ai-providers button")].find(b => b.textContent === T["settings.providers.add"]).click(); true`);
    await until(() => cfg.run('!!document.querySelector(".modal .mbody select")'), 'the connection dialog');
    await cfg.run(`(() => {
      const s = document.querySelector(".modal .mbody select");
      s.value = [...s.options].find(o => o.textContent === "さくらのAI Engine").value;
      s.dispatchEvent(new Event("change"));
      const k = document.querySelector(".modal input[type=password]");
      k.value = ${JSON.stringify(KEY)};
      k.dispatchEvent(new Event("input"));
      return true;
    })()`);
    await cfg.run(`[...document.querySelectorAll(".modal button")].find(b => b.textContent === T["settings.providers.probe"]).click(); true`);
    await until(() => cfg.run('document.querySelector(".modal .mbody").textContent.includes(T["settings.providers.probe.proposal"])'), 'Try the connection to answer', 90000);
    // The token: dots, and nothing of it in the page's text
    if (!(await cfg.run(`document.querySelector(".modal input[type=password]").type === "password" && !document.body.innerText.includes(${JSON.stringify(KEY.slice(-12))})`))) fail('the token would be in the picture');
    const box = await cfg.run(`(() => { const r = [...document.querySelectorAll(".modal")].pop().firstElementChild.getBoundingClientRect(); return {x: r.x, y: r.y, width: r.width, height: r.height}; })()`);
    await save(cfg, 'provider', lang, box);
    await cfg.run(`document.querySelector(".modal .mfoot .primary").click(); true`);
    await until(() => cfg.run('![...document.querySelectorAll(".modal")].some(m => m.offsetParent) && !!document.querySelector("#savebtn.dirty")'), 'the connection on the list, not yet saved').catch(async (e) => {
      throw new Error(e.message + ' ' + await cfg.run('JSON.stringify({modals: [...document.querySelectorAll(".modal")].map(m => m.innerText.slice(0, 200)), save: (b => b && {cls: b.className, shown: !!b.offsetParent, disabled: b.disabled})(document.getElementById("savebtn")), framed: framed && framed.kind, why: (document.querySelector(".modal .why") || {}).textContent})'));
    });
    await size(cfg, 1100, 700);
    await cfg.run('document.getElementById("ai-providers").scrollIntoView({block: "start"}); true');
    await sleep(500);
    await save(cfg, 'saved', lang);
    await cfg.run('document.getElementById("savebtn").click(); true');
    await until(() => cfg.run('snapshot() === savedSnapshot'), 'the settings saved');
    // Not waited on: it may ask, and the question is what is looked for then
    await cfg.send('Runtime.evaluate', { expression: 'closeSettings()', awaitPromise: false });
    await until(() => board.run('!S.settings_open'), 'the settings closed').catch(async (e) => {
      throw new Error(e.message + ' ' + await cfg.run('JSON.stringify([...document.querySelectorAll("dialog, .modal")].filter(d => d.open || d.offsetParent).map(d => d.innerText.slice(0, 200)))').catch(() => '(the page is gone)'));
    });

    // 2. The tab, as Ctrl+B t opens it
    await board.run('document.querySelector("#strip .snew").click(); true');
    cfg = await settingsPage(/addtab=/);
    await size(cfg, 900, 1100);
    await until(() => cfg.run('framed?.kind === "addtab" && !!document.querySelector("#floatbody select")'), 'the Add a tab dialog');
    const pick = (test, value) => cfg.run(`(() => {
      const s = [...document.querySelectorAll("#floatbody select")].find(s => [...s.options].some(o => o.value === ${JSON.stringify(test)}));
      if (!s) return false;
      s.value = ${JSON.stringify(value)};
      s.dispatchEvent(new Event("change"));
      return true;
    })()`);
    await until(() => pick('ai', 'ai'), 'the kind');
    await until(() => pick('cli:claude', 'cli:claude'), 'the AI');
    await until(() => pick(CONNECTION, CONNECTION), 'the connection');
    await cfg.run(`(() => {
      const box = [...document.querySelectorAll("#floatbody label")].find(l => l.textContent.includes(T["settings.tab.ai.autoapprove"]));
      const c = box && box.querySelector("input[type=checkbox]");
      if (c && c.checked) c.click();
      return true;
    })()`);
    if (!(await cfg.run('!/--dangerously-skip-permissions/.test(cmdToText(framed.t.command)) && framed.t.connection === ' + JSON.stringify(CONNECTION)))) fail('the tab is not what the guide says: ' + await cfg.run('JSON.stringify({c: framed.t.command, k: framed.t.connection})'));
    await sleep(500);
    const dialog = await cfg.run(`(() => { const r = document.getElementById("floatbox").getBoundingClientRect(); return {x: r.x, y: r.y, width: r.width, height: r.height}; })()`);
    await save(cfg, 'addtab', lang, dialog);
    await cfg.run('document.getElementById("floatadd").click(); true');
    await until(() => board.run('!S.settings_open && S.tabs.length === 2'), 'the tab on the board');
    // What the dialog chose is what was saved, the connection with it
    const savedTab = JSON.parse(fs.readFileSync(path.join(app, 'config', 'config.json'), 'utf8')).desks[0].folders[0].tabs.find((t) => t.id !== 'terminal');
    if (savedTab.connection !== CONNECTION) fail('the tab was saved without its connection: ' + JSON.stringify(savedTab));

    // 3. The review, by the real model
    const state = stateFolder(app, local);
    const call = async (method, ...params) => {
      const sock = net.connect(`\\\\.\\pipe\\shikisha-${pid}`);
      try {
        await new Promise((r, j) => { sock.once('connect', r); sock.once('error', j); });
        let buf = '';
        const lines = [];
        sock.on('data', (d) => { buf += d.toString('utf8'); let i; while ((i = buf.indexOf('\n')) >= 0) { lines.push(JSON.parse(buf.slice(0, i))); buf = buf.slice(i + 1); } });
        const line = async (o) => { const n = lines.length; sock.write(JSON.stringify(o) + '\n'); await until(() => lines.length > n, method, 60000); return lines[n]; };
        if (!(await line({ token: fs.readFileSync(path.join(state, 'api-token'), 'utf8').trim() })).ok) throw new Error('the door refused');
        const a = await line({ id: '1', method, params });
        if (!a.ok) throw new Error(`${method}: ${a.error}`);
        return a.result;
      } finally { sock.destroy(); }
    };
    const tab = await board.run('S.tabs.find(t => t.id !== "terminal").id');
    await until(async () => /^❯/m.test(String(await call('tab_screen', tab))), 'Claude Code to be ready', 3 * 60000);
    await call('send_to_tab', tab, REVIEW + (lang === 'ja' ? IN_JAPANESE : ''));
    const report = path.join(work, 'SECURITY-REPORT.md');
    await until(async () => {
      const now = String(await call('tab_screen', tab));
      // Claude Code's own one-time notice about its auto mode through a
      // gateway: the guide says to read it and press Enter
      if (/auto-mode-classifier-billing/.test(now) && /Enter to continue/.test(now)) { await call('send', tab, '\r'); return false; }
      if (!fs.existsSync(report)) return false;
      const st = String(await call('state', tab));
      return st === 'DONE' || st === 'IDLE';
    }, 'the report', 20 * 60000);
    // The note that asks for a star after a first answer is not what the
    // picture is of: put away as its own Close does
    if (await board.run('!!document.querySelector(".thanks")')) {
      await board.run('send({kind: "thanks", open: false}); true');
      await until(() => board.run('!document.querySelector(".thanks")'), 'the star note put away');
    }
    await sleep(1500);
    await save(board, 'review', lang);
    console.log(`  (report: ${fs.readFileSync(report, 'utf8').length} characters)`);
  } finally {
    putAway?.();
  }
}

// One run at a time: the pictures show the same folders, and a second run
// would empty them under the first one's AI. The lock is a port on this PC's
// loopback, picked from SHOTS_ROOT: taking it is one step the system does for
// one process only, and it is let go of however the run ends, so there is no
// lock left behind to clear and no race in clearing one
const lockPort = 20000 + [...path.resolve(SHOTS_ROOT).toLowerCase()].reduce((h, c) => (h * 31 + c.charCodeAt(0)) >>> 0, 7) % 20000;
const lock = net.createServer();
await new Promise((ok) => {
  lock.once('error', (e) => {
    console.error(e.code === 'EADDRINUSE'
      ? `another run is taking pictures in ${SHOTS_ROOT} (it holds 127.0.0.1:${lockPort})`
      : `cannot take the lock 127.0.0.1:${lockPort}: ${e.message}`);
    process.exit(1);
  });
  lock.listen({ port: lockPort, host: '127.0.0.1', exclusive: true }, ok);
});
lock.unref();
// Stopped from outside (Ctrl+C, the window closed), the copy, its CLI and
// its folders go as they do at the end of a run
for (const sig of ['SIGINT', 'SIGTERM', 'SIGHUP', 'SIGBREAK']) {
  process.on(sig, () => {
    try { putAway?.(); } catch {}
    process.exit(130);
  });
}

let code = 0;
try {
  for (const lang of LANGS) await take(lang);
  console.log('done');
} catch (e) {
  console.error(e.message);
  code = 1;
}
process.exit(code);
