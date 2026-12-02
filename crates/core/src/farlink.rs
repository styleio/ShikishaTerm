//! The bridge: this app's small helper on another machine, and the line to it.
//!
//! A tab on a server or a MicroVM runs its AI over there, where this app's
//! `shikisha` command and the pipe it talks through do not exist. So the AI
//! there could not report a task, ask its lead, or read its inbox. The bridge
//! (`shikisha-bridge`, one small program) closes that gap:
//!
//!   - **over there** it opens a socket the tabs' `shikisha` command connects
//!     to, exactly as it would to the pipe here, and carries each connection
//!     down one line to this app. The command is this crate's own `cli`, so it
//!     is the same command on both machines
//!   - **here** each connection that comes down the line is served by the same
//!     code as the pipe (`api::serve_elsewhere`): the same keys, the same
//!     queue, the same answers
//!   - it also does small jobs on its machine when asked ([`crate::farops`]),
//!     above all reading a conversation record there instead of fetching it a
//!     piece at a time with remote commands
//!
//! **The line is always made from here.** Over SSH it is a program run on the
//! connection the terminals already use; on a MicroVM it is a program started
//! the way terminals are, without a terminal. Nothing over there ever connects
//! to this PC, and nothing is opened to anyone else -- so a private MicroVM
//! works exactly like a public one.
//!
//! **It runs only while the line is up.** When this app lets go (it quits, the
//! machine is not in use any more) the bridge's input ends and it exits. It is
//! never left running, and nothing makes it start again by itself.
//!
//! **It is only there if the person said so.** Putting it on a machine is asked
//! first, per machine, and taking it off is one press (see [`install`] and
//! [`remove`], and the host's card in the settings). Nothing here puts it
//! anywhere on its own.
//!
//! The wire: one JSON object per line ([`Frame`]), both ways.

use std::collections::HashMap;
use std::io::{BufRead as _, BufReader, Read, Write};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// One thing said on the line
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Frame {
    /// The bridge is up, which version it is, and the jobs it holds (far-keep
    /// plan §3.1). An older bridge names no jobs; an older app ignores them
    Hello {
        version: String,
        rev: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        jobs: Vec<String>,
        /// The file name of the program it runs, which carries its build
        /// (`program_name`): the app can tell a resident process of an older
        /// build of the same version from its own
        #[serde(default, skip_serializing_if = "String::is_empty")]
        program: String,
        /// The machine ends an account's programs when the account logs
        /// out, and the resident process is not out of that reach: what it
        /// holds ends when the line that started it does (`fardaemon`,
        /// "outliving the login")
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        ends_at_logout: bool,
    },
    /// A `shikisha` command over there connected (`c` names the connection)
    Open { c: u64 },
    /// A line of one connection, either way
    Line { c: u64, l: String },
    /// One side of a connection is done with it
    Close { c: u64 },
    /// An operation this PC asks for ([`crate::farops`])
    Op { id: u64, op: String, p: Value },
    /// This PC is still there. Said every [`TICK`] while the line is up:
    /// on a MicroVM the program's input stays open after this PC is gone, so
    /// the end of the input cannot be the only sign
    Tick,
    /// This app is going: its line ends now. Said as it quits and as it lets
    /// go of a machine, because on a MicroVM the end of the input is never
    /// seen there, and until the silence runs out the bridge would carry the
    /// tabs' calls to an app that is gone. A bridge that does not know it
    /// goes by the silence, as before
    Bye,
    /// A message of one job, by the job's name (far-keep plan §3.1): a job
    /// added later speaks through this, both ways, and the line needs no new
    /// kind of frame for it. A job the other side does not hold ignores it
    Job {
        job: String,
        #[serde(default)]
        m: Value,
    },
    /// Its answer
    Re {
        id: u64,
        #[serde(default)]
        r: Value,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        e: Option<String>,
    },
}

impl Frame {
    fn line(&self) -> String {
        let mut s = serde_json::to_string(self).unwrap_or_default();
        s.push('\n');
        s
    }
}

/// How often this PC says it is still there
const TICK: Duration = Duration::from_secs(15);
/// How long the bridge may say nothing before it is asked whether it is
/// still there, and how long it is given to answer
const QUIET_IS_ASKED: Duration = Duration::from_secs(40);
const ANSWER_WITHIN: Duration = Duration::from_secs(20);
/// How often a line is looked at for having gone quiet
const WATCH_EVERY: Duration = Duration::from_secs(5);

/// The folder the bridge lives in on its machine, below the account's home.
/// Everything of it is here, so taking it off is one folder
pub const HOME_DIR: &str = ".local/share/shikisha/bridge";

// ── Over there ──────────────────────────────────────────────────────────────

/// The socket the tabs' `shikisha` command connects to, in the bridge's
/// `run` folder (see `fardaemon`). A tab of an older bridge has
/// `shikisha.sock` instead, served by that bridge for as long as it runs
pub const TABS_SOCK: &str = "tabs.sock";
/// The resident process's own socket there, beside the older bridge's
/// (`shikisha.sock`), which nothing of the resident process touches
pub const KEEP_SOCK: &str = "keep.sock";

/// A program started in a terminal a resident process holds (on another
/// machine, or this PC's own) is told where that resident process's tabs door
/// is and which file its key is in, rather than an app's pipe and a key: the
/// app it would have been told of may be gone, and the one there now has
/// another key. Point this program's API at them, before anything reads it.
/// Nothing changes for a program that was not told
///
/// # Safety
/// Sets environment variables: call first thing, on the only thread
pub unsafe fn adopt_resident_door() {
    let (Ok(door), Ok(key_file)) = (std::env::var(ENV_SOCK), std::env::var(ENV_KEY)) else { return };
    let door = door_told(door);
    let key = std::fs::read_to_string(&key_file).unwrap_or_default();
    // SAFETY: the caller promises nothing else runs yet
    unsafe {
        std::env::set_var(crate::api::ENV_PIPE, door);
        std::env::set_var(crate::api::ENV_TOKEN, key.trim());
    }
}

/// The `shikisha` command over there: this crate's own command, pointed at the
/// bridge's socket, with the tab's key read from the file the bridge was given
/// (`farops::put_key`). The tab says which file through its environment
pub fn far_cli(args: &[String]) -> i32 {
    // A hook of the AI's CLI that waits for its answer (`--hook line`): the
    // CLI is never left waiting, whatever happens, so it is answered before
    // anything here can fail
    let hook = args.first().map(String::as_str) == Some("--hook");
    let (Ok(sock), Ok(key_file)) = (std::env::var(ENV_SOCK), std::env::var(ENV_KEY)) else {
        if hook {
            println!("{{}}");
            return 0;
        }
        eprintln!("[shikisha] This command works in a SHIKISHA-TERM tab; this terminal was not opened by the app.");
        eprintln!("{}", crate::api::FILTERED_HINT);
        return 1;
    };
    let sock = door_told(sock);
    let key = std::fs::read_to_string(&key_file).unwrap_or_default();
    // SAFETY: set before anything else runs on this thread; the command is a
    // single-threaded program that has only just started
    unsafe {
        std::env::set_var(crate::api::ENV_PIPE, sock);
        std::env::set_var(crate::api::ENV_TOKEN, key.trim());
    }
    if hook {
        return far_hook(args.get(1).map(String::as_str).unwrap_or_default());
    }
    crate::cli::run(args)
}

/// How long a hook of the AI's CLI waits for the app, a little less than the
/// CLI waits for the hook (10 s), so the hook always answers first
const HOOK_WAIT: Duration = Duration::from_secs(8);

/// A hook of the AI's CLI on this machine that waits for the app's answer,
/// made as the tab whose terminal the CLI runs in -- the key in its
/// environment -- and printed as the CLI takes it. Anything that goes wrong
/// -- the app away, too slow, a hook it does not know -- answers `{}`, so a
/// turn is never held up by this machine. Reached as the tabs' command there
/// (`bin/shikisha`) with `--hook` and the hook's name -- on this machine
/// only: a tab on the PC runs the app's own program for its hooks
///
///   `line`  the Stop event on its input; the app's
///   `confer_stop` with the turn's last message decides whether the turn is
///   held for a line said to the chat (`{"decision":"block","reason":...}`)
///   `notice`  the start of a turn; what the app changed under the tab since
///   it last looked, as context for the turn (`crate::notice`)
fn far_hook(which: &str) -> i32 {
    let mut input = String::new();
    let _ = std::io::Read::read_to_string(&mut std::io::stdin(), &mut input);
    let event: Value = serde_json::from_str(&input).unwrap_or_default();
    if which == crate::agenthook::NOTICE_ARG {
        crate::notice::ask_and_print(event.get("hook_event_name").and_then(|e| e.as_str()).unwrap_or("UserPromptSubmit"));
        return 0;
    }
    let answer = match which {
        // A side thread's end is no line of the tab's
        "line" if crate::agenthook::of_a_side_thread(&event) => None,
        "line" => {
            let said = event.get("last_assistant_message").and_then(|m| m.as_str()).unwrap_or_default().to_string();
            // Which conversation ended (see `Tab::hears_from`)
            let from: Value = crate::agenthook::conversation_of(&event).map_or(Value::Null, Into::into);
            let list = crate::agenthook::list_for_reply(&event);
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(crate::api::ApiClient::from_env().and_then(|mut c| c.call("confer_stop", vec![said.into(), from, list])));
            });
            match rx.recv_timeout(HOOK_WAIT) {
                Ok(Ok(a)) if a["ok"] == json!(true) => a["result"]["hold"]
                    .as_str()
                    .filter(|r| !r.trim().is_empty())
                    .map(|reason| json!({ "decision": "block", "reason": reason })),
                _ => None,
            }
        }
        _ => None,
    };
    println!("{}", answer.unwrap_or_else(|| json!({})));
    0
}

/// The door a tab was told of ([`ENV_SOCK`]), as it is on the machine the
/// tab is on (see `fardaemon::door_here`). A pipe on Windows is this PC's
/// alone and is what it was told
fn door_told(told: String) -> String {
    match cfg!(unix) {
        true => crate::fardaemon::door_here(&told),
        false => told,
    }
}

/// Where the `shikisha` command over there finds the bridge, and its tab's key
pub const ENV_SOCK: &str = "SHIKISHA_BRIDGE_SOCK";
pub const ENV_KEY: &str = "SHIKISHA_KEY_FILE";
/// The program of the resident process that opened a terminal, which the
/// `shikisha` command in it runs (`shim`)
pub const ENV_PROGRAM: &str = "SHIKISHA_BRIDGE_PROGRAM";

