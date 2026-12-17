//! Running git, and reading what it says.
//!
//! The other half of what this app knows about git lives in `repo.rs`, which
//! **never launches git** -- it reads `.git/HEAD` directly, so the sidebar can
//! still name the branch while a rebase holds `index.lock`. That path stays as
//! it is. This module is the other job: the list and the diffs a person asked
//! to see, which cannot be read correctly without git itself.
//!
//! Two rules hold here:
//!
//! - **Nothing runs without a folder.** Every invocation carries `-C <folder>`,
//!   and the folder comes from a tab, never from a string a script assembled.
//! - **Nothing waits for a person.** `GIT_TERMINAL_PROMPT=0` and an empty
//!   askpass mean git fails instead of sitting on a credential prompt, and a
//!   wall-clock ceiling kills whatever is left. The engine runs on the main
//!   loop: a git that never returns is a window that never redraws.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use anyhow::{Result, bail};

/// How long any one git may take before it is killed.
///
/// Everything the sugar runs is local and finishes in tens of milliseconds.
/// The ceiling is for `git_run`, where someone can reach a command that talks
/// to a network -- and for the day a repository is on a disconnected share
pub const LIMIT: Duration = Duration::from_secs(20);

/// The ceiling for the ones that talk to a server. A fetch of a large
/// repository over a slow line is not a hang, and killing it at twenty seconds
/// would be this app deciding the network is wrong. These never run on the main
/// loop -- the panel hands them to a thread -- so waiting costs nobody a redraw
const NETWORK_LIMIT: Duration = Duration::from_secs(180);

/// The ceiling for the ones that run a project's own programs while they
/// work: a commit runs its hooks (a type check, the tests, a signing prompt),
/// a merge or a checkout may fetch large files or install what changed.
/// Twenty seconds is not theirs to be judged by -- and a commit killed while
/// its hook runs leaves the index locked and half of it written, where the
/// next try either fails on the lock or commits twice. Like the network
/// ones, these run on the panel's own thread
const WORK_LIMIT: Duration = Duration::from_secs(900);

/// The branches that refuse a direct commit until somebody says otherwise.
///
/// Not a security boundary -- it is the difference between "committed to main
/// by accident" and "meant it". The offer to make a branch instead lives in
/// whoever catches the refusal.
///
/// Only the starting point: which branches to guard is a question each project
/// answers differently, so the answer travels in from the settings (see
/// [`crate::config::GitSpec::protected`]) and this is what an answer nobody has
/// given yet amounts to
pub const DEFAULT_PROTECTED: [&str; 2] = ["main", "master"];

/// One line of `git status`, in git's own vocabulary.
///
/// `index` and `work` are the two letters git prints: the staged side and the
/// working-tree side. They are handed on as they are -- inventing a word for
/// each combination would mean a table that has to be kept in step with git,
/// and everyone who knows git already reads these
pub struct Change {
    pub index: char,
    pub work: char,
    pub path: String,
    /// Where a renamed or copied file came from
    pub from: Option<String>,
    /// For a file git has marked as conflicted: whether the markers are still
    /// in it.
    ///
    /// git says "unmerged" until the file is staged, whatever is inside it, so
    /// on its own that cannot tell "nobody has touched this yet" from "this is
    /// sorted out and waiting to be added". Those want different words on
    /// screen, and only one of them wants help
    pub tangled: bool,
}

impl Change {
    /// Whether git has this file marked as unmerged.
    ///
    /// The four shapes git uses for it, in one place: read out of `status`, out
    /// of the rows the automation gets, and out of what will be thrown away --
    /// three readers who must not come to disagree about what a conflict is
    pub fn conflicted(&self) -> bool {
        self.index == 'U'
            || self.work == 'U'
            || (self.index == 'A' && self.work == 'A')
            || (self.index == 'D' && self.work == 'D')
    }
}

pub struct Commit {
    pub hash: String,
    pub short: String,
    pub author: String,
    pub date: String,
    pub subject: String,
}

/// Read a child's whole stream on a thread of its own.
///
/// Polling for exit while a pipe fills is a deadlock: git blocks writing, we
/// block waiting for it to finish. A diff is easily larger than a pipe buffer
fn drain(mut s: impl Read + Send + 'static) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = s.read_to_end(&mut buf);
        buf
    })
}

/// How a git signs in to a server, when it has to.
///
/// Deliberately not `Debug`: a token is in here, and a value that can be
/// printed is a value that ends up in a log
#[derive(Clone, Default, PartialEq, Eq)]
pub enum Auth {
    /// Whatever git on this machine is set up to do: its credential helper,
    /// its SSH keys. What a person typing git in a terminal gets
    #[default]
    Own,
    /// The same, told which of the accounts this machine holds for `host` to
    /// sign in as. With two held, git would otherwise ask which
    PcAs { host: String, login: String },
    /// No credential at all. Every helper git has been given is set aside and
    /// SSH is not allowed to start, so nothing reaches a server as anybody
    Sealed,
    /// A token over HTTPS, handed only to `host`
    Token { host: String, login: String, token: String },
    /// This key file over SSH, and no other key
    Ssh { key: PathBuf },
}

/// Who a git runs as: the credentials it signs in with and the name its
/// commits carry. `Default` is git's own answer to both
#[derive(Clone, Default)]
pub struct As {
    pub auth: Auth,
    /// The account's name in the settings, for messages
    pub account: Option<String>,
    /// The commit identity. Absent is whatever git itself is set to
    pub name: Option<String>,
    pub email: Option<String>,
}

/// A credential helper that answers with the token from the environment, and
/// only for the one server. Written for the shell git runs helpers with, and
/// handed the token through the environment rather than the command line, where
/// anything listing processes could read it
const TOKEN_HELPER: &str = "!f() { test \"$1\" = get || return 0; h=; \
while IFS= read -r l && test -n \"$l\"; do case \"$l\" in host=*) h=\"${l#host=}\";; esac; done; \
test \"$h\" = \"$SHIKISHA_GIT_HOST\" || return 0; \
printf 'username=%s\\npassword=%s\\n' \"$SHIKISHA_GIT_LOGIN\" \"$SHIKISHA_GIT_TOKEN\"; }; f";

/// The git accounts' tokens, handed over whenever the settings are read.
///
/// A copy, and deliberately a small one: only the `git/` names. The store
/// itself is reached through the desk on screen and the master password held
/// with it, and a tab is started from places that have neither to hand -- the
/// same reason `ssh::use_secrets` exists. A reload replaces the lot rather
/// than adding to it, so a token taken out of the settings stops being handed
/// to anything started afterwards
static SECRETS: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, String>>> =
    std::sync::OnceLock::new();

fn store() -> &'static std::sync::Mutex<std::collections::HashMap<String, String>> {
    SECRETS.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

/// Tell this module what the git accounts' tokens are now. Called when the
/// settings are read and again whenever they are read afresh
pub fn use_secrets(mut all: std::collections::HashMap<String, String>) {
    all.retain(|k, _| k.starts_with("git/"));
    if let Ok(mut m) = store().lock() {
        *m = all;
    }
}

/// One account's token, by the name it is filed under
/// ([`crate::config::git_token_key`]). None where nothing is filed under it,
/// which is also what a store nobody has unlocked yet says
pub fn secret(key: &str) -> Option<String> {
    store().lock().ok()?.get(key).cloned()
}

/// The settings git is run with: what is passed as `-c`, and what is put in
/// its environment
type Settings = (Vec<(String, String)>, Vec<(&'static str, String)>);

/// Whose git these settings are being put on.
///
/// The same account, told to two very different gits. One is a command this
/// program runs and watches: it lasts a moment, nobody can answer a prompt in
/// it, and what this machine would otherwise do is a hazard rather than a
/// help. The other is a terminal a person is typing in, which was theirs
/// before the account was chosen and stays theirs afterwards
#[derive(Clone, Copy, PartialEq, Eq)]
enum Whose {
    /// A git this program starts. Every other way of signing in is set aside,
    /// so only the chosen account can reach a server
    Ours,
    /// A git the person types. The account is added for its own server alone,
    /// and everything else this machine is set up to do is left where it is
    Terminal,
}

impl As {
    /// Nothing to sign in with, and git's own name on commits
    pub fn sealed() -> As {
        As { auth: Auth::Sealed, ..Default::default() }
    }

    /// The git settings and the environment this sign-in needs.
    ///
    /// One answer for both kinds of git, because two spellings of the same
    /// credential is two chances to be signed in as somebody else. What
    /// differs is written out here, in the one place, rather than in two
    /// lists that have to be kept alike
    fn settings(&self, whose: Whose) -> Settings {
        let mut cfg: Vec<(String, String)> = Vec::new();
        let mut env: Vec<(&'static str, String)> = Vec::new();
        if let Some(n) = &self.name {
            cfg.push(("user.name".into(), n.clone()));
        }
        if let Some(e) = &self.email {
            cfg.push(("user.email".into(), e.clone()));
        }
        let quote = |p: &Path| format!("'{}'", p.display().to_string().replace('\\', "/").replace('\'', "'\\''"));
        // How far a credential setting reaches. Over the whole of a git of
        // ours, because that git is here to do one thing for one account; over
        // the account's own server alone in a terminal, where the next command
        // may well be about somebody else's repository on another server
        let scope = |host: &str, key: &str| match whose {
            Whose::Ours => format!("credential.{key}"),
            Whose::Terminal => format!("credential.https://{host}.{key}"),
        };
        match &self.auth {
            Auth::Own => {}
            // Only for that server: the name a helper is handed for any other
            // one stays whatever git on this machine would hand it
            Auth::PcAs { host, login } => {
                cfg.push((format!("credential.https://{host}.username"), login.clone()));
            }
            // An empty helper throws away every helper configured before it --
            // the machine's, the user's, a per-server one -- so what follows is
            // the whole list. Nothing of this belongs in a terminal: a person
            // types git there about all sorts of repositories, and one that
            // could not sign in to any of them would be broken, not sealed
            Auth::Sealed => {
                if whose == Whose::Ours {
                    cfg.push(("credential.helper".into(), String::new()));
                    env.push(("GIT_SSH_COMMAND", "false".into()));
                }
            }
            Auth::Token { host, login, token } => {
                cfg.push((scope(host, "helper"), String::new()));
                cfg.push((scope(host, "helper"), TOKEN_HELPER.into()));
                env.push(("SHIKISHA_GIT_HOST", host.clone()));
                env.push(("SHIKISHA_GIT_LOGIN", login.clone()));
                env.push(("SHIKISHA_GIT_TOKEN", token.clone()));
                match whose {
                    // An HTTPS account does not quietly go out over SSH as
                    // whoever this machine's keys belong to
                    Whose::Ours => env.push(("GIT_SSH_COMMAND", "false".into())),
                    // So that git does not stop to ask who this is before the
                    // helper is even reached
                    Whose::Terminal => cfg.push((scope(host, "username"), login.clone())),
                }
            }
            Auth::Ssh { key } => {
                if whose == Whose::Ours {
                    cfg.push(("credential.helper".into(), String::new()));
                }
                // A git of ours is watched by nobody, so it must fail rather
                // than wait for a passphrase. In a terminal the person is
                // right there and can type one
                let batch = match whose {
                    Whose::Ours => " -o BatchMode=yes",
                    Whose::Terminal => "",
                };
                env.push((
                    "GIT_SSH_COMMAND",
                    format!(
                        "ssh -i {}{batch} -o IdentitiesOnly=yes -o StrictHostKeyChecking=accept-new",
                        quote(key)
                    ),
                ));
            }
        }
        (cfg, env)
    }

    /// Put this on a git about to start: `-c` settings go before the
    /// subcommand, which is why this is given the command before its args
    fn apply(&self, cmd: &mut std::process::Command) {
        let (cfg, env) = self.settings(Whose::Ours);
        for (k, v) in cfg {
            cmd.arg("-c").arg(format!("{k}={v}"));
        }
        for (k, v) in env {
            cmd.env(k, v);
        }
    }

    /// What to put in a terminal's environment so that a git typed there signs
    /// in as this account.
    ///
    /// Settings travel in one variable, `GIT_CONFIG_PARAMETERS` (the one git
    /// itself hands its children what `-c` said), which every git started in
    /// that terminal reads -- the person's own, and the ones an AI working in
    /// that tab runs. Nothing is taken away: a repository on another server
    /// goes on signing in the way this machine already signs in to it.
    ///
    /// One variable, and not the numbered set git also reads (a count, then a
    /// key and a value for each number): an AI's CLI that keeps secrets out
    /// of the commands it runs drops variables by their names, the ones with
    /// KEY in them among the first. With the keys gone and the count left,
    /// git stops at "missing config key" -- every git in the tab, whatever
    /// it was asked. One variable is there whole, or not at all
    pub fn terminal_env(&self) -> Vec<(String, String)> {
        let (cfg, env) = self.settings(Whose::Terminal);
        let mut out: Vec<(String, String)> =
            env.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
        if !cfg.is_empty() {
            // After whatever the person's own environment already says there
            // -- unless this app was itself started from one of its tabs,
            // where what is there is that tab's account, not the person's
            let theirs = match std::env::var_os("SHIKISHA_GIT_HOST") {
                None => std::env::var("GIT_CONFIG_PARAMETERS").unwrap_or_default(),
                Some(_) => String::new(),
            };
            out.push(("GIT_CONFIG_PARAMETERS".into(), format!("{theirs} {}", config_parameters(&cfg)).trim().to_string()));
        }
        out
    }
}

/// Settings as git writes them into `GIT_CONFIG_PARAMETERS`: each
/// `key=value` in single quotes, a quote inside one closed and opened again
/// around itself, a space between them
fn config_parameters(cfg: &[(String, String)]) -> String {
    cfg.iter().map(|(k, v)| format!("'{}'", format!("{k}={v}").replace('\'', "'\\''"))).collect::<Vec<_>>().join(" ")
}

/// git itself is not on this PC: the one failure no folder or setting can fix.
#[derive(Debug)]
pub struct NotInstalled;

impl std::fmt::Display for NotInstalled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&crate::i18n::t("err.git.not_installed"))
    }
}

impl std::error::Error for NotInstalled {}

/// Whether a failure is git not being on this PC
pub fn is_not_installed(e: &anyhow::Error) -> bool {
    e.downcast_ref::<NotInstalled>().is_some()
}

/// Run one git in `dir` and hand back what it printed.
///
/// Failure carries git's own words: `stderr` says what was wrong far better
/// than a status code, and the person reading it is writing automation
pub fn run(dir: &Path, args: &[&str]) -> Result<String> {
    run_within(dir, args, LIMIT)
}

/// The same, with the caller saying how long it is willing to wait
pub fn run_within(dir: &Path, args: &[&str], limit: Duration) -> Result<String> {
    run_stdin(dir, args, "", limit)
}

/// ...and with something to hand it on the way in. `git apply` reads the patch
/// from here rather than from a file nobody asked us to write
pub fn run_stdin(dir: &Path, args: &[&str], input: &str, limit: Duration) -> Result<String> {
    run_as(dir, args, input, limit, &As::default())
}

/// ...as somebody in particular
pub fn run_as(dir: &Path, args: &[&str], input: &str, limit: Duration, who: &As) -> Result<String> {
    let _doing = crate::watchdog::doing("running git");
    run_bytes_as(dir, args, input.as_bytes(), limit, who).map(|out| String::from_utf8_lossy(&out).into_owned())
}

/// What git wrote, as the bytes it wrote. For the one kind of output that is
/// somebody's file rather than git's own words: a diff, whose lines are in
/// whatever encoding the file is, and can go back into `git apply` only as
/// those same bytes
pub fn run_bytes(dir: &Path, args: &[&str], input: &[u8], limit: Duration) -> Result<Vec<u8>> {
    run_bytes_as(dir, args, input, limit, &As::default())
}

// ── On another machine ───────────────────────────────────────────────────
// A folder on a MicroVM or a server has its git there, and nowhere else: the
// path does not exist on this PC, and a git started here about it would say
// so. Every function in this module takes the folder alone, which is right --
// the folder is what decides where -- so which machine that is travels beside
// the folder rather than through sixty signatures: noted once, on the thread
// that is about to ask, by whoever resolved a tab to its folder.

thread_local! {
    /// Where the git called next on this thread writes its objects, when not
    /// into the repository itself: a folder to be thrown away, and the
    /// repository's own objects beside it to read from ([`merged_apart`])
    static APART: std::cell::RefCell<Option<(PathBuf, PathBuf)>> = const { std::cell::RefCell::new(None) };
}

thread_local! {
    /// The folder last noted on this thread and the machine it is on, when
    /// that machine is not this one. Read by the one runner below and by the
    /// one reader of a working file; nothing else in here knows about it
    static FAR: std::cell::RefCell<Option<(PathBuf, crate::elsewhere::Elsewhere)>> = const { std::cell::RefCell::new(None) };
}

/// Say which machine `dir` is on, for the git calls that follow on this
/// thread. `None` is this PC, which is also what every thread starts with.
///
/// Called right before git is asked about a folder, by the code that knows
/// where the folder is (`hooks::git_place`, the panel's own actions): a note
/// left over from an earlier folder can never reach another one, because it
/// answers only for the folder it names
pub fn there(dir: &Path, at: Option<&crate::elsewhere::Elsewhere>) {
    FAR.with(|f| *f.borrow_mut() = at.map(|a| (dir.to_path_buf(), a.clone())));
}

/// The branch a folder on another machine is on, and the GitHub repository
/// it pushes to, as last found out: what the row of a tab there shows.
///
/// Asked of git there on a thread and kept, since the rows are drawn on the
/// board's own loop. Asked again at most every half minute, and only when
/// `awake` says the machine is up anyway (its terminal is moving): every
/// request to a paused MicroVM starts it, and a row that asked on a timer
/// would keep a machine nobody is using running, and paid for
pub fn far_place(at: &crate::elsewhere::Elsewhere, dir: &Path, awake: bool) -> (Option<String>, Option<String>) {
    let key = far_place_key(at, dir);
    let kept = FAR_KEPT.get_or_init(Default::default);
    let mut k = kept.lock().unwrap_or_else(|e| e.into_inner());
    // The first ask too waits for the machine to be up: a desk opened with
    // ten worktrees on it is not ten machines started to fill in ten rows
    let due = match k.get(&key) {
        None => awake,
        Some(p) => !p.busy && awake && p.asked.elapsed() >= std::time::Duration::from_secs(30),
    };
    let found = k.get(&key).map(|p| p.found.clone()).unwrap_or_default();
    if due {
        k.insert(key.clone(), Kept { asked: std::time::Instant::now(), busy: true, found: found.clone() });
        let (at, dir) = (at.clone(), dir.to_path_buf());
        std::thread::spawn(move || {
            there(&dir, Some(&at));
            // Both in one command there: each is a round trip to the machine,
            // for every folder there on the desk, every half minute
            let said = run(&dir, &["-c", FAR_PLACE_ALIAS, "shikisha-place"]).unwrap_or_default();
            let (branch, repo) = far_place_said(&said);
            there(&dir, None);
            let mut k = kept.lock().unwrap_or_else(|e| e.into_inner());
            k.insert(key, Kept { asked: std::time::Instant::now(), busy: false, found: (branch, repo) });
        });
    }
    found
}

/// The two questions [`far_place`] asks, as one git command: an alias given
/// for that one run, which git runs in the folder's top. A folder with no
/// `origin` still says its branch
const FAR_PLACE_ALIAS: &str =
    "alias.shikisha-place=!git branch --show-current; echo __SHIKISHA_PLACE__; git remote get-url origin 2>/dev/null; true";

/// The branch and the GitHub repository out of what [`FAR_PLACE_ALIAS`] said
fn far_place_said(said: &str) -> (Option<String>, Option<String>) {
    let (branch, url) = said.split_once("__SHIKISHA_PLACE__").unwrap_or((said, ""));
    let branch = Some(branch.trim().to_string()).filter(|b| !b.is_empty());
    (branch, crate::repo::github_path(url.trim()))
}

/// What [`far_place`] last found out about a folder, and when
struct Kept {
    asked: std::time::Instant,
    busy: bool,
    found: (Option<String>, Option<String>),
}

static FAR_KEPT: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, Kept>>> = std::sync::OnceLock::new();

fn far_place_key(at: &crate::elsewhere::Elsewhere, dir: &Path) -> String {
    format!("{}\u{1f}{}", at.machine_key(), dir.to_string_lossy())
}

/// The branch a folder on another machine is on now, told by whoever just
/// changed it (a rename): the rows show it at once, rather than the old name
/// until the machine is next asked -- which, for one asleep, is whenever it
/// next wakes
pub fn note_far_branch(at: &crate::elsewhere::Elsewhere, dir: &Path, branch: &str) {
    let kept = FAR_KEPT.get_or_init(Default::default);
    let mut k = kept.lock().unwrap_or_else(|e| e.into_inner());
    let key = far_place_key(at, dir);
    let repo = k.get(&key).and_then(|p| p.found.1.clone());
    let busy = k.get(&key).is_some_and(|p| p.busy);
    k.insert(key, Kept { asked: std::time::Instant::now(), busy, found: (Some(branch.to_string()), repo) });
}

/// Whether git about `dir` runs on another machine, as noted on this thread
pub fn is_far(dir: &Path) -> bool {
    far_of(dir).is_some()
}

/// The machine `dir` is on, when `dir` is the folder noted, one inside it,
/// or one above it -- `root` answers the top of the tree, and everything
/// after asks about the top
fn far_of(dir: &Path) -> Option<crate::elsewhere::Elsewhere> {
    FAR.with(|f| {
        let f = f.borrow();
        let (noted, at) = f.as_ref()?;
        let key = |p: &Path| p.to_string_lossy().replace('\\', "/").trim_end_matches('/').to_string();
        let (a, b) = (key(dir), key(noted));
        (a == b || a.starts_with(&format!("{b}/")) || b.starts_with(&format!("{a}/"))).then(|| at.clone())
    })
}

/// A word for a POSIX shell: as it is when it is plain, single-quoted when it
/// is not, with a quote inside closed and reopened the way sh wants
fn sh_word(s: &str) -> String {
    let plain = !s.is_empty()
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-./:=@%+,^~".contains(&b));
    match plain {
        true => s.to_string(),
        false => format!("'{}'", s.replace('\'', "'\\''")),
    }
}

/// One git on another machine, as one line for the shell there.
///
/// `cd` into the folder, then git with its arguments, each quoted for that
/// shell; what git is to read on the way in is carried as base64 and decoded
/// in front of it, since a diff is bytes in whatever encoding the file is.
/// The machine signs in its own way -- a MicroVM at its proxy, a server with
/// what it holds -- so of who git runs as, only the commit identity and a
/// sealing travel. A token never leaves this PC
pub fn far_line(dir: &Path, args: &[&str], input: &[u8], who: &As) -> String {
    use base64::Engine as _;
    let mut words: Vec<String> = Vec::new();
    // Never sit waiting for a person who cannot see the prompt
    words.push("GIT_TERMINAL_PROMPT=0".into());
    words.push("GIT_ASKPASS=".into());
    // The same two as on this machine (`run_bytes_as`): looking takes no
    // lock, and git speaks the language its words are read in
    words.push("GIT_OPTIONAL_LOCKS=0".into());
    words.push("LANGUAGE=en".into());
    if who.auth == Auth::Sealed {
        words.push("GIT_SSH_COMMAND=false".into());
    }
    words.push("git".into());
    if let Some(n) = &who.name {
        words.push("-c".into());
        words.push(sh_word(&format!("user.name={n}")));
    }
    if let Some(e) = &who.email {
        words.push("-c".into());
        words.push(sh_word(&format!("user.email={e}")));
    }
    if who.auth == Auth::Sealed {
        words.push("-c".into());
        words.push(sh_word("credential.helper="));
    }
    words.extend(args.iter().map(|a| sh_word(a)));
    let fed = match input.is_empty() {
        true => String::new(),
        false => format!(
            "printf '%s' {} | {} | ",
            base64::engine::general_purpose::STANDARD.encode(input),
            crate::elsewhere::sh::UNBASE64
        ),
    };
    format!("cd {} && {fed}{}", sh_word(&dir.to_string_lossy().replace('\\', "/")), words.join(" "))
}

/// The branch each of several folders on one machine is on, asked in one
/// command there: one round trip for all of them, not one each. None for a
/// folder that is not there, not a repository, or on no branch
pub fn far_branches(at: &crate::elsewhere::Elsewhere, dirs: &[&Path]) -> Vec<Option<String>> {
    const CUT: &str = "__SHIKISHA_BRANCH__";
    let line = dirs
        .iter()
        .map(|d| {
            format!(
                "GIT_OPTIONAL_LOCKS=0 git -C {} branch --show-current 2>/dev/null; echo {CUT}",
                sh_word(&d.to_string_lossy().replace('\\', "/"))
            )
        })
        .collect::<Vec<_>>()
        .join("; ");
    let said = crate::elsewhere::exec(at, &line, 30_000).map(|r| r.out).unwrap_or_default();
    let mut parts = said.split(CUT).map(|p| Some(p.trim().to_string()).filter(|b| !b.is_empty()));
    dirs.iter().map(|_| parts.next().flatten()).collect()
}

/// The same run as below, on the machine the folder is on
fn run_far(
    at: &crate::elsewhere::Elsewhere,
    dir: &Path,
    args: &[&str],
    input: &[u8],
    limit: Duration,
    who: &As,
) -> Result<Vec<u8>> {
    let ran = crate::elsewhere::exec(at, &far_line(dir, args, input, who), limit.as_millis() as u64)?;
    if !ran.ok() {
        let said = without_line_ending_notes(&ran.err);
        let said = match said.is_empty() {
            true => ran.out.trim().to_string(),
            false => said,
        };
        if let Some(why) = sign_in_trouble(who, &said, &crate::pr::pc_accounts) {
            return Err(anyhow::Error::new(SignInTrouble(why)));
        }
        bail!(crate::i18n::tp("err.git.failed", &[("cmd", &args.join(" ")), ("said", &said)]));
    }
    Ok(ran.out.into_bytes())
}

fn run_bytes_as(dir: &Path, args: &[&str], input: &[u8], limit: Duration, who: &As) -> Result<Vec<u8>> {
    // A folder on another machine: the same git, over there. Before the
    // folder is looked for here, where it is not
    if let Some(at) = far_of(dir) {
        return run_far(&at, dir, args, input, limit, who);
    }
    if !dir.is_dir() {
        bail!(crate::i18n::tp(
            "err.git.no_folder",
            &[("p", &dir.display().to_string())]
        ));
    }
    let mut cmd = std::process::Command::new("git");
    cmd.arg("-C").arg(dir);
    who.apply(&mut cmd);
    if let Some((thrown_away, real)) = APART.with(|a| a.borrow().clone()) {
        cmd.env("GIT_OBJECT_DIRECTORY", thrown_away).env("GIT_ALTERNATE_OBJECT_DIRECTORIES", one_alternate(&real));
    }
    cmd.args(args)
        // Never sit waiting for a person who cannot see the prompt
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_ASKPASS", "")
        .env("SSH_ASKPASS", "")
        .env("GCM_INTERACTIVE", "never")
        // Looking is not writing. Left to itself, `git status` takes the
        // index lock to save what it worked out, and the panel looks at the
        // very moment an AI in the same folder is committing: its git then
        // stops with "Unable to create index.lock: File exists"
        .env("GIT_OPTIONAL_LOCKS", "0")
        // What git says is read here (a refused sign-in is known by its
        // words), so it is asked to say it in the language those words are
        // written in, whatever this machine speaks
        .env("LANGUAGE", "en")
        .stdin(if input.is_empty() { Stdio::null() } else { Stdio::piped() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = crate::detach_console(&mut cmd).spawn().map_err(|e| match e.kind() {
        // Said as what it is. Left as the OS's "file not found", every caller
        // that turns a failure into words -- "not a repository" first of all --
        // was describing a folder when the program itself is missing
        std::io::ErrorKind::NotFound => anyhow::Error::new(NotInstalled),
        _ => e.into(),
    })?;
    // What git says is read from the start, and what it is given is written
    // on a thread of its own: written here first, a message larger than the
    // pipe holds waited for git to read it while git -- or a hook it runs --
    // waited for its output to be read, and neither ever moved. The time
    // allowed is counted from the start too
    let started = Instant::now();
    let out = child.stdout.take().map(drain);
    let err = child.stderr.take().map(drain);
    if !input.is_empty()
        && let Some(mut w) = child.stdin.take()
    {
        let given = input.to_vec();
        std::thread::spawn(move || {
            use std::io::Write as _;
            // A git that ended before reading it all closes the pipe: what it
            // made of that is in its status, read below
            let _ = w.write_all(&given);
        });
    }
    let status = loop {
        match child.try_wait()? {
            Some(s) => break s,
            None if started.elapsed() > limit => {
                crate::end_tree(&mut child);
                bail!(crate::i18n::tp(
                    "err.git.timeout",
                    &[("cmd", &args.join(" "))]
                ));
            }
            None => std::thread::sleep(Duration::from_millis(10)),
        }
    };
    let stdout = out.and_then(|h| h.join().ok()).unwrap_or_default();
    let stderr = err.and_then(|h| h.join().ok()).unwrap_or_default();
    if !status.success() {
        let said = without_line_ending_notes(&String::from_utf8_lossy(&stderr));
        if let Some(why) = sign_in_trouble(who, &said, &crate::pr::pc_accounts) {
            return Err(anyhow::Error::new(SignInTrouble(why)));
        }
        bail!(crate::i18n::tp(
            "err.git.failed",
            &[("cmd", &args.join(" ")), ("said", &said)]
        ));
    }
    Ok(stdout)
}

/// git's words for a failure, less its notes about line endings.
///
/// On Windows every command that touches a file checked out with LF prints
/// "LF will be replaced by CRLF" for it -- a dozen lines that are not the
/// failure, stacked on top of the one line that is
fn without_line_ending_notes(said: &str) -> String {
    said.lines()
        .filter(|l| !(l.starts_with("warning: in the working copy of ") && l.contains(" will be replaced by ")))
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

/// A push git will not make because the branch follows one of another name:
/// `feature` following `origin/main` could mean either, and git asks rather
/// than guesses
#[derive(Debug)]
pub struct PushNameMismatch {
    pub branch: String,
    pub remote: String,
    pub target: String,
}

impl std::fmt::Display for PushNameMismatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&crate::i18n::tp(
            "err.git.push_other_name",
            &[("branch", &self.branch), ("remote", &self.remote), ("target", &self.target)],
        ))
    }
}

impl std::error::Error for PushNameMismatch {}

/// The name of the branch this one follows on its server (`main` for one
/// following `origin/main`), from the branch's own settings. None when it
/// follows nothing
fn followed_name(dir: &Path, here: &str) -> Option<String> {
    let merge = run(dir, &["config", "--get", &format!("branch.{here}.merge")]).ok()?;
    let name = merge.trim().trim_start_matches("refs/heads/").to_string();
    (!name.is_empty()).then_some(name)
}

/// A pull that would write over files somebody has not committed yet.
///
/// Worked out from git's own lists rather than read out of its message: the
/// message is in whatever language git speaks on the PC, and the lists are the
/// same everywhere. The paths are the files in both -- changed here and not
/// committed, and changed by what the pull brings in
#[derive(Debug)]
pub struct PullBlocked(pub Vec<String>);

impl std::fmt::Display for PullBlocked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        const SHOWN: usize = 3;
        let mut names = self.0.iter().take(SHOWN).cloned().collect::<Vec<_>>().join(", ");
        if self.0.len() > SHOWN {
            names.push_str(&crate::i18n::tp(
                "err.git.pull_blocked.more",
                &[("n", &(self.0.len() - SHOWN).to_string())],
            ));
        }
        f.write_str(&crate::i18n::tp("err.git.pull_blocked", &[("files", &names)]))
    }
}

impl std::error::Error for PullBlocked {}

/// The uncommitted files a pull would change, once the pull has fetched.
/// `theirs` is the branch it is pulling from. Empty when there are none or it
/// cannot be told
fn in_the_way(dir: &Path, theirs: &str) -> Vec<String> {
    let Ok(coming) = run(dir, &["diff", "--name-only", "-z", &format!("HEAD...{theirs}")]) else {
        return Vec::new();
    };
    let coming: std::collections::HashSet<&str> = coming.split('\0').filter(|p| !p.is_empty()).collect();
    let Ok(here) = status(dir) else { return Vec::new() };
    let mut both: Vec<String> = here
        .into_iter()
        .flat_map(|c| std::iter::once(c.path).chain(c.from))
        .filter(|p| coming.contains(p.as_str()))
        .collect();
    both.sort();
    both.dedup();
    both
}

/// A server that would not let the account in, or an account that could not
/// sign in at all: what the project's git account settings put right.
///
/// Its own kind of error so the panel can put the way to those settings under
/// the words, and only under these -- a network that is down is not fixed by
/// choosing an account, and a button there would send somebody to the wrong
/// place
#[derive(Debug)]
pub struct SignInTrouble(pub String);

impl std::fmt::Display for SignInTrouble {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for SignInTrouble {}

/// Whether an error is one the git account settings put right
pub fn is_sign_in_trouble(e: &anyhow::Error) -> bool {
    e.downcast_ref::<SignInTrouble>().is_some()
}

/// Git's line that says a sign-in was refused, when one is: a server that
/// answered 401 or 403, "not found" for a repository the account cannot see,
/// a key the server does not know, or a credential git could not get at all.
/// Matched on git's own words, which it says in English whatever language the
/// PC speaks about everything else. None for any other failure
pub fn refused_sign_in(said: &str) -> Option<&str> {
    const SIGNS: &[&str] = &[
        "user interactivity has been disabled",
        "could not read username",
        "could not read password",
        "terminal prompts disabled",
        "authentication failed",
        "invalid username or password",
        "invalid credentials",
        "bad credentials",
        "write access to repository not granted",
        "repository not found",
        "permission denied (publickey)",
        "permission to ",
        "returned error: 401",
        "returned error: 403",
    ];
    said.lines().map(str::trim).find(|line| {
        let lower = line.to_ascii_lowercase();
        // "Repository not found." from GitHub, or git's own "repository
        // 'https://…' not found": the repository is named between the words
        SIGNS.iter().any(|s| lower.contains(s)) || (lower.contains("repository") && lower.contains("not found"))
    })
}

/// What to say when a clone was refused: which account could not open which
/// repository, and the two things that could be wrong. A server does not
/// say which -- GitHub answers "not found" both for a repository that is not
/// there and for one the account may not see -- so both are named, the
/// address first, since that is the quicker to check. None when the clone
/// failed for some other reason. `who` is [`crate::config::GitUse::who`]
pub fn clone_refused(said: &str, url: &str, who: &str) -> Option<String> {
    let line = refused_sign_in(said)?;
    Some(crate::i18n::tp(
        "err.git.clone_refused",
        &[("who", who), ("repo", crate::folders::scrub(url).trim()), ("said", &refusal_words(line))],
    ))
}

/// Git's words about a refusal, without the labels it puts in front: what the
/// server said, and nothing about which program said it
fn refusal_words(line: &str) -> String {
    let mut words = line.trim();
    for label in ["remote:", "fatal:", "error:"] {
        words = words.trim_start_matches(label).trim();
    }
    words.trim_end_matches('.').to_string()
}

/// What to say when a fetch, pull or push could not sign in, and where to
/// put it right. None when the failure was about something else.
///
/// Git's own words are about a prompt that could not be shown or a URL that
/// returned 403, which say nothing about what to do. The account is named --
/// this PC's git as it is, one of the PC's GitHub accounts, or an account
/// from the settings -- because that is what is chosen again or replaced on
/// the project's page, and the refusal itself is kept so what the server
/// said is not lost
///
/// `held` lists the GitHub accounts git on this PC holds, asked only once a
/// refusal is about the PC's git: it starts a program
fn sign_in_trouble(who: &As, said: &str, held: &dyn Fn() -> Vec<String>) -> Option<String> {
    let line = refused_sign_in(said)?;
    let refusal = refusal_words(line);
    Some(match &who.auth {
        Auth::PcAs { login, .. } if !held().iter().any(|a| a == login) => {
            crate::i18n::tp("err.github.pc_gone", &[("login", login)])
        }
        Auth::PcAs { login, .. } => {
            crate::i18n::tp("err.git.pc_as_refused", &[("login", login), ("said", &refusal)])
        }
        Auth::Own => {
            let held = held();
            match held.len() {
                0 if line.contains("user interactivity has been disabled") || line.to_ascii_lowercase().contains("could not read") => {
                    crate::i18n::t("err.github.pc_none")
                }
                n if n > 1 => crate::i18n::tp("err.github.pc_many", &[("names", &held.join(", "))]),
                _ => crate::i18n::tp("err.git.pc_refused", &[("said", &refusal)]),
            }
        }
        Auth::Token { .. } | Auth::Ssh { .. } => crate::i18n::tp(
            "err.git.account.refused",
            &[("name", &who.account.clone().unwrap_or_default()), ("said", &refusal)],
        ),
        // Nothing was meant to sign in, so nothing about the account is wrong
        Auth::Sealed => return None,
    })
}

/// The top of the working tree the folder belongs to, or an error saying it
/// belongs to none. Everything else in this module starts here, so "not a
/// repository" is said once, in one wording
pub fn root(dir: &Path) -> Result<PathBuf> {
    let out = run(dir, &["rev-parse", "--show-toplevel"]).map_err(|e| match is_not_installed(&e) {
        true => e,
        // Git refusing the folder over whose account its files belong is not
        // "no repository": the repository is there, and git says what to
        // trust. Kept as git's own words so the panel can offer that line
        false if crate::trust::asked_for(&format!("{e:#}")).is_some() => e,
        false => anyhow::anyhow!(crate::i18n::tp(
            "err.git.no_repo",
            &[("p", &dir.display().to_string())]
        )),
    })?;
    let line = out.trim();
    if line.is_empty() {
        bail!(crate::i18n::tp(
            "err.git.no_repo",
            &[("p", &dir.display().to_string())]
        ));
    }
    Ok(PathBuf::from(line))
}

/// What has changed. Untracked files are included, one per file rather than
/// one per folder: a list that says "a folder changed" cannot be staged from
pub fn status(dir: &Path) -> Result<Vec<Change>> {
    // -z because a path may contain anything, including a newline; without it
    // git quotes and escapes, and every reader has to unescape it again
    let out = run(
        dir,
        &["status", "--porcelain=v1", "-z", "--untracked-files=all"],
    )?;
    let mut changes = read_status(&out);
    let conflicted: Vec<String> = changes.iter().filter(|c| c.conflicted()).map(|c| c.path.clone()).collect();
    let tangled: std::collections::HashSet<String> = conflicted
        .iter()
        .zip(markers_in(dir, &conflicted))
        .filter(|(_, tangled)| *tangled)
        .map(|(p, _)| p.clone())
        .collect();
    for change in &mut changes {
        change.tangled = tangled.contains(&change.path);
    }
    Ok(changes)
}

/// Porcelain records have the same shape on this PC and on a remote host.
pub(crate) fn read_status(out: &str) -> Vec<Change> {
    let mut fields = out.split('\0').filter(|f| !f.is_empty());
    let mut changes = Vec::new();
    while let Some(record) = fields.next() {
        let mut chars = record.chars();
        let (Some(index), Some(work)) = (chars.next(), chars.next()) else {
            continue;
        };
        let path = record.get(3..).unwrap_or_default().to_string();
        // A rename or copy is followed by where it came from, as its own field
        let from = if matches!(index, 'R' | 'C') || matches!(work, 'R' | 'C') {
            fields.next().map(str::to_string)
        } else {
            None
        };
        changes.push(Change { index, work, path, from, tangled: false });
    }
    changes
}

/// Whether git's conflict markers are still in each of `rels`, files of the
/// tree at `dir` -- read where the tree is. On another machine the files are
/// asked about over there, as many to a command as a command line holds: a
/// merge with a thousand conflicts is a few commands, not a thousand. One that
/// cannot be asked about is called tangled, for the same reason a file too
/// large to read is
fn markers_in(dir: &Path, rels: &[String]) -> Vec<bool> {
    let Some(at) = far_of(dir) else {
        return rels.iter().map(|rel| has_markers(&dir.join(rel))).collect();
    };
    let mut out = Vec::with_capacity(rels.len());
    for batch in crate::ssh::batches(rels, PATHS_MOST) {
        // One line of grep's answer for each file, in order: 0 is both markers
        // found, 1 is not, anything else is trouble
        let line = format!(
            "cd {} && for f in {}; do grep -q '<<<<<<<' -- \"$f\" && grep -q '>>>>>>>' -- \"$f\"; echo $?; done",
            sh_word(&dir.to_string_lossy().replace('\\', "/")),
            batch.iter().map(|rel| sh_word(rel)).collect::<Vec<_>>().join(" ")
        );
        let codes: Vec<String> = match crate::elsewhere::exec(&at, &line, 30_000) {
            Ok(ran) => ran.out.lines().map(|l| l.trim().to_string()).collect(),
            Err(_) => Vec::new(),
        };
        out.extend((0..batch.len()).map(|i| codes.get(i).is_none_or(|c| c != "1")));
    }
    out
}

/// Whether git's conflict markers are still in this file.
///
/// A file too large to read is called tangled: saying "sorted out" about
/// something nobody looked at is the wrong way to be wrong
fn has_markers(path: &Path) -> bool {
    const ROOM: u64 = 4 * 1024 * 1024;
    match std::fs::metadata(path).map(|m| m.len()) {
        Ok(n) if n <= ROOM => std::fs::read_to_string(path)
            .map(|body| body.contains("<<<<<<<") && body.contains(">>>>>>>"))
            .unwrap_or(true),
        _ => true,
    }
}

/// The files with a conflict in them, and nothing else
pub fn conflicts(dir: &Path) -> Result<Vec<String>> {
    let out = run(dir, &["diff", "--name-only", "--diff-filter=U", "-z"])?;
    Ok(out.split('\0').filter(|f| !f.is_empty()).map(str::to_string).collect())
}

/// The ones that still have both sides in them. What is left after somebody --
/// or the AI -- has been through is waiting to be staged, not to be untangled
pub fn tangled(dir: &Path) -> Result<Vec<String>> {
    let all = conflicts(dir)?;
    let tangled = markers_in(dir, &all);
    Ok(all.into_iter().zip(tangled).filter(|(_, t)| *t).map(|(f, _)| f).collect())
}

/// The diff, as text. `staged` reads the staged side instead of the working
/// tree; `path` narrows it to one file. Each file's lines are read in that
/// file's own encoding
pub fn diff(dir: &Path, path: Option<&str>, staged: bool) -> Result<String> {
    Ok(diff_text(&diff_bytes(dir, path, staged)?, None))
}

/// The same diff, as git wrote it
pub fn diff_bytes(dir: &Path, path: Option<&str>, staged: bool) -> Result<Vec<u8>> {
    let mut args: Vec<&str> = vec!["diff", "--no-color"];
    if staged {
        args.push("--cached");
    }
    if let Some(p) = path {
        args.push("--");
        args.push(p);
    }
    run_bytes(dir, &args, b"", LIMIT)
}

pub fn log(dir: &Path, count: u32) -> Result<Vec<Commit>> {
    let n = format!("-{}", count.clamp(1, 1000));
    // Unit separator between fields, record separator between commits: a
    // subject can hold anything a person typed, tabs and pipes included
    let out = run(
        dir,
        &[
            "log",
            &n,
            "--date=short",
            "--pretty=format:%H\x1f%h\x1f%an\x1f%ad\x1f%s\x1e",
        ],
    )?;
    Ok(out
        .split('\x1e')
        .map(str::trim_start)
        .filter(|r| !r.is_empty())
        .filter_map(|record| {
            let mut f = record.split('\x1f');
            Some(Commit {
                hash: f.next()?.to_string(),
                short: f.next()?.to_string(),
                author: f.next()?.to_string(),
                date: f.next()?.to_string(),
                subject: f.next().unwrap_or_default().to_string(),
            })
        })
        .collect())
}

/// The branch checked out, or `None` when the head is detached.
///
/// `symbolic-ref` rather than `rev-parse`: it reads the ref HEAD points at, so
/// it still answers on a branch that has no commits yet. `rev-parse` has
/// nothing to resolve there and fails, which would have turned "your first
/// commit" into an error about an ambiguous argument. Callers reach this after
/// `root()` has agreed there is a repository, so a failure here means a
/// detached head rather than a missing one
/// One commit as the history view shows it: the drawing on the left, and the
/// four things a person scans for
pub struct Line {
    /// git's own graph art for this row (`*`, `|\`, `|/` and so on)
    pub graph: String,
    pub hash: String,
    pub short: String,
    pub author: String,
    pub date: String,
    pub subject: String,
}

/// Everything about one commit, as it is shown when a row is picked
pub struct Detail {
    pub hash: String,
    pub parents: Vec<String>,
    pub author: String,
    pub author_date: String,
    pub committer: String,
    pub commit_date: String,
    pub subject: String,
    pub body: String,
    pub files: Vec<String>,
}

/// The history, with git drawing the graph.
///
/// The art on the left is git's own: it knows which branches were where, and
/// redrawing that from a list of parents is a way to be subtly wrong about
/// somebody's history. Rows without a commit on them (the `|/` that closes a
/// merge) are kept -- they are the shape of the thing
pub fn graph(
    dir: &Path,
    all: bool,
    remotes: bool,
    count: u32,
    branch: Option<&str>,
) -> Result<Vec<Line>> {
    let n = format!("-{}", count.clamp(1, 2000));
    let mut args: Vec<&str> = vec![
        "log",
        "--graph",
        "--date=format:%Y/%m/%d %H:%M",
        "--pretty=format:%x1e%H%x1f%h%x1f%an%x1f%ad%x1f%s",
        &n,
    ];
    // Naming one branch beats the two switches: it is the narrower question,
    // and it is the one somebody asked by pointing at it
    match branch.map(str::trim).filter(|b| !b.is_empty()) {
        Some(b) => args.push(b),
        None if remotes => args.push("--all"),
        None if all => args.push("--branches"),
        None => {}
    }
    let out = run(dir, &args)?;
    Ok(out
        .lines()
        .map(|line| match line.split_once('\x1e') {
            None => Line {
                graph: line.trim_end().to_string(),
                hash: String::new(),
                short: String::new(),
                author: String::new(),
                date: String::new(),
                subject: String::new(),
            },
            Some((art, record)) => {
                let mut f = record.split('\x1f');
                Line {
                    graph: art.trim_end().to_string(),
                    hash: f.next().unwrap_or_default().to_string(),
                    short: f.next().unwrap_or_default().to_string(),
                    author: f.next().unwrap_or_default().to_string(),
                    date: f.next().unwrap_or_default().to_string(),
                    subject: f.next().unwrap_or_default().to_string(),
                }
            }
        })
        .collect())
}

/// One commit, in full, and the files it touched
pub fn detail(dir: &Path, hash: &str) -> Result<Detail> {
    let hash = hash.trim();
    if hash.is_empty() {
        bail!(crate::i18n::t("err.git.no_commit"));
    }
    let out = run(
        dir,
        &[
            "show",
            "--no-patch",
            "--date=format:%Y/%m/%d %H:%M",
            "--pretty=format:%H%x1f%P%x1f%an%x1f%ad%x1f%cn%x1f%cd%x1f%s%x1f%b",
            hash,
        ],
    )?;
    let mut f = out.split('\x1f');
    let full = f.next().unwrap_or_default().trim().to_string();
    let parents: Vec<String> = f
        .next()
        .unwrap_or_default()
        .split_whitespace()
        .map(str::to_string)
        .collect();
    let mut take = || f.next().unwrap_or_default().to_string();
    let (author, author_date, committer, commit_date, subject) =
        (take(), take(), take(), take(), take());
    let body = take().trim().to_string();
    // A merge has more than one parent, and `show` says nothing about what it
    // changed unless it is told which side to compare against. First parent is
    // the one people mean: "what did this merge bring in"
    let files = run(
        dir,
        &["show", "--name-only", "--pretty=format:", "-m", "--first-parent", hash],
    )?
    .lines()
    .map(str::trim)
    .filter(|l| !l.is_empty())
    .map(str::to_string)
    .collect();
    Ok(Detail {
        hash: full,
        parents,
        author,
        author_date,
        committer,
        commit_date,
        subject,
        body,
        files,
    })
}

/// What one commit did to one file, as a patch that can be cut into hunks and
/// walked back one at a time. As git wrote it: the file's own bytes
pub fn show_bytes(dir: &Path, hash: &str, path: &str) -> Result<Vec<u8>> {
    let hash = hash.trim();
    if hash.is_empty() {
        bail!(crate::i18n::t("err.git.no_commit"));
    }
    let mut args: Vec<&str> = vec!["show", "--no-color", "--pretty=format:", "-m", "--first-parent", hash];
    if !path.is_empty() {
        args.push("--");
        args.push(path);
    }
    run_bytes(dir, &args, b"", LIMIT)
}

/// The branch on the server this one is compared with, and how far apart the
/// two are
#[derive(Debug, Clone, PartialEq)]
pub struct Follows {
    /// The branch there, as git spells it (`origin/main`)
    pub name: String,
    /// Commits here that are not there yet
    pub ahead: u32,
    /// Commits there that are not here
    pub behind: u32,
    /// Whether the branch is set to follow it. False for one found by its name
    /// alone: it was pushed from somewhere that did not set the upstream (a
    /// terminal without `--set-upstream`), and the two are still the same
    /// branch on the same server
    pub tracked: bool,
    /// The commit that branch is at, as of the last fetch. The commit CI ran
    /// on: the server has this one, and what a check says is said about it
    pub sha: String,
}

/// Where the branch checked out sends its commits, and how far apart the two
/// are. As of the last fetch -- asking the server is what fetch is for, and a
/// count that talked to it would make every look at the panel a network wait.
///
/// The branch it is set to follow, else the branch of its own name on the
/// server it would push to. The second because "this branch follows nothing"
/// is not the same as "this work is not on the server": a push from a terminal
/// without `--set-upstream` sends the commits and writes no setting, and a
/// screen that only asked git what the branch follows then said the work had
/// never been pushed while the server had every commit of it.
///
/// `None` when neither exists (never pushed anywhere) or the head is detached
pub fn upstream(dir: &Path) -> Result<Option<Follows>> {
    let set = run(dir, &["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{upstream}"])
        .ok()
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty());
    if let Some(name) = set {
        let (ahead, behind) = apart(dir, "@{upstream}")?;
        let sha = commit_at(dir, "@{upstream}");
        return Ok(Some(Follows { name, ahead, behind, tracked: true, sha }));
    }
    let Some(here) = branch(dir)? else { return Ok(None) };
    let ref_name = format!("refs/remotes/{}/{here}", push_remote(dir));
    if run(dir, &["rev-parse", "--verify", "--quiet", &ref_name]).is_err() {
        return Ok(None);
    }
    let name = ref_name.trim_start_matches("refs/remotes/").to_string();
    let (ahead, behind) = apart(dir, &name)?;
    let sha = commit_at(dir, &ref_name);
    Ok(Some(Follows { name, ahead, behind, tracked: false, sha }))
}