// ── Here ────────────────────────────────────────────────────────────────────

/// The line to one machine's bridge
pub struct Link {
    out: Out,
    /// The socket itself, to be closed when the line is let go: other threads
    /// hold the link, so dropping it here would close nothing
    socket: Option<std::net::TcpStream>,
    /// The same for a line that is not a socket (the pipe to this PC's own
    /// resident process): what shuts it
    closer: Option<Box<dyn Fn() + Send + Sync>>,
    waiting: Mutex<HashMap<u64, Sender<Result<Value, String>>>>,
    /// The connections carried now. Shared so that a call waiting on one can
    /// see it is no longer here (see [`Link::carry`])
    conns: Mutex<HashMap<u64, Arc<Sender<Vec<u8>>>>>,
    next: AtomicU64,
    up: AtomicBool,
    /// The bridge's own version, once it has said hello
    pub version: Mutex<Option<String>>,
    /// The jobs it said it holds (far-keep plan §3.1): a job this app would
    /// ask for and the bridge does not name is not asked for
    pub jobs: Mutex<Vec<String>>,
    /// Who here hears each job's messages (see [`Frame::Job`])
    job_listeners: Mutex<HashMap<String, Sender<Value>>>,
    /// Its folder over there (`$HOME/.local/share/shikisha/bridge`)
    pub home: String,
    /// It said that what it holds ends when its account logs out
    pub ends_at_logout: AtomicBool,
    /// When it last said anything at all
    heard: Mutex<Instant>,
}

/// The most that waits to be said down one line. A line that has taken
/// nothing for this long is not a slow line
const OUT_MOST: usize = 64 * 1024 * 1024;

/// What is said down a line, put in order and written by a thread of the
/// line's own.
///
/// Written by whoever had something to say, a line that takes nothing --
/// its far end stopped, the network holding what is sent -- held them all:
/// the key just typed into a tab on that machine was written on the thread
/// that draws every tab, and the whole app stood still for one machine.
/// Here saying something is putting it in line, which never waits
struct Out {
    line: Mutex<Sender<Vec<u8>>>,
    /// How many bytes wait in line, not yet written
    waiting: Arc<std::sync::atomic::AtomicUsize>,
    /// The line would not take what was written: nothing more is said down it
    broken: Arc<AtomicBool>,
}

impl Out {
    fn over(mut to: Box<dyn Write + Send>) -> Self {
        let (line, said) = channel::<Vec<u8>>();
        let waiting = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let broken = Arc::new(AtomicBool::new(false));
        let (left, gone) = (Arc::clone(&waiting), Arc::clone(&broken));
        std::thread::spawn(move || {
            for bytes in said {
                let failed = to.write_all(&bytes).and_then(|()| to.flush()).is_err();
                left.fetch_sub(bytes.len(), Ordering::SeqCst);
                if failed {
                    gone.store(true, Ordering::SeqCst);
                    break;
                }
            }
        });
        Self { line: Mutex::new(line), waiting, broken }
    }

    /// Put `bytes` in line. `false` when the line is broken, or has left
    /// too much unwritten to be a line any more
    fn put(&self, bytes: Vec<u8>) -> bool {
        let n = bytes.len();
        if self.broken.load(Ordering::SeqCst) || self.waiting.fetch_add(n, Ordering::SeqCst) + n > OUT_MOST {
            if !self.broken.load(Ordering::SeqCst) {
                self.waiting.fetch_sub(n, Ordering::SeqCst);
            }
            return false;
        }
        let sent = self.line.lock().unwrap_or_else(|e| e.into_inner()).send(bytes).is_ok();
        if !sent {
            self.waiting.fetch_sub(n, Ordering::SeqCst);
        }
        sent
    }

    /// Wait, for at most `within`, until everything in line is written:
    /// for the last word said before a line is closed
    fn written(&self, within: Duration) {
        let until = Instant::now() + within;
        while self.waiting.load(Ordering::SeqCst) > 0 && !self.broken.load(Ordering::SeqCst) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Link {
    fn say(&self, f: &Frame) -> bool {
        let ok = self.out.put(f.line().into_bytes());
        // Not taken: the line is given up on, and closed -- left open, its
        // reader and its writer would stand for as long as the far end did
        if !ok {
            self.close();
        }
        ok
    }

    /// Say that this app is going, and wait a moment for it to be written:
    /// the line is closed right after, and closed first the word is lost
    fn say_going(&self) {
        self.say(&Frame::Bye);
        self.out.written(Duration::from_secs(2));
    }

    pub fn is_up(&self) -> bool {
        self.up.load(Ordering::SeqCst) && !self.out.broken.load(Ordering::SeqCst)
    }

    /// Whether the line is up -- and, when it is not, closed: asked by the
    /// thread that watches it. A line is found down by more roads than one
    /// (what was written to it failed, on the thread that writes; it left
    /// too much unwritten), and the one that finds it is not always one
    /// that can close it: left open, whoever reads it stood waiting on a
    /// line nothing would ever come down again
    fn still_up(&self) -> bool {
        let up = self.is_up();
        if !up {
            self.close();
        }
        up
    }

    /// Whether the bridge still answers: asked something it answers at
    /// once, and heard from -- with anything at all -- within `within`.
    ///
    /// A line can stay up with nobody answering on it: the connection is
    /// the server's own (SSH answers its keepalives), while the resident
    /// process behind it is stopped, or stuck. Every tab on that machine
    /// then showed a screen that no longer moved and took keys that went
    /// nowhere, for as long as the app ran, where a line seen to be dead
    /// is made again
    ///
    /// Asked on a thread of its own, and waited for here by the clock: a
    /// line that takes nothing either holds whoever writes to it, and the
    /// one that is to find the line dead must not be the one held
    fn answers(self: &Arc<Self>, within: Duration) -> bool {
        let asked = Instant::now();
        let asking = Arc::clone(self);
        std::thread::spawn(move || {
            let _ = asking.call("ping", Value::Null, within);
        });
        let heard = || self.heard.lock().is_ok_and(|heard| *heard >= asked);
        while asked.elapsed() < within && self.is_up() && !heard() {
            std::thread::sleep(Duration::from_millis(50));
        }
        heard()
    }

    /// Ask the bridge to do something over there, and wait for its answer
    pub fn call(&self, op: &str, p: Value, wait: Duration) -> Result<Value, String> {
        let _doing = crate::watchdog::doing("asking a resident process or a bridge");
        if !self.is_up() {
            return Err("the bridge is not connected".into());
        }
        let id = self.next.fetch_add(1, Ordering::SeqCst) + 1;
        let (tx, rx) = channel();
        self.waiting.lock().unwrap_or_else(|e| e.into_inner()).insert(id, tx);
        if !self.say(&Frame::Op { id, op: op.to_string(), p }) {
            self.waiting.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
            return Err("the bridge's line broke".into());
        }
        let got = rx.recv_timeout(wait).map_err(|_| format!("the bridge did not answer {op} in time"));
        self.waiting.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
        got?
    }

    /// Whether the bridge there holds `job` (it said so in its hello)
    pub fn holds(&self, job: &str) -> bool {
        self.jobs.lock().is_ok_and(|j| j.iter().any(|n| n == job))
    }

    /// Hear `job`'s messages from now on. One listener a job: a second takes
    /// the place of the first
    pub fn listen_job(&self, job: &str) -> Receiver<Value> {
        let (tx, rx) = channel();
        self.job_listeners.lock().unwrap_or_else(|e| e.into_inner()).insert(job.to_string(), tx);
        rx
    }

    /// Say something to `job` there. `false` when it could not be said
    pub fn to_job(&self, job: &str, m: Value) -> bool {
        self.out.put(Frame::Job { job: job.to_string(), m }.line().into_bytes())
    }

    /// Read what comes down the line, until it ends. One thread per link
    fn listen(self: &Arc<Self>, input: impl Read) {
        for line in BufReader::new(input).lines() {
            let Ok(line) = line else { break };
            *self.heard.lock().unwrap_or_else(|e| e.into_inner()) = Instant::now();
            let Ok(frame) = serde_json::from_str::<Frame>(&line) else { continue };
            match frame {
                Frame::Hello { version, jobs, program, ends_at_logout, .. } => {
                    self.ends_at_logout.store(ends_at_logout, Ordering::SeqCst);
                    // A resident process of another build of this version,
                    // still holding what it holds: it is used as it is, for
                    // the jobs it names, and said in the log
                    let mine = program_name(env!("CARGO_PKG_VERSION"));
                    if !program.is_empty() && program != mine {
                        crate::append_hook_log(&format!(
                            "bridge: the resident process there runs {program}, not {mine}; using it for the jobs it names ({})",
                            jobs.join(", ")
                        ));
                    }
                    *self.version.lock().unwrap_or_else(|e| e.into_inner()) = Some(version);
                    *self.jobs.lock().unwrap_or_else(|e| e.into_inner()) = jobs;
                    self.up.store(true, Ordering::SeqCst);
                }
                Frame::Open { c } => self.open(c),
                Frame::Line { c, l } => {
                    if let Some(tx) = self.conns.lock().unwrap_or_else(|e| e.into_inner()).get(&c) {
                        let mut bytes = l.into_bytes();
                        bytes.push(b'\n');
                        let _ = tx.send(bytes);
                    }
                }
                Frame::Close { c } => {
                    self.conns.lock().unwrap_or_else(|e| e.into_inner()).remove(&c);
                }
                Frame::Re { id, r, e } => {
                    if let Some(tx) = self.waiting.lock().unwrap_or_else(|e| e.into_inner()).remove(&id) {
                        let _ = tx.send(match e {
                            Some(e) => Err(e),
                            None => Ok(r),
                        });
                    }
                }
                // To whoever here listens for that job ([`Link::listen_job`])
                Frame::Job { job, m } => {
                    let mut to = self.job_listeners.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(tx) = to.get(&job)
                        && tx.send(m).is_err()
                    {
                        to.remove(&job);
                    }
                }
                Frame::Op { .. } | Frame::Tick | Frame::Bye => {}
            }
        }
        self.up.store(false, Ordering::SeqCst);
        // Whoever listens for a job hears the line end, and does not wait on
        // a line that is gone
        self.job_listeners.lock().unwrap_or_else(|e| e.into_inner()).clear();
        // Everybody still waiting is told, rather than left to time out
        for (_, tx) in self.waiting.lock().unwrap_or_else(|e| e.into_inner()).drain() {
            let _ = tx.send(Err("the bridge's line ended".into()));
        }
        self.conns.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }

    /// A `shikisha` command over there connected: served here like the pipe
    fn open(self: &Arc<Self>, c: u64) {
        let (reader, gone) = self.carry(c);
        let link = Arc::clone(self);
        std::thread::spawn(move || {
            let writer = Outgoing { link: Arc::clone(&link), c, held: Vec::new() };
            if !crate::api::serve_elsewhere(reader, writer, gone) {
                let _ = link.say(&Frame::Line {
                    c,
                    l: r#"{"ok":false,"error":"the app's external API is off"}"#.into(),
                });
            }
            let _ = link.say(&Frame::Close { c });
        });
    }

    /// Take on a connection: what it sends, and whether it has hung up. It is
    /// gone once it is no longer in `conns`, which is the word of the far end
    /// closing it and of the whole line ending alike.
    ///
    /// Every tab's `shikisha` comes this way, on this PC too (through the
    /// resident process that holds its terminal). On 2026-11-06 a call cut off
    /// by `timeout 40` went on being held here, so a review's answer went down
    /// a line nobody read and never reached the inbox
    fn carry(&self, c: u64) -> (Incoming, impl Fn() -> bool + use<>) {
        let (tx, rx) = channel::<Vec<u8>>();
        let tx = Arc::new(tx);
        let here = Arc::downgrade(&tx);
        self.conns.lock().unwrap_or_else(|e| e.into_inner()).insert(c, tx);
        (Incoming { rx, held: Vec::new(), at: 0 }, move || here.strong_count() == 0)
    }
}

/// What a connection over there sent, read as a stream
struct Incoming {
    rx: Receiver<Vec<u8>>,
    held: Vec<u8>,
    at: usize,
}

impl Read for Incoming {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.at >= self.held.len() {
            match self.rx.recv() {
                Ok(b) => {
                    self.held = b;
                    self.at = 0;
                }
                Err(_) => return Ok(0),
            }
        }
        let n = buf.len().min(self.held.len() - self.at);
        buf[..n].copy_from_slice(&self.held[self.at..self.at + n]);
        self.at += n;
        Ok(n)
    }
}

/// What is said back to that connection, sent a line at a time
struct Outgoing {
    link: Arc<Link>,
    c: u64,
    held: Vec<u8>,
}

impl Write for Outgoing {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.held.extend_from_slice(buf);
        while let Some(i) = self.held.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.held.drain(..=i).collect();
            let l = String::from_utf8_lossy(&line[..line.len() - 1]).to_string();
            if !self.link.say(&Frame::Line { c: self.c, l }) {
                return Err(std::io::Error::other("the bridge's line broke"));
            }
        }
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Every line to a bridge this app holds, by the machine it goes to
/// (`Elsewhere::machine_key`)
fn links() -> &'static Mutex<HashMap<String, Arc<Link>>> {
    static L: OnceLock<Mutex<HashMap<String, Arc<Link>>>> = OnceLock::new();
    L.get_or_init(Default::default)
}