/// The commit a name stands for, or nothing when it stands for none
fn commit_at(dir: &Path, rev: &str) -> String {
    run(dir, &["rev-parse", "--verify", "--quiet", rev]).map(|s| s.trim().to_string()).unwrap_or_default()
}

/// How far HEAD is from `rev`: commits here it does not have, and commits it
/// has that are not here
fn apart(dir: &Path, rev: &str) -> Result<(u32, u32)> {
    // "behind<TAB>ahead": the left side is the other branch's own commits
    let counts = run(dir, &["rev-list", "--left-right", "--count", &format!("{rev}...HEAD")])?;
    let mut parts = counts.split_whitespace().map(|n| n.parse::<u32>().unwrap_or(0));
    let behind = parts.next().unwrap_or(0);
    let ahead = parts.next().unwrap_or(0);
    Ok((ahead, behind))
}

/// The server this branch's commits would go to: the one it is set to use,
/// else the one every push goes to unless told otherwise, else `origin`
fn push_remote(dir: &Path) -> String {
    let here = branch(dir).ok().flatten().unwrap_or_default();
    let asked = [
        (!here.is_empty()).then(|| format!("branch.{here}.pushRemote")),
        Some("remote.pushDefault".to_string()),
        (!here.is_empty()).then(|| format!("branch.{here}.remote")),
    ];
    for key in asked.into_iter().flatten() {
        if let Ok(v) = run(dir, &["config", "--get", &key]) {
            let v = v.trim().to_string();
            if !v.is_empty() {
                return v;
            }
        }
    }
    "origin".to_string()
}

pub fn branch(dir: &Path) -> Result<Option<String>> {
    match run(dir, &["symbolic-ref", "--quiet", "--short", "HEAD"]) {
        Ok(out) => {
            let name = out.trim().to_string();
            Ok((!name.is_empty()).then_some(name))
        }
        Err(_) => Ok(None),
    }
}

/// One piece of a diff: the smallest thing a person says yes or no to.
///
/// `patch` is a whole, valid patch on its own -- the file's header and this one
/// hunk -- so it can be handed straight back to `git apply`. Everything else
/// here is for the screen
#[derive(Debug)]
pub struct Hunk {
    pub file: String,
    /// The `@@ ... @@` line, as git wrote it
    pub header: String,
    /// The lines this hunk covers on the new side
    pub start: u32,
    pub end: u32,
    pub patch: String,
    /// What the file's lines in `patch` were read as, and so what they are
    /// written back as when it is applied
    pub encoding: &'static encoding_rs::Encoding,
    /// Whether writing `patch` back gives the bytes git wrote. A hunk read
    /// in the wrong encoding is still worth reading, but handed back it would
    /// put the misreading into the file
    pub exact: bool,
}

/// Cut a diff into hunks.
///
/// Split here rather than in the screen: a patch that is one line out does not
/// apply, and "which lines is this" is the sort of thing that should be got
/// right once, where it can be tested, instead of in every place that draws it
pub fn split_hunks(diff: &str) -> Vec<Hunk> {
    let mut out: Vec<Hunk> = Vec::new();
    let mut file = String::new();
    let mut head = String::new();
    let mut cur: Option<Hunk> = None;
    let finish = |cur: &mut Option<Hunk>, out: &mut Vec<Hunk>| {
        if let Some(h) = cur.take() {
            out.push(h);
        }
    };
    // Cut at the newline and nothing else: in a file saved with Windows line
    // endings the carriage return is part of the line, and a patch without it
    // no longer matches the file it came from
    for line in diff.split_terminator('\n') {
        if line.starts_with("diff --git ") {
            finish(&mut cur, &mut out);
            head = format!("{line}\n");
            // "diff --git a/x b/x" -- the name after "b/" is the one it is now
            file = line
                .rsplit(" b/")
                .next()
                .unwrap_or_default()
                .trim()
                .to_string();
            continue;
        }
        if cur.is_none() && !line.starts_with("@@") {
            // Everything between the two is the file's header: index, mode,
            // ---/+++, and the "Binary files" line when there is nothing to cut
            head.push_str(line);
            head.push('\n');
            continue;
        }
        if line.starts_with("@@") {
            finish(&mut cur, &mut out);
            let (start, count) = new_range(line);
            cur = Some(Hunk {
                file: file.clone(),
                header: line.to_string(),
                start,
                end: start + count.saturating_sub(1),
                patch: format!("{head}{line}\n"),
                encoding: encoding_rs::UTF_8,
                exact: true,
            });
            continue;
        }
        if let Some(h) = cur.as_mut() {
            h.patch.push_str(line);
            h.patch.push('\n');
        }
    }
    finish(&mut cur, &mut out);
    out
}

/// A diff as git wrote it, cut into hunks: each file's lines read in the
/// encoding they most likely are, or in `encoding` when somebody has said
pub fn split_hunks_bytes(diff: &[u8], encoding: Option<&'static encoding_rs::Encoding>) -> Vec<Hunk> {
    files_of(diff, encoding)
        .into_iter()
        .flat_map(|f| {
            split_hunks(&f.text).into_iter().map(move |mut h| {
                h.encoding = f.encoding;
                h.exact = f.exact;
                h
            })
        })
        .collect()
}

/// ...or kept whole, as text
pub fn diff_text(diff: &[u8], encoding: Option<&'static encoding_rs::Encoding>) -> String {
    files_of(diff, encoding).into_iter().map(|f| f.text).collect()
}

/// A diff, one file at a time.
///
/// Read per file because a commit can hold a UTF-8 source file and a
/// Shift_JIS CSV side by side. Only the file's own lines -- from the first
/// `@@` on -- are in the file's encoding; the header above them is git's
fn files_of(diff: &[u8], encoding: Option<&'static encoding_rs::Encoding>) -> Vec<crate::charset::Reading> {
    let mut out = Vec::new();
    let mut head: Vec<u8> = Vec::new();
    let mut body: Vec<u8> = Vec::new();
    for line in diff.split_inclusive(|b| *b == b'\n') {
        if line.starts_with(b"diff --git ") {
            read_file(&mut head, &mut body, encoding, &mut out);
        }
        if body.is_empty() && !line.starts_with(b"@@") {
            head.extend_from_slice(line);
        } else {
            body.extend_from_slice(line);
        }
    }
    read_file(&mut head, &mut body, encoding, &mut out);
    out
}

fn read_file(
    head: &mut Vec<u8>,
    body: &mut Vec<u8>,
    encoding: Option<&'static encoding_rs::Encoding>,
    out: &mut Vec<crate::charset::Reading>,
) {
    if head.is_empty() && body.is_empty() {
        return;
    }
    let mut file = match encoding {
        Some(e) => crate::charset::read_as(body, e),
        None => crate::charset::read(body),
    };
    // The header goes back as UTF-8, so it is exact only if it was UTF-8
    file.exact &= std::str::from_utf8(head).is_ok();
    file.text.insert_str(0, &String::from_utf8_lossy(head));
    out.push(file);
    head.clear();
    body.clear();
}

/// The `+start,count` half of a hunk header. A missing count means one line,
/// which is how git writes a single-line hunk
fn new_range(header: &str) -> (u32, u32) {
    let plus = header
        .split_whitespace()
        .find(|w| w.starts_with('+'))
        .unwrap_or("+0,0");
    let mut parts = plus.trim_start_matches('+').split(',');
    let start = parts.next().and_then(|n| n.parse().ok()).unwrap_or(0);
    let count = parts.next().and_then(|n| n.parse().ok()).unwrap_or(1);
    (start, count)
}

/// Put one patch back into the tree, or into what is staged.
///
/// This is how a hunk is staged, unstaged, or thrown away -- the same call each
/// time, with the two switches saying which. git decides whether the patch
/// still fits; if the file moved on since it was drawn, it refuses, and that
/// refusal is the truth rather than something to work around
pub fn apply(dir: &Path, patch: &str, encoding: &'static encoding_rs::Encoding, cached: bool, reverse: bool) -> Result<()> {
    if patch.trim().is_empty() {
        bail!(crate::i18n::t("err.git.empty_patch"));
    }
    // The file's lines go back in the file's encoding, and git's own lines as
    // git wrote them. A line that cannot be written exactly stops it: a
    // replacement mark is what a misread line looks like, and applied it would
    // become part of the file
    let mut body: Vec<u8> = Vec::with_capacity(patch.len() + 1);
    let mut in_file = false;
    for line in patch.split_inclusive('\n') {
        if line.starts_with("diff --git ") {
            in_file = false;
        } else if line.starts_with("@@") {
            in_file = true;
        }
        if !in_file {
            body.extend_from_slice(line.as_bytes());
            continue;
        }
        match crate::charset::write_as(line, encoding).filter(|_| !line.contains('\u{FFFD}')) {
            Some(bytes) => body.extend_from_slice(&bytes),
            None => bail!(crate::i18n::tp("err.git.unwritable_patch", &[("enc", encoding.name())])),
        }
    }
    if !body.ends_with(b"\n") {
        body.push(b'\n');
    }
    let mut args: Vec<&str> = vec!["apply"];
    if cached {
        args.push("--cached");
    }
    if reverse {
        args.push("--reverse");
    }
    // Whitespace is somebody's file, not something to tidy on the way past
    args.push("--whitespace=nowarn");
    args.push("-");
    run_bytes(dir, &args, &body, LIMIT).map(|_| ())
}

/// Every local branch, and which one is checked out.
///
/// `for-each-ref` rather than `branch`: `branch` writes for people (a `*` in
/// front, colours, a leading two spaces) and its output has changed shape
/// before. This one is the plumbing, and says exactly what was asked for
pub fn branches(dir: &Path) -> Result<Vec<(String, bool)>> {
    let out = run(dir, &["for-each-ref", "--format=%(refname:short)", "refs/heads/"])?;
    let here = branch(dir)?;
    Ok(out
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|l| (l.to_string(), here.as_deref() == Some(l)))
        .collect())
}

/// Move to a branch that already exists. git refuses when the move would take
/// uncommitted work with it into a conflict, and says so better than we could
pub fn checkout(dir: &Path, name: &str) -> Result<()> {
    let name = name.trim();
    if name.is_empty() {
        bail!(crate::i18n::t("err.git.empty_branch"));
    }
    // `--` after the name: it is a branch, never a path. Without it, a name
    // that is also a folder of the project (`docs`, `dev`) is either refused
    // as "could be both", or -- with no such branch anywhere -- read as that
    // folder and quietly put back from the index, losing what was changed
    // under it
    run_within(dir, &["checkout", "-q", name, "--"], WORK_LIMIT).map(|_| ())
}

/// Bring the merge in. A conflict is not an error to hide: git stops, the files
/// are marked, and the panel is about to list them
pub fn merge(dir: &Path, name: &str, who: &As) -> Result<String> {
    let name = name.trim();
    if name.is_empty() {
        bail!(crate::i18n::t("err.git.empty_branch"));
    }
    // A merge can make a commit, and that commit carries a name
    run_as(dir, &["merge", "--no-edit", name], "", WORK_LIMIT, who)
}

/// Whether this account can reach this repository's remotes at all.
///
/// A token cannot sign in over SSH and a key cannot sign in over HTTPS. Asked
/// before running rather than left to git, whose answer to either is a
/// sentence about the network that sends somebody looking in the wrong place.
/// Only when every remote is the other kind: a repository with both can still
/// be reached
fn fits(dir: &Path, who: &As) -> Result<()> {
    let wants_ssh = match &who.auth {
        Auth::Token { .. } => false,
        Auth::Ssh { .. } => true,
        Auth::Own | Auth::PcAs { .. } | Auth::Sealed => return Ok(()),
    };
    let listed = run(dir, &["remote", "-v"]).unwrap_or_default();
    let urls: Vec<&str> = listed.lines().filter_map(|l| l.split_whitespace().nth(1)).collect();
    if urls.is_empty() || urls.iter().any(|u| is_ssh_url(u) == wants_ssh) {
        return Ok(());
    }
    let name = who.account.clone().unwrap_or_default();
    // Put right where the account is chosen, like any other refusal to sign in
    Err(anyhow::Error::new(SignInTrouble(crate::i18n::tp(
        if wants_ssh { "err.git.account.wants_token" } else { "err.git.account.wants_ssh" },
        &[("name", &name)],
    ))))
}

/// Whether git would reach this remote over SSH: `ssh://…`, or the short
/// `user@host:path` form, which has no scheme and a colon before any slash.
/// A drive letter (`C:/…`) is a folder, not a server
pub fn is_ssh_url(url: &str) -> bool {
    let u = url.trim();
    if let Some((scheme, _)) = u.split_once("://") {
        return scheme.eq_ignore_ascii_case("ssh") || scheme.eq_ignore_ascii_case("git+ssh");
    }
    match (u.find(':'), u.find('/')) {
        (Some(c), slash) => c > 1 && slash.is_none_or(|s| c < s),
        _ => false,
    }
}