/// The line to a machine's bridge, when it is up
pub fn link(at: &crate::elsewhere::Elsewhere) -> Option<Arc<Link>> {
    links().lock().ok()?.get(&at.machine_key()).filter(|l| l.is_up()).cloned()
}

pub fn is_up(at: &crate::elsewhere::Elsewhere) -> bool {
    link(at).is_some()
}

/// Ask a machine's bridge to do something, if its line is up
pub fn call(at: &crate::elsewhere::Elsewhere, op: &str, p: Value) -> Result<Value, String> {
    link(at)
        .ok_or_else(|| "the bridge is not connected".to_string())?
        .call(op, p, Duration::from_secs(60))
}

/// How many times the bridge is put there and started before it is left to
/// the next round
const BRING_UP_TRIES: u32 = 3;

/// Put this build of the bridge on a machine if it is not there, and start
/// it. Agreed to for this machine's entry: a machine of it without this build
/// gets it now, as the person said.
///
/// What was found there is not taken as settled (far-keep plan §4.5): between
/// looking and starting, another app of another build may have cleared this
/// build away, as nothing ran it. A start that fails is tried again from the
/// look, a few times
fn bring_up(at: &crate::elsewhere::Elsewhere) -> Result<()> {
    let mut tried = 0;
    loop {
        tried += 1;
        let done = (|| -> Result<()> {
            if installed(at)? != Installed::Current {
                install(at)?;
            }
            connect(at).map(drop)
        })();
        match done {
            Ok(()) => return Ok(()),
            Err(e) if tried >= BRING_UP_TRIES => return Err(e),
            Err(e) => {
                crate::append_hook_log(&format!("bridge: {} did not start ({e:#}); trying again", at.address()));
                std::thread::sleep(Duration::from_secs(u64::from(tried)));
            }
        }
    }
}

/// Start a machine's bridge over the line this app already has to it, and
/// keep it. Blocks until it has said hello (or not); call from a thread
pub fn connect(at: &crate::elsewhere::Elsewhere) -> Result<Arc<Link>> {
    if let Some(l) = link(at) {
        return Ok(l);
    }
    let home = far_home(at)?;
    let program = format!("{home}/{}", program_name(env!("CARGO_PKG_VERSION")));
    let stream = match at {
        crate::elsewhere::Elsewhere::Ssh(spec) => {
            crate::ssh::pipe(spec, &format!("exec {} serve", crate::ssh::sh_quote(&program)))?
        }
        crate::elsewhere::Elsewhere::Cloud(host) => crate::e2b::pipe(host, &program, &["serve".to_string()])?,
    };
    let input = stream.try_clone()?;
    let socket = stream.try_clone().ok();
    let link = link_over(&at.machine_key(), &at.address(), Box::new(stream), input, socket, None, home)?;
    hear_missed(at, &link);
    // Said once for each machine while the app runs: the AIs left running
    // there will not outlive this line, and what makes them
    if link.ends_at_logout.load(Ordering::SeqCst) {
        static TOLD: Mutex<Vec<String>> = Mutex::new(Vec::new());
        let mut told = TOLD.lock().unwrap_or_else(|e| e.into_inner());
        if !told.contains(&at.machine_key()) {
            told.push(at.machine_key());
            crate::append_hook_log(&format!("bridge: {} ends an account's programs at logout; what is left running there will not outlive the line", at.address()));
            crate::caps::tell(crate::i18n::tp("msg.bridge.ends_at_logout", &[("host", &at.address())]));
        }
    }
    Ok(link)
}

/// Make a line to a resident process out of what carries it, wait for it to
/// name itself, and keep it under `key`: the one way a line is made, whether
/// over SSH, to a MicroVM, or through the pipe to this PC's own resident
/// process (local-keeper plan §2)
pub(crate) fn link_over(
    key: &str,
    address: &str,
    out: Box<dyn Write + Send>,
    input: impl Read + Send + 'static,
    socket: Option<std::net::TcpStream>,
    closer: Option<Box<dyn Fn() + Send + Sync>>,
    home: String,
) -> Result<Arc<Link>> {
    let link = Arc::new(Link {
        out: Out::over(out),
        socket,
        closer,
        waiting: Mutex::default(),
        conns: Mutex::default(),
        next: AtomicU64::new(0),
        up: AtomicBool::new(false),
        version: Mutex::new(None),
        jobs: Mutex::new(Vec::new()),
        job_listeners: Mutex::default(),
        home,
        ends_at_logout: AtomicBool::new(false),
        heard: Mutex::new(Instant::now()),
    });
    {
        let l = Arc::clone(&link);
        std::thread::Builder::new()
            .name(format!("bridge {address}"))
            .spawn(move || l.listen(input))?;
    }
    // Said until the line goes down; the bridge exits once it stops hearing it
    {
        let l = Arc::clone(&link);
        std::thread::Builder::new().name(format!("bridge tick {address}")).spawn(move || {
            loop {
                std::thread::sleep(TICK);
                if !l.is_up() || !l.say(&Frame::Tick) {
                    break;
                }
            }
        })?;
    }
    // Watched by a thread that says nothing itself (the one above can be
    // held by a line that takes nothing): a line gone quiet is asked whether
    // anybody is still there, and one nobody answers on is let go of
    {
        let l = Arc::clone(&link);
        let l_address = address.to_string();
        std::thread::Builder::new().name(format!("bridge watch {address}")).spawn(move || {
            let address = l_address;
            let mut looked = Instant::now();
            loop {
                std::thread::sleep(WATCH_EVERY);
                if !l.still_up() {
                    break;
                }
                // Not judged on a round this PC did not run through (it
                // slept): the answer may be waiting to be read
                let slept = looked.elapsed();
                looked = Instant::now();
                let quiet = l.heard.lock().map(|h| h.elapsed()).unwrap_or_default();
                if quiet < QUIET_IS_ASKED || slept > WATCH_EVERY * 3 {
                    continue;
                }
                let asked = Instant::now();
                if !l.answers(ANSWER_WITHIN) && asked.elapsed() < ANSWER_WITHIN * 2 && l.is_up() {
                    crate::append_hook_log(&format!(
                        "bridge: the line to {address} is up and nothing answers on it; let go of, to be made again"
                    ));
                    l.close();
                    break;
                }
                looked = Instant::now();
            }
        })?;
    }
    let end = Instant::now() + Duration::from_secs(20);
    while !link.is_up() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(100));
    }
    if !link.is_up() {
        bail!("the bridge on {address} did not start");
    }
    links()
        .lock()
        .map_err(|_| anyhow!("bridge"))?
        .insert(key.to_string(), Arc::clone(&link));
    crate::append_hook_log(&format!("bridge: connected to {address}"));
    Ok(link)
}

/// The line kept under `key`, when it is up. For the line to this PC's own
/// resident process, which is no `Elsewhere` (`crate::localkeep`)
pub(crate) fn link_by_key(key: &str) -> Option<Arc<Link>> {
    links().lock().ok()?.get(key).filter(|l| l.is_up()).cloned()
}

/// Let go of the line kept under `key`, saying this app is going
pub(crate) fn let_go_key(key: &str) {
    if let Some(l) = links().lock().ok().and_then(|mut m| m.remove(key)) {
        l.say_going();
        l.close();
    }
}

impl Link {
    /// Shut the line: whoever reads it sees its end
    fn close(&self) {
        self.up.store(false, Ordering::SeqCst);
        if let Some(s) = &self.socket {
            let _ = s.shutdown(std::net::Shutdown::Both);
        }
        if let Some(c) = &self.closer {
            c();
        }
    }
}

/// Let go of every machine's bridge, as the app quits: each is told this app
/// is going, so what its tabs ask from now on is answered at once that the PC
/// is away, rather than carried to an app that is gone
pub fn disconnect_all() {
    let all: Vec<(String, Arc<Link>)> = links().lock().map(|mut m| m.drain().collect()).unwrap_or_default();
    // All told first, then each given its moment: with many machines the
    // moments are one between them
    all.iter().for_each(|(_, l)| {
        l.say(&Frame::Bye);
    });
    let until = Instant::now() + Duration::from_secs(2);
    for (key, l) in all {
        l.out.written(until.saturating_duration_since(Instant::now()));
        l.close();
        crate::append_hook_log(&format!("bridge: let go of {key} on the way out"));
    }
}

// ── What did not get through while the app was away ──────────────────────

/// The calls each machine's tabs made while this app was away (far-keep plan
/// §4.6), as the bridge there last said: by machine, with the name the
/// person knows the machine by
static MISSED: Mutex<std::collections::BTreeMap<String, (String, crate::farmissed::Book)>> =
    Mutex::new(std::collections::BTreeMap::new());

/// Words for the person, from the lines' own threads, for the loop to show
static SAID: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// The tabs the person asked, from the settings, to see the conversation of
/// (far-keep plan §4.6): by the name each tab's key file has
static CONVO_WANTED: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Ask the board to show a tab's conversation
pub fn want_convo(tab_key: &str) {
    if let Ok(mut w) = CONVO_WANTED.lock() {
        w.push(tab_key.to_string());
    }
}

/// The tabs asked for, taken once
pub fn take_convo_wanted() -> Vec<String> {
    CONVO_WANTED.lock().map(|mut w| std::mem::take(&mut *w)).unwrap_or_default()
}

/// What the bridges have to tell the person, taken once
pub fn take_said() -> Vec<String> {
    SAID.lock().map(|mut s| std::mem::take(&mut *s)).unwrap_or_default()
}

/// Every machine's calls that did not get through, as last heard: the machine
/// (`Elsewhere::machine_key`), its name, and the calls
pub fn missed() -> Vec<(String, String, crate::farmissed::Book)> {
    MISSED
        .lock()
        .map(|m| m.iter().filter(|(_, (_, b))| !b.calls.is_empty() || b.dropped > 0).map(|(k, (n, b))| (k.clone(), n.clone(), b.clone())).collect())
        .unwrap_or_default()
}

/// Listen for what a machine's bridge says of the calls its tabs made while
/// this app was away, and ask for them now: the person is told how many once
/// the line is up, and they stay listed until the person has looked
fn hear_missed(at: &crate::elsewhere::Elsewhere, link: &Arc<Link>) {
    if !link.holds("tabs") {
        return;
    }
    let from = link.listen_job("tabs");
    let (key, name) = (at.machine_key(), at.address());
    std::thread::spawn(move || {
        // How many the person has been told of: the bridge says again when
        // one is written down while this app is connected (a call cut as an
        // earlier line of this app went), and only a larger count is news
        let mut told = 0;
        for m in from {
            if m["did"] != "missed" {
                continue;
            }
            let Ok(book) = serde_json::from_value::<crate::farmissed::Book>(m["book"].clone()) else { continue };
            let n = book.calls.len() as u64 + book.dropped;
            if n > told {
                told = n;
                crate::append_hook_log(&format!("bridge: {n} call(s) from {name}'s tabs did not get through while this app was away"));
                if let Ok(mut s) = SAID.lock() {
                    s.push(crate::i18n::tp("msg.bridge.missed", &[("host", &name), ("n", &n.to_string())]));
                }
            }
            if let Ok(mut all) = MISSED.lock() {
                all.insert(key.clone(), (name.clone(), book));
            }
        }
    });
    link.to_job("tabs", json!({ "do": "missed" }));
}

/// Strike out the calls the person looked at on a machine (`None`: all of
/// them). Said to the bridge there, which answers with what is left
pub fn seen_missed(machine: &str, calls: Option<Vec<crate::farmissed::Missed>>) -> Result<(), String> {
    let link = links()
        .lock()
        .ok()
        .and_then(|m| m.get(machine).cloned())
        .filter(|l| l.is_up())
        .ok_or_else(|| "the bridge is not connected".to_string())?;
    let said = match calls {
        Some(c) => json!({ "do": "seen", "calls": c }),
        None => json!({ "do": "seen" }),
    };
    if link.to_job("tabs", said) { Ok(()) } else { Err("the bridge's line is down".into()) }
}

/// Let go of a machine's bridge: it is told this app is going, its input
/// ends, and the door exits over there
pub fn disconnect(at: &crate::elsewhere::Elsewhere) {
    if let Some(l) = links().lock().ok().and_then(|mut m| m.remove(&at.machine_key())) {
        l.say_going();
        // Closing the socket ends the program's input over there, and it exits
        l.close();
        crate::append_hook_log(&format!("bridge: let go of {}", at.address()));
    }
}

/// The bridge's file name for one version. A new version is a new file beside
/// the old, so one being replaced is never the one running.
///
/// With a piece of the hash of the bridges this copy of the app carries: two
/// builds of one version are two programs (far-keep plan §4.5), and a machine
/// holding the older of them has to be given the newer, not told it has it
pub fn program_name(version: &str) -> String {
    match bundled_stamp() {
        Some(stamp) => format!("shikisha-bridge-{version}-{stamp}"),
        None => format!("shikisha-bridge-{version}"),
    }
}

/// The hash of every bridge this copy carries, by name and content, cut to a
/// dozen hex digits: the same for every machine, whatever its processor, so
/// the name is known before the machine is asked what it is
fn bundled_stamp() -> Option<String> {
    use sha2::Digest as _;
    static STAMP: OnceLock<Option<String>> = OnceLock::new();
    STAMP
        .get_or_init(|| {
            let dir = bridge_dirs(&crate::config::shipped_dir()).into_iter().find(|d| d.is_dir())?;
            let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(&dir)
                .ok()?
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("shikisha-bridge-")))
                .collect();
            if files.is_empty() {
                return None;
            }
            files.sort();
            let mut h = sha2::Sha256::new();
            for f in &files {
                h.update(f.file_name()?.to_string_lossy().as_bytes());
                h.update(std::fs::read(f).ok()?);
            }
            Some(h.finalize().iter().take(6).map(|b| format!("{b:02x}")).collect())
        })
        .clone()
}

/// Where the bridge lives on a machine, as an absolute path there
fn far_home(at: &crate::elsewhere::Elsewhere) -> Result<String> {
    static KNOWN: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    let known = KNOWN.get_or_init(Default::default);
    if let Some(h) = known.lock().ok().and_then(|m| m.get(&at.machine_key()).cloned()) {
        return Ok(h);
    }
    let ran = crate::elsewhere::exec(at, "printf %s \"$HOME\"", 30_000)?;
    let home = ran.out.trim();
    if home.is_empty() {
        bail!("the machine did not say where its home is");
    }
    let dir = format!("{home}/{HOME_DIR}");
    if let Ok(mut m) = known.lock() {
        m.insert(at.machine_key(), dir.clone());
    }
    Ok(dir)
}

// ── Putting it on, and taking it off ──────────────────────────────────────

/// What a machine has: which bridge, if any
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum Installed {
    /// None there
    No,
    /// This app's version
    Current,
    /// Another version (this app puts its own beside it when it connects)
    Other(String),
}

/// The bridge's program for a machine's processor, from the folder beside this
/// app's program. `uname -m` is what the machine said
pub fn bundled_for(machine: &str) -> Result<std::path::PathBuf> {
    let arch = match machine.trim() {
        "x86_64" | "amd64" => "x86_64",
        "aarch64" | "arm64" => "aarch64",
        other => bail!("there is no bridge for a {other} machine"),
    };
    let name = format!("shikisha-bridge-{arch}-linux");
    let places = bridge_dirs(&crate::config::shipped_dir());
    places
        .iter()
        .map(|d| d.join(&name))
        .find(|f| f.exists())
        .ok_or_else(|| {
            let looked: Vec<String> = places.iter().map(|d| d.join(&name).display().to_string()).collect();
            anyhow!("this copy of the app has no bridge for {arch} machines (looked for {})", looked.join(", "))
        })
}

/// Where a copy of the app keeps the bridges it puts on other machines: the
/// `bridge` folder beside its program (the Windows zip, the Linux tar and the
/// installer that unpacks it), and where the server version's package puts
/// them (far-keep plan §8)
fn bridge_dirs(beside: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut dirs = vec![beside.join("bridge")];
    if cfg!(target_os = "linux") {
        dirs.push(std::path::PathBuf::from("/usr/lib/shikisha/bridge"));
    }
    dirs
}

/// Whether a machine has the bridge, and which
pub fn installed(at: &crate::elsewhere::Elsewhere) -> Result<Installed> {
    let home = far_home(at)?;
    let ran = crate::elsewhere::exec(at, &format!("ls -1 {} 2>/dev/null", crate::ssh::sh_quote(&home)), 30_000)?;
    let mine = program_name(env!("CARGO_PKG_VERSION"));
    let found: Vec<&str> = ran.out.lines().map(str::trim).filter(|l| l.starts_with("shikisha-bridge-")).collect();
    Ok(if found.contains(&mine.as_str()) {
        Installed::Current
    } else if let Some(other) = found.first() {
        Installed::Other(other.trim_start_matches("shikisha-bridge-").to_string())
    } else {
        Installed::No
    })
}