/// The branch a branch was cut from, as written when its worktree was made
/// (`origin/main`, `origin/develop`). None when nothing was written
pub fn recorded_base(dir: &Path, branch: &str) -> Option<String> {
    run(dir, &["config", "--get", &format!("branch.{branch}.shikishaBase")])
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

/// The current HEAD is already contained in this base. PR state alone says
/// nothing about commits made after the PR was merged. A no-op tree merge
/// also recognizes a squash merge without comparing commit IDs.
pub fn integrated_into(dir: &Path, branch: &str) -> Option<String> {
    let base = recorded_base(dir, branch).or_else(|| {
        run(dir, &["symbolic-ref", "--quiet", "--short", "refs/remotes/origin/HEAD"])
            .ok().map(|s| s.trim().to_owned())
    }).or_else(|| {
        if is_far(dir) { return None; }
        crate::repo::main_checkout(dir).and_then(|main| crate::repo::branch_of(&main))
    })?;
    if base == branch || base.rsplit_once('/').is_some_and(|(remote, name)|
        name == branch && run(dir, &["remote"]).is_ok_and(|s| s.lines().any(|r| r == remote))) {
        return None;
    }
    // The three commits and the tree in one question
    let said = run(dir, &["rev-parse", &format!("{base}^{{commit}}"), "HEAD", &format!("{base}^{{tree}}")]).ok()?;
    let mut lines = said.lines().map(str::trim);
    let (Some(target), Some(head), Some(tree)) = (lines.next(), lines.next(), lines.next()) else { return None };
    // The answer is the two commits' alone: asked once for each pair. The
    // panel asks every time it looks, and a merge worked out in a large
    // repository takes seconds
    // ...and of the repository's: two clones of the same commits can merge
    // them differently, by the merge drivers each is set up with
    let repo = far_of(dir).map(|at| format!("{}\u{1f}{}", at.machine_key(), dir.display()))
        .or_else(|| crate::repo::family_of(dir).map(|f| f.display().to_string()))
        .unwrap_or_else(|| dir.display().to_string());
    // ...and of the merge settings as git reads them now, from wherever they
    // are kept (the repository's, the person's, an included file): a merge
    // driver set or taken away changes what merging gives, with the same two
    // commits. One quick question, against a merge worked out each time
    let settings = run(dir, &["config", "--get-regexp", "^(merge\\.|core\\.attributesfile)"]).unwrap_or_default();
    // ...and of the attributes that say which driver a file merges with,
    // where they can change without a commit: the folder's own, and the
    // repository's `info/attributes`
    let attributes = [
        Some(dir.join(".gitattributes")),
        crate::repo::family_of(dir).map(|f| f.join("info").join("attributes")),
    ]
    .into_iter()
    .flatten()
    .map(|p| match std::fs::metadata(p) {
        Ok(m) => format!("{:?}/{}", m.modified().ok(), m.len()),
        Err(_) => "-".to_string(),
    })
    .collect::<Vec<_>>()
    .join(",");
    let key = (format!("{repo}\u{1f}{settings}\u{1f}{attributes}"), head.to_string(), target.to_string());
    // Kept a short while at most as well: what else a merge can be made to
    // read (an attributes file the settings name, a folder's own deeper down,
    // a far machine's) is not watched, and is picked up when this runs out
    if let Some((went, _)) = INTEGRATED.lock().unwrap_or_else(|e| e.into_inner()).get(&key).filter(|(_, at)| at.elapsed() < INTEGRATED_FOR) {
        return went.then_some(base);
    }
    let went = match run(dir, &["merge-base", "--is-ancestor", head, target]).is_ok() {
        true => true,
        // A merge that could not be worked out this time is no answer, and
        // is not kept as one
        false => merged_apart(dir, target, head)?.lines().next() == Some(tree),
    };
    let mut known = INTEGRATED.lock().unwrap_or_else(|e| e.into_inner());
    if known.len() >= INTEGRATED_KEPT {
        known.clear();
    }
    known.insert(key, (went, std::time::Instant::now()));
    went.then_some(base)
}

/// What [`integrated_into`] worked out, by (repository, HEAD, base) commit
type IntegratedKey = (String, String, String);
static INTEGRATED: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<IntegratedKey, (bool, std::time::Instant)>>> =
    std::sync::LazyLock::new(Default::default);

/// How long an answer is kept even when nothing watched has changed: a
/// merge worked out at most this often, not on every look at the panel
const INTEGRATED_FOR: std::time::Duration = std::time::Duration::from_secs(120);

/// How many pairs are kept: a few for each worktree, which moves rarely
const INTEGRATED_KEPT: usize = 512;

/// What merging `head` into `target` would give, as `git merge-tree` says
/// it, with nothing left behind in the repository.
///
/// The merge is only asked about, never kept -- but asking writes the trees
/// it works out into the repository all the same, and nothing refers to them
/// afterwards. The panel asks for every worktree, every time it looks: a
/// repository nobody had committed to for a day had thousands of loose
/// objects more than the day before, until git's own tidying next ran. So
/// the trees are written into a folder of their own, with the repository's
/// objects beside it to read from, and the folder is thrown away.
///
/// On this PC. A folder on another machine is asked as before
fn merged_apart(dir: &Path, target: &str, head: &str) -> Option<String> {
    let ask = || run(dir, &["merge-tree", "--write-tree", target, head]).ok();
    if far_of(dir).is_some() {
        return ask();
    }
    let real = run(dir, &["rev-parse", "--path-format=absolute", "--git-path", "objects"]).ok().map(|p| PathBuf::from(p.trim()));
    let thrown_away = std::env::temp_dir().join(format!("shikisha-merge-{}", crate::random_hex(8)));
    // This account's alone. What is written there is made of what the
    // repository holds, and the folder for things to throw away is one
    // every account of the machine can look into
    let made = {
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut make = std::fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut make, 0o700);
        make.create(&thrown_away)
    };
    let (Some(real), Ok(())) = (real.filter(|p| p.is_dir()), made) else { return ask() };
    APART.with(|a| *a.borrow_mut() = Some((thrown_away.clone(), real)));
    let merged = ask();
    APART.with(|a| *a.borrow_mut() = None);
    let _ = std::fs::remove_dir_all(&thrown_away);
    merged
}

/// One folder of objects, as git is told of it in a list of several: the
/// list is cut at `;` (`:` away from Windows), so a folder with that in its
/// name is written in quotes, which git reads as one name
fn one_alternate(folder: &Path) -> std::ffi::OsString {
    let name = folder.to_string_lossy();
    let cut = if cfg!(windows) { ';' } else { ':' };
    match name.contains(cut) || name.starts_with('"') {
        true => format!("\"{}\"", name.replace('\\', "\\\\").replace('"', "\\\"")).into(),
        false => folder.as_os_str().to_os_string(),
    }
}

/// Back onto the branch this one went into ([`integrated_into`]), with what
/// went in: the way home for a project's own checkout that cut a branch, sent
/// it through a pull request and saw it merged. `base` as that names it --
/// `origin/main` is moved onto as `main`. Git refuses to move with work not
/// committed in the way, and says which; nothing is put aside to get past it
pub fn back_to(dir: &Path, base: &str, who: &As) -> Result<String> {
    let base = base.trim();
    let remotes = run(dir, &["remote"]).unwrap_or_default();
    let name = match base.split_once('/') {
        Some((remote, name)) if remotes.lines().any(|r| r.trim() == remote) => name,
        _ => base,
    };
    checkout(dir, name)?;
    pull(dir, who)
}

/// Write down what a branch was cut from, so it is not asked for again
pub fn record_base(dir: &Path, branch: &str, base: &str) -> Result<()> {
    let base = base.trim();
    if base.is_empty() {
        bail!(crate::i18n::t("err.git.empty_branch"));
    }
    run(dir, &["config", &format!("branch.{branch}.shikishaBase"), base]).map(|_| ())
}

/// The branches the servers have, as this PC last heard: `origin/main` and so
/// on, without the pointer each server keeps to its default
pub fn remote_branches(dir: &Path) -> Result<Vec<String>> {
    let out = run(dir, &["for-each-ref", "--format=%(refname:short)", "refs/remotes"])?;
    let remotes = run(dir, &["remote"]).unwrap_or_default();
    Ok(remote_names(&out, &remotes))
}

/// The branch names in what `for-each-ref refs/remotes` said, without the
/// pointer each server keeps to its default
fn remote_names(out: &str, remotes: &str) -> Vec<String> {
    let servers: std::collections::HashSet<&str> = remotes.lines().map(str::trim).collect();
    out.lines()
        .map(str::trim)
        // `origin/HEAD` is written short as the remote's own name
        .filter(|r| !r.is_empty() && !r.ends_with("/HEAD") && !servers.contains(r))
        .map(str::to_string)
        .collect()
}

/// The commands that bring the latest of a branch's base in: fetch that one
/// branch from its server, then merge what was fetched -- never the local copy
/// of the base, which can be days old. Built once, and both shown on screen and
/// run from here, so what is shown is what runs
pub fn catch_up_steps(dir: &Path, base: &str) -> Vec<Vec<String>> {
    catch_up_steps_for(dir, None, base)
}

/// The same for a pull request's branch, which is on the server as well: that
/// branch is fetched first, so a folder behind what was pushed is told apart
/// before anything is merged into it. Every step but the last is a fetch
pub fn catch_up_steps_for(dir: &Path, head: Option<&str>, base: &str) -> Vec<Vec<String>> {
    let remotes = run(dir, &["remote"]).unwrap_or_default();
    catch_up_steps_among(dir, &remotes, head, base)
}

/// The branches the servers have, each with the commands that bring it in.
/// The servers' names are asked once for all of them: a shared repository can
/// have thousands of branches, and a question to git for each would keep the
/// list from coming at all
pub fn remote_branches_with_steps(dir: &Path) -> Result<Vec<(String, Vec<Vec<String>>)>> {
    let remotes = run(dir, &["remote"]).unwrap_or_default();
    let out = run(dir, &["for-each-ref", "--format=%(refname:short)", "refs/remotes"])?;
    Ok(remote_names(&out, &remotes)
        .into_iter()
        .map(|name| {
            let steps = catch_up_steps_among(dir, &remotes, None, &name);
            (name, steps)
        })
        .collect())
}

/// What `catch_up_steps_for` builds, with the servers' names already known
fn catch_up_steps_among(dir: &Path, remotes: &str, head: Option<&str>, base: &str) -> Vec<Vec<String>> {
    let base = base.trim();
    // `origin/develop` names its server; a bare `develop` is origin's
    let (remote, branch) = match base.split_once('/') {
        Some((r, b)) if remotes.lines().any(|m| m.trim() == r) => (r.to_string(), b.to_string()),
        _ => ("origin".to_string(), base.to_string()),
    };
    // `origin/HEAD` is the server's default, not a branch of that name: what
    // it points at is the branch fetched and merged. A worktree on another
    // machine made with no base named was written down that way
    let branch = match branch.as_str() {
        "HEAD" => run(dir, &["symbolic-ref", "-q", "--short", &format!("refs/remotes/{remote}/HEAD")])
            .ok()
            .and_then(|t| t.trim().strip_prefix(&format!("{remote}/")).map(str::to_string))
            .filter(|b| !b.is_empty())
            .unwrap_or(branch),
        _ => branch,
    };
    let fetch = |b: &str| vec!["fetch".into(), remote.clone(), format!("+refs/heads/{b}:refs/remotes/{remote}/{b}")];
    let mut steps = Vec::new();
    if let Some(h) = head.map(str::trim).filter(|h| !h.is_empty() && *h != branch) {
        steps.push(fetch(h));
    }
    steps.push(fetch(&branch));
    steps.push(vec!["merge".into(), "--no-edit".into(), format!("{remote}/{branch}")]);
    steps
}

/// The same commands as a person would type them.
///
/// Every screen that shows what will run before it runs comes through here, so
/// that what is read and what happens are one list written once
pub fn said(steps: &[Vec<String>]) -> Vec<String> {
    steps.iter().map(|s| format!("git {}", s.join(" "))).collect()
}

/// Why bringing the latest in did not happen, or stopped
#[derive(Debug)]
pub enum CatchUpStop {
    /// Changes nobody has committed: a merge on top of them is not started
    Dirty,
    /// The merge stopped on these files, and is left as it stopped
    Conflict { base: String, files: Vec<String> },
    /// What was pushed of the branch is ahead of this folder: merged here, it
    /// could not be pushed back. Nothing is started
    Behind { branch: String, count: u64 },
}

impl std::fmt::Display for CatchUpStop {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&match self {
            CatchUpStop::Dirty => crate::i18n::t("err.git.catch_up.dirty"),
            CatchUpStop::Conflict { base, files } => crate::i18n::tp(
                "err.git.catch_up.conflict",
                &[("base", base), ("files", &files.join(", "))],
            ),
            CatchUpStop::Behind { branch, count } => crate::i18n::tp(
                "err.git.catch_up.behind",
                &[("branch", branch), ("n", &count.to_string())],
            ),
        })
    }
}

impl std::error::Error for CatchUpStop {}

/// Whether the merge left half done in this folder is one bringing `rev` in:
/// what it was merging is the very commit `rev` names. So a page opened after
/// the merge stopped can still say what stopped and offer the way on
pub fn merging_in(dir: &Path, rev: &str) -> bool {
    let at = |r: &str| run(dir, &["rev-parse", "-q", "--verify", &format!("{r}^{{commit}}")]).ok().map(|s| s.trim().to_string());
    matches!((at("MERGE_HEAD"), at(rev)), (Some(a), Some(b)) if !a.is_empty() && a == b)
}

/// Bring the latest of `base` into the branch in front: refused while anything
/// is uncommitted, and on a conflict left where the merge stopped. Answers with
/// how many commits came in -- 0 when there was nothing new
pub fn catch_up(dir: &Path, base: &str, who: &As) -> Result<u64> {
    catch_up_for(dir, None, base, who)
}

/// [`catch_up`] for a pull request's branch: what was pushed of `head` is
/// fetched too, and a folder behind it is refused before the merge
pub fn catch_up_for(dir: &Path, head: Option<&str>, base: &str, who: &As) -> Result<u64> {
    fits(dir, who)?;
    // Untracked files are nobody's work in progress as far as a merge goes; a
    // change to a file git follows is
    if status(dir)?.iter().any(|c| c.index != '?') {
        return Err(anyhow::Error::new(CatchUpStop::Dirty));
    }
    let steps = catch_up_steps_for(dir, head, base);
    let Some((merge, fetches)) = steps.split_last() else { bail!(crate::i18n::t("err.git.empty_branch")) };
    fn args(s: &[String]) -> Vec<&str> {
        s.iter().map(String::as_str).collect()
    }
    for fetch in fetches {
        run_as(dir, &args(fetch), "", NETWORK_LIMIT, who)?;
    }
    // The pull request's branch as pushed: its own fetch names where it landed
    if fetches.len() > 1
        && let Some(pushed) = fetches[0].last().and_then(|r| r.rsplit_once(':')).map(|(_, to)| to.trim_start_matches("refs/remotes/").to_string())
    {
        let count = run(dir, &["rev-list", "--count", &format!("HEAD..{pushed}")])?.trim().parse::<u64>().unwrap_or(0);
        if count > 0 {
            return Err(anyhow::Error::new(CatchUpStop::Behind { branch: pushed, count }));
        }
    }
    let theirs = merge.last().cloned().unwrap_or_default();
    let taken = run(dir, &["rev-list", "--count", &format!("HEAD..{theirs}")])?
        .trim()
        .parse::<u64>()
        .unwrap_or(0);
    if taken == 0 {
        return Ok(0);
    }
    if let Err(e) = run_as(dir, &args(merge), "", WORK_LIMIT, who) {
        let files = conflicts(dir).unwrap_or_default();
        if files.is_empty() {
            return Err(e);
        }
        return Err(anyhow::Error::new(CatchUpStop::Conflict { base: theirs, files }));
    }
    Ok(taken)
}

pub fn fetch(dir: &Path, who: &As) -> Result<String> {
    fits(dir, who)?;
    run_as(dir, &["fetch", "--prune"], "", NETWORK_LIMIT, who)
}

pub fn pull(dir: &Path, who: &As) -> Result<String> {
    fits(dir, who)?;
    // A branch that follows nothing leaves a bare `git pull` with nothing to
    // read, so where to pull from is said outright -- the branch of this one's
    // name on the server (see [`upstream`]), which is what a person would type.
    // Its name is `<remote>/<branch>`, and a remote's name holds no slash,
    // while a branch's may
    let named = match upstream(dir)? {
        Some(f) if !f.tracked => f.name.split_once('/').map(|(r, b)| (r.to_string(), b.to_string())),
        _ => None,
    };
    let args: Vec<&str> = match &named {
        Some((remote, branch)) => vec!["pull", remote, branch],
        None => vec!["pull"],
    };
    let theirs = match &named {
        Some((remote, branch)) => format!("{remote}/{branch}"),
        None => "@{upstream}".to_string(),
    };
    run_as(dir, &args, "", NETWORK_LIMIT, who).map_err(|e| {
        let both = in_the_way(dir, &theirs);
        if both.is_empty() { e } else { anyhow::Error::new(PullBlocked(both)) }
    })
}

/// Send it. A branch made here has never been pushed, so the first push is the
/// common one rather than the exception -- and answering "set an upstream and
/// try again" to somebody who just pressed a button called Push is asking them
/// to type the thing the button was for. The retry says out loud what it did
pub fn push(dir: &Path, who: &As) -> Result<String> {
    fits(dir, who)?;
    match run_as(dir, &["push"], "", NETWORK_LIMIT, who) {
        Ok(out) => Ok(out),
        Err(first) => {
            let Some(here) = branch(dir)? else { return Err(first) };
            // Following a branch of another name, git will not choose between
            // sending to that one and sending under this name. Said in those
            // words, worked out from the branch's own settings rather than
            // read out of git's message
            if let Some(target) = followed_name(dir, &here)
                && target != here
            {
                let remote = run(dir, &["config", "--get", &format!("branch.{here}.remote")])
                    .map(|r| r.trim().to_string())
                    .ok()
                    .filter(|r| !r.is_empty())
                    .unwrap_or_else(|| "origin".to_string());
                return Err(anyhow::Error::new(PushNameMismatch { branch: here, remote, target }));
            }
            if !first.to_string().contains("--set-upstream") {
                return Err(first);
            }
            let said = run_as(
                dir,
                &["push", "--set-upstream", "origin", &here],
                "",
                NETWORK_LIMIT,
                who,
            )?;
            Ok(format!(
                "{}\n{said}",
                crate::i18n::tp("msg.git.first_push", &[("branch", &here)])
            ))
        }
    }
}

/// How long the paths given one git may be, together. A command line on
/// Windows holds 32,767 characters, git's own path and the folder included,
/// and a folder on another machine is handed to its shell as one argument,
/// which Linux holds to 128 KiB. A replace across a project changes thousands
/// of files, and "stage all" with all of them on one line is a git that never
/// starts ("The filename or extension is too long")
pub const PATHS_MOST: usize = 24 * 1024;

/// One git for each run of `paths` that fits on a command line, the paths
/// after `head`. Stops at the first that fails: what ran before it stays done,
/// as it would have with the paths given one at a time
fn in_runs(dir: &Path, head: &[&str], paths: &[String]) -> Result<()> {
    let mut done = 0;
    for batch in crate::ssh::batches(paths, PATHS_MOST) {
        done += batch.len();
        let mut args: Vec<&str> = head.to_vec();
        args.extend(batch);
        run(dir, &args)?;
        progress(done, paths.len());
    }
    Ok(())
}

thread_local! {
    /// Who is told how far a job over many files has got, on this thread
    static PROGRESS: std::cell::RefCell<Option<Box<dyn Fn(usize, usize)>>> = const { std::cell::RefCell::new(None) };
}

/// Be told, on this thread and for as long as `f` runs, how many of the files
/// a job names are done: after each git it takes, when it takes more than one.
/// The panel says it on its button, so that a stage of thousands of files is
/// not a button that seems to have stopped
pub fn with_progress<R>(tell: impl Fn(usize, usize) + 'static, f: impl FnOnce() -> R) -> R {
    struct Off;
    impl Drop for Off {
        fn drop(&mut self) {
            PROGRESS.with(|p| *p.borrow_mut() = None);
        }
    }
    PROGRESS.with(|p| *p.borrow_mut() = Some(Box::new(tell)));
    let _off = Off;
    f()
}

/// Said between the gits of a job, never after the last: the answer itself
/// says that one, and a job of one git is over before anybody could read it
fn progress(done: usize, of: usize) {
    if done >= of {
        return;
    }
    PROGRESS.with(|p| {
        if let Some(tell) = p.borrow().as_ref() {
            tell(done, of);
        }
    });
}

pub fn stage(dir: &Path, paths: &[String]) -> Result<()> {
    in_runs(dir, &["add", "--"], paths)
}

pub fn unstage(dir: &Path, paths: &[String]) -> Result<()> {
    // `restore` arrived in git 2.23, and it is the spelling git itself
    // suggests. Older ones still answer to the older spelling
    let mut done = 0;
    for batch in crate::ssh::batches(paths, PATHS_MOST) {
        done += batch.len();
        let with = |head: &[&'static str]| {
            let mut args: Vec<&str> = head.to_vec();
            args.extend(batch.iter().copied());
            run(dir, &args)
        };
        if with(&["restore", "--staged", "--"]).is_err() {
            with(&["reset", "-q", "HEAD", "--"])?;
        }
        progress(done, paths.len());
    }
    Ok(())
}