/// Put the bridge on a machine. Only ever called because the person said so
/// (the settings, or the question asked where it is needed). The tabs'
/// command is written beside it. Of the other builds there, only those
/// nothing runs are cleared away (`clear_old_builds`): a resident process of
/// one may still be running, holding what it holds, and a door an older app
/// opens runs one by its name
pub fn install(at: &crate::elsewhere::Elsewhere) -> Result<()> {
    let home = far_home(at)?;
    let machine = crate::elsewhere::exec(at, "uname -m", 30_000)?.out;
    let from = bundled_for(&machine)?;
    let program = format!("{home}/{}", program_name(env!("CARGO_PKG_VERSION")));
    let q = |s: &str| crate::ssh::sh_quote(s);
    crate::elsewhere::exec(at, &format!("mkdir -p {}/bin && chmod 700 {}", q(&home), q(&home)), 30_000)?;
    // Whether it fits is asked before it is sent, and again if sending
    // fails: a disk that fills part way through says only that the write
    // failed, and "not enough room" is the one thing the person can act on
    let needs = std::fs::metadata(&from).map(|m| m.len()).unwrap_or(0);
    let no_room = || -> Option<anyhow::Error> {
        let said = crate::elsewhere::exec(at, &format!("df -Pk {}", q(&home)), 30_000).ok()?;
        let free = free_bytes(&said.out)?;
        (free < needs.saturating_add(ROOM_TO_SPARE)).then(|| {
            anyhow!(crate::i18n::tp(
                "err.bridge.no_room",
                &[
                    ("host", &at.address()),
                    ("folder", &home),
                    ("needs", &(needs.saturating_add(ROOM_TO_SPARE) / 1_048_576 + 1).to_string()),
                    ("free", &(free / 1_048_576).to_string()),
                ],
            ))
        })
    };
    if let Some(e) = no_room() {
        return Err(e);
    }
    let part = format!("{program}.part");
    if let Err(e) = crate::elsewhere::files(
        at,
        crate::ssh::FileJob::Put { from, to: part.clone(), overwrite: true },
        10 * 60_000,
    ) {
        return Err(no_room().unwrap_or(e));
    }
    let shim = shim(&home, &program);
    let bin = format!("{home}/bin/shikisha");
    let ran = crate::elsewhere::exec(
        at,
        &format!(
            "chmod 700 {part} && mv -f {part} {prog} && printf %s {shim} > {bin} && chmod 700 {bin} \
             && {prog} --version",
            part = q(&part),
            prog = q(&program),
            shim = q(&shim),
            bin = q(&bin),
        ),
        60_000,
    )?;
    if !ran.out.contains(env!("CARGO_PKG_VERSION")) {
        bail!(not_run(&at.address(), &home, ran.code, ran.err.trim()));
    }
    clear_old_builds(at, &home, &program);
    crate::append_hook_log(&format!("bridge: installed on {}", at.address()));
    Ok(())
}

/// Room left over after the bridge is written: what it keeps beside itself
/// (its key, its socket, what it holds for tabs) is small, and a disk left
/// with nothing fails the next thing anybody does there
const ROOM_TO_SPARE: u64 = 8 * 1_048_576;

/// How much room `df -Pk` says is left where it was asked about, in bytes.
/// The last line's fourth column, in kilobytes -- the same on every `df`
/// asked for the portable form
fn free_bytes(df: &str) -> Option<u64> {
    let last = df.lines().rev().find(|l| !l.trim().is_empty())?;
    let kb: u64 = last.split_whitespace().nth(3)?.parse().ok()?;
    Some(kb.saturating_mul(1024))
}

/// Why the bridge, written to the machine, did not answer with its version.
///
/// A shell that is refused the running of a file ends with 126, in whatever
/// language it then says so: the folder is on a disk mounted so that nothing
/// on it may be run (`noexec`, usual for a home on a hardened or shared
/// server). That is said as what it is -- it is the machine's setting, the
/// same answer would come every time, and "it did not run" would send the
/// person looking at the bridge. Anything else is said in the machine's own
/// words
fn not_run(host: &str, folder: &str, code: i32, said: &str) -> String {
    match code {
        126 => crate::i18n::tp("err.bridge.noexec", &[("host", host), ("folder", folder)]),
        _ => crate::i18n::tp("err.bridge.did_not_run", &[("host", host), ("said", said)]),
    }
}

/// The tabs' command, `bin/shikisha`: the bridge's own, under the name the
/// tabs call. Every build writes the same script, so a tab of an older
/// resident process that calls it after a newer build was put there still
/// reaches a program (far-keep plan §4.5): the resident process's own, which
/// it puts in the environment of the terminals it opens; else the build put
/// there last; else any build there. What the command then says goes to the
/// socket in the tab's environment in the API's own lines, which no build
/// changes
fn shim(home: &str, program: &str) -> String {
    let q = crate::ssh::sh_quote;
    format!(
        "#!/bin/sh\n\
         for p in \"${ENV_PROGRAM}\" {program} {home}/shikisha-bridge-*; do\n\
         \x20 case \"$p\" in ''|*.part) continue ;; esac\n\
         \x20 [ -x \"$p\" ] && exec \"$p\" cli \"$@\"\n\
         done\n\
         echo 'shikisha: the SHIKISHA bridge program is not on this machine; connect SHIKISHA-TERM to it again' >&2\n\
         exit 127\n",
        program = q(program),
        home = q(home),
    )
}

/// Delete the other builds on a machine that nothing runs any more (far-keep
/// plan §4.5): each resident process and door holds a shared lock on its
/// build's mark while it runs, and a build is deleted only while its mark
/// can be locked whole, without waiting -- and with the lock held, so none
/// starts in between. A build with no mark is older than the marks and is
/// left where it is. A machine without `flock` keeps them all
fn clear_old_builds(at: &crate::elsewhere::Elsewhere, home: &str, keep: &str) {
    let q = |s: &str| crate::ssh::sh_quote(s);
    let name = keep.rsplit('/').next().unwrap_or(keep);
    let script = format!(
        "command -v flock >/dev/null || exit 0; cd {home} || exit 0; \
         for f in shikisha-bridge-*; do case \"$f\" in {name}|*.part) continue;; esac; \
         [ -e \".$f.lock\" ] || continue; \
         flock -n -x \".$f.lock\" -c \"rm -f -- '$f' '.$f.lock'\" && echo \"cleared $f\"; done",
        home = q(home),
        name = name,
    );
    match crate::elsewhere::exec(at, &script, 60_000) {
        Ok(ran) => {
            for line in ran.out.lines().filter(|l| l.starts_with("cleared ")) {
                crate::append_hook_log(&format!("bridge: {} on {}", line, at.address()));
            }
        }
        Err(e) => crate::append_hook_log(&format!("bridge: old builds on {} were not cleared: {e:#}", at.address())),
    }
}

/// Take the bridge off a machine: its line is let go, and its folder -- the
/// program, the tabs' command, the keys -- is deleted
pub fn remove(at: &crate::elsewhere::Elsewhere) -> Result<()> {
    // Not from under another app: the folder, its sockets and its key are
    // every app's on that machine, and one app's "no" is not theirs
    // Not connected from here -- this app let go of it first, as it does the
    // moment the person withdraws their yes -- while a resident process is
    // there: it may be holding only this app's own (the AIs left running, the
    // codes of those that ended), or another app's line. Only it can say
    // which, so it is asked over a line of this removal's own
    let held_before = link(at).is_some();
    let link = match link(at) {
        Some(l) => Some(l),
        None => {
            let home = far_home(at)?;
            // Known by its key, which is there for as long as a resident
            // process is (it is written as one becomes resident and taken
            // away as it goes) -- in the one folder there used to be, or in
            // a machine's own (`fardaemon::own_run`). Not by its door: a
            // home too deep for a door's name has the door somewhere else
            // (`keepipe::door`), and looked for where it is not, a resident
            // process other apps were using was taken for nobody and ended
            let home = crate::ssh::sh_quote(&home);
            let ran = crate::elsewhere::exec(
                at,
                &format!("for k in {home}/run/keep.key {home}/run-*/keep.key; do test -f \"$k\" && echo held; done"),
                30_000,
            )?;
            match ran.out.contains("held") {
                false => None,
                true => Some(connect(at).context("the bridge there could not be asked whether another app uses it")?),
            }
        }
    };
    // Nothing is ended or deleted on a guess: a bridge that cannot say how
    // many apps it has -- no answer, an answer not read, a build too old to
    // be asked -- may be holding another's, and the removal waits
    let others = match &link {
        None => 0,
        Some(l) => {
            let asked = l.jobs.lock().is_ok_and(|j| j.iter().any(|n| n == "host"))
                .then(|| l.call("host_lines", json!({}), Duration::from_secs(20)).ok())
                .flatten()
                .and_then(|v| v.get("lines").and_then(|n| n.as_u64()));
            match asked {
                Some(n) => n.saturating_sub(1),
                None => {
                    if !held_before {
                        disconnect(at);
                    }
                    bail!(crate::i18n::tp("err.bridge.unasked", &[("host", &at.address())]));
                }
            }
        }
    };
    if others > 0 {
        // The line made only to ask goes again: it is not this app wanting the machine
        if !held_before {
            disconnect(at);
        }
        bail!(crate::i18n::tp("err.bridge.in_use", &[("host", &at.address()), ("n", &others.to_string())]));
    }
    // What it holds ends with it (far-keep plan §7.7): the person was told
    // how many AIs run there before they took it off
    crate::farterm::end_all(&crate::farterm::Place::Far(at.clone()));
    disconnect(at);
    let home = far_home(at)?;
    if !home.ends_with(HOME_DIR) {
        bail!("refusing to delete {home}");
    }
    // A resident process this app had no line to -- one holding AIs while the
    // app was away -- is told to end too (it ends its terminals' programs
    // first), and the folder goes only once it is seen gone: one that does
    // not go leaves the removal undone, to be tried again
    let daemon = crate::ssh::sh_quote(&format!("{home}/shikisha-bridge-[^ ]* daemon"));
    let ran = crate::elsewhere::exec(at, &removal_script(&daemon, &crate::ssh::sh_quote(&home)), 60_000)?;
    if ran.out.contains("still-running") {
        bail!("the bridge's resident process on {} did not end; its folder is left, to be taken off again", at.address());
    }
    // A key still there after this machine's resident process is gone is
    // another machine's: one that has the same home folder (a home kept on
    // a file server) and a resident process of its own, whose program and
    // doors are in this folder too -- in a folder of its own, or, started
    // by an earlier build, in the one folder there used to be. The folder
    // is not deleted from under it
    if ran.out.lines().next() == Some("shared") {
        let keys: Vec<&str> = ran.out.lines().skip(1).collect();
        bail!(crate::i18n::tp("err.bridge.shared", &[("host", &at.address()), ("files", &keys.join(", "))]));
    }
    // Its terminals went with it: none is to be gone back to
    crate::farterm::forget_machine(&crate::farterm::Place::Far(at.clone()));
    crate::append_hook_log(&format!("bridge: removed from {}", at.address()));
    Ok(())
}

/// The line that ends the bridge's resident process on a machine and takes
/// its folder away. `daemon` is what the resident process's command line
/// matches and `home` its folder, both already quoted for a shell.
///
/// Says `still-running` when the process did not end, and `shared` with
/// the key files found, one a line, when a key is still there once it has:
/// each is a resident process of another machine that has this home folder
/// too. Each key is looked for by itself -- asked of `ls` together, one
/// that is not there made the whole asking fail, and the folder was deleted
/// from under the machine whose key was there
fn removal_script(daemon: &str, home: &str) -> String {
    format!(
        "pkill -TERM -f {daemon} 2>/dev/null; i=0; \
         while pgrep -f {daemon} >/dev/null && [ $i -lt 20 ]; do sleep 0.5; i=$((i+1)); done; \
         if pgrep -f {daemon} >/dev/null; then echo still-running; else \
         kept=0; for k in {home}/run/keep.key {home}/run-*/keep.key; do \
         if test -f \"$k\"; then test $kept = 0 && echo shared; kept=1; echo \"$k\"; fi; done; \
         test $kept = 0 && rm -rf {home}; fi; true"
    )
}

/// What a tab over there needs in its environment for `shikisha` to reach this
/// app through the bridge: the command on its PATH, the bridge's socket, and
/// where its key is. Written as a line typed before the tab's program starts
/// (the environment of a login over SSH is the server's to decide)
pub fn tab_env(home: &str, tab: &str) -> Vec<(String, String)> {
    vec![
        ("PATH".into(), format!("{home}/bin:$PATH")),
        (ENV_SOCK.into(), format!("{home}/run/{}", TABS_SOCK)),
        (ENV_KEY.into(), format!("{home}/keys/{}", key_name(tab))),
    ]
}

/// The file a tab's key is kept in over there: its name in letters any file
/// system and any shell take as they are, and a short hash of the whole name so
/// two tabs whose names differ only in other letters do not share one
pub fn key_name(tab: &str) -> String {
    let plain: String = tab
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .take(40)
        .collect();
    let mut h: u32 = 0x811c_9dc5;
    for b in tab.as_bytes() {
        h ^= u32::from(*b);
        h = h.wrapping_mul(0x0100_0193);
    }
    format!("{}-{h:08x}", plain.trim_start_matches('_'))
}

/// Hand a tab's key to the bridge on its machine, for its `shikisha` command
pub fn give_key(at: &crate::elsewhere::Elsewhere, tab: &str, key: &str) -> Result<(), String> {
    call(at, "put_key", json!({"tab": key_name(tab), "key": key})).map(|_| ())
}

// ── Keeping the lines ─────────────────────────────────────────────────────

/// The machines the person agreed to, as last read from the settings
static AGREED: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// The machines this app keeps lines to, by machine, with the name of the
/// settings entry each is of: how the settings find a machine entry's lines
/// (a MicroVM entry has one machine a worktree)
static WANTED: Mutex<Vec<(String, String, crate::elsewhere::Elsewhere)>> = Mutex::new(Vec::new());

/// The machines of a settings entry this app has a line to now
pub fn up_for(host: &str) -> Vec<crate::elsewhere::Elsewhere> {
    WANTED
        .lock()
        .map(|w| w.iter().filter(|(_, h, _)| h == host).map(|(_, _, at)| at.clone()).collect::<Vec<_>>())
        .unwrap_or_default()
        .into_iter()
        .filter(is_up)
        .collect()
}

/// The settings entry a machine is of, as this app last knew it
pub fn host_of(machine: &str) -> Option<String> {
    WANTED.lock().ok().and_then(|w| w.iter().find(|(k, _, _)| k == machine).map(|(_, h, _)| h.clone()))
}

/// Whether the person agreed to the bridge on the machine this entry names
pub fn agreed(host: &str) -> bool {
    AGREED.lock().is_ok_and(|a| a.iter().any(|h| h == host))
}

/// A machine this app wants a line to right now: a tab on it runs an AI, the
/// person agreed to the bridge there, and (a MicroVM) it is awake anyway
pub struct Want {
    pub at: crate::elsewhere::Elsewhere,
    /// Its entry's name in the settings
    pub host: String,
    /// The keys of its tabs, by the name each tab's key file has
    pub keys: Vec<(String, String)>,
}

/// Holds the lines the app wants and lets go of the rest. Everything that
/// touches the network is done on a thread; the loop only asks, a few times a
/// minute, what should be up
#[derive(Default)]
pub struct Keeper {
    busy: Arc<Mutex<std::collections::HashSet<String>>>,
    given: Arc<Mutex<std::collections::HashSet<String>>>,
    tried: HashMap<String, Instant>,
    held: HashMap<String, crate::elsewhere::Elsewhere>,
    agreed: Option<Vec<String>>,
    /// Machines already looked over for a bridge nobody agreed to (this run)
    swept: std::collections::HashSet<String>,
    /// Machines the person took the bridge off whose folder is not deleted
    /// yet, by machine, with the entry's name: tried again until it is
    unremoved: Arc<Mutex<HashMap<String, (String, crate::elsewhere::Elsewhere)>>>,
    /// When each of those was last tried
    remove_tried: HashMap<String, Instant>,
}

/// How long after a failed try a machine is tried again
const RETRY: Duration = Duration::from_secs(60);

impl Keeper {
    pub fn tend(&mut self, wanted: Vec<Want>) {
        let now = Instant::now();
        if let Ok(mut w) = WANTED.lock() {
            *w = wanted.iter().map(|w| (w.at.machine_key(), w.host.clone(), w.at.clone())).collect();
        }
        self.retry_removals(now);
        let keys: std::collections::HashSet<String> = wanted.iter().map(|w| w.at.machine_key()).collect();
        // Nothing on it wants the line any more: let go, and the bridge there exits
        let gone: Vec<String> = self.held.keys().filter(|k| !keys.contains(*k)).cloned().collect();
        for k in gone {
            if let Some(at) = self.held.remove(&k) {
                disconnect(&at);
            }
            // Let go of, not failed: wanted again -- a tab waiting for its
            // line to open its terminal -- it is made again at once
            self.tried.remove(&k);
        }
        for w in wanted {
            let key = w.at.machine_key();
            if self.busy.lock().is_ok_and(|b| b.contains(&key)) {
                continue;
            }
            let up = is_up(&w.at);
            // A line that is not up is a bridge that may have started over in
            // a folder made again -- taken off and put back, or deleted by
            // someone over there -- with none of the keys it was given. Every
            // key goes again then; over a line that stayed up, only new ones
            let fresh: Vec<(String, String)> = if up {
                let given = self.given.lock().unwrap_or_else(|e| e.into_inner());
                w.keys.iter().filter(|(t, k)| !given.contains(&format!("{key}|{t}|{k}"))).cloned().collect()
            } else {
                w.keys.clone()
            };
            if up && fresh.is_empty() {
                continue;
            }
            if !up && self.tried.get(&key).is_some_and(|t| now.duration_since(*t) < RETRY) {
                continue;
            }
            self.tried.insert(key.clone(), now);
            self.held.insert(key.clone(), w.at.clone());
            if let Ok(mut b) = self.busy.lock() {
                b.insert(key.clone());
            }
            let (busy, given) = (Arc::clone(&self.busy), Arc::clone(&self.given));
            let _ = std::thread::Builder::new().name(format!("bridge keep {}", w.at.address())).spawn(move || {
                let done = (|| -> Result<()> {
                    if !is_up(&w.at) {
                        bring_up(&w.at)?;
                    }
                    for (tab, k) in fresh {
                        give_key(&w.at, &tab, &k).map_err(|e| anyhow!(e))?;
                        if let Ok(mut g) = given.lock() {
                            g.insert(format!("{}|{tab}|{k}", w.at.machine_key()));
                        }
                    }
                    Ok(())
                })();
                if let Err(e) = done {
                    crate::append_hook_log(&format!("bridge: {} ({}): {e:#}", w.at.address(), w.host));
                }
                if let Ok(mut b) = busy.lock() {
                    b.remove(&w.at.machine_key());
                }
            });
        }
    }

    /// The folders the person asked to have deleted that could not be yet,
    /// tried again a minute apart until they are
    fn retry_removals(&mut self, now: Instant) {
        let due: Vec<(String, crate::elsewhere::Elsewhere)> = {
            let pending = self.unremoved.lock().unwrap_or_else(|e| e.into_inner());
            pending
                .iter()
                .filter(|(k, _)| self.remove_tried.get(*k).is_none_or(|t| now.duration_since(*t) >= RETRY))
                .map(|(k, (_, at))| (k.clone(), at.clone()))
                .collect()
        };
        for (key, at) in due {
            // Being put there or taken off right now: tried once that is done,
            // so two threads never work on one machine's folder at once
            if self.busy.lock().is_ok_and(|b| b.contains(&key)) {
                continue;
            }
            // A MicroVM is never woken to have its folder deleted: it is tried
            // while it is awake, which is when this app is using it
            if let crate::elsewhere::Elsewhere::Cloud(h) = &at
                && !h.instance.as_deref().is_some_and(crate::e2b::awake)
            {
                continue;
            }
            self.remove_tried.insert(key.clone(), now);
            self.take_off(key, at);
        }
    }

    /// Delete the bridge's folder on a machine, on a thread. Until it is gone
    /// the machine stays on the list to try again, and the keys it was given
    /// are forgotten -- a bridge put back there starts with none
    fn take_off(&self, key: String, at: crate::elsewhere::Elsewhere) {
        if let Ok(mut g) = self.given.lock() {
            g.retain(|k| !k.starts_with(&format!("{key}|")));
        }
        if let Ok(mut b) = self.busy.lock() {
            b.insert(key.clone());
        }
        let (busy, unremoved) = (Arc::clone(&self.busy), Arc::clone(&self.unremoved));
        let _ = std::thread::Builder::new().name("bridge remove".into()).spawn(move || {
            // Agreed to again since it was asked for: it stays
            if !unremoved.lock().is_ok_and(|u| u.get(&key).is_some_and(|(name, _)| !agreed(name))) {
                if let Ok(mut b) = busy.lock() {
                    b.remove(&key);
                }
                return;
            }
            match remove(&at) {
                Ok(()) => {
                    if let Ok(mut u) = unremoved.lock() {
                        u.remove(&key);
                    }
                }
                Err(e) => crate::append_hook_log(&format!("bridge: taking it off {} failed, trying again in a minute: {e:#}", at.address())),
            }
            if let Ok(mut b) = busy.lock() {
                b.remove(&key);
            }
        });
    }