/// Whether this git knows `restore`, which arrived in 2.23 (2019).
///
/// Asked, rather than tried and fallen back on the way [`unstage`] does it.
/// Throwing a change away is shown as command lines before anybody presses
/// anything, and a run that quietly used a second spelling would not be the
/// command that was read. One answer per run of the program: a git does not
/// grow subcommands while the window is open
fn has_restore(dir: &Path) -> bool {
    static KNOWN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *KNOWN.get_or_init(|| {
        let said = run(dir, &["--version"]).unwrap_or_default();
        let mut parts = said
            .split_whitespace()
            .find(|w| w.starts_with(|c: char| c.is_ascii_digit()))
            .unwrap_or_default()
            .split('.')
            .map(|n| n.parse::<u32>().unwrap_or(0));
        let seen = (parts.next().unwrap_or(0), parts.next().unwrap_or(0));
        // A git that would not say its version is treated as a new one: the
        // new spelling is what git itself suggests, and being wrong here ends
        // in a refusal that names the subcommand rather than in the wrong file
        // being touched
        seen == (0, 0) || seen >= (2, 23)
    })
}

/// Every path as `:(literal)`, so git reads it as the name it is.
///
/// A file really can be called `a*.txt`, and left plain that name is a pattern
/// matching other people's files. Everywhere else in this module a pattern
/// that caught too much would stage or show too much; on the one road that
/// deletes, it would delete too much
fn literal(paths: &[String]) -> Vec<String> {
    paths.iter().map(|p| format!(":(literal){p}")).collect()
}

/// What throwing away the change to these files comes down to, as the commands
/// that do it.
///
/// Built here and nowhere else: the screen shows these before it asks, and this
/// same list is what runs, so the two cannot come to say different things
/// (docs/design/git-access.ja.md §4).
///
/// `staged` says which of the two lists the files were picked from, and the two
/// do not mean the same thing:
///
/// - From the working list, what goes is the half that is not in the next
///   commit. The file goes back to the way it is staged, and one git has never
///   seen is taken off the disk.
/// - From the staged list there is no half to keep. The file goes back to the
///   way the last commit has it, and one the last commit does not have comes
///   out of the next commit and off the disk.
///
/// A file in conflict is left alone. Which side to keep is a question, and the
/// diff is where it is answered -- not a menu with one entry
pub fn discard_steps(dir: &Path, paths: &[String], staged: bool) -> Vec<Vec<String>> {
    let rows = status(dir).unwrap_or_default();
    let by_path: std::collections::HashMap<&str, &Change> = rows.iter().map(|r| (r.path.as_str(), r)).collect();
    // What git has a copy of to put back, and what it has no copy of -- which
    // is the whole difference between undoing a change and deleting a file
    let (mut put_back, mut take_away): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
    for p in paths {
        let Some(r) = by_path.get(p.as_str()) else { continue };
        if r.conflicted() {
            continue;
        }
        match (staged, r.index) {
            // The index follows everything but what git has never been told
            // about, and the index is what the working side is put back from
            (false, '?') => take_away.push(p.clone()),
            (false, _) => put_back.push(p.clone()),
            // The last commit has a copy of everything but what was added to
            // the next one. A rename is an add and a delete at once: the new
            // name goes, the old name comes back
            (true, 'R') => {
                take_away.push(p.clone());
                if let Some(from) = &r.from {
                    put_back.push(from.clone());
                }
            }
            // A copy leaves the file it was copied from alone, so only the
            // new name is in question
            (true, 'A' | 'C') => take_away.push(p.clone()),
            (true, _) => put_back.push(p.clone()),
        }
    }
    let new_spelling = has_restore(dir);
    let mut steps: Vec<Vec<String>> = Vec::new();
    if !put_back.is_empty() {
        let cmd: Vec<String> = match (new_spelling, staged) {
            (true, false) => vec!["restore".into(), "--".into()],
            (true, true) => vec![
                "restore".into(),
                "--source=HEAD".into(),
                "--staged".into(),
                "--worktree".into(),
                "--".into(),
            ],
            // Before `restore`, one command did both jobs and what it did
            // depended on what stood in front of the `--`
            (false, false) => vec!["checkout".into(), "--".into()],
            (false, true) => vec!["checkout".into(), "HEAD".into(), "--".into()],
        };
        for batch in crate::ssh::batches(&literal(&put_back), PATHS_MOST) {
            steps.push(cmd.iter().cloned().chain(batch.into_iter().map(str::to_string)).collect());
        }
    }
    if !take_away.is_empty() {
        let cmd: Vec<String> = match staged {
            // Out of the next commit and off the disk in one. There is nothing
            // in the last commit to put in its place
            true => vec!["rm".into(), "--force".into(), "--quiet".into(), "--".into()],
            // git follows no copy of this file, so there is nothing to put
            // back from and the only way to take the change away is to take
            // the file away. Never `-x`: what the project ignores -- what was
            // built, what holds the secrets -- is not part of anybody's change
            false => vec![
                "clean".into(),
                "--force".into(),
                "-d".into(),
                "--quiet".into(),
                "--".into(),
            ],
        };
        for batch in crate::ssh::batches(&literal(&take_away), PATHS_MOST) {
            steps.push(cmd.iter().cloned().chain(batch.into_iter().map(str::to_string)).collect());
        }
    }
    steps
}

/// Throw away the change to named files.
///
/// **There is no way back from this through git.** What goes was never
/// committed, so there is no object left to find it in again. Asking is the
/// caller's job, and the panel that calls it names every file and shows these
/// very commands first.
///
/// Answers with the commands as they ran, which is what the panel says
/// afterwards
pub fn discard(dir: &Path, paths: &[String], staged: bool) -> Result<Vec<String>> {
    let steps = discard_steps(dir, paths, staged);
    if steps.is_empty() {
        bail!(crate::i18n::t("err.git.nothing_to_discard"));
    }
    // Counted by the files each command names, after its `--`
    let named = |s: &Vec<String>| s.iter().skip_while(|w| *w != "--").count().saturating_sub(1);
    let of: usize = steps.iter().map(named).sum();
    let mut done = 0;
    for step in &steps {
        let args: Vec<&str> = step.iter().map(String::as_str).collect();
        run(dir, &args)?;
        done += named(step);
        progress(done, of);
    }
    Ok(said(&steps))
}

/// Commit what is staged.
///
/// A protected branch refuses unless the caller says it meant it. The refusal
/// is the whole point: whoever catches it can offer to make a branch instead,
/// which is a better answer than either committing or a wall
pub fn commit(
    dir: &Path,
    message: &str,
    protect: &[String],
    allow_protected: bool,
    amend: bool,
    who: &As,
) -> Result<String> {
    if message.trim().is_empty() {
        bail!(crate::i18n::t("err.git.empty_message"));
    }
    if !allow_protected
        && let Some(b) = branch(dir)?
            && is_protected(&b, protect) {
                bail!(crate::i18n::tp("err.git.protected", &[("branch", &b)]));
            }
    // Amend rewrites the commit that is already there. On a branch nobody else
    // has, that is tidying; on a shared one it is rewriting what other people
    // have -- which is why it goes through the same refusal as a plain commit
    // The message goes in on git's input, not on its command line: a message
    // that lists every file of a large change is longer than Windows lets a
    // command line be, and git would never be started
    //
    // Not for a folder on another machine: there git's input is written into
    // the command itself, a third longer than the message, and a server takes
    // the message on the command line as it always did
    let far = far_of(dir).is_some();
    let mut args = match far {
        true => vec!["commit", "-m", message],
        false => vec!["commit", "-F", "-"],
    };
    if amend {
        args.push("--amend");
    }
    run_as(dir, &args, if far { "" } else { message }, WORK_LIMIT, who)?;
    Ok(run(dir, &["rev-parse", "--short", "HEAD"])?.trim().to_string())
}

/// Make a branch and move onto it, carrying whatever is staged.
///
/// This exists so that refusing a commit on a shared branch has somewhere to
/// go. A wall tells someone they were wrong; this hands them the road they
/// wanted in the first place, with their work still in their hands
pub fn branch_create(dir: &Path, name: &str) -> Result<()> {
    let name = name.trim();
    if name.is_empty() {
        bail!(crate::i18n::t("err.git.empty_branch"));
    }
    // git has its own rules about what a ref may be called, and they are the
    // ones that matter -- checking them again here would be a second opinion
    // that can only ever disagree
    run(dir, &["checkout", "-q", "-b", name]).map(|_| ())
}

/// Whether this branch is one of the ones being guarded. Read by whoever wants
/// to offer the alternative before the refusal happens.
///
/// `*` stands for any run of characters, so a whole shelf of branches can be
/// named at once (`release/*`). Everything else is the name itself: branch
/// names are what people type, and a name that quietly meant something else
/// would guard the wrong branch
pub fn is_protected(name: &str, protect: &[String]) -> bool {
    protect.iter().any(|p| name_matches(p.trim(), name))
}

/// One pattern against one branch name, `*` matching any run of characters.
///
/// Walked rather than turned into a regular expression: the whole language is
/// one character, and a regex would also give `.` `+` `(` a meaning nobody
/// asked for -- a branch really can be called `v1.0+fix`
fn name_matches(pattern: &str, name: &str) -> bool {
    let Some((head, rest)) = pattern.split_once('*') else {
        return pattern == name;
    };
    if !name.starts_with(head) {
        return false;
    }
    // What is left of the pattern has to be found somewhere in what is left of
    // the name, at the end if the pattern ends there
    let mut at = &name[head.len()..];
    loop {
        if name_matches(rest, at) {
            return true;
        }
        // A `*` may stand for nothing at all, so this walks forward one
        // character at a time until the rest of the name is gone
        match at.chars().next() {
            Some(c) => at = &at[c.len_utf8()..],
            None => return false,
        }
    }
}