    /// Machines this app is using anyway whose entry the person has not agreed
    /// to (any more): a bridge left there -- unticked while the machine was
    /// paused, or before this app last started -- is taken off. Looked at once
    /// per machine per run, and never by waking anything. A machine that could
    /// not be looked at, or whose folder could not be deleted, joins the ones
    /// tried again every minute
    pub fn sweep(&mut self, awake_not_agreed: Vec<(String, crate::elsewhere::Elsewhere)>) {
        for (name, at) in awake_not_agreed {
            let key = at.machine_key();
            // Being put there or taken off right now: looked at once that is
            // done, never at the same time
            if self.swept.contains(&key) || self.busy.lock().is_ok_and(|b| b.contains(&key)) {
                continue;
            }
            self.swept.insert(key.clone());
            if let Ok(mut b) = self.busy.lock() {
                b.insert(key.clone());
            }
            let (busy, unremoved) = (Arc::clone(&self.busy), Arc::clone(&self.unremoved));
            let _ = std::thread::Builder::new().name("bridge sweep".into()).spawn(move || {
                // Agreed to again while this was on its way: it stays, and
                // nothing is left behind to take it off later
                let still_off = || !agreed(&name);
                let later = |why: String| {
                    crate::append_hook_log(&format!("bridge: {why}, trying again in a minute"));
                    if let Ok(mut u) = unremoved.lock()
                        && still_off()
                    {
                        u.insert(at.machine_key(), (name.clone(), at.clone()));
                    }
                };
                match installed(&at) {
                    Ok(Installed::No) => {}
                    Ok(_) if still_off() => {
                        if let Err(e) = remove(&at) {
                            later(format!("taking it off {} failed: {e:#}", at.address()));
                        }
                    }
                    Ok(_) => {}
                    Err(e) => later(format!("could not look at {}: {e:#}", at.address())),
                }
                if let Ok(mut b) = busy.lock() {
                    b.remove(&key);
                }
            });
        }
    }

    /// The machines the person agreed to, as the settings say now. One taken
    /// off the list has the bridge taken off it, wherever this app can reach
    /// without waking anything: servers, and MicroVMs that are awake
    pub fn agreed_now(&mut self, agreed: &[String], hosts: &[crate::config::HostSpec], awake: &[crate::elsewhere::Elsewhere]) {
        if let Ok(mut a) = AGREED.lock() {
            *a = agreed.to_vec();
        }
        // Agreed to again before its folder could be deleted: it stays
        if let Ok(mut u) = self.unremoved.lock() {
            u.retain(|_, (name, _)| !agreed.contains(name));
        }
        let before = self.agreed.replace(agreed.to_vec());
        let Some(before) = before else { return };
        for name in before.iter().filter(|b| !agreed.contains(b)) {
            let mut targets: Vec<crate::elsewhere::Elsewhere> = awake
                .iter()
                .filter(|at| matches!(at, crate::elsewhere::Elsewhere::Cloud(h) if &h.name == name))
                .cloned()
                .collect();
            if let Some(h) = hosts.iter().find(|h| &h.name == name && !h.is_made())
                && let Ok(at) = crate::elsewhere::Elsewhere::of(h)
            {
                targets.push(at);
            }
            for at in targets {
                let key = at.machine_key();
                self.held.remove(&key);
                if let Ok(mut u) = self.unremoved.lock() {
                    u.insert(key.clone(), (name.clone(), at.clone()));
                }
                self.remove_tried.remove(&key);
            }
        }
        // Taken off at once -- or, on a machine the bridge is being put on at
        // this moment, as soon as that is done, never at the same time
        self.retry_removals(Instant::now());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Why the bridge could not be put on a machine is said as what the
    /// person can do about: no room, or a folder nothing may be run from
    #[test]
    fn a_bridge_that_cannot_be_installed_says_why() {
        // What `df -Pk` prints, on Linux and with a long device name that wraps nothing in -P
        let df = "Filesystem     1024-blocks      Used Available Capacity Mounted on
/dev/mapper/vg-home  51475068 51470000      5068     100% /home
";
        assert_eq!(free_bytes(df), Some(5068 * 1024));
        assert_eq!(free_bytes(""), None);
        assert_eq!(free_bytes("df: /nope: No such file or directory
"), None);
        // 126 is the shell refused the running of the file, whatever it then said
        let said = not_run("srv:22", "/home/ada/.shikisha", 126, "sh: 1: /home/ada/.shikisha/shikisha-bridge-1: Permission denied");
        assert!(said.contains("noexec") && said.contains("/home/ada/.shikisha") && said.contains("srv:22"), "{said}");
        let said = not_run("srv:22", "/home/ada/.shikisha", 126, "sh: 1: 許可がありません");
        assert!(said.contains("noexec"), "{said}");
        // Anything else is said in the machine's own words
        let said = not_run("srv:22", "/home/ada/.shikisha", 127, "error while loading shared libraries: libc.so.6");
        assert!(said.contains("libc.so.6") && !said.contains("noexec"), "{said}");
    }

    /// The tabs' command runs the build of the resident process that opened
    /// the tab; without one, the build put there last; without that, any
    /// build there; and with none, says so. Each made-up build here says its
    /// name and what it was asked
    #[cfg(unix)]
    #[test]
    fn the_tabs_command_finds_a_build_whichever_was_put_there_last() {
        use std::os::unix::fs::PermissionsExt as _;
        let home = std::env::temp_dir().join(format!("shikisha shim {}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join("bin")).unwrap();
        let build = |name: &str| {
            let p = home.join(name);
            std::fs::write(&p, format!("#!/bin/sh\necho {name} \"$@\"\n")).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o700)).unwrap();
            p
        };
        let (older, newer) = (build("shikisha-bridge-1-aaaa"), build("shikisha-bridge-2-bbbb"));
        build("shikisha-bridge-3-cccc.part");
        let bin = home.join("bin/shikisha");
        std::fs::write(&bin, shim(&home.to_string_lossy(), &newer.to_string_lossy())).unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o700)).unwrap();
        let run = |program: Option<&std::path::Path>| {
            let mut c = std::process::Command::new(&bin);
            c.args(["tab_list", "a b"]).env_remove(ENV_PROGRAM);
            if let Some(p) = program {
                c.env(ENV_PROGRAM, p);
            }
            let o = c.output().unwrap();
            (o.status.code(), String::from_utf8_lossy(&o.stdout).trim().to_string())
        };
        assert_eq!(run(Some(&older)), (Some(0), "shikisha-bridge-1-aaaa cli tab_list a b".to_string()));
        assert_eq!(run(None), (Some(0), "shikisha-bridge-2-bbbb cli tab_list a b".to_string()));
        std::fs::remove_file(&newer).unwrap();
        assert_eq!(run(Some(&newer)), (Some(0), "shikisha-bridge-1-aaaa cli tab_list a b".to_string()));
        std::fs::remove_file(&older).unwrap();
        assert_eq!(run(None).0, Some(127), "a build half put there is never run");
        let _ = std::fs::remove_dir_all(&home);
    }

    /// The bridges are looked for beside the program first, and on Linux also
    /// where the server version's package puts them
    #[test]
    fn the_bridges_are_looked_for_where_every_kind_of_install_puts_them() {
        let beside = std::path::Path::new("/opt/app");
        let dirs = bridge_dirs(beside);
        assert_eq!(dirs[0], beside.join("bridge"), "beside the program comes first");
        assert_eq!(
            dirs.iter().any(|d| d == std::path::Path::new("/usr/lib/shikisha/bridge")),
            cfg!(target_os = "linux"),
            "{dirs:?}"
        );
    }

    /// Taking the bridge off a machine leaves its folder when another
    /// machine that has the same home still has a resident process there,
    /// whichever folder that one keeps its key in
    #[cfg(unix)]
    #[test]
    fn a_folder_another_machine_still_uses_is_not_deleted() {
        let root = std::env::temp_dir().join(format!("sk-farlink-remove-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let run = |home: &std::path::Path| {
            // Written, as the real one is, so that it does not match the
            // line it is itself part of
            let script = removal_script("'no-such-shikisha-process-[^ ]* daemon'", &crate::ssh::sh_quote(&home.to_string_lossy()));
            let out = std::process::Command::new("sh").arg("-c").arg(&script).output().expect("sh");
            String::from_utf8_lossy(&out.stdout).to_string()
        };
        let made = |name: &str, keys: &[&str]| {
            let home = root.join(name);
            std::fs::create_dir_all(home.join("run-0123456789ab")).unwrap();
            std::fs::create_dir_all(home.join("run")).unwrap();
            for key in keys {
                std::fs::write(home.join(key), "k").unwrap();
            }
            home
        };
        // Nobody's key is there: the folder goes
        let alone = made("a home with a space", &[]);
        assert_eq!(run(&alone), "");
        assert!(!alone.exists(), "a folder nobody uses was left");
        // Another machine's key, in its own folder or in the one there used
        // to be: said, and the folder left
        for keys in [&["run-0123456789ab/keep.key"][..], &["run/keep.key"], &["run/keep.key", "run-0123456789ab/keep.key"]] {
            let shared = made("shared", keys);
            let said = run(&shared);
            assert!(said.starts_with("shared\n"), "{keys:?}: {said:?}");
            assert_eq!(said.lines().count(), 1 + keys.len(), "{said:?}");
            assert!(shared.join(keys[0]).exists(), "{keys:?}: the folder was deleted from under another machine");
            std::fs::remove_dir_all(&shared).unwrap();
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_frame_is_one_line_of_json() {
        for f in [
            Frame::Hello { version: "1".into(), rev: "x".into(), jobs: vec!["ops".into()], program: "shikisha-bridge-1-abc".into(), ends_at_logout: false },
            Frame::Open { c: 3 },
            Frame::Line { c: 3, l: "{\"id\":\"1\"}".into() },
            Frame::Close { c: 3 },
            Frame::Op { id: 9, op: "ping".into(), p: json!({}) },
            Frame::Tick,
            Frame::Re { id: 9, r: json!({"a": 1}), e: None },
            Frame::Re { id: 9, r: Value::Null, e: Some("no".into()) },
        ] {
            let line = f.line();
            assert!(line.ends_with('\n') && line.matches('\n').count() == 1, "{line}");
            assert_eq!(serde_json::from_str::<Frame>(line.trim()).unwrap(), f);
        }
    }

    #[test]
    fn a_program_for_every_machine_or_a_reason() {
        assert!(bundled_for("riscv64").unwrap_err().to_string().contains("riscv64"));
    }

    #[test]
    fn a_tab_over_there_finds_the_command_the_socket_and_its_key() {
        let env = tab_env("/home/u/.local/share/shikisha/bridge", "coder");
        assert_eq!(env[0], ("PATH".to_string(), "/home/u/.local/share/shikisha/bridge/bin:$PATH".to_string()));
        assert!(env.iter().any(|(k, v)| k == ENV_KEY && v.ends_with(&format!("/keys/{}", key_name("coder")))));
    }

    #[test]
    fn every_tab_name_gives_a_key_file_the_bridge_accepts() {
        let dir = std::path::Path::new("/h");
        for name in ["coder", "Claude 2", "レビュー", "../etc", "a/b", ".x", ""] {
            let k = key_name(name);
            assert!(crate::farops::key_file(dir, &k).is_some(), "{name} -> {k}");
        }
        assert_ne!(key_name("a b"), key_name("a_b"), "two names, two files");
    }

    /// A call waits on a connection without reading from it, so the far end
    /// closing it, or the whole line ending, is what it has to be told by
    #[test]
    fn a_connection_is_gone_when_its_far_end_closes_it_or_the_line_ends() {
        let (here, there) = crate::ssh::socket_pair().unwrap();
        let input = here.try_clone().unwrap();
        let link = Arc::new(Link {
            out: Out::over(Box::new(here)),
            socket: None,
            closer: None,
            waiting: Mutex::default(),
            conns: Mutex::default(),
            next: AtomicU64::new(0),
            up: AtomicBool::new(false),
            version: Mutex::new(None),
            jobs: Mutex::new(Vec::new()),
            job_listeners: Mutex::default(),
            home: String::new(),
            ends_at_logout: AtomicBool::new(false),
        heard: Mutex::new(Instant::now()),
        });
        let (mut reader, closed) = link.carry(1);
        let (_stays, line_ended) = link.carry(2);
        let (_other, another) = link.carry(3);
        let l = Arc::clone(&link);
        let listening = std::thread::spawn(move || l.listen(input));
        let wait_for = |what: &dyn Fn() -> bool| {
            let end = Instant::now() + Duration::from_secs(5);
            while !what() && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(10));
            }
            what()
        };

        // Still there, and what it says still arrives
        let mut far = there;
        far.write_all(Frame::Line { c: 1, l: "said".into() }.line().as_bytes()).unwrap();
        let mut got = [0u8; 5];
        reader.read_exact(&mut got).unwrap();
        assert_eq!(&got, b"said\n");
        assert!(!closed() && !line_ended() && !another());

        // Only the one it closed
        far.write_all(Frame::Close { c: 1 }.line().as_bytes()).unwrap();
        assert!(wait_for(&closed), "a closed connection still looks connected");
        assert!(!line_ended() && !another(), "a close reached another connection");

        // All of them, when the line goes
        drop(far);
        listening.join().unwrap();
        assert!(line_ended() && another(), "a connection outlived its line");
    }

    /// The line itself, both ends in this process: a connection over there is
    /// carried here and served; an operation is asked and answered
    #[test]
    fn a_call_goes_down_the_line_and_comes_back() {
        let (here, there) = crate::ssh::socket_pair().unwrap();
        let far_in = there.try_clone().unwrap();
        // Over there: answers operations the way the bridge does
        std::thread::spawn(move || {
            let mut out = there;
            let _ = out.write_all(Frame::Hello { version: "t".into(), rev: "t".into(), jobs: Vec::new(), program: String::new(), ends_at_logout: false }.line().as_bytes());
            for line in BufReader::new(far_in).lines() {
                let Ok(line) = line else { break };
                if let Ok(Frame::Op { id, op, p }) = serde_json::from_str::<Frame>(&line) {
                    let (r, e) = match crate::farops::run(&op, &p) {
                        Ok(r) => (r, None),
                        Err(e) => (Value::Null, Some(e)),
                    };
                    let _ = out.write_all(Frame::Re { id, r, e }.line().as_bytes());
                }
            }
        });
        let input = here.try_clone().unwrap();
        let link = Arc::new(Link {
            out: Out::over(Box::new(here)),
            socket: None,
            closer: None,
            waiting: Mutex::default(),
            conns: Mutex::default(),
            next: AtomicU64::new(0),
            up: AtomicBool::new(false),
            version: Mutex::new(None),
            jobs: Mutex::new(Vec::new()),
            job_listeners: Mutex::default(),
            home: String::new(),
            ends_at_logout: AtomicBool::new(false),
        heard: Mutex::new(Instant::now()),
        });
        let l = Arc::clone(&link);
        std::thread::spawn(move || l.listen(input));
        let end = Instant::now() + Duration::from_secs(5);
        while !link.is_up() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(link.is_up());
        assert_eq!(link.call("ping", Value::Null, Duration::from_secs(5)).unwrap()["version"], env!("CARGO_PKG_VERSION"));
        assert!(link.call("teleport", Value::Null, Duration::from_secs(5)).unwrap_err().contains("older version"));
        // It answers: asked whether it is still there, it is
        assert!(link.answers(Duration::from_secs(5)));
    }

    /// A line that is up with nobody answering on it is seen for what it is
    #[test]
    fn a_line_nothing_answers_on_is_not_taken_for_a_live_one() {
        let (here, there) = crate::ssh::socket_pair().unwrap();
        // Over there: names itself, and then takes everything and says nothing
        let far_in = there.try_clone().unwrap();
        std::thread::spawn(move || {
            let mut out = there;
            let _ = out.write_all(Frame::Hello { version: "t".into(), rev: "t".into(), jobs: Vec::new(), program: String::new(), ends_at_logout: false }.line().as_bytes());
            for _ in BufReader::new(far_in).lines() {}
        });
        let input = here.try_clone().unwrap();
        let link = Arc::new(Link {
            out: Out::over(Box::new(here)),
            socket: None,
            closer: None,
            waiting: Mutex::default(),
            conns: Mutex::default(),
            next: AtomicU64::new(0),
            up: AtomicBool::new(false),
            version: Mutex::new(None),
            jobs: Mutex::new(Vec::new()),
            job_listeners: Mutex::default(),
            home: String::new(),
            ends_at_logout: AtomicBool::new(false),
            heard: Mutex::new(Instant::now()),
        });
        let l = Arc::clone(&link);
        std::thread::spawn(move || l.listen(input));
        let end = Instant::now() + Duration::from_secs(5);
        while !link.is_up() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(link.is_up());
        let asked = Instant::now();
        assert!(!link.answers(Duration::from_millis(300)), "a line nothing answers on was taken for a live one");
        assert!(asked.elapsed() < Duration::from_secs(3));
        assert!(link.is_up(), "asking is not what lets go of it");

        // A line that does not even take what is written to it: whoever
        // asks is not held by the writing, and still says "nobody" in time
        struct Stuck(std::sync::mpsc::Receiver<()>);
        impl Write for Stuck {
            fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
                let _ = self.0.recv();
                Err(std::io::Error::other("closed"))
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let (let_go, held) = std::sync::mpsc::channel();
        let stuck = Arc::new(Link {
            out: Out::over(Box::new(Stuck(held))),
            socket: None,
            closer: None,
            waiting: Mutex::default(),
            conns: Mutex::default(),
            next: AtomicU64::new(0),
            up: AtomicBool::new(true),
            version: Mutex::new(None),
            jobs: Mutex::new(Vec::new()),
            job_listeners: Mutex::default(),
            home: String::new(),
            ends_at_logout: AtomicBool::new(false),
            heard: Mutex::new(Instant::now()),
        });
        let asked = Instant::now();
        assert!(!stuck.answers(Duration::from_millis(300)));
        assert!(asked.elapsed() < Duration::from_secs(3), "whoever asks was held by a line that takes nothing: {:?}", asked.elapsed());
        // Nor is whoever types into a tab there: what is said is put in
        // line, in order, and saying it never waits on the line
        let typing = Instant::now();
        for n in 0..200 {
            assert!(stuck.to_job("terms", json!({ "do": "in", "b": "x".repeat(4096), "n": n })));
        }
        assert!(typing.elapsed() < Duration::from_secs(2), "typing was held by a line that takes nothing: {:?}", typing.elapsed());
        // The line breaks: said, and nothing more is taken for it
        drop(let_go);
        let until = Instant::now() + Duration::from_secs(5);
        while stuck.is_up() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!stuck.is_up(), "a line that would not take what was written is still counted as up");
        assert!(!stuck.to_job("terms", json!({ "do": "in" })));

        // A line that has left too much unwritten is given up on and
        // closed, not only counted as down
        let (_never, held) = std::sync::mpsc::channel();
        let closed = Arc::new(AtomicBool::new(false));
        let shut = Arc::clone(&closed);
        let full = Arc::new(Link {
            out: Out::over(Box::new(Stuck(held))),
            socket: None,
            closer: Some(Box::new(move || shut.store(true, Ordering::SeqCst))),
            waiting: Mutex::default(),
            conns: Mutex::default(),
            next: AtomicU64::new(0),
            up: AtomicBool::new(true),
            version: Mutex::new(None),
            jobs: Mutex::new(Vec::new()),
            job_listeners: Mutex::default(),
            home: String::new(),
            ends_at_logout: AtomicBool::new(false),
            heard: Mutex::new(Instant::now()),
        });
        full.out.waiting.store(OUT_MOST, Ordering::SeqCst);
        assert!(!full.say(&Frame::Tick));
        assert!(!full.is_up() && closed.load(Ordering::SeqCst), "a line given up on was left open");

        // What was written fails after it was taken to be said: found by
        // the thread that writes, and closed by the one that watches
        struct Fails;
        impl Write for Fails {
            fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
                Err(std::io::Error::other("the far end is gone"))
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let closed = Arc::new(AtomicBool::new(false));
        let shut = Arc::clone(&closed);
        let failing = Arc::new(Link {
            out: Out::over(Box::new(Fails)),
            socket: None,
            closer: Some(Box::new(move || shut.store(true, Ordering::SeqCst))),
            waiting: Mutex::default(),
            conns: Mutex::default(),
            next: AtomicU64::new(0),
            up: AtomicBool::new(true),
            version: Mutex::new(None),
            jobs: Mutex::new(Vec::new()),
            job_listeners: Mutex::default(),
            home: String::new(),
            ends_at_logout: AtomicBool::new(false),
            heard: Mutex::new(Instant::now()),
        });
        assert!(failing.still_up());
        assert!(failing.say(&Frame::Tick), "what is put in line is taken");
        let until = Instant::now() + Duration::from_secs(5);
        while failing.is_up() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!failing.is_up() && !closed.load(Ordering::SeqCst));
        assert!(!failing.still_up());
        assert!(closed.load(Ordering::SeqCst), "a line whose writing failed was left open");
    }
}