/// Split a command line the way a shell would, minus the shell.
///
/// `git_run` takes one string because that is how people write git, but
/// handing it to a shell would mean `;` and `&&` reach the machine. The words
/// are split here and passed to git directly, quotes honoured so a commit
/// message with a space in it survives
pub fn split_args(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut any = false;
    for c in line.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => cur.push(c),
            None if c == '"' || c == '\'' => {
                quote = Some(c);
                any = true;
            }
            None if c.is_whitespace() => {
                if any || !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                    any = false;
                }
            }
            None => cur.push(c),
        }
    }
    if any || !cur.is_empty() {
        out.push(cur);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The branches listed for bringing in are every server branch but each
    /// server's pointer to its default, told apart with the servers' names
    /// asked once
    #[test]
    fn server_branches_leave_out_each_servers_default_pointer() {
        let out = "origin\norigin/main\norigin/HEAD\norigin/topic\nfork/main\nfork\n";
        assert_eq!(remote_names(out, "origin\nfork\n"), vec!["origin/main", "origin/topic", "fork/main"]);
        assert!(remote_names("", "origin\n").is_empty());
    }

    /// The branch and the repository of a folder elsewhere come back from one
    /// command; a folder with no origin still says its branch
    #[test]
    fn a_far_folders_place_is_read_from_one_answer() {
        let said = "work\n__SHIKISHA_PLACE__\ngit@github.com:acme/widgets.git\n";
        assert_eq!(far_place_said(said), (Some("work".into()), Some("acme/widgets".into())));
        assert_eq!(far_place_said("work\n__SHIKISHA_PLACE__\n"), (Some("work".into()), None));
        assert_eq!(far_place_said("\n__SHIKISHA_PLACE__\n"), (None, None));
        assert_eq!(far_place_said(""), (None, None));
    }

    /// A git on another machine is one line for the shell there: into the
    /// folder, then git with each word quoted as that shell wants, what it
    /// reads on the way in carried as base64 -- and of who runs it, only the
    /// commit identity and a sealing. A token stays on this PC
    #[test]
    fn a_git_on_another_machine_is_one_line_for_the_shell_there() {
        let dir = Path::new("/home/user/My Project");
        let plain = far_line(dir, &["status", "--porcelain=v1", "-z"], b"", &As::default());
        assert_eq!(plain, "cd '/home/user/My Project' && GIT_TERMINAL_PROMPT=0 GIT_ASKPASS= GIT_OPTIONAL_LOCKS=0 LANGUAGE=en git status --porcelain=v1 -z");
        let who = As {
            auth: Auth::Token { host: "github.com".into(), login: "me".into(), token: "ghp_SECRET".into() },
            account: Some("work".into()),
            name: Some("Ada O'Neil".into()),
            email: Some("ada@example.test".into()),
        };
        let signed = far_line(Path::new("/srv/p"), &["commit", "-m", "fix: it's done"], b"", &who);
        assert_eq!(
            signed,
            "cd /srv/p && GIT_TERMINAL_PROMPT=0 GIT_ASKPASS= GIT_OPTIONAL_LOCKS=0 LANGUAGE=en git -c 'user.name=Ada O'\\''Neil' -c user.email=ada@example.test commit -m 'fix: it'\\''s done'"
        );
        assert!(!signed.contains("SECRET"), "the token went to the machine: {signed}");
        let sealed = far_line(Path::new("/srv/p"), &["fetch"], b"", &As::sealed());
        assert_eq!(sealed, "cd /srv/p && GIT_TERMINAL_PROMPT=0 GIT_ASKPASS= GIT_OPTIONAL_LOCKS=0 LANGUAGE=en GIT_SSH_COMMAND=false git -c credential.helper= fetch");
        let fed = far_line(Path::new("/srv/p"), &["apply", "-"], b"@@ -1 +1 @@\n", &As::default());
        assert_eq!(fed, "cd /srv/p && printf '%s' QEAgLTEgKzEgQEAK | { base64 -d 2>/dev/null || base64 -D; } | GIT_TERMINAL_PROMPT=0 GIT_ASKPASS= GIT_OPTIONAL_LOCKS=0 LANGUAGE=en git apply -");
    }

    /// The machine noted answers for the folder noted, one inside it and the
    /// top of its tree -- and for nothing else, so a note left over from one
    /// folder never sends another folder's git to the wrong machine
    #[test]
    fn a_noted_machine_answers_for_its_folder_alone() {
        let at = crate::elsewhere::Elsewhere::Cloud(crate::config::HostSpec {
            name: "vm".into(),
            kind: Some("e2b".into()),
            ..Default::default()
        });
        there(Path::new("/home/user/proj/"), Some(&at));
        assert_eq!(far_of(Path::new("/home/user/proj")), Some(at.clone()));
        assert_eq!(far_of(Path::new("/home/user/proj/src")), Some(at.clone()), "a folder inside it");
        assert_eq!(far_of(Path::new("/home/user")), Some(at.clone()), "the top of the tree it is in");
        assert_eq!(far_of(Path::new("/home/user/project")), None, "a folder whose name merely starts the same");
        assert_eq!(far_of(Path::new("D:/work/here")), None, "a folder of this PC");
        there(Path::new("/home/user/proj"), None);
        assert_eq!(far_of(Path::new("/home/user/proj")), None, "cleared, it answers for nothing");
        assert_eq!(sh_word("plain-word.txt"), "plain-word.txt");
        assert_eq!(sh_word("two words"), "'two words'");
        assert_eq!(sh_word(""), "''");
    }

    /// The settings a terminal is given, as a map, so a test can ask for one
    fn terminal(who: &As) -> std::collections::HashMap<String, String> {
        who.terminal_env().into_iter().collect()
    }

    /// The config pairs in a terminal's environment, as key and value together
    fn written(env: &std::collections::HashMap<String, String>) -> Vec<(String, String)> {
        // Read back the way git reads it: entries in single quotes, a quote
        // inside one written as '\''
        let all = env.get("GIT_CONFIG_PARAMETERS").cloned().unwrap_or_default();
        let mut pairs = Vec::new();
        let (mut one, mut inside, mut chars) = (String::new(), false, all.chars().peekable());
        while let Some(c) = chars.next() {
            match (c, inside) {
                ('\'', false) => inside = true,
                ('\'', true) => {
                    inside = false;
                    // '\'' : closed, a quote, opened again
                    if chars.peek() == Some(&'\\') {
                        chars.next();
                        chars.next();
                        chars.next();
                        one.push('\'');
                        inside = true;
                    } else {
                        let (k, v) = one.split_once('=').unwrap();
                        pairs.push((k.to_string(), v.to_string()));
                        one.clear();
                    }
                }
                (c, true) => one.push(c),
                _ => {}
            }
        }
        pairs
    }

    /// The settings reach a real git whole, quotes and all, and none of them
    /// travels under a name with KEY in it for a careful CLI to drop
    #[test]
    fn a_terminals_git_settings_are_one_variable_git_reads() {
        let said = config_parameters(&[
            ("user.name".into(), "Ada O'Neil".into()),
            ("credential.https://github.com.helper".into(), "!f() { echo 'x y'; }; f".into()),
        ]);
        let mut ask = std::process::Command::new("git");
        ask.args(["config", "--get", "user.name"]).current_dir(std::env::temp_dir()).env("GIT_CONFIG_PARAMETERS", &said);
        let Ok(out) = crate::detach_console(&mut ask).output() else { return };
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "Ada O'Neil");
        let mut ask = std::process::Command::new("git");
        ask.args(["config", "--get", "credential.https://github.com.helper"]).current_dir(std::env::temp_dir()).env("GIT_CONFIG_PARAMETERS", &said);
        let out = crate::detach_console(&mut ask).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "!f() { echo 'x y'; }; f");
        let who = As { name: Some("Ada".into()), email: Some("ada@example.test".into()), ..Default::default() };
        assert!(who.terminal_env().iter().all(|(k, _)| !k.contains("KEY")), "a setting travels under a name with KEY in it");
    }

    /// A git the person types signs in as the account -- for that server only.
    ///
    /// The helper list is emptied and refilled under the account's own server,
    /// so this machine's own sign-in (a credential manager holding another
    /// GitHub account, a work token for some other host) is untouched
    /// everywhere else. A git of ours empties the list outright, because that
    /// one command is here for this account and nothing else.
    #[test]
    fn a_terminal_signs_in_as_the_account_for_that_server_alone() {
        let who = As {
            auth: Auth::Token {
                host: "github.com".into(),
                login: "octocat".into(),
                token: "github_pat_x".into(),
            },
            account: Some("work".into()),
            name: Some("Alex Doe".into()),
            email: Some("alex@example.com".into()),
        };
        let env = terminal(&who);
        assert_eq!(env.get("SHIKISHA_GIT_TOKEN").map(String::as_str), Some("github_pat_x"));
        assert_eq!(env.get("GIT_SSH_COMMAND"), None, "a terminal keeps its own ssh");
        let pairs = written(&env);
        assert!(
            pairs.contains(&("credential.https://github.com.helper".into(), String::new())),
            "the machine's helpers are not cleared for that server: {pairs:?}"
        );
        assert!(
            pairs.iter().any(|(k, v)| k == "credential.https://github.com.helper" && v == TOKEN_HELPER),
            "the account's own helper is not there: {pairs:?}"
        );
        assert!(
            !pairs.iter().any(|(k, _)| k == "credential.helper"),
            "a helper with no server named would answer for every server: {pairs:?}"
        );
        assert!(pairs.contains(&("user.name".into(), "Alex Doe".into())));
        assert!(pairs.contains(&("user.email".into(), "alex@example.com".into())));
    }

    /// Nobody chose: the terminal is left exactly as it was.
    ///
    /// A terminal is where a person types git about anything at all, so an
    /// unanswered question must not turn into "this shell cannot sign in to
    /// anything"
    #[test]
    fn a_terminal_with_no_account_is_left_alone() {
        assert!(As::default().terminal_env().is_empty(), "git's own settings were touched");
        assert!(As::sealed().terminal_env().is_empty(), "a terminal was sealed off");
    }

    /// An SSH account reaches a terminal as its key, and there a passphrase
    /// can be typed. A git of ours must fail instead of waiting for one
    #[test]
    fn a_key_in_a_terminal_may_ask_for_its_passphrase() {
        let who = As { auth: Auth::Ssh { key: "C:/keys/id_ed25519".into() }, ..Default::default() };
        let env = terminal(&who);
        let ssh = env.get("GIT_SSH_COMMAND").cloned().unwrap_or_default();
        assert!(ssh.contains("-i 'C:/keys/id_ed25519'"), "the key is not the one chosen: {ssh}");
        assert!(!ssh.contains("BatchMode"), "a person at the keyboard cannot answer: {ssh}");
        assert!(
            who.settings(Whose::Ours).1.iter().any(|(k, v)| *k == "GIT_SSH_COMMAND" && v.contains("BatchMode=yes")),
            "a git nobody is watching would sit waiting for a passphrase"
        );
    }

    /// The PC's git, told which of its GitHub accounts to be. Nothing is
    /// emptied: this is the machine's own sign-in, pointed at one of the
    /// accounts it holds
    #[test]
    fn this_pc_as_one_of_its_accounts_only_names_the_user() {
        let who = As {
            auth: Auth::PcAs { host: "github.com".into(), login: "octocat".into() },
            ..Default::default()
        };
        assert_eq!(
            written(&terminal(&who)),
            vec![("credential.https://github.com.username".to_string(), "octocat".to_string())]
        );
    }

    #[test]
    fn a_command_line_is_split_without_a_shell() {
        assert_eq!(split_args("status --porcelain"), vec!["status", "--porcelain"]);
        assert_eq!(
            split_args("commit -m \"a message with spaces\""),
            vec!["commit", "-m", "a message with spaces"]
        );
        // An empty quoted word is a word: `git log --grep=""` means something
        assert_eq!(split_args("log --grep \"\""), vec!["log", "--grep", ""]);
        assert!(split_args("   ").is_empty());
        // Nothing here treats `;` or `&&` as a separator -- they are just
        // characters, and git will refuse them as arguments
        assert_eq!(split_args("status; rm -rf /").len(), 4);
    }

    /// The list as the settings hand it over
    fn guarded() -> Vec<String> {
        DEFAULT_PROTECTED.iter().map(|s| s.to_string()).collect()
    }

    /// Which branches are guarded is the project's answer, not ours.
    ///
    /// It began as two names written into this file, which is fine right up
    /// until somebody works alone on their own repository -- there, "make a
    /// branch first" is a rule with nobody on the other side of it.
    #[test]
    fn protected_branches_are_the_ones_the_project_named() {
        let out_of_the_box = guarded();
        assert!(is_protected("main", &out_of_the_box));
        assert!(is_protected("master", &out_of_the_box));
        assert!(!is_protected("feature/two", &out_of_the_box));

        // Alone on your own repository, nothing is guarded -- said by leaving
        // the list empty
        assert!(!is_protected("main", &[]));

        // A project that shares other branches names its own
        let theirs = ["develop".to_string(), "release/*".to_string()];
        assert!(is_protected("develop", &theirs));
        assert!(is_protected("release/1.0", &theirs));
        assert!(is_protected("release/", &theirs), "* matches even when there is nothing");
        assert!(!is_protected("main", &theirs), "what was not written is not guarded");
        assert!(!is_protected("hotfix/release/1.0", &theirs), "it matches from the start");

        // `*` is the whole of the language. Everything else is the name
        // itself, because a branch really can be called `v1.0+fix`
        let odd = ["v1.0+fix".to_string(), "*/wip".to_string()];
        assert!(is_protected("v1.0+fix", &odd));
        assert!(!is_protected("v1Z0+fix", &odd), ". is only ever .");
        assert!(is_protected("team/wip", &odd));
        assert!(!is_protected("wip", &odd), "the / before * is part of the name");
        assert!(is_protected("anything at all", &["*".to_string()]), "* alone guards everything");

        // Spaces around a name are somebody typing a list, not a branch
        assert!(is_protected("main", &[" main ".to_string()]));
    }

    /// A repository of its own, thrown away afterwards. `None` when this
    /// machine has no git, which is a reason to skip rather than to fail
    fn scratch_repo(tag: &str) -> Option<std::path::PathBuf> {
        let dir = std::env::temp_dir()
            .join(format!("shikisha-git-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).ok()?;
        run(&dir, &["init", "-b", "main"]).ok()?;
        run(&dir, &["config", "user.email", "test@example.invalid"]).ok()?;
        run(&dir, &["config", "user.name", "test"]).ok()?;
        Some(dir)
    }

    /// A repository with one committed file, for the throwing-away tests
    fn discard_repo(tag: &str) -> Option<std::path::PathBuf> {
        let dir = scratch_repo(tag)?;
        std::fs::write(dir.join("kept.txt"), "one\n").unwrap();
        run(&dir, &["add", "."]).unwrap();
        run(&dir, &["commit", "-qm", "one"]).unwrap();
        Some(dir)
    }

    /// From the working list, only the half that is not in the next commit goes.
    ///
    /// Staging one piece of a file and throwing away the rest is the whole
    /// reason the two lists are separate. A discard that reached back to the
    /// last commit would quietly take the staged half with it
    #[test]
    fn the_working_side_goes_back_to_the_way_it_is_staged() {
        let Some(dir) = discard_repo("drop-work") else { return };
        std::fs::write(dir.join("kept.txt"), "two\n").unwrap();
        stage(&dir, &["kept.txt".into()]).unwrap();
        std::fs::write(dir.join("kept.txt"), "three\n").unwrap();
        discard(&dir, &["kept.txt".into()], false).unwrap();
        // Trimmed: a machine told to convert line endings writes its own
        assert_eq!(
            std::fs::read_to_string(dir.join("kept.txt")).unwrap().trim(),
            "two",
            "the staged half went too"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// From the staged list there is no half to keep: the file goes back to the
    /// last commit, and what was added to the next one goes with it
    #[test]
    fn the_staged_side_goes_back_to_the_last_commit() {
        let Some(dir) = discard_repo("drop-staged") else { return };
        std::fs::write(dir.join("kept.txt"), "two\n").unwrap();
        stage(&dir, &["kept.txt".into()]).unwrap();
        std::fs::write(dir.join("kept.txt"), "three\n").unwrap();
        discard(&dir, &["kept.txt".into()], true).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("kept.txt")).unwrap().trim(), "one");
        assert!(status(&dir).unwrap().is_empty(), "something is still listed as changed");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A file git has never seen has nothing to be put back from, so the only
    /// way to take its change away is to take the file away -- and a file the
    /// project ignores is not part of anybody's change, so it stays
    #[test]
    fn a_file_git_never_saw_is_taken_off_the_disk_and_an_ignored_one_is_not() {
        let Some(dir) = discard_repo("drop-new") else { return };
        std::fs::write(dir.join(".gitignore"), "built/\n").unwrap();
        run(&dir, &["add", ".gitignore"]).unwrap();
        run(&dir, &["commit", "-qm", "ignore"]).unwrap();
        std::fs::write(dir.join("new.txt"), "mine\n").unwrap();
        std::fs::create_dir_all(dir.join("built")).unwrap();
        std::fs::write(dir.join("built/out.bin"), "made\n").unwrap();
        // One inside a folder git has never seen either: the file goes, the
        // folder is not what was named
        std::fs::create_dir_all(dir.join("fresh")).unwrap();
        std::fs::write(dir.join("fresh/deep.txt"), "mine\n").unwrap();
        discard(&dir, &["new.txt".into(), "fresh/deep.txt".into()], false).unwrap();
        assert!(!dir.join("new.txt").exists(), "the new file is still there");
        assert!(!dir.join("fresh/deep.txt").exists(), "the one in a new folder is still there");
        assert!(dir.join("built/out.bin").exists(), "what the project ignores was thrown away");
        assert!(dir.join("kept.txt").exists(), "a file nobody named was thrown away");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Added to the next commit and never committed: it comes out of the
    /// commit and off the disk, because there is nothing to put in its place
    #[test]
    fn a_file_added_to_the_next_commit_and_no_further_goes_entirely() {
        let Some(dir) = discard_repo("drop-added") else { return };
        std::fs::write(dir.join("new.txt"), "mine\n").unwrap();
        stage(&dir, &["new.txt".into()]).unwrap();
        discard(&dir, &["new.txt".into()], true).unwrap();
        assert!(!dir.join("new.txt").exists(), "the file is still on the disk");
        assert!(status(&dir).unwrap().is_empty(), "it is still in the next commit");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A rename is an add and a delete at once, so undoing it is both: the new
    /// name goes and the old name comes back
    #[test]
    fn throwing_away_a_rename_brings_the_old_name_back() {
        let Some(dir) = discard_repo("drop-rename") else { return };
        run(&dir, &["mv", "kept.txt", "moved.txt"]).unwrap();
        let named = status(&dir).unwrap();
        let Some(row) = named.iter().find(|r| r.index == 'R') else {
            // git decides for itself whether it sees a rename; where it did
            // not, there is nothing about renames to check here
            let _ = std::fs::remove_dir_all(&dir);
            return;
        };
        assert_eq!(row.from.as_deref(), Some("kept.txt"));
        discard(&dir, &["moved.txt".into()], true).unwrap();
        assert!(!dir.join("moved.txt").exists(), "the new name is still there");
        assert!(dir.join("kept.txt").exists(), "the old name did not come back");
        assert!(status(&dir).unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A file whose name is a pattern is a file. Read as a pattern, what goes
    /// reaches past the row somebody pressed -- which on the one road here that
    /// deletes is the difference between one file and the folder
    #[test]
    fn a_name_that_looks_like_a_pattern_takes_only_itself() {
        let Some(dir) = discard_repo("drop-glob") else { return };
        // A name git will accept on every machine, and still a pattern
        std::fs::write(dir.join("a[1].txt"), "mine\n").unwrap();
        std::fs::write(dir.join("a1.txt"), "mine too\n").unwrap();
        discard(&dir, &["a[1].txt".into()], false).unwrap();
        assert!(!dir.join("a[1].txt").exists(), "the file named was not thrown away");
        assert!(dir.join("a1.txt").exists(), "the name was read as a pattern");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A file git has marked as unmerged is left alone: which side to keep is
    /// a question, and one entry in a menu is not where it is answered
    #[test]
    fn a_conflict_is_not_thrown_away_by_this_road() {
        let Some(dir) = discard_repo("drop-conflict") else { return };
        run(&dir, &["checkout", "-q", "-b", "other"]).unwrap();
        std::fs::write(dir.join("kept.txt"), "theirs\n").unwrap();
        run(&dir, &["commit", "-qam", "theirs"]).unwrap();
        run(&dir, &["checkout", "-q", "main"]).unwrap();
        std::fs::write(dir.join("kept.txt"), "ours\n").unwrap();
        run(&dir, &["commit", "-qam", "ours"]).unwrap();
        let _ = run(&dir, &["merge", "other"]);
        assert!(status(&dir).unwrap().iter().any(|r| r.conflicted()), "nothing is in conflict");
        assert!(discard_steps(&dir, &["kept.txt".into()], false).is_empty(), "a conflict would be run over");
        let err = discard(&dir, &["kept.txt".into()], false).unwrap_err();
        assert!(!err.to_string().is_empty());
        assert!(std::fs::read_to_string(dir.join("kept.txt")).unwrap().contains("<<<<<<<"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// What the screen shows and what runs are one list. The screen is given
    /// these very words, and this same list is what is handed to git
    #[test]
    fn what_is_shown_is_what_runs() {
        let Some(dir) = discard_repo("drop-said") else { return };
        std::fs::write(dir.join("kept.txt"), "two\n").unwrap();
        std::fs::write(dir.join("new.txt"), "mine\n").unwrap();
        let steps = discard_steps(&dir, &["kept.txt".into(), "new.txt".into()], false);
        let lines = said(&steps);
        assert_eq!(lines.len(), 2, "put back and taken away are two commands: {lines:?}");
        assert!(lines[0].contains(":(literal)kept.txt"), "{lines:?}");
        assert!(lines[1].starts_with("git clean --force -d --quiet -- :(literal)new.txt"), "{lines:?}");
        assert!(!lines.iter().any(|l| l.contains(" -x")), "what the project ignores is in reach: {lines:?}");
        assert_eq!(discard(&dir, &["kept.txt".into(), "new.txt".into()], false).unwrap(), lines);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A replace across a project changes thousands of files, and "stage all"
    /// names every one of them. More than a command line holds is git asked
    /// several times, each time with what fits -- not one git that never
    /// starts because its command line is too long
    #[test]
    fn thousands_of_files_are_staged_unstaged_and_thrown_away() {
        let Some(dir) = discard_repo("many") else { return };
        let deep = "a-folder-name-long-enough-to-matter/and-another-one-under-it";
        std::fs::create_dir_all(dir.join(deep)).unwrap();
        let paths: Vec<String> = (0..3000).map(|i| format!("{deep}/generated-file-number-{i:05}.txt")).collect();
        let line: usize = paths.iter().map(|p| p.len() + 1).sum();
        assert!(line > 32_767, "the names fit on one command line ({line}), which checks nothing");
        for p in &paths {
            std::fs::write(dir.join(p), "new\n").unwrap();
        }
        stage(&dir, &paths).unwrap();
        let rows = status(&dir).unwrap();
        assert_eq!(rows.iter().filter(|r| r.index == 'A').count(), paths.len(), "not every file was staged");
        unstage(&dir, &paths).unwrap();
        assert!(status(&dir).unwrap().iter().all(|r| r.index == '?'), "a file is still staged");
        let steps = discard_steps(&dir, &paths, false);
        assert!(steps.len() > 1, "one command for all of them: {}", steps.len());
        assert!(steps.iter().all(|s| s.iter().map(|w| w.len() + 1).sum::<usize>() < 30_000), "a command too long to start");
        discard(&dir, &paths, false).unwrap();
        assert!(status(&dir).unwrap().is_empty(), "a file was left");
        assert!(dir.join("kept.txt").exists(), "a file nobody named was thrown away");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// What git's credential machinery hands out for a server, asked the way
    /// git asks it before a fetch
    fn credential_for(dir: &Path, host: &str, who: &As) -> Option<String> {
        run_as(
            dir,
            &["credential", "fill"],
            &format!("protocol=https\nhost={host}\n\n"),
            LIMIT,
            who,
        )
        .ok()
    }

    /// Asking a folder about a repository when git is not on the PC says that
    /// git is not on the PC, not that the folder is not a repository
    #[test]
    fn a_missing_git_is_said_as_a_missing_git() {
        let err = anyhow::Error::new(NotInstalled);
        assert!(is_not_installed(&err));
        assert!(!is_not_installed(&anyhow::anyhow!("anything else")));
        assert!(!err.to_string().is_empty());
    }

    /// A bare server, a clone of it to work in, and a branch cut from its main
    /// the way a worktree's is -- for the catching-up tests below
    fn catch_up_setup(tag: &str) -> Option<(std::path::PathBuf, std::path::PathBuf, std::path::PathBuf)> {
        let seed = scratch_repo(&format!("{tag}-seed"))?;
        std::fs::write(seed.join("a.txt"), "one\n").unwrap();
        run(&seed, &["add", "."]).unwrap();
        run(&seed, &["commit", "-m", "one"]).unwrap();
        let tmp = std::env::temp_dir();
        let far = tmp.join(format!("shikisha-git-{}-{tag}-far", std::process::id()));
        let near = tmp.join(format!("shikisha-git-{}-{tag}-near", std::process::id()));
        let _ = std::fs::remove_dir_all(&far);
        let _ = std::fs::remove_dir_all(&near);
        run(&seed, &["clone", "-q", "--bare", &seed.display().to_string(), &far.display().to_string()]).unwrap();
        run(&seed, &["clone", "-q", &far.display().to_string(), &near.display().to_string()]).unwrap();
        for d in [&near, &seed] {
            run(d, &["config", "user.email", "test@example.invalid"]).unwrap();
            run(d, &["config", "user.name", "test"]).unwrap();
        }
        run(&seed, &["remote", "add", "far", &far.display().to_string()]).unwrap();
        run(&near, &["checkout", "-q", "-b", "work", "--no-track", "origin/main"]).unwrap();
        Some((seed, far, near))
    }

    /// The server's main moves on while the local main stays behind
    fn catch_up_advance(seed: &Path, file: &str, text: &str) {
        std::fs::write(seed.join(file), text).unwrap();
        run(seed, &["add", "."]).unwrap();
        run(seed, &["commit", "-qm", "far"]).unwrap();
        run(seed, &["push", "-q", "far", "main"]).unwrap();
    }

    /// A branch that went in squashed is seen to have gone in, and asking
    /// leaves nothing behind in the repository
    #[test]
    fn asking_whether_a_branch_went_in_leaves_the_repository_as_it_was() {
        // In a folder whose name has in it what a list of folders is cut at
        let Some((seed, _far, near)) = catch_up_setup(if cfg!(windows) { "apart;two" } else { "apart:two" }) else { return };
        assert_eq!(one_alternate(Path::new("/plain/objects")), std::ffi::OsString::from("/plain/objects"));
        // The work, on its branch...
        std::fs::write(near.join("b.txt"), "the work\n").unwrap();
        run(&near, &["add", "."]).unwrap();
        run(&near, &["commit", "-qm", "the work"]).unwrap();
        // ...and the same change on the server's main as a commit of its
        // own (a squash merge), beside another change made there meanwhile
        catch_up_advance(&seed, "c.txt", "something else\n");
        std::fs::write(seed.join("b.txt"), "the work\n").unwrap();
        run(&seed, &["add", "."]).unwrap();
        run(&seed, &["commit", "-qm", "the work, squashed"]).unwrap();
        run(&seed, &["push", "-q", "far", "main"]).unwrap();
        run(&near, &["fetch", "-q"]).unwrap();
        let objects = || run(&near, &["count-objects", "-v"]).unwrap();
        let before = objects();
        assert_eq!(integrated_into(&near, "work").as_deref(), Some("origin/main"), "a branch that went in squashed is not seen to have");
        assert_eq!(objects(), before, "asking wrote into the repository");
        // One that did not go in is still told apart
        std::fs::write(near.join("d.txt"), "not merged\n").unwrap();
        run(&near, &["add", "."]).unwrap();
        run(&near, &["commit", "-qm", "more work"]).unwrap();
        let before = objects();
        assert_eq!(integrated_into(&near, "work"), None);
        assert_eq!(objects(), before, "asking wrote into the repository");
    }

    /// What is kept of whether a branch went in follows the merge settings
    /// and the attributes that choose a file's merge driver: changed, the
    /// question is worked out again
    #[test]
    fn whether_a_branch_went_in_is_asked_again_when_its_merge_settings_change() {
        let Some((seed, _far, near)) = catch_up_setup("drivers") else { return };
        std::fs::write(near.join("b.txt"), "mine\n").unwrap();
        run(&near, &["add", "."]).unwrap();
        run(&near, &["commit", "-qm", "mine"]).unwrap();
        std::fs::write(seed.join("b.txt"), "theirs\n").unwrap();
        run(&seed, &["add", "."]).unwrap();
        run(&seed, &["commit", "-qm", "theirs"]).unwrap();
        run(&seed, &["push", "-q", "far", "main"]).unwrap();
        run(&near, &["fetch", "-q"]).unwrap();
        assert_eq!(integrated_into(&near, "work"), None, "two sides of one line went in");
        // A driver that keeps the base's side: merging gives the base
        run(&near, &["config", "merge.keep.driver", "true"]).unwrap();
        std::fs::write(near.join(".gitattributes"), "b.txt merge=keep\n").unwrap();
        let with_driver = integrated_into(&near, "work");
        // Taken away again: the conflict is back, whatever was kept
        std::fs::remove_file(near.join(".gitattributes")).unwrap();
        run(&near, &["config", "--unset", "merge.keep.driver"]).unwrap();
        assert_eq!(integrated_into(&near, "work"), None, "the answer under the driver was kept after it went");
        // Where git reads the attributes for this merge, the driver made it
        // the base's; where it does not, it was never kept as anything else
        if with_driver.is_some() {
            assert_eq!(with_driver.as_deref(), Some("origin/main"));
        }
    }

    /// A checkout that cut a branch and saw it merged goes home: onto the
    /// branch it went into, named without its server, with what went in
    #[test]
    fn going_back_lands_on_the_base_with_what_went_in() {
        let Some((seed, far, near)) = catch_up_setup("back") else { return };
        // The pull request merged on the server: its main has the work now
        std::fs::write(near.join("b.txt"), "merged\n").unwrap();
        run(&near, &["add", "."]).unwrap();
        run(&near, &["commit", "-qm", "the work"]).unwrap();
        run(&near, &["push", "-q", "origin", "work:main"]).unwrap();
        run(&near, &["fetch", "-q"]).unwrap();
        assert_eq!(integrated_into(&near, "work").as_deref(), Some("origin/main"));
        // The local main is still where it was cloned, behind the server's
        back_to(&near, "origin/main", &As::default()).unwrap();
        assert_eq!(branch(&near).unwrap().as_deref(), Some("main"));
        // Line endings are what checkout writes on this system
        assert_eq!(std::fs::read_to_string(near.join("b.txt")).unwrap().trim_end(), "merged", "what went in is not here");
        for d in [&near, &far, &seed] { let _ = std::fs::remove_dir_all(d); }
    }

    #[test]
    fn catching_up_is_refused_with_uncommitted_work_and_changes_nothing() {
        let Some((seed, far, near)) = catch_up_setup("cu-dirty") else { return };
        record_base(&near, "work", "origin/main").unwrap();
        catch_up_advance(&seed, "b.txt", "new\n");
        std::fs::write(near.join("a.txt"), "mine\n").unwrap();
        let head = run(&near, &["rev-parse", "HEAD"]).unwrap();
        let err = catch_up(&near, "origin/main", &As::default()).unwrap_err();
        assert!(matches!(err.downcast_ref::<CatchUpStop>(), Some(CatchUpStop::Dirty)), "{err}");
        assert_eq!(run(&near, &["rev-parse", "HEAD"]).unwrap(), head, "the branch moved");
        assert_eq!(std::fs::read_to_string(near.join("a.txt")).unwrap(), "mine\n", "the work was touched");
        for d in [&near, &far, &seed] { let _ = std::fs::remove_dir_all(d); }
    }

    /// A branch written down as cut from `origin/HEAD` -- a worktree on another
    /// machine made with no base named -- brings in the branch the server's
    /// default is, not a branch called HEAD that the server does not have
    #[test]
    fn catching_up_from_the_servers_default_fetches_the_branch_it_is() {
        let Some((seed, far, near)) = catch_up_setup("cu-head") else { return };
        let steps = said(&catch_up_steps(&near, "origin/HEAD"));
        assert_eq!(
            steps,
            vec!["git fetch origin +refs/heads/main:refs/remotes/origin/main".to_string(), "git merge --no-edit origin/main".to_string()],
            "a branch named HEAD is asked of the server"
        );
        catch_up_advance(&seed, "b.txt", "new\n");
        catch_up(&near, "origin/HEAD", &As::default()).unwrap();
        assert_eq!(std::fs::read_to_string(near.join("b.txt")).unwrap().trim_end(), "new", "the latest was not brought in");
        for d in [&near, &far, &seed] { let _ = std::fs::remove_dir_all(d); }
    }

    #[test]
    fn a_base_not_written_down_is_none_and_one_chosen_is_kept() {
        let Some((seed, far, near)) = catch_up_setup("cu-base") else { return };
        assert_eq!(recorded_base(&near, "work"), None);
        assert!(remote_branches(&near).unwrap().contains(&"origin/main".to_string()));
        record_base(&near, "work", "origin/main").unwrap();
        assert_eq!(recorded_base(&near, "work").as_deref(), Some("origin/main"));
        assert_eq!(
            said(&catch_up_steps(&near, "origin/main")),
            vec!["git fetch origin +refs/heads/main:refs/remotes/origin/main".to_string(),
                 "git merge --no-edit origin/main".to_string()]
        );
        for d in [&near, &far, &seed] { let _ = std::fs::remove_dir_all(d); }
    }

    #[test]
    fn the_latest_on_the_server_comes_in_even_when_the_local_main_is_old() {
        let Some((seed, far, near)) = catch_up_setup("cu-latest") else { return };
        catch_up_advance(&seed, "b.txt", "new\n");
        catch_up_advance(&seed, "c.txt", "newer\n");
        // The local main is where it was cloned, two commits behind the server
        let local_main = run(&near, &["rev-parse", "main"]).unwrap();
        assert_eq!(catch_up(&near, "origin/main", &As::default()).unwrap(), 2);
        assert!(near.join("c.txt").exists(), "the server's latest did not come in");
        assert_eq!(run(&near, &["rev-parse", "main"]).unwrap(), local_main, "the local main was used or moved");
        assert_eq!(catch_up(&near, "origin/main", &As::default()).unwrap(), 0, "a second time there is nothing new");
        for d in [&near, &far, &seed] { let _ = std::fs::remove_dir_all(d); }
    }

    #[test]
    fn a_conflict_stops_where_the_merge_stopped_and_names_the_files() {
        let Some((seed, far, near)) = catch_up_setup("cu-conflict") else { return };
        std::fs::write(near.join("a.txt"), "mine\n").unwrap();
        run(&near, &["commit", "-qam", "mine"]).unwrap();
        catch_up_advance(&seed, "a.txt", "theirs\n");
        let err = catch_up(&near, "origin/main", &As::default()).unwrap_err();
        match err.downcast_ref::<CatchUpStop>() {
            Some(CatchUpStop::Conflict { base, files }) => {
                assert_eq!(base, "origin/main");
                assert_eq!(files, &vec!["a.txt".to_string()]);
            }
            other => panic!("not a conflict: {other:?} {err}"),
        }
        let merging = run(&near, &["rev-parse", "-q", "--verify", "MERGE_HEAD"]);
        assert!(merging.is_ok(), "the merge was not left where it stopped");
        assert!(merging_in(&near, "origin/main"), "the stopped merge is not told apart as this one");
        assert!(!merging_in(&near, "main"), "another branch was taken for the one being merged");
        for d in [&near, &far, &seed] { let _ = std::fs::remove_dir_all(d); }
    }

    /// A pull request's branch: what was pushed of it is fetched first, and
    /// shown as a step of its own
    #[test]
    fn a_pull_requests_branch_is_fetched_before_its_base_is_merged() {
        let Some((seed, far, near)) = catch_up_setup("cu-pr-steps") else { return };
        assert_eq!(
            said(&catch_up_steps_for(&near, Some("work"), "origin/main")),
            vec!["git fetch origin +refs/heads/work:refs/remotes/origin/work".to_string(),
                 "git fetch origin +refs/heads/main:refs/remotes/origin/main".to_string(),
                 "git merge --no-edit origin/main".to_string()]
        );
        for d in [&near, &far, &seed] { let _ = std::fs::remove_dir_all(d); }
    }

    /// Merged into a folder behind what was pushed, the result could not be
    /// pushed back: refused, and nothing is touched
    #[test]
    fn a_folder_behind_its_pushed_branch_is_refused_before_the_merge() {
        let Some((seed, far, near)) = catch_up_setup("cu-pr-behind") else { return };
        std::fs::write(near.join("w.txt"), "pushed\n").unwrap();
        run(&near, &["add", "."]).unwrap();
        run(&near, &["commit", "-qm", "pushed"]).unwrap();
        run(&near, &["push", "-q", "origin", "work"]).unwrap();
        run(&near, &["reset", "-q", "--hard", "HEAD~1"]).unwrap();
        catch_up_advance(&seed, "b.txt", "new\n");
        let head = run(&near, &["rev-parse", "HEAD"]).unwrap();
        let err = catch_up_for(&near, Some("work"), "origin/main", &As::default()).unwrap_err();
        match err.downcast_ref::<CatchUpStop>() {
            Some(CatchUpStop::Behind { branch, count }) => {
                assert_eq!(branch, "origin/work");
                assert_eq!(*count, 1);
            }
            other => panic!("not refused as behind: {other:?} {err}"),
        }
        assert_eq!(run(&near, &["rev-parse", "HEAD"]).unwrap(), head, "the branch moved");
        assert!(!near.join("b.txt").exists(), "the base was merged anyway");
        // Up to date with what was pushed, the same call brings the base in
        run(&near, &["merge", "-q", "--ff-only", "origin/work"]).unwrap();
        assert_eq!(catch_up_for(&near, Some("work"), "origin/main", &As::default()).unwrap(), 1);
        for d in [&near, &far, &seed] { let _ = std::fs::remove_dir_all(d); }
    }

    /// A push refused because the branch follows one of another name says
    /// both names and both ways out, not git's page about push.default
    #[test]
    fn a_push_to_a_branch_of_another_name_is_said_plainly() {
        let Some(seed) = scratch_repo("othername-seed") else { return };
        std::fs::write(seed.join("a.txt"), "one\n").unwrap();
        run(&seed, &["add", "."]).unwrap();
        run(&seed, &["commit", "-m", "one"]).unwrap();
        let far = std::env::temp_dir().join(format!("shikisha-git-{}-othername-far", std::process::id()));
        let near = std::env::temp_dir().join(format!("shikisha-git-{}-othername-near", std::process::id()));
        let _ = std::fs::remove_dir_all(&far);
        let _ = std::fs::remove_dir_all(&near);
        run(&seed, &["clone", "-q", "--bare", &seed.display().to_string(), &far.display().to_string()]).unwrap();
        run(&seed, &["clone", "-q", &far.display().to_string(), &near.display().to_string()]).unwrap();
        run(&near, &["config", "user.email", "test@example.invalid"]).unwrap();
        run(&near, &["config", "user.name", "test"]).unwrap();
        run(&near, &["config", "push.default", "simple"]).unwrap();
        run(&near, &["checkout", "-q", "-b", "feature", "--track", "origin/main"]).unwrap();
        std::fs::write(near.join("a.txt"), "two\n").unwrap();
        run(&near, &["commit", "-qam", "two"]).unwrap();

        let err = push(&near, &As::default()).unwrap_err();
        let said = err.downcast_ref::<PushNameMismatch>().expect("the refusal is not recognised");
        assert_eq!((said.branch.as_str(), said.remote.as_str(), said.target.as_str()), ("feature", "origin", "main"));
        let text = err.to_string();
        assert!(text.contains("feature") && text.contains("origin/main"), "{text}");
        assert!(!text.contains("push.default"), "git's own page came through: {text}");
        let _ = std::fs::remove_dir_all(&near);
        let _ = std::fs::remove_dir_all(&far);
        let _ = std::fs::remove_dir_all(&seed);
    }

    /// A pull refused because it would write over uncommitted work names the
    /// files in the way, and nothing but them
    #[test]
    fn a_pull_in_the_way_of_uncommitted_work_names_the_files() {
        let Some(far) = scratch_repo("blocked-far") else { return };
        for f in ["a.txt", "b.txt"] {
            std::fs::write(far.join(f), "one\n").unwrap();
        }
        run(&far, &["add", "."]).unwrap();
        run(&far, &["commit", "-m", "one"]).unwrap();
        let near = std::env::temp_dir().join(format!("shikisha-git-{}-blocked-near", std::process::id()));
        let _ = std::fs::remove_dir_all(&near);
        run(&far, &["clone", "-q", &far.display().to_string(), &near.display().to_string()]).unwrap();

        // There: a.txt changes. Here: a.txt and b.txt are edited, not committed
        std::fs::write(far.join("a.txt"), "far\n").unwrap();
        run(&far, &["commit", "-am", "far"]).unwrap();
        std::fs::write(near.join("a.txt"), "near\n").unwrap();
        std::fs::write(near.join("b.txt"), "near\n").unwrap();

        let err = pull(&near, &As::default()).unwrap_err();
        let blocked = err.downcast_ref::<PullBlocked>().expect("the refusal is not recognised");
        assert_eq!(blocked.0, vec!["a.txt".to_string()], "only the file in the way is named");
        assert!(err.to_string().contains("a.txt"), "{err}");

        // Out of the way, the same pull goes through
        run(&near, &["checkout", "--", "a.txt"]).unwrap();
        pull(&near, &As::default()).expect("the pull still fails with nothing in the way");
        let _ = std::fs::remove_dir_all(&near);
        let _ = std::fs::remove_dir_all(&far);
    }

    /// A branch that follows nothing still pulls: what came in elsewhere is
    /// taken from the branch of its own name on the server.
    ///
    /// The screen offers the pull, because it counts against that branch. A
    /// bare `git pull` has nothing to read there and answers "there is no
    /// tracking information for the current branch", so where to pull from is
    /// said outright
    #[test]
    fn a_branch_that_follows_nothing_pulls_from_its_own_name() {
        let Some(far) = scratch_repo("byname-far") else { return };
        std::fs::write(far.join("a.txt"), "one
").unwrap();
        run(&far, &["add", "."]).unwrap();
        run(&far, &["commit", "-m", "one"]).unwrap();
        let near = std::env::temp_dir().join(format!("shikisha-git-{}-byname-near", std::process::id()));
        let _ = std::fs::remove_dir_all(&near);
        run(&far, &["clone", "-q", &far.display().to_string(), &near.display().to_string()]).unwrap();
        run(&near, &["config", "user.email", "test@example.invalid"]).unwrap();
        run(&near, &["config", "user.name", "test"]).unwrap();

        // A branch made here, sent from a terminal with no --set-upstream
        run(&near, &["checkout", "-q", "-b", "side"]).unwrap();
        run(&near, &["push", "-q", &far.display().to_string(), "side:side"]).unwrap();
        run(&near, &["fetch", "-q"]).unwrap();
        assert!(run(&near, &["rev-parse", "@{upstream}"]).is_err(), "it follows something after all");

        // A commit arrives on that branch over there
        run(&far, &["checkout", "-q", "side"]).unwrap();
        std::fs::write(far.join("b.txt"), "theirs
").unwrap();
        run(&far, &["add", "."]).unwrap();
        run(&far, &["commit", "-m", "theirs"]).unwrap();
        run(&near, &["fetch", "-q"]).unwrap();
        assert_eq!(
            upstream(&near).unwrap().map(|f| (f.name, f.ahead, f.behind)),
            Some(("origin/side".to_string(), 0, 1)),
            "the screen would not offer a pull at all"
        );

        pull(&near, &As::default()).expect("a branch that follows nothing cannot pull");
        assert!(near.join("b.txt").is_file(), "what was pulled did not arrive");
        let _ = std::fs::remove_dir_all(&near);
        let _ = std::fs::remove_dir_all(&far);
    }

    #[test]
    fn a_failure_is_not_buried_under_line_ending_notes() {
        let said = "warning: in the working copy of 'a.md', LF will be replaced by CRLF the next time Git touches it\n\
                    error: something real\n\
                    warning: in the working copy of 'b.rs', CRLF will be replaced by LF the next time Git touches it";
        assert_eq!(without_line_ending_notes(said), "error: something real");
    }

    /// A branch that follows another says how many commits each side has that
    /// the other does not; one that follows nothing is compared with the
    /// branch of its own name on the server, and says nothing only when there
    /// is no such branch either
    #[test]
    fn a_branch_counts_what_it_has_to_send_and_to_take() {
        let Some(far) = scratch_repo("upstream-far") else { return };
        std::fs::write(far.join("a.txt"), "one").unwrap();
        run(&far, &["add", "."]).unwrap();
        run(&far, &["commit", "-m", "one"]).unwrap();
        let near = std::env::temp_dir().join(format!("shikisha-git-{}-upstream-near", std::process::id()));
        let _ = std::fs::remove_dir_all(&near);
        run(&far, &["clone", "-q", &far.display().to_string(), &near.display().to_string()]).unwrap();
        run(&near, &["config", "user.email", "test@example.invalid"]).unwrap();
        run(&near, &["config", "user.name", "test"]).unwrap();
        // The commit is whatever that branch is at; the counts are what this
        // is about, so it is filled in from the answer
        let follows = |name: &str, ahead, behind, tracked| {
            Some(Follows { name: name.to_string(), ahead, behind, tracked, sha: String::new() })
        };
        let said = |dir: &std::path::Path| {
            upstream(dir).unwrap().map(|mut f| {
                assert_eq!(f.sha, commit_at(dir, &f.name), "the commit is not the one that branch is at");
                assert_eq!(f.sha.len(), 40, "a commit is not a commit: {:?}", f.sha);
                f.sha = String::new();
                f
            })
        };
        assert_eq!(said(&near), follows("origin/main", 0, 0, true));

        // Two commits here, one there
        for n in ["two", "three"] {
            std::fs::write(near.join("a.txt"), n).unwrap();
            run(&near, &["commit", "-am", n]).unwrap();
        }
        std::fs::write(far.join("b.txt"), "far").unwrap();
        run(&far, &["add", "."]).unwrap();
        run(&far, &["commit", "-m", "far"]).unwrap();
        assert_eq!(said(&near), follows("origin/main", 2, 0, true), "not fetched yet");
        run(&near, &["fetch", "-q"]).unwrap();
        assert_eq!(said(&near), follows("origin/main", 2, 1, true));

        run(&near, &["checkout", "-q", "-b", "alone"]).unwrap();
        assert_eq!(said(&near), None, "a branch never pushed is compared with something");

        // Sent from elsewhere without being set to follow anything -- a push
        // from a terminal with no `--set-upstream`. The work is on the server,
        // and the screen that only asked what the branch follows said it had
        // never been pushed
        std::fs::write(near.join("c.txt"), "alone").unwrap();
        run(&near, &["add", "."]).unwrap();
        run(&near, &["commit", "-m", "alone"]).unwrap();
        run(&near, &["push", "-q", &far.display().to_string(), "alone:alone"]).unwrap();
        run(&near, &["fetch", "-q"]).unwrap();
        assert!(
            run(&near, &["rev-parse", "--abbrev-ref", "@{upstream}"]).is_err(),
            "the branch follows something after all, so this proves nothing"
        );
        assert_eq!(
            said(&near),
            follows("origin/alone", 0, 0, false),
            "the branch of its own name on the server was not found"
        );
        // ...and one commit later it is a push, not a first publish
        std::fs::write(near.join("c.txt"), "more").unwrap();
        run(&near, &["commit", "-am", "more"]).unwrap();
        assert_eq!(said(&near), follows("origin/alone", 1, 0, false));
        let _ = std::fs::remove_dir_all(&near);
        let _ = std::fs::remove_dir_all(&far);
    }

    #[test]
    fn a_token_account_answers_its_own_server_and_no_other() {
        let Some(dir) = scratch_repo("token") else { return };
        let who = As {
            auth: Auth::Token {
                host: "github.com".into(),
                login: "someone".into(),
                token: "tok$en 'with' \"quotes\"".into(),
            },
            ..Default::default()
        };
        let said = credential_for(&dir, "github.com", &who).expect("the token is handed to its server");
        assert!(said.contains("username=someone"), "{said}");
        assert!(said.contains("password=tok$en 'with' \"quotes\""), "the token arrives whole: {said}");
        // Another server gets nothing, and with nobody to ask, git gives up
        // rather than answering with the token or anything else
        assert!(
            credential_for(&dir, "gitlab.example", &who).is_none_or(|s| !s.contains("tok$en")),
            "the token went to a server it is not for"
        );
    }

    /// The PC's git told which account to be: the name reaches the credential
    /// helper for that server, and a helper asked about any other server is
    /// handed whatever git on this machine would hand it
    #[test]
    fn the_pcs_git_is_told_its_account_for_that_server_only() {
        let Some(dir) = scratch_repo("pcas") else { return };
        let who = As {
            auth: Auth::PcAs { host: "github.com".into(), login: "octo-cat".into() },
            ..Default::default()
        };
        let named = |url: &str| {
            run_as(&dir, &["config", "--get-urlmatch", "credential.username", url], "", LIMIT, &who)
                .map(|s| s.trim().to_string())
                .unwrap_or_default()
        };
        assert_eq!(named("https://github.com/owner/repo.git"), "octo-cat");
        assert_ne!(named("https://gitlab.example/owner/repo.git"), "octo-cat");
    }

    /// A clone GitHub answers "not found" is said as which account could not
    /// open which repository -- the address named without any sign-in in it
    /// -- and a clone that failed for another reason is left in git's words
    #[test]
    fn a_refused_clone_names_the_account_and_the_repository() {
        let said = "remote: Repository not found.
fatal: repository 'https://github.com/te0ai/helloworld.git/' not found";
        let who = crate::config::GitUse::Account {
            spec: crate::config::GitAccountSpec { name: "HelloWorld".into(), ..Default::default() },
        }
        .who();
        let why = clone_refused(said, "https://x-access-token:secret@github.com/te0ai/helloworld.git", &who).expect("not read as a refusal");
        assert_eq!(
            why,
            crate::i18n::tp(
                "err.git.clone_refused",
                &[("who", &who), ("repo", "https://github.com/te0ai/helloworld.git"), ("said", "Repository not found")]
            )
        );
        assert!(why.contains("HelloWorld") && !why.contains("secret"), "{why}");
        assert_eq!(clone_refused("fatal: unable to access: Could not resolve host: github.com", "https://github.com/o/r.git", &who), None);
        assert_eq!(crate::config::GitUse::Unset.who(), crate::i18n::t("git.who.pc"));
    }

    /// Git's words for a refused sign-in are said as what to do, and only
    /// those: a network that is down is not put right by choosing an account
    #[test]
    fn only_a_refused_sign_in_is_said_as_the_account() {
        let prompt = "fatal: Cannot prompt because user interactivity has been disabled.";
        let refused = "remote: Write access to repository not granted.\nfatal: unable to access 'https://github.com/o/r.git/': The requested URL returned error: 403";
        let down = "fatal: unable to access 'https://github.com/o/r.git/': Could not resolve host: github.com";
        let own = As::default();
        let one = || vec!["octo-cat".to_string()];
        let none = Vec::new;
        let two = || vec!["octo-cat".to_string(), "octo-dog".to_string()];
        assert_eq!(sign_in_trouble(&own, down, &one), None);
        assert_eq!(sign_in_trouble(&As::sealed(), prompt, &one), None);
        assert_eq!(sign_in_trouble(&As::sealed(), refused, &one), None);
        // The server's own words are kept, without git's labels in front
        let said = sign_in_trouble(&own, refused, &one).unwrap_or_default();
        assert!(said.contains("Write access to repository not granted"), "{said}");
        assert!(!said.contains("remote:"), "{said}");
        // A PC holding two accounts is told which to choose; one holding none,
        // to sign in
        let said = sign_in_trouble(&own, prompt, &two).unwrap_or_default();
        assert!(said.contains("octo-cat") && said.contains("octo-dog"), "{said}");
        assert_eq!(sign_in_trouble(&own, prompt, &none), Some(crate::i18n::t("err.github.pc_none")));
        let gone = As {
            auth: Auth::PcAs { host: "github.com".into(), login: "nobody-has-this-name-here".into() },
            ..Default::default()
        };
        assert!(sign_in_trouble(&gone, prompt, &one).is_some_and(|s| s.contains("nobody-has-this-name-here")));
        // An account from the settings is refused under its own name
        let token = As {
            auth: Auth::Token { host: "github.com".into(), login: "x-access-token".into(), token: "t".into() },
            account: Some("work".into()),
            ..Default::default()
        };
        let said = sign_in_trouble(&token, "fatal: repository 'https://github.com/o/r.git/' not found", &none).unwrap_or_default();
        assert!(said.contains("work") && said.contains("not found"), "{said}");
        // And it is its own kind of error, so the panel can tell it apart
        assert!(is_sign_in_trouble(&anyhow::Error::new(SignInTrouble("x".into()))));
        assert!(!is_sign_in_trouble(&anyhow::anyhow!("x")));
    }

    #[test]
    fn a_sealed_git_has_no_credentials_at_all() {
        let Some(dir) = scratch_repo("sealed") else { return };
        // Whatever this machine has set up -- a credential manager, a store --
        // is set aside, so nothing is handed out
        let said = credential_for(&dir, "github.com", &As::sealed());
        assert!(said.is_none_or(|s| !s.contains("password=")), "a credential came out of a sealed git");
    }

    #[test]
    fn an_account_signs_its_commits() {
        let Some(dir) = scratch_repo("identity") else { return };
        std::fs::write(dir.join("a.txt"), "hello").unwrap();
        stage(&dir, &["a.txt".to_string()]).unwrap();
        let who = As {
            name: Some("Work Name".into()),
            email: Some("work@example.invalid".into()),
            ..As::sealed()
        };
        commit(&dir, "first", &[], false, false, &who).unwrap();
        let by = run(&dir, &["log", "-1", "--format=%an <%ae>"]).unwrap();
        assert_eq!(by.trim(), "Work Name <work@example.invalid>");
    }

    /// A message larger than a pipe holds, with a hook that says a lot before
    /// it reads anything: neither waits on the other
    #[test]
    fn a_large_message_and_a_talkative_hook_do_not_wait_on_each_other() {
        let Some(dir) = scratch_repo("talkative-hook") else { return };
        std::fs::write(dir.join("a.txt"), "hello").unwrap();
        stage(&dir, &["a.txt".to_string()]).unwrap();
        let hook = dir.join(".git/hooks/pre-commit");
        std::fs::write(&hook, "#!/bin/sh\nyes xxxxxxxxxxxxxxx | head -c 1048576 >&2\nexit 0\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let message = format!("big\n\n{}", "y".repeat(1024 * 1024));
        commit(&dir, &message, &[], false, false, &As::default()).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The same on any machine, with git's own input: a message of megabytes
    /// goes in while what git says is read
    #[test]
    fn a_message_of_megabytes_is_committed() {
        let Some(dir) = scratch_repo("huge-message") else { return };
        std::fs::write(dir.join("a.txt"), "hello").unwrap();
        stage(&dir, &["a.txt".to_string()]).unwrap();
        let message = format!("big\n\n{}", "y".repeat(4 * 1024 * 1024));
        commit(&dir, &message, &[], false, false, &As::default()).unwrap();
        let said = run(&dir, &["log", "-1", "--format=%B"]).unwrap();
        assert_eq!(said.trim_end().len(), message.len());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A message longer than a command line can be -- one that lists every
    /// file of a large change -- is committed, word for word
    #[test]
    fn a_message_longer_than_a_command_line_is_committed() {
        let Some(dir) = scratch_repo("long-message") else { return };
        std::fs::write(dir.join("a.txt"), "hello").unwrap();
        stage(&dir, &["a.txt".to_string()]).unwrap();
        let body: Vec<String> = (0..2000).map(|i| format!("- changed src/generated/file-number-{i:05}.txt")).collect();
        let message = format!("Regenerate every file\n\n{}", body.join("\n"));
        assert!(message.len() > 32_767, "the message fits on a command line, which checks nothing");
        commit(&dir, &message, &[], false, false, &As::default()).unwrap();
        let said = run(&dir, &["log", "-1", "--format=%B"]).unwrap();
        assert_eq!(said.trim_end(), message);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_key_account_uses_that_key() {
        let Some(dir) = scratch_repo("sshkey") else { return };
        let key = dir.join("no such key");
        let who = As { auth: Auth::Ssh { key: key.clone() }, ..Default::default() };
        // Nothing listens on port 9 here, so it fails either way; what ssh
        // says on the way is which key it was told to use
        let err = run_as(&dir, &["ls-remote", "ssh://git@127.0.0.1:9/x.git"], "", LIMIT, &who)
            .unwrap_err()
            .to_string();
        if err.contains("not found") && !err.contains("no such key") && err.contains("ssh") {
            return; // no ssh on this machine
        }
        assert!(err.contains("no such key"), "ssh was not handed the key: {err}");
    }

    #[test]
    fn the_wrong_kind_of_account_is_refused_before_it_runs() {
        let Some(dir) = scratch_repo("fits") else { return };
        run(&dir, &["remote", "add", "origin", "git@github.com:someone/thing.git"]).unwrap();
        let token = As {
            auth: Auth::Token { host: "github.com".into(), login: "x".into(), token: "t".into() },
            account: Some("work".into()),
            ..Default::default()
        };
        let err = fetch(&dir, &token).unwrap_err().to_string();
        assert!(err.contains("work"), "the account is named: {err}");
        assert!(is_ssh_url("git@github.com:someone/thing.git"));
        assert!(is_ssh_url("ssh://git@host:22/x"));
        assert!(!is_ssh_url("https://github.com/someone/thing.git"));
        assert!(!is_ssh_url("C:/repos/thing"));
        assert!(!is_ssh_url("/srv/repos/thing"));
    }

    #[test]
    fn a_shared_branch_says_no_before_it_commits() {
        let Some(dir) = scratch_repo("protected") else { return };
        std::fs::write(dir.join("a.txt"), "hello").unwrap();
        stage(&dir, &["a.txt".to_string()]).unwrap();

        // On main it refuses, and says which branch it is refusing about --
        // whoever catches this offers to make a branch instead
        let refused = commit(&dir, "first", &guarded(), false, false, &As::default()).unwrap_err().to_string();
        assert!(refused.contains("main"), "the reason for refusing includes the branch name: {refused}");
        // Nothing was committed by the refusal
        assert!(log(&dir, 1).map(|l| l.is_empty()).unwrap_or(true));

        // ...and it goes through for someone who says they meant it
        let hash = commit(&dir, "first", &guarded(), true, false, &As::default()).expect("it gets through when done knowingly");
        assert!(!hash.is_empty());
        assert_eq!(log(&dir, 1).unwrap()[0].subject, "first");

        // On a branch of its own, nothing is in the way
        run(&dir, &["checkout", "-q", "-b", "feature"]).unwrap();
        std::fs::write(dir.join("a.txt"), "hello again").unwrap();
        stage(&dir, &["a.txt".to_string()]).unwrap();
        commit(&dir, "second", &guarded(), false, false, &As::default()).expect("it does not stop on your own branch");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_way_out_of_a_refusal_keeps_the_work() {
        let Some(dir) = scratch_repo("branchnew") else { return };
        std::fs::write(dir.join("a.txt"), "one").unwrap();
        stage(&dir, &["a.txt".to_string()]).unwrap();
        commit(&dir, "start", &guarded(), true, false, &As::default()).unwrap();

        // Something staged, on a branch that will not take it
        std::fs::write(dir.join("a.txt"), "two").unwrap();
        stage(&dir, &["a.txt".to_string()]).unwrap();
        assert!(commit(&dir, "next", &guarded(), false, false, &As::default()).is_err());

        // The offer: a branch, and the staged work still staged on it
        branch_create(&dir, "work/next").expect("a branch can be made");
        assert_eq!(branch(&dir).unwrap().as_deref(), Some("work/next"));
        let rows = status(&dir).unwrap();
        assert_eq!(rows.iter().find(|c| c.path == "a.txt").unwrap().index, 'M',
            "what is staged comes along when moving");
        commit(&dir, "next", &guarded(), false, false, &As::default()).expect("it gets through on the branch moved to");

        assert!(branch_create(&dir, "  ").is_err(), "an empty name is refused");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn what_is_staged_and_what_is_not_are_told_apart() {
        let Some(dir) = scratch_repo("status") else { return };
        std::fs::write(dir.join("kept.txt"), "one").unwrap();
        stage(&dir, &["kept.txt".to_string()]).unwrap();
        commit(&dir, "start", &guarded(), true, false, &As::default()).unwrap();

        std::fs::write(dir.join("kept.txt"), "two").unwrap();
        std::fs::write(dir.join("fresh.txt"), "new").unwrap();
        stage(&dir, &["kept.txt".to_string()]).unwrap();

        let rows = status(&dir).unwrap();
        let staged = rows.iter().find(|c| c.path == "kept.txt").expect("the changed line shows");
        assert_eq!(staged.index, 'M', "the staged side is modified");
        let untracked = rows.iter().find(|c| c.path == "fresh.txt").expect("new files show too");
        assert_eq!((untracked.index, untracked.work), ('?', '?'));

        // ...and taking it back out moves it to the other side
        unstage(&dir, &["kept.txt".to_string()]).unwrap();
        let after = status(&dir).unwrap();
        let back = after.iter().find(|c| c.path == "kept.txt").unwrap();
        assert_eq!(back.index, ' ', "it was unstaged");
        assert_eq!(back.work, 'M', "it is still in the working tree");

        // The diff has the words that changed in it
        let d = diff(&dir, Some("kept.txt"), false).unwrap();
        assert!(d.contains("+two"), "the diff has the changed line: {d}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_history_comes_back_drawn_and_in_pieces() {
        let Some(dir) = scratch_repo("history") else { return };
        std::fs::write(dir.join("a.txt"), "one").unwrap();
        stage(&dir, &["a.txt".to_string()]).unwrap();
        commit(&dir, "first", &guarded(), true, false, &As::default()).unwrap();
        std::fs::write(dir.join("a.txt"), "two").unwrap();
        std::fs::write(dir.join("b.txt"), "new").unwrap();
        stage(&dir, &["a.txt".to_string(), "b.txt".to_string()]).unwrap();
        commit(&dir, "second\n\nwith a reason", &guarded(), true, false, &As::default()).unwrap();

        let rows = graph(&dir, false, false, 10, None).unwrap();
        let commits: Vec<&Line> = rows.iter().filter(|r| !r.hash.is_empty()).collect();
        assert_eq!(commits.len(), 2, "as many rows as commits");
        assert!(commits[0].graph.contains('*'), "the picture git draws comes along");
        assert_eq!(commits[0].subject, "second");
        assert!(commits[0].date.starts_with("20"), "the date and time are in a readable form: {}", commits[0].date);

        let d = detail(&dir, &commits[0].hash).unwrap();
        assert_eq!(d.subject, "second");
        assert_eq!(d.body, "with a reason");
        assert_eq!(d.parents, vec![commits[1].hash.clone()], "it has one parent");
        assert_eq!(d.files, vec!["a.txt".to_string(), "b.txt".to_string()]);
        assert!(!d.committer.is_empty() && !d.commit_date.is_empty());

        // What it did to one file, cut into pieces that can be walked back
        let patch = show_bytes(&dir, &commits[0].hash, "a.txt").unwrap();
        let hunks = split_hunks_bytes(&patch, None);
        assert_eq!(hunks.len(), 1);
        assert!(hunks[0].patch.contains("+two"));
        // ...and walking one back leaves the file as it was before that commit
        apply(&dir, &hunks[0].patch, hunks[0].encoding, false, true).expect("it can be undone");
        assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap().trim(), "one");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_branches_are_listed_with_the_one_you_are_on() {
        let Some(dir) = scratch_repo("branches") else { return };
        std::fs::write(dir.join("a.txt"), "one").unwrap();
        stage(&dir, &["a.txt".to_string()]).unwrap();
        commit(&dir, "start", &guarded(), true, false, &As::default()).unwrap();
        branch_create(&dir, "side").unwrap();

        let list = branches(&dir).unwrap();
        let names: Vec<&str> = list.iter().map(|(n, _)| n.as_str()).collect();
        assert!(names.contains(&"main") && names.contains(&"side"), "{names:?}");
        assert_eq!(
            list.iter().filter(|(_, here)| *here).map(|(n, _)| n.as_str()).collect::<Vec<_>>(),
            vec!["side"],
            "only the current branch is marked"
        );

        checkout(&dir, "main").expect("it can go back");
        assert_eq!(branch(&dir).unwrap().as_deref(), Some("main"));
        assert!(checkout(&dir, "no-such-branch").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn amend_rewrites_rather_than_adds() {
        let Some(dir) = scratch_repo("amend") else { return };
        std::fs::write(dir.join("a.txt"), "one").unwrap();
        stage(&dir, &["a.txt".to_string()]).unwrap();
        commit(&dir, "frist", &guarded(), true, false, &As::default()).unwrap();

        commit(&dir, "first", &guarded(), true, true, &As::default()).expect("it can be rewritten");
        let log = log(&dir, 5).unwrap();
        assert_eq!(log.len(), 1, "the commit count does not grow");
        assert_eq!(log[0].subject, "first", "the reworded one is kept");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_diff_is_cut_where_a_person_would_cut_it() {
        let diff = concat!(
            "diff --git a/f.txt b/f.txt\n",
            "index 111..222 100644\n",
            "--- a/f.txt\n",
            "+++ b/f.txt\n",
            "@@ -1,3 +1,4 @@\n",
            " one\n",
            "+two\n",
            " three\n",
            " four\n",
            "@@ -20,2 +21,2 @@\n",
            "-old\n",
            "+new\n",
        );
        let hunks = split_hunks(diff);
        assert_eq!(hunks.len(), 2, "one per @@");
        assert_eq!(hunks[0].file, "f.txt");
        assert_eq!((hunks[0].start, hunks[0].end), (1, 4));
        assert_eq!((hunks[1].start, hunks[1].end), (21, 22));
        // Each piece carries the file's header, so it stands on its own as a
        // patch -- which is the whole point of cutting it this way
        assert!(hunks[1].patch.starts_with("diff --git a/f.txt b/f.txt\n"));
        assert!(hunks[1].patch.contains("+++ b/f.txt\n"));
        assert!(hunks[1].patch.contains("@@ -20,2 +21,2 @@\n-old\n+new\n"));
        assert!(!hunks[1].patch.contains("+two"), "neighboring hunks do not mix");
        // Nothing to cut is not an error
        assert!(split_hunks("").is_empty());
    }

    #[test]
    fn one_hunk_can_be_staged_without_the_others() {
        let Some(dir) = scratch_repo("hunks") else { return };
        // Far apart enough that git's three lines of context cannot join them
        let start = (1..=24).map(|n| format!("line {n}")).collect::<Vec<_>>().join("\n");
        std::fs::write(dir.join("f.txt"), format!("{start}\n")).unwrap();
        stage(&dir, &["f.txt".to_string()]).unwrap();
        commit(&dir, "start", &guarded(), true, false, &As::default()).unwrap();

        // Two changes, far enough apart to be two hunks
        let edited = format!(
            "{}\n",
            start.replace("line 1\n", "LINE ONE\n").replace("line 20", "LINE TWENTY")
        );
        std::fs::write(dir.join("f.txt"), edited).unwrap();
        let hunks = split_hunks(&diff(&dir, Some("f.txt"), false).unwrap());
        assert_eq!(hunks.len(), 2, "two places far apart are two hunks: {hunks:?}",
            hunks = hunks.iter().map(|h| h.header.clone()).collect::<Vec<_>>());

        // Stage the first one only
        apply(&dir, &hunks[0].patch, hunks[0].encoding, true, false).expect("a single hunk can be staged");
        let staged = diff(&dir, Some("f.txt"), true).unwrap();
        assert!(staged.contains("LINE ONE"), "the one chosen is in");
        assert!(!staged.contains("LINE TWENTY"), "the one not chosen is not in");
        // ...and the other is still waiting in the tree
        let left = diff(&dir, Some("f.txt"), false).unwrap();
        assert!(left.contains("LINE TWENTY") && !left.contains("LINE ONE"));

        // Taking it back out again
        apply(&dir, &hunks[0].patch, hunks[0].encoding, true, true).expect("it can be taken back");
        assert!(diff(&dir, Some("f.txt"), true).unwrap().trim().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A spreadsheet's CSV: Shift_JIS, with Windows line endings. What changed
    /// in it reads as the words it holds, and one piece of it can be staged
    /// and taken back without a byte of the file changing on the way
    #[test]
    fn a_shift_jis_csv_is_read_and_staged_as_itself() {
        let Some(dir) = scratch_repo("sjis") else { return };
        // The line endings kept as they are, as on any machine not set to
        // convert them: the carriage returns are then in the diff itself
        run(&dir, &["config", "core.autocrlf", "false"]).unwrap();
        let sjis = |text: &str| crate::charset::write_as(text, encoding_rs::SHIFT_JIS).unwrap();
        let rows = |changed: &str| {
            let mut out = String::from("氏名,住所\r\n");
            for n in 1..=20 {
                out.push_str(&format!("{},東京都{n}丁目\r\n", if n == 2 { changed } else { "山田" }));
            }
            out
        };
        std::fs::write(dir.join("名簿.csv"), sjis(&rows("山田"))).unwrap();
        stage(&dir, &["名簿.csv".to_string()]).unwrap();
        commit(&dir, "start", &[], true, false, &As::default()).unwrap();
        let changed = sjis(&rows("佐藤"));
        std::fs::write(dir.join("名簿.csv"), &changed).unwrap();

        let raw = diff_bytes(&dir, Some("名簿.csv"), false).unwrap();
        let hunks = split_hunks_bytes(&raw, None);
        assert_eq!(hunks.len(), 1);
        assert_eq!(hunks[0].encoding, encoding_rs::SHIFT_JIS);
        assert!(hunks[0].exact);
        assert!(hunks[0].patch.contains("+佐藤,東京都2丁目"), "{}", hunks[0].patch);
        assert!(diff(&dir, Some("名簿.csv"), false).unwrap().contains("-山田,東京都2丁目"));

        apply(&dir, &hunks[0].patch, hunks[0].encoding, true, false).expect("the piece can be staged");
        let staged = run_bytes(&dir, &["show", ":名簿.csv"], b"", LIMIT).unwrap();
        assert_eq!(staged, changed, "what is staged is the file, byte for byte");
        apply(&dir, &hunks[0].patch, hunks[0].encoding, true, true).expect("it can be taken back");
        assert!(diff_bytes(&dir, Some("名簿.csv"), true).unwrap().is_empty());

        // Read as the wrong encoding it can still be looked at, but it is not
        // exact, and handing it back is refused rather than written
        let wrong = split_hunks_bytes(&raw, Some(encoding_rs::UTF_8));
        assert!(!wrong[0].exact);
        assert!(apply(&dir, &wrong[0].patch, wrong[0].encoding, true, false).is_err());
        assert!(diff_bytes(&dir, Some("名簿.csv"), true).unwrap().is_empty(), "nothing was staged");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn each_file_in_a_diff_is_read_in_its_own_encoding() {
        let mut raw = "diff --git a/a.txt b/a.txt\n--- a/a.txt\n+++ b/a.txt\n@@ -1 +1 @@\n-old\n+新しい\n"
            .as_bytes()
            .to_vec();
        raw.extend_from_slice(b"diff --git a/b.csv b/b.csv\n--- a/b.csv\n+++ b/b.csv\n@@ -1 +1 @@\n-old\n+");
        raw.extend_from_slice(&crate::charset::write_as("新しい行です", encoding_rs::SHIFT_JIS).unwrap());
        raw.push(b'\n');
        let hunks = split_hunks_bytes(&raw, None);
        assert_eq!(hunks.len(), 2);
        assert_eq!((hunks[0].file.as_str(), hunks[0].encoding), ("a.txt", encoding_rs::UTF_8));
        assert!(hunks[0].patch.ends_with("+新しい\n"));
        assert_eq!((hunks[1].file.as_str(), hunks[1].encoding), ("b.csv", encoding_rs::SHIFT_JIS));
        assert!(hunks[1].patch.ends_with("+新しい行です\n"));
        assert!(hunks.iter().all(|h| h.exact));
    }

    #[test]
    fn a_conflict_is_listed_as_one() {
        let Some(dir) = scratch_repo("conflict") else { return };
        std::fs::write(dir.join("c.txt"), "base").unwrap();
        stage(&dir, &["c.txt".to_string()]).unwrap();
        commit(&dir, "base", &guarded(), true, false, &As::default()).unwrap();

        run(&dir, &["checkout", "-q", "-b", "other"]).unwrap();
        std::fs::write(dir.join("c.txt"), "theirs").unwrap();
        stage(&dir, &["c.txt".to_string()]).unwrap();
        commit(&dir, "theirs", &guarded(), false, false, &As::default()).unwrap();

        run(&dir, &["checkout", "-q", "main"]).unwrap();
        std::fs::write(dir.join("c.txt"), "ours").unwrap();
        stage(&dir, &["c.txt".to_string()]).unwrap();
        commit(&dir, "ours", &guarded(), true, false, &As::default()).unwrap();

        // The merge fails, which is the point: what matters is that the file
        // can then be found by name rather than by reading git's message
        assert!(run(&dir, &["merge", "other"]).is_err());
        assert_eq!(conflicts(&dir).unwrap(), vec!["c.txt".to_string()]);
        let rows = status(&dir).unwrap();
        let row = rows.iter().find(|c| c.path == "c.txt").unwrap();
        assert!(
            row.index == 'U' || row.work == 'U' || (row.index == 'A' && row.work == 'A'),
            "it is marked as a conflict: {}{}",
            row.index,
            row.work
        );
        assert!(row.tangled, "both sides are still in it");
        assert_eq!(tangled(&dir).unwrap(), vec!["c.txt".to_string()]);

        // Sorted out by hand: git still calls it unmerged until it is staged,
        // and that is exactly the state that must not ask for help again
        std::fs::write(dir.join("c.txt"), "ours and theirs").unwrap();
        let after = status(&dir).unwrap();
        let row = after.iter().find(|c| c.path == "c.txt").unwrap();
        assert!(!row.tangled, "once the markers are gone, there is nothing left to resolve");
        assert!(conflicts(&dir).unwrap().contains(&"c.txt".to_string()), "git still treats it as unmerged");
        assert!(tangled(&dir).unwrap().is_empty(), "nothing is left to resolve");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn this_repository_answers_about_itself() {
        // The app is developed in a git repository, so the read side can be
        // tried against something real rather than a fixture that has to be
        // built and torn down
        let here = std::path::Path::new(".");
        let Ok(top) = root(here) else {
            return; // built from a tarball: nothing to say
        };
        assert!(top.join(".git").exists() || top.join(".git").is_file());
        let head = branch(here).expect("HEAD reads");
        assert!(head.is_none() || !head.unwrap().is_empty());
        // status parses into records rather than one blob
        let changes = status(here).expect("status reads");
        for c in &changes {
            assert!(!c.path.is_empty(), "a row with no path shows");
            assert!(!c.index.is_whitespace() || !c.work.is_whitespace());
        }
        assert!(log(here, 3).expect("log reads").len() <= 3);
    }
}
