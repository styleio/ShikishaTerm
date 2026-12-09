//! A tab = one PTY session (child process + vt100 parser + state detection). DESIGN.md chapter 4.

use std::io::{Read as _, Write as _};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use anyhow::Result;
use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};

use crate::detect::{Detector, TabState};
use crate::profile::Profile;

pub const SCROLLBACK_LINES: usize = 5000;

/// Per-tab terminal settings (roughly equivalent to a PuTTY session profile)
#[derive(Clone)]
pub struct TabOptions {
    /// Working folder at launch (the AI CLI looks at the project here)
    pub cwd: Option<std::path::PathBuf>,
    /// What that folder is called in the list, when someone named it
    pub group: Option<String>,
    /// The branches a commit made from this tab refuses to land on, straight
    /// from the folder's settings. It travels with the tab because naming a tab
    /// is how automation names a repository -- `git_commit("farm1", …)` has to
    /// arrive knowing what that project guards
    pub protect: Vec<String>,
    /// Number of scrollback lines
    pub scrollback: usize,
    /// Encoding ("utf-8" / "shift_jis" / "euc-jp" etc). Defaults to UTF-8
    pub encoding: Option<&'static encoding_rs::Encoding>,
    /// Save the session log under logs/
    pub log: bool,
    /// If this tab is a model bridge (OpenAI-compatible API), its endpoint.
    /// When Some, spawn does not start a real process — it only starts an idle
    /// placeholder process to hold the display
    pub model: Option<crate::bridge::ModelConn>,
    /// Why this tab must not start. When set, the command is not run at all:
    /// the tab holds the display and says what is wrong instead.
    ///
    /// A working folder that is not on this machine used to be dropped, and the
    /// command ran in the app's own folder — so an agent told to work on one
    /// project worked on whatever it landed in, with nothing on screen to say
    /// so. Not launching is the only honest answer: the folder is the job
    pub held: Option<Held>,
    /// Where this tab's terminal actually is, when it is not on this machine.
    /// The bytes come from a connection instead of a child process; everything
    /// above that is the same, which is the point of [`crate::ssh`]
    pub remote: Option<crate::ssh::Spec>,
    /// Where on that machine the shell should stand. A shell over there starts
    /// where the far end puts it, and the asking has nowhere to carry a folder,
    /// so it is sent as the first thing typed -- which is what a person would
    /// do, and is on screen like anything else typed
    pub remote_cwd: Option<String>,
    /// What to run in that shell once it stands there, in the far end's own
    /// words (`claude`). The tab's command, when it is more than a shell: a
    /// program cannot be started over there, only typed, so it is typed after
    /// the folder -- on screen, as a person would. None for a plain terminal.
    /// What is typed is this with the conversation's arguments, worked out as
    /// the tab starts ([`far_launch`])
    pub remote_run: Option<String>,
    /// The machine this tab's terminal is on, when that machine has to be made
    /// before it can be talked to. Separate from `remote` because there is no
    /// address to connect to until one exists: what is held here is the
    /// settings entry, and the sandbox is asked for at the moment of starting
    pub cloud: Option<crate::config::HostSpec>,
    /// The machine its folder is on, by the name the settings give it (the
    /// folder's `host`), or `None` for this one. Two machines can each have a
    /// folder at the same path, and this is what tells them apart when a tab
    /// is added beside this one
    pub host: Option<String>,
    /// What automation calls this tab, when somebody gave it a name of its
    /// own. The API key is minted under it, because that is the name every
    /// call is looked up by -- see [`TabOptions::called`]
    pub id: Option<String>,
    /// Who this tab is ([`crate::config::TabConfig::uid`]), when its settings
    /// say. A tab that has no line in the settings -- a model's, a test's --
    /// is given one of its own when it is made
    pub uid: Option<String>,
    /// Which git account a git typed in this terminal signs in as: this tab's
    /// own choice when it made one, else its folder's project's.
    ///
    /// The choice, never the token. The value is fetched at the moment the tab
    /// starts, through [`crate::git::use_secrets`] -- the same rule the rest of
    /// the program follows, so a tab's settings can be read, written, exported
    /// and looked at without a credential being in them
    pub git: crate::config::GitUse,
    /// Which account of its AI it runs as, by id (`crate::accounts`). None
    /// is the CLI as it is signed in on this PC
    pub ai_account: Option<String>,
    /// The model connection its CLI works through, as `connection/model`
    /// (`crate::aiconn`). None is the service the CLI is signed in to
    pub connection: Option<String>,
    /// Whether this tab is starting clean although a conversation was written
    /// down for it. Decided where the launch is planned
    /// (`desk::carried_conversation`) and carried in here because it is a fact
    /// about how this tab was born, which is where the caption reads it from
    pub lost: bool,
}

impl TabOptions {
    /// The name this tab answers to over the API.
    ///
    /// Its own name when it has one, and its title when it does not. Both
    /// halves of the conversation have to agree: a key minted under one name
    /// and looked up under another is a call from nobody, and a call from
    /// nobody is thrown away -- which is how a CLI's hooks came to be read,
    /// run, delivered, and then dropped on the doorstep
    pub fn called<'a>(&'a self, title: &'a str) -> &'a str {
        self.id.as_deref().filter(|s| !s.is_empty()).unwrap_or(title)
    }

    /// Whether two launches stand in the same place: the same folder on the
    /// same machine.
    ///
    /// A name is not enough to tell a running tab from another. Every worktree
    /// cut from a folder copies that folder's tabs, names and all, so one desk
    /// easily has a "claude" in each of three folders -- and a reload that
    /// matched by name alone handed the first one's process to the second's
    /// settings and stopped the one that was actually at work. Whether the
    /// folder is there right now is not part of the place (see `held`): a
    /// folder deleted from disk is still where that tab was working
    pub fn same_place(&self, other: &TabOptions) -> bool {
        let folder = match (&self.cwd, &other.cwd) {
            (Some(a), Some(b)) => crate::uistate::same_folder(a, b),
            (a, b) => a == b,
        };
        let machine = |o: &TabOptions| {
            (
                o.remote.as_ref().map(|r| (r.host.clone(), r.port, r.user.clone())),
                o.cloud.as_ref().map(|c| (c.name.clone(), c.at.clone())),
                o.remote_cwd.clone(),
            )
        };
        folder && machine(self) == machine(other)
    }

    /// Its folder as a place key (see [`crate::uistate::place_key`]): the
    /// folder and the machine the settings say it is on
    pub fn place(&self) -> Option<std::path::PathBuf> {
        let cwd = self.cwd.as_deref()?;
        Some(std::path::PathBuf::from(crate::uistate::place_key(self.host.as_deref(), cwd)))
    }

    /// Why this launch cannot run what it was given, if it cannot.
    ///
    /// **The one place the question "does this tab have somewhere to work?" is
    /// answered.** It used to be answered three times over and differently
    /// each time: the launch fell back to the folder the app was started from,
    /// automation and git were told the tab was nowhere at all, and a file
    /// dropped on it landed in the app's own folder. Three answers to one
    /// question is three behaviours nobody can predict, so there is one here
    /// and the others ask it.
    ///
    /// A tab that runs nothing of this PC's needs no folder of this PC's: a
    /// model conversation is an exchange with a server, and a terminal on
    /// another machine works where that machine puts it
    pub fn hold(&self) -> Option<Held> {
        if self.model.is_some() || self.remote.is_some() || self.cloud.is_some() {
            return None;
        }
        // An account that is not in the settings any more: started anyway, it
        // would run as somebody else without a word on screen
        if let Some(id) = self.ai_account.as_deref()
            && crate::accounts::find(id).is_none()
        {
            return Some(Held::NoAccount { id: id.to_string() });
        }
        match self.cwd.as_deref() {
            Some(cwd) => Held::of(Some(cwd)),
            None => Some(Held::NoFolder),
        }
    }
}

/// Why a tab is being held rather than started.
///
/// The reason travels with the tab, because the tab is where it has to be
/// read: a message that only ever appeared in a notification would be gone by
/// the time somebody clicked the tab to find out why it is idle.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Held {
    /// The drive named by the folder is not on this machine
    NoDrive { drive: String, cwd: std::path::PathBuf },
    /// The drive is here and the folder is not
    Missing { cwd: std::path::PathBuf },
    /// Nothing says which folder this tab works in, and it is about to run a
    /// program on this PC.
    ///
    /// The folder is not a detail of such a tab, it is where the work happens:
    /// an AI told to fix a file, a build, a `git push`, all of them act on
    /// whatever is around them. With none named there was one answer left --
    /// the folder this program itself was started from -- and that answer
    /// changes with how the app was started, is written down nowhere, and
    /// appears nowhere on screen. So the tab is held instead, and says so
    NoFolder,
    /// The run before this one did not close properly, and the AI tabs are
    /// coming back one at a time rather than all at once: this one starts
    /// at `until`. Each of them is a program of a few hundred megabytes, and
    /// a machine that just ran out of memory, given them all in the same
    /// second, runs out again (see `crate::lastexit::Pace`)
    Paced { until: std::time::Instant },
    /// The runs before this one stopped soon after starting, more than once.
    /// Starting every AI again by itself may be what stops it, so this one
    /// waits until the person starts it
    AfterCrash,
    /// The tab runs as an account of its AI that the settings no longer hold
    NoAccount { id: String },
}

impl Held {
    /// What is holding back a tab that would run in this folder, if anything.
    ///
    /// The one place health becomes a held tab. Both the launch path and a
    /// restart ask here, so a tab cannot be held for a reason that has stopped
    /// being true -- which is exactly what happened when only the launch path
    /// knew how to ask.
    ///
    /// This is the health of a folder that was named. Whether a tab needed one
    /// named at all is [`TabOptions::hold`], which asks this in its turn: a
    /// folder is only unhealthy once there is a folder
    pub fn of(cwd: Option<&std::path::Path>) -> Option<Held> {
        let cwd = cwd?;
        match crate::folders::watch().settled(cwd, crate::folders::BEFORE_LAUNCH) {
            crate::folders::Health::NoDrive { drive } => {
                Some(Held::NoDrive { drive, cwd: cwd.to_path_buf() })
            }
            crate::folders::Health::Missing => Some(Held::Missing { cwd: cwd.to_path_buf() }),
            _ => None,
        }
    }

    /// The line at the head of the card.
    ///
    /// Not one line for every reason: a folder that is missing and a folder
    /// that was never named are two different things to go and do, and the
    /// first line is the one that is read
    pub fn header(&self) -> String {
        crate::i18n::t(match self {
            Held::NoFolder => "msg.folder.none_head",
            Held::Paced { .. } => "msg.start.paced_head",
            Held::AfterCrash => "msg.start.after_crash_head",
            Held::NoAccount { .. } => "msg.account.held_head",
            _ => "msg.folder.held",
        })
    }

    /// Whether this tab waits for its turn rather than for a folder: it is
    /// started by time or by the person, never by a folder turning up
    pub fn waits_to_start(&self) -> bool {
        matches!(self, Held::Paced { .. } | Held::AfterCrash)
    }

    /// What kind of holding it is, for the board: a folder that is not here,
    /// no folder at all, or a start that waits
    pub fn kind(&self) -> &'static str {
        match self {
            Held::NoDrive { .. } | Held::Missing { .. } => "folder",
            Held::NoFolder => "nofolder",
            Held::Paced { .. } | Held::AfterCrash => "wait",
            Held::NoAccount { .. } => "account",
        }
    }

    /// The reason a folder is not usable, as the tab's own screen says it.
    pub fn say(&self) -> String {
        match self {
            Held::NoDrive { drive, cwd } => crate::i18n::tp(
                "msg.folder.no_drive",
                &[("drive", drive), ("path", &cwd.display().to_string())],
            ),
            Held::Missing { cwd } => crate::i18n::tp(
                "msg.folder.missing",
                &[("path", &cwd.display().to_string())],
            ),
            Held::NoFolder => crate::i18n::t("msg.folder.none"),
            Held::Paced { .. } => crate::i18n::t("msg.start.paced"),
            Held::AfterCrash => crate::i18n::t("msg.start.after_crash"),
            Held::NoAccount { id } => crate::i18n::tp("msg.account.gone", &[("id", id)]),
        }
    }

    /// The folder it was given, when it was given one. `None` is the tab that
    /// was given none at all, which is the whole of what is wrong with it
    pub fn folder(&self) -> Option<&std::path::Path> {
        match self {
            Held::NoDrive { cwd, .. } | Held::Missing { cwd } => Some(cwd),
            Held::NoFolder | Held::Paced { .. } | Held::AfterCrash | Held::NoAccount { .. } => None,
        }
    }

    /// What it is, in one word, for the signature that decides restarts.
    fn tag(&self) -> String {
        match self {
            Held::NoDrive { drive, .. } => format!("nodrive:{drive}"),
            Held::Missing { .. } => "missing".into(),
            Held::NoFolder => "nofolder".into(),
            Held::Paced { .. } => "paced".into(),
            Held::AfterCrash => "aftercrash".into(),
            Held::NoAccount { id } => format!("noaccount:{id}"),
        }
    }
}

impl Default for TabOptions {
    fn default() -> Self {
        Self {
            cwd: None,
            group: None,
            remote: None,
            remote_cwd: None,
            remote_run: None,
            cloud: None,
            host: None,
            id: None,
            uid: None,
            // The guarded ones, for anything built without an answer: a tab
            // that lost the setting on the way here must refuse a commit to
            // main, not wave it through
            protect: crate::git::DEFAULT_PROTECTED.iter().map(|s| s.to_string()).collect(),
            scrollback: SCROLLBACK_LINES,
            encoding: None,
            log: false,
            model: None,
            held: None,
            git: crate::config::GitUse::Unset,
            ai_account: None,
            connection: None,
            lost: false,
        }
    }
}

impl TabOptions {
    /// Resolve an encoding from a config string (unknown names are treated as UTF-8)
    pub fn encoding_from_name(name: Option<&str>) -> Option<&'static encoding_rs::Encoding> {
        let n = name?.trim();
        if n.is_empty() || n.eq_ignore_ascii_case("utf-8") || n.eq_ignore_ascii_case("utf8") {
            return None;
        }
        encoding_rs::Encoding::for_label(n.as_bytes())
            .filter(|e| *e != encoding_rs::UTF_8)
    }
}

pub type PtyWriter = Arc<Mutex<Box<dyn std::io::Write + Send>>>;
pub type SharedParser = Arc<Mutex<vt100::Parser<QueryResponder>>>;

/// Copy-mode state (started with Ctrl+B [ / mouse)
pub struct CopyState {
    /// Cursor row within the pane (0 = top row)
    pub cursor_row: u16,
    /// Selection start position (row count from the bottom of the screen). None = no selection
    pub anchor: Option<usize>,
    /// What is being typed into the search line, while it is open
    pub find: Option<String>,
    /// What was searched for last, so the search can be repeated after the
    /// line has closed
    pub last: String,
}

/// Responder for terminal queries (DSR/DA) from the child process.
/// Programs under ConPTY (ssh etc) block waiting for a reply to the cursor
/// position query `\x1b[6n`, so we write the reply back to the PTY just like
/// a real terminal would.
/// Also counts bell characters (often used for completion notifications) as
/// a signal for state detection.
pub struct QueryResponder {
    writer: PtyWriter,
    bell: Arc<AtomicU64>,
    /// Notifications the program in this tab asked for, in the standard
    /// escape sequences every terminal understands. Drained by the main loop
    notes: Notes,
    /// The window title, as the program in this tab last set it. Read by state
    /// detection, which is why it is kept rather than dropped
    window_title: WindowTitle,
    /// Whether a program in this tab may put text on the clipboard. Answered
    /// when the tab is made, so changing the setting reaches the tabs opened
    /// after it -- the same as the detection rules
    clipboard_writes: bool,
    /// What the program running here has asked the keyboard to report
    keyboard: KeyboardMode,
    /// Where the shell says it is now. Empty until one says so, which most
    /// never do -- announcing it takes shell integration nobody has set up
    cwd: ReportedCwd,
    /// The machine the shell names when it says where it is (the host of an
    /// `OSC 7` address). How a terminal on another machine tells us that
    /// machine's own name, which nothing else does
    said_machine: ReportedCwd,
    /// Whether a picture is being held to be shown whole just now
    /// ([`Synced`]), for the program that asks
    holding: Arc<AtomicBool>,
    /// What an AI's hook on another machine said to this terminal (see
    /// `agenthook::far_line`), waiting for the loop
    far_hooks: FarHooks,
}

/// Hook reports taken off a terminal's stream: (kind, when it was said in ms,
/// the event's JSON)
pub type FarHooks = Arc<Mutex<Vec<(String, u64, serde_json::Value)>>>;

/// (title, body) pairs waiting to be shown
pub type Notes = Arc<Mutex<Vec<(String, String)>>>;

/// The window title a program set, shared with whoever wants to read it
pub type WindowTitle = Arc<Mutex<String>>;
/// Where the program in a tab says it is working, as a path this machine can
/// open. Written by the callback, read by whoever needs a folder for a tab
/// that was never given one
pub type ReportedCwd = Arc<Mutex<String>>;

/// What a program has asked the keyboard to report, kept where the key encoder
/// can read it. Zero is the keyboard every terminal has always had.
///
/// The stack is the protocol's own idea: a program pushes what it wants on the
/// way in and pops on the way out, so a program it launched -- an editor opened
/// from a shell -- can ask for something different and give it back. An empty
/// stack means nobody asked for anything.
pub type KeyboardMode = Arc<Mutex<Vec<u8>>>;

/// Deepest the mode stack goes. A program that pushes without popping is not
/// going to be saved by more room, and the memory is not ours to spend
pub(crate) const KEYBOARD_STACK_MAX: usize = 16;

/// What the program in a tab is currently asking for, or 0 if nothing.
pub fn keyboard_flags(mode: &KeyboardMode) -> u8 {
    mode.lock().ok().and_then(|m| m.last().copied()).unwrap_or(0)
}

/// Longest text a program in a tab may put on the clipboard. Generous for a
/// copied file or a page of output, and short of the "paste the whole heap"
/// end of the scale
const CLIPBOARD_MAX: usize = 100 * 1024;

/// What a program in a tab is asking to put on the clipboard, if it may.
///
/// Split out from the callback so the deciding is testable without a clipboard:
/// everything that could refuse is here, and what is left is one call to the
/// system.
///
/// `ty` is the selection it names. Only the clipboard (`c`) and the primary
/// selection (`p`) are taken; the numbered cut-buffers are a different thing
/// this app does not keep. `data` is base64, which is the only spelling the
/// sequence has.
fn clipboard_text_of(ty: &[u8], data: &[u8], allowed: bool) -> Option<String> {
    if !allowed {
        return None;
    }
    if !ty.iter().all(|c| *c == b'c' || *c == b'p') || ty.is_empty() {
        return None;
    }
    if data.len() > CLIPBOARD_MAX * 2 {
        return None;
    }
    let bytes = base64::Engine::decode(
        &base64::engine::general_purpose::STANDARD,
        data,
    )
    .ok()?;
    if bytes.len() > CLIPBOARD_MAX {
        return None;
    }
    let text = String::from_utf8_lossy(&bytes).to_string();
    (!text.is_empty()).then_some(text)
}

/// A title longer than this is not a title. Bounded because it arrives from
/// the other side of a PTY, where nothing is obliged to be reasonable
const TITLE_MAX: usize = 256;

/// The window title, out of the escape a program sets it with.
///
/// `0` sets the icon name and the title together, `2` sets the title alone;
/// CLIs use whichever they were written against. `1` is the icon name only and
/// is deliberately left out -- it is a different thing that merely travels the
/// same way.
///
/// An empty title comes back as an empty string rather than nothing: a program
/// clearing its title is saying something, and dropping it here would leave the
/// last words standing forever.
pub(crate) fn title_of(params: &[&[u8]]) -> Option<String> {
    let text = |b: &[u8]| String::from_utf8_lossy(b).to_string();
    match params.first().map(|p| text(p)).as_deref() {
        Some("0") | Some("2") => Some(
            params[1..]
                .iter()
                .map(|p| text(p))
                .collect::<Vec<_>>()
                .join(";")
                .chars()
                .take(TITLE_MAX)
                .collect(),
        ),
        _ => None,
    }
}

/// Watches a byte stream for the moment it stops being UTF-8.
///
/// Every tab decodes as UTF-8 unless it was told otherwise, and when that is
/// wrong the screen fills with the wrong characters and says nothing about
/// why. The setting that fixes it exists; knowing to reach for it is the part
/// nobody has. So the stream is watched, and the first time it carries a
/// sequence that cannot be UTF-8, the tab can say so and name the encoding
/// this machine would have meant.
///
/// The whole difficulty is the seam between two reads. A three-byte character
/// arriving as two and one is not broken UTF-8, and treating it as such would
/// accuse every Japanese session of being mis-decoded within a second of
/// starting. So the tail that could still be the beginning of something is
/// carried over to the next read, which is exactly what a decoder does -- this
/// one just does not keep the text.
#[derive(Default)]
pub struct Utf8Watch {
    /// At most three bytes: the longest an unfinished character can be
    carry: Vec<u8>,
}

impl Utf8Watch {
    /// True when this read contains a sequence that cannot be UTF-8.
    pub fn broken(&mut self, chunk: &[u8]) -> bool {
        // Cheap path: with nothing carried over, the bytes can be judged where
        // they lie. This runs on every read of every tab, so it allocates only
        // when a character really did straddle the seam.
        let joined: Vec<u8>;
        let bytes: &[u8] = match self.carry.is_empty() {
            true => chunk,
            false => {
                joined = self.carry.iter().copied().chain(chunk.iter().copied()).collect();
                &joined
            }
        };
        self.carry.clear();
        match std::str::from_utf8(bytes) {
            Ok(_) => false,
            Err(e) => match e.error_len() {
                // Ran out mid-character. Keep the piece and judge it next time
                // What is carried can only be the start of one character, so
                // it is three bytes at the very most and cannot accumulate
                None => {
                    self.carry.extend_from_slice(&bytes[e.valid_up_to()..]);
                    false
                }
                Some(_) => true,
            },
        }
    }
}

/// ConEmu's numbered sub-commands hiding inside OSC 9.
///
/// `\e]9;<n>;…` where `<n>` is a small number is ConEmu's structured form
/// (4 = progress, 9 = working directory, and so on) rather than a message.
/// A single part after the 9 can only be text -- nobody sends a bare
/// sub-command with no argument -- so the shape is what tells them apart,
/// not a list of numbers we would have to keep up to date.
fn conemu_sub(params: &[&[u8]]) -> Option<u8> {
    if params.len() < 3 {
        return None;
    }
    let n = std::str::from_utf8(params[1]).ok()?.trim();
    (n.len() <= 2 && n.bytes().all(|b| b.is_ascii_digit()))
        .then(|| n.parse().ok())
        .flatten()
}

/// Where the program says it is working, out of the two escapes shells use to
/// say so: `OSC 7` with a `file://` URI, and ConEmu's `OSC 9;9` with a path.
///
/// The answer is a path on this machine or nothing. A shell at the far end of
/// an ssh session announces its directory just as eagerly as one here, and
/// naming that path locally would be pointing at whatever happens to sit at
/// the same place on this disk.
pub(crate) fn cwd_of(params: &[&[u8]]) -> Option<String> {
    let text = |b: &[u8]| String::from_utf8_lossy(b).to_string();
    // A path may hold a semicolon, and the parser splits on those. Everything
    // after the number is the payload, semicolons included.
    let joined = |from: usize| {
        params[from..]
            .iter()
            .map(|p| text(p))
            .collect::<Vec<_>>()
            .join(";")
    };
    let said = match params.first().map(|p| text(p)).as_deref() {
        Some("7") if params.len() > 1 => crate::winpath::from_osc7(&joined(1)),
        Some("9") if conemu_sub(params) == Some(9) => crate::winpath::from_osc7(&joined(2)),
        _ => None,
    }?;
    match said {
        crate::winpath::Said::Here(p) => Some(p),
        // A name we do not know is a machine we cannot open. Distributions are
        // the exception, and the only reason this asks rather than assumes:
        // "/srv/app on build-server" is not "\\wsl.localhost\build-server\srv\app",
        // it is somewhere else entirely
        crate::winpath::Said::Somewhere { host, path } => {
            crate::discover::is_wsl_distro(&host).then(|| crate::winpath::in_distro(&host, &path))?
        }
    }
}

/// The machine an `OSC 7` address names: `file://build-01/home/me` is
/// `build-01`. Nothing for an address that names none (or `localhost`), and
/// nothing for any other sequence
fn machine_of(params: &[&[u8]]) -> Option<String> {
    let [code, rest @ ..] = params else { return None };
    if *code != b"7" || rest.is_empty() {
        return None;
    }
    let payload = rest.iter().map(|p| String::from_utf8_lossy(p)).collect::<Vec<_>>().join(";");
    crate::termlink::file_url(payload.trim())?.host
}

#[cfg(test)]
mod said_machine_tests {
    use super::machine_of;

    #[test]
    fn a_shell_names_its_machine_only_by_an_address_that_names_one() {
        assert_eq!(machine_of(&[b"7", b"file://build-01/home/me"]).as_deref(), Some("build-01"));
        assert_eq!(machine_of(&[b"7", b"file:///home/me"]), None);
        assert_eq!(machine_of(&[b"7", b"file://localhost/home/me"]), None);
        // A path with a semicolon in it arrives in pieces; the machine is in the first
        assert_eq!(machine_of(&[b"7", b"file://box/a", b"b"]).as_deref(), Some("box"));
        assert_eq!(machine_of(&[b"9", b"9", b"C:\\work"]), None);
        assert_eq!(machine_of(&[b"0", b"a title"]), None);
    }
}

/// Read a notification out of an OSC sequence, in any of the three spellings
/// terminals have settled on.
///
/// Worth taking all three: this is how a CLI that has never heard of this app
/// still gets to say "I need you" — no profile to write, no hook to install.
/// The parts are simply named differently by each.
/// A hook report written by `agenthook::far_line`:
/// `7727 ; shikisha-hook ; <kind> ; <sent ms> ; <base64 JSON>`. The kind is
/// one this app writes (`session`, `state:<STATE>`) and nothing else
fn far_hook_of(params: &[&[u8]]) -> Option<(String, u64, serde_json::Value)> {
    use base64::Engine as _;
    let [code, tag, kind, sent, body] = params else { return None };
    if *code != crate::agenthook::FAR_OSC.as_bytes() || *tag != crate::agenthook::FAR_OSC_TAG.as_bytes() {
        return None;
    }
    let kind = std::str::from_utf8(kind).ok()?.trim().to_string();
    if kind != "session" && !kind.starts_with("state:") {
        return None;
    }
    let sent = std::str::from_utf8(sent).ok()?.trim().parse::<u64>().unwrap_or(0);
    let json = base64::engine::general_purpose::STANDARD.decode(body.trim_ascii()).ok()?;
    let v = serde_json::from_slice(&json).unwrap_or_default();
    Some((kind, sent, v))
}

fn note_of(params: &[&[u8]]) -> Option<(String, String)> {
    let text = |b: &[u8]| String::from_utf8_lossy(b).trim().to_string();
    let joined = |from: usize| {
        params[from..]
            .iter()
            .map(|p| text(p))
            .collect::<Vec<_>>()
            .join(";")
    };
    match params.first().map(|p| text(p)).as_deref() {
        // \e]9;body\a — the oldest and simplest: a body and nothing else.
        //
        // ConEmu later crowded the same number with numbered sub-commands, and
        // they travel: \e]9;4;1;50\a is a progress bar at 50%, which reaches us
        // intact through ConPTY and used to arrive on screen as a notification
        // reading "4;1;50" -- once per percent, forwarded to whatever phone the
        // automation points at. So a numeric first part is read as one of those
        // instead of as a sentence. Only 2 ("show this message") is something a
        // person is meant to read; the rest are not notifications at all
        Some("9") if params.len() > 1 => match conemu_sub(params) {
            None => Some((String::new(), joined(1))),
            Some(2) if params.len() > 2 => Some((String::new(), joined(2))),
            Some(_) => None,
        },
        // \e]777;notify;title;body\a
        Some("777") if params.len() > 2 && text(params[1]) == "notify" => {
            Some((text(params[2]), joined(3)))
        }
        // \e]99;<key=value:…>;payload\e\ — metadata, then the text. `p=title`
        // says the payload is the title rather than the body
        Some("99") if params.len() > 1 => {
            let meta = joined(1);
            let (keys, payload) = match meta.rsplit_once(':') {
                Some((k, v)) if k.contains('=') => (k.to_string(), v.to_string()),
                _ => (String::new(), meta),
            };
            if payload.trim().is_empty() {
                return None;
            }
            match keys.contains("p=title") {
                true => Some((payload, String::new())),
                false => Some((String::new(), payload)),
            }
        }
        _ => None,
    }
}

/// Output a program asked to have shown all at once, held until it says the
/// picture is whole.
///
/// A full-screen program redraws in many small writes, and a terminal that
/// shows each as it comes shows the screen half drawn: the old bottom under
/// a new top, a list with a hole where the selection will be. So a program
/// says "hold on" before it starts (`CSI ? 2026 h`) and "now" when it is
/// done (`CSI ? 2026 l`), and the terminal shows nothing in between. The
/// AI CLIs do, on every frame. Not held, their redraws reached a phone as a
/// flicker of half pictures, and state detection read screens that never
/// were.
///
/// Held here, before the parser, and handed over in one piece: the parser
/// is locked for the whole of it, so nothing that looks at the screen -- the
/// drawing, the detection -- can look in the middle. A program that says
/// "hold on" and never "now" (killed, cut off) is not believed for long.
///
/// **What is not held:** a question the program puts to its terminal in the
/// middle of a picture (where the caret is, what the terminal is). The
/// program is waiting for the answer, and one that gives the terminal a
/// short while to give it would take a held question for no answer. So what
/// is held is let go up to the question, which is then answered, and the
/// rest of the picture is held as before
#[derive(Default)]
pub struct Synced {
    held: Vec<u8>,
    since: Option<Instant>,
    /// Where in a control sequence the output stands, carried from one read
    /// to the next: a read ends wherever it ends, in the middle of "hold on"
    /// as readily as anywhere
    at: Reading,
    /// Whether a picture is being held now, for whoever answers the program
    /// (the same as `since`, where it can be read without this lock)
    holding: Arc<AtomicBool>,
}

type SharedSynced = Arc<Mutex<Synced>>;

/// Where the output stands in a control sequence
#[derive(Default)]
enum Reading {
    #[default]
    Plain,
    /// After ESC
    Esc,
    /// In `ESC [`: its parameters and what else came before its last letter
    Csi(Vec<u8>),
    /// In a string (`ESC ]`, `ESC P` and the like, named by `kind`): how it
    /// starts, and whether the ESC that may end it has come
    Text { kind: u8, head: Vec<u8>, esc: bool },
}

/// What a control sequence that just ended means for what is held
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mark {
    /// "Hold on": `CSI ? 2026 h`
    Hold,
    /// "Now": `CSI ? 2026 l`
    Show,
    /// A question the terminal answers
    Asked,
}

/// How much of a control sequence is kept to tell what it is
const READ_MOST: usize = 48;

/// What the control sequence `ESC [ seq last` means
fn csi_mark(seq: &[u8], last: u8) -> Option<Mark> {
    let private = seq.first() == Some(&b'?');
    let numbers = &seq[usize::from(private || seq.first() == Some(&b'>'))..];
    let plain = numbers.iter().all(|b| b.is_ascii_digit() || *b == b';');
    let mut params = numbers.split(|b| *b == b';').map(|p| std::str::from_utf8(p).ok().and_then(|p| p.parse::<u32>().ok()));
    match last {
        // With other modes in the same sequence as readily as alone
        b'h' | b'l' if private && plain && params.any(|p| p == Some(2026)) => Some(if last == b'h' { Mark::Hold } else { Mark::Show }),
        // Where the caret is and whether the terminal is well; what the
        // terminal is; its parameters
        b'n' | b'c' => Some(Mark::Asked),
        b'x' if plain => Some(Mark::Asked),
        // Whether a mode is set
        b'p' if seq.contains(&b'$') => Some(Mark::Asked),
        // The keyboard in force; the terminal's name and version
        b'u' if private => Some(Mark::Asked),
        b'q' if seq.first() == Some(&b'>') => Some(Mark::Asked),
        // The window's size, in its several units
        b't' if plain && params.next().flatten().is_some_and(|p| (13..=21).contains(&p)) => Some(Mark::Asked),
        _ => None,
    }
}

/// What a string that just ended means: a colour or the clipboard asked for
/// (`OSC ... ; ?`), a setting or a capability asked for (`DCS $ q`, `DCS + q`)
fn text_mark(kind: u8, head: &[u8]) -> Option<Mark> {
    let asked = match kind {
        b']' => head.windows(2).any(|w| w == b";?"),
        b'P' => head.starts_with(b"$q") || head.starts_with(b"+q"),
        _ => false,
    };
    asked.then_some(Mark::Asked)
}

/// How long, and how much, is held for a picture that is never said to be
/// whole
const SYNC_FOR: std::time::Duration = std::time::Duration::from_secs(1);
const SYNC_MOST: usize = 4 * 1024 * 1024;

impl Synced {
    /// One more byte of output: what the control sequence it ends means,
    /// when it ends one that means something here
    fn read(&mut self, b: u8) -> Option<Mark> {
        const ESC: u8 = 0x1b;
        // The two controls that give a sequence up where it stands
        const GIVEN_UP: [u8; 2] = [0x18, 0x1a];
        match &mut self.at {
            Reading::Plain => {
                if b == ESC {
                    self.at = Reading::Esc;
                }
                None
            }
            Reading::Esc => {
                self.at = match b {
                    b'[' => Reading::Csi(Vec::new()),
                    b']' | b'P' | b'_' | b'^' | b'X' => Reading::Text { kind: b, head: Vec::new(), esc: false },
                    ESC => Reading::Esc,
                    _ => Reading::Plain,
                };
                None
            }
            Reading::Csi(seq) => match b {
                ESC => {
                    self.at = Reading::Esc;
                    None
                }
                0x40..=0x7e => {
                    let mark = csi_mark(seq, b);
                    self.at = Reading::Plain;
                    mark
                }
                0x20..=0x3f => {
                    if seq.len() < READ_MOST {
                        seq.push(b);
                    }
                    None
                }
                _ if GIVEN_UP.contains(&b) => {
                    self.at = Reading::Plain;
                    None
                }
                // Another control in the middle is acted on, and the sequence goes on
                _ => None,
            },
            Reading::Text { kind, head, esc } => {
                let ends = (*esc && b == b'\\') || (*kind == b']' && b == 0x07 && !*esc);
                if ends {
                    let mark = text_mark(*kind, head);
                    self.at = Reading::Plain;
                    return mark;
                }
                if *esc {
                    // An ESC that did not end it starts something else
                    self.at = Reading::Esc;
                    return self.read(b);
                }
                match b {
                    ESC => *esc = true,
                    _ if GIVEN_UP.contains(&b) => self.at = Reading::Plain,
                    _ if head.len() < READ_MOST => head.push(b),
                    _ => {}
                }
                None
            }
        }
    }

    fn hold(&mut self, on: bool) {
        self.since = on.then(Instant::now);
        self.holding.store(on, Ordering::SeqCst);
    }

    /// Output as it arrives, handed on to `put` in the pieces the parser is
    /// to be given whole: what is not held, as it comes; what is, when its
    /// end arrives -- or a question in it does
    fn take(&mut self, chunk: &[u8], put: &mut dyn FnMut(&[u8])) {
        let mut from = 0;
        for (i, b) in chunk.iter().enumerate() {
            let Some(mark) = self.read(*b) else { continue };
            let upto = &chunk[from..=i];
            match (mark, self.since.is_some()) {
                // Shown as it comes, up to where it asks to be held
                (Mark::Hold, false) => {
                    put(upto);
                    self.hold(true);
                }
                // Held, up to where it says the picture is whole
                (Mark::Show, true) => {
                    self.held.extend_from_slice(upto);
                    put(&std::mem::take(&mut self.held));
                    self.hold(false);
                }
                // Let go up to the question, which is answered; the rest of
                // the picture is still held
                (Mark::Asked, true) => {
                    self.held.extend_from_slice(upto);
                    put(&std::mem::take(&mut self.held));
                }
                (Mark::Hold, true) | (Mark::Show, false) | (Mark::Asked, false) => continue,
            }
            from = i + 1;
        }
        let rest = &chunk[from..];
        match self.since {
            None if rest.is_empty() => {}
            None => put(rest),
            Some(since) => {
                self.held.extend_from_slice(rest);
                if self.held.len() > SYNC_MOST || since.elapsed() > SYNC_FOR {
                    put(&std::mem::take(&mut self.held));
                    self.hold(false);
                }
            }
        }
    }

    /// What has been held too long with nothing more arriving, to be shown
    /// after all
    fn overdue(&mut self) -> Option<Vec<u8>> {
        match self.since {
            Some(since) if since.elapsed() > SYNC_FOR => self.rest(),
            _ => None,
        }
    }

    /// Whatever is held, to be shown now: nothing more is coming (the
    /// program ended)
    fn rest(&mut self) -> Option<Vec<u8>> {
        self.since?;
        self.hold(false);
        Some(std::mem::take(&mut self.held))
    }
}

/// What turns off everything a program may have asked of its terminal's
/// input, said as the program itself would have said it on its way out:
/// the mouse and how it is spelled, the wheel as arrows, focus reports,
/// wrapped pastes, the arrows' and the keypad's other spellings -- all off,
/// and the caret back
const INPUT_MODES_OFF: &[u8] =
    b"\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1005l\x1b[?1006l\x1b[?1015l\x1b[?1007l\x1b[?1004l\x1b[?2004l\x1b[?1l\x1b>\x1b[?25h";

/// The answer to a program asking what colours its terminal is drawn in
/// (`OSC 10 ; ?` the text, `11` the background, `12` the caret), or
/// `None` when that is not what was asked.
///
/// An AI's CLI set to follow the terminal's theme asks this as it starts
/// and picks its own colours by the answer -- dark words for a light
/// screen, the shade behind a message. Unanswered, it waits out its
/// patience and then guesses: a light screen drawn for a dark one, or the
/// shading left out. One sequence may ask for several in a row
/// (`OSC 10 ; ? ; ?` is the text and then the background), and each is
/// answered as its own
fn colours_asked(params: &[&[u8]], colours: &[(u8, u8, u8); 3]) -> Option<Vec<u8>> {
    let first: usize = std::str::from_utf8(params.first()?).ok()?.parse().ok()?;
    if !(10..=12).contains(&first) || params.len() < 2 {
        return None;
    }
    let mut out = Vec::new();
    for (n, asked) in params[1..].iter().enumerate() {
        let which = first + n;
        // Setting a colour, or one past the three there are: not answered
        if *asked != b"?" || which > 12 {
            continue;
        }
        let (r, g, b) = colours[which - 10];
        // Sixteen bits a part, as the answer has always been written: the
        // eight there are, twice
        out.extend_from_slice(format!("\x1b]{which};rgb:{r:02x}{r:02x}/{g:02x}{g:02x}/{b:02x}{b:02x}\x1b\\").as_bytes());
    }
    (!out.is_empty()).then_some(out)
}

impl QueryResponder {
    /// Keep the window title where state detection can read it, bounded.
    fn store_title(&self, title: &[u8]) {
        let text: String = String::from_utf8_lossy(title).chars().take(TITLE_MAX).collect();
        if let Ok(mut cur) = self.window_title.lock() {
            *cur = text;
        }
    }

    fn reply(&self, bytes: &[u8]) {
        if let Ok(mut w) = self.writer.lock() {
            let _ = w.write_all(bytes);
            let _ = w.flush();
        }
    }
}

impl vt100::Callbacks for QueryResponder {
    fn audible_bell(&mut self, _: &mut vt100::Screen) {
        self.bell.fetch_add(1, Ordering::Relaxed);
    }

    /// A program asking to be noticed. Kept rather than dropped, and kept
    /// bounded: a program in a loop must not be able to fill memory with its
    /// own announcements
    /// The title is not shown anywhere -- the tab already carries the name a
    /// person gave it -- but it is where a CLI says, on purpose and without
    /// being asked, whether a turn is running. State detection reads it.
    fn set_window_title(&mut self, _: &mut vt100::Screen, title: &[u8]) {
        self.store_title(title);
    }

    /// A program in the tab copying something.
    ///
    /// This is how every full-screen tool copies -- tmux, Neovim, fzf, and the
    /// TUIs that AI CLIs are built as. None of them can reach the Windows
    /// clipboard themselves, least of all through ssh, so they hand the text to
    /// the terminal and it is the terminal's job to finish it. Dropping this
    /// (which is what happened before) makes copying inside those tools do
    /// nothing at all, with no error to explain it.
    ///
    /// The other direction -- a program asking to be *given* the clipboard --
    /// is deliberately not implemented: leaving `paste_from_clipboard` alone is
    /// how it stays refused. Whatever was copied last, from any application, is
    /// not something the far end of an ssh session gets to read.
    fn copy_to_clipboard(&mut self, _: &mut vt100::Screen, ty: &[u8], data: &[u8]) {
        let Some(text) = clipboard_text_of(ty, data, self.clipboard_writes) else {
            return;
        };
        if let Some(c) = crate::clipboard() {
            c.set_text(text);
        }
    }

    fn unhandled_osc(&mut self, _: &mut vt100::Screen, params: &[&[u8]]) {
        // The other door to the same slot. The parser hands a plain two-part
        // title to `set_window_title` above; one with a semicolon in it, or one
        // being cleared, arrives here in pieces instead
        if let Some(title) = title_of(params) {
            self.store_title(title.as_bytes());
            return;
        }
        // Asked what colours it is drawn in: answered, like the other
        // questions a program puts to its terminal (see `unhandled_csi`)
        if matches!(params.first(), Some(&(b"10" | b"11" | b"12"))) {
            if let Some(answer) = colours_asked(params, &crate::theme::terminal_colours()) {
                self.reply(&answer);
            }
            return;
        }
        // The machine a shell names in its OSC 7 address -- the one way a
        // terminal on another machine tells us that machine's own name, which
        // a `file://` link it prints is then judged against
        if let Some(machine) = machine_of(params)
            && let Ok(mut m) = self.said_machine.lock()
        {
            *m = machine;
        }
        // Where the shell moved to. Kept rather than acted on: it is the only
        // honest answer to "where is this tab working" once somebody has typed
        // cd, and it is what a tab with no folder of its own can fall back to
        if let Some(cwd) = cwd_of(params) {
            if let Ok(mut c) = self.cwd.lock() {
                *c = cwd;
            }
            return;
        }
        // A hook on another machine reporting what its AI is doing. Kept
        // bounded, as the notes are: a program printing these in a loop must
        // not fill memory
        if let Some(report) = far_hook_of(params) {
            if let Ok(mut h) = self.far_hooks.lock()
                && h.len() < 64 {
                    h.push(report);
                }
            return;
        }
        let Some(note) = note_of(params) else { return };
        if let Ok(mut n) = self.notes.lock()
            && n.len() < 32 {
                n.push(note);
            }
    }

    fn unhandled_csi(
        &mut self,
        screen: &mut vt100::Screen,
        i1: Option<u8>,
        i2: Option<u8>,
        params: &[&[u16]],
        c: char,
    ) {
        let p0 = params.first().and_then(|p| p.first()).copied();
        match (i1, c, p0) {
            // DSR-CPR: cursor position query → \x1b[{row};{col}R (1-based)
            (None, 'n', Some(6)) => {
                let (row, col) = screen.cursor_position();
                self.reply(format!("\x1b[{};{}R", row + 1, col + 1).as_bytes());
            }
            // DSR: terminal status query → OK
            (None, 'n', Some(5)) => self.reply(b"\x1b[0n"),
            // DA1: terminal type query → VT102-equivalent
            (None, 'c', _) => self.reply(b"\x1b[?6c"),
            // DA2: secondary terminal type query
            (Some(b'>'), 'c', _) => self.reply(b"\x1b[>0;0;0c"),
            // Asked whether output can be held to be shown all at once
            // (`CSI ? 2026 $ p`): it can, and whether it is being just now
            // (see `Synced`)
            (Some(b'?'), 'p', Some(2026)) if i2 == Some(b'$') => match self.holding.load(Ordering::SeqCst) {
                true => self.reply(b"\x1b[?2026;1$y"),
                false => self.reply(b"\x1b[?2026;2$y"),
            },
            // The keyboard a program is asking for. Claude Code asks on
            // startup, and so does anything else that wants Shift+Enter to
            // arrive as Shift+Enter instead of as a bare Return.
            //
            // Push what it asks for, pop it back when it leaves, and answer
            // with what is in force. A program that pushed and then died
            // leaves its ask behind, which is why a restart begins with an
            // empty stack
            (Some(b'>'), 'u', _) => {
                if let Ok(mut m) = self.keyboard.lock()
                    && m.len() < KEYBOARD_STACK_MAX {
                        m.push(supported_keyboard_flags(p0.unwrap_or(0)));
                    }
            }
            (Some(b'<'), 'u', _) => {
                if let Ok(mut m) = self.keyboard.lock() {
                    let n = p0.unwrap_or(1).max(1) as usize;
                    let keep = m.len().saturating_sub(n);
                    m.truncate(keep);
                }
            }
            // Set outright, without disturbing what is underneath
            (Some(b'='), 'u', _) => {
                if let Ok(mut m) = self.keyboard.lock() {
                    let flags = supported_keyboard_flags(p0.unwrap_or(0));
                    match m.last_mut() {
                        Some(top) => *top = flags,
                        None => m.push(flags),
                    }
                }
            }
            // Asked what is in force. Answered with what this terminal really
            // does, not with what was asked for: a program told "yes to all of
            // it" by a terminal that means "yes to some of it" ends up waiting
            // for keys that never come
            (Some(b'?'), 'u', _) => {
                let flags = keyboard_flags(&self.keyboard);
                self.reply(format!("\x1b[?{flags}u").as_bytes());
            }
            _ => {}
        }
    }
}

/// The part of a keyboard request this terminal actually honours.
///
/// Only "tell the keys apart" (bit 1). The rest of the protocol -- reporting
/// releases as well as presses, the text a key would have produced, every key
/// as an escape -- is not encoded here, and saying yes to it would leave a
/// program waiting for keys that never arrive. Answering honestly costs a
/// feature; answering generously costs the keyboard.
pub(crate) fn supported_keyboard_flags(asked: u16) -> u8 {
    (asked & 1) as u8
}

/// Whether the bridge on `at` is connected and holds terminals
fn far_holds(at: &crate::farterm::Place) -> bool {
    at.link().is_some_and(|l| l.holds("terms"))
}

/// What the AIs on the machine a tab's entry names do while the app is
/// away, when the person chose it and put the bridge there: its terminals
/// are then held by the bridge (far-keep plan §4.3). None: they are opened
/// as they always were
fn held_away(host: Option<&str>) -> Option<crate::config::Away> {
    let host = host?;
    let c = crate::config::load()?;
    let away = c.hosts.iter().find(|h| h.name == host)?.away_now()?;
    c.bridges.iter().any(|b| b == host).then_some(away)
}

pub fn pty_write(writer: &PtyWriter, bytes: &[u8]) -> Result<()> {
    let mut w = writer.lock().expect("pty writer lock");
    w.write_all(bytes)?;
    Ok(())
}

/// The most that waits to be typed into one tab's program. A program that
/// takes nothing of what it is typed is not going to take more
const TYPED_MOST: u64 = 16 * 1024 * 1024;

/// How many conversations begun inside a tab's own turn it remembers
const NESTED_MOST: usize = 64;

/// How many calls asking questions on the side a tab keeps open at once
const OPEN_ASKS_MOST: usize = 16;

/// What is typed into a tab's program, handed to a thread of the tab's own
/// and typed there, in order.
///
/// A terminal takes what is typed when its program reads, and holds only so
/// much for a program that does not -- one that is stopped, or busy, or has
/// just been pasted more than it reads at once. Typed straight in, the next
/// key then waited for the program, on the thread that draws every tab and
/// hears every key: the whole app stood still behind one tab, and a large
/// paste into a slow program froze it for as long as the program took. Here
/// the key is only put in line; the wait is the tab's own thread's
struct Typed {
    line: std::sync::mpsc::Sender<Vec<u8>>,
    /// How many bytes wait in line, not yet typed
    waiting: Arc<AtomicU64>,
}

impl Typed {
    fn into(mut program: Box<dyn std::io::Write + Send>) -> Self {
        let (line, typed) = std::sync::mpsc::channel::<Vec<u8>>();
        let waiting = Arc::new(AtomicU64::new(0));
        let left = Arc::clone(&waiting);
        std::thread::spawn(move || {
            for bytes in typed {
                let gone = program.write_all(&bytes).and_then(|()| program.flush()).is_err();
                left.fetch_sub(bytes.len() as u64, Ordering::SeqCst);
                if gone {
                    break;
                }
            }
        });
        Self { line, waiting }
    }
}

impl std::io::Write for Typed {
    /// Put in line. Never waits. Refused once the program has left too much
    /// untaken, and once it is gone
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let n = bytes.len() as u64;
        if self.waiting.fetch_add(n, Ordering::SeqCst) + n > TYPED_MOST {
            self.waiting.fetch_sub(n, Ordering::SeqCst);
            return Err(std::io::Error::new(std::io::ErrorKind::WouldBlock, "the program is not taking what it is typed"));
        }
        if self.line.send(bytes.to_vec()).is_err() {
            self.waiting.fetch_sub(n, Ordering::SeqCst);
            return Err(std::io::Error::new(std::io::ErrorKind::BrokenPipe, "the program is gone"));
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// The idle process started solely so a model tab has a display to hold onto.
/// It just sits alive quietly waiting for keystrokes (the screen content is
/// injected by the main process)
fn idle_argv() -> Vec<String> {
    match cfg!(windows) {
        true => vec!["cmd.exe".into(), "/c".into(), "pause>nul".into()],
        // A shell reading a line that never comes. `sleep infinity` would hold
        // just as still, but a shell waiting on its input is the nearer thing
        // to what the Windows side does, and it goes when the terminal goes
        false => vec!["sh".into(), "-c".into(), "read _line".into()],
    }
}

/// What a terminal is given so that a git typed in it signs in as the account
/// its folder chose.
///
/// Nothing at all where nobody has chosen one: a terminal is where a person
/// types git about anything, and it goes on signing in the way this machine
/// already does. An account that cannot be signed in as -- its token never
/// entered, or the store still locked -- is the same silence with a line in
/// the log, because a shell that refused to open over it would be a far worse
/// answer than one where `git push` asks who you are
fn git_env(git: &crate::config::GitUse, title: &str) -> Vec<(String, String)> {
    if matches!(git, crate::config::GitUse::Unset) {
        return Vec::new();
    }
    match git.to_git(true, &crate::git::secret) {
        Ok(who) => who.terminal_env(),
        Err(why) => {
            crate::append_hook_log(&format!(
                "tab \"{title}\": git in this terminal signs in as this machine does ({why})"
            ));
            Vec::new()
        }
    }
}

/// Truncate to at most `max` characters, appending "…" when it had to cut.
/// Character counts (not display width) — fine here since the values are ASCII.
fn clip(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    if max == 0 {
        return String::new();
    }
    let mut r: String = s.chars().take(max - 1).collect();
    r.push('…');
    r
}

/// A compact, ASCII-art-free title card for a model-bridge tab, in the spirit
/// of the CLIs' startup boxes. It identifies the endpoint (model / provider /
/// host) so a blank idle screen doesn't look broken. The width tracks the
/// terminal so it stays intact on narrow windows instead of wrapping.
fn model_title_box(conn: &crate::bridge::ModelConn, cols: u16) -> String {
    // Host portion of the endpoint URL ("https://api.deepseek.com/v1" -> "api.deepseek.com").
    let host = conn
        .url
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or(&conn.url)
        .split('/')
        .next()
        .unwrap_or(&conn.url);
    const HEADER: &str = ">_ SHIKISHA bridge";
    const LABEL_W: usize = 10; // widest label ("provider:"/"endpoint:") + a space
    // (label, value); an empty label is a blank spacer row.
    let rows: [(&str, &str); 5] = [
        ("", ""),
        ("model", &conn.model),
        ("provider", &conn.provider),
        ("endpoint", host),
        ("mode", "internal \u{b7} no ConPTY child"),
    ];
    // Inner text width: fit the longest line, but never exceed the terminal.
    let longest = rows
        .iter()
        .map(|(l, v)| if l.is_empty() { 0 } else { LABEL_W + v.chars().count() })
        .chain(std::iter::once(HEADER.chars().count()))
        .max()
        .unwrap_or(0);
    let body: Vec<String> = rows
        .iter()
        .map(|(label, value)| match label.is_empty() {
            true => String::new(),
            false => format!("{:<LABEL_W$}{value}", format!("{label}:")),
        })
        .collect();
    card(HEADER, &body, longest, cols, CYAN)
}

/// The colours a card is drawn in: one for something working, one for
/// something that needs a person.
const CYAN: &str = "36";
const AMBER: &str = "33";

/// A card in the middle of a tab that is holding a display rather than running
/// something.
///
/// Two tabs do that — a model bridge, and one held back because its folder is
/// not on this machine — and a blank screen in either reads as broken. Drawn
/// once here so the two cannot drift apart, and sized to the terminal so a
/// narrow window folds the words rather than the frame.
fn card(header: &str, body: &[String], want: usize, cols: u16, colour: &str) -> String {
    let max_inner = (cols as usize).saturating_sub(4).max(8);
    let inner = want.max(width_of(header)).clamp(8, max_inner);
    let bar = "\u{2500}".repeat(inner + 2);
    let line = |body: &str| {
        format!(
            "\x1b[{colour}m\u{2502}\x1b[0m {}{} \x1b[{colour}m\u{2502}\x1b[0m\r\n",
            body,
            " ".repeat(inner.saturating_sub(width_of(body)))
        )
    };
    // Lead with a few blank lines so the card stands clear of the top edge.
    let mut out = String::from("\r\n\r\n\r\n");
    out.push_str(&format!("\x1b[{colour}m\u{256d}{bar}\u{256e}\x1b[0m\r\n"));
    out.push_str(&format!(
        "\x1b[{colour}m\u{2502}\x1b[0m \x1b[1;{colour}m{}\x1b[0m{} \x1b[{colour}m\u{2502}\x1b[0m\r\n",
        clip(header, inner),
        " ".repeat(inner.saturating_sub(width_of(header)))
    ));
    for row in body {
        for folded in fold(row, inner) {
            out.push_str(&line(&folded));
        }
    }
    out.push_str(&format!("\x1b[{colour}m\u{2570}{bar}\u{256f}\x1b[0m\r\n"));
    out
}

/// How many columns a string takes on a terminal.
///
/// Counted rather than assumed: a card that holds an English sentence holds a
/// Japanese one too, and Japanese spends two columns per character. Counting
/// characters instead drew the right-hand edge halfway across the text.
fn width_of(s: &str) -> usize {
    use unicode_width::UnicodeWidthStr;
    s.width()
}

/// Break a line to fit, at a space where there is one and anywhere when there
/// is not.
///
/// Japanese is written without spaces, so a folder that breaks only at them
/// does not break Japanese at all — it just runs off the edge. Breaking
/// anywhere is not typesetting, but it is legible, and every character on
/// screen beats a neat rule that hides half of them.
fn fold(s: &str, width: usize) -> Vec<String> {
    if width == 0 {
        return vec![String::new()];
    }
    if width_of(s) <= width {
        return vec![s.to_string()];
    }
    let mut out = Vec::new();
    let mut line = String::new();
    let mut at = 0usize;
    // Where the line could be broken instead of here, and how much of it that
    // would leave behind
    let mut space: Option<(usize, usize)> = None;
    for ch in s.chars() {
        let w = width_of(&ch.to_string());
        if at + w > width && !line.is_empty() {
            match space.filter(|(_, taken)| *taken > 0) {
                // Break at the space, and carry what came after it to the next
                // line rather than losing it
                Some((cut, _)) => {
                    let rest: String = line[cut..].trim_start().to_string();
                    out.push(line[..cut].trim_end().to_string());
                    at = width_of(&rest);
                    line = rest;
                }
                None => {
                    out.push(std::mem::take(&mut line));
                    at = 0;
                }
            }
            space = None;
        }
        if ch == ' ' {
            space = Some((line.len(), at));
        }
        line.push(ch);
        at += w;
    }
    if !line.is_empty() {
        out.push(line);
    }
    out
}

/// The card a tab shows when it is being held back rather than started.
///
/// It says the one thing that matters — this is not your command failing, it
/// is the folder not being here — and names the folder, because the person
/// reading it is about to go and look for it.
fn held_card(held: &Held, cols: u16) -> String {
    let header = held.header();
    let body: Vec<String> = vec![String::new(), held.say(), String::new()];
    let want = body.iter().map(|b| width_of(b)).max().unwrap_or(0).min(56);
    card(&header, &body, want, cols, AMBER)
}

/// Build the launch command.
/// CreateProcess cannot launch extension-less scripts directly (e.g. npm
/// shims) (os error 193), so we search PATH+PATHEXT. A shim npm wrote is
/// read and the program it names started directly; any other .cmd/.bat goes
/// through cmd.exe /c
/// What the program that started this app may have had in its environment
/// that says "you are inside me", and that a program started from here must
/// not be told.
///
/// The app is sometimes started from inside an AI's session (an AI asked to
/// build and run it, an update that restarts it) or from inside one of its
/// own tabs. Left in, Claude Code in every tab takes itself for a session
/// nested in that one and behaves as a child of it; a background job's
/// folder makes its hooks report as that job; and another copy's tab key,
/// pipe and git account would be handed to tabs that are not that tab.
/// Only what marks a session or a tab: what a person sets to configure
/// their CLI (`CLAUDE_CONFIG_DIR`, an API key) is theirs and stays
pub const STARTER_ENV: &[&str] = &[
    "CLAUDECODE",
    "CLAUDE_CODE_CHILD_SESSION",
    "CLAUDE_CODE_ENTRYPOINT",
    "CLAUDE_CODE_EXECPATH",
    "CLAUDE_CODE_MESSAGING_SOCKET",
    "CLAUDE_CODE_MESSAGING_TOKEN",
    "CLAUDE_CODE_SESSION_ATTENDED",
    "CLAUDE_CODE_SESSION_ID",
    "CLAUDE_EFFORT",
    "CLAUDE_PID",
    "CLAUDE_JOB_DIR",
    "SHIKISHA_PIPE",
    "SHIKISHA_TOKEN",
    "SHIKISHA_TAB",
    "SHIKISHA_BRIDGE_SOCK",
    "SHIKISHA_KEY_FILE",
    "SHIKISHA_BRIDGE_PROGRAM",
    "SHIKISHA_GIT_HOST",
    "SHIKISHA_GIT_LOGIN",
    "SHIKISHA_GIT_TOKEN",
];

pub fn build_command(cmd_args: &[String]) -> CommandBuilder {
    let Some(prog) = cmd_args.first() else {
        return CommandBuilder::new(crate::config::machine_shell().1);
    };
    let rest = &cmd_args[1..];
    match resolve_command(prog) {
        Some(path) => {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_ascii_lowercase());
            if cfg!(windows) && matches!(ext.as_deref(), Some("cmd") | Some("bat")) {
                // cmd.exe cannot stand in a folder on a network share: it
                // starts in C:\Windows instead and says so only on a line the
                // program it runs clears, so an AI in such a folder works on
                // whatever it finds from there. It also reads `^ & %` in the
                // arguments as its own. What npm installed needs none of it
                if let Some(direct) = shim_target(&path) {
                    let mut c = CommandBuilder::new(&direct[0]);
                    for a in direct[1..].iter().chain(rest) {
                        c.arg(a);
                    }
                    return c;
                }
                // The line cmd.exe is given must not begin with a quote. When
                // it does -- a script in a folder with a space in its name --
                // and there is a second pair of quotes on it (an argument
                // with a space), cmd takes off the first quote and the last
                // and runs what is left: the path cut at its first space,
                // which is "not recognized as a command". The `@` in front
                // (run this, without echoing it) is what the line begins with
                // instead. `/d`: none of the commands the registry can have
                // cmd run at every start
                let mut c = CommandBuilder::new("cmd.exe");
                c.arg("/d");
                c.arg("/c");
                c.arg("@");
                c.arg(path);
                for a in rest {
                    c.arg(a);
                }
                c
            } else {
                let mut c = CommandBuilder::new(path);
                for a in rest {
                    c.arg(a);
                }
                c
            }
        }
        // If it can't be resolved, pass it through as-is so the error surfaces
        None => {
            let mut c = CommandBuilder::new(prog);
            for a in rest {
                c.arg(a);
            }
            c
        }
    }
}

/// A batch script in a folder with a space in its name, given an argument
/// with a space in it, is run -- by the real cmd.exe, which is what decides
/// (it takes the first and the last quote off a line that begins with one)
#[cfg(all(test, windows))]
#[test]
fn a_batch_script_under_a_spaced_folder_gets_its_quoted_arguments() {
    let dir = std::env::temp_dir().join(format!("shikisha cmd {}", crate::random_hex(6))).join("Program Files (x86)");
    std::fs::create_dir_all(&dir).unwrap();
    let script = dir.join("say it.cmd");
    std::fs::write(&script, "@echo off
echo [%~1] [%~2] [%~3]
").unwrap();
    let words = launch_argv(&[script.to_string_lossy().into_owned(), "one two".into(), "plain".into(), "a (b) c".into()]);
    assert_eq!(&words[..3], ["cmd.exe", "/d", "/c"].map(String::from));
    let out = std::process::Command::new(&words[0]).args(&words[1..]).output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{said}{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(said.trim(), "[one two] [plain] [a (b) c]");
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// The words `build_command` starts, for a process started another way than a
/// tab's terminal: one way of starting an installed program, wherever it is
/// started from
pub fn launch_argv(cmd_args: &[String]) -> Vec<String> {
    build_command(cmd_args).get_argv().iter().map(|a| a.to_string_lossy().into_owned()).collect()
}

/// The program a shim npm wrote starts, and the words it puts in front of the
/// arguments: `[claude.exe]`, or `[node.exe, codex.js]`. None for anything
/// else -- a shim another tool wrote, or one somebody changed -- which is
/// left to cmd.exe as it is
fn shim_target(shim: &std::path::Path) -> Option<Vec<String>> {
    // npm writes a few hundred bytes; a file much larger is not one of those
    let text = std::fs::read(shim).ok().filter(|b| b.len() <= 4096)?;
    let dir = shim.parent()?.to_str()?;
    let node = || {
        let beside = std::path::Path::new(dir).join("node.exe");
        let node = match beside.is_file() {
            true => beside,
            false => resolve_command("node")?,
        };
        let exe = node.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"));
        exe.then(|| node.to_string_lossy().into_owned())
    };
    let words = read_shim(std::str::from_utf8(&text).ok()?, dir, node)?;
    std::path::Path::new(&words[0]).is_file().then_some(words)
}

/// What a shim npm wrote runs, with its folder `dir` filled in.
///
/// Every line has to be one npm writes, so a shim that does anything more
/// than find its own folder and node is not started in a way that skips what
/// it does. The one line that runs is `<program> [words] %*`, where the
/// program is the shim's own `node` (`"%_prog%"`, asked of `node`) or a
/// program in its folder
fn read_shim(text: &str, dir: &str, node: impl FnOnce() -> Option<String>) -> Option<Vec<String>> {
    const NPM_LINES: [&str; 17] = [
        "@echo off",
        "goto start",
        ":find_dp0",
        "set dp0=%~dp0",
        "exit /b",
        ":start",
        "setlocal",
        "call :find_dp0",
        r#"if exist "%dp0%\node.exe" ("#,
        r#"set "_prog=%dp0%\node.exe""#,
        ") else (",
        r#"set "_prog=node""#,
        "set pathext=%pathext:;.js;=;%",
        ")",
        "endlocal",
        "exit /b %errorlevel%",
        "",
    ];
    let mut runs = None;
    for line in text.lines().map(str::trim) {
        if line.contains("%*") {
            if runs.replace(line).is_some() {
                return None;
            }
        } else if !NPM_LINES.contains(&line.to_ascii_lowercase().as_str()) {
            return None;
        }
    }
    // What comes after the last `&` is the program: npm puts `endLocal &
    // ... & ` in front of a node one
    let mut quoted = false;
    let last = runs?.char_indices().filter(|&(_, c)| {
        quoted ^= c == '"';
        c == '&' && !quoted
    }).last();
    let runs = &runs?[last.map_or(0, |(i, _)| i + 1)..];
    let mut words: Vec<String> = Vec::new();
    let mut rest = runs.trim_start();
    while !rest.is_empty() {
        let (word, after) = match rest.strip_prefix('"') {
            Some(inner) => inner.split_once('"')?,
            None => rest.split_once(char::is_whitespace).unwrap_or((rest, "")),
        };
        words.push(word.to_string());
        rest = after.trim_start();
    }
    if words.pop()? != "%*" || words.is_empty() {
        return None;
    }
    let here = format!(r"{}\", dir.trim_end_matches('\\'));
    let fill = |w: &str| -> Option<String> {
        let w = w.replace(r"%dp0%\", &here).replace("%dp0%", &here).replace(r"%~dp0\", &here).replace("%~dp0", &here);
        (!w.contains('%')).then_some(w)
    };
    let program = match words[0].as_str() {
        "%_prog%" => node()?,
        w => fill(w).filter(|p| p.to_ascii_lowercase().ends_with(".exe"))?,
    };
    std::iter::once(Some(program)).chain(words[1..].iter().map(|w| fill(w))).collect()
}

/// Whether a command `build_command` put together is started by cmd.exe
fn through_cmd(cmd: &CommandBuilder) -> bool {
    cfg!(windows)
        && cmd.get_argv().first().and_then(|p| std::path::Path::new(p).file_stem().map(|s| s.to_ascii_lowercase()))
            .is_some_and(|s| s == "cmd")
}

/// The folder cmd.exe is started in, for a tab whose folder is `cwd`: the
/// folder itself, or for a folder on a network share the same folder through
/// the drive letter this PC gave the share. None when cmd.exe cannot be
/// started there -- a share no letter leads to
fn folder_for_cmd(cwd: &std::path::Path) -> Option<std::path::PathBuf> {
    match crate::folders::unc_of(cwd) {
        None => Some(cwd.to_path_buf()),
        Some(_) => crate::folders::by_letter(cwd),
    }
}

#[cfg(test)]
mod shim_tests {
    use super::read_shim;

    const DIR: &str = r"C:\Users\me\AppData\Roaming\npm";

    /// A program npm installed as one: the shim starts it and nothing else
    #[test]
    fn a_shim_for_a_program_starts_the_program() {
        let shim = "@ECHO off\r\nGOTO start\r\n:find_dp0\r\nSET dp0=%~dp0\r\nEXIT /b\r\n:start\r\nSETLOCAL\r\nCALL :find_dp0\r\n\
                    \"%dp0%\\node_modules\\@anthropic-ai\\claude-code\\bin\\claude.exe\"   %*\r\n";
        assert_eq!(
            read_shim(shim, DIR, || panic!("node was asked for a program that is not node's")),
            Some(vec![format!(r"{DIR}\node_modules\@anthropic-ai\claude-code\bin\claude.exe")]),
        );
    }

    /// A script: started by the node the shim would have picked, with the
    /// words npm put in front of the arguments kept in their place
    #[test]
    fn a_shim_for_a_script_starts_node_with_it() {
        let shim = "@ECHO off\nGOTO start\n:find_dp0\nSET dp0=%~dp0\nEXIT /b\n:start\nSETLOCAL\nCALL :find_dp0\n\n\
                    IF EXIST \"%dp0%\\node.exe\" (\n  SET \"_prog=%dp0%\\node.exe\"\n) ELSE (\n  SET \"_prog=node\"\n  SET PATHEXT=%PATHEXT:;.JS;=;%\n)\n\n\
                    endLocal & goto #_undefined_# 2>NUL || title %COMSPEC% & \"%_prog%\" --no-warnings \"%dp0%\\node_modules\\@openai\\codex\\bin\\codex.js\" %*\n";
        assert_eq!(
            read_shim(shim, DIR, || Some(r"C:\node\node.exe".into())),
            Some(vec![
                r"C:\node\node.exe".to_string(),
                "--no-warnings".into(),
                format!(r"{DIR}\node_modules\@openai\codex\bin\codex.js"),
            ]),
        );
        assert_eq!(read_shim(shim, DIR, || None), None, "a script went ahead with no node to run it");
    }

    /// A shim that does one thing more than npm's is run as it is, by cmd.exe
    #[test]
    fn anything_but_npm_s_shim_is_left_to_cmd() {
        let npm = "@ECHO off\nSETLOCAL\n\"%dp0%\\tool.exe\" %*\n";
        assert!(read_shim(npm, DIR, || None).is_some());
        let extra = "@ECHO off\nSETLOCAL\nSET TOOL_HOME=%~dp0\n\"%dp0%\\tool.exe\" %*\n";
        assert_eq!(read_shim(extra, DIR, || None), None, "a variable the shim sets was skipped");
        let unknown = "@ECHO off\n\"%TOOL_HOME%\\tool.exe\" %*\n";
        assert_eq!(read_shim(unknown, DIR, || None), None, "a variable nobody filled in was run");
        let twice = "@ECHO off\n\"%dp0%\\a.exe\" %*\n\"%dp0%\\b.exe\" %*\n";
        assert_eq!(read_shim(twice, DIR, || None), None, "two programs were read as one");
        let script = "@ECHO off\n\"%dp0%\\tool.js\" %*\n";
        assert_eq!(read_shim(script, DIR, || None), None, "a file that is not a program was started");
        let no_args = "@ECHO off\n\"%dp0%\\tool.exe\" %* --last\n";
        assert_eq!(read_shim(no_args, DIR, || None), None, "words after the arguments were dropped");
    }
}

/// Resolve a command to an actual file via PATH: on Windows by the executable
/// extensions (.exe/.com/.cmd/.bat), elsewhere by the permission to run it
pub fn resolve_command(prog: &str) -> Option<std::path::PathBuf> {
    #[cfg(windows)]
    return resolve_windows_command(prog);
    #[cfg(not(windows))]
    return resolve_unix_command(prog);
}

/// A program away from Windows is a file anyone may run (the execute bit),
/// looked for in PATH the way a shell looks; a name with a slash in it is
/// taken as it is written. A file without that bit is not a program however
/// it is named, and a folder is not one either
#[cfg(not(windows))]
fn resolve_unix_command(prog: &str) -> Option<std::path::PathBuf> {
    use std::os::unix::fs::PermissionsExt as _;
    use std::path::{Path, PathBuf};
    let runs = |p: &Path| p.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0);
    if prog.is_empty() {
        return None;
    }
    if prog.contains('/') {
        return runs(Path::new(prog)).then(|| PathBuf::from(prog));
    }
    let here = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&here).map(|dir| dir.join(prog)).find(|p| runs(p))
}

#[cfg(windows)]
fn resolve_windows_command(prog: &str) -> Option<std::path::PathBuf> {
    use std::path::{Path, PathBuf};
    const EXTS: [&str; 4] = ["exe", "com", "cmd", "bat"];

    let has_exec_ext = |p: &Path| {
        p.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| EXTS.contains(&e.to_ascii_lowercase().as_str()))
    };
    let try_base = |base: PathBuf| -> Option<PathBuf> {
        if has_exec_ext(&base) && base.is_file() {
            return Some(base);
        }
        EXTS.iter()
            .map(|e| base.with_extension(e))
            .find(|cand| cand.is_file())
    };

    let p = Path::new(prog);
    // A path that already contains a separator is resolved as-is, without searching PATH
    if p.components().count() > 1 {
        return try_base(p.to_path_buf());
    }
    // This process's PATH, then the one a terminal is really started with.
    // The terminal library builds a new tab's environment from the registry,
    // so a program installed after this app started is found by the launch and
    // was not found here -- which said "not installed" about something that runs
    let here = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&here)
        .chain(std::env::split_paths(&registry_path()))
        .find_map(|dir| try_base(dir.join(prog)))
}

/// The PATH a new terminal gets on Windows: the machine's and then the user's, as the
/// registry holds them now, with `%NAME%` filled in
#[cfg(windows)]
fn registry_path() -> std::ffi::OsString {
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    let read = |root, key: &str| -> Option<String> {
        RegKey::predef(root).open_subkey(key).ok()?.get_value::<String, _>("Path").ok()
    };
    let expand = |s: String| -> String {
        let mut out = String::new();
        let mut rest = s.as_str();
        while let Some(start) = rest.find('%') {
            let Some(len) = rest[start + 1..].find('%') else { break };
            let name = &rest[start + 1..start + 1 + len];
            out.push_str(&rest[..start]);
            match std::env::var(name) {
                Ok(v) if !name.is_empty() => out.push_str(&v),
                _ => out.push_str(&rest[start..start + len + 2]),
            }
            rest = &rest[start + len + 2..];
        }
        out.push_str(rest);
        out
    };
    let machine = read(HKEY_LOCAL_MACHINE, "System\\CurrentControlSet\\Control\\Session Manager\\Environment");
    let user = read(HKEY_CURRENT_USER, "Environment");
    let joined = [machine, user].into_iter().flatten().map(expand).collect::<Vec<_>>().join(";");
    std::ffi::OsString::from(joined)
}

/// Turns a raw process-spawn failure into a gentle, plain-language explanation.
///
/// A portable build is often carried to a PC that doesn't have the configured
/// tool installed, or where a saved absolute folder no longer exists. Both come
/// back from the OS as a bare "file not found", so instead of surfacing that,
/// name the likely cause and point at the setting to change.
pub fn launch_problem_for(name: &str, prog: &str, opts: &TabOptions, raw: &str) -> String {
    // Nothing about a tab on another machine is this machine's to judge.
    // Neither the folder nor the program is here, and both were checked here
    // anyway: a failure on the wire came back as "that folder is not on this
    // PC" and then as "install sh", each true of this machine and neither the
    // reason. What is left is the error itself, which says what happened.
    //
    // Three callers built this explanation out of pieces and two of them
    // forgot a piece; taking the options whole is what makes forgetting
    // impossible
    // Nor is "model" a program to install: it is this app's own word for a
    // connection, and the error already says what is wrong with that connection
    if opts.remote.is_some() || opts.cloud.is_some() || prog == "model" {
        return crate::i18n::tp(
            "msg.start.other",
            &[("name", name), ("error", &raw.replace('\0', ""))],
        );
    }
    launch_problem(name, prog, opts.cwd.as_deref(), raw)
}

pub fn launch_problem(
    name: &str,
    prog: &str,
    cwd: Option<&std::path::Path>,
    raw: &str,
) -> String {
    // A missing working folder and a missing program both surface as
    // "file not found", so check the folder directly rather than guess from the
    // OS error code.
    if let Some(dir) = cwd
        && !dir.as_os_str().is_empty() && !dir.exists() {
            return crate::i18n::tp(
                "msg.start.no_folder",
                &[("name", name), ("path", &dir.display().to_string())],
            );
        }
    // The folder is there, on a network share, and the command needs cmd.exe,
    // which cannot start in it until the share has a drive letter
    if let Some(dir) = cwd
        && !prog.is_empty()
        && folder_for_cmd(dir).is_none()
        && through_cmd(&build_command(&[prog.to_string()]))
    {
        return crate::i18n::tp(
            "msg.start.network_folder",
            &[("name", name), ("cmd", prog), ("path", &dir.display().to_string())],
        );
    }
    // A remote tab's command line is an address, not a program, so "install it"
    // would be the wrong advice: what went wrong is on the wire, and the error
    // itself already says so
    let remote = crate::config::ssh_endpoint(std::slice::from_ref(&prog.to_string())).is_some();
    if !remote && !prog.is_empty() && resolve_command(prog).is_none() {
        return crate::i18n::tp("msg.start.no_command", &[("name", name), ("cmd", prog)]);
    }
    crate::i18n::tp(
        "msg.start.other",
        &[("name", name), ("error", &raw.replace('\0', ""))],
    )
}

/// Return the range to extract as the answer, expressed as depth from the
/// bottom of the screen (depth 0 = bottom row).
///
/// The cursor sits inside the input box. Everything below it is frame, not
/// answer, so we align the starting count with the cursor row. Since this
/// works on position rather than text content, it's never fooled even if the
/// answer's wording happens to coincide with the frame's
pub fn capture_range(rows: u16, cursor_row: u16, since: usize) -> (usize, usize) {
    let below = rows.saturating_sub(1).saturating_sub(cursor_row) as usize;
    // We add `below` so the range reaches the target row. Once it does, we don't pad further
    (below, below.saturating_add(since))
}

/// Turn a row range within the scrollback (row count from the bottom of the
/// screen, lo..=hi) into text.
/// Wrapped rows are joined together, and trailing whitespace is trimmed.
/// One line of history, by its distance from the newest line (0 = newest).
///
/// Reading history means moving the screen's own viewport, which is why this
/// and `extract_text` both put it back afterwards: the viewport is what the
/// person is looking at, not a cursor we own
#[cfg(test)]
fn line_at<CB: vt100::Callbacks>(p: &mut vt100::Parser<CB>, d: usize, cols: u16) -> String {
    let max = furthest_back(p);
    let s = d.min(max);
    let (rows, _) = p.screen().size();
    p.screen_mut().set_scrollback(s);
    let r = (rows as usize).saturating_sub(1).saturating_sub(d - s);
    p.screen().rows(0, cols).nth(r).unwrap_or_default()
}

/// How many lines back a search across every tab looks
const SEARCH_BACK: usize = 3000;

/// How far back the history goes, in lines
fn furthest_back<CB: vt100::Callbacks>(p: &mut vt100::Parser<CB>) -> usize {
    let saved = p.screen().scrollback();
    p.screen_mut().set_scrollback(usize::MAX / 2);
    let max = p.screen().scrollback();
    p.screen_mut().set_scrollback(saved);
    max
}

/// Every line of the history and the screen holding `needle`, in any case, by
/// distance from the newest line (as [`find_line`] counts), oldest first.
///
/// Read a screen at a time rather than a line at a time: a long history is
/// thousands of lines, and asking for each one alone moves the viewport and
/// lays out a whole screen to read one row of it
pub fn lines_with<CB: vt100::Callbacks>(p: &mut vt100::Parser<CB>, needle: &str, cols: u16) -> Vec<usize> {
    let needle = needle.to_lowercase();
    if needle.trim().is_empty() {
        return Vec::new();
    }
    let saved = p.screen().scrollback();
    let max = furthest_back(p);
    let rows = p.screen().size().0.max(1) as usize;
    let top = max + rows - 1;
    let mut hits = Vec::new();
    // The lowest distance not looked at yet. A view stands `at` lines back
    // and shows the lines from `at` to `at + rows - 1`, newest at the bottom
    let mut next = 0usize;
    while next <= top {
        p.screen_mut().set_scrollback(next.min(max));
        let at = p.screen().scrollback();
        for (r, text) in p.screen().rows(0, cols).enumerate() {
            let d = at + rows - 1 - r;
            if d >= next && text.to_lowercase().contains(&needle) {
                hits.push(d);
            }
        }
        next = at + rows;
    }
    p.screen_mut().set_scrollback(saved);
    hits.sort_unstable_by(|a, b| b.cmp(a));
    hits.dedup();
    hits
}

/// The newest stretch of the history and the screen as text, oldest line
/// first, stopping once about `most` characters are read: what a terminal
/// said lately, for somebody who was not watching it. Blank runs are kept to
/// one blank line, and trailing blanks on a line are dropped -- a full-screen
/// program pads every row out to the width.
///
/// Read a screen at a time, like [`lines_with`], and the view put back where
/// it stood
pub fn recent_text<CB: vt100::Callbacks>(p: &mut vt100::Parser<CB>, most: usize, cols: u16) -> String {
    let saved = p.screen().scrollback();
    let max = furthest_back(p);
    let rows = p.screen().size().0.max(1) as usize;
    let top = max + rows - 1;
    // Newest first while reading, so the budget is spent on the latest lines
    let mut lines: Vec<(usize, String)> = Vec::new();
    let mut taken = 0usize;
    let mut next = 0usize;
    'screens: while next <= top {
        p.screen_mut().set_scrollback(next.min(max));
        let at = p.screen().scrollback();
        let view: Vec<String> = p.screen().rows(0, cols).collect();
        for (r, text) in view.into_iter().enumerate().rev() {
            let d = at + rows - 1 - r;
            if d < next {
                continue;
            }
            let text = text.trim_end().to_string();
            taken += text.chars().count() + 1;
            lines.push((d, text));
            if taken >= most {
                break 'screens;
            }
        }
        next = at + rows;
    }
    p.screen_mut().set_scrollback(saved);
    lines.sort_unstable_by_key(|l| std::cmp::Reverse(l.0));
    let mut out = String::new();
    let mut blank = false;
    for (_, text) in lines {
        if text.is_empty() {
            if !blank && !out.is_empty() {
                out.push('\n');
            }
            blank = true;
            continue;
        }
        blank = false;
        out.push_str(&text);
        out.push('\n');
    }
    out.trim_end().to_string()
}

/// The nearest line containing `needle`, starting from `from` and moving in
/// one direction, then wrapping once.
///
/// Wrapping is what makes one key enough. Copy mode opens at the newest line,
/// where searching "down" has nothing below it to find — a search that
/// answered "no matches" there would be technically right and useless. So it
/// looks the other way rather than stopping, and either way it stops before
/// coming back to where it began.
pub fn find_line<CB: vt100::Callbacks>(
    p: &mut vt100::Parser<CB>,
    needle: &str,
    from: usize,
    up: bool,
    cols: u16,
) -> Option<usize> {
    let needle = needle.to_lowercase();
    if needle.is_empty() {
        return None;
    }
    // Every line holding it, read a screen at a time: a line at a time laid
    // out a whole screen for each line of a history thousands long
    let mut hits = Vec::new();
    each_line(p, 0, usize::MAX, cols, |d, text, _| {
        if text.to_lowercase().contains(&needle) {
            hits.push(d);
        }
        true
    });
    // Newest first. Looking up (further back) begins just past where we are;
    // looking down begins where we are; either carries on past the end once
    match up {
        true => hits.iter().copied().find(|d| *d > from).or_else(|| hits.first().copied()),
        false => hits.iter().rev().copied().find(|d| *d <= from).or_else(|| hits.last().copied()),
    }
}

/// Each line from `lo` to `hi` lines back (0 = newest), newest first, with
/// whether it runs on into the line after it; `see` answers false to stop.
///
/// Read a screen at a time, the way [`lines_with`] reads, and the view put
/// back where it stood: the view is what the person is looking at
fn each_line<CB: vt100::Callbacks>(
    p: &mut vt100::Parser<CB>,
    lo: usize,
    hi: usize,
    cols: u16,
    mut see: impl FnMut(usize, String, bool) -> bool,
) {
    let saved = p.screen().scrollback();
    let max = furthest_back(p);
    let rows = p.screen().size().0.max(1) as usize;
    let hi = hi.min(max + rows - 1);
    let mut next = lo;
    'screens: while next <= hi {
        p.screen_mut().set_scrollback(next.min(max));
        let at = p.screen().scrollback();
        let view: Vec<String> = p.screen().rows(0, cols).collect();
        // The bottom row is the newest of the view
        for r in (0..rows).rev() {
            let d = at + rows - 1 - r;
            if d < next {
                continue;
            }
            if d > hi {
                break 'screens;
            }
            let wrapped = p.screen().row_wrapped(r as u16);
            if !see(d, view.get(r).cloned().unwrap_or_default(), wrapped) {
                break 'screens;
            }
        }
        next = at + rows;
    }
    p.screen_mut().set_scrollback(saved);
}

pub fn extract_text<CB: vt100::Callbacks>(
    p: &mut vt100::Parser<CB>,
    lo: usize,
    hi: usize,
    cols: u16,
) -> String {
    // A screen at a time, newest first, then written out oldest first: a long
    // answer is thousands of lines, and each read alone laid out a screen
    let mut lines: Vec<(String, bool)> = Vec::new();
    each_line(p, lo, hi, cols, |_, line, wrapped| {
        lines.push((line, wrapped));
        true
    });
    let mut out = String::new();
    for (line, wrapped) in lines.into_iter().rev() {
        if wrapped {
            out.push_str(&line);
        } else {
            out.push_str(line.trim_end());
            out.push('\n');
        }
    }
    out
}

/// Does this input contain a "submit"?
///
/// The contents of a bracketed paste are just body text, so a newline inside
/// it is not a submit. If typing or pasting alone counted as submitting, a
/// screen that simply went idle mid-typing would be misread as a completed
/// response
pub fn contains_submit(bytes: &[u8]) -> bool {
    const START: &[u8] = b"\x1b[200~";
    const END: &[u8] = b"\x1b[201~";
    let mut in_paste = false;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i..].starts_with(START) {
            in_paste = true;
            i += START.len();
        } else if bytes[i..].starts_with(END) {
            in_paste = false;
            i += END.len();
        } else {
            if !in_paste && matches!(bytes[i], b'\r' | b'\n') {
                return true;
            }
            i += 1;
        }
    }
    false
}

/// Turn the screen into text exactly as displayed (1 screen row = 1 line).
///
/// `Screen::contents()` joins rows treated as wrapped without a newline.
/// That's correct as plain text, but ASCII art that draws all the way to the
/// edge of every line gets treated as wrapped on every row, collapsing the
/// entire screen into a single line.
/// When the goal is to carry the visual layout, rows need to be preserved
pub fn visible_text(screen: &vt100::Screen) -> String {
    let (_, cols) = screen.size();
    screen
        .rows(0, cols)
        .map(|l| l.trim_end().to_string())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Hash of the screen content. The bottom `ignore_bottom` rows are excluded
/// from the judgment
/// (status bars like byobu/tmux update their clock every second, and if we
///  looked at raw output activity the tab would look BUSY forever).
/// What `decoration` matches is taken out of every row first, for the same
/// reason: a CLI's own animation at rest (see `ProfileFile::screen_decoration`)
pub fn screen_hash(screen: &vt100::Screen, ignore_bottom: u16, decoration: Option<&regex::Regex>) -> u64 {
    use std::hash::{Hash as _, Hasher as _};
    let (rows, cols) = screen.size();
    let keep = rows.saturating_sub(ignore_bottom) as usize;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for line in screen.rows(0, cols).take(keep) {
        match decoration {
            // A blank where the dot was, as the cell is once it goes out:
            // the dots twinkle in cells that are otherwise empty
            Some(d) => d.replace_all(&line, " ").trim_end().hash(&mut h),
            None => line.hash(&mut h),
        }
    }
    h.finish()
}

#[cfg(test)]
mod changed_span_tests {
    use super::Tab;

    fn rows(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    /// In a full-screen TUI, anything that was already on screen before
    /// execution must not be included in the answer.
    ///
    /// Claude Code doesn't scroll, so "rows written since execution" couldn't
    /// be counted, and the whole visible screen was captured instead. As a
    /// result, the startup banner and the input box frame were being sent to
    /// the other AI too
    #[test]
    fn what_was_already_on_screen_is_not_the_answer() {
        let before = rows(&[
            "  Claude Code v2.1.223", // startup banner
            "  D:\\project",
            "",
            "────────",             // top edge of frame
            "> 質問",
            "────────",             // bottom edge of frame
            "  ? for shortcuts",
        ]);
        let now = rows(&[
            "  Claude Code v2.1.223", // unchanged
            "  D:\\project",
            "",
            "答えの1行目", // changed starting here
            "答えの2行目",
            "────────", // unchanged again (back to the frame)
            "  ? for shortcuts",
        ]);
        assert_eq!(
            Tab::changed_span(&before, &now),
            (3, 5),
            "drops the banner and the frame, keeping only the two rows that changed"
        );
    }

    /// If no answer has arrived yet, nothing should be returned
    #[test]
    fn an_unchanged_screen_yields_nothing() {
        let same = rows(&["a", "b", "c"]);
        assert_eq!(Tab::changed_span(&same, &same), (0, 0));
    }

    /// Trim only the edges, and don't touch the middle.
    ///
    /// Even if a row identical to a pre-execution row happens to appear in
    /// the middle of the answer, it must not be cut there
    #[test]
    fn a_coincidence_in_the_middle_does_not_split_the_answer() {
        let before = rows(&["枠", "x", "同じ行", "y", "枠"]);
        let now = rows(&["枠", "答え1", "同じ行", "答え2", "枠"]);
        assert_eq!(
            Tab::changed_span(&before, &now),
            (1, 4),
            "it does not cut at a match in the middle"
        );
    }

    /// If the row count changed, the bottom edges no longer correspond, so decide from the top edge alone
    #[test]
    fn a_resized_screen_falls_back_to_the_top_edge() {
        let before = rows(&["枠", "x"]);
        let now = rows(&["枠", "答え", "増えた行"]);
        assert_eq!(Tab::changed_span(&before, &now), (1, 3));
    }

    /// If we never captured the pre-execution screen, don't trim anything (fail safe)
    #[test]
    fn without_a_snapshot_nothing_is_removed() {
        let now = rows(&["a", "b", "c"]);
        assert_eq!(Tab::changed_span(&[], &now), (0, 3));
    }
}

#[cfg(test)]
mod capture_range_tests {
    use super::capture_range;

    /// Anything below the input box must not be passed along as part of the answer.
    ///
    /// What the user saw was 'Use /skills to list available skills' and
    /// 'gpt-5.5 medium  D:\\Test' being forwarded to the other side. Both are
    /// frame drawn below the cursor, not the answer.
    ///
    /// Cut by position, not by text. That way it's never fooled even if the
    /// answer's wording happens to coincide with the frame's, and it doesn't
    /// break when the CLI changes its wording
    #[test]
    fn the_frame_below_the_cursor_is_not_part_of_the_answer() {
        // A 24-row screen; the cursor sits in the input box (4th row from the
        // bottom). The 3 rows below it are a hint row and a status row
        let (lo, hi) = capture_range(24, 20, 10);
        assert_eq!(lo, 3, "it starts counting after skipping the three rows below the cursor");
        assert_eq!(hi, 13, "it takes the ten rows written since running");

        // Plain shell: the cursor sits at the prompt on the bottom row
        let (lo, hi) = capture_range(24, 23, 5);
        assert_eq!((lo, hi), (0, 5), "with no frame below, it counts from the bottom row");

        // If nothing was written, nothing is taken (lo == hi gives 1 row, but
        // that row is the cursor row itself = the input box, so trim drops it)
        let (lo, hi) = capture_range(24, 20, 0);
        assert_eq!(lo, hi, "if nothing was written after running, the range is nearly empty");
    }

    /// Even with a broken screen size, the range calculation alone must not break down
    #[test]
    fn a_broken_screen_size_does_not_panic() {
        assert_eq!(capture_range(0, 0, 0), (0, 0), "zero height");
        assert_eq!(capture_range(1, 5, 3), (0, 3), "the cursor is off screen");
        let (lo, hi) = capture_range(24, 0, usize::MAX);
        assert_eq!(lo, 23);
        assert_eq!(hi, usize::MAX, "the addition does not overflow");
    }
}

#[cfg(test)]
mod tests {
    use super::screen_hash;

    fn argv(s: &str) -> Vec<String> {
        s.split_whitespace().map(String::from).collect()
    }

    fn spec(new_id: &[&str], with_id: &[&str], newest: &[&str]) -> crate::profile::ResumeSpec {
        crate::profile::ResumeSpec {
            new_id: new_id.iter().map(|s| s.to_string()).collect(),
            with_id: with_id.iter().map(|s| s.to_string()).collect(),
            newest_here: newest.iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        }
    }

    /// What a log line calls a conversation must not read as the id itself.
    ///
    /// Both are eight hex characters, and the CLI's own record files are named
    /// with the id -- so a line about a tab carrying `Minted:758c051b` was
    /// taken for an id, looked for on the disk, not found, and written up as a
    /// real fault. The tab was carrying exactly the right conversation.
    /// What another tab sent a model tab is on its screen, with who sent it,
    /// so a reply never stands there alone
    #[test]
    fn a_model_tab_shows_what_it_was_asked_and_by_whom() {
        let line = super::asked_line("Say pong.\n(one word)", Some("turtle"));
        assert!(line.contains("<@turtle>") && line.contains("Say pong.\r\n(one word)"), "{line:?}");
        assert!(!super::asked_line("ping", None).contains("<@"), "a sender was made up");
        let long = "x".repeat(super::ASKED_SHOWN + 50);
        assert!(super::asked_line(&long, None).contains("x …"), "a long brief is not cut short");
    }
    #[test]
    fn what_a_log_calls_a_conversation_cannot_be_read_as_an_id() {
        let s = crate::tab::Session {
            id: "f5943780-66f7-4261-baef-f5082269b8e5".into(),
            source: crate::tab::SessionSource::Minted,
        };
        let said = s.short();
        assert!(said.contains('#'), "it still reads like an id: {said}");
        assert!(!said.contains("f5943780"), "the id itself reached a log line: {said}");
        // ...and the two can still be matched up, which is what the mark is
        // worth: the probe prints the id and this beside each other
        assert!(said.ends_with(&s.digest()), "{said} cannot be matched to anything");
    }

    /// Every line holding the words, from the oldest, each once -- across the
    /// history and the screen, whatever the screen is scrolled to
    #[test]
    fn every_line_holding_the_words_is_found_once() {
        let mut p = vt100::Parser::new(4, 20, 200);
        for i in 0..30 {
            p.process(format!("line {i}{}\r\n", if i % 7 == 0 { " NEEDLE" } else { "" }).as_bytes());
        }
        p.screen_mut().set_scrollback(5);
        let hits = super::lines_with(&mut p, "needle", 20);
        assert_eq!(p.screen().scrollback(), 5, "looking moved what the person was looking at");
        let said: Vec<String> = hits.iter().map(|d| super::line_at(&mut p, *d, 20)).collect();
        assert_eq!(said, ["line 0 NEEDLE", "line 7 NEEDLE", "line 14 NEEDLE", "line 21 NEEDLE", "line 28 NEEDLE"], "{hits:?}");
        assert!(super::lines_with(&mut p, "  ", 20).is_empty(), "blanks are not a search");
        assert!(super::lines_with(&mut p, "haystack", 20).is_empty());
    }

    /// The newest of the history and the screen, oldest line first, within
    /// the budget -- and the view left where the person had it
    #[test]
    fn the_recent_text_is_the_newest_lines_in_order() {
        let mut p = vt100::Parser::new(4, 20, 200);
        for i in 0..30 {
            p.process(format!("line {i}\r\n").as_bytes());
            if i == 10 {
                p.process(b"\r\n\r\n\r\n");
            }
        }
        p.screen_mut().set_scrollback(5);
        let all = super::recent_text(&mut p, 100_000, 20);
        assert_eq!(p.screen().scrollback(), 5, "reading moved what the person was looking at");
        assert!(all.starts_with("line 0\nline 1\n"), "{all}");
        assert!(all.contains("line 10\n\nline 11"), "a run of blank lines is one blank line: {all}");
        assert!(all.ends_with("line 29"), "{all}");
        let some = super::recent_text(&mut p, 30, 20);
        assert!(some.ends_with("line 29") && !some.contains("line 20"), "only the newest: {some}");
        assert!(some.starts_with("line 2"), "{some}");
    }

    /// Read a screen at a time, the text and the searches say what reading
    /// one line at a time said -- wrapped lines joined, every start and both
    /// ways round -- and the view is left where the person had it
    #[test]
    fn reading_a_screen_at_a_time_says_what_a_line_at_a_time_said() {
        let mut p = vt100::Parser::new(4, 10, 200);
        for i in 0..23 {
            let long = if i % 5 == 0 { " and a line too long for one row" } else { "" };
            p.process(format!("row {i}{long}{}\r\n", if i % 3 == 0 { " x" } else { "" }).as_bytes());
        }
        p.screen_mut().set_scrollback(3);
        let max = super::furthest_back(&mut p);
        let top = max + 3;
        // The old way, one line at a time
        let one = |p: &mut vt100::Parser, lo: usize, hi: usize| {
            let mut out = String::new();
            for d in (lo..=hi.min(top)).rev() {
                let s = d.min(max);
                p.screen_mut().set_scrollback(s);
                let r = (3 - (d - s)) as u16;
                let line = p.screen().rows(0, 10).nth(r as usize).unwrap_or_default();
                match p.screen().row_wrapped(r) {
                    true => out.push_str(&line),
                    false => {
                        out.push_str(line.trim_end());
                        out.push('\n');
                    }
                }
            }
            p.screen_mut().set_scrollback(3);
            out
        };
        for (lo, hi) in [(0, 0), (0, 3), (2, 9), (0, top), (5, usize::MAX / 2), (top, top)] {
            assert_eq!(super::extract_text(&mut p, lo, hi, 10), one(&mut p, lo, hi), "{lo}..={hi}");
            assert_eq!(p.screen().scrollback(), 3, "reading moved the view");
        }
        let lines: Vec<String> = (0..=top).map(|d| super::line_at(&mut p, d, 10).to_lowercase()).collect();
        p.screen_mut().set_scrollback(3);
        for from in 0..=top {
            for up in [true, false] {
                let order: Vec<usize> = match up {
                    true => (0..=top).map(|i| (from + 1 + i) % (top + 1)).collect(),
                    false => (0..=top).map(|i| (from + top + 1 - (i % (top + 1))) % (top + 1)).collect(),
                };
                let was = order.into_iter().find(|d| lines[*d].contains(" x"));
                assert_eq!(super::find_line(&mut p, " X", from, up, 10), was, "from {from}, up {up}");
                assert_eq!(p.screen().scrollback(), 3, "searching moved the view");
            }
        }
    }

    #[test]
    fn searching_the_history_wraps_instead_of_giving_up() {
        // Copy mode opens at the newest line. A search that only looked
        // "down" from there would have nothing below it to find and would
        // answer "no matches" while the thing sits plainly above
        let mut p = vt100::Parser::new(4, 20, 200);
        for line in ["alpha", "beta", "NEEDLE here", "gamma", "delta", "epsilon"] {
            p.process(format!("{line}
").as_bytes());
        }
        let found = super::find_line(&mut p, "needle", 0, true, 20).expect("found");
        let text = super::extract_text(&mut p, found, found, 20);
        assert!(text.contains("NEEDLE here"), "it caught the wrong row: {text:?}");
        // Case is not what anyone means when they search a terminal
        assert_eq!(super::find_line(&mut p, "NeEdLe", 0, true, 20), Some(found));
        // The other direction reaches it too, by wrapping past the newest line
        assert_eq!(super::find_line(&mut p, "needle", 0, false, 20), Some(found));
        // Nothing there is nothing there
        assert_eq!(super::find_line(&mut p, "haystack", 0, true, 20), None);
        // ...and an empty search is not a search
        assert_eq!(super::find_line(&mut p, "", 0, true, 20), None);
        // Starting ON the match moves off it rather than standing still, so
        // pressing "next" repeatedly walks rather than sticks
        let again = super::find_line(&mut p, "needle", found, true, 20);
        assert_eq!(again, Some(found), "with nothing else, it wraps around to the same row");
    }

    /// The seam between two reads is the whole difficulty: a Japanese session
    /// splits characters across reads constantly, and calling that "not UTF-8"
    /// would put a notice on every one of them.
    #[test]
    fn a_character_split_across_two_reads_is_still_utf8() {
        let jp = "指揮者".as_bytes();
        let mut w = super::Utf8Watch::default();
        // Byte by byte is the worst case a real read can be
        for i in 0..jp.len() {
            assert!(!w.broken(&jp[i..i + 1]), "misjudged at byte {i}");
        }
        // ...and the same text arriving whole is fine too
        let mut w = super::Utf8Watch::default();
        assert!(!w.broken(jp));
        assert!(!w.broken(b""));
        assert!(!w.broken(b"plain ascii\r\n"));
    }

    #[test]
    fn text_in_another_encoding_is_caught() {
        // "Shikisha" written in Japanese, in Shift_JIS: no lead byte in it can begin a UTF-8 sequence
        let sjis = [0x8Du8, 0x77, 0x8A, 0xF6, 0x8E, 0xD2];
        let mut w = super::Utf8Watch::default();
        assert!(w.broken(&sjis), "CP932 bytes are not UTF-8");
        // The same three bytes, one read at a time, are a character
        let mut w = super::Utf8Watch::default();
        assert!(!w.broken(&[0xE6]), "it may still be partway through");
        assert!(!w.broken(&[0x8C]));
        assert!(!w.broken(&[0x87]), "it completes here (\u{6307})");
        // A lead byte followed by another lead byte is not a seam; nothing can
        // make those two into a character, so it is answered at once
        let mut w = super::Utf8Watch::default();
        assert!(!w.broken(&[0xE6]));
        assert!(w.broken(&[0xE6]), "once a byte that cannot continue it arrives, it is known right there");
    }

    #[test]
    fn every_spelling_of_a_terminal_notification_is_understood() {
        let p = |parts: &[&str]| -> Option<(String, String)> {
            let owned: Vec<Vec<u8>> = parts.iter().map(|s| s.as_bytes().to_vec()).collect();
            let refs: Vec<&[u8]> = owned.iter().map(|v| v.as_slice()).collect();
            super::note_of(&refs)
        };
        // The oldest one carries a body and nothing else
        assert_eq!(p(&["9", "build finished"]), Some((String::new(), "build finished".into())));
        // The common one carries both
        assert_eq!(
            p(&["777", "notify", "Build", "3 tests failed"]),
            Some(("Build".into(), "3 tests failed".into()))
        );
        // A body with a semicolon in it survives being split on semicolons
        assert_eq!(
            p(&["777", "notify", "Build", "failed", "then retried"]),
            Some(("Build".into(), "failed;then retried".into()))
        );
        // The rich one puts metadata first, and says when the text is a title
        assert_eq!(p(&["99", "i=1:d=0:Hello"]), Some((String::new(), "Hello".into())));
        assert_eq!(p(&["99", "i=1:p=title:Done"]), Some(("Done".into(), String::new())));
        // Everything else on the wire is somebody else's business
        assert_eq!(p(&["0", "a window title"]), None);
        assert_eq!(p(&["777", "something-else", "x"]), None);
        assert_eq!(p(&["99", "i=1:d=0:"]), None);
        // ConEmu's numbered sub-commands share OSC 9 with the plain message.
        // A progress bar is not a sentence, and it arrives once per percent --
        // reading it as one put "4;1;50" on screen and on somebody's phone
        assert_eq!(p(&["9", "4", "1", "50"]), None, "progress is not a notification");
        assert_eq!(p(&["9", "4", "0"]), None);
        assert_eq!(p(&["9", "9", "C:\\work"]), None, "the working folder is not a notification either");
        // ...except 2, which exists to put words in front of a person
        assert_eq!(p(&["9", "2", "look at me"]), Some((String::new(), "look at me".into())));
        // A body is still a body: one part can only be text, and text that
        // happens to hold a semicolon is not a sub-command either
        assert_eq!(p(&["9", "50"]), Some((String::new(), "50".into())));
        assert_eq!(
            p(&["9", "Build", "then retried"]),
            Some((String::new(), "Build;then retried".into()))
        );
    }

    /// Asking for the newer keyboard, in the bytes Claude Code really sends.
    ///
    /// Measured, not guessed: `\x1b[>5u` on startup and `\x1b[<u` on the way
    /// out are exactly what came back from `pty_probe --watch claude`.
    ///
    /// The answer to "what are you doing" is the part worth pinning down. It
    /// reports what this terminal actually honours, not what was asked for --
    /// a program told "yes, all of it" by a terminal that means "yes, some of
    /// it" ends up waiting for keys that never come.
    #[test]
    fn a_program_can_ask_for_the_newer_keyboard_and_is_answered_honestly() {
        use std::sync::{Arc, Mutex};
        // A writer that keeps what was sent back, so the answers can be read
        struct Kept(Arc<Mutex<Vec<u8>>>);
        impl std::io::Write for Kept {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(buf);
                Ok(buf.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let keyboard: super::KeyboardMode = Arc::new(Mutex::new(Vec::new()));
        let said: Arc<Mutex<Vec<u8>>> = Arc::new(Mutex::new(Vec::new()));
        let replies: super::PtyWriter =
            Arc::new(Mutex::new(Box::new(Kept(Arc::clone(&said)))));
        let mut p = vt100::Parser::new_with_callbacks(
            24,
            80,
            0,
            super::QueryResponder {
                far_hooks: Default::default(),
                writer: Arc::clone(&replies),
                bell: Arc::new(std::sync::atomic::AtomicU64::new(0)),
                notes: Arc::new(Mutex::new(Vec::new())),
                cwd: Arc::new(Mutex::new(String::new())),
                said_machine: Default::default(),
                holding: Default::default(),
                window_title: Arc::new(Mutex::new(String::new())),
                clipboard_writes: false,
                keyboard: Arc::clone(&keyboard),
            },
        );
        let flags = || super::keyboard_flags(&keyboard);

        // Nothing asked for is the keyboard every terminal has always had
        assert_eq!(flags(), 0);

        // What Claude Code sends on startup. It asks for 5; this terminal does
        // the 1 of it, and says so
        p.process(b"\x1b[>5u");
        assert_eq!(flags(), 1, "of what was asked, it does not hold what it can do");
        p.process(b"\x1b[?u");

        // ...and on the way out it gives it back
        p.process(b"\x1b[<u");
        assert_eq!(flags(), 0, "the request is still there after it left");

        // Set outright, then asked again
        p.process(b"\x1b[=1;1u");
        assert_eq!(flags(), 1);
        p.process(b"\x1b[?u");

        // A program that pushes without popping runs into a floor, not into
        // this app's memory
        for _ in 0..100 {
            p.process(b"\x1b[>1u");
        }
        assert!(
            keyboard.lock().unwrap().len() <= super::KEYBOARD_STACK_MAX,
            "it keeps going along with a program that never stops pushing"
        );

        // Both answers said 1 -- what is honoured, never the 5 that was asked
        let answers = String::from_utf8_lossy(&said.lock().unwrap()).to_string();
        assert_eq!(
            answers, "\x1b[?1u\x1b[?1u",
            "it says it will do even what it cannot: {answers:?}"
        );

        // Asked whether a picture can be held to be shown whole: it can
        p.process(b"\x1b[?2026$p");
        let answers = String::from_utf8_lossy(&said.lock().unwrap()).to_string();
        assert!(answers.ends_with("\x1b[?2026;2$y"), "not told that output can be held: {answers:?}");
        // ...and, while one is, that it is
        p.callbacks().holding.store(true, std::sync::atomic::Ordering::SeqCst);
        p.process(b"\x1b[?2026$p");
        let answers = String::from_utf8_lossy(&said.lock().unwrap()).to_string();
        assert!(answers.ends_with("\x1b[?2026;1$y"), "not told that output is being held: {answers:?}");
    }

    /// What is typed into a tab is put in line and typed in order by the
    /// tab's own thread: a program that does not read holds up nobody who
    /// types, and one that is slow still gets every byte in order
    #[test]
    fn typing_never_waits_on_the_program() {
        use std::io::Write as _;
        // A program that takes a little, slowly
        struct Slow(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);
        impl std::io::Write for Slow {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                std::thread::sleep(std::time::Duration::from_millis(2));
                let n = bytes.len().min(3);
                self.0.lock().unwrap().extend_from_slice(&bytes[..n]);
                Ok(n)
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let got = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut typed = super::Typed::into(Box::new(Slow(std::sync::Arc::clone(&got))));
        let started = std::time::Instant::now();
        let said: Vec<u8> = (0..200u32).flat_map(|n| format!("{n},").into_bytes()).collect();
        for piece in said.chunks(7) {
            typed.write_all(piece).unwrap();
        }
        assert!(started.elapsed() < std::time::Duration::from_millis(100), "typing waited on the program: {:?}", started.elapsed());
        let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while got.lock().unwrap().len() < said.len() && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(*got.lock().unwrap(), said, "what was typed did not arrive whole and in order");

        // A program that takes nothing at all
        struct Deaf(std::sync::mpsc::Receiver<()>);
        impl std::io::Write for Deaf {
            fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
                let _ = self.0.recv();
                Err(std::io::Error::other("gone"))
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let (wake, asleep) = std::sync::mpsc::channel();
        let mut typed = super::Typed::into(Box::new(Deaf(asleep)));
        let started = std::time::Instant::now();
        let much = vec![b'x'; 1024 * 1024];
        let mut refused = false;
        for _ in 0..32 {
            refused = refused || typed.write_all(&much).is_err();
        }
        assert!(started.elapsed() < std::time::Duration::from_secs(5), "typing waited on a program that reads nothing");
        assert!(refused, "kept without end for a program that reads nothing");
        // It is gone: what is typed after that is refused, not kept
        drop(wake);
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while typed.write_all(b"x").is_ok() && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(typed.write_all(b"x").is_err(), "typed into a program that is gone");
    }

    /// A picture a program asked to have shown whole reaches the screen in
    /// one piece, however the reads cut it up; what comes before and after
    /// is shown as it comes
    #[test]
    fn a_picture_asked_to_be_shown_whole_is_handed_over_whole() {
        let fed = |chunks: &[&[u8]]| -> (Vec<String>, super::Synced) {
            let mut held = super::Synced::default();
            let mut put: Vec<String> = Vec::new();
            for c in chunks {
                held.take(c, &mut |whole: &[u8]| put.push(String::from_utf8_lossy(whole).replace('\x1b', "E")));
            }
            (put, held)
        };
        // Not asked for: as it comes
        assert_eq!(fed(&[b"one", b"two"]).0, ["one", "two"]);
        // Asked for, in one read: what is before, then the picture whole,
        // then what is after
        assert_eq!(fed(&[b"before\x1b[?2026hTOP\r\nBOTTOM\x1b[?2026lafter"]).0, ["beforeE[?2026h", "TOP\r\nBOTTOME[?2026l", "after"]);
        // Cut up by the reads, the end itself cut in two: still one piece
        let (put, held) = fed(&[b"\x1b[?2026hTO", b"P\r\n", b"BOTTOM\x1b[?20", b"26l", b"after"]);
        assert_eq!(put, ["E[?2026h", "TOP\r\nBOTTOME[?2026l", "after"]);
        assert!(held.since.is_none() && held.held.is_empty());
        // Nothing is shown until it says the picture is whole
        let (put, held) = fed(&[b"\x1b[?2026hhalf a pic", b"ture"]);
        assert_eq!(put, ["E[?2026h"], "half a picture was shown");
        assert_eq!(held.held, b"half a picture");
        // Two pictures in a row, in one read
        assert_eq!(
            fed(&[b"\x1b[?2026hA\x1b[?2026l\x1b[?2026hB\x1b[?2026l"]).0,
            ["E[?2026h", "AE[?2026l", "E[?2026h", "BE[?2026l"]
        );
        // More than is ever a picture: let go, not kept without end
        let much = vec![b'x'; super::SYNC_MOST + 1];
        let (put, held) = fed(&[b"\x1b[?2026h", &much]);
        assert_eq!(put.len(), 2, "held without end");
        assert!(held.since.is_none());

        // Cut in two anywhere at all -- in the middle of "hold on", of
        // "now", of the picture: everything arrives, in order, and the
        // picture in one piece that ends with "now"
        let whole: &[u8] = b"before\x1b[?2026hTOP\r\nBOTTOM\x1b[?2026lafter";
        for cut in 0..=whole.len() {
            let (put, held) = fed(&[&whole[..cut], &whole[cut..]]);
            assert_eq!(put.concat().replace('E', "\x1b").as_bytes(), whole, "cut at {cut}");
            let picture = put.iter().find(|p| p.contains('T')).unwrap_or_else(|| panic!("cut at {cut}: {put:?}"));
            assert!(picture.contains("BOTTOM") && picture.ends_with("E[?2026l"), "cut at {cut}, the picture came in pieces: {put:?}");
            assert!(held.since.is_none(), "cut at {cut}");
        }
        // Said with another mode in the same sequence
        assert_eq!(fed(&[b"\x1b[?25;2026hA\x1b[?2026;25lB"]).0, ["E[?25;2026h", "AE[?2026;25l", "B"]);
        // Something that only looks like it is not it
        assert_eq!(fed(&[b"\x1b[2026hA", b"\x1b[?12026hB", b"\x1b]0;\x1b[?2026h\x07C"]).0.len(), 3);

        // A question in the middle of a picture is not held: what is held is
        // let go up to it, and the rest of the picture is held as before
        let (put, held) = fed(&[b"\x1b[?2026hhalf\x1b[6n", b"more"]);
        assert_eq!(put, ["E[?2026h", "halfE[6n"]);
        assert_eq!(held.held, b"more");
        assert!(held.holding.load(std::sync::atomic::Ordering::SeqCst));
        for asked in [&b"\x1b[c"[..], b"\x1b[>c", b"\x1b[?2026$p", b"\x1b[?u", b"\x1b[>q", b"\x1b[18t", b"\x1b]11;?\x07", b"\x1b]10;?\x1b\\", b"\x1bP$qm\x1b\\"] {
            let (put, _) = fed(&[b"\x1b[?2026hx", asked, b"y"]);
            assert_eq!(put.len(), 2, "{:?} was held with the picture", String::from_utf8_lossy(asked));
        }
        // What is not a question stays held
        for told in [&b"\x1b[2J"[..], b"\x1b[1;1H", b"\x1b[38;5;1m", b"\x1b]0;title\x07", b"\x1b[8;24;80t", b"\x1b[?25l"] {
            let (put, _) = fed(&[b"\x1b[?2026hx", told, b"y"]);
            assert_eq!(put.len(), 1, "{:?} let the picture go", String::from_utf8_lossy(told));
        }
    }

    /// A program that asks for a picture to be held and never says it is
    /// whole is not believed for long: what it drew is shown after all
    #[test]
    fn a_picture_never_said_to_be_whole_is_shown_after_a_while() {
        let mut held = super::Synced::default();
        let mut put: Vec<Vec<u8>> = Vec::new();
        held.take(b"\x1b[?2026hleft half drawn", &mut |w: &[u8]| put.push(w.to_vec()));
        assert_eq!(held.overdue(), None, "let go at once");
        held.since = std::time::Instant::now().checked_sub(super::SYNC_FOR + std::time::Duration::from_millis(10));
        assert_eq!(held.overdue().as_deref(), Some(&b"left half drawn"[..]));
        assert_eq!(held.overdue(), None);
        // ...and what comes next is shown as it comes
        held.take(b"next", &mut |w: &[u8]| put.push(w.to_vec()));
        assert_eq!(put.last().map(Vec::as_slice), Some(&b"next"[..]));
        // More arriving after too long lets it go as well
        held.take(b"\x1b[?2026hA", &mut |_: &[u8]| {});
        held.since = std::time::Instant::now().checked_sub(super::SYNC_FOR + std::time::Duration::from_millis(10));
        let mut late: Vec<u8> = Vec::new();
        held.take(b"B", &mut |w: &[u8]| late.extend_from_slice(w));
        assert_eq!(late, b"AB");
    }

    /// What a program left switched on is all off after a reset, and what
    /// is on the screen is left where it was
    #[test]
    fn a_reset_puts_away_what_a_program_left_switched_on() {
        let mut p = vt100::Parser::new(24, 80, 0);
        p.process(b"left on screen\x1b[?1002h\x1b[?1006h\x1b[?1007h\x1b[?2004h\x1b[?1h\x1b=\x1b[?25l");
        {
            let s = p.screen();
            assert_ne!(s.mouse_protocol_mode(), vt100::MouseProtocolMode::None);
            assert!(s.bracketed_paste() && s.application_cursor() && s.application_keypad() && s.hide_cursor() && s.alternate_scroll());
        }
        p.process(super::INPUT_MODES_OFF);
        let s = p.screen();
        assert_eq!(s.mouse_protocol_mode(), vt100::MouseProtocolMode::None, "the mouse is still reported");
        assert_eq!(s.mouse_protocol_encoding(), vt100::MouseProtocolEncoding::Default);
        assert!(!s.bracketed_paste(), "pastes are still wrapped");
        assert!(!s.application_cursor(), "the arrows are still in the other spelling");
        assert!(!s.application_keypad());
        assert!(!s.hide_cursor(), "the caret is still hidden");
        assert!(!s.alternate_scroll());
        assert!(s.contents().contains("left on screen"), "the screen was cleared");
    }

    /// A program asking what colours its terminal is drawn in is told, in
    /// the spelling the answer has always had -- and only when it asks
    #[test]
    fn a_program_asking_for_the_terminals_colours_is_answered() {
        let colours = [(0xe6, 0xed, 0xf3), (0x0d, 0x11, 0x17), (0xff, 0x00, 0x80)];
        let asked = |params: &[&[u8]]| super::colours_asked(params, &colours).map(|b| String::from_utf8(b).unwrap());
        assert_eq!(asked(&[b"10", b"?"]).as_deref(), Some("\x1b]10;rgb:e6e6/eded/f3f3\x1b\\"));
        assert_eq!(asked(&[b"11", b"?"]).as_deref(), Some("\x1b]11;rgb:0d0d/1111/1717\x1b\\"));
        assert_eq!(asked(&[b"12", b"?"]).as_deref(), Some("\x1b]12;rgb:ffff/0000/8080\x1b\\"));
        // Several asked for in one go: each answered as its own
        assert_eq!(
            asked(&[b"10", b"?", b"?"]).as_deref(),
            Some("\x1b]10;rgb:e6e6/eded/f3f3\x1b\\\x1b]11;rgb:0d0d/1111/1717\x1b\\")
        );
        // Setting one is not asking, and nothing past the caret is ours
        assert_eq!(asked(&[b"11", b"#000000"]), None);
        assert_eq!(asked(&[b"12", b"?", b"?"]).as_deref(), Some("\x1b]12;rgb:ffff/0000/8080\x1b\\"));
        assert_eq!(asked(&[b"10"]), None);
        assert_eq!(asked(&[b"13", b"?"]), None);
        assert_eq!(asked(&[b"9", b"?"]), None);
    }

    /// The whole path, in the bytes a CLI really sends: parser -> callback ->
    /// the slot state detection reads. Everything above this tests the pieces;
    /// this is the one that would have caught them being wired up wrongly.
    #[test]
    fn the_title_a_program_sets_arrives_where_detection_reads_it() {
        use std::sync::{Arc, Mutex};
        let notes: super::Notes = Arc::new(Mutex::new(Vec::new()));
        let title: super::WindowTitle = Arc::new(Mutex::new(String::new()));
        let bell = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let sink: super::PtyWriter = Arc::new(Mutex::new(Box::new(Vec::new())));
        let mut p = vt100::Parser::new_with_callbacks(
            24,
            80,
            0,
            super::QueryResponder {
                far_hooks: Default::default(),
                writer: sink,
                bell: Arc::clone(&bell),
                notes: Arc::clone(&notes),
                window_title: Arc::clone(&title),
                clipboard_writes: false,
                keyboard: Arc::new(Mutex::new(Vec::new())),
                cwd: Arc::new(Mutex::new(String::new())),
                said_machine: Default::default(),
                holding: Default::default(),
            },
        );

        // Exactly what Claude Code writes while a turn runs, then when it rests
        p.process("\x1b]0;\u{25d0} Arithmetic calculation\x07".as_bytes());
        assert_eq!(*title.lock().unwrap(), "◐ Arithmetic calculation");
        p.process("\x1b]0;\u{2733} Arithmetic calculation\x07".as_bytes());
        assert_eq!(*title.lock().unwrap(), "✳ Arithmetic calculation");

        // ...and reading titles has not taken anything away from the escapes
        // that were already understood
        p.process("\x1b]777;notify;Build;3 tests failed\x07".as_bytes());
        assert_eq!(
            notes.lock().unwrap().last().cloned(),
            Some(("Build".into(), "3 tests failed".into())),
            "notifications no longer arrive"
        );
        p.process(b"\x07");
        assert_eq!(bell.load(std::sync::atomic::Ordering::Relaxed), 1, "it does not count the bell");
    }

    /// The other half of the same path: a shell announcing where it moved to,
    /// in the bytes it really sends, arriving in the slot the app reads.
    #[test]
    fn where_a_shell_says_it_is_arrives_where_it_is_read() {
        use std::sync::{Arc, Mutex};
        let cwd: super::ReportedCwd = Arc::new(Mutex::new(String::new()));
        let notes: super::Notes = Arc::new(Mutex::new(Vec::new()));
        let sink: super::PtyWriter = Arc::new(Mutex::new(Box::new(Vec::new())));
        let mut p = vt100::Parser::new_with_callbacks(
            24,
            80,
            0,
            super::QueryResponder {
                far_hooks: Default::default(),
                writer: sink,
                bell: Arc::new(std::sync::atomic::AtomicU64::new(0)),
                notes: Arc::clone(&notes),
                cwd: Arc::clone(&cwd),
                said_machine: Default::default(),
                holding: Default::default(),
                window_title: Arc::new(Mutex::new(String::new())),
                clipboard_writes: false,
                keyboard: Arc::new(Mutex::new(Vec::new())),
            },
        );

        p.process(b"\x1b]7;file://localhost/D:/work/proj\x07");
        assert_eq!(*cwd.lock().unwrap(), "D:\\work\\proj");
        // ConEmu's spelling of the same thing
        p.process(b"\x1b]9;9;C:\\Users\\me\x07");
        assert_eq!(*cwd.lock().unwrap(), "C:\\Users\\me");
        // A directory on the far end of an ssh session is not a place here, so
        // the last thing we knew about stands rather than being replaced by a
        // path that means nothing on this machine
        p.process(b"\x1b]7;file://build-server/srv/app\x07");
        assert_eq!(*cwd.lock().unwrap(), "C:\\Users\\me", "it does not overwrite with a path from somewhere else");
        // ...and none of this has quietly become a notification
        assert!(notes.lock().unwrap().is_empty(), "cwd is not a notification");
    }

    /// Copying from inside a full-screen tool, and the four ways it is refused.
    ///
    /// This sequence is the one place where something on the far side of a PTY
    /// reaches into this machine, so every refusal lives in one function and is
    /// checked here rather than being spread through the callback.
    #[test]
    fn a_program_may_hand_over_text_to_copy_but_only_within_reason() {
        use base64::Engine as _;
        let b64 = |s: &str| base64::engine::general_purpose::STANDARD.encode(s);
        let take = |ty: &str, data: &str, allowed: bool| {
            super::clipboard_text_of(ty.as_bytes(), data.as_bytes(), allowed)
        };

        // The ordinary case: tmux, Neovim, fzf, an AI CLI's own copy command
        assert_eq!(take("c", &b64("hello from ssh"), true), Some("hello from ssh".into()));
        assert_eq!(take("p", &b64("primary"), true), Some("primary".into()));

        // Turned off in settings
        assert_eq!(take("c", &b64("hello"), false), None);
        // A selection this app does not keep. The numbered cut-buffers are a
        // different thing, and answering them would be pretending
        assert_eq!(take("q", &b64("hello"), true), None);
        assert_eq!(take("7", &b64("hello"), true), None);
        assert_eq!(take("", &b64("hello"), true), None);
        // Not base64 at all
        assert_eq!(take("c", "not base64 !!", true), None);
        // Nothing to copy
        assert_eq!(take("c", &b64(""), true), None);
        // Longer than a copy plausibly is. Checked before decoding as well as
        // after, so a compressed-looking payload cannot make us allocate first
        let huge = b64(&"x".repeat(super::CLIPBOARD_MAX + 1));
        assert_eq!(take("c", &huge, true), None);
        let overlong_encoding = "A".repeat(super::CLIPBOARD_MAX * 2 + 4);
        assert_eq!(take("c", &overlong_encoding, true), None);
    }

    #[test]
    fn a_window_title_is_taken_from_the_two_escapes_that_set_one() {
        let t = |parts: &[&str]| -> Option<String> {
            let owned: Vec<Vec<u8>> = parts.iter().map(|s| s.as_bytes().to_vec()).collect();
            let refs: Vec<&[u8]> = owned.iter().map(|v| v.as_slice()).collect();
            super::title_of(&refs)
        };
        // Both spellings, because CLIs use whichever they were written against
        assert_eq!(t(&["0", "◐ Arithmetic calculation"]), Some("◐ Arithmetic calculation".into()));
        assert_eq!(t(&["2", "⠹ ShikishaTerm2"]), Some("⠹ ShikishaTerm2".into()));
        // A title with a semicolon in it is one title, not two
        assert_eq!(t(&["0", "build", "then test"]), Some("build;then test".into()));
        // Clearing the title says something, so it comes back as an empty title
        // rather than as nothing at all
        assert_eq!(t(&["0"]), Some(String::new()));
        assert_eq!(t(&["0", ""]), Some(String::new()));
        // The icon name is a different thing that travels the same way
        assert_eq!(t(&["1", "an icon name"]), None);
        assert_eq!(t(&["777", "notify", "Build", "done"]), None);
        // Whatever arrives, it is bounded: this comes from the far side of a PTY
        let long = "x".repeat(super::TITLE_MAX * 3);
        assert_eq!(t(&["0", &long]).map(|s| s.chars().count()), Some(super::TITLE_MAX));
    }

    #[test]
    fn a_fresh_launch_hands_over_an_id_of_ours_when_the_cli_takes_one() {
        // The strongest form: two tabs running the same CLI in the same folder
        // are told apart because each was given its own conversation to start
        let s = spec(&["--session-id", "{id}"], &["--resume", "{id}"], &[]);
        let (out, session) = super::plan_launch(Some(&s), &argv("claude"), super::Resume::Fresh);
        let session = session.expect("a conversation was started");
        assert_eq!(session.source, super::SessionSource::Minted);
        assert_eq!(out, vec!["claude", "--session-id", &session.id]);
        assert_eq!(session.id.len(), 36, "handed over spelled as a UUID: {}", session.id);
        assert_eq!(&session.id[14..15], "4", "it says it is version 4");
    }

    #[test]
    fn resuming_puts_the_arguments_straight_after_the_program() {
        // codex resumes by SUBCOMMAND, so "codex --search resume <id>" would be
        // read as flags to a subcommand that hasn't been named yet
        let s = spec(&[], &["resume", "{id}"], &[]);
        let was = super::Session {
            id: "0198-abc".into(),
            source: super::SessionSource::Hook,
        };
        let (out, session) =
            super::plan_launch(Some(&s), &argv("codex --search"), super::Resume::Id(was.clone()));
        assert_eq!(out, vec!["codex", "resume", "0198-abc", "--search"]);
        assert_eq!(session, Some(was), "it remembers the carried-over conversation as it is");
    }

    #[test]
    fn a_cli_with_nothing_to_resume_is_launched_exactly_as_written() {
        let (out, session) = super::plan_launch(None, &argv("aider --model x"), super::Resume::Fresh);
        assert_eq!(out, argv("aider --model x"));
        assert_eq!(session, None);
        // ...and asking to carry a conversation over changes nothing either
        let s = spec(&[], &[], &[]);
        let (out, _) = super::plan_launch(Some(&s), &argv("aider"), super::Resume::NewestHere);
        assert_eq!(out, argv("aider"));
    }

    #[test]
    fn a_command_that_already_resumes_is_left_exactly_as_written() {
        // "claude --dangerously-skip-permissions --resume" plus our own
        // "--session-id <uuid>" is a line Claude Code refuses to start:
        // --session-id may not join --resume without --fork-session. The tab
        // died on every restart, because every restart wrote the same line
        let s = spec(&["--session-id", "{id}"], &["--resume", "{id}"], &["--continue"]);
        let written = argv("claude --dangerously-skip-permissions --resume");
        let (out, session) = super::plan_launch(Some(&s), &written, super::Resume::Fresh);
        assert_eq!(out, written, "it does not add its own resume option on top of one you wrote");
        assert_eq!(session, None, "it does not remember a conversation it did not choose");
        // --continue is the same story, and so is a resume spelled as a
        // subcommand
        let (out, _) =
            super::plan_launch(Some(&s), &argv("claude --continue"), super::Resume::Fresh);
        assert_eq!(out, argv("claude --continue"));
        let c = spec(&[], &["resume", "{id}"], &["resume", "--last"]);
        let (out, _) = super::plan_launch(Some(&c), &argv("codex resume"), super::Resume::Fresh);
        assert_eq!(out, argv("codex resume"));
        // The program's own name is not one of those words: "codex" alone
        // still gets everything it always got
        let (out, session) = super::plan_launch(Some(&c), &argv("codex"), super::Resume::NewestHere);
        assert_eq!(out, argv("codex resume --last"));
        assert_eq!(session, None);
    }

    #[test]
    fn the_settings_screen_is_shown_the_line_that_will_actually_run() {
        // Read against the profiles this repo ships, on purpose: the promise
        // is about what really starts, so a stub here would prove nothing
        let line = super::launch_line(&argv("claude"), &None, super::Resume::Fresh, "<new>");
        assert_eq!(line.argv, argv("claude --session-id <new>"));
        assert_eq!(line.added, 2, "it counts the words the app added");
        // The id is where it comes from, not a number: redrawing the field
        // must not show a different conversation every time
        let again = super::launch_line(&argv("claude"), &None, super::Resume::Fresh, "<new>");
        assert_eq!(again.argv, line.argv, "it does not show a different number on every redraw");
        // Nothing added, nothing to highlight
        let plain = super::launch_line(&argv("powershell.exe"), &None, super::Resume::Fresh, "<x>");
        assert_eq!(plain.argv, argv("powershell.exe"));
        assert_eq!(plain.added, 0);
        // And the tab this all started with: written as it was, run as it was
        let written = argv("claude --dangerously-skip-permissions --resume");
        let kept = super::launch_line(&written, &None, super::Resume::Fresh, "<new>");
        assert_eq!(kept.argv, written);
        assert_eq!(kept.added, 0);
    }

    #[test]
    fn the_conversation_switch_says_when_it_decides_nothing() {
        // Read against the shipped profiles, like the line above it
        assert_eq!(super::carry_unused(&argv("claude"), &None), None);
        // Whoever wrote the resume words meant them, and the launch obeys them
        // rather than the tick -- so the tick stops claiming to decide
        assert_eq!(
            super::carry_unused(&argv("claude --resume"), &None),
            Some("own"),
            "an option you wrote yourself wins"
        );
        assert_eq!(
            super::carry_unused(&argv("claude --continue"), &None),
            Some("own")
        );
        // A shell has no conversation to come back to at all
        assert_eq!(
            super::carry_unused(&argv("powershell.exe"), &None),
            Some("unsupported")
        );
    }

    #[test]
    fn continuing_the_newest_here_names_no_conversation() {
        // The CLI picks it, so afterwards we do not know which one it picked —
        // and saying we do would be a lie the next restart would act on
        let s = spec(&[], &[], &["--continue"]);
        let (out, session) = super::plan_launch(Some(&s), &argv("claude"), super::Resume::NewestHere);
        assert_eq!(out, vec!["claude", "--continue"]);
        assert_eq!(session, None);
    }

    /// The notice outlives its line, but not a fresh answer or half an hour.
    #[test]
    fn a_limit_notice_stays_until_an_answer_or_half_an_hour() {
        use super::{limit_note_after, LIMIT_NOTE_MS};
        let line = || Some("You've hit your limit · resets 3pm".to_string());
        // Printed: kept, stamped now
        assert_eq!(limit_note_after(None, line(), 100, false), Some(("You've hit your limit · resets 3pm".into(), 100)));
        // The quiet right after it printed is not an answer -- the line is still there
        assert!(limit_note_after(Some(("x".into(), 100)), line(), 3_000, true).is_some());
        // Scrolled away, no answer yet: kept, with its original stamp
        assert_eq!(limit_note_after(Some(("x".into(), 100)), None, 60_000, false), Some(("x".into(), 100)));
        // A fresh answer with no such line on screen: gone
        assert_eq!(limit_note_after(Some(("x".into(), 100)), None, 60_000, true), None);
        // Half an hour: gone
        assert_eq!(limit_note_after(Some(("x".into(), 100)), None, 100 + LIMIT_NOTE_MS + 1, false), None);
        assert_eq!(limit_note_after(None, None, 5, false), None);
    }

    /// Pressing the notice away holds while its line stays on screen, and
    /// no longer once the line has gone.
    #[test]
    fn a_read_notice_stays_away_while_its_line_is_still_there() {
        use super::unread_limit;
        let mut acked = Some("You've hit your limit".to_string());
        assert_eq!(unread_limit(Some("You've hit your limit".into()), &mut acked), None, "a line that was read came back");
        assert_eq!(unread_limit(Some("Usage limit approaching".into()), &mut acked).as_deref(), Some("Usage limit approaching"), "another line got hidden");
        assert_eq!(unread_limit(None, &mut acked), None);
        assert_eq!(acked, None, "it forgets once the line is gone");
        assert_eq!(unread_limit(Some("You've hit your limit".into()), &mut acked).as_deref(), Some("You've hit your limit"), "a line shown again does not become a new notice");
    }

    /// A portable build meeting a PC without the tool installed should get a
    /// plain-language pointer to Settings, not the raw CreateProcessW error.
    #[test]
    fn a_missing_command_is_explained_not_dumped() {
        let msg = super::launch_problem(
            "GEMINI",
            "shikisha-not-a-real-program-xyz",
            None,
            "CreateProcessW `\"x\\0\"` failed: os error 2",
        );
        assert!(msg.contains("GEMINI"), "names the tab: {msg}");
        assert!(msg.contains("shikisha-not-a-real-program-xyz"), "names the command: {msg}");
        assert!(!msg.contains("CreateProcessW"), "no raw error leaks: {msg}");
        assert!(!msg.contains("os error"), "no raw error leaks: {msg}");
    }

    /// A missing working folder is diagnosed before the command, since both
    /// come back from the OS as the same "file not found".
    #[test]
    fn a_missing_folder_wins_over_an_installed_command() {
        let missing = std::path::Path::new("Z:/shikisha/no/such/folder");
        // The command is installed here, so only the missing folder can
        // produce this message
        let msg = super::launch_problem("SHELL", &crate::test_shell(), Some(missing), "os error 2");
        assert!(msg.contains("SHELL"), "names the tab: {msg}");
        assert!(msg.contains("Z:") && msg.contains("folder"), "explains the folder: {msg}");
        assert!(!msg.contains("os error"), "no raw error leaks: {msg}");
    }

    /// A row drawn all the way to the edge of the screen must not collapse
    /// into a single line.
    /// contents() joins wrapped rows together, so ASCII art ends up all
    /// concatenated into a display with "no line breaks" (this actually happened)
    #[test]
    fn full_width_rows_keep_their_line_breaks() {
        let mut p = vt100::Parser::new(4, 10, 0);
        // Three rows of exactly 10 columns. The terminal records these as wrapped
        p.process(b"##########$$$$$$$$$$%%%%%%%%%%");

        assert!(
            !p.screen().contents().contains('\n'),
            "contents() drops newlines (if that stops being true, this function is not needed)"
        );
        let visible = super::visible_text(p.screen());
        assert_eq!(
            visible.split('\n').collect::<Vec<_>>(),
            vec!["##########", "$$$$$$$$$$", "%%%%%%%%%%", ""],
            "the screen's rows are kept as they are (row 4 is empty)"
        );
    }

    /// When the submit didn't actually take effect, that must not be called a response.
    ///
    /// Even a paste redrawing into the `[Pasted Content …]` form increases
    /// output and moves the screen. If that's treated as the signal for a
    /// response, the ball gets passed even though the submit never landed.
    /// Judge it by whether the "AI started working" display appeared
    /// A tab running the stand-in shell, judged as though it were an AI that
    /// shows a working indicator.
    ///
    /// The profile is put on afterwards rather than handed to `spawn`, because
    /// a profile says two things and only one of them is wanted here. It picks
    /// the detector -- which is the point -- and it also says how to resume a
    /// conversation, which puts `--session-id <uuid>` on the command line. A
    /// shell standing in for an AI has never heard of that and exits saying so,
    /// leaving a test waiting on output from a process that is already gone.
    fn shell_judged_as(profile: &str, rows: u16, cols: u16) -> super::Tab {
        let mut t = super::Tab::spawn(
            "shell".into(),
            &[crate::test_shell()],
            None,
            rows,
            cols,
            super::TabOptions::default(),
        )
        .unwrap();
        t.detector = super::Detector::new(crate::profile::load_by_name(profile));
        t
    }

    #[test]
    fn emergency_stop_reaches_working_tabs_on_every_desk() {
        use std::sync::{Arc, Mutex};
        struct Keys(Arc<Mutex<Vec<u8>>>);
        impl std::io::Write for Keys {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(bytes);
                Ok(bytes.len())
            }
            fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
        }
        let make = |state| {
            let mut t = shell_judged_as("claude", 12, 60);
            let keys = Arc::new(Mutex::new(Vec::new()));
            t.writer = Arc::new(Mutex::new(Box::new(Keys(keys.clone()))));
            t.state = state;
            (t, keys)
        };
        let (front, a) = make(super::TabState::Busy);
        let (other, b) = make(super::TabState::Busy);
        let (question, c) = make(super::TabState::Question);
        let (idle, d) = make(super::TabState::Wait);
        let front = vec![front];
        let away = vec![vec![], vec![other, idle], vec![question]];
        let reached = crate::runtime::interrupt_all_desks(&front, &away);
        assert_eq!(reached.len(), 3);
        for keys in [a, b, c] { assert_eq!(&*keys.lock().unwrap(), b"\x1b"); }
        assert!(d.lock().unwrap().is_empty(), "a resting input must not be cleared or quit");
    }

    /// The screen can change hands; what this tab is allowed to do cannot.
    ///
    /// An AI started by hand in a shell tab makes that tab read as the AI --
    /// the mark, the states, the key the emergency stop presses. What it must
    /// not do is make the tab **count** as an AI, because that answer is what
    /// stands at the external API's door, and a tab can say anything about
    /// itself. A title is a string the program in the tab chose.
    #[test]
    fn what_is_running_can_change_the_reading_and_never_the_standing() {
        let plain = shell_judged_as(crate::profile::GENERIC, 12, 60);
        assert!(!plain.is_ai(), "a shell is not an AI");
        // The same tab, now read as Claude Code -- which is exactly what
        // spotting one inside it does
        let spotted = shell_judged_as("claude", 12, 60);
        assert_eq!(spotted.profile_name(), "Claude Code", "the screen is read as the AI's");
        assert!(!spotted.is_ai(), "a shell with an AI in it is still a shell at the door");
        assert!(!spotted.detector.interrupt().is_empty(), "the emergency stop has nothing to press");
    }

    /// A desk that is away keeps its tabs' state true, and hears about a
    /// change once, when it comes back, as one step from what it last knew.
    #[test]
    fn a_desk_away_is_kept_current_and_told_on_return() {
        use crate::detect::TabState;
        use std::time::{Duration, Instant};
        let mut t = shell_judged_as("claude", 12, 60);
        let start = Instant::now();
        // Until it has gone quiet at its prompt (the profile waits out a
        // silence before it calls a turn over)
        for _ in 0..200 {
            std::thread::sleep(Duration::from_millis(50));
            if t.tick(start).1 != TabState::Busy {
                break;
            }
        }
        let settled = t.state;
        assert_ne!(settled, TabState::Busy, "a shell at its prompt reads as working");
        // The desk was put away while this tab was working; it has since
        // finished, and the state says so while the desk is still away
        t.state = TabState::Busy;
        t.tick_away(start);
        t.tick_away(start);
        assert_eq!(t.state, settled, "the state of a tab on a desk away went stale");
        // Back in front: one step from what the desk last heard, then quiet
        assert_eq!(t.tick(start), (TabState::Busy, settled), "the desk never heard the turn end");
        assert_eq!(t.tick(start), (settled, settled), "the desk heard the same change twice");
    }

    #[test]
    fn an_answer_requires_the_ai_to_have_started_working() {
        use std::sync::atomic::Ordering;
        use std::time::{Duration, Instant};

        let mut t = shell_judged_as("claude", 12, 60);
        let start = Instant::now();
        for _ in 0..40 {
            std::thread::sleep(Duration::from_millis(50));
            t.tick(start);
        }

        t.write_bytes(b"echo REPLY\r").unwrap();
        assert!(t.was_prompted(), "it is recorded as a run");
        assert!(!t.answered_since_submit(), "right after running, there is no answer yet");

        // Output moved and the screen changed, but the AI hasn't started working (paste redraw)
        for _ in 0..40 {
            std::thread::sleep(Duration::from_millis(50));
            t.tick(start);
        }
        assert!(t.output_count() > 0 && t.had_output(), "the output itself is moving");
        assert!(
            !t.answered_since_submit(),
            "it counts the screen merely moving as an answer (the ball is passed even when the run did nothing)"
        );

        // Once the "started working" indicator is seen, it counts as answered
        t.saw_working.store(true, Ordering::Relaxed);
        assert!(t.answered_since_submit(), "it counts as an answer once work starts");

        // The next submit resets it back to a waiting state
        t.write_bytes(b"echo AGAIN\r").unwrap();
        assert!(
            !t.answered_since_submit(),
            "it counts again on every run (the previous answer does not linger)"
        );

        t.kill();
    }

    /// A working indicator that was never observed must not turn a real
    /// answer into a permanent "no response" — CLIs restyle their status
    /// line, and a short turn can finish between polls. Output that keeps
    /// moving well after the submit is accepted as the secondary evidence
    /// (the submit's own echo can't fake it: that burst ends immediately).
    #[test]
    fn sustained_output_after_submit_counts_as_answered() {
        use std::sync::atomic::Ordering;
        use std::time::{Duration, Instant};

        let mut t = shell_judged_as("claude", 12, 60);
        let start = Instant::now();
        for _ in 0..40 {
            std::thread::sleep(Duration::from_millis(50));
            t.tick(start);
        }

        t.write_bytes(b"echo REPLY\r").unwrap();
        // The echo burst lands right away, then goes quiet: even after the
        // grace window it must not count as an answer on its own
        for _ in 0..50 {
            std::thread::sleep(Duration::from_millis(50));
            t.tick(start);
        }
        assert!(
            !t.answered_since_submit(),
            "an echo alone (output that stopped a moment later) is not an answer"
        );

        // Output arriving well after the submit = the peer actually said
        // something, indicator or not
        t.write_passthrough(b"echo LATE-REPLY\r").unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline && !t.answered_since_submit() {
            std::thread::sleep(Duration::from_millis(50));
            t.tick(start);
        }
        assert!(
            t.answered_since_submit(),
            "even if the working indicator is missed, output that moves long after submit is known to be a reply\n\
             submit={} last_change={} now_fp={} submitted_fp={} ignore_bottom={}\n{}",
            t.submit_tick_ms.load(Ordering::Relaxed),
            t.last_change_ms,
            t.screen_fingerprint(),
            t.submitted_screen.load(Ordering::Relaxed),
            t.detector.ignore_bottom_rows(),
            t.parser.lock().unwrap_or_else(|e| e.into_inner()).screen().contents(),
        );

        t.kill();
    }

    /// The start of a response must be fixed at "the moment execution was submitted."
    ///
    /// If it were "the first position where the screen moved" instead, a
    /// paste being displayed or the input box redrawing would also move the
    /// screen, so the frame would be grabbed instead of the answer (this
    /// actually happened)
    #[test]
    fn a_response_starts_where_the_instruction_was_submitted() {
        use super::{Tab, TabOptions};
        use std::sync::atomic::Ordering;
        use std::time::{Duration, Instant};

        let argv = vec![crate::test_shell()];
        let mut t = Tab::spawn("shell".into(), &argv, None, 10, 60, TabOptions::default()).unwrap();
        let start = Instant::now();
        let marker = |t: &Tab| t.response_marker.load(Ordering::Relaxed);
        for _ in 0..40 {
            std::thread::sleep(Duration::from_millis(50));
            t.tick(start);
        }
        assert_eq!(marker(&t), u64::MAX, "before running, there is no start");

        // Fixed at the moment of execution (doesn't wait for the screen to move)
        t.write_bytes(b"echo ONE\r").unwrap();
        let began = marker(&t);
        assert_ne!(began, u64::MAX, "the start is set the moment it runs");

        // No matter how much the screen moves after that, it's not re-taken
        for _ in 0..40 {
            std::thread::sleep(Duration::from_millis(50));
            t.tick(start);
        }
        assert_eq!(marker(&t), began, "the screen moving does not move the start");

        // Once fully received, wait for the next execution
        t.finish_response();
        assert_eq!(marker(&t), u64::MAX, "the next answer is taken afresh");
        assert!(!t.was_prompted(), "it goes back to waiting for the next run");

        t.kill();
    }

    /// What a program says on its way out -- an error, or why nothing more
    /// happens in the tab -- is on the screen automation reads
    /// (`shikisha.tab_screen`), not only on the one drawn
    #[test]
    fn the_last_words_before_an_end_are_read_as_the_screen() {
        use super::{Tab, TabOptions};
        use std::time::{Duration, Instant};

        let argv = vec![crate::test_shell()];
        let mut t = Tab::spawn("shell".into(), &argv, None, 10, 60, TabOptions::default()).unwrap();
        let start = Instant::now();
        std::thread::sleep(Duration::from_millis(500));
        t.tick(start);
        // Said and ended between two ticks: the words are only on the screen
        // the tick that sees the end takes
        let (said, heard): (&[u8], &str) =
            if cfg!(windows) { (b"echo last-%OS% && exit\r", "last-Windows_NT") } else { (b"echo last-$((6*7)) && exit\r", "last-42") };
        t.write_bytes(said).unwrap();
        let ended = (0..100).any(|_| {
            std::thread::sleep(Duration::from_millis(100));
            t.exited()
        });
        assert!(ended, "the shell did not end");
        t.tick(start);
        assert!(t.last_screen.contains(heard), "{:?}", t.last_screen);
    }

    /// Just typing or just pasting must not count as "submitted."
    ///
    /// If it did, a screen that went idle mid-typing would be misread as a
    /// completed response, and the half-written content would be forwarded
    /// to other tabs
    #[test]
    fn only_a_real_enter_counts_as_submitting() {
        use super::contains_submit;

        assert!(!contains_submit(b"hello"), "only typed");
        assert!(!contains_submit(b""), "empty");
        assert!(contains_submit(b"hello\r"), "a newline runs it");
        assert!(contains_submit(b"\r"), "a newline alone runs it");
        assert!(contains_submit(b"\n"), "LF is treated as running too");

        // The contents of a bracketed paste are body text. A newline inside it is not a submit
        assert!(
            !contains_submit(b"\x1b[200~one\rtwo\x1b[201~"),
            "a newline inside pasted text does not run it"
        );
        // A newline after the paste closes is a submit
        assert!(
            contains_submit(b"\x1b[200~one\rtwo\x1b[201~\r"),
            "a newline after the paste is closed runs it"
        );
        // Even if the paste is never closed, its contents are not mistaken for a submit
        assert!(
            !contains_submit(b"\x1b[200~one\rtwo"),
            "the contents of a paste that was never closed"
        );
    }

    /// Merely resizing the screen must not be treated as "a response arrived."
    ///
    /// A child process redraws the screen when the terminal size changes.
    /// The content is the same but the screen still moves, so counting that
    /// as activity would walk through BUSY→DONE and forward the redraw to
    /// other tabs as if it were a new response
    #[test]
    fn resizing_the_window_is_not_a_new_answer() {
        use super::{Tab, TabOptions};
        use crate::detect::TabState;
        use std::time::{Duration, Instant};

        let argv = vec![crate::test_shell()];
        let mut t = Tab::spawn("shell".into(), &argv, None, 20, 60, TabOptions::default()).unwrap();
        let start = Instant::now();

        // After startup, run until it settles down
        let settle = |t: &mut Tab| {
            for _ in 0..120 {
                std::thread::sleep(Duration::from_millis(50));
                if t.tick(start).1 != TabState::Busy {
                    return t.state;
                }
            }
            t.state
        };
        let calm = settle(&mut t);
        assert_ne!(calm, TabState::Busy, "let it settle first");

        // Change the size. The child process redraws, but it's not a response
        t.resize(30, 100).unwrap();
        let mut went_busy = false;
        for _ in 0..30 {
            std::thread::sleep(Duration::from_millis(50));
            if t.tick(start).1 == TabState::Busy {
                went_busy = true;
                break;
            }
        }
        assert!(
            !went_busy,
            "it takes a redraw for work (this then becomes DONE and is passed on as an answer)"
        );

        t.kill();
    }

    /// Startup output alone is not a finished turn: the tab is waiting.
    ///
    /// Any program outputs something at startup, so the screen goes through
    /// "moves → stops", which reads as the end of a turn. Shown as DONE, a
    /// shell that had only printed its prompt looked exactly like one that had
    /// just finished a job; treated as an answer, a banner nobody asked for
    /// would get forwarded to other tabs by automation. After real input, the
    /// same quiet is a real DONE
    #[test]
    fn startup_output_is_waiting_not_done() {
        use super::{Tab, TabOptions};
        use crate::detect::TabState;
        use std::time::{Duration, Instant};

        let argv = vec![crate::test_shell()];
        let mut t = Tab::spawn("shell".into(), &argv, None, 20, 60, TabOptions::default()).unwrap();

        // Let the startup output come and go
        let start = Instant::now();
        let mut saw_done = false;
        let mut settled = 0;
        for _ in 0..160 {
            std::thread::sleep(Duration::from_millis(50));
            let s = t.tick(start).1;
            saw_done |= s == TabState::Done;
            if t.had_output() && s == TabState::Wait {
                settled += 1;
                if settled > 50 {
                    break;
                }
            }
        }
        assert!(!saw_done, "merely starting makes it DONE (finished)");
        assert_eq!(t.state, TabState::Wait, "it should be idle after starting");
        assert!(!t.was_prompted(), "it is treated as a finished answer though nothing was asked");

        // A DONE that comes after real input is a genuine response
        t.write_bytes(b"echo hi\r").unwrap();
        assert!(t.was_prompted(), "typing puts it into waiting for an answer");
        let mut done_after = false;
        for _ in 0..200 {
            std::thread::sleep(Duration::from_millis(50));
            if t.tick(start).1 == TabState::Done {
                done_after = true;
                break;
            }
        }
        assert!(done_after, "quiet after typing becomes done");

        t.kill();
    }

    /// Automation right after startup must wait until the program can actually accept input.
    ///
    /// An AI CLI discards input until it finishes drawing the input box after
    /// launch. Sending input immediately means the configured text goes
    /// nowhere (this actually happened)
    #[test]
    fn the_startup_hook_waits_until_the_program_settles() {
        use super::{Tab, TabOptions};
        use std::time::{Duration, Instant};

        let argv = vec![crate::test_shell()];
        let mut t = Tab::spawn("shell".into(), &argv, None, 20, 60, TabOptions::default()).unwrap();

        // Nothing said yet = still starting up, so don't send input.
        //
        // Whether it has said anything by this line is a race with the shell,
        // and on a fast machine the shell wins -- so what is asserted is the
        // rule ("while it has said nothing, wait"), not the state. Asserting
        // the state made this fail on a loaded machine and pass everywhere
        // else, which is the worst way for a test to behave
        let start = Instant::now();
        if !t.had_output() {
            assert!(
                !t.ready_for_startup_hook(start.elapsed().as_millis() as u64),
                "it waits while there is no output"
            );
        }

        // Once output appears and the screen settles, it's ready
        let mut became_ready = false;
        let mut ready_at = 0;
        let mut first_output_at = None;
        for _ in 0..120 {
            std::thread::sleep(Duration::from_millis(50));
            let now = start.elapsed().as_millis() as u64;
            t.tick(start);
            if first_output_at.is_none() && t.had_output() {
                first_output_at = Some(now);
            }
            if t.ready_for_startup_hook(now) {
                became_ready = true;
                ready_at = now;
                break;
            }
        }
        assert!(became_ready, "once settled, it becomes ready");
        assert!(t.had_output(), "it goes by output having appeared");
        assert!(
            t.age_ms() < 15_000,
            "decided by settling, not by timing out ({}ms)",
            t.age_ms()
        );
        // The point of the whole gate: the first byte is not the invitation to
        // type. Something has to hold still afterwards. Without this the tab
        // was declared ready on the same tick its banner appeared, and the
        // persona went into a CLI that had not drawn its input box yet.
        let out_at = first_output_at.expect("output appeared but was not recorded");
        assert!(
            ready_at >= out_at + 500,
            "it becomes ready the moment output appears (output {out_at}ms -> ready {ready_at}ms)"
        );

        t.kill();
    }

    #[test]
    fn bottom_status_rows_are_ignored() {
        let mut p = vt100::Parser::new(5, 20, 0);
        p.process(b"main content\r\n");
        let before = screen_hash(p.screen(), 2, None);
        // Rewrite only the bottom row (the equivalent of byobu's clock)
        p.process(b"\x1b[5;1H12:34:56");
        assert_eq!(before, screen_hash(p.screen(), 2, None), "a change in the bottom rows is ignored");
        // The hash changes if the body content changes
        p.process(b"\x1b[1;1Hchanged!");
        assert_ne!(before, screen_hash(p.screen(), 2, None));
    }

    /// Codex at rest with its model Astra: braille dots twinkle around the
    /// input box, a few cells at a time, and nothing else moves. Left in the
    /// check, the tab read as at work forever and an ask to it was never sent
    #[test]
    fn a_twinkle_around_the_input_box_is_not_activity() {
        let file = std::fs::read_to_string(crate::repo_root().join("profiles").join("codex.json")).unwrap();
        let codex = crate::profile::Profile::compile(serde_json::from_str(&file).unwrap()).unwrap();
        let dots = codex.decoration.as_ref().expect("the Codex profile names its decoration");
        let mut p = vt100::Parser::new(6, 60, 0);
        p.process("   \u{2808}        \u{2840}\u{2810}   \r\n\u{203a} Ask Codex to do anything   \u{2802}\r\n".as_bytes());
        let before = screen_hash(p.screen(), 2, Some(dots));
        // The dots move to other cells and change their shape
        p.process("\x1b[1;1H        \u{2810}  \u{2804}      \x1b[2;30H\u{2801}".as_bytes());
        assert_ne!(before, screen_hash(p.screen(), 2, None), "the twinkle does change the raw screen");
        assert_eq!(before, screen_hash(p.screen(), 2, Some(dots)), "the twinkle alone is not a change");
        // What the CLI writes is still a change
        p.process(b"\x1b[3;1H\xe2\x80\xa2 Working (3s");
        assert_ne!(before, screen_hash(p.screen(), 2, Some(dots)), "real output is still a change");
    }
}

/// The arguments a launch really runs with, and the conversation it will carry.
///
/// `{id}` is the only thing substituted, and the arguments go **straight after
/// the program**: a CLI that resumes by subcommand needs them there, and one
/// that resumes by flag does not mind. The program itself is never named by a
/// profile, so no profile can point a tab at something else to run — which is
/// what makes running this unattended safe without anyone approving anything.
fn plan_launch(
    spec: Option<&crate::profile::ResumeSpec>,
    argv: &[String],
    plan: Resume,
) -> (Vec<String>, Option<Session>) {
    let (out, session) = plan_conversation(spec, argv, plan);
    (crate::cli_launch::local(spec, &out), session)
}

fn plan_conversation(
    spec: Option<&crate::profile::ResumeSpec>,
    argv: &[String],
    plan: Resume,
) -> (Vec<String>, Option<Session>) {
    let Some(spec) = spec else {
        return (argv.to_vec(), None);
    };
    // A command someone wrote themselves may already say how to resume. Ours
    // on top of theirs names two conversations in one line, and the CLI
    // refuses to start at all -- Claude Code answers "--session-id can only be
    // used with --continue or --resume if --fork-session is also specified",
    // and because a restart rebuilds the same line the tab stays dead however
    // many times it is restarted. Whoever wrote those words meant them; we
    // stand aside, and claim no conversation we did not choose
    if already_resumes(spec, argv) {
        return (argv.to_vec(), None);
    }
    let put = |extra: &[String], id: &str| with_args(argv, extra, id);
    match plan {
        Resume::Id(s) if !spec.with_id.is_empty() => (put(&spec.with_id, &s.id), Some(s)),
        // Asked to carry one on by a CLI that cannot be told which: the caller
        // only offers this after checking nobody else could have been here
        Resume::NewestHere if !spec.newest_here.is_empty() => (put(&spec.newest_here, ""), None),
        // A new conversation. Where the CLI accepts an id, ours is the one it
        // gets, and there is nothing left to work out later
        _ if !spec.new_id.is_empty() => {
            let id = crate::random_uuid();
            let out = put(&spec.new_id, &id);
            (out, Some(Session { id, source: SessionSource::Minted }))
        }
        _ => (argv.to_vec(), None),
    }
}

/// The command with a profile's arguments put straight after the program,
/// `{id}` standing for the conversation
fn with_args(argv: &[String], extra: &[String], id: &str) -> Vec<String> {
    let mut out = argv.to_vec();
    let at = 1.min(out.len());
    for (i, a) in extra.iter().enumerate() {
        out.insert(at + i, a.replace("{id}", id));
    }
    out
}

/// What is typed into the shell on another machine to start this command, and
/// the conversation it will be having -- the far half of [`plan_launch`].
///
/// The arguments are the ones a launch here gets, so a tab on a MicroVM is
/// handed its conversation the way a tab here is. What differs is where the
/// record of a conversation is: on that machine, where this PC cannot look
/// before the launch. So the line asks there, as it runs: when the record the
/// profile's `verify` names is there the conversation is resumed, and when it
/// is not, a new one starts under the same id -- so either way the id this
/// app remembers is the conversation the tab is having
pub fn far_launch(
    spec: Option<&crate::profile::ResumeSpec>,
    argv: &[String],
    plan: Resume,
) -> (String, Option<Session>) {
    let (line, session) = far_conversation(spec, argv, plan.clone());
    let line = crate::cli_launch::far(spec, argv, line, |with_flag| {
        let (line, other) = far_conversation(spec, with_flag, plan);
        // Both branches describe one launch: a CLI accepting a fresh id
        // must receive the same one whichever version is installed there.
        match (session.as_ref(), other) {
            (Some(s), Some(other)) if other.source == SessionSource::Minted => line.replace(&other.id, &s.id),
            _ => line,
        }
    });
    (line, session)
}

fn far_conversation(
    spec: Option<&crate::profile::ResumeSpec>,
    argv: &[String],
    plan: Resume,
) -> (String, Option<Session>) {
    // The tab's own command, as it was written (see `worktree::as_written`)
    let shell = crate::worktree::as_written;
    if let (Some(spec), Resume::Id(s)) = (spec, &plan)
        && !spec.with_id.is_empty()
        && !already_resumes(spec, argv)
    {
        // The id goes into the line unquoted, as part of a pattern the shell
        // expands: only an id made of the characters ids are made of. Any
        // other is handed over quoted, as one word, and not looked for
        let plain = !s.id.is_empty() && s.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        // A word the shell's quoting leaves as it is, so it is still there to
        // be replaced
        const AT: &str = "__SHIKISHA_SESSION_ID__";
        let resume = shell(&with_args(argv, &spec.with_id, AT))
            .replace(AT, &if plain { s.id.clone() } else { crate::ssh::sh_quote(&s.id) });
        return match (&spec.verify, spec.new_id.is_empty(), plain) {
            (Some(verify), false, true) => {
                let record = crate::sessionfind::fill_id(&verify.replace("{home}", "$HOME"), &s.id);
                let fresh = shell(&with_args(argv, &spec.new_id, &s.id));
                (format!("if ls {record} >/dev/null 2>&1; then {resume}; else {fresh}; fi"), Some(s.clone()))
            }
            _ => (resume, Some(s.clone())),
        };
    }
    let (out, session) = plan_conversation(spec, argv, plan);
    (shell(&out), session)
}

/// The conversation a tab may claim as its own, once it is known whether
/// anything actually started.
///
/// A tab held back because its folder is not on this machine started nothing:
/// the placeholder holds the screen and says why, and the CLI named on the
/// command line never ran. An id minted for it names no conversation anywhere
/// and never will — nothing is going to write that record.
///
/// Claiming it anyway is how a real conversation is lost, and lost for good.
/// What is remembered for a tab is what it is holding, and an empty id holds
/// out against the one it had before: the next start looks for that id's
/// record, finds none, comes up clean, and mints another. So a working folder
/// deleted after its work was merged quietly takes every conversation that
/// happened in it, although the CLI's own records are all still there. With
/// nothing claimed, the tab keeps what it had, and what it had is still there
/// when the folder comes back
fn claimed(session: Option<Session>, held: Option<&Held>) -> Option<Session> {
    match held {
        Some(_) => None,
        None => session,
    }
}

/// Whether a conversation we remember can still be handed to this command.
///
/// Two questions in one, because both have the same answer for the caller —
/// launch it fresh. The CLI has to have a way of being told which conversation
/// to resume, and the conversation has to still be on this machine: handing a
/// CLI an id it has never heard of makes it refuse to start, in its own words,
/// in a place the person has no reason to connect with having reopened the app.
///
/// Asked at startup, before any tab exists, which is why it takes the command
/// rather than a `Tab`. `main::resume_plan` asks the same two questions of a
/// tab that is already running.
/// Whether this command could come back to a conversation at all.
///
/// [`resumable`] asks about one conversation; this asks about the CLI, which
/// is the question when there is no id in hand -- a tab starting clean, and
/// whether that is a thing worth saying anything about. A shell has no
/// conversation to lose
pub fn carries_conversations(argv: &[String], profile_spec: &Option<String>) -> bool {
    Tab::resolve_profile(argv, profile_spec)
        .resume
        .is_some_and(|spec| !spec.with_id.is_empty())
}

pub fn resumable(argv: &[String], profile_spec: &Option<String>, id: &str) -> bool {
    resumable_at(argv, profile_spec, id, false, None)
}

/// The same, for a tab whose terminal is on this PC or -- `far` -- on another
/// machine. Over there the record is not this PC's to look for: the line typed
/// there looks for it as it starts (see [`far_launch`])
/// `account` is the account of the CLI the tab runs as (`crate::accounts`):
/// a record is resumable where that CLI will look for it, and nowhere else
pub fn resumable_at(argv: &[String], profile_spec: &Option<String>, id: &str, far: bool, account: Option<&str>) -> bool {
    let Some(spec) = Tab::resolve_profile(argv, profile_spec).resume else {
        return false;
    };
    if spec.with_id.is_empty() {
        return false;
    }
    far || spec.verify
        .as_ref()
        .is_none_or(|v| crate::sessionfind::exists_in(&crate::accounts::patterns_for(v, account), id))
}

/// The command line a launch will really run, written out for a person to read.
///
/// A command field that shows one line while another one starts is how an
/// argument nobody typed stays invisible until a CLI refuses it. This is the
/// same assembly the launch itself performs -- `plan_launch` is called, never
/// imitated -- so what the settings screen promises and what actually starts
/// cannot drift apart.
///
/// An id we would mint is shown as `minted_as` rather than as a number: the
/// number does not exist until the launch, and printing a different one each
/// time the field is redrawn would teach nobody anything true.
pub struct LaunchLine {
    /// Every argument, program first, in the order it will be passed
    pub argv: Vec<String>,
    /// How many of them this app put there. They sit at `argv[1..1 + added]`,
    /// because `plan_launch` inserts them in one run right after the program
    pub added: usize,
}

pub fn launch_line(
    argv: &[String],
    profile_spec: &Option<String>,
    plan: Resume,
    minted_as: &str,
) -> LaunchLine {
    let spec = Tab::resolve_profile(argv, profile_spec).resume;
    let (mut out, session) = plan_launch(spec.as_ref(), argv, plan);
    let added = out.len().saturating_sub(argv.len());
    if let Some(s) = session.filter(|s| s.source == SessionSource::Minted) {
        for a in out.iter_mut().skip(1).take(added) {
            *a = a.replace(&s.id, minted_as);
        }
    }
    LaunchLine { argv: out, added }
}

/// The same, for a tab in a folder on another machine: the one line typed
/// into the shell there, by [`far_launch`] -- the conversation's arguments
/// and the check for its record included, as the launch writes them. A
/// conversation that will be given a new number shows `minted_as` in its
/// place, as [`launch_line`] does
pub fn far_launch_line(argv: &[String], profile_spec: &Option<String>, plan: Resume, minted_as: &str) -> String {
    let spec = Tab::resolve_profile(argv, profile_spec).resume;
    let (line, session) = far_launch(spec.as_ref(), argv, plan);
    match session.filter(|s| s.source == SessionSource::Minted) {
        Some(s) => line.replace(&s.id, minted_as),
        None => line,
    }
}

/// Why the "come back to this conversation" tick has nothing to act on, or
/// None when it decides something.
///
/// Two answers, both ordinary. The command may already name a conversation, in
/// which case `plan_launch` stands aside and the tick is not consulted; and the
/// CLI may have no way of being told which conversation to open, in which case
/// every launch is a new one whatever the tick says. The settings screen greys
/// the switch and says which, rather than leave one standing that changes
/// nothing whichever way it is set.
pub fn carry_unused(argv: &[String], profile_spec: &Option<String>) -> Option<&'static str> {
    let Some(spec) = Tab::resolve_profile(argv, profile_spec).resume else {
        return Some("unsupported");
    };
    if already_resumes(&spec, argv) {
        return Some("own");
    }
    match spec.with_id.is_empty() {
        true => Some("unsupported"),
        false => None,
    }
}

/// Whether the command as written already asks this CLI to resume something.
///
/// The words are taken from the profile's own templates rather than a list
/// kept here, so a CLI that spells it `resume` as a subcommand is recognised
/// by the same rule as one that spells it `--continue`. `{id}` slots are not
/// words anybody types, so they are left out; the program itself is skipped,
/// or `codex` would look like the `resume` in its own template.
fn already_resumes(spec: &crate::profile::ResumeSpec, argv: &[String]) -> bool {
    let mut words = spec
        .new_id
        .iter()
        .chain(&spec.with_id)
        .chain(&spec.newest_here)
        .filter(|w| !w.contains("{id}"));
    words.any(|w| argv.iter().skip(1).any(|given| given == w))
}

/// Fingerprint of the launch conditions. If this changes, a new session must be created to take effect
pub fn signature_of(argv: &[String], opts: &TabOptions) -> String {
    format!(
        "{}|{}|{}|{}|{}|{}|{}",
        argv.join(" "),
        opts.encoding.map(|e| e.name()).unwrap_or("UTF-8"),
        opts.scrollback,
        opts.cwd
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_default(),
        // Why it is being held is part of what it is. A folder that turns up —
        // the stick plugged in, the branch expanded — changes this, and the
        // ordinary "its launch conditions changed" path then restarts the tab
        // for real, without a single line of its own
        opts.held.as_ref().map(Held::tag).unwrap_or_default(),
        // Which account of its AI it runs as: another one chosen is the same
        // command in another folder of the CLI's, started again to be it
        opts.ai_account.as_deref().unwrap_or_default(),
        // And which model connection it works through: another one chosen
        // is the same CLI started again to talk to it
        opts.connection.as_deref().unwrap_or_default()
    )
}

/// How long a limit notice is kept once its line has scrolled away.
const LIMIT_NOTE_MS: u64 = 30 * 60 * 1000;

/// What the limit notice becomes after one tick.
///
/// A line on screen refreshes it; a fresh answer finishing with no such line
/// on screen clears it (the notice printed itself, then went quiet -- that
/// first quiet is not an answer, so it is the line's absence that counts);
/// and half an hour clears it regardless, because "resets 3pm" is stale by
/// then. Nothing here reads the clock but `now`, so it can be checked
fn limit_note_after(
    had: Option<(String, u64)>,
    on_screen: Option<String>,
    now: u64,
    answered: bool,
) -> Option<(String, u64)> {
    match (on_screen, had) {
        (Some(line), _) => Some((line, now)),
        (None, Some(_)) if answered => None,
        (None, Some((line, at))) if now.saturating_sub(at) <= LIMIT_NOTE_MS => Some((line, at)),
        _ => None,
    }
}

/// The limit line on screen, unless it is the one that was read and put away.
///
/// A line that is still there after the press is not news; a line that has
/// gone leaves nothing to hold against the next one, so the same words
/// printed again later count as new
fn unread_limit(on_screen: Option<String>, acked: &mut Option<String>) -> Option<String> {
    match on_screen {
        Some(line) if acked.as_deref() == Some(line.as_str()) => None,
        Some(line) => Some(line),
        None => {
            *acked = None;
            None
        }
    }
}

/// The "act without asking" flag a CLI needs to run unattended, or None if it has
/// none. Single source of truth for the operator-readiness gate; the settings JS
/// (webui `cliFlagOf`) mirrors these strings for the editable checkbox.
pub fn bypass_flag(head: &str) -> Option<&'static str> {
    match head {
        "claude" => Some("--dangerously-skip-permissions"),
        "codex" => Some("--dangerously-bypass-approvals-and-sandbox"),
        "gemini" => Some("--yolo"),
        _ => None,
    }
}

/// Whether a program runs without asking first: the word that turns its
/// questions off (`bypass_flag`) is on its command line. A word means
/// something only to the program it belongs to
pub fn runs_without_asking(argv: &[String]) -> bool {
    let Some(head) = argv.first() else { return false };
    // The program's own name, whichever way its path is written: a command
    // written on Windows is read on a Linux server too, where `\` is no
    // separator to `Path`
    let name = head.rsplit(['/', '\\']).next().unwrap_or(head).to_lowercase();
    let head = name.strip_suffix(".exe").or_else(|| name.strip_suffix(".cmd")).unwrap_or(&name);
    bypass_flag(head).is_some_and(|flag| argv.iter().skip(1).any(|a| a == flag))
}

/// How much of what another tab sent a model tab is shown on its screen. A
/// discussion's brief runs to pages; the screen shows its start, and the model
/// is sent all of it
const ASKED_SHOWN: usize = 2000;

/// What a model tab was sent, as the line its screen shows: who sent it,
/// dim (`<@turtle>`), then the prompt marker a person's own line has, then
/// the words -- cut short past `ASKED_SHOWN` characters
fn asked_line(prompt: &str, from: Option<&str>) -> String {
    let text = prompt.trim();
    let shown: String = text.chars().take(ASKED_SHOWN).collect();
    let more = if text.chars().count() > ASKED_SHOWN { " …" } else { "" };
    let who = from.map(|f| format!("\x1b[2m<@{f}>\x1b[0m ")).unwrap_or_default();
    format!("\r\n{who}\x1b[1;32m❯\x1b[0m {}{more}\r\n", shown.replace('\n', "\r\n"))
}

/// Waveform width (number of samples). Advances by one per tick
pub const ACTIVITY_LEN: usize = 24;

/// How long after a submit its own echo/redraw burst is still expected.
/// Screen changes later than this are the peer actually producing output —
/// the secondary "it answered" evidence when the working indicator was missed
const POST_SUBMIT_ECHO_MS: u64 = 2_000;

/// `last_resize_ms` when the tab has never been resized. A real stamp is an
/// age in ms, so it can legitimately be 0 (a resize in the first millisecond);
/// the "not yet" answer needs a value no age can reach.
const NEVER_RESIZED: u64 = u64::MAX;

/// What a launch should do about the conversation.
///
/// Decided by the caller, not here: whether the newest conversation in a folder
/// can safely be continued depends on what the *other* tabs are doing, and only
/// the main loop can see them.
#[derive(Debug, Clone, PartialEq)]
pub enum Resume {
    /// Start a new conversation
    Fresh,
    /// Carry on this exact one
    Id(Session),
    /// Continue whatever ran in this folder last. The caller has checked that
    /// only this tab could have been it
    NewestHere,
}

/// A conversation a tab is running, and how sure we are that it is this tab's.
///
/// The source matters at the moment of resuming: two of these are facts, the
/// third is a match, and resuming the wrong conversation is worse than starting
/// a new one. So a match is used only when nothing else could have produced it.
#[derive(Debug, Clone, PartialEq)]
pub struct Session {
    pub id: String,
    pub source: SessionSource,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionSource {
    /// We chose the id and launched the CLI with it. Nothing to attribute
    Minted,
    /// The CLI's own hook reported it, holding this tab's API key. Also a fact
    Hook,
    /// We matched the CLI's own records by folder and time. A good guess, and
    /// only ever a guess
    Store,
}

impl Session {
    /// Known for a fact: the CLI's hook said it, or this app launched the CLI
    /// with it. Not a match made in the CLI's records, which may be out of date
    pub fn known(&self) -> bool {
        matches!(self.source, SessionSource::Hook | SessionSource::Minted)
    }

    /// How the id is written down where a person might see it. Never the id
    /// itself: it names a conversation, and a log is not the place for it.
    ///
    /// Marked with a `#` because it is a hash and reads exactly like an id
    /// otherwise -- eight hex characters, which is how the CLI's own record
    /// files begin. A log line saying a tab carried `Minted:758c051b` was read
    /// as an id, looked for among those files, not found, and written up as a
    /// tab being handed an hour-old conversation that no longer existed. It
    /// was carrying precisely the conversation it should have been. What these
    /// stand for is answered by `resume_probe`, which prints both
    pub fn short(&self) -> String {
        format!("{:?}:#{}", self.source, self.digest())
    }

    /// The hash itself, for anything that has to match a log line to an id
    pub fn digest(&self) -> String {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in self.id.as_bytes() {
            h ^= *b as u64;
            h = h.wrapping_mul(0x1000_0000_01b3);
        }
        format!("{:x}", h & 0xffff_ffff)
    }
}

/// The next number a tab is handed. See [`Tab::serial`]
static NEXT_SERIAL: AtomicU64 = AtomicU64::new(1);

/// How long a finished turn's answer is looked for in the CLI's own record
/// before the copy read off the screen is left standing. A CLI writes the
/// record as it shows the answer or a moment after; this is that moment
const RECORD_WAIT: std::time::Duration = std::time::Duration::from_secs(5);

/// How often the record is looked at meanwhile
const RECORD_EVERY: std::time::Duration = std::time::Duration::from_millis(250);

/// A turn's answer, followed into the CLI's own record.
///
/// The screen is a picture of the answer cut to the window's width and
/// wrapped in the CLI's own frame, and where the answer ends and the frame
/// begins is a guess that goes wrong differently for every CLI. The record
/// holds the words as they were said. So the screen's copy is taken the
/// moment a turn ends, and replaced by the record's as soon as the record
/// has it
struct RecordReply {
    /// The record, once it exists
    path: Option<std::path::PathBuf>,
    /// How long the record was when the turn began: only what was written
    /// after that can be this turn's answer
    from: u64,
    /// Set when the turn ends: until when to keep looking
    until: Option<Instant>,
    /// When to look next
    next: Instant,
}

/// Where the tab's record stands on the turn going on now (see
/// [`Tab::look_at_the_turn`]): the record, once found, for the conversation
/// it was found for, and when to look again
#[derive(Default)]
struct TurnLook {
    /// The conversation id the record was found for, and the record
    found: Option<(String, std::path::PathBuf)>,
    /// When to look next
    next: Option<Instant>,
    /// A look at a record on another machine, out on a thread of its own
    far: Option<std::sync::mpsc::Receiver<Option<crate::reader::Standing>>>,
    /// The record says the last turn ended in an error (a turn begun after
    /// this tab's program was): what the CLI said went wrong, empty when it
    /// said nothing. A level like the busy reading, gone once a turn begins
    failed: Option<String>,
    /// ...and what kind of failure it was
    kind: crate::reader::FailKind,
}

/// How often a record is looked at for a turn going on. The record is the
/// CLI's own word and costs a read of its end, so not every tick; a few
/// seconds late on a state the screen got wrong for minutes is nothing
const TURN_LOOK_EVERY: std::time::Duration = std::time::Duration::from_secs(2);

/// The same, for a record on another machine: every look is a request over
/// the network (one to the bridge, or two remote commands without one)
const TURN_LOOK_FAR_EVERY: std::time::Duration = std::time::Duration::from_secs(5);

pub struct Tab {
    pub title: String,
    /// ID referenced by automation (optional). If unset, the tab name is used to reference it
    pub id: Option<String>,
    /// Who this tab is, for as long as it exists and after: what everything
    /// kept about it beyond this run is kept under ([`Tab::uid`])
    uid: String,
    /// This tab, as opposed to any other, for as long as the app runs.
    ///
    /// Neither the name nor the id will do: copies of a folder's tabs share
    /// their names, a hand-written tab may have no id, and the position in the
    /// list moves whenever one before it goes. Kept across a restart, because a
    /// restarted tab is still the same tab to the person looking at it
    serial: u64,
    /// The conversation this tab's CLI is running, and how that came to be
    /// known. Kept across a restart on purpose: it is the whole point of
    /// knowing it — a restart that starts the conversation over is the damage
    /// this exists to undo
    pub session: Option<Session>,
    /// Conversations begun inside this tab's own turn -- a `claude -p` or a
    /// `codex exec` its AI ran -- which report through the tab's hooks as if
    /// they were its own (see `hears_session`)
    nested: Vec<String>,
    /// Questions the tab's AI asked without stopping its turn (Codex's
    /// `request_user_input_async`), by the call that asked them, with the
    /// places of the ones not answered yet. While any is open a person is
    /// wanted, though the AI goes on working
    open_asks: Vec<(String, Vec<usize>, u64)>,
    /// Answers heard to questions not heard asked yet, by call and place:
    /// hooks are told not to wait for each other, and the report of a
    /// question can come in after the answer to it
    early_answers: Vec<(String, usize)>,
    /// When a message of the person's last left the questions behind (the
    /// sender's clock): a question heard after it but asked before it is
    /// one the person has moved on from
    left_behind_ms: u64,
    /// What this tab's CLI can do about carrying a conversation across a
    /// restart, read from its profile at every launch (so editing a profile
    /// takes effect the next time, like the detection rules do)
    pub resume: Option<crate::profile::ResumeSpec>,
    /// What the thing running here says it is doing, keyed so that several
    /// sources can speak without talking over each other. Newest last
    pub status: Vec<(String, String)>,
    /// Notifications the program asked for through the standard escapes,
    /// waiting for the loop to pick them up
    notes: Notes,
    /// Hook reports from an AI on another machine, said to this terminal
    far_hooks: FarHooks,
    /// The window title the program last set. Not shown: read on every tick as
    /// one of the things that says whether a turn is running
    window_title: WindowTitle,
    /// The screen as it was drawn at the last tick. Already read for state
    /// detection, kept because automation has no other way to see a program
    /// that draws instead of printing (shikisha.tab_screen)
    pub last_screen: String,
    /// What the CLI last said about its usage limit, and when (tick ms).
    /// Kept after the line has scrolled away, because the time it names is
    /// the part worth keeping; dropped when a fresh answer lands with no such
    /// line on screen, when it is dismissed, or after half an hour
    limit_note: Option<(String, u64)>,
    /// The notice that was read and put away, while its line is still on
    /// screen. Without this, a line that stays put would bring the notice
    /// straight back on the next tick, and the press would do nothing
    limit_acked: Option<String>,
    /// Where this tab's output is being recorded, when it is. Automation reads
    /// it back from its own mark (shikisha.tab_read)
    pub log_path: Option<std::path::PathBuf>,
    /// What the program running here has asked the keyboard to report. Read
    /// when a keypress is turned into bytes
    pub keyboard: KeyboardMode,
    /// The conversation this tab was having when the app last closed. Not
    /// resumed on its own — that would hand back yesterday's context to
    /// someone who quit to be rid of it — but offered to the key that already
    /// means "carry the conversation over"
    pub previous: Option<Session>,
    /// What a tab waiting for its turn to start (`Held::waits_to_start`) is to
    /// start as when its turn comes: the conversation its launch would have
    /// carried, or a new one. Kept apart from `previous`, which is what the
    /// restart key reaches for -- a tab whose desk does not carry
    /// conversations must not come back on yesterday's because it waited
    pub waiting_plan: Option<Resume>,
    /// Whether this tab came up on a conversation of nobody's although its
    /// folder has been worked in before.
    ///
    /// Worked out once, as the tab starts, because that is when it is true and
    /// because it reads files: the conversation it should have come back to is
    /// gone from what the app remembers, and what is left is the CLI's own
    /// records. It is what the caption offers a way back from
    pub past_here: bool,
    /// Whether this tab came up clean although a conversation had been written
    /// down for it -- the record is gone, or two tabs of one CLI in one folder
    /// left nothing to say which conversation is whose.
    ///
    /// The offer of the way back is held open past the first thing the person
    /// types while this is true, because that is when they notice. Cleared
    /// when they take the offer up (`Ev::PastList`), which is the moment it has
    /// been seen
    pub lost: bool,
    /// Whether anything has been said in this tab since it started. Set from
    /// the writing side, which is shared, hence the atomic
    spoke: AtomicBool,
    /// How far along it says it is (0..=1), and what it calls the task
    pub progress: Option<(f32, String)>,
    /// The process we launched. Kept so the ports this tab opened can be
    /// found: what listens is almost never this process, it is whatever it
    /// started, and the only way to ask that question is to start from here
    pub pid: Option<u32>,
    /// Where this tab is -- the branch it sits on, the ports it opened. Filled
    /// in by the loop rather than by the tab, because both answers come from
    /// one look at the whole machine and paying for that per tab would be
    /// paying several times for the same reply
    pub place: crate::repo::Place,
    /// The git account the column beside this tab's folder signs in with: the
    /// one its project chose. Filled in by the loop with the place, since both
    /// are a look at the folder's repository
    pub git_use: crate::config::GitUse,
    /// The project that choice belongs to, by name. Absent for a folder whose
    /// repository has no project written down yet
    pub git_project: Option<String>,
    /// What this tab is costing the machine -- processor and memory across the
    /// agent and everything it started. Also filled in by the loop, from the
    /// same process-tree walk the ports come from
    pub usage: crate::usage::Usage,
    /// The model bridge's endpoint. If Some, this tab is an OpenAI-compatible
    /// API rather than an AI CLI.
    /// When its turn comes, the main process hits complete() on a thread and injects the response into the screen
    pub model: Option<crate::bridge::ModelConn>,
    pub parser: SharedParser,
    pub writer: PtyWriter,
    pub state: TabState,
    pub spinner_idx: usize,
    pub copy: Option<CopyState>,
    /// Depth of the auto-send chain (the "number of times passed along"
    /// recorded on the invisible ball.
    /// Inherited +1 on auto-send, reset to 0 on manual human input)
    pub chain_depth: u32,
    /// Input lock (soft lock). Only guards against human mistakes — auto-send still goes through
    pub locked: bool,
    /// Whether to auto-restart when the child process exits
    pub auto_restart: bool,
    /// Notification destination to ping when this tab finishes a response.
    pub notify_on_done: Option<String>,
    /// Whether that notification carries a reply link (config's notify_reply)
    pub notify_reply: bool,
    /// Whether the same destination is told when the AI stops to ask
    /// (config's notify_ask), and when it was last told so: a screen that
    /// flickers in and out of a question is one question
    pub notify_ask: bool,
    pub ask_told_ms: Option<u64>,
    /// The turn (by the count of what was sent to this tab) whose end was
    /// already said to that destination while the tab's desk was not in
    /// front: said then, it is not said again when the desk comes back
    pub done_told_for: Option<u64>,
    /// It finished, or asked something, while the person was looking at
    /// another tab, and nobody has looked at it since (see the loop's tick)
    pub unread: bool,
    /// Settings changed, but taking effect requires the session to be
    /// recreated
    /// (restart is left to the user so a running AI is never cut off unexpectedly)
    pub needs_restart: bool,
    /// Tab-bar display indent level (0 = top-level)
    pub depth: u16,
    /// Retains the launch conditions for restarting (allows re-spawning with the same settings after the process exits)
    argv: Vec<String>,
    profile_spec: Option<String>,
    opts: TabOptions,
    /// Time of the last manual human input (relative ms). Guards against auto-send immediately after.
    ///
    /// None means "never touched yet." Using 0 to represent that would be
    /// misread as "just touched" for the guard duration right after app startup
    pub last_manual_ms: Option<u64>,
    /// The key of a tab whose program runs on another machine, for the bridge
    /// there to hand its `shikisha` command (`farlink::give_key`)
    pub far_key: Option<String>,
    /// What a person asked the program in this tab since the loop last looked:
    /// sent from the input bar, or reported by the program itself as having
    /// been asked. Read for the folder's automatic name and summary
    /// ([`crate::labels`]), and nothing else
    pub asked: Vec<String>,
    /// What the program in this tab reported it was asked, since the loop
    /// last looked: typed at its own prompt or put in by this app, which the
    /// loop tells apart (`convo::Log::typed_by_app`). Read for a person naming
    /// another tab there (`<@id>`), as from the input bar
    typed: Vec<String>,
    master: Box<dyn MasterPty + Send>,
    killer: Box<dyn ChildKiller + Send + Sync>,
    child_exited: Arc<AtomicBool>,
    /// For a terminal on a MicroVM: whether it is open. `None` for any other
    far_live: Option<Arc<AtomicBool>>,
    /// A terminal on a server whose connection went without its shell ending
    /// (see [`crate::ssh::shell`]): the tab is opened again once the server
    /// answers. None for anything else
    far_lost: Option<Arc<AtomicBool>>,
    /// A terminal held by the bridge on its machine (see `farterm`): who it
    /// is there, to be asked about again. None for any other
    pub far_term: Option<Arc<crate::farterm::FarTerm>>,
    bell_count: Arc<AtomicU64>,
    /// Cumulative bytes read from the PTY (incremented by the reader thread)
    bytes_out: Arc<AtomicU64>,
    /// Output held to be shown all at once (see [`Synced`])
    synced: SharedSynced,
    /// Holds this tab's processes. Its first purpose is being dropped, which
    /// is what ends them; its second is being counted, which is how a tab
    /// knows it still has work running after the turn is over. See
    /// [`crate::job`]
    job: Option<crate::job::Job>,
    /// How many processes this tab's job holds when nothing is going on.
    /// Learned rather than assumed -- see [`crate::detect::background_now`]
    job_rest: Option<u32>,
    /// What the CLI said is running beside its conversation (see
    /// [`crate::detect::Aside`]). A helper runs inside the CLI and is not one
    /// of the job's processes, so only the CLI's own word can say it is there
    aside: crate::detect::Aside,
    /// Which of the job's processes are machinery rather than work -- this
    /// program (the MCP server, a hook report) or one of the CLI's helpers --
    /// by id, remembered so each process is looked at once, not at every tick.
    /// See [`crate::job::is_machinery`]
    job_ours: std::collections::HashMap<u32, bool>,
    /// The AI somebody started by hand in here, while it is running. Only ever
    /// looked for on a tab whose own command is not an AI -- see
    /// [`crate::guest`]
    guest: crate::guest::Watch,
    /// The profile this tab's own command resolves to, by name.
    ///
    /// Kept apart from the detector's, which changes hands when an AI is
    /// spotted running inside a shell. Everything about what may be done in
    /// this tab is answered from here, so nothing read off a screen or a title
    /// can widen it
    own: String,
    /// Where the program in this tab last said it is working. Empty unless the
    /// shell announces it, which takes shell integration most people do not
    /// have -- so this is a bonus, never something relied on
    reported_cwd: ReportedCwd,
    /// The machine the shell named when it said where it is (see
    /// `said_machine`). Empty when it named none, or said nothing
    said_machine: ReportedCwd,
    /// Raised by the reader thread the first time this tab's output turns out
    /// not to be UTF-8. Only ever set on a tab that was not told to expect
    /// another encoding -- a tab reading Shift_JIS on purpose is not mistaken
    not_utf8: Arc<AtomicBool>,
    /// Time this session was created. Used to judge whether it just started up
    created: Instant,
    /// The same moment on the wall clock, which is what a file's timestamp can
    /// be compared against. A record older than this belongs to an earlier run
    born: std::time::SystemTime,
    /// When to next look for this tab's conversation in its CLI's own records,
    /// and how many looks are left. `None` once there is nothing to look for —
    /// the conversation is known, the CLI keeps no records, or it never
    /// started one
    pub session_probe: Option<(Instant, u8)>,
    /// Time of the most recent resize (elapsed ms since creation).
    ///
    /// A child process redraws the screen when the terminal size changes.
    /// The content is unchanged but the screen still moves, so counting that
    /// directly as activity would walk through BUSY→DONE and make it look
    /// like a response had arrived
    last_resize_ms: AtomicU64,
    /// Whether the "working" indicator was seen since execution.
    ///
    /// Whether the screen changed isn't enough by itself. Even a paste
    /// redrawing into the `[Pasted Content …]` form changes the screen, but
    /// the AI hasn't done anything
    saw_working: AtomicBool,
    /// When (on the tick clock) the current submit was first observed.
    /// `u64::MAX` = no submit pending. Latched by the first tick after a
    /// submit, so "how long after the submit did output still move" can be
    /// answered on the same clock `last_change_ms` uses
    submit_tick_ms: AtomicU64,
    /// How many submits (Enter) have gone in, ever: counted as each goes, so
    /// "has one gone in since" is never a moment late (see `Tab::submits`)
    submits: AtomicU64,
    /// How many bytes have been written into the program, by anyone: a
    /// person typing, a paste, an Enter. Compared with the count at some
    /// moment, whether anything has been typed in since
    typed_in: AtomicU64,
    /// Hash of the screen content at the moment of execution.
    ///
    /// Using output byte count instead would count cursor blinking or frame
    /// redraws too, misreading them as "answered." If execution never
    /// landed, the screen content doesn't change
    submitted_screen: AtomicU64,
    /// Cumulative output amount at the moment of execution.
    ///
    /// If execution never reached the other side, the screen goes quiet
    /// while still showing the paste. That "moved → stopped" shape looks
    /// just like a response, so without checking whether output occurred
    /// after execution, something never answered would be treated as answered
    submitted_output: AtomicU64,
    /// Whether we're waiting for a response to a submitted input.
    ///
    /// What matters is "submitted," not merely "typed." Just typing or just
    /// pasting also makes the screen move and then stop, so using input
    /// alone as the basis would misread the moment typing paused as a
    /// completed response
    prompted: AtomicBool,
    /// History of recent output volume (oldest → newest). For the INDEX waveform
    activity: [u8; ACTIVITY_LEN],
    /// Cumulative byte count at the time of the previous sample
    activity_mark: u64,
    last_hash: u64,
    last_change_ms: u64,
    /// Capture of the latest response (DESIGN 7.3: submit-boundary marker scheme)
    pub last_response: Option<String>,
    /// This turn's answer, looked for in the CLI's own record (see
    /// [`RecordReply`]). `None` for a tab whose record cannot be read here
    record_reply: Option<RecordReply>,
    /// When the state last changed, for saying how long ago a tab finished
    pub state_since: std::time::SystemTime,
    /// When this tab's program was started. A turn the record says began
    /// before it belongs to a program that is gone -- one that died mid-turn,
    /// whose conversation this one resumed -- and is no turn going on now
    launched: std::time::SystemTime,
    /// The record, looked at for a turn going on (see [`Tab::look_at_the_turn`])
    turn_look: TurnLook,
    /// The state this tab's desk last heard about, while the desk is not in
    /// front and the state has moved on since (see [`Tab::tick_away`])
    told: Option<crate::detect::TabState>,
    /// Start position of the response (scrollback accumulation amount). u64::MAX = unset.
    ///
    /// What matters is "the position where execution happened," not "the
    /// first position where the screen moved." A paste being displayed or
    /// the input box redrawing also moves the screen, so taking it from the
    /// moved position would grab the frame instead of the answer
    response_marker: AtomicU64,
    /// Whether the screen width narrowed while waiting for a response.
    ///
    /// Row numbers don't move when the size changes, so the extraction range
    /// is preserved. But narrowing the width makes vt100 truncate each row
    /// to that width, chopping off the text itself. This can't be undone
    /// from our side, so at least make it possible to know it may have been chopped
    resized_while_waiting: AtomicBool,
    /// The visible screen at the moment of execution (each row, top to bottom).
    ///
    /// A full-screen TUI (like Claude Code) doesn't scroll, so row numbers
    /// don't advance and "rows written since execution" can't be counted.
    /// Instead, compare against the pre-execution screen and strip out
    /// whatever was already in the same place back then (startup banner, frame)
    submitted_rows: Mutex<Vec<String>>,
    detector: Detector,
    /// Direct-chat conversation with a model tab (true = a human turn, false =
    /// the model's reply). The bridge is stateless, so on each send the whole
    /// history is replayed. Behind an Arc<Mutex> so the reply thread can append.
    /// Empty and unused for non-model (CLI) tabs.
    chat_history: Arc<Mutex<Vec<(bool, String)>>>,
    /// Whether a chat reply is currently being generated. Drives the spinner in
    /// the UI and is set/cleared by `chat_send`'s thread.
    model_busy: Arc<AtomicBool>,
    /// A model tab's latest reply, verbatim, for a hook to read as `tab.reply`
    /// (the on-screen copy is line-wrapped to the tab width). None until the
    /// first reply, and for a CLI tab.
    last_model_reply: Arc<Mutex<Option<String>>>,
    /// Which model turn is the live one. The reply thread remembers the number
    /// it started under and keeps its answer only if it is still that one; an
    /// interrupt moves the number on, so an answer to a turn nobody wants any
    /// more arrives nowhere. The API call itself cannot be cut short, and does
    /// not need to be: what a stop must guarantee is that nothing more happens
    /// here, not that the wire goes quiet.
    model_turn: Arc<AtomicU64>,
}

impl Tab {
    /// The tab's working folder (where its process was launched). Attachments are
    /// written here — under `.SHIKISHA/tmp/` — so the AI running in this folder
    /// can reach them by the path we hand back.
    pub fn cwd(&self) -> Option<&std::path::Path> {
        self.opts.cwd.as_deref()
    }

    /// Its folder as a place key (see [`crate::uistate::place_key`]): the
    /// folder and the machine it is on, so the same path on another machine
    /// is another folder
    pub fn place(&self) -> Option<std::path::PathBuf> {
        self.opts.place()
    }

    /// Whether this tab stands where a launch with these options would
    /// (see [`TabOptions::same_place`])
    pub fn stands_at(&self, opts: &TabOptions) -> bool {
        self.opts.same_place(opts)
    }

    /// A person asked the program in this tab something (see [`Tab::asked`]).
    /// Only the latest few are kept: a tab nobody reads from for a while is
    /// not a place for requests to pile up
    /// The program in this tab reported it was asked `text` (its hook)
    pub fn heard_from_program(&mut self, text: &str) {
        self.heard(text);
        self.typed.push(text.to_string());
    }

    /// What the program reported it was asked since the last look
    pub fn take_typed(&mut self) -> Vec<String> {
        std::mem::take(&mut self.typed)
    }

    pub fn heard(&mut self, text: &str) {
        const KEEP: usize = 8;
        self.asked.push(text.to_string());
        if self.asked.len() > KEEP {
            let over = self.asked.len() - KEEP;
            self.asked.drain(..over);
        }
    }

    /// What its folder is called, when someone named it. The folder itself is
    /// what actually groups tabs together; this is only the heading over them
    pub fn group_name(&self) -> Option<&str> {
        self.opts.group.as_deref()
    }

    /// The branches its folder does not take a direct commit onto
    pub fn protect(&self) -> &[String] {
        &self.opts.protect
    }

    /// The machine this tab's terminal is on, when it is not this one. What
    /// the file commands connect to when they are told this tab's name
    /// The settings entry of the machine this tab runs on, by name, when it
    /// is not this PC
    pub fn host_name(&self) -> Option<&str> {
        self.opts.host.as_deref()
    }

    /// Where this tab's AI goes on once the app is gone, as a person is told
    /// it: the machine's name, or this PC for one this PC's resident process
    /// holds (local-keeper plan)
    pub fn kept_where(&self) -> String {
        match (self.host_name(), self.far_term.as_ref().is_some_and(|t| t.here())) {
            (_, true) => crate::i18n::t("msg.localkeep.this_pc"),
            (Some(h), false) => h.to_string(),
            (None, false) => String::new(),
        }
    }

    pub fn remote(&self) -> Option<&crate::ssh::Spec> {
        self.opts.remote.as_ref()
    }

    /// The machine this tab's terminal is on, when it had to be made. The file
    /// commands do not reach one yet: a sandbox speaks its own file protocol,
    /// not sftp
    pub fn cloud(&self) -> Option<&crate::config::HostSpec> {
        self.opts.cloud.as_ref()
    }

    /// Where this tab's CLI keeps its own record of the conversation, when
    /// its profile says how to find one, the conversation it is on is known,
    /// and the record is on this PC
    pub fn record(&self) -> Option<std::path::PathBuf> {
        let (glob, id) = self.record_named()?;
        crate::sessionfind::locate(glob, id)
    }

    /// The same, for the looks this tab makes again and again by itself: a
    /// record not written yet is walked for again after a rest
    /// (`crate::sessionfind::locate_lately`)
    fn record_lately(&self) -> Option<std::path::PathBuf> {
        let (glob, id) = self.record_named()?;
        crate::sessionfind::locate_lately(glob, id)
    }

    /// Where this tab's CLI keeps its record of the conversation, on this PC
    /// or on the machine the tab runs on -- the record the reader (📖) reads
    pub fn record_at(&self) -> Option<crate::reader::Record> {
        let id = &self.session.as_ref()?.id;
        let glob = self.resume.as_ref()?.verify.as_deref()?;
        crate::reader::Record::named(glob, id, self.machine())
    }

    /// The machine this tab runs on, when it is not this PC
    pub fn machine(&self) -> Option<crate::elsewhere::Elsewhere> {
        match (self.remote(), self.cloud()) {
            (Some(spec), _) => Some(crate::elsewhere::Elsewhere::Ssh(spec.clone())),
            (None, Some(host)) => Some(crate::elsewhere::Elsewhere::Cloud(host.clone())),
            (None, None) => None,
        }
    }

    /// The pattern the record is found by and the conversation's id, whether
    /// or not the CLI has written the record yet
    fn record_named(&self) -> Option<(&str, &str)> {
        if self.remote().is_some() || self.cloud().is_some() {
            return None;
        }
        let id = &self.session.as_ref()?.id;
        let glob = self.resume.as_ref()?.verify.as_deref()?;
        Some((glob, id))
    }

    /// Tell the detector whether the CLI's own record says a turn is going on.
    ///
    /// Only for a CLI whose record marks both ends of every turn
    /// (`RecordSpec::turns`), and only a record on this PC. A turn counts only
    /// if it began after this tab's program did: an older one belongs to a
    /// program that died mid-turn, and the conversation resumed here is idle
    /// until it is asked something. A mark with no time is not trusted either
    fn look_at_the_turn(&mut self) {
        let on = self
            .resume
            .as_ref()
            .and_then(|r| r.record.as_ref())
            .is_some_and(|r| r.turns);
        if !on {
            return;
        }
        let since = self
            .launched
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(i64::MAX, |d| d.as_millis() as i64);
        // Whether a turn is going on, and whether the last one failed: both
        // only for a turn this tab's program began
        let reading = move |s: Option<crate::reader::Standing>| {
            let Some(s) = s else { return (false, None, crate::reader::FailKind::Error) };
            match s.mark {
                Some((mark, Some(when))) if when >= since => match mark {
                    crate::reader::TurnMark::Working => (true, None, crate::reader::FailKind::Error),
                    crate::reader::TurnMark::Failed => (false, Some(s.error.unwrap_or_default()), s.kind),
                    crate::reader::TurnMark::Over => (false, None, crate::reader::FailKind::Error),
                },
                _ => (false, None, crate::reader::FailKind::Error),
            }
        };
        let now = Instant::now();
        // A record on another machine: read on a thread, the answer picked up
        // on a later tick, the verdict kept until then
        if let Some(record) = self.record_at().filter(crate::reader::Record::is_far) {
            if let Some(rx) = &self.turn_look.far {
                match rx.try_recv() {
                    Ok(standing) => {
                        self.turn_look.far = None;
                        let (busy, failed, kind) = reading(standing);
                        self.detector.record_says(busy);
                        self.turn_look.failed = failed;
                        self.turn_look.kind = kind;
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => self.turn_look.far = None,
                    Err(std::sync::mpsc::TryRecvError::Empty) => {}
                }
                return;
            }
            if self.turn_look.next.is_some_and(|next| now < next) {
                return;
            }
            self.turn_look.next = Some(now + TURN_LOOK_FAR_EVERY);
            // A paused MicroVM is not asked: every request to one wakes it,
            // and a woken machine is a billed one. Its AI is frozen anyway
            if let crate::reader::Record::Far { at: crate::elsewhere::Elsewhere::Cloud(host), .. } = &record
                && host.instance.as_deref().is_none_or(crate::e2b::asleep)
            {
                return;
            }
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(record.standing());
            });
            self.turn_look.far = Some(rx);
            return;
        }
        if self.turn_look.next.is_some_and(|next| now < next) {
            return;
        }
        self.turn_look.next = Some(now + TURN_LOOK_EVERY);
        // Found again when the conversation changes (a new one, a resume)
        let id = self.session.as_ref().map(|s| s.id.clone());
        let stale = match (&self.turn_look.found, &id) {
            (Some((found, _)), Some(id)) => found != id,
            (Some(_), None) => true,
            (None, _) => true,
        };
        if stale {
            self.turn_look.found = id.zip(self.record_lately());
        }
        let standing = self.turn_look.found.as_ref().and_then(|(_, path)| crate::reader::standing_of(path));
        let (busy, failed, kind) = reading(standing);
        self.detector.record_says(busy);
        self.turn_look.failed = failed;
        self.turn_look.kind = kind;
    }

    /// What the CLI's own record says went wrong in the last turn, when that
    /// turn ended in an error rather than an answer: empty when it said
    /// nothing. `None` for a turn that did not fail, and for a CLI whose
    /// record marks no turns (its failure is told by its hook, if at all)
    pub fn record_failure(&self) -> Option<&str> {
        self.turn_look.failed.as_deref()
    }

    /// What kind of failure [`Tab::record_failure`] is
    pub fn record_fail_kind(&self) -> crate::reader::FailKind {
        self.turn_look.kind
    }

    /// The turn has ended and its answer is still being looked for in the
    /// record. What is in `last_response` meanwhile is the screen's copy
    pub fn reply_settling(&self) -> bool {
        self.record_reply.as_ref().is_some_and(|r| r.until.is_some())
    }

    /// Follow this turn's answer into the record: note where the record ends
    /// as a turn begins, and once it has ended, take the answer from what was
    /// written after that
    fn follow_record(&mut self, (old, new): (TabState, TabState)) {
        let now = Instant::now();
        if new == TabState::Busy && old != TabState::Busy {
            let path = self.record();
            self.record_reply = self.record_named().is_some().then(|| RecordReply {
                // Not written yet: the whole of it will be this turn
                from: path.as_ref().and_then(|p| std::fs::metadata(p).ok()).map_or(0, |m| m.len()),
                path,
                until: None,
                next: now,
            });
            return;
        }
        if old == TabState::Busy
            && new.turn_ended()
            && let Some(r) = self.record_reply.as_mut()
        {
            r.until = Some(now + RECORD_WAIT);
        }
        let Some(r) = self.record_reply.as_mut() else { return };
        let Some(until) = r.until else { return };
        if now < r.next {
            return;
        }
        r.next = now + RECORD_EVERY;
        if r.path.is_none() {
            let found = self.record_lately();
            if let Some(r) = self.record_reply.as_mut() {
                r.path = found;
            }
        }
        let Some(r) = self.record_reply.as_ref() else { return };
        match r.path.as_deref().and_then(|p| crate::reader::said_after(p, r.from)) {
            Some(said) => {
                self.last_response = Some(said);
                self.record_reply = None;
            }
            // The record never caught up: the screen's copy stands
            None if now >= until => self.record_reply = None,
            None => {}
        }
    }

    /// The machine its folder is on, by the name the settings give it
    pub fn host(&self) -> Option<&str> {
        self.opts.host.as_deref()
    }

    /// The folder on that machine this tab stands in, when its folder is
    /// there: what the git column beside it reports on, and what a file
    /// command's path is inside of
    pub fn remote_cwd(&self) -> Option<&str> {
        self.opts.remote_cwd.as_deref().map(str::trim).filter(|s| !s.is_empty())
    }

    /// Why this tab is not running what it was asked to run, when it is not.
    pub fn held(&self) -> Option<&Held> {
        self.opts.held.as_ref()
    }

    /// Ask again whether what is holding this tab back is still true, and let
    /// it go if it is not.
    ///
    /// Asked several times a second by the loop, because nothing announces a
    /// folder appearing: it is made by the dialog, by hand in Explorer, or by
    /// a stick being plugged in. Only ever in this direction -- a folder that
    /// has GONE leaves a running tab alone, because stopping somebody's agent
    /// mid-sentence is worse than the folder being gone.
    ///
    /// It asks `TabOptions::hold`, the same question the launch asked. Asking
    /// a narrower one here -- whether the folder is on this PC -- let go of
    /// every tab that was held for having no folder at all, since no folder is
    /// no folder that is missing: they were released, restarted, held again,
    /// and went round for as long as the app was open
    pub fn reconsider(&mut self) {
        match &self.opts.held {
            // Its turn has come. Whatever its folder is doing now, the
            // restart asks again (`restart_as`)
            Some(Held::Paced { until }) => {
                if std::time::Instant::now() >= *until {
                    self.release();
                }
            }
            // Only the person starts it
            Some(Held::AfterCrash) => {}
            Some(_) if self.opts.hold().is_none() => self.release(),
            _ => {}
        }
    }

    /// The folder turned up. Put back what this tab was asked to run.
    ///
    /// The folder appearing is not something anyone tells us about -- it is
    /// made by the dialog, by hand in Explorer, or by a stick being plugged in
    /// -- so noticing is the app's job. Staged rather than done here, so it
    /// goes through the same restart every other changed launch condition does.
    pub fn release(&mut self) {
        if self.opts.held.take().is_some() {
            self.needs_restart = true;
        }
    }

    /// The profile is resolved fresh each time, either from a name (given in
    /// config) or from the command name.
    /// Because it's re-resolved on restart, edits to profiles/*.json take effect immediately
    pub(crate) fn resolve_profile(argv: &[String], spec: &Option<String>) -> Profile {
        match spec {
            Some(name) => crate::profile::load_by_name(name),
            None => crate::profile::load_for_command(argv.first().map(String::as_str).unwrap_or("")),
        }
    }

    /// Launch a tab with a new conversation.
    pub fn spawn(
        title: String,
        argv: &[String],
        profile_spec: Option<String>,
        rows: u16,
        cols: u16,
        opts: TabOptions,
    ) -> Result<Self> {
        Self::spawn_as(title, argv, profile_spec, rows, cols, opts, Resume::Fresh)
    }

    /// Launch a tab, saying what should happen to the conversation.
    #[allow(clippy::too_many_arguments)]
    pub fn spawn_as(
        title: String,
        argv: &[String],
        profile_spec: Option<String>,
        rows: u16,
        cols: u16,
        opts: TabOptions,
        plan: Resume,
    ) -> Result<Self> {
        // A model tab whose connection could not be handed to it. Said as what
        // it is, before anything else is tried: going on would look for a
        // program called "model" and report that missing instead
        if opts.model.is_none()
            && let Some(why) = crate::bridge::why_not(argv)
        {
            anyhow::bail!(why);
        }
        // Who it is, settled before anything is started under it: the key its
        // program is handed is minted to it, and a restart -- which comes back
        // through here with these same options -- is the same tab
        let mut opts = opts;
        if opts.uid.as_deref().is_none_or(|u| u.trim().is_empty()) {
            opts.uid = Some(crate::config::new_tab_uid());
        }
        let uid = opts.uid.clone().unwrap_or_default();
        let profile = Self::resolve_profile(argv, &profile_spec);
        // Remembered before the profile is handed to the detector, because the
        // detector's may change hands later and this one may not: it is the
        // answer to "what was this tab started to run"
        let own_profile = profile.name.clone();
        // Where this tab's terminal is. A local one is a process behind a
        // ConPTY; a remote one is a channel on a connection (see `crate::ssh`)
        // or a stream from a sandbox (see `crate::e2b`). The difference ends
        // here: from the writer down, all three are a thing that reads bytes,
        // writes bytes, and has a size
        let local = opts.remote.is_none() && opts.cloud.is_none();
        // Held on this PC by its own resident process (the local-keeper
        // plan), so that the program outlives this app: the person's own
        // program, on this PC, with the setting saying to keep this PC's
        // terminals. A model tab and a held one run nothing of the person's
        //
        // With the setting off, a tab that left its terminal running there
        // goes back to it all the same, while the resident process is there
        // to hold it: starting it again here would run the same AI twice. The
        // setting says where new terminals start (local-keeper plan §3)
        let keep_here = local
            && opts.model.is_none()
            && opts.held.is_none()
            && (crate::localkeep::wanted() || (crate::farterm::written_here(&uid) && crate::localkeep::is_there()));
        let pair = (local && !keep_here)
            .then(|| {
                native_pty_system().openpty(PtySize {
                    rows,
                    cols,
                    pixel_width: 0,
                    pixel_height: 0,
                })
            })
            .transpose()?;
        // A model tab doesn't start a real CLI — it starts an idle process
        // that just holds the display.
        // The turn's response is injected into the parser by the main
        // process hitting complete() on a thread
        // (the main process is a GUI subsystem, and making the bridge a ConPTY child would leave it without I/O)
        let idle;
        // What the conversation asks for, turned into arguments. A model tab
        // runs no CLI at all, so there is nothing to resume
        let resume_spec = if opts.model.is_some() { None } else { profile.resume.clone() };
        // A tab coming up on a conversation that is not this folder's, where
        // this folder has one of its own, is the case worth offering a way
        // back from. Asked here, where the plan is still in hand and before
        // the process exists: what comes back is the CLI's own records, which
        // are not affected by anything this launch does.
        //
        // Two ways a tab is on nobody's conversation, and the offer is for
        // both. It started clean -- nothing was handed to it. Or it was handed
        // one that was had somewhere else: what the app wrote down can be
        // wrong, and a tab resuming another folder's conversation is exactly
        // what that looks like from here. Asking "is the one I am carrying a
        // record of this folder" is what keeps the offer off a tab that is
        // carrying on precisely where it left off -- its own conversation must
        // never be offered back to it as a past one
        let carrying = match &plan {
            Resume::Id(s) => Some(s.id.clone()),
            _ => None,
        };
        let past_here = opts.held.is_none()
            && resume_spec.as_ref().is_some_and(|r| !r.with_id.is_empty())
            && opts.cwd.as_deref().is_some_and(|at| {
                let prog = argv.first().map(String::as_str).unwrap_or_default();
                !carrying.as_deref().is_some_and(|id| crate::vault::belongs(prog, at, id))
                    && crate::vault::has_past(prog, at)
            });
        // A terminal on another machine is told its command by typing it
        // there, with the conversation's arguments the same as here. A plain
        // terminal there is typed nothing: the shell that opens is the tab
        let (resumed, session, far_typed) = match (local, opts.remote_run.is_some()) {
            (true, _) => {
                let (resumed, session) = plan_launch(resume_spec.as_ref(), argv, plan);
                (resumed, session, None)
            }
            (false, true) => {
                let (line, session) = far_launch(resume_spec.as_ref(), argv, plan);
                (argv.to_vec(), session, Some(line))
            }
            (false, false) => (argv.to_vec(), None, None),
        };
        let session = claimed(session, opts.held.as_ref());
        // Whether this tab is about to run the person's own program on this PC.
        //
        // A held tab holds the display the same way a model tab does, and for
        // the same reason: the thing it would run must not run. A remote tab
        // has nothing local to run either -- its command line says where to
        // connect, not what to start -- so it takes the placeholder too, and
        // the placeholder is never spawned because there is no local pty.
        // None of the three needs a folder on this PC, which is why the same
        // answer decides both what starts and where (see `TabOptions::hold`)
        let runs_here = local && opts.model.is_none() && opts.held.is_none();
        let spawn_argv: &[String] = if runs_here {
            &resumed
        } else {
            idle = idle_argv();
            &idle
        };
        let mut cmd = build_command(spawn_argv);
        // What this app was itself started with is not the tab's: see
        // [`STARTER_ENV`]. Taken out before the tab's own are put in
        for name in STARTER_ENV {
            cmd.env_remove(name);
        }
        // What kind of terminal this is, said the way every terminal says
        // it. An app started from the Dock or by a service has none of these
        // (a shell then cannot clear the screen, and a line editor mangles
        // anything that is not ASCII); one started from another terminal has
        // that terminal's, which is not this one
        #[cfg(unix)]
        {
            cmd.env("TERM", "xterm-256color");
            cmd.env("COLORTERM", "truecolor");
            if ["LC_ALL", "LC_CTYPE", "LANG"].iter().all(|k| cmd.get_env(k).is_none_or(|v| v.is_empty())) {
                cmd.env("LANG", if cfg!(target_os = "macos") { "en_US.UTF-8" } else { "C.UTF-8" });
            }
        }
        // Where the external API is, the key to it, and which tab this is.
        // Done here because this is the one place a tab's process is born —
        // a CLI started anywhere else would silently have no way to call home
        let api_env = crate::api::child_env(opts.called(&title), &uid);
        let api_on = !api_env.is_empty();
        // A tab over there cannot be handed its key through an environment:
        // the bridge on its machine is given it instead (`farlink`)
        // Nor can one this PC's resident process holds, after the app that
        // started it is gone: its key goes through the resident process too
        let far_key = (!local || keep_here)
            .then(|| api_env.iter().find(|(k, _)| k == crate::api::ENV_TOKEN).map(|(_, v)| v.clone()))
            .flatten();
        // ...and the program started there is told where `shikisha` will be.
        // Told whether or not the bridge is there yet: a program's environment
        // is set once, as it starts, so a tab told only after the person put
        // the bridge there would never have it. Until the bridge is there, the
        // names point at nothing and nothing on the machine is touched. Typed
        // in front of the program, like the rest of what is typed there
        let far_typed = match (far_typed, opts.host.as_deref()) {
            (Some(line), Some(_)) if api_on => {
                let home = format!("$HOME/{}", crate::farlink::HOME_DIR);
                let env: Vec<String> = crate::farlink::tab_env(&home, &uid)
                    .into_iter()
                    .map(|(k, v)| format!("{k}=\"{v}\""))
                    .collect();
                Some(format!("export {} && {line}", env.join(" ")))
            }
            (typed, _) => typed,
        };
        for (k, v) in api_env {
            cmd.env(k, v);
        }
        if keep_here && api_on {
            for (k, v) in crate::localkeep::tab_env(&uid) {
                cmd.env(k, v);
            }
        }
        // ...and `shikisha`, the command that hands work to another tab, in
        // front of whatever PATH the tab would have had. Only with the API on:
        // without it the command has nothing to talk to
        if api_on && let Some(dir) = crate::cli::shim_dir() {
            let was = cmd.get_env("PATH").map(|p| p.to_os_string()).unwrap_or_default();
            let mut paths = vec![dir];
            paths.extend(std::env::split_paths(&was));
            if let Ok(joined) = std::env::join_paths(paths) {
                cmd.env("PATH", joined);
            }
        }
        // ...and who a git typed in here signs in as. Read at this moment
        // rather than carried in the settings: the token is looked up now, so
        // a tab opened after one was changed has the new one
        for (k, v) in git_env(&opts.git, &title) {
            cmd.env(k, v);
        }
        // ...and which account of its AI it runs as, for a tab that chose one
        // (`crate::accounts`): its folder made up, and the CLI pointed at it.
        // Only a program started on this PC -- an account is a folder of this
        // PC's, and a CLI on a server is signed in as that server's. A
        // variable that signs the CLI in by itself is taken out: left in, it
        // would outrank the account's own sign-in without a word
        if runs_here && let Some(id) = opts.ai_account.as_deref() {
            let ready = crate::accounts::prepare(id, argv).map_err(anyhow::Error::msg)?;
            for name in ready.strip {
                if cmd.get_env(name).is_some() {
                    crate::append_hook_log(&format!("tab \"{title}\" runs as account {id}: {name} is left out of its environment"));
                }
                cmd.env_remove(name);
            }
            cmd.env(ready.var, ready.dir);
        }
        // ...and which model connection its CLI works through, for a tab that
        // names one (`crate::aiconn`): the service's address, its key and
        // the model, told the CLI above the settings of the person's own. A
        // variable already naming another service is taken out first. Only on
        // this PC, as an account is: the key is this PC's, and is not sent to
        // a server. A tab held for its folder runs nothing yet, and is given
        // the connection when it does start
        if let Some(named) = opts.connection.as_deref() {
            if !local {
                anyhow::bail!("{}", crate::i18n::t("err.aiconn.far"));
            }
            if runs_here {
                let existing = |k: &str| cmd.get_env(k).and_then(|v| v.to_str()).map(str::to_string);
                let pointed = crate::aiconn::pointed(argv, named, &existing, if uid.is_empty() { &title } else { &uid }).map_err(anyhow::Error::msg)?;
                for name in pointed.strip {
                    cmd.env_remove(name);
                }
                for (k, v) in pointed.set {
                    cmd.env(k, v);
                }
                for a in pointed.args {
                    cmd.arg(a);
                }
                crate::append_hook_log(&format!("tab \"{title}\" works through the connection {named}"));
            }
        }
        // Where it runs. A folder that is not there is NOT quietly swapped for
        // another one: the folder is the job, and a command that lands
        // somewhere else is doing a different job than the one it was given.
        // It used to be dropped here, which is how an agent configured for one
        // project came up in the app's own folder with nothing on screen
        // saying so. A launch that cannot have its folder now fails, and
        // `launch_problem` turns the failure into words.
        //
        // Refused here rather than left to the operating system, which does not
        // refuse: ConPTY starts the child regardless and it comes up in
        // whatever folder this process happens to be in. The answer comes from
        // the table that is already keeping it, so this costs a lookup rather
        // than a disk that may not be answering
        let cwd = match (&opts.cwd, runs_here) {
            (Some(p), true) => {
                if crate::folders::watch()
                    .settled(p, crate::folders::BEFORE_LAUNCH)
                    .wrong()
                {
                    anyhow::bail!("the working folder {} is not on this PC", p.display());
                }
                // cmd.exe in a folder on a network share does not refuse
                // either: it starts in C:\Windows. Through the share's drive
                // letter it can stand there; with none, the tab says so
                match through_cmd(&cmd) {
                    true => folder_for_cmd(p).ok_or_else(|| {
                        anyhow::anyhow!("cmd.exe cannot start in the network folder {}", p.display())
                    })?,
                    false => p.clone(),
                }
            }
            // The placeholder, which is what a held tab, a model conversation
            // and a terminal on another machine all show. Nothing of the
            // person's runs in it, so it is given the one folder that is
            // always there and is the same on every start: the app's own
            (_, false) => crate::config::root_dir(),
            // Nothing declared a folder, and nothing had to: the app was
            // handed a command to run (`SHIKISHA-TERM <command>`), or this is
            // the shell of a first start. Both are somebody standing in a
            // folder asking for a terminal, and that folder is the answer.
            // A tab out of the settings never reaches here -- one with no
            // folder is held before it is started (`TabOptions::hold`)
            (None, true) => std::env::current_dir()?,
        };
        cmd.cwd(&cwd);
        // On this PC's resident process, the command goes as it was put
        // together here -- the program, its arguments, and every variable of
        // the environment -- since this is the one place a tab's command is
        // made, and the resident process has only what the app had when it
        // was started. The terminal it left running, if there is one, is gone
        // back to instead (local-keeper plan §7)
        let here_opened = if keep_here {
            let run = serde_json::json!({
                "argv": cmd.get_argv().iter().map(|a| a.to_string_lossy().into_owned()).collect::<Vec<_>>(),
                "env_all": cmd.iter_full_env_as_str().map(|(k, v)| (k.to_string(), serde_json::Value::from(v))).collect::<serde_json::Map<_, _>>(),
            });
            let at = crate::farterm::Place::Here;
            let folder = cwd.to_string_lossy().into_owned();
            let called = opts.called(&title);
            let started = (Some(folder.as_str()), None);
            crate::localkeep::connect_soon();
            let away = crate::config::Away::Always;
            Some(match crate::farterm::left_running(&at, &folder, &uid, called) {
                Some(left) => crate::farterm::reattach(&at, left, (rows, cols), started, Some(run), away),
                // Opened at once on a resident process of this version. One of
                // another version may be replaced before anything is opened on
                // it, which takes seconds: done by the tab's own reader, as a
                // terminal opened once the line is up is
                None if crate::localkeep::link().is_some_and(|l| !crate::localkeep::of_another_version(&l)) => {
                    crate::farterm::open(&at, &uid, (rows, cols), started, Some(run), away)?
                }
                None => crate::farterm::open_later(&at, &uid, (rows, cols), started, Some(run), away),
            })
        } else {
            None
        };
        let mut here_opened = here_opened;
        // Whether the terminal on a MicroVM is open yet: it opens when the tab
        // is first looked at (see `e2b::shown`), and until then the line it
        // shows is this app's, not the program's
        let far_live: Option<Arc<AtomicBool>> = opts.cloud.as_ref().map(|_| Arc::new(AtomicBool::new(false)));
        // The terminal itself, and whatever ends it
        #[allow(clippy::type_complexity)]
        let mut far_lost = None;
        // A terminal held by the bridge there (see `farterm`)
        let mut far_term: Option<Arc<crate::farterm::FarTerm>> = None;
        // Held by the bridge there, when the person chose what that machine's
        // AIs do while the app is away and put the bridge there (far-keep
        // plan §4.3): the one this tab left running there, gone back to
        // whether or not the line is up yet; or a new one, opened now or once
        // the line is up -- never the old way for want of the line
        let away = held_away(opts.host.as_deref());
        let held_there = match (&pair, opts.remote.as_ref(), opts.cloud.as_ref()) {
            (None, Some(spec), _) => Some(crate::farterm::Place::Far(crate::elsewhere::Elsewhere::Ssh(spec.clone()))),
            (None, None, Some(host)) => Some(crate::farterm::Place::Far(crate::elsewhere::Elsewhere::Cloud(host.clone()))),
            _ => None,
        }
        .zip(away)
        .map(|(at, away)| {
            let left = crate::farterm::left_running(&at, opts.remote_cwd.as_deref().unwrap_or_default(), &uid, opts.called(&title));
            (at, left, away)
        });
        type Started = (
            Box<dyn MasterPty + Send>,
            Box<dyn ChildKiller + Send + Sync>,
            Option<u32>,
            Option<Box<dyn portable_pty::Child + Send + Sync>>,
        );
        let (master, killer, pid, child): Started = match (pair, opts.remote.as_ref(), opts.cloud.as_ref(), held_there) {
            (Some(pair), _, _, _) => {
                let child = pair.slave.spawn_command(cmd)?;
                drop(pair.slave);
                let pid = child.process_id();
                (pair.master, child.clone_killer(), pid, Some(child))
            }
            // Nothing of ours runs for a remote tab: the shell is the far end's
            // own, started by the far end, and there is no local process id to
            // put in a job object
            (None, _, _, Some((at, left, away))) => {
                let started = (opts.remote_cwd.as_deref(), far_typed.as_deref());
                let (m, k, t) = match left {
                    Some(left) => crate::farterm::reattach(&at, left, (rows, cols), started, None, away),
                    None if far_holds(&at) => crate::farterm::open(&at, &uid, (rows, cols), started, None, away)?,
                    None => crate::farterm::open_later(&at, &uid, (rows, cols), started, None, away),
                };
                far_term = Some(t);
                (m, k, None, None)
            }
            (None, Some(spec), _, None) => {
                let (m, k, lost) =
                    crate::ssh::shell(spec, rows, cols, opts.remote_cwd.as_deref(), far_typed.as_deref())?;
                far_lost = Some(lost);
                (m, k, None, None)
            }
            // The same, except the far end does not exist yet. Asking for it
            // here rather than earlier is what keeps a machine from being
            // rented by a desk that is only being read
            (None, None, Some(host), None) => {
                let (m, k) = crate::e2b::shell(
                    host,
                    rows,
                    cols,
                    opts.remote_cwd.as_deref(),
                    far_typed.as_deref(),
                    far_live.clone().unwrap_or_default(),
                )?;
                (m, k, None, None)
            }
            // This PC's own resident process holds it (local-keeper plan)
            (None, None, None, None) => match here_opened.take() {
                Some((m, k, t)) => {
                    far_term = Some(t);
                    (m, k, None, None)
                }
                None => anyhow::bail!("a tab with no terminal of any kind"),
            },
        };
        // Everything this tab goes on to start belongs to this tab. Killing the
        // program we launched has never reached what it launched -- a .cmd shim
        // is a cmd.exe holding a node, and killing the shim left the node
        // running with the folder still open. A job object owns them all, and
        // closing it (which happens when this tab is dropped, restarted, or
        // this program dies) ends them together.
        let job = crate::job::Job::new();
        if let (Some(j), Some(p)) = (job.as_ref(), pid)
            && !j.take(p) {
                crate::append_hook_log(&format!("could not put \"{title}\" in a job object"));
            }

        // A terminal of this PC's own is typed into on a thread of the
        // tab's own, never on the caller's (`Typed`). One on another
        // machine never waits on its program -- what is typed is put on the
        // line -- and says for itself when the line cannot take it just now:
        // an answer that must reach whoever typed, and that is no reason to
        // stop typing into the tab for good
        let writer: PtyWriter = match child.is_some() {
            true => Arc::new(Mutex::new(Box::new(Typed::into(master.take_writer()?)))),
            false => Arc::new(Mutex::new(master.take_writer()?)),
        };
        let bell_count = Arc::new(AtomicU64::new(0));
        // Cumulative output volume. The INDEX waveform is drawn from its deltas
        // (the change in screen hash alone doesn't tell us "how much is moving")
        let bytes_out = Arc::new(AtomicU64::new(0));
        let synced: SharedSynced = Default::default();
        let not_utf8 = Arc::new(AtomicBool::new(false));
        let notes: Notes = Arc::new(Mutex::new(Vec::new()));
        let far_hooks: FarHooks = Arc::new(Mutex::new(Vec::new()));
        let window_title: WindowTitle = Arc::new(Mutex::new(String::new()));
        let reported_cwd: ReportedCwd = Arc::new(Mutex::new(String::new()));
        let said_machine: ReportedCwd = Arc::new(Mutex::new(String::new()));
        // A fresh process starts with the keyboard every terminal has always
        // had. What the last one asked for died with it
        let keyboard: KeyboardMode = Arc::new(Mutex::new(Vec::new()));
        let parser: SharedParser = Arc::new(Mutex::new(vt100::Parser::new_with_callbacks(
            rows,
            cols,
            opts.scrollback,
            QueryResponder {
                far_hooks: Arc::clone(&far_hooks),
                writer: Arc::clone(&writer),
                bell: Arc::clone(&bell_count),
                notes: Arc::clone(&notes),
                window_title: Arc::clone(&window_title),
                keyboard: Arc::clone(&keyboard),
                cwd: Arc::clone(&reported_cwd),
                said_machine: Arc::clone(&said_machine),
                holding: Arc::clone(&synced.lock().unwrap_or_else(|e| e.into_inner()).holding),
                clipboard_writes: crate::config::load()
                    .and_then(|c| c.tui_clipboard)
                    .unwrap_or(true),
            },
        )));
        // A terminal of this PC's on Windows is Windows' pseudo console, which
        // lays its screen out again at a new width keeping the top row where
        // it is; this side does the same, or the next thing it writes lands
        // on another row. A terminal on another machine draws itself again
        parser.lock().unwrap_or_else(|e| e.into_inner()).screen_mut().set_reflow_keeps_top(cfg!(windows) && local);
        // Held by the bridge, the terminal is open from the moment it is:
        // nothing waits for a MicroVM's own terminal to open
        let far_live = if far_term.is_some() { None } else { far_live };
        // A state the bridge hands over goes into this tab's own parser
        if let Some(t) = far_term.as_ref() {
            t.bind(Arc::clone(&parser), Arc::clone(&keyboard), Arc::clone(&window_title), Arc::clone(&reported_cwd));
        }
        // A model-bridge tab launches an idle placeholder process, so its screen
        // would otherwise be blank. Paint a small title card (like the CLIs show
        // on startup) so it reads as a real, identified endpoint. Done straight
        // on the parser, not counted as output, so it doesn't look like activity.
        if let Some(conn) = opts.model.as_ref()
            && let Ok(mut p) = parser.lock() {
                p.process(model_title_box(conn, cols).as_bytes());
            }
        // A held tab has an idle placeholder too, so without this it would be
        // a blank screen that says nothing about why nothing happened
        if let Some(held) = opts.held.as_ref()
            && let Ok(mut p) = parser.lock() {
                p.process(held_card(held, cols).as_bytes());
            }
        let child_exited = Arc::new(AtomicBool::new(false));

        // PTY output → (encoding conversion if needed) → vt100 parser / session log
        let log_path;
        {
            let parser = Arc::clone(&parser);
            let counter = Arc::clone(&bytes_out);
            let mojibake = Arc::clone(&not_utf8);
            let held = Arc::clone(&synced);
            let mut reader = master.try_clone_reader()?;
            let enc = opts.encoding;
            let mut log = opts
                .log
                .then(|| crate::session_log::SessionLog::open(&crate::config::logs_dir(), &title));
            log_path = log.as_ref().and_then(|l| l.path().map(|p| p.to_path_buf()));
            // A terminal on a server has no process here to wait on: its end
            // is the stream stopping, said once everything before it is read
            // (and one on a MicroVM, whose shell ending is told the same way)
            let ended = (far_lost.is_some() || opts.cloud.is_some() || far_term.is_some()).then(|| Arc::clone(&child_exited));
            std::thread::spawn(move || {
                let mut buf = [0u8; 8192];
                let mut decoder = enc.map(|e| e.new_decoder());
                let mut text = String::new();
                // Only watched when nothing else was expected: a tab set to
                // Shift_JIS is already being read the way it is written
                let mut watch = enc.is_none().then(Utf8Watch::default);
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) | Err(_) => {
                            if let Some(e) = &ended {
                                e.store(true, Ordering::SeqCst);
                            }
                            break;
                        }
                        Ok(n) => {
                            counter.fetch_add(n as u64, Ordering::Relaxed);
                            // Asked once, and never again after the answer is
                            // yes: this sits on the path every byte takes
                            if let Some(w) = watch.as_mut()
                                && w.broken(&buf[..n]) {
                                    mojibake.store(true, Ordering::Relaxed);
                                    watch = None;
                                }
                            let chunk: &[u8] = match decoder.as_mut() {
                                // Convert Shift_JIS etc to UTF-8 before passing to the parser
                                Some(d) => {
                                    text.clear();
                                    text.reserve(n * 3);
                                    let _ = d.decode_to_string(&buf[..n], &mut text, false);
                                    text.as_bytes()
                                }
                                None => &buf[..n],
                            };
                            if let Some(l) = log.as_mut() {
                                l.write(chunk);
                            }
                            // vt100 can panic on how it handles full-width
                            // characters after narrowing the width
                            // (observed: unwrap fires when the right edge
                            // stays full-width after narrowing and a
                            // half-width character is written).
                            // If it panics, rebuild the parser and keep reading.
                            // Giving up here would mean the tab shows nothing ever again
                            //
                            // Handed over in the pieces a program asked to
                            // have shown whole (`Synced`)
                            let hit = std::panic::catch_unwind(std::panic::AssertUnwindSafe(
                                || {
                                    held.lock().unwrap_or_else(|e| e.into_inner()).take(chunk, &mut |whole: &[u8]| {
                                        parser.lock().unwrap_or_else(|e| e.into_inner()).process(whole);
                                    });
                                },
                            ));
                            if hit.is_err() {
                                // Continuing to read in the broken state would
                                // panic again on the very next character.
                                // Send a full terminal reset to return to a known state.
                                // Counted like any other output: the counter is
                                // what everything downstream watches to know the
                                // screen moved, and a wipe that nothing counted
                                // would leave the window showing the old picture
                                counter.fetch_add(2, Ordering::Relaxed);
                                let reset = std::panic::catch_unwind(
                                    std::panic::AssertUnwindSafe(|| {
                                        parser
                                            .lock()
                                            .unwrap_or_else(|e| e.into_inner())
                                            .process(b"\x1bc");
                                    }),
                                );
                                crate::append_hook_log(if reset.is_ok() {
                                    "Screen parsing broke, so it was rebuilt (width change and full-width characters)"
                                } else {
                                    "Screen parsing broke, and rebuilding it also failed"
                                });
                            }
                        }
                    }
                }
            });
        }
        // Notice the far side ending. A local tab has a process to wait on;
        // a remote one has nothing here to wait on -- its shell belongs to the
        // other machine -- so the end arrives the way the reader sees it, as a
        // stream that stops, and the reader raises the flag itself
        if let Some(mut child) = child {
            let flag = Arc::clone(&child_exited);
            std::thread::spawn(move || {
                let _ = child.wait();
                flag.store(true, Ordering::SeqCst);
            });
        }

        Ok(Self {
            notes,
            far_hooks,
            window_title,
            last_screen: String::new(),
            limit_note: None,
            limit_acked: None,
            log_path,
            keyboard,
            previous: None,
            waiting_plan: None,
            past_here,
            // Handed a conversation, and this folder's records say it was not
            // had here: whatever the app wrote down, what this tab was saying
            // is not what came back. Said out loud in the same words as a
            // conversation that has gone, because from where the person sits
            // it is the same thing -- and said until the way back is taken up,
            // not until the next key is pressed
            lost: opts.lost || (past_here && carrying.is_some()),
            spoke: AtomicBool::new(false),
            status: Vec::new(),
            progress: None,
            pid,
            place: crate::repo::Place::default(),
            git_use: Default::default(),
            git_project: None,
            usage: crate::usage::Usage::default(),
            born: std::time::SystemTime::now(),
            // Look for it shortly: a CLI writes its record as the conversation
            // begins, which is a moment after the process starts
            session_probe: (session.is_none()
                && opts.held.is_none()
                && resume_spec.as_ref().is_some_and(|r| r.record.is_some()))
            .then(|| (Instant::now() + std::time::Duration::from_secs(1), 30)),
            session,
            nested: Vec::new(),
            open_asks: Vec::new(),
            early_answers: Vec::new(),
            left_behind_ms: 0,
            resume: resume_spec,
            title,
            id: opts.id.clone(),
            uid,
            serial: NEXT_SERIAL.fetch_add(1, Ordering::Relaxed),
            model: opts.model.clone(),
            parser,
            writer,
            state: TabState::Wait,
            spinner_idx: 0,
            copy: None,
            chain_depth: 0,
            locked: false,
            auto_restart: false,
            notify_on_done: None,
            notify_reply: false,
            notify_ask: false,
            ask_told_ms: None,
            done_told_for: None,
            unread: false,
            needs_restart: false,
            depth: 0,
            argv: argv.to_vec(),
            profile_spec,
            opts,
            last_manual_ms: None,
            far_key,
            asked: Vec::new(),
            typed: Vec::new(),
            master,
            killer,
            child_exited,
            far_live,
            far_lost,
            far_term,
            bell_count,
            bytes_out,
            synced,
            job,
            job_rest: None,
            aside: Default::default(),
            job_ours: std::collections::HashMap::new(),
            guest: crate::guest::Watch::default(),
            own: own_profile,
            reported_cwd,
            said_machine,
            not_utf8,
            created: Instant::now(),
            prompted: AtomicBool::new(false),
            submitted_output: AtomicU64::new(0),
            submitted_screen: AtomicU64::new(0),
            saw_working: AtomicBool::new(false),
            submit_tick_ms: AtomicU64::new(u64::MAX),
            submits: AtomicU64::new(0),
            typed_in: AtomicU64::new(0),
            last_resize_ms: AtomicU64::new(NEVER_RESIZED),
            activity: [0; ACTIVITY_LEN],
            activity_mark: 0,
            last_hash: 0,
            last_change_ms: 0,
            state_since: std::time::SystemTime::now(),
            launched: std::time::SystemTime::now(),
            turn_look: TurnLook::default(),
            told: None,
            last_response: None,
            record_reply: None,
            response_marker: AtomicU64::new(u64::MAX),
            resized_while_waiting: AtomicBool::new(false),
            submitted_rows: Mutex::new(Vec::new()),
            detector: Detector::new(profile),
            chat_history: Arc::new(Mutex::new(Vec::new())),
            model_busy: Arc::new(AtomicBool::new(false)),
            last_model_reply: Arc::new(Mutex::new(None)),
            model_turn: Arc::new(AtomicU64::new(0)),
        })
    }

    /// How many submits (Enter) have gone into this tab since it started:
    /// compared with the count at some moment, whether one has gone in since
    pub fn submits(&self) -> u64 {
        self.submits.load(Ordering::Relaxed)
    }

    /// How many bytes have been typed into this tab since it started:
    /// compared with the count at some moment, whether anything has been
    /// typed in since
    pub fn typed_in(&self) -> u64 {
        self.typed_in.load(Ordering::Relaxed)
    }

    /// Whether this tab says on screen when it is working (an AI CLI with a
    /// profile). Without that, nothing can tell a turn that started from one
    /// that did not
    pub fn shows_working(&self) -> bool {
        self.detector.shows_working()
    }

    /// Whether the screen at the last tick shows a paste folded up in the
    /// input box, the way this tab's CLI draws one
    pub fn shows_pasted(&self) -> bool {
        self.detector.shows_pasted(&self.last_screen)
    }

    /// Whether we're waiting for a response to a submitted input
    pub fn was_prompted(&self) -> bool {
        self.prompted.load(Ordering::Relaxed)
    }

    /// Current screen content (excluding the bottom decoration)
    fn screen_fingerprint(&self) -> u64 {
        let p = self.parser.lock().unwrap_or_else(|e| e.into_inner());
        screen_hash(p.screen(), self.detector.ignore_bottom_rows(), self.detector.decoration())
    }

    /// Raw value of "was the started-working indicator seen" (for logging)
    pub fn saw_working_flag(&self) -> bool {
        self.saw_working.load(Ordering::Relaxed)
    }

    /// Whether execution reached the other side and a response actually started.
    ///
    /// While working, an AI CLI shows it on screen (e.g. "esc to interrupt").
    /// If execution never landed, the paste just sits in the input box and
    /// that indicator never appears.
    /// Whether the screen changed isn't enough on its own —
    /// even a paste redrawing into `[Pasted Content …]` changes the screen.
    ///
    /// For a peer without a "working" indicator (a plain shell, no profile
    /// configured), fall back to the screen change after the post-execution
    /// redraw settles.
    ///
    /// This is set up so the strength of the guard doesn't depend on whether
    /// a profile exists. Previously, having no profile weakened the whole
    /// judgment, and a mere paste redraw alone would count as "answered"
    pub fn answered_since_submit(&self) -> bool {
        if self.detector.shows_working() {
            // For a peer that shows a working indicator, its appearance is
            // the primary evidence. More reliable than whether the screen
            // moved, and not fooled by redraws
            if self.saw_working.load(Ordering::Relaxed) {
                return true;
            }
            // Secondary evidence: output kept moving well after the submit.
            // The indicator is a UI string that CLIs restyle between
            // versions, and a short turn can slip between polls; treating
            // its absence as final turns a real answer into a permanent
            // "no response" and deadlocks whoever is waiting on it. The
            // echo of the submitted prompt can't fake this signal — it's a
            // one-shot burst right at the submit, while an actual answer
            // streams in afterwards
            let submit_ms = self.submit_tick_ms.load(Ordering::Relaxed);
            return submit_ms != u64::MAX
                && self.last_change_ms > submit_ms.saturating_add(POST_SUBMIT_ECHO_MS)
                && self.screen_fingerprint() != self.submitted_screen.load(Ordering::Relaxed);
        }
        // For a peer that doesn't show one (plain shell, no profile
        // configured), fall back to the screen change. The baseline is the
        // screen at the moment execution was sent, and since execution is
        // sent only after the paste finishes being taken in, the screen at
        // that point has already settled.
        // If it never landed, nothing moves; if it landed, the answer appears
        self.screen_fingerprint() != self.submitted_screen.load(Ordering::Relaxed)
    }

    /// The response has been fully received, so go back to waiting for the next execution
    pub fn finish_response(&mut self) {
        self.prompted.store(false, Ordering::Relaxed);
        self.response_marker.store(u64::MAX, Ordering::Relaxed);
    }

    /// Input that just flows straight through to the child process.
    ///
    /// Not input that requests a response, so `prompted` is not set — which is
    /// what a piece of a paste is. Already-encoded bytes (see `encode_out`), so
    /// a piece can be handed over without the conversion seeing half a character.
    pub fn write_passthrough(&self, bytes: &[u8]) -> Result<()> {
        self.typed_in.fetch_add(bytes.len() as u64, Ordering::Relaxed);
        pty_write(&self.writer, bytes)
    }

    /// Text turned into the bytes this peer reads, ready for `write_passthrough`.
    ///
    /// For a paste that goes out in pieces, the conversion has to happen before
    /// the cutting — converting each piece separately is fine only because the
    /// pieces are cut at character boundaries.
    pub fn encode_out(&self, text: &str) -> Vec<u8> {
        match self.opts.encoding {
            Some(enc) => enc.encode(text).0.into_owned(),
            None => text.as_bytes().to_vec(),
        }
    }

    pub fn write_bytes(&self, bytes: &[u8]) -> Result<()> {
        self.typed_in.fetch_add(bytes.len() as u64, Ordering::Relaxed);
        if contains_submit(bytes) {
            self.prompted.store(true, Ordering::Relaxed);
            self.submits.fetch_add(1, Ordering::Relaxed);
            // Something has now been said in this tab, in this run. That is
            // what decides which conversation "carry it over" means: the one
            // happening here, or — on a tab nobody has spoken to yet — the one
            // that was happening when the app last closed.
            //
            // Said, not busy: a CLI looks busy while it merely starts up, and
            // treating that as use would quietly discard the conversation the
            // person came back for
            self.spoke.store(true, Ordering::Relaxed);
            self.submitted_output
                .store(self.output_count(), Ordering::Relaxed);
            // The response starts here. Anything before this is the
            // instruction, not the answer.
            //
            // The +1 is because execution is precisely the action that
            // finishes writing the current row. Using the cursor row itself
            // as the starting point would include the last line of the
            // typed instruction (or just its back half, if wrapped) in the answer
            self.response_marker
                .store(self.line_position() as u64 + 1, Ordering::Relaxed);
            self.submitted_screen
                .store(self.screen_fingerprint(), Ordering::Relaxed);
            self.saw_working.store(false, Ordering::Relaxed);
            self.submit_tick_ms.store(u64::MAX, Ordering::Relaxed);
            self.resized_while_waiting.store(false, Ordering::Relaxed);
            *self.submitted_rows.lock().unwrap() = self.visible_rows();
        }
        // If the peer isn't UTF-8, convert the characters we send too
        // (control sequences are ASCII, so they pass through unchanged)
        if let Some(enc) = self.opts.encoding
            && let Ok(s) = std::str::from_utf8(bytes) {
                let (encoded, _, _) = enc.encode(s);
                return pty_write(&self.writer, &encoded);
            }
        pty_write(&self.writer, bytes)
    }

    /// Whether we're within the redraw window.
    ///
    /// What we wait for is the redraw itself finishing, not the screen
    /// settling down. Waiting too long would miss the start of a real response.
    ///
    /// A tab that has never been resized is NOT redrawing, however young it is.
    /// Marking "no resize yet" with 0 made every tab spend its first 800ms
    /// claiming to redraw, so the startup banner never counted as activity, the
    /// detector never left WAIT, and `ready_for_startup_hook` waved the
    /// automation through into a CLI that had not drawn its input box yet --
    /// the persona landed in the prompt as an unsent draft.
    fn redrawing(&self) -> bool {
        const REDRAW_MS: u64 = 800;
        let at = self.last_resize_ms.load(Ordering::Relaxed);
        at != NEVER_RESIZED && self.age_ms().saturating_sub(at) < REDRAW_MS
    }

    /// Whether the peer has declared that it understands bracketed paste.
    ///
    /// By terminal convention, a supporting app declares this itself by
    /// sending ESC[?2004h. If sent with markers to a peer that hasn't
    /// declared it (a plain shell), the markers are ignored and the
    /// newlines inside become real submits. We judge by this declaration, not by guessing
    pub fn accepts_bracketed_paste(&self) -> bool {
        self.parser.lock().unwrap_or_else(|e| e.into_inner()).screen().bracketed_paste()
    }

    /// Put away what a program left switched on in this terminal.
    ///
    /// A full-screen program asks its terminal for things as it starts --
    /// the mouse, pastes wrapped in markers, the arrows in another spelling,
    /// a keyboard that tells Shift+Enter apart, no caret -- and takes them
    /// back as it leaves. One that is killed, or loses its connection in
    /// the middle, takes nothing back: the shell that is left gets
    /// `^[[<35;40;12M` typed at it whenever the mouse moves, a paste arrives
    /// with `[200~` around it, the arrows type letters. Nothing ends that
    /// but the program that will not run again, so the person can
    pub fn reset_input_modes(&mut self) {
        self.parser.lock().unwrap_or_else(|e| e.into_inner()).process(INPUT_MODES_OFF);
        if let Ok(mut asked) = self.keyboard.lock() {
            asked.clear();
        }
    }

    /// Whether the program has put the cursor keys in application mode
    /// (`CSI ? 1 h`): which spelling of the arrows, Home and End it reads
    pub fn application_cursor(&self) -> bool {
        self.parser.lock().unwrap_or_else(|e| e.into_inner()).screen().application_cursor()
    }

    /// Whether the width narrowed while waiting for a response (the text may have been chopped)
    pub fn resized_while_waiting(&self) -> bool {
        self.resized_while_waiting.load(Ordering::Relaxed)
    }

    pub fn resize(&self, rows: u16, cols: u16) -> Result<()> {
        let narrower = {
            let p = self.parser.lock().unwrap_or_else(|e| e.into_inner());
            let (_, old_cols) = p.screen().size();
            cols < old_cols
        };
        // Content is only lost when the width narrows. Height affects neither row numbers nor content
        if narrower && self.prompted.load(Ordering::Relaxed) {
            self.resized_while_waiting.store(true, Ordering::Relaxed);
        }
        self.last_resize_ms.store(self.age_ms(), Ordering::Relaxed);
        self.master.resize(PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        })?;
        self.parser.lock().unwrap_or_else(|e| e.into_inner()).screen_mut().set_size(rows, cols);
        Ok(())
    }

    pub fn exited(&self) -> bool {
        self.child_exited.load(Ordering::SeqCst)
    }

    /// Whether this is a terminal on a server that ended because its
    /// connection went, not because its shell did
    pub fn connection_lost(&self) -> bool {
        self.far_lost.as_ref().is_some_and(|l| l.load(Ordering::SeqCst))
    }

    /// The server this tab's terminal is on, when it is on one
    pub fn server(&self) -> Option<&crate::ssh::Spec> {
        self.opts.remote.as_ref()
    }

    pub fn kill(&mut self) {
        if let Some(job) = &self.job {
            job.terminate();
        }
        let _ = self.killer.kill();
    }

    /// Tell this tab's programs it is about to close, without waiting on
    /// them: for many tabs closing together, each told first and then
    /// closed ([`Tab::kill`]), so that the moment they are given to go is
    /// one moment for all of them
    pub fn closing_soon(&self) {
        #[cfg(unix)]
        if let Some(job) = &self.job {
            job.hang_up();
        }
    }

    /// Close several tabs together (see [`Tab::closing_soon`])
    pub fn kill_all<'a>(tabs: impl Iterator<Item = &'a mut Tab>) {
        let mut tabs: Vec<&mut Tab> = tabs.collect();
        tabs.iter().for_each(|t| t.closing_soon());
        tabs.iter_mut().for_each(|t| t.kill());
    }

    /// Whether this tab's AI goes on running while the app is away: its
    /// terminal is held by the bridge on a machine set to keep it (far-keep
    /// plan §4.3)
    pub fn kept_away(&self) -> bool {
        self.far_term.as_ref().is_some_and(|t| t.keeps())
    }

    /// How many minutes this tab's AI is to go on while the app is away,
    /// when that is a set time
    pub fn kept_minutes(&self) -> Option<u32> {
        match self.far_term.as_ref()?.away() {
            crate::config::Away::Minutes(m) => Some(m),
            _ => None,
        }
    }

    /// The person changed what this machine's AIs do while the app is away:
    /// a terminal the bridge holds follows it from now on. Whether a tab's
    /// terminal is held at all is settled when it starts, and changes with a
    /// restart of the tab
    pub fn refresh_away(&self, cfg: &crate::config::Config) {
        let Some(t) = self.far_term.as_ref() else { return };
        // A terminal this PC's resident process holds was opened to outlive
        // the app, and goes on doing so: turning the setting off takes effect
        // for the tabs opened after it (local-keeper plan §3), and stopping
        // what runs is "stop everything and quit"
        if t.here() {
            return;
        }
        let away = self
            .opts
            .host
            .as_deref()
            .and_then(|h| cfg.hosts.iter().find(|s| s.name == h))
            .and_then(|s| s.away_now())
            .unwrap_or(crate::config::Away::Stop);
        t.set_away(away);
    }

    /// Leave the tab without stopping what runs in it (far-keep plan §7,
    /// "disconnect"): a terminal the bridge holds and is set to keep goes on
    /// there, and the next start goes back to it. Anything else has nothing
    /// to go on in once this app is gone, and is stopped as before
    pub fn let_go(&mut self) {
        match self.far_term.as_ref().filter(|t| t.keeps()) {
            Some(t) => t.let_go(),
            None => self.kill(),
        }
    }

    /// Recreate the session with the same settings.
    /// Used to recover from a child process self-update, SSH disconnect, or crash.
    /// Lock state and hierarchy display carry over; chain depth and history are reset
    /// Relaunch, carrying the conversation over. What that means for this CLI
    /// is decided by the caller — see `Resume`
    pub fn restart_as(&mut self, rows: u16, cols: u16, plan: Resume) -> Result<()> {
        // A tab that was waiting for its turn has never started: whichever
        // road starts it now -- its turn, or the person pressing -- it starts
        // as its launch meant it to. Only such a tab has one: any start puts
        // a fresh tab in this one's place, which has none
        let plan = self.waiting_plan.take().unwrap_or(plan);
        self.kill();
        // Asked again, because a restart is exactly when it may have changed:
        // the folder has turned up since this tab was held, or has gone since
        // it started. Without this the restart button on a held tab put back
        // the same held tab, for ever
        self.opts.held = self.opts.hold();
        // A restart is a birth of its own, and its conversation is the plan
        // right here: one that carries has lost nothing, and one that starts
        // clean was asked to. Either way the loss the tab was born with is not
        // this tab's news any more
        self.opts.lost = false;
        let mut fresh = Tab::spawn_as(
            self.title.clone(),
            &self.argv.clone(),
            self.profile_spec.clone(),
            rows,
            cols,
            self.opts.clone(),
            plan,
        )?;
        fresh.locked = self.locked;
        fresh.depth = self.depth;
        fresh.auto_restart = self.auto_restart;
        fresh.id = self.id.clone();
        fresh.serial = self.serial;
        fresh.notify_on_done = self.notify_on_done.clone();
        fresh.notify_reply = self.notify_reply;
        fresh.notify_ask = self.notify_ask;
        fresh.previous = self.previous.clone();
        fresh.clear_said();
        // Since it was recreated, any pending config changes are now in effect
        *self = fresh;
        Ok(())
    }

    /// Re-resolve a model tab's connection from the current provider table,
    /// keeping everything else it was launched with.
    ///
    /// Model tabs are resolved at spawn, which happens before the master
    /// password is entered. With an encrypted secrets file the api_key can't be
    /// read yet, so the tab starts with an empty key (→ HTTP 401). Once the
    /// password unlocks the providers, call this to pick up the real key.
    ///
    /// `conns` is the connections of the desk this tab belongs to.
    pub fn refresh_model_conn(&mut self, conns: &std::collections::HashMap<String, crate::config::ProviderConn>) {
        if self.model.is_none() {
            return;
        }
        if let Some(fresh) = crate::bridge::conn_in(conns, &self.argv) {
            self.model = Some(fresh);
        }
    }

    /// Explains, in plain language, why this tab failed to (re)start — a missing
    /// program or a missing working folder, the two things a portable build runs
    /// into when it lands on a PC that isn't the one it was configured on.
    pub fn launch_hint(&self, raw: &str) -> String {
        launch_problem_for(
            &self.title,
            self.argv.first().map(String::as_str).unwrap_or(""),
            &self.opts,
            raw,
        )
    }

    pub fn profile_name(&self) -> &str {
        self.detector.profile_name()
    }

    /// Which AI this tab runs, as a lowercase identity the UI can brand: a
    /// model bridge's provider (deepseek / qwen / …), or a CLI's command head
    /// (claude / codex / gemini / aider / kimi). None for shells and anything
    /// unrecognized. This is a fact about the tab, not a look — the display
    /// side maps it to a colour.
    /// The command line this tab was started with ("ssh user@host", "wsl", …).
    /// Context for the ✨ command suggester: what the terminal connects to
    pub fn command_line(&self) -> String {
        self.argv.join(" ")
    }

    /// The one line a tab row has room for: the most recent thing said.
    ///
    /// Not a merge of every key — a row eighteen columns wide cannot show
    /// three things, and picking the newest is a rule anyone can predict. The
    /// whole set is on the board, which has the room for it
    pub fn status_line(&self) -> Option<String> {
        let last = self.status.last().map(|(_, v)| v.clone())?;
        Some(match self.progress {
            Some((p, _)) => format!("{last} {}%", (p * 100.0).round() as i32),
            None => last,
        })
    }

    /// Say what is happening now. An empty value takes that entry away, so
    /// finishing needs no second verb
    pub fn set_status(&mut self, key: &str, value: &str) {
        self.status.retain(|(k, _)| k != key);
        if !value.trim().is_empty() {
            self.status.push((key.to_string(), value.trim().to_string()));
        }
    }

    /// What this tab's terminal said lately, as text: about `most`
    /// characters of the newest history and screen (see [`recent_text`])
    pub fn recent_text(&self, most: usize) -> String {
        let mut p = self.parser.lock().unwrap_or_else(|e| e.into_inner());
        let cols = p.screen().size().1;
        recent_text(&mut p, most, cols)
    }

    /// Lines in this tab's scrollback that contain `needle`, newest first.
    ///
    /// For searching every open tab at once: the answer to "which of my agents
    /// mentioned that error". Bounded on both ends -- only the most recent
    /// stretch of history, and only so many hits -- because this runs on every
    /// keystroke across every tab, and a person is looking for something they
    /// saw recently, not on the thousandth line back
    pub fn search_lines(&self, needle: &str, max_hits: usize) -> Vec<(usize, String)> {
        let needle = needle.trim().to_lowercase();
        if needle.is_empty() {
            return Vec::new();
        }
        let mut p = self.parser.lock().unwrap_or_else(|e| e.into_inner());
        let cols = p.screen().size().1;
        let mut out = Vec::new();
        if max_hits == 0 {
            return out;
        }
        // Only the recent stretch -- far enough to cover what is on screen and
        // a good deal above it, not the whole kept history. Read a screen at
        // a time, and the view left where the person had it
        each_line(&mut p, 0, SEARCH_BACK, cols, |d, line, _| {
            if line.to_lowercase().contains(&needle) {
                let text = line.trim().to_string();
                if !text.is_empty() {
                    out.push((d, text));
                }
            }
            out.len() < max_hits
        });
        out
    }

    /// Scroll the terminal so the line `back` lines from the newest (as
    /// [`Tab::search_lines`] counts them) is in sight, near the middle. A line
    /// already on the screen needs no scrolling; one further back than the
    /// kept history is as far back as it goes
    pub fn reveal_line(&self, back: usize) {
        let mut p = self.parser.lock().unwrap_or_else(|e| e.into_inner());
        let rows = p.screen().size().0 as usize;
        let max = furthest_back(&mut p);
        let to = match back < rows {
            true => 0,
            false => back.saturating_sub(rows / 2).min(max),
        };
        p.screen_mut().set_scrollback(to);
    }

    /// Take whatever the program asked us to notice since last time.
    ///
    /// This is the one way in that needs nothing set up: a CLI that has never
    /// heard of this app, run over ssh or inside a container, still knows how
    /// to ring a terminal
    /// What a hook on another machine said to this terminal since last asked
    pub fn take_far_hooks(&self) -> Vec<(String, u64, serde_json::Value)> {
        self.far_hooks.lock().map(|mut h| std::mem::take(&mut *h)).unwrap_or_default()
    }

    pub fn take_notes(&self) -> Vec<(String, String)> {
        self.notes
            .lock()
            .map(|mut n| std::mem::take(&mut *n))
            .unwrap_or_default()
    }

    /// Where the program in this tab says it is working, if it says so at all.
    ///
    /// Only ever an addition to what the tab was configured with: a folder
    /// somebody set is where this tab belongs, and a `cd` typed inside it does
    /// not move the tab.
    pub fn reported_cwd(&self) -> String {
        self.reported_cwd
            .lock()
            .map(|c| c.clone())
            .unwrap_or_default()
    }

    /// The name the machine this tab's shell runs on gave itself, when the
    /// shell said where it is with an address that names its machine. Empty
    /// otherwise -- most shells never say
    pub fn said_machine(&self) -> String {
        self.said_machine
            .lock()
            .map(|c| c.clone())
            .unwrap_or_default()
    }

    /// True once, the first time this tab's output turned out not to be UTF-8.
    ///
    /// Taken rather than read, so the notice is given once and does not follow
    /// the person around: they have been told, and the setting is where it was.
    pub fn take_not_utf8(&self) -> bool {
        self.not_utf8.swap(false, Ordering::Relaxed)
    }

    /// Everything said, oldest first, for the board
    pub fn status_all(&self) -> &[(String, String)] {
        &self.status
    }

    /// A restart is the same tab doing the same job; what it said it was doing
    /// belongs to the process that just died
    fn clear_said(&mut self) {
        self.status.clear();
        self.progress = None;
    }

    /// Whether anything has been said in this tab since it started
    pub fn spoke(&self) -> bool {
        self.spoke.load(Ordering::Relaxed)
    }

    /// Which tab this is, for as long as the app runs (see the field)
    pub fn serial(&self) -> u64 {
        self.serial
    }

    /// The conversation worth coming back to if this tab were opened again
    /// now: the one it has been using, or -- when nobody has said anything in
    /// it this run -- the one it had before. The same choice the last session
    /// makes when the app closes, for the same reason
    pub fn conversation_to_keep(&self) -> Option<&Session> {
        match self.spoke() {
            true => self.session.as_ref().or(self.previous.as_ref()),
            false => self.previous.as_ref().or(self.session.as_ref()),
        }
    }

    /// When this tab's process started, on the wall clock
    pub fn born(&self) -> std::time::SystemTime {
        self.born
    }

    /// The program this tab runs, without its arguments. Two tabs sharing this
    /// AND a working folder are writing into the same CLI's records, which is
    /// what makes "the newest conversation here" ambiguous
    pub fn program(&self) -> &str {
        self.argv.first().map(String::as_str).unwrap_or_default()
    }

    /// Which account of its AI this tab runs as (`crate::accounts`), when
    /// it chose one
    pub fn ai_account(&self) -> Option<&str> {
        self.opts.ai_account.as_deref()
    }

    /// Whose allowance this tab draws on: its AI's, or one account's of it
    /// (`claude@<id>`) -- the key the status line's reading is kept under
    pub fn usage_key(&self) -> Option<String> {
        let kind = self.ai_kind()?;
        match self.ai_account() {
            Some(id) if crate::accounts::kind(&kind).is_some() && self.guest.who().is_none() => Some(format!("{kind}@{id}")),
            _ => Some(kind),
        }
    }

    pub fn ai_kind(&self) -> Option<String> {
        if let Some(conn) = self.model.as_ref() {
            let p = conn.provider.trim().to_ascii_lowercase();
            return (!p.is_empty()).then_some(p);
        }
        // What is running, which is the tab's own command unless somebody
        // started an AI by hand inside it
        if let Some(guest) = self.guest.who() {
            return Some(guest.to_string());
        }
        let head = self.argv.first()?;
        let head = std::path::Path::new(head)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(head)
            .to_ascii_lowercase();
        matches!(head.as_str(), "claude" | "codex" | "gemini" | "aider" | "kimi" | "grok" | "opencode" | "cursor-agent")
            .then_some(head)
    }

    /// Fingerprint of the launch conditions. If this changes, the session needs to be recreated
    pub fn signature(&self) -> String {
        signature_of(&self.argv, &self.opts)
    }

    /// How many processes this tab's job holds that are the tab's own work:
    /// the kernel's count, less the machinery in it (this program, the CLI's
    /// helpers). Only worked out when it is going to be read -- a working
    /// tab's count is not
    fn job_population(&mut self, busy: bool) -> Option<u32> {
        // A terminal this PC's resident process holds is in that process's
        // job, not this tab's: its processes are as the resident process says
        let held = self.far_term.as_ref().filter(|t| t.here()).map(|t| t.procs());
        let (all, pids) = match held {
            Some(None) => return None,
            Some(Some(pids)) => (pids.len() as u32, pids),
            None => {
                let job = self.job.as_ref()?;
                let all = job.active()?;
                if busy || all == 0 {
                    return Some(all);
                }
                (all, job.pids())
            }
        };
        if busy || all == 0 {
            return Some(all);
        }
        let helpers = self.detector.helpers();
        self.job_ours.retain(|pid, _| pids.contains(pid));
        let ours = pids
            .iter()
            .filter(|&&pid| *self.job_ours.entry(pid).or_insert_with(|| crate::job::is_machinery(pid, helpers)))
            .count() as u32;
        Some(all.saturating_sub(ours))
    }

    /// The first process of what this tab runs on this PC: its own, or the
    /// one this PC's resident process started for it (local-keeper plan)
    pub fn root_pid(&self) -> Option<u32> {
        self.pid.or_else(|| self.far_term.as_ref().filter(|t| t.here()).and_then(|t| t.root()))
    }

    /// The processes of this tab's job: its own, or as this PC's resident
    /// process says for one it holds
    fn job_pids(&self) -> (Option<u32>, Vec<u32>) {
        match self.far_term.as_ref().filter(|t| t.here()).map(|t| t.procs()) {
            Some(held) => (held.as_ref().map(|p| p.len() as u32), held.unwrap_or_default()),
            None => (
                self.job.as_ref().and_then(crate::job::Job::active),
                self.job.as_ref().map(crate::job::Job::pids).unwrap_or_default(),
            ),
        }
    }

    /// Who this tab is: never another tab's, whatever either is called. Its
    /// name ([`Tab::called`]) is what it is addressed by now; this is what
    /// anything kept about it is kept under
    pub fn uid(&self) -> &str {
        &self.uid
    }

    /// How automation identifies this tab
    pub fn key(&self) -> crate::hooks::TabKey {
        crate::hooks::TabKey { id: self.id.clone() }
    }

    /// What this tab answers to over the API.
    ///
    /// The one name three separate places have to agree on: the key is minted
    /// under it, every call that arrives is looked up by it, and the sweep
    /// that drops keys of closed tabs keeps the ones named by it
    pub fn called(&self) -> &str {
        self.opts.called(&self.title)
    }

    /// Swap in settings that can take effect without a restart
    pub fn apply_live_config(&mut self, profile_spec: Option<String>, locked: bool, auto_restart: bool, depth: u16, notify_on_done: Option<String>, live: &TabOptions) {
        if self.profile_spec != profile_spec {
            self.profile_spec = profile_spec;
            let profile = Self::resolve_profile(&self.argv, &self.profile_spec);
            self.own = profile.name.clone();
            // A profile named in the settings is the answer, so whatever was
            // spotted running is let go of rather than left to argue with it
            self.guest.clear();
            self.detector = Detector::new(profile);
        }
        self.locked = locked;
        self.auto_restart = auto_restart;
        self.depth = depth;
        self.notify_on_done = notify_on_done;
        // Which branches are guarded is read at the moment somebody commits,
        // never at launch -- so a change to it lands on the tabs already
        // running rather than waiting for a restart nobody knew to do
        self.opts.protect = live.protect.clone();
        // Nor is what its folder is called: the heading over the tabs is read
        // off them on every frame. Left as it was at launch, a folder renamed
        // in the list showed the new name for the few seconds the list holds
        // it, then went back to the old one for as long as its tabs ran
        self.opts.group = live.group.clone();
    }

    /// Stash the launch conditions to use on the next restart (keeps running with the current settings until then)
    pub fn stage_restart_config(&mut self, argv: Vec<String>, opts: TabOptions) {
        self.argv = argv;
        self.opts = opts;
        self.needs_restart = true;
    }

    /// State judgment every 200ms (call this for inactive tabs too).
    /// Activity is judged by "screen content change" (excluding the bottom status row).
    /// Returns (old state, new state) for firing hooks
    pub fn tick(&mut self, start: Instant) -> (TabState, TabState) {
        let turned = self.read_state(start);
        // A change that happened while the desk was away reaches the desk
        // now, as one step from what it last heard to what is true
        match self.told.take() {
            Some(heard) => (heard, turned.1),
            None => turned,
        }
    }

    /// The state kept true on a desk that is not in front.
    ///
    /// The terminal goes on running there, and what depends on whether it is
    /// at work -- keeping the PC awake, asking before quitting, keeping a
    /// machine up -- has to see the state as it is, not as it was when the
    /// desk was put away. What the desk *does* about a change (its automation,
    /// its notifications, its records) belongs to the desk and its own
    /// automation, which is parked with it: that is told when the desk comes
    /// back, by the next [`Tab::tick`], as a single step from the state it
    /// last heard of. So nothing a desk would have done is lost, and nothing
    /// is done twice
    ///
    /// One thing is not left to wait: the tab's own "tell me when it is
    /// done" (and "...when it stops to ask"). That is a message to a person
    /// who is somewhere else, about a tab they are not looking at -- held
    /// until the desk is in front again, it arrives when they have already
    /// come to look. So the change is handed back for the loop to say it
    /// (see where this is called)
    pub fn tick_away(&mut self, start: Instant) -> Option<(TabState, TabState)> {
        let (old, new) = self.read_state(start);
        if old == new {
            return None;
        }
        if self.told.is_none() {
            self.told = Some(old);
        }
        Some((old, new))
    }

    /// How many times something has been sent to this tab: which turn it
    /// is on
    pub fn turn(&self) -> u64 {
        self.submits.load(Ordering::Relaxed)
    }

    fn read_state(&mut self, start: Instant) -> (TabState, TabState) {
        // A picture held for a program that never said it was whole, with
        // nothing more arriving to let it go: shown after all
        self.show_held(false);
        let turned = self.tick_state(start);
        // Written down here, the one place every change passes through, so
        // "done, 5 minutes ago" is counted from the change and not from a guess
        if turned.0 != turned.1 {
            self.state_since = std::time::SystemTime::now();
        }
        self.follow_record(turned);
        turned
    }

    /// Show what is held for a picture that was never said to be whole:
    /// once it has been held too long, or (`ended`) because its program is
    /// gone and nothing more is coming.
    ///
    /// Handed to the parser while the held output is still locked, as the
    /// reader does: let go of first, the reader could put the output that
    /// came next in ahead of it. And counted, as output is when it arrives:
    /// the count is what tells whoever draws the screen that it moved, and
    /// this is the screen moving with nothing having arrived
    fn show_held(&mut self, ended: bool) {
        let mut synced = self.synced.lock().unwrap_or_else(|e| e.into_inner());
        let late = match ended {
            true => synced.rest(),
            false => synced.overdue(),
        };
        let Some(late) = late else { return };
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            self.parser.lock().unwrap_or_else(|e| e.into_inner()).process(&late);
        }));
        self.bytes_out.fetch_add(1, Ordering::Relaxed);
    }

    fn tick_state(&mut self, start: Instant) -> (TabState, TabState) {
        if self.exited() {
            let old = self.state;
            // The last thing it drew may be in a picture it never said was
            // whole: that is what it said last
            self.show_held(true);
            // What the program said last, before it ended -- an error, or why
            // the tab is not going on -- is read as its screen from now on
            if old != TabState::Exited {
                self.last_screen = self.parser.lock().unwrap_or_else(|e| e.into_inner()).screen().contents();
            }
            self.state = TabState::Exited;
            return (old, self.state);
        }
        let (screen_text, hash) = {
            let p = self.parser.lock().unwrap_or_else(|e| e.into_inner());
            let screen = p.screen();
            (
                screen.contents(),
                screen_hash(screen, self.detector.ignore_bottom_rows(), self.detector.decoration()),
            )
        };
        let now = start.elapsed().as_millis() as u64;
        if hash != self.last_hash {
            self.last_hash = hash;
            // A post-resize redraw isn't new output, so it doesn't count as activity
            if !self.redrawing() {
                self.last_change_ms = now;
            }
        }
        let since = now.saturating_sub(self.last_change_ms);
        // Stamp the pending submit with this clock (write_bytes can't — it
        // doesn't see the tick epoch), so "did output move well after the
        // submit" is answerable in answered_since_submit
        if self.prompted.load(Ordering::Relaxed)
            && self.submit_tick_ms.load(Ordering::Relaxed) == u64::MAX
        {
            self.submit_tick_ms.store(now, Ordering::Relaxed);
        }
        let old_state = self.state;
        // Who is running in here, before the verdict rather than after it, so
        // the screen is read by whoever is actually there
        self.watch_for_a_guest();
        // Hand over what the program is claiming in its title before asking for
        // a verdict, so the two are read from the same moment
        if let Ok(t) = self.window_title.lock() {
            self.detector.title_says(&t);
        }
        self.look_at_the_turn();
        self.state = self
            .detector
            .tick(&screen_text, since, self.bell_count.load(Ordering::Relaxed));
        // The CLI's word about its usage limit, kept beside the state rather
        // than in it
        let limit_now = unread_limit(self.detector.limit_line(&screen_text), &mut self.limit_acked);
        self.limit_note = limit_note_after(
            self.limit_note.take(),
            limit_now,
            now,
            old_state == TabState::Busy && self.state == TabState::Done,
            // read before the refinements below can rename this state
        );
        self.last_screen = screen_text;
        // Nothing has been asked of this tab yet, so nothing can have been
        // answered. A program's startup moves the screen and then stops, which
        // the screen alone reads as the end of a turn: a shell that had only
        // printed its prompt was shown as "done", the same as one that had just
        // finished a job somebody gave it. Until something is said here it is
        // waiting -- unless the program itself, or a script, said otherwise
        if self.state == TabState::Done
            && !self.spoke.load(Ordering::Relaxed)
            && self.detector.hook_word().is_none()
        {
            self.state = TabState::Wait;
        }
        // A model bridge is working with nothing on screen to show for it: the
        // request is in flight over HTTP and not a pixel moves until the reply
        // lands. The detector only ever watches the screen, so it read that
        // silence as DONE, on_done fired on a turn that had not happened, and
        // an orchestrator waiting for a statement found none -- and asked
        // again, and again. The pane itself knows whether it is waiting; the
        // detector is told rather than left to guess.
        if self.is_generating() {
            self.state = TabState::Busy;
        }
        // A question the AI asked without stopping: it goes on working, and
        // a person is wanted all the same -- what a person needs to hear
        if self.state == TabState::Busy && self.asks_open() {
            self.state = TabState::Question;
        }
        // Two things the screen cannot say, applied once the screen has had
        // its say. Both only ever refine a resting state: a tab that is
        // working, or that has a person to answer, is already saying the more
        // urgent thing and must not be talked over
        // A CLI is still starting its own processes for a moment after it is
        // launched -- a `.cmd` shim, then `node`, then the program itself --
        // and the quietest moment of that is not its resting size. Learned
        // then, the program itself was counted as background work for the rest
        // of the session (measured with Codex, whose `codex.exe` comes up
        // under `node` after the first quiet tick). So nothing is learned or
        // claimed until it has had the time to come up
        const STARTING: std::time::Duration = std::time::Duration::from_secs(10);
        let busy = self.state == TabState::Busy || self.created.elapsed() < STARTING;
        let population = self.job_population(busy);
        // A terminal this PC's resident process holds may have been at rest
        // under an app before this one, which learned what its program is on
        // its own and left that with the resident process: started again with
        // work running behind the prompt, this app would learn that work as
        // the program's own and never see it (local-keeper plan)
        let held = self.far_term.as_ref().filter(|t| t.here()).cloned();
        if self.job_rest.is_none() {
            self.job_rest = held.as_ref().and_then(|t| t.rest());
        }
        let (counted, rest) = crate::detect::background_now(population, busy, self.job_rest);
        self.job_rest = rest;
        if let (Some(t), Some(n)) = (held, rest) {
            t.learned_rest(n);
        }
        // An AI that says for itself what it left running is believed over
        // the count of its tab's processes (`Aside::speaks`). Only while it is
        // the one in the tab: the shell it hands back to, in a tab it was
        // started by hand in, is counted again
        let background = counted && !(self.aside.speaks() && self.detector.profile_name() != crate::profile::GENERIC);
        // What the CLI itself says is running beside it: its helpers, which
        // no count of processes can see. Pressing Esc ends the turn and not
        // the helpers, so nothing about how the turn ended takes these away
        let aside = self.aside.running(Instant::now());
        if matches!(self.state, TabState::Done | TabState::Wait) {
            // Order is which one a person needs to hear. A turn that ended
            // against the limit produced no answer and no amount of waiting on
            // this tab will change that, so it outranks work still running
            // The record names a usage limit where the screen has no line for
            // it (Codex says it in the kind of the error it files)
            if self.limit_note.is_some() || (self.turn_look.failed.is_some() && self.turn_look.kind == crate::reader::FailKind::Limit) {
                self.state = TabState::Limit;
            } else if self.turn_look.failed.is_some() {
                // The turn ended in an error the CLI gave up on, and it says
                // so only in its record: Codex calls no hook for it, and its
                // screen reads like any other end. Saying it again is what
                // gets an answer, and that outranks work still running
                self.state = TabState::Failed;
            } else if background || aside {
                self.state = TabState::Background;
                // Which of the two is holding it, once as it starts to: the
                // one question worth answering when a dot stays on too long
                if old_state != TabState::Background {
                    crate::append_hook_log(&format!(
                        "tab \"{}\" at work behind its prompt: {}",
                        self.title,
                        match (background, aside) {
                            (true, true) => "its processes and what its program says runs beside it",
                            (true, false) => "its processes",
                            _ => "what its program says runs beside it",
                        }
                    ));
                }
            }
        }
        if self.state == TabState::Busy {
            self.spinner_idx = self.spinner_idx.wrapping_add(1);
        }
        if self.detector.working_shown()
            && !self.saw_working.swap(true, Ordering::Relaxed) {
                // Record what evidence led us to see "started working."
                // If it picked up screen decoration by mistake, it shows up here
                crate::append_hook_log(&format!(
                    "working tab? [{}] match: {:?}",
                    self.detector.profile_name(),
                    self.detector.working_matched()
                ));
            }
        self.sample_activity();

        // Response capture (submit-boundary marker scheme):
        // record the scrollback accumulation amount at the moment BUSY
        // starts as the boundary, and on DONE extract only what's after
        // that boundary (past responses never get mixed in)
        if old_state == TabState::Busy && self.state.turn_ended() {
            self.last_response = Some(self.capture_since_marker());
        }
        (old_state, self.state)
    }

    /// What the CLI last said about its usage limit, while it still stands.
    pub fn limit_note(&self) -> Option<&str> {
        self.limit_note.as_ref().map(|(s, _)| s.as_str())
    }

    /// The notice was read; put it away until the CLI says something new.
    pub fn dismiss_limit_note(&mut self) {
        self.limit_acked = self.limit_note.take().map(|(line, _)| line);
    }

    /// Push this tick's output volume onto the history.
    /// Raw byte counts swing too wildly in magnitude, so collapse them
    /// logarithmically into 0..=7 levels
    /// (enough to distinguish "quiet / trickling / flowing")
    fn sample_activity(&mut self) {
        let total = self.bytes_out.load(Ordering::Relaxed);
        let delta = total.saturating_sub(self.activity_mark);
        self.activity_mark = total;
        let level = match delta {
            0 => 0,
            1..=31 => 1,
            32..=127 => 2,
            128..=511 => 3,
            512..=2047 => 4,
            2048..=8191 => 5,
            8192..=32767 => 6,
            _ => 7,
        };
        self.activity.rotate_left(1);
        self.activity[ACTIVITY_LEN - 1] = level;
    }

    /// This AI's specific confirmation time (if given in the profile)
    pub fn done_confirm_ms(&self) -> Option<u64> {
        self.detector.done_confirm_ms()
    }

    /// The program in this tab saying what it is doing, rather than being
    /// read. `sent_ms` is its clock at the moment it said so; false means it
    /// was older than something already applied and was dropped
    pub fn hook_says(&mut self, state: TabState, sent_ms: u64) -> bool {
        let taken = self.detector.hook_says(state, sent_ms);
        // A turn that ends leaves no question it asked on the side open:
        // the CLI drops the ones nobody answered
        if taken && (state.turn_ended() || state == TabState::Wait) {
            self.open_asks.clear();
            self.early_answers.clear();
        }
        taken
    }

    /// The CLI said a helper of its began (`up`) or ended
    pub fn helper_says(&mut self, id: &str, up: bool) {
        self.aside.helper(id, up, Instant::now());
    }

    /// The CLI said what is still running beside its conversation, all of it
    pub fn running_says(&mut self, running: &crate::agenthook::Running) {
        self.aside.replace(running, Instant::now());
    }

    /// Whether work the AI started goes on behind its prompt, by its own
    /// word (a helper, a command it left running) or by its tab's processes
    /// once its turn is over. What it says while that runs is not all it
    /// will say
    pub fn works_on(&self) -> bool {
        self.state == TabState::Background || self.aside.any(Instant::now())
    }

    /// When the AI's CLI last said what still runs beside its conversation,
    /// all of it -- as its turn ends, by the hook that ends it. `None` for a
    /// CLI that never says (`Aside::speaks`)
    pub fn running_listed_at(&self) -> Option<Instant> {
        self.aside.listed_at()
    }

    /// Whether helpers of the AI's are out, by its own word: work that says
    /// when it is back, unlike a command left running
    pub fn helpers_out(&self) -> bool {
        self.aside.helping(Instant::now())
    }

    /// Whether a conversation that says it is running in this tab is the
    /// tab's own, and is taken as the one it is running.
    ///
    /// An AI at work runs programs, and some of them are AIs: `claude -p`,
    /// `codex exec`. They inherit the tab's surroundings and so its hooks,
    /// and report as the tab: taken for its own, the tab was put down as
    /// finished when the program it ran finished, and the conversation it
    /// would be taken up in again after a restart was that program's, and
    /// the reader (📖) showed that program's conversation. What gives them
    /// away: a conversation other than the tab's --
    ///
    /// - begun afresh or taken up again while the tab's own is in the middle
    ///   of a turn: a person cannot start one in a tab whose AI is at work;
    /// - begun by a program starting up (`started`) while the tab's own
    ///   still has work going on beside it -- a helper of its, a command it
    ///   left running -- with its turn over. That work runs programs too
    ///   (a helper running tests that call `claude -p`), and a person cannot
    ///   start a program in a tab whose own is still running. A person
    ///   clearing the conversation, or taking up another, in the program
    ///   that is running is not a start, and is the tab's.
    ///
    /// Remembered by this tab alone, and only while the app runs: the same
    /// conversation taken up later by a person, in another tab, is that
    /// tab's, and a list kept for the whole machine would have dropped
    /// everything it said there
    pub fn hears_session(&mut self, id: &str, fresh: bool, started: bool) -> bool {
        if self.nested.iter().any(|n| n == id) {
            return false;
        }
        if self.another_mid_turn(id) || (started && self.another_beside_work(id)) {
            if self.nested.len() >= NESTED_MOST {
                self.nested.remove(0);
            }
            self.nested.push(id.to_string());
            return false;
        }
        if fresh {
            self.open_asks.clear();
        }
        true
    }

    /// Whether what a conversation says is the tab's to act on: anything
    /// but a conversation its AI ran inside it (`hears_session`). A report
    /// that does not say which conversation it is of is the tab's
    ///
    /// Hooks are programs of their own, told not to wait for each other: a
    /// run's end can be heard before its start. So a conversation other than
    /// the tab's, heard while the tab's own is in the middle of a turn or
    /// has work going on beside it, is not the tab's whether or not its
    /// start was heard
    pub fn hears_from(&self, conversation: Option<&str>) -> bool {
        conversation.is_none_or(|c| {
            !self.nested.iter().any(|n| n == c) && !self.another_mid_turn(c) && !self.another_beside_work(c)
        })
    }

    /// A person asked something in `conversation` (`report_prompt`): when
    /// that is not the one the tab has written down and it is heard as the
    /// tab's own (`hears_from`), it is the one the tab runs. Only a person
    /// asks while nothing of the tab's AI is at work, so this puts right a
    /// tab that took a program its AI ran for its own -- one that did so
    /// before it could tell, or a conversation written down from the CLI's
    /// records that was not this one. Whether it was put right
    pub fn asked_in(&mut self, conversation: Option<&str>) -> bool {
        let Some(c) = conversation.filter(|c| !c.is_empty()) else { return false };
        if self.session.as_ref().is_some_and(|s| s.id == c) || !self.hears_from(Some(c)) {
            return false;
        }
        self.session = Some(Session { id: c.to_string(), source: SessionSource::Hook });
        true
    }

    /// Whether `conversation` is the one the tab's hook said it runs: what
    /// a turn's end is asked for a line of. Any other -- a run inside it, a
    /// side thread whose start was not heard yet -- is not, whatever the
    /// tab is doing. Not known (no conversation said, or none heard of the
    /// tab): it is
    pub fn is_its_conversation(&self, conversation: Option<&str>) -> bool {
        match (conversation, self.session.as_ref().filter(|s| s.known())) {
            (Some(c), Some(s)) => s.id == c,
            _ => true,
        }
    }

    /// Whether `id` is another conversation than the one the tab's hook
    /// said it runs, heard while a turn of that one is running: at work, or
    /// waiting on a person's answer to something it asked in the middle of
    /// it -- a run it started may come up while it waits. Only against a
    /// conversation its hook named or this app launched it with: one worked
    /// out from the CLI's records may be out of date, and would shut the
    /// real one out
    fn another_mid_turn(&self, id: &str) -> bool {
        self.another_than_its(id) && matches!(self.hook_word(), Some(TabState::Busy | TabState::Question))
    }

    /// The same, heard while the tab's own conversation has work going on
    /// beside it by its CLI's own word (`Aside`): a helper, a command it
    /// left running. Its turn may be over; that work runs on, and runs
    /// programs
    fn another_beside_work(&self, id: &str) -> bool {
        self.another_than_its(id) && self.aside.any(Instant::now())
    }

    fn another_than_its(&self, id: &str) -> bool {
        self.session.as_ref().is_some_and(|s| s.known() && s.id != id)
    }

    /// The tab's AI asked the person `count` questions in the call `call`,
    /// and went on working
    /// `sent_ms` is when the hook said it (0: not said)
    pub fn asked_aside(&mut self, call: &str, count: usize, sent_ms: u64) {
        // Said no later than a message that left the questions behind: the
        // message is taken to have come after it, either way they arrive
        if call.is_empty() || count == 0 || (sent_ms != 0 && sent_ms <= self.left_behind_ms) {
            return;
        }
        self.open_asks.retain(|(c, _, _)| c != call);
        if self.open_asks.len() >= OPEN_ASKS_MOST {
            self.open_asks.remove(0);
        }
        // Less what was answered before the question was heard
        let left: Vec<usize> = (0..count.min(64)).filter(|n| !self.early_answers.iter().any(|(c, a)| c == call && a == n)).collect();
        self.early_answers.retain(|(c, _)| c != call);
        if !left.is_empty() {
            self.open_asks.push((call.to_string(), left, sent_ms));
        }
    }

    /// What a person sent the tab's AI, as its hook says it was sent: the
    /// answers to questions it asked without stopping (`agenthook::answers_in`),
    /// or a message of its own -- which leaves no question waiting, the way
    /// the CLI itself drops them, and is what the tab was asked
    /// `sent_ms` is when the hook said it (0: not said)
    pub fn heard_prompt(&mut self, text: &str, sent_ms: u64) {
        match crate::agenthook::answers_in(text) {
            Some(answers) => {
                for (call, at) in answers {
                    match self.open_asks.iter_mut().find(|(c, _, _)| *c == call) {
                        Some((_, left, _)) => left.retain(|n| *n != at),
                        // Its question not heard yet: kept for when it is
                        None => {
                            if self.early_answers.len() >= OPEN_ASKS_MOST * 4 {
                                self.early_answers.remove(0);
                            }
                            self.early_answers.push((call, at));
                        }
                    }
                }
                self.open_asks.retain(|(_, left, _)| !left.is_empty());
            }
            // A message of the person's leaves behind what was asked before
            // it, not what was asked after it (heard before it, the hooks
            // being told not to wait for each other)
            None => {
                self.open_asks.retain(|(_, _, asked)| sent_ms != 0 && *asked != 0 && *asked > sent_ms);
                self.left_behind_ms = self.left_behind_ms.max(sent_ms);
                self.heard_from_program(text);
            }
        }
    }

    /// Whether a question the AI asked without stopping is waiting for a person
    pub fn asks_open(&self) -> bool {
        !self.open_asks.is_empty()
    }

    /// What this tab has to take from one report of its CLI's hook, beyond the
    /// conversation's id and its prompt: its state, and what runs beside it.
    /// The one place both roads a report comes by -- the pipe from a program
    /// here, the terminal from one on another machine -- hand it over, so the
    /// two cannot come to read the same report differently
    pub fn take_report(&mut self, report: &crate::agenthook::Report, sent_ms: u64) -> bool {
        if !self.hears_from(report.from.as_deref()) {
            return true;
        }
        if let Some((call, count)) = &report.asked {
            self.asked_aside(call, *count, sent_ms);
        }
        if let Some((id, up)) = &report.helper {
            self.helper_says(id, *up);
        }
        if let Some(running) = &report.running {
            self.running_says(running);
        }
        match report.state.as_deref().and_then(TabState::from_label) {
            Some(known) => self.hook_says(known, sent_ms),
            None => true,
        }
    }

    /// The question on screen, as the dialog asks it (see
    /// `detect::question_region`)
    pub fn question_matched(&self) -> Option<&str> {
        self.detector.question_matched()
    }

    /// When the program's hook said it is asking a person, while that
    /// stands (see `Detector::hook_question_at`)
    pub fn hook_question_at(&self) -> Option<u64> {
        self.detector.hook_question_at()
    }

    /// What the program last said about itself, while it still stands
    pub fn hook_word(&self) -> Option<TabState> {
        self.detector.hook_word()
    }

    /// Recent output volume (oldest → newest, each 0..=7)
    pub fn activity(&self) -> &[u8] {
        &self.activity
    }

    /// How long the meaningful screen contents have been unchanged, in ms
    /// (post-resize redraws excluded, same as the activity timer). Unlike the
    /// BUSY verdict this reads the raw screen, so a program that parks a static
    /// status footer on screen (e.g. Claude Code's "✳ Crunched for 15s") can't
    /// masquerade as still working. `now_ms` must come from the same clock as
    /// `Tab::tick` (the launch `Instant`'s elapsed millis).
    pub fn ms_since_change(&self, now_ms: u64) -> u64 {
        now_ms.saturating_sub(self.last_change_ms)
    }

    /// Why this tab reads as it does, in words for the log: each of the
    /// signals the verdict is made from, as it stood at the last tick. Asked
    /// when a tab has read as busy for a long time, so the next time one is
    /// held busy all night there is something to read off (2026-09-30: an AI
    /// tab read as busy from 00:58 to 09:26 left no trace of why)
    pub fn why_busy(&self, now_ms: u64) -> String {
        let mut why = Vec::new();
        if let Some(line) = self.detector.working_matched() {
            why.push(format!("working on screen {line:?}"));
        }
        if self.detector.title_busy() {
            let title = self.window_title.lock().map(|t| t.clone()).unwrap_or_default();
            why.push(format!("busy mark in title {title:?}"));
        }
        if let Some(word) = self.hook_word() {
            why.push(format!("the program said {}", word.label()));
        }
        if self.detector.record_busy() {
            why.push("its record says a turn began and has not ended".to_string());
        }
        why.push(format!("screen last changed {}s ago", self.ms_since_change(now_ms) / 1000));
        why.join("; ")
    }

    /// Why this tab reads as at work behind its prompt, in words for the log:
    /// the processes of its job counted as work, by name, against how many
    /// it holds at rest, and what its program says runs beside it. A command
    /// asked of a terminal was answered only ten minutes after it ended, and
    /// nothing said what had held it (2026-10-20)
    pub fn why_behind(&self, now_ms: u64) -> String {
        let mut why = Vec::new();
        let (all, pids) = self.job_pids();
        // Counted as work: what is not this app or a console host, as last
        // looked at (`job_population`)
        let work: Vec<String> = pids
            .iter()
            .filter(|pid| self.job_ours.get(pid) == Some(&false))
            .map(|&pid| match crate::guest::image_of(pid) {
                Some(image) => format!("{} ({pid})", image.rsplit(['\\', '/']).next().unwrap_or(&image)),
                None => format!("{pid}, gone"),
            })
            .collect();
        why.push(format!(
            "{} processes in its job, {} counted as work, {} at rest: {}",
            all.map_or("unknown".to_string(), |n| n.to_string()),
            work.len(),
            self.job_rest.map_or("not learned".to_string(), |n| n.to_string()),
            if work.is_empty() { "none".to_string() } else { work.join(", ") }
        ));
        if self.far_term.as_ref().is_some_and(|t| t.here()) {
            why.push("its processes as this PC's resident process last said them".to_string());
        }
        if self.aside.any(Instant::now()) {
            why.push("its program says something it started runs beside it".to_string());
        }
        why.push(format!("screen last changed {}s ago", self.ms_since_change(now_ms) / 1000));
        why.join("; ")
    }

    /// Whether the child process has output anything (a proxy for whether it started up and is moving)
    pub fn had_output(&self) -> bool {
        self.output_count() > 0
    }

    /// Whether this tab is a model bridge (API)
    pub fn is_model(&self) -> bool {
        self.model.is_some()
    }

    /// Notice an AI somebody started by hand in a tab that was opened as a
    /// shell, and let go of it again when it ends.
    ///
    /// What changes hands is the detector and the mark on the tab: how this
    /// screen is read, what the emergency stop presses, which CLI's usage is
    /// worth showing. What does not change hands is anything a fence is built
    /// on -- `is_ai`, and the arguments a restart is built from, both answer
    /// from the command this tab was started with. A tab can say anything
    /// about itself; what it may do is not its own to say.
    ///
    /// Only ever on a tab that is not already an AI. A tab started as one has
    /// nothing to notice, and a CLI that shells out to another CLI must not
    /// rename the tab out from under the conversation that is running in it.
    fn watch_for_a_guest(&mut self) {
        if self.is_model() || self.own != crate::profile::GENERIC {
            return;
        }
        let (active, pids) = self.job_pids();
        let title = match self.window_title.lock() {
            Ok(t) => t.clone(),
            Err(_) => return,
        };
        if !self.guest.due(active, &title) {
            return;
        }
        if !self.guest.settle(active, &title, &pids) {
            return;
        }
        // A new profile means a new detector: the one that was reading this
        // screen was reading it as a shell, and its judgment about a shell is
        // not a starting point for judging an AI
        self.detector = Detector::new(match self.guest.who() {
            Some(name) => crate::profile::load_by_name(name),
            None => Self::resolve_profile(&self.argv, &self.profile_spec),
        });
        crate::append_hook_log(&format!(
            "tab \"{}\" is now read as [{}]",
            self.title,
            self.detector.profile_name()
        ));
    }

    /// The AI running in here that nobody told this app about, by command
    /// name. `None` on a tab that is what it was started as
    pub fn guest(&self) -> Option<&str> {
        self.guest.who()
    }

    /// Whether an AI is what is running here: a model this app talks to over
    /// an API, or a CLI one of the profiles recognises.
    ///
    /// Used to decide, at the external API's door, whether a call arriving
    /// with this tab's key is a person's or an AI's. It is as good as the
    /// profile that matched the command -- an AI started by hand inside a
    /// plain shell tab inherits that tab's key and counts as the person. That
    /// AI has a shell, which is a wider door than this one, so the answer is
    /// the honest one rather than a guess dressed up as a boundary
    pub fn is_ai(&self) -> bool {
        self.is_model() || self.own != crate::profile::GENERIC
    }

    /// Whether this tab's program was started without asking first (see
    /// [`runs_without_asking`])
    pub fn runs_without_asking(&self) -> bool {
        runs_without_asking(&self.argv)
    }

    /// Whether a chat reply is being generated right now (for the UI spinner).
    pub fn is_generating(&self) -> bool {
        self.model_busy.load(Ordering::Relaxed)
    }

    /// Stop what is running in this tab, the way its own program is stopped.
    ///
    /// A CLI gets the key its profile names -- Esc for Claude Code, Codex and
    /// Gemini, Ctrl+C for Aider -- and only while a turn is running or a
    /// question is waiting. At an idle prompt the same key is a different act
    /// (a second Ctrl+C quits Aider; Esc at Codex's composer clears it), and a
    /// stop must never turn into a quit or an edit. A model bridge has no key
    /// to press; its turn is ended by disowning the answer on its way in.
    ///
    /// This is the half of the emergency stop the person can see: halting the
    /// automation stops the next hand-over, but the AI in the middle of a
    /// turn goes on until something tells it not to, and a stop that leaves
    /// Claude working is a stop that did not happen. Says whether anything
    /// was done, so the notice can name the tabs it reached
    pub fn interrupt(&self) -> bool {
        if self.is_model() {
            if !self.model_busy.load(Ordering::Relaxed) {
                return false;
            }
            self.model_turn.fetch_add(1, Ordering::Relaxed);
            self.model_busy.store(false, Ordering::Relaxed);
            Self::inject_into(
                &self.parser,
                &self.bytes_out,
                &format!(
                    "\r\n\x1b[33m■ {}\x1b[0m\r\n",
                    crate::i18n::t("agent.model.interrupted")
                ),
            );
            return true;
        }
        if !matches!(self.state, TabState::Busy | TabState::Question) {
            return false;
        }
        let keys = self.detector.interrupt();
        if keys.is_empty() {
            return false;
        }
        self.write_bytes(keys).is_ok()
    }

    /// A model tab's latest reply, verbatim (None for a CLI tab, or before the
    /// first reply). Cloned so a hook reads the exact text rather than the
    /// line-wrapped screen copy.
    pub fn model_reply(&self) -> Option<String> {
        self.last_model_reply
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Write straight onto this tab's screen, as if the peer had printed it.
    ///
    /// The one way anything reaches a screen without going through the peer:
    /// the model bridge's own turn markers and replies, and `shikisha.note`.
    /// The byte counter is bumped along with the parser so detection sees the
    /// same activity it would see from real output -- a screen that changed
    /// while the activity meter stayed flat reads as a ghost.
    fn inject_into(parser: &SharedParser, counter: &Arc<AtomicU64>, s: &str) {
        let bytes = s.as_bytes();
        counter.fetch_add(bytes.len() as u64, Ordering::Relaxed);
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            parser
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .process(bytes);
        }));
    }

    /// Put a note on this tab's screen. Nothing is sent anywhere and nobody is
    /// asked to answer -- it is a message for the person watching.
    ///
    /// A model bridge is stateless, so it cannot be briefed at startup the way
    /// a CLI can: prompt it and it answers immediately, before any topic
    /// exists. Left at that it sat there blank, and a discussion's participants
    /// were invisible until their turn came round. Telling the screen is not
    /// the same act as telling the peer, so it is its own primitive.
    pub fn note(&self, text: &str) {
        let body = text.trim_end().replace('\n', "\r\n");
        Self::inject_into(
            &self.parser,
            &self.bytes_out,
            &format!("\r\n\x1b[2m{body}\x1b[0m\r\n"),
        );
    }

    /// A human line typed into the chat box. Echoes the line with a
    /// Claude-style prompt marker, then the model replies.
    pub fn chat_send(&self, user_text: String) {
        self.model_turn(user_text, None);
    }

    /// Words another tab sent (`send_to_tab`, and so `ask_tab`), by the id of
    /// the tab they came from. The same turn a person's line takes: shown on
    /// the screen with who sent it, and part of the one conversation this tab
    /// keeps -- so a second round remembers the first, and a person talking to
    /// the model afterwards is talking to one that knows what it was asked
    pub fn model_send(&self, text: String, from: Option<String>) {
        self.model_turn(text, from);
    }

    /// One model turn: the incoming line shown as a prompt (with who sent it,
    /// when it came from another tab), the turn marked so BUSY→DONE→on_done
    /// fires, and the reply stashed verbatim for whatever is orchestrating this
    /// pane. The whole conversation is replayed each time: the bridge keeps no
    /// state of its own
    fn model_turn(&self, incoming: String, from: Option<String>) {
        let Some(conn) = self.model.clone() else { return };
        let text = incoming.trim().to_string();
        if text.is_empty() {
            return;
        }
        let parser = Arc::clone(&self.parser);
        let counter = Arc::clone(&self.bytes_out);
        let busy = Arc::clone(&self.model_busy);
        let history = Arc::clone(&self.chat_history);
        let last_reply = Arc::clone(&self.last_model_reply);
        let turn = Arc::clone(&self.model_turn);
        let this_turn = turn.load(Ordering::Relaxed);
        busy.store(true, Ordering::Relaxed);
        // Start the turn with no stashed reply, so if this turn errors out the
        // orchestrator won't re-extract and re-run the *previous* turn's ```lua.
        *last_reply.lock().unwrap_or_else(|e| e.into_inner()) = None;
        history
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push((true, text.clone()));
        // Every model turn is marked, so detection sees BUSY→DONE and fires
        // on_done -- a person's line too: a hook may be waiting on the answer
        // to it. With no hook attached, firing on_done reaches nobody and
        // costs nothing, which is the right price for not having to know in
        // advance who is listening.
        self.mark_turn_start();
        std::thread::spawn(move || {
            let inject = |s: &str| Self::inject_into(&parser, &counter, s);
            // The line, with a Claude-style prompt marker and, when another
            // tab sent it, that tab's id. The "generating" state is shown by
            // the HTML thinking bubble (driven by model_busy), not a text line.
            inject(&asked_line(&text, from.as_deref()));
            // Replay the whole history (the bridge keeps no state of its own).
            let msgs = {
                let h = history.lock().unwrap_or_else(|e| e.into_inner());
                let mut msgs = Vec::new();
                let mut system = crate::i18n::t("agent.model.chat_system");
                // In English, as every instruction to a model is; what it
                // writes for the person is in the language of the screen
                system.push_str("\n\n");
                system.push_str(&crate::i18n::tp("agent.model.language", &[("language", &crate::i18n::t("lang.self"))]));
                msgs.push(serde_json::json!({"role": "system", "content": system}));
                for (is_user, content) in h.iter() {
                    msgs.push(serde_json::json!({
                        "role": if *is_user { "user" } else { "assistant" },
                        "content": content,
                    }));
                }
                msgs
            };
            let answer = crate::bridge::talk(&conn, &msgs, None);
            // Interrupted while the call was out: the turn is over already,
            // and this answer belongs to nobody
            if turn.load(Ordering::Relaxed) != this_turn {
                return;
            }
            match answer {
                Ok(reply) => {
                    history
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .push((false, reply.clone()));
                    // Stash the verbatim reply BEFORE injecting, so it's ready
                    // by the time DONE fires and on_done reads tab.reply.
                    *last_reply.lock().unwrap_or_else(|e| e.into_inner()) = Some(reply.clone());
                    inject(&format!("{}\r\n", reply.replace('\n', "\r\n")));
                }
                Err(e) => inject(&format!(
                    "\r\n\x1b[31m{}\x1b[0m\r\n",
                    crate::i18n::tp("agent.model.error", &[("e", &e.to_string())])
                )),
            }
            busy.store(false, Ordering::Relaxed);
        });
    }

    /// Mark the start of the model's turn (the same record as a submit in
    /// write_bytes).
    /// This puts detection into "waiting for response," so a DONE on the
    /// injected response fires on_done.
    /// Without this, DONE gets ignored with prompted=false and the discussion never proceeds
    fn mark_turn_start(&self) {
        self.prompted.store(true, Ordering::Relaxed);
        // A turn was asked for, so the quiet after it is an answer
        self.spoke.store(true, Ordering::Relaxed);
        self.submitted_output
            .store(self.output_count(), Ordering::Relaxed);
        self.response_marker
            .store(self.line_position() as u64 + 1, Ordering::Relaxed);
        self.submitted_screen
            .store(self.screen_fingerprint(), Ordering::Relaxed);
        self.saw_working.store(false, Ordering::Relaxed);
        self.submit_tick_ms.store(u64::MAX, Ordering::Relaxed);
        self.resized_while_waiting.store(false, Ordering::Relaxed);
        *self.submitted_rows.lock().unwrap() = self.visible_rows();
    }

    /// Cumulative bytes read from the PTY. Used to check for activity since a given point in time
    pub fn output_count(&self) -> u64 {
        self.bytes_out.load(Ordering::Relaxed)
    }

    /// Elapsed milliseconds since this session was created
    pub fn age_ms(&self) -> u64 {
        self.created.elapsed().as_millis() as u64
    }

    /// Whether it's OK to send automation (on_start) right after startup.
    ///
    /// An AI CLI doesn't accept input until it launches and finishes drawing
    /// the input box. We treat "output appeared and the screen settled" as
    /// "ready." A timeout is also set for programs that never output anything.
    ///
    /// Settling is asked of the screen itself, not inferred from the state.
    /// "Not BUSY" reads as settled only once the state machine has actually
    /// seen the boot output; on the very first ticks of a tab's life it still
    /// holds its birth value, and taking that for calm sent the persona into a
    /// CLI that was mid-launch. `now_ms` comes from the same clock `tick` uses.
    /// Whether this tab's terminal is open: always, but for one on a MicroVM
    /// still waiting to be looked at, or found asleep
    pub fn far_open(&self) -> bool {
        self.far_live.as_ref().is_none_or(|l| l.load(Ordering::SeqCst))
    }

    pub fn ready_for_startup_hook(&self, now_ms: u64) -> bool {
        const GIVE_UP_MS: u64 = 15_000;
        /// How long the screen must hold still before we call the launch finished
        const SETTLE_MS: u64 = 700;
        // A terminal on a MicroVM not opened yet is not ready, however long it
        // has waited: what it shows is this app's line, and typing into it
        // would start its machine, which is what waiting to be looked at saves
        if !self.far_open() {
            return false;
        }
        if self.far_live.is_none() && self.age_ms() > GIVE_UP_MS {
            return true;
        }
        self.had_output()
            // A CLI standing at its own onboarding question (trust this
            // directory? sign in?) is holding still, but it is holding still
            // waiting for a person. Pasting a briefing into it answers the
            // question with the briefing.
            && !matches!(self.state, TabState::Busy | TabState::Question)
            && self.ms_since_change(now_ms) >= SETTLE_MS
    }

    /// An estimate of the number of rows written so far.
    ///
    /// Counting only rows that scrolled off would stay at 0 the whole time
    /// content still fits on screen, leaving no way to tell "where writing
    /// started." Add the on-screen cursor position so the value keeps
    /// increasing as output progresses
    pub fn line_position(&self) -> usize {
        let mut p = self.parser.lock().unwrap_or_else(|e| e.into_inner());
        let saved = p.screen().scrollback();
        p.screen_mut().set_scrollback(usize::MAX / 2);
        let scrolled = p.screen().scrollback();
        p.screen_mut().set_scrollback(saved);
        let (row, _) = p.screen().cursor_position();
        scrolled + row as usize
    }

    /// Turn new output since the marker into text
    /// An entry point for tests to peek directly at the extraction
    #[cfg(test)]
    pub fn capture_for_probe(&self) -> String {
        self.capture_since_marker()
    }

    /// The current visible screen, row by row from the top
    fn visible_rows(&self) -> Vec<String> {
        let p = self.parser.lock().unwrap_or_else(|e| e.into_inner());
        let screen = p.screen();
        let (rows, cols) = screen.size();
        screen.rows(0, cols).take(rows as usize).collect()
    }

    /// Return the range of rows that changed since execution (row numbers from the top, lo..hi).
    ///
    /// What's compared is the screen captured by hand at the moment of
    /// execution, so nothing is hardcoded on wording. It works unchanged
    /// even if the CLI changes its appearance, whether in Japanese or English.
    /// The top edge strips the startup banner, the bottom edge strips the input box frame.
    ///
    /// Working inward from each edge, stop at the first mismatch. The middle
    /// is never touched, so even if a row identical to a pre-execution row
    /// happens to appear inside the answer, no hole opens up
    pub fn changed_span(before: &[String], now: &[String]) -> (usize, usize) {
        let same = |a: &String, b: &String| a.trim_end() == b.trim_end();
        let head = now.iter().zip(before).take_while(|(a, b)| same(a, b)).count();
        if head >= now.len() {
            // Not a single thing changed = the answer hasn't arrived
            return (0, 0);
        }
        // If the row counts differ, the bottom edges no longer correspond, so decide from the top edge alone in that case
        let tail = if before.len() == now.len() {
            now.iter()
                .rev()
                .zip(before.iter().rev())
                .take_while(|(a, b)| same(a, b))
                .count()
        } else {
            0
        };
        (head, now.len().saturating_sub(tail).max(head))
    }

    /// How many rows at the bottom edge form a "pinned frame" that hasn't
    /// moved since the moment of execution.
    ///
    /// Anything below the cursor is known to be frame by position alone.
    /// What's inside that is compared against the pre-execution screen. The
    /// input box itself (the cursor row) always mismatches because its
    /// content is cleared by execution, but that's not the answer, so it must not halt the scan.
    ///
    /// Codex shows a placeholder example on the cursor row ("Implement
    /// {feature}"). Even for a peer that scrolls, the frame stays pinned, so the same logic strips it out
    fn pinned_rows(&self, rows: u16, cols: u16, cursor_row: u16, floor: usize) -> usize {
        let keep = (rows as usize).saturating_sub(floor);
        let mut now: Vec<String> = {
            let p = self.parser.lock().unwrap_or_else(|e| e.into_inner());
            p.screen().rows(0, cols).take(keep).collect()
        };
        let mut before = self.submitted_rows.lock().unwrap().clone();
        before.truncate(keep);
        if let (Some(a), Some(b)) = (
            now.get_mut(cursor_row as usize),
            before.get(cursor_row as usize),
        ) {
            *a = b.clone();
        }
        let (_, end) = Self::changed_span(&before, &now);
        // end = the bottom edge of the changed rows. Below that is the pinned frame
        (rows as usize).saturating_sub(end).max(floor)
    }

    fn capture_since_marker(&self) -> String {
        let p = self.parser.lock().unwrap_or_else(|e| e.into_inner());
        let (rows, cols) = p.screen().size();
        // The cursor sits inside the input box. Below it is frame, not the
        // answer. That's where hint rows (e.g. "Use /skills to list
        // available skills") and status rows (e.g. "gpt-5.5 medium
        // D:\\Test") live
        let (cursor_row, _) = p.screen().cursor_position();
        if p.screen().alternate_screen() {
            // A full-screen TUI doesn't scroll, so fall back to a snapshot
            // of the visible screen.
            // However, anything that was already on screen before execution (e.g. the startup banner) is not the answer
            let (floor, _) = capture_range(rows, cursor_row, 0);
            let keep = (rows as usize).saturating_sub(floor);
            let now: Vec<String> = p.screen().rows(0, cols).take(keep).collect();
            let mut before = self.submitted_rows.lock().unwrap().clone();
            before.truncate(keep);
            // The top edge strips out what was already on screen before execution (the startup banner)
            let (start, _) = Self::changed_span(&before, &now);
            drop(p);
            let lo = self.pinned_rows(rows, cols, cursor_row, floor);
            let hi = (rows as usize).saturating_sub(1).saturating_sub(start);
            if lo > hi {
                return String::new();
            }
            let mut p = self.parser.lock().unwrap_or_else(|e| e.into_inner());
            let text = extract_text(&mut p, lo, hi, cols);
            return text.trim_end().to_string();
        }
        drop(p);

        // Take only the rows written since execution.
        // Adding the screen height here would always mix in a full screen's
        // worth (startup banner, input box), handing back frame instead of the answer
        let stored = self.response_marker.load(Ordering::Relaxed);
        let since = if stored == u64::MAX {
            rows.saturating_sub(1) as usize
        } else {
            self.line_position().saturating_sub(stored as usize)
        };
        let (floor, hi) = capture_range(rows, cursor_row, since);
        // The bottom-edge frame stays pinned even after scrolling
        let lo = self.pinned_rows(rows, cols, cursor_row, floor);
        if lo > hi {
            return String::new();
        }
        let mut p = self.parser.lock().unwrap_or_else(|e| e.into_inner());
        let text = extract_text(&mut p, lo, hi, cols);
        text.trim_end().to_string()
    }
}



#[cfg(test)]
mod real_codex_probe {
    use super::{Tab, TabOptions};
    use std::io::Write as _;
    use std::time::{Duration, Instant};

    /// Paste into a real Codex and execute, writing out everything that happens.
    ///
    ///   cargo test probe_real_codex -- --ignored --nocapture
    ///
    /// Substituting a fake would only confirm "the behavior we assume,"
    /// so observe it on the real thing
    #[test]
    #[ignore]
    fn probe_real_codex() {
        let dir = std::env::temp_dir().join("shikisha-codex-probe");
        let _ = std::fs::create_dir_all(&dir);
        let out_path = dir.join("probe.txt");
        let mut log = std::fs::File::create(&out_path).unwrap();

        let argv = vec!["codex".to_string()];
        let opts = TabOptions {
            cwd: Some(dir.clone()),
            ..TabOptions::default()
        };
        let mut t = Tab::spawn("codex".into(), &argv, Some("codex".into()), 30, 100, opts).unwrap();
        let start = Instant::now();

        let snap = |t: &mut Tab, log: &mut std::fs::File, phase: &str| {
            let (old, new) = t.tick(start);
            let screen = super::visible_text(t.parser.lock().unwrap_or_else(|e| e.into_inner()).screen());
            let tail: Vec<&str> = screen
                .lines()
                .filter(|l| !l.trim().is_empty())
                .rev()
                .take(6)
                .collect();
            let _ = writeln!(
                log,
                "[{:>6}ms] {phase} state={}->{} prompted={} saw_working={} matched={:?} answered={} output={}\n    screen tail: {:?}",
                start.elapsed().as_millis(),
                old.label(),
                new.label(),
                t.was_prompted(),
                t.saw_working_flag(),
                t.detector.working_matched(),
                t.answered_since_submit(),
                t.output_count(),
                tail
            );
        };

        // Wait for startup. Answer once the trust prompt appears
        let mut trusted = false;
        for _ in 0..80 {
            std::thread::sleep(Duration::from_millis(200));
            snap(&mut t, &mut log, "starting");
            let screen = super::visible_text(t.parser.lock().unwrap_or_else(|e| e.into_inner()).screen());
            if !trusted && screen.contains("Do you trust") {
                let _ = writeln!(log, "=== answering 1 to the trust prompt ===");
                t.write_bytes(b"1\r").unwrap();
                trusted = true;
            }
            if trusted && screen.contains("Pasted") {
                break;
            }
        }
        // Wait until it settles
        for _ in 0..30 {
            std::thread::sleep(Duration::from_millis(200));
            snap(&mut t, &mut log, "idle");
        }
        let _ = writeln!(log, "=== whole screen while idle ===\n{}",
                         super::visible_text(t.parser.lock().unwrap_or_else(|e| e.into_inner()).screen()));

        // Paste roughly the same length as the user's case
        let body = format!(
            "これはテストです。返事は OK の一言だけにしてください。{}",
            "あ".repeat(1900)
        );
        let bracketed = t.parser.lock().unwrap_or_else(|e| e.into_inner()).screen().bracketed_paste();
        let _ = writeln!(log, "=== paste ({} chars) bracketed_paste={} ===", body.chars().count(), bracketed);
        let mut bytes = Vec::new();
        if bracketed {
            bytes.extend_from_slice(b"\x1b[200~");
            bytes.extend_from_slice(body.as_bytes());
            bytes.extend_from_slice(b"\x1b[201~");
        } else {
            bytes.extend_from_slice(body.as_bytes());
        }
        t.write_bytes(&bytes).unwrap();

        // Wait until the paste ingestion "finishes" (not until it starts)
        let mut last = t.output_count();
        let mut quiet = 0;
        for _ in 0..100 {
            std::thread::sleep(Duration::from_millis(100));
            snap(&mut t, &mut log, "pasted");
            let now = t.output_count();
            if now == last {
                quiet += 1;
                if quiet >= 4 {
                    break;
                }
            } else {
                quiet = 0;
                last = now;
            }
        }
        let _ = writeln!(log, "=== the paste has been taken in (output={}) ===", t.output_count());

        let _ = writeln!(log, "=== run (Enter) ===");
        t.write_bytes(b"\r").unwrap();

        // Follow the situation for a while after execution
        for _ in 0..150 {
            std::thread::sleep(Duration::from_millis(200));
            snap(&mut t, &mut log, "after run");
        }

        let _ = writeln!(log, "=== final screen ===\n{}", super::visible_text(t.parser.lock().unwrap_or_else(|e| e.into_inner()).screen()));
        let _ = writeln!(log, "=== captured reply ===\n{:?}", t.last_response);
        t.kill();
        println!("written to: {}", out_path.display());
    }
}

#[cfg(test)]
mod layout_probe {
    use super::{Tab, TabOptions};
    use std::time::{Duration, Instant};

    /// Write out the shape of the input box right after startup, with row numbers and cursor position.
    ///
    ///   cargo test layout_probe -- --ignored --nocapture
    ///
    /// Confirm on the real thing whether "stripping below the cursor" is
    /// enough, or whether the top edge of the frame remains. Adding
    /// adjustments based on guesswork just leads to another fix that doesn't work
    #[test]
    #[ignore]
    fn probe_real_input_box_layout() {
        for cmd in ["codex", "claude"] {
            println!("\n================ {cmd} ================");
            let tab = match Tab::spawn(
                cmd.to_string(),
                &[cmd.to_string()],
                None,
                24,
                100,
                TabOptions::default(),
            ) {
                Ok(t) => t,
                Err(e) => {
                    println!("could not start: {e}");
                    continue;
                }
            };
            // Wait until the frame finishes drawing (drawing is done once output stops)
            let start = Instant::now();
            let mut last = 0u64;
            let mut quiet = Instant::now();
            while start.elapsed() < Duration::from_secs(40) {
                std::thread::sleep(Duration::from_millis(200));
                let now = tab.output_count();
                if now != last {
                    last = now;
                    quiet = Instant::now();
                } else if last > 0 && quiet.elapsed() > Duration::from_secs(3) {
                    break;
                }
            }

            let p = tab.parser.lock().unwrap_or_else(|e| e.into_inner());
            let screen = p.screen();
            let (rows, cols) = screen.size();
            let (cur_row, cur_col) = screen.cursor_position();
            println!("screen {rows} rows x {cols} cols / cursor row={cur_row} col={cur_col}");
            println!("alternate_screen = {}", screen.alternate_screen());
            println!("below the cursor: {} rows", rows - 1 - cur_row);
            println!("--- all {rows} rows (depth: contents) ---");
            for r in (0..rows).rev() {
                let line = screen.rows(0, cols).nth(r as usize).unwrap_or_default();
                let depth = rows - 1 - r;
                let mark = if r == cur_row { " <== cursor" } else { "" };
                println!("depth {depth:>2} | {}{mark}", line.trim_end());
            }
        }
    }
}

#[cfg(test)]
mod capture_probe {
    use super::{Tab, TabOptions};
    use std::time::{Duration, Instant};

    /// Ask a real one a short question, and write out the extraction result verbatim, character by character.
    ///
    ///   cargo test capture_probe -- --ignored --nocapture
    ///
    /// What we want to know is "where in the range does the answer's body actually start."
    /// If the head is missing by the height of the frame, trimming just the bottom edge isn't enough
    #[test]
    #[ignore]
    fn probe_what_the_capture_actually_grabs() {
        let tab = Tab::spawn(
            "claude".into(),
            &["claude".to_string()],
            None,
            24,
            100,
            TabOptions::default(),
        )
        .expect("started");

        // Wait until the frame finishes drawing
        let quiet_for = |tab: &Tab, ms: u64, cap: u64| {
            let start = Instant::now();
            let mut last = 0u64;
            let mut quiet = Instant::now();
            while start.elapsed() < Duration::from_secs(cap) {
                std::thread::sleep(Duration::from_millis(200));
                let now = tab.output_count();
                if now != last {
                    last = now;
                    quiet = Instant::now();
                } else if last > 0 && quiet.elapsed() > Duration::from_millis(ms) {
                    return true;
                }
            }
            false
        };
        assert!(quiet_for(&tab, 3000, 60), "it does not start");

        // Enter via bracketed paste, then execute once it settles (same order as production)
        let q = "Reply with exactly three lines: AAA then BBB then CCC. Nothing else.";
        tab.write_passthrough(b"\x1b[200~").unwrap();
        tab.write_passthrough(q.as_bytes()).unwrap();
        tab.write_passthrough(b"\x1b[201~").unwrap();
        assert!(quiet_for(&tab, 600, 20), "the paste does not settle");

        println!("=== just before running ===");
        {
            let p = tab.parser.lock().unwrap_or_else(|e| e.into_inner());
            let (rows, _) = p.screen().size();
            let (cur, _) = p.screen().cursor_position();
            println!("rows={rows} cursor_row={cur} below={}", rows - 1 - cur);
        }
        println!("line_position = {}", tab.line_position());

        tab.write_bytes(b"\r").unwrap();
        assert!(quiet_for(&tab, 5000, 120), "no answer comes back");

        println!("=== just after running ===");
        {
            let p = tab.parser.lock().unwrap_or_else(|e| e.into_inner());
            let (rows, _) = p.screen().size();
            let (cur, _) = p.screen().cursor_position();
            println!("rows={rows} cursor_row={cur} below={}", rows - 1 - cur);
        }
        println!("line_position = {}", tab.line_position());

        let got = tab.capture_for_probe();
        println!("\n=== captured ({} lines) ===", got.lines().count());
        for (i, l) in got.lines().enumerate() {
            println!("{i:>2} | {l}");
        }
        println!("=== end ===");
        println!("contains AAA: {}", got.contains("AAA"));
        println!("contains CCC: {}", got.contains("CCC"));
    }
}

#[cfg(test)]
mod nested_conversations {
    use super::{Session, SessionSource, Tab, TabState};

    /// A conversation an AI runs inside its own turn (`claude -p`, `codex
    /// exec`) reports through the tab's hooks; none of it is the tab's
    #[test]
    fn a_conversation_begun_inside_the_tabs_turn_is_not_the_tabs() {
        let mut t = Tab::spawn("otter".into(), &[crate::test_shell()], None, 10, 40, Default::default()).unwrap();
        let now = crate::hooks::epoch_ms();
        t.session = Some(Session { id: "main-conv".into(), source: SessionSource::Hook });
        // Between turns a new conversation is a person's: started over, cleared
        assert!(t.hears_session("person-new", true, false));
        // In the middle of a turn, one begun afresh is a program the AI ran...
        assert!(t.hook_says(TabState::Busy, now));
        assert!(!t.hears_session("nested-conv", true, false), "a program the AI ran was taken for the tab's conversation");
        // ...and nothing it says afterwards is the tab's, even once begun
        assert!(!t.hears_session("nested-conv", false, false));
        assert!(!t.hears_from(Some("nested-conv")));
        let done = crate::agenthook::Report { state: Some("DONE".into()), from: Some("nested-conv".into()), ..Default::default() };
        t.take_report(&done, now + 10);
        assert_eq!(t.hook_word(), Some(TabState::Busy), "the program finishing put the tab down as finished");
        // The tab's own conversation carries on, packed down or not
        assert!(t.hears_session("main-conv", false, false) && t.hears_session("main-conv", true, false));
        assert!(t.hears_from(Some("main-conv")) && t.hears_from(None));
        let own = crate::agenthook::Report { state: Some("DONE".into()), from: Some("main-conv".into()), ..Default::default() };
        t.take_report(&own, now + 20);
        assert_eq!(t.hook_word(), Some(TabState::Done));
        // Another conversation taken up again mid-turn is not the tab's either
        assert!(t.hook_says(TabState::Busy, now + 30));
        assert!(!t.hears_session("resumed-run", false, false));
        // A run's end heard before its start is not the tab's end
        let early = crate::agenthook::Report { state: Some("DONE".into()), from: Some("unheard-run".into()), ..Default::default() };
        t.take_report(&early, now + 40);
        assert_eq!(t.hook_word(), Some(TabState::Busy), "a run heard ending before it began put the tab down as finished");
        assert!(!t.hears_session("unheard-run", true, false));
        assert_eq!(t.session.as_ref().map(|s| s.id.as_str()), Some("main-conv"));
        // Between turns a person may take another conversation up
        assert!(t.hook_says(TabState::Done, now + 50));
        assert!(t.hears_session("person-picked", false, false));
        t.session = Some(Session { id: "person-picked".into(), source: SessionSource::Hook });
        // A run that comes up while the tab waits on a question it asked in
        // the middle of its turn is a run
        assert!(t.hook_says(TabState::Busy, now + 52));
        assert!(t.hook_says(TabState::Question, now + 54));
        assert!(!t.hears_session("background-run", true, false), "a run that started while the tab waited was taken for its conversation");
        assert!(t.hook_says(TabState::Done, now + 56));
        // A conversation the app launched the CLI with is known as well as one
        // its hook named
        let launched = Session { id: "launched".into(), source: SessionSource::Minted };
        let before = t.session.replace(launched);
        assert!(!t.is_its_conversation(Some("side-1")) && t.is_its_conversation(Some("launched")));
        t.session = before;
        // A run whose first turn is heard once the tab's own is over is still
        // a run: nothing but the tab's own start makes a conversation its own
        assert!(t.hook_says(TabState::Busy, now + 60));
        assert!(!t.hears_session("a-run", true, false));
        assert!(t.hook_says(TabState::Question, now + 70));
        assert!(!t.hears_from(Some("a-run")));
        assert_eq!(t.session.as_ref().map(|s| s.id.as_str()), Some("person-picked"));
        t.kill();
    }

    /// The tab's turn is over and a helper of its runs on, running tests that
    /// call `claude -p` many times over: none of those is the tab's
    /// conversation, and the reader (📖) goes on reading the tab's own. Seen
    /// on 2026-12-08: a tab took each of them in turn, and the reader showed
    /// the JSON one of them answered instead of the conversation on screen
    #[test]
    fn a_program_started_while_a_helper_runs_is_not_the_tabs() {
        let mut t = Tab::spawn("otter".into(), &[crate::test_shell()], None, 10, 40, Default::default()).unwrap();
        let now = crate::hooks::epoch_ms();
        t.session = Some(Session { id: "main-conv".into(), source: SessionSource::Hook });
        // The turn ends, its helper still out
        assert!(t.hook_says(TabState::Busy, now));
        t.helper_says("helper-1", true);
        assert!(t.hook_says(TabState::Done, now + 10));
        // Programs the helper runs start up, one after another
        for n in 0..3 {
            let run = format!("test-run-{n}");
            assert!(!t.hears_session(&run, true, true), "a program a helper ran was taken for the tab's conversation");
            // ...and their turns are not the tab's: not even one heard before
            // its start
            assert!(!t.hears_from(Some(&run)) && !t.hears_from(Some("unheard-run")));
            let busy = crate::agenthook::Report { state: Some("BUSY".into()), from: Some(run.clone()), ..Default::default() };
            t.take_report(&busy, now + 20 + n);
            assert_eq!(t.hook_word(), Some(TabState::Done), "a program a helper ran put the tab to work");
        }
        assert_eq!(t.session.as_ref().map(|s| s.id.as_str()), Some("main-conv"));
        // A person may still clear the conversation, or take up another, in
        // the program that is running: neither is a program starting up
        assert!(t.hears_session("person-cleared", true, false));
        assert!(t.hears_session("person-resumed", false, false));
        // The tab's own conversation is heard throughout
        assert!(t.hears_from(Some("main-conv")) && t.hears_session("main-conv", false, false));
        // Once the helper is back, a program starting up is the tab's again:
        // a person starting the CLI anew in its terminal
        t.helper_says("helper-1", false);
        assert!(t.hears_session("person-started", true, true));
        t.kill();
    }

    /// A tab that took a program its AI ran for its own -- before it could
    /// tell, or by a guess from the CLI's records -- is put right by the next
    /// thing a person asks: that is asked in the tab's real conversation
    #[test]
    fn a_persons_request_says_which_conversation_the_tab_runs() {
        let mut t = Tab::spawn("otter".into(), &[crate::test_shell()], None, 10, 40, Default::default()).unwrap();
        let now = crate::hooks::epoch_ms();
        t.session = Some(Session { id: "a-run".into(), source: SessionSource::Hook });
        assert!(t.hook_says(TabState::Done, now));
        // Asked at rest, in the conversation actually running
        assert!(t.asked_in(Some("main-conv")));
        assert_eq!(t.session.as_ref().map(|s| (s.id.as_str(), s.source)), Some(("main-conv", SessionSource::Hook)));
        // Asked again in it: nothing to put right. Said by no conversation: neither
        assert!(!t.asked_in(Some("main-conv")) && !t.asked_in(None) && !t.asked_in(Some("")));
        // A request heard while the tab's own is at work, or while work of its
        // runs beside it, is a program's (a helper's `claude -p`), and changes nothing
        assert!(t.hook_says(TabState::Busy, now + 10));
        assert!(!t.asked_in(Some("other-run")));
        assert!(t.hook_says(TabState::Done, now + 20));
        t.helper_says("helper-1", true);
        assert!(!t.asked_in(Some("other-run")));
        // Nor is one of a program it already knows to be a run
        t.helper_says("helper-1", false);
        assert!(t.hook_says(TabState::Busy, now + 30));
        assert!(!t.hears_session("known-run", true, true));
        assert!(t.hook_says(TabState::Done, now + 40));
        assert!(!t.asked_in(Some("known-run")));
        assert_eq!(t.session.as_ref().map(|s| s.id.as_str()), Some("main-conv"));
        t.kill();
    }

    /// A question the AI asked without stopping its turn wants a person
    /// while the AI goes on working, until every question of it is answered
    #[test]
    fn a_question_asked_without_stopping_wants_a_person_until_answered() {
        let mut t = Tab::spawn("otter".into(), &[crate::test_shell()], None, 10, 40, Default::default()).unwrap();
        let start = std::time::Instant::now();
        let now = crate::hooks::epoch_ms();
        t.spoke.store(true, std::sync::atomic::Ordering::Relaxed);
        assert!(t.hook_says(TabState::Busy, now));
        assert_eq!(t.tick(start).1, TabState::Busy);
        let reply = |items: &[(&str, usize)]| {
            let list: Vec<_> = items
                .iter()
                .map(|(call, n)| serde_json::json!({"answer": "SQLite", "question": "q", "questionItemId": serde_json::json!(["request_user_input_async", call, n]).to_string()}))
                .collect();
            format!("<send_user_message_question_reply>\n{}\n</send_user_message_question_reply>", serde_json::Value::Array(list))
        };
        t.asked_aside("call_3_1", 2, 0);
        assert_eq!(t.tick(start).1, TabState::Question, "a question asked on the side did not want a person");
        t.heard_prompt(&reply(&[("call_3_1", 0)]), 0);
        assert_eq!(t.tick(start).1, TabState::Question, "half the questions answered let the person go");
        t.heard_prompt(&reply(&[("call_3_1", 1)]), 0);
        assert_eq!(t.tick(start).1, TabState::Busy);
        // A message of the person's own leaves the questions behind
        t.asked_aside("call_4_1", 1, 0);
        assert!(t.asks_open());
        t.heard_prompt("never mind, use Postgres", 0);
        assert!(!t.asks_open());
        // An answer heard before its question: the question is not left open
        assert!(t.hook_says(TabState::Busy, now + 5));
        t.heard_prompt(&reply(&[("call_6_1", 0)]), 0);
        t.asked_aside("call_6_1", 2, 0);
        assert!(t.asks_open(), "the question not answered was dropped with the one that was");
        t.heard_prompt(&reply(&[("call_6_1", 1)]), 0);
        assert!(!t.asks_open(), "a question answered before it was heard was left open");
        // A question asked before a message that left the questions behind,
        // heard after it, is not opened again
        t.heard_prompt("forget the questions", now + 1000);
        t.asked_aside("call_7_1", 1, now + 900);
        assert!(!t.asks_open(), "a question the person had moved on from came back");
        t.asked_aside("call_8_1", 1, now + 1100);
        assert!(t.asks_open());
        t.heard_prompt("never mind", now + 1200);
        // ...and a message heard late leaves a question asked after it open
        t.asked_aside("call_9_1", 1, now + 1500);
        t.heard_prompt("an old message", now + 1300);
        assert!(t.asks_open(), "a message sent before the question left it behind");
        t.heard_prompt("a new message", now + 1600);
        assert!(!t.asks_open());
        // A question and a message said in the same millisecond come out the
        // same whichever arrives first
        t.asked_aside("call_10_1", 1, now + 1700);
        t.heard_prompt("at the same moment", now + 1700);
        let first = t.asks_open();
        t.heard_prompt("then again", now + 1800);
        t.heard_prompt("at the same moment", now + 1900);
        t.asked_aside("call_11_1", 1, now + 1900);
        assert_eq!((first, t.asks_open()), (false, false));
        // So does the end of the turn
        t.asked_aside("call_5_1", 1, 0);
        assert!(t.hook_says(TabState::Done, now + 10));
        assert!(!t.asks_open(), "a question the CLI dropped at the end of the turn stayed open");
        t.kill();
    }
}

#[cfg(test)]
mod turns_probe {
    use super::{Tab, TabOptions};
    use std::time::{Duration, Instant};

    /// What's handed over as the answer must be the answer, and only the
    /// answer. Confirm this on a real terminal.
    ///
    /// What the user saw was the phrase "as your faction, refute the other
    /// side in under 100 characters" tacked on by itself at the start of the
    /// text handed to the other side. It was the back half of a wrapped instruction.
    ///
    /// Since execution is the action that finishes writing that row, using
    /// the cursor row as the starting point pulls in the last line of the
    /// instruction. This only shows up from the 2nd round onward, so a
    /// single-shot test won't catch it
    #[test]
    fn the_instruction_is_not_sent_back_as_part_of_the_answer() {
        // Not `crate::test_shell()`: what is pasted below is wrapped in the
        // bracketed-paste markers, and dash has never heard of them -- it
        // would try to run `ESC[200~echo` as a command. cmd.exe, bash and zsh
        // take a paste, which is the behaviour under test. On a Mac it is
        // zsh, the shell a Mac opens: the bash there is 3.2, which predates
        // bracketed paste just as dash does. `-f` leaves out the account's
        // own startup files, so the prompt is the same on every machine
        let shell: &[&str] = if cfg!(windows) {
            &["cmd.exe"]
        } else if cfg!(target_os = "macos") {
            &["zsh", "-f"]
        } else {
            &["bash"]
        };
        let mut tab = Tab::spawn(
            "cmd".into(),
            &shell.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
            None,
            24,
            100,
            TabOptions::default(),
        )
        .expect("started");

        let settle = |tab: &Tab| {
            let start = Instant::now();
            let mut last = 0u64;
            let mut quiet = Instant::now();
            while start.elapsed() < Duration::from_secs(20) {
                std::thread::sleep(Duration::from_millis(100));
                let now = tab.output_count();
                if now != last {
                    last = now;
                    quiet = Instant::now();
                } else if last > 0 && quiet.elapsed() > Duration::from_millis(700) {
                    return;
                }
            }
        };
        settle(&tab);

        // Make it long enough to wrap past 100 columns (same nature as the user's prompt)
        let long = |n: usize| {
            format!(
                "echo TURN{n}-ドラクエ５のビアンカを妻にすべきかフローラを妻にすべきか議論をしてもらいますあなたはビアンカ派閥として相手を１００文字以内で論破してください-END{n}"
            )
        };

        for turn in 1..=3 {
            let text = long(turn);
            tab.write_passthrough(b"\x1b[200~").unwrap();
            tab.write_passthrough(text.as_bytes()).unwrap();
            tab.write_passthrough(b"\x1b[201~").unwrap();
            settle(&tab);

            let marker_before = tab.line_position();
            tab.write_bytes(b"\r").unwrap();
            settle(&tab);

            let got = tab.capture_for_probe();
            let _ = marker_before;
            assert!(
                got.contains(&format!("TURN{turn}-")) && got.contains(&format!("END{turn}")),
                "answer {turn} is not all there: {got:?}"
            );
            assert!(
                got.trim_start().starts_with(&format!("TURN{turn}-")),
                "the second half of the wrapped instruction is stuck to the front: {got:?}"
            );
            for prev in 1..turn {
                assert!(
                    !got.contains(&format!("END{prev}")),
                    "it picked up what was left of answer {prev}: {got:?}"
                );
            }
            tab.finish_response();
        }
    }
}

#[cfg(test)]
mod paste_no_submit_probe {
    use super::{Tab, TabOptions};
    use std::sync::atomic::Ordering;
    use std::time::{Duration, Instant};

    /// Sending only a bracketed paste must land in the input box and stop there.
    ///
    /// The foundation for building, from automation, "just insert a draft
    /// and let the human decide whether to send." Observed: short bodies
    /// display as-is; long ones collapse into [Pasted text #1 +N lines]
    ///
    ///   cargo test paste_no_submit -- --ignored --nocapture
    ///
    /// No API is called, so there's no cost. Check on the real thing whether it merely stops after pasting
    #[test]
    #[ignore]
    fn probe_paste_without_enter_stays_unsent() {
        let tab = Tab::spawn("claude".into(), &["claude".to_string()], None, 24, 100,
                             TabOptions::default()).expect("started");
        let settle = |ms: u64, cap: u64| {
            let start = Instant::now();
            let (mut last, mut quiet) = (0u64, Instant::now());
            while start.elapsed() < Duration::from_secs(cap) {
                std::thread::sleep(Duration::from_millis(200));
                let n = tab.output_count();
                if n != last { last = n; quiet = Instant::now(); }
                else if last > 0 && quiet.elapsed() > Duration::from_millis(ms) { return; }
            }
        };
        settle(3000, 60);

        // Same shape as what Lua produces: ESC[200~ body ESC[201~
        let body = "lp.html を読んでください。\n\n";
        let payload = format!("\x1b[200~{body}\x1b[201~");
        tab.write_bytes(payload.as_bytes()).unwrap();
        settle(1500, 20);

        // If this becomes true, waiting-for-response starts even though
        // nothing was sent, and on_done fires on an empty swing
        assert!(
            !tab.prompted.load(Ordering::Relaxed),
            "a bracketed paste alone is treated as sending"
        );
        let p = tab.parser.lock().unwrap_or_else(|e| e.into_inner());
        let (rows, cols) = p.screen().size();
        println!("--- bottom 8 rows ---");
        for r in rows.saturating_sub(8)..rows {
            let l = p.screen().rows(0, cols).nth(r as usize).unwrap_or_default();
            println!("| {}", l.trim_end());
        }
    }
}

#[cfg(test)]
mod draft_target_tests {
    use super::{Tab, TabOptions};
    use std::time::{Duration, Instant};

    fn settle(tab: &Tab, quiet_ms: u64, cap_s: u64) {
        let start = Instant::now();
        let (mut last, mut quiet) = (0u64, Instant::now());
        while start.elapsed() < Duration::from_secs(cap_s) {
            std::thread::sleep(Duration::from_millis(150));
            let n = tab.output_count();
            if n != last {
                last = n;
                quiet = Instant::now();
            } else if last > 0 && quiet.elapsed() > Duration::from_millis(quiet_ms) {
                return;
            }
        }
    }

    fn spawn(cmd: &str) -> Tab {
        Tab::spawn(
            cmd.into(),
            &[cmd.to_string()],
            None,
            24,
            100,
            TabOptions::default(),
        )
        .expect("started")
    }

    /// A draft must never be placed into a shell.
    ///
    /// Sent to a peer that doesn't understand the markers, the markers are
    /// ignored and the newline inside becomes a real submit. Observed
    /// (cmd.exe): wrapping `echo HELLO` in the markers and appending a
    /// carriage return executed it immediately.
    ///
    /// This must not be decided by appearance or profile name. By
    /// convention, a supporting app declares ESC[?2004h itself — read that instead
    #[test]
    fn a_shell_is_never_given_a_draft() {
        let tab = spawn(&crate::test_shell());
        settle(&tab, 700, 15);
        assert!(
            !tab.accepts_bracketed_paste(),
            "it treats the shell as somewhere to put a draft"
        );
    }

    /// A draft must be placeable in an AI CLI.
    ///
    ///   cargo test a_draft_reaches -- --ignored
    ///
    /// Observed: cmd.exe = false / powershell.exe = false / claude = true
    #[test]
    #[ignore]
    fn a_draft_reaches_an_ai_cli() {
        let tab = spawn("claude");
        settle(&tab, 2500, 60);
        assert!(
            tab.accepts_bracketed_paste(),
            "the AI CLI is treated as unable to take a draft"
        );
    }
}

#[cfg(test)]
mod resize_survival_tests {
    use super::{Tab, TabOptions};
    use std::time::{Duration, Instant};

    /// The stock vt100 0.16.2 panicked when a resize stranded a full-width
    /// character at the row edge (row.rs `clear_wide` indexing past the end,
    /// screen.rs `text_common` unwrapping a missing continuation cell). The
    /// vendored patch must survive the whole neighborhood of that state —
    /// no catch_unwind here on purpose: a panic IS the failure
    #[test]
    fn vendored_vt100_reflows_the_main_screen_on_a_new_width() {
        // Text that ran past the edge -- wide characters included, one of
        // them landing on a row break at some width -- reads the same at
        // every width, and so does a line in the scrollback
        let jp = "全角テキストの帯あいうえお漢字カナ混在1２３ｗ日本語".repeat(4);
        let mut p = vt100::Parser::new(6, 40, 1000);
        for n in 0..12 {
            p.process(format!("{n:02} {jp}\r\n").as_bytes());
        }
        p.process(b"prompt> ");
        let whole = |p: &mut vt100::Parser| {
            // Everything, scrollback and screen, as lines of text
            p.screen_mut().set_scrollback(usize::MAX);
            let back = p.screen().scrollback();
            let (rows, cols) = p.screen().size();
            let mut text = String::new();
            let mut offset = back;
            loop {
                p.screen_mut().set_scrollback(offset);
                let from = if offset == back { 0 } else { rows.saturating_sub(1) };
                for r in from..rows {
                    let line = p.screen().contents_between(r, 0, r, cols);
                    text.push_str(&line);
                    if !p.screen().row_wrapped(r) {
                        text.push('\n');
                    }
                }
                if offset == 0 {
                    break;
                }
                offset -= 1;
            }
            p.screen_mut().set_scrollback(0);
            text
        };
        let before = whole(&mut p);
        for &cols in &[33u16, 17, 61, 7, 120, 40] {
            p.screen_mut().set_size(6, cols);
            let after = whole(&mut p);
            for n in 0..12 {
                assert!(after.contains(&format!("{n:02} {jp}\n")), "line {n} at {cols} columns:\n{after}");
            }
            // The cursor is where the next thing typed goes: after the prompt
            // (on the row below it, when the screen is narrower than the prompt)
            let (row, col) = p.screen().cursor_position();
            let line = p.screen().contents_between(row.saturating_sub(1), 0, row, col);
            assert!(line.ends_with("prompt>") || line.ends_with("prompt> "), "at {cols}: {line:?}");
        }
        assert_eq!(before, whole(&mut p), "back at the first width, the same text");
    }

    /// Narrowing while the cursor is not on the last line: the rows above it
    /// go to the scrollback, blank rows under it are not counted, and the
    /// cursor stays on the text it was on. Rows under the cursor are lost only
    /// when, laid out again, they are taller than the screen with the cursor
    /// on its top row -- and then the fewest are lost that can be while the
    /// cursor stays where its program will write next
    #[test]
    fn narrowing_with_the_cursor_up_keeps_what_fits_and_the_cursor_on_its_text() {
        let screen = |p: &vt100::Parser| {
            let (rows, cols) = p.screen().size();
            (0..rows).map(|r| p.screen().contents_between(r, 0, r, cols)).collect::<Vec<_>>()
        };
        let line = |n: usize| format!("line{n}-{}", "x".repeat(24));

        // Four lines of 30 on a screen of 12 rows, the cursor moved up to the
        // second line, with blank rows under the text: at 20 columns each line
        // takes two rows, eight rows in all -- they fit, nothing is lost
        let mut p = vt100::Parser::new(12, 40, 100);
        for n in 1..=4 {
            p.process(format!("{}\r\n", line(n)).as_bytes());
        }
        p.process(b"\x1b[2;3H");
        p.screen_mut().set_size(12, 20);
        let shown = screen(&p).concat();
        for n in 1..=4 {
            assert!(shown.contains(&line(n)), "line {n} lost: {shown:?}");
        }
        let (row, col) = p.screen().cursor_position();
        assert_eq!((row, col), (2, 2), "the cursor stays on the second line's first row, third column");

        // A screen full of text with the cursor near the top: laid out again
        // it is taller than the screen, so the cursor's row is put at the top,
        // what was above goes to the scrollback, and only the rows that still
        // do not fit under it are lost
        let mut p = vt100::Parser::new(6, 40, 100);
        for n in 1..=6 {
            p.process(line(n).as_bytes());
            if n < 6 {
                p.process(b"\r\n");
            }
        }
        p.process(b"\x1b[2;1H");
        p.screen_mut().set_size(6, 20);
        let (row, _) = p.screen().cursor_position();
        assert_eq!(row, 0, "the cursor is on the top row, so the most of what is under it fits");
        let shown = screen(&p);
        assert!(shown[0].starts_with("line2"), "the cursor is still on its own text: {shown:?}");
        assert!(shown.concat().contains(&line(4)), "what fits under the cursor is kept: {shown:?}");
        p.screen_mut().set_scrollback(usize::MAX);
        assert!(p.screen().contents().contains("line1"), "what was above went to the scrollback");
    }

    #[test]
    fn vendored_vt100_survives_resize_with_wide_chars() {
        let line = "全角テキストの帯あいうえお漢字カナ混在1２３ｗ日本語";
        for &cols in &[51u16, 50, 34, 33, 21, 7, 3, 2, 1] {
            let mut p = vt100::Parser::new(30, 80, 200);
            for _ in 0..35 {
                p.process(line.as_bytes());
                p.process(b"\r\n");
            }
            // Narrow mid-stream, then keep writing wide chars over the
            // stranded halves, erase across wide boundaries, and add
            // combining characters (the zero-width path)
            p.screen_mut().set_size(30, cols);
            for row in 1..12u16 {
                p.process(format!("\x1b[{row};{cols}H").as_bytes());
                p.process("漢".as_bytes());
                p.process(b"\x1b[K");
                p.process(format!("\x1b[{row};1H").as_bytes());
                p.process("か\u{3099}き\u{3099}".as_bytes());
                p.process(b"\x1b[1K");
            }
            p.process(line.repeat(6).as_bytes());
            // Insert/delete/erase sequences across wide-char boundaries
            // (they reach Row::remove / erase / insert / truncate)
            for row in 1..8u16 {
                p.process(format!("\x1b[{row};1H漢字カナ").as_bytes());
                p.process(b"\x1b[3@");
                p.process(b"\x1b[2P");
                p.process(b"\x1b[4X");
                p.process(format!("\x1b[{row};{cols}H\x1b[1P\x1b[2@").as_bytes());
            }
            // ...and widen again, over the same content
            p.screen_mut().set_size(30, 80);
            p.process(line.as_bytes());
            let _ = p.screen().contents();
        }
    }

    fn settle(tab: &Tab, ms: u64) {
        let start = Instant::now();
        let (mut last, mut quiet) = (0u64, Instant::now());
        while start.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(60));
            let n = tab.output_count();
            if n != last {
                last = n;
                quiet = Instant::now();
            } else if last > 0 && quiet.elapsed() > Duration::from_millis(ms) {
                return;
            }
        }
    }

    /// Narrowing the width must not kill the screen.
    ///
    /// vt100 0.16.2 unwraps on the assumption that "if there's a full-width
    /// character, there's also a next cell," and panics if the right edge
    /// stays full-width after narrowing and a half-width character is
    /// written (24 out of 848 cases in an exhaustive sweep). Since we track
    /// the window width regardless, drawing a frame while outputting
    /// Japanese is a path that's guaranteed to be hit eventually.
    ///
    /// A panicked parser is rebuilt via a full reset. Even if the mutex is
    /// poisoned, it doesn't cascade into death (the poisoned side is recovered and execution continues)
    #[test]
    fn narrowing_the_window_does_not_kill_the_screen() {
        let tab = Tab::spawn(
            "cmd".into(),
            &[crate::test_shell()],
            None,
            8,
            40,
            TabOptions::default(),
        )
        .expect("started");
        settle(&tab, 500);

        for to in [20u16, 7, 5, 11, 60] {
            // Fill all the way to the right edge with full-width characters
            tab.write_passthrough("あいうえおかきくけこさしすせそたちつてと".as_bytes())
                .unwrap();
            settle(&tab, 300);
            tab.resize(8, to).unwrap();
            // A half-width character right after narrowing was the trigger for the panic.
            // Send a newline too, to clear the row (leaving it would run into the next command)
            tab.write_passthrough(b"x\r").unwrap();
            settle(&tab, 300);

            // If it's still alive, the screen can be read (recovered even from a poisoned mutex)
            let text = {
                let p = tab.parser.lock().unwrap_or_else(|e| e.into_inner());
                crate::tab::visible_text(p.screen())
            };
            assert!(
                text.lines().count() > 0,
                "at width {to}, the screen can no longer be read"
            );
        }

        // Confirm output is still being received all the way through. Waited
        // for by what it says, not by a pause: the shell is still answering
        // the lines typed above, and on a slow machine (the CI runner, 2026-09-23)
        // it paused for longer than any quiet spell this could wait for, so
        // the test gave up on a screen that was alive and one answer behind
        tab.write_passthrough(b"echo ALIVE\r").unwrap();
        let text = shows(&tab, "ALIVE", Duration::from_secs(30));
        assert!(
            text.contains("ALIVE"),
            "reading stopped after shrinking: {text:?}"
        );
    }

    /// The screen as soon as it says `needle`, or as it stands when `limit` runs out
    fn shows(tab: &Tab, needle: &str, limit: Duration) -> String {
        let start = Instant::now();
        loop {
            let text = {
                let p = tab.parser.lock().unwrap_or_else(|e| e.into_inner());
                crate::tab::visible_text(p.screen())
            };
            if text.contains(needle) || start.elapsed() > limit {
                return text;
            }
            std::thread::sleep(Duration::from_millis(60));
        }
    }
}


#[cfg(test)]
mod long_paste_probe {
    use super::{Tab, TabOptions};
    use crate::send::{PendingSend, Step, paste_chunks};
    use std::time::{Duration, Instant};

    /// A long paste must actually be sent, not left sitting in the input box.
    ///
    ///   $env:SHIKISHA_PROBE_BODY = "...\body.txt"
    ///   cargo test long_paste -- --ignored --nocapture
    ///
    /// Runs the production path (`paste_chunks` + `PendingSend`) against a real
    /// Codex CLI, because this only goes wrong against a real one: it draws
    /// *nothing at all* for seconds while taking a long paste in, so anything
    /// that reads "output has stopped" as "it has finished" presses Enter into
    /// the middle of the paste, where it counts as a newline. Before the
    /// chunking, 20,000 characters went nowhere; the text stayed in the box
    /// until the next thing typed carried it in.
    ///
    /// Costs one cheap turn of the real CLI (it is asked to reply "MANGO").
    fn run(label: &str, body: &str) {
        let mut tab = spawn_cli();
        let settle = |ms: u64, cap: u64| {
            let start = Instant::now();
            let (mut last, mut quiet) = (0u64, Instant::now());
            while start.elapsed() < Duration::from_secs(cap) {
                std::thread::sleep(Duration::from_millis(100));
                let n = tab.output_count();
                if n != last { last = n; quiet = Instant::now(); }
                else if last > 0 && quiet.elapsed() > Duration::from_millis(ms) { return; }
            }
        };
        settle(2000, 120);
        println!("\n===== {label} ({} chars) =====", body.chars().count());

        // Exactly what the app does: chunks out, Enter last
        let chunks = paste_chunks(&tab, body);
        let mut p = PendingSend::new(1, tab.serial(), chunks, true, tab.output_count(), 0, body);
        let t0 = Instant::now();
        let mut handed = 0;
        loop {
            let now = t0.elapsed().as_millis() as u64;
            match p.step(tab.output_count(), now) {
                Step::Wait => {}
                Step::Hand(c) => {
                    tab.write_passthrough(&c).unwrap();
                    handed += 1;
                }
                Step::Submit { settled } => {
                    println!("{handed} pieces handed over, Enter at {now}ms (settled={settled})");
                    tab.write_bytes(b"\r").unwrap();
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(16));
        }
        settle(2500, 60);

        let text = {
            let p = tab.parser.lock().unwrap_or_else(|e| e.into_inner());
            let (rows, cols) = p.screen().size();
            (0..rows)
                .map(|r| p.screen().rows(0, cols).nth(r as usize).unwrap_or_default())
                .collect::<Vec<_>>()
                .join("\n")
        };
        println!("--- screen ---\n{}\n--- end ---", text.trim_end());
        tab.kill();
        assert!(
            text.contains("MANGO") && !text.contains("Pasted Content"),
            "the paste stays in the input box and is not sent"
        );
    }

    fn filler(n: usize) -> String {
        let mut s = String::new();
        let mut i = 1;
        while s.chars().count() < n {
            s.push_str(&format!(
                "{i}. これは読み飛ばして構わない詰め物の行です。長い貼り付けの再現のためだけに置いてあります。\n"
            ));
            i += 1;
        }
        s
    }

    fn ask(filler_chars: usize) -> String {
        format!(
            "次の詰め物は読まなくて構いません。最後の一行だけ守ってください。\n{}\n最後の指示: MANGO とだけ答えてください。ツールは使わないでください。",
            filler(filler_chars)
        )
    }

    /// The length the user hit it at
    #[test]
    #[ignore]
    fn long_paste_1500() {
        run("1500", &ask(1400));
    }

    /// Well past it: one write of this left the whole thing unsent
    #[test]
    #[ignore]
    fn long_paste_20000() {
        run("20000", &ask(19900));
    }

    /// Whatever is in the file named by SHIKISHA_PROBE_BODY
    #[test]
    #[ignore]
    fn long_paste_from_file() {
        let path = std::env::var("SHIKISHA_PROBE_BODY").expect("SHIKISHA_PROBE_BODY");
        let body = std::fs::read_to_string(&path).expect("read body");
        run("file", &body);
    }

    /// An Enter the CLI took inside the paste is pressed again, and the
    /// message goes.
    ///
    ///   cargo test enter_eaten -- --ignored --nocapture
    ///
    /// The whole paste and its Enter go in one write, the way that is known
    /// to leave the message in the box: the Enter lands while the CLI is still
    /// reading the paste and becomes a newline. Then `Landing` watches the tab
    /// as the main loop does. Costs one cheap turn of the real CLI.
    #[test]
    #[ignore]
    fn an_enter_eaten_by_the_paste_is_pressed_again() {
        use crate::send::{Check, Landing, Look, landing_tail};
        // Long enough to be folded up in the box; a file's words to see one
        // that is not (on 2026-10-30, 1,298 characters in Codex)
        let body = match std::env::var("SHIKISHA_PROBE_BODY") {
            Ok(path) => std::fs::read_to_string(&path).expect("read body"),
            Err(_) => ask(6_000),
        };
        let mut tab = spawn_cli();
        assert!(tab.shows_working(), "the CLI has a profile that says when it works");
        let start = Instant::now();
        let tick = |tab: &mut Tab, ms: u64| {
            let until = Instant::now() + Duration::from_millis(ms);
            while Instant::now() < until {
                tab.tick(start);
                std::thread::sleep(Duration::from_millis(50));
            }
        };
        tick(&mut tab, 3_000);

        let all: Vec<u8> = paste_chunks(&tab, &body).concat();
        tab.write_passthrough(&all).unwrap();
        tab.write_bytes(b"\r").unwrap();
        let mut l = Landing::new(tab.serial(), landing_tail(&body).unwrap(), tab.typed_in(), 0);
        let t0 = Instant::now();
        let mut pressed = 0;
        let mut screen = String::new();
        while t0.elapsed() < Duration::from_secs(90) {
            tick(&mut tab, 100);
            let now = t0.elapsed().as_millis() as u64;
            screen = tab.last_screen.clone();
            if screen.contains("MANGO") && !screen.contains("Pasted Content") && tab.answered_since_submit() {
                break;
            }
            let look = Look {
                started: tab.answered_since_submit(),
                typed_in: tab.typed_in(),
                sending: false,
                still_ms: tab.ms_since_change(start.elapsed().as_millis() as u64),
                screen: &tab.last_screen,
                pasted: tab.shows_pasted(),
            };
            match l.check(&look, now) {
                Check::Again => {
                    tab.write_bytes(b"\r").unwrap();
                    l.pressed(tab.typed_in(), now);
                    pressed += 1;
                    println!("Enter again at {now}ms");
                }
                Check::Wait => {}
                other => println!("{other:?} at {now}ms"),
            }
        }
        println!("--- screen ---\n{}\n--- end ---", screen.trim_end());
        tab.kill();
        println!("pressed again {pressed} time(s)");
        assert!(screen.contains("MANGO"), "the message was sent");
    }

    fn spawn_cli() -> Tab {
        let cli = std::env::var("SHIKISHA_PROBE_CMD").unwrap_or_else(|_| "codex".into());
        // Codex asks whether to update itself before its input box comes up,
        // and a paste answers that question: the probe started an npm install
        // of a new Codex instead of sending anything (2026-10-30)
        let mut argv = vec![cli.clone()];
        if cli == "codex" {
            argv.extend(["-c".to_string(), "check_for_update_on_startup=false".to_string()]);
        }
        let tab = Tab::spawn(
            cli.clone(),
            &argv,
            None,
            30,
            120,
            TabOptions { cwd: Some(std::path::PathBuf::from(r"D:\ShikishaTerm")), ..Default::default() },
        )
        .expect("started");
        // Wait for the TUI proper. Bracketed paste turning on is the CLI
        // saying "my input box is up".
        let boot = Instant::now();
        while boot.elapsed() < Duration::from_secs(240) && !tab.accepts_bracketed_paste() {
            std::thread::sleep(Duration::from_millis(200));
        }
        tab
    }
}

#[cfg(test)]
mod codex_session_probe {
    use super::{Tab, TabOptions};
    use crate::send::{PendingSend, Step, paste_chunks};
    use std::time::{Duration, Instant};

    /// Does a Codex tab's conversation get found at all?
    ///
    ///   cargo test codex_session -- --ignored --nocapture
    ///
    /// Codex is not told which conversation to have (it has no `new_id`), so
    /// the only way the app can know is to read Codex's own records back —
    /// which is what `sessionfind::find` does, and what has to work for
    /// "carry the conversation over" to have anything to carry.
    #[test]
    #[ignore]
    fn the_conversation_a_codex_tab_started_is_found() {
        // The way a config writes it: forward slashes, as in the user's "D:/Simic2"
        let cwd = std::path::PathBuf::from(
            std::env::var("SHIKISHA_PROBE_CWD").unwrap_or_else(|_| "D:/ShikishaTerm".into()),
        );
        let mut tab = Tab::spawn(
            "codex".into(),
            &["codex".to_string()],
            None,
            30,
            120,
            TabOptions { cwd: Some(cwd), ..Default::default() },
        )
        .expect("started");
        println!(
            "resume spec: record={:?} verify={:?}",
            tab.resume.as_ref().and_then(|r| r.record.clone()),
            tab.resume.as_ref().and_then(|r| r.verify.clone()),
        );
        let boot = Instant::now();
        while boot.elapsed() < Duration::from_secs(240) && !tab.accepts_bracketed_paste() {
            std::thread::sleep(Duration::from_millis(200));
        }
        std::thread::sleep(Duration::from_secs(3));

        // Say something, the way the app says it
        let said = "MANGO とだけ答えてください。ツールは使わないでください。";
        let chunks = paste_chunks(&tab, said);
        let mut p = PendingSend::new(1, tab.serial(), chunks, true, tab.output_count(), 0, said);
        let t0 = Instant::now();
        loop {
            let now = t0.elapsed().as_millis() as u64;
            match p.step(tab.output_count(), now) {
                Step::Wait => {}
                Step::Hand(c) => tab.write_passthrough(&c).unwrap(),
                Step::Submit { .. } => {
                    tab.write_bytes(b"\r").unwrap();
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(16));
        }

        // Exactly the look the main loop performs, until it finds it or gives up
        let spec = tab.resume.as_ref().and_then(|r| r.record.clone()).expect("record spec");
        let look = Instant::now();
        let mut found = None;
        while look.elapsed() < Duration::from_secs(90) {
            found = crate::sessionfind::find(&spec, tab.cwd(), tab.born());
            if found.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        println!("found after {:?}: {found:?}", look.elapsed());
        if let Some(id) = &found {
            let verify = tab.resume.as_ref().and_then(|r| r.verify.clone()).unwrap();
            println!("verify says it exists: {}", crate::sessionfind::exists(&verify, id));
            println!(
                "resumable: {}",
                crate::tab::resumable(&["codex".to_string()], &None, id)
            );
        }
        tab.kill();
        assert!(found.is_some(), "the Codex conversation was not found");
    }
}


#[cfg(test)]
mod git_account_tests {
    use crate::config::{GitAccountSpec, GitUse};

    /// A terminal is handed the token at the moment it starts, by the name the
    /// account files it under -- so a tab opened after a token was changed has
    /// the new one, and the settings never hold the value themselves
    #[test]
    fn the_token_is_looked_up_as_the_tab_starts() {
        let spec = GitAccountSpec {
            name: "work".into(),
            login: Some("octocat".into()),
            ..Default::default()
        };
        let chosen = GitUse::Account { spec };
        // Nothing filed under that name yet: the terminal is left as it was
        // rather than refusing to open
        crate::git::use_secrets(Default::default());
        assert!(super::git_env(&chosen, "Shell").is_empty(), "a terminal was changed with no token to change it for");

        crate::git::use_secrets([("git/work".to_string(), "github_pat_x".to_string())].into());
        let env: std::collections::HashMap<String, String> = super::git_env(&chosen, "Shell").into_iter().collect();
        assert_eq!(env.get("SHIKISHA_GIT_TOKEN").map(String::as_str), Some("github_pat_x"));
        assert_eq!(env.get("SHIKISHA_GIT_LOGIN").map(String::as_str), Some("octocat"));
        // ...and a tab nobody chose an account for is not touched at all
        assert!(super::git_env(&GitUse::Unset, "Shell").is_empty());
        crate::git::use_secrets(Default::default());
    }
}

#[cfg(test)]
mod held_tests {
    use super::{Held, Tab, TabOptions, fold, signature_of, width_of};
    use std::time::{Duration, Instant};

    fn nowhere() -> std::path::PathBuf {
        std::env::temp_dir().join("shikisha-no-such-folder-7c2a")
    }

    /// A folder that has gone takes nothing with it.
    ///
    /// The tab is held, so nothing of the person's ran -- and an id minted for
    /// a CLI that never started would be remembered in place of the
    /// conversation this tab was having. That is how a working folder deleted
    /// after its work was merged took every conversation that had happened in
    /// it: each start remembered a new empty id, each next start found no
    /// record for it and came up clean, and the real conversations sat
    /// untouched in the CLI's own records with nothing pointing at them.
    #[test]
    fn a_held_tab_claims_no_conversation() {
        let minted = |id: &str| super::Session {
            id: id.into(),
            source: super::SessionSource::Minted,
        };
        let held = Held::Missing { cwd: nowhere() };
        assert_eq!(super::claimed(Some(minted("new")), Some(&held)), None);
        // A tab that did start one says so, exactly as before
        assert_eq!(
            super::claimed(Some(minted("new")), None),
            Some(minted("new")),
            "a tab that started a CLI named no conversation"
        );
        // ...and what a held tab had before is still what is worth keeping,
        // which is the whole reason for claiming nothing
        let mut tab = Tab::spawn(
            "t".into(),
            &[crate::test_shell()],
            None,
            20,
            60,
            TabOptions {
                cwd: Some(nowhere()),
                held: Some(held),
                ..Default::default()
            },
        )
        .expect("held tab starts");
        assert!(tab.session.is_none(), "a tab that started nothing named a conversation");
        tab.previous = Some(minted("what it was saying"));
        assert_eq!(
            tab.conversation_to_keep(),
            Some(&minted("what it was saying")),
            "the held tab gave away the conversation it had"
        );
        tab.kill();
    }

    /// The whole point. A folder that is not there used to be dropped and the
    /// command ran in the app's own folder, so an agent configured for one
    /// project came up in another with nothing on screen saying so.
    #[test]
    fn a_missing_folder_is_never_swapped_for_another_one() {
        let opts = TabOptions { cwd: Some(nowhere()), ..Default::default() };
        let out = Tab::spawn("t".into(), &[crate::test_shell()], None, 20, 60, opts);
        let Err(e) = out else {
            panic!("a tab launched into a folder that does not exist");
        };
        // And it is said in words a person can act on, rather than as an
        // operating system error code
        let said =
            crate::tab::launch_problem("t", &crate::test_shell(), Some(&nowhere()), &e.to_string());
        assert!(said.contains(&nowhere().display().to_string()), "{said}");
    }

    /// A held tab starts nothing of the person's, and says why on its own
    /// screen -- the place somebody clicking the tab will actually look.
    #[test]
    fn a_held_tab_holds_the_screen_and_says_why() {
        let held = Held::Missing { cwd: nowhere() };
        let opts = TabOptions {
            cwd: Some(nowhere()),
            held: Some(held),
            ..Default::default()
        };
        // Whichever it is, it would be gone in a moment if it ever ran
        let argv = match cfg!(windows) {
            true => vec!["cmd.exe".to_string(), "/c".into(), "exit".into(), "3".into()],
            false => vec!["sh".to_string(), "-c".into(), "exit 3".into()],
        };
        let mut tab = Tab::spawn("t".into(), &argv, None, 24, 80, opts).expect("held tab starts");
        let until = Instant::now() + Duration::from_secs(5);
        let mut screen = String::new();
        while Instant::now() < until {
            screen = {
                let p = tab.parser.lock().unwrap_or_else(|e| e.into_inner());
                p.screen().contents()
            };
            if screen.contains("shikisha-no-such-fold") {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        // Named -- but the card folds to the width of the terminal, and a
        // long path folds *inside* the name (this machine's temp folder is
        // short enough to fit; a CI runner's is not, which is where it was
        // first seen). Put the card's lines back together before looking
        let unfolded: String = screen
            .lines()
            .filter_map(|l| l.trim().strip_prefix('\u{2502}'))
            .filter_map(|l| l.trim_end().strip_suffix('\u{2502}'))
            .map(str::trim)
            .collect();
        assert!(
            unfolded.contains("shikisha-no-such-folder"),
            "the card never named the folder: {screen:?}"
        );
        // Still holding: what was asked for never ran, so nothing exited
        assert!(!tab.exited(), "the held tab ran something");
        tab.kill();
    }

    /// A launch with no folder at all is held, the same as one whose folder
    /// is missing -- and for the same reason.
    ///
    /// There was one answer left for a tab nobody gave a folder: the folder
    /// this program was started from. That is not a place anybody chose. It
    /// changes with how the app was started, it is written down nowhere, and
    /// the tab says nothing about it -- so an AI told to run without asking
    /// went to work in whatever folder the shortcut happened to name, which on
    /// this project's own machine is the folder the app is installed in
    #[test]
    fn a_launch_with_no_folder_at_all_is_held_too() {
        let none = TabOptions::default();
        assert_eq!(none.hold(), Some(Held::NoFolder), "it would have run somewhere nobody chose");

        // What runs nothing of this PC's needs no folder of this PC's
        let far = TabOptions {
            remote: Some(crate::ssh::Spec {
                host: "example.test".into(),
                port: 22,
                user: "me".into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(far.hold(), None, "a terminal on another machine was held for a folder here");

        // And a folder that is really there is still the ordinary case
        let here = TabOptions { cwd: Some(std::env::temp_dir()), ..Default::default() };
        assert_eq!(here.hold(), None);
    }

    /// The held tab says the one thing there is to do about it, and it is not
    /// the sentence about a folder that is missing: nothing is missing
    #[test]
    fn the_card_of_a_tab_with_no_folder_asks_for_one() {
        let (none, gone) = (Held::NoFolder, Held::Missing { cwd: nowhere() });
        assert_ne!(none.header(), gone.header(), "both reasons wear the same first line");
        assert!(!none.say().trim().is_empty());
        assert_ne!(none.tag(), gone.tag(), "a restart cannot tell the two apart");
    }

    /// A folder turning up changes what the tab is, so the ordinary
    /// "its launch conditions changed" path restarts it. Without this, a stick
    /// plugged in after startup would leave every tab held for ever.
    #[test]
    fn a_folder_turning_up_is_a_different_tab() {
        let argv = vec![crate::test_shell()];
        let held = TabOptions {
            cwd: Some(nowhere()),
            held: Some(Held::Missing { cwd: nowhere() }),
            ..Default::default()
        };
        let free = TabOptions { cwd: Some(nowhere()), ..Default::default() };
        assert_ne!(signature_of(&argv, &held), signature_of(&argv, &free));
        // And a different reason is a different signature too: a drive coming
        // back is not the same event as a folder being made
        let other = TabOptions {
            held: Some(Held::NoDrive { drive: "D:".into(), cwd: nowhere() }),
            ..held.clone()
        };
        assert_ne!(signature_of(&argv, &held), signature_of(&argv, &other));
    }

    /// Another model connection chosen for a tab is the CLI started again
    #[test]
    fn another_connection_is_a_different_tab() {
        let argv = vec!["claude".to_string()];
        let a = TabOptions { connection: Some("svc/model-a".into()), ..Default::default() };
        let b = TabOptions { connection: Some("svc/model-b".into()), ..Default::default() };
        assert_ne!(signature_of(&argv, &a), signature_of(&argv, &b));
        assert_ne!(signature_of(&argv, &a), signature_of(&argv, &TabOptions::default()));
    }

/// The folder turns up, and the tab goes back to running what it was asked
    /// to run.
    ///
    /// Held is decided in one place and asked again on every restart. It used
    /// to be decided only at launch, so a tab held for a folder that had since
    /// been made stayed held for ever — and pressing restart put back the very
    /// same held tab, because the reason travelled with it unexamined.
    #[test]
    fn a_folder_turning_up_lets_the_tab_run() {
        let dir = std::env::temp_dir().join("shikisha-turns-up-51ab");
        let _ = std::fs::remove_dir_all(&dir);
        // Not there: something is holding it back, and it says which folder
        assert_eq!(Held::of(Some(&dir)), Some(Held::Missing { cwd: dir.clone() }));

        std::fs::create_dir_all(&dir).unwrap();
        // The watch is allowed to hold an answer for a few seconds. The one
        // caller that knows better says so, and the next look is a real one
        crate::folders::watch().forget(&dir);
        assert_eq!(Held::of(Some(&dir)), None, "the folder is there and it is still held back");

        // And a tab holding that reason gives it up, asking to be restarted
        let opts = TabOptions {
            cwd: Some(dir.clone()),
            held: Some(Held::Missing { cwd: dir.clone() }),
            ..Default::default()
        };
        let mut tab =
            Tab::spawn("t".into(), &[crate::test_shell()], None, 10, 60, opts).expect("held");
        assert!(tab.held().is_some());
        tab.release();
        assert!(tab.held().is_none(), "it is still holding a reason that has stopped being true");
        assert!(tab.needs_restart, "nothing will ever restart it");
        tab.kill();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A tab held for having no folder at all is not let go of a moment later.
    ///
    /// The loop asks every held tab, several times a second, whether the
    /// reason still stands. Asked as "is its folder on this PC?", a tab with no
    /// folder answered yes -- nothing is missing -- so it was released,
    /// restarted, held again by the launch, and round again for as long as the
    /// app was open: a tab that flickered and a card nobody could read
    #[test]
    fn a_tab_with_no_folder_is_not_let_go_of_a_moment_later() {
        let opts = TabOptions { held: Some(Held::NoFolder), ..Default::default() };
        let mut tab =
            Tab::spawn("t".into(), &[crate::test_shell()], None, 10, 60, opts).expect("held");
        tab.reconsider();
        assert_eq!(tab.held(), Some(&Held::NoFolder), "it was let go, and the launch will hold it again");
        assert!(!tab.needs_restart, "it is on its way round the loop again");
        tab.kill();
    }

    /// A tab waiting for its turn after a bad end starts when its turn comes
    /// and not before; one waiting for the person is never started by time.
    /// Whichever starts it, it starts as its launch meant it to -- the
    /// conversation it was to carry -- and not as the restart key would
    #[test]
    fn a_tab_waiting_its_turn_starts_when_it_comes_as_it_was_meant_to() {
        let dir = std::env::temp_dir();
        let soon = std::time::Instant::now() + std::time::Duration::from_millis(300);
        let opts = TabOptions { cwd: Some(dir.clone()), held: Some(Held::Paced { until: soon }), ..Default::default() };
        let mut tab = Tab::spawn("t".into(), &[crate::test_shell()], None, 10, 60, opts).expect("held");
        assert_eq!(tab.held().map(Held::kind), Some("wait"));
        assert!(tab.held().is_some_and(|h| h.folder().is_none()), "a tab waiting its turn was offered a folder");
        tab.reconsider();
        assert!(tab.held().is_some() && !tab.needs_restart, "it started before its turn");
        std::thread::sleep(std::time::Duration::from_millis(400));
        tab.reconsider();
        assert!(tab.held().is_none() && tab.needs_restart, "its turn came and it was not started");
        tab.kill();

        let opts = TabOptions { cwd: Some(dir.clone()), held: Some(Held::AfterCrash), ..Default::default() };
        let mut asked = Tab::spawn("t".into(), &[crate::test_shell()], None, 10, 60, opts).expect("held");
        asked.reconsider();
        assert_eq!(asked.held(), Some(&Held::AfterCrash), "a tab waiting for the person was started without them");

        // Started by the person: it runs, and what it was to start as is
        // spent on this start, not kept for a later restart
        asked.waiting_plan = Some(super::Resume::Fresh);
        asked.restart_as(10, 60, super::Resume::Fresh).unwrap();
        assert!(asked.held().is_none(), "started, it is still waiting");
        assert!(asked.waiting_plan.is_none(), "what it was to start as outlived its start");
        asked.kill();
    }

    /// Japanese spends two columns per character, and the card holds Japanese.
    /// Counting characters drew the frame's right edge through the text.
    #[test]
    fn the_card_folds_by_columns_not_by_characters() {
        assert_eq!(width_of("あい"), 4);
        for line in fold("あいうえおかきくけこ", 6) {
            assert!(width_of(&line) <= 6, "{line:?} is wider than the card");
        }
        // English still breaks at a space when there is one to break at
        assert_eq!(fold("one two three", 8), vec!["one two", "three"]);
        // A word longer than the card is broken rather than left hanging out
        assert!(fold("supercalifragilistic", 8).iter().all(|l| width_of(l) <= 8));
    }
}

/// One recorded step as reported by a page: which pane it came from, what
/// happened, and how the element was addressed (CSS, or a text-anchored
/// XPath). `hint` is the element's visible text, kept as a repair aid.
pub struct RecordedStep {
    pub child: String,
    pub act: String,
    pub sel: String,
    pub value: String,
    pub xpath: bool,
    pub hint: String,
}

#[cfg(test)]
mod far_launch_tests {
    use super::*;

    fn claude() -> crate::profile::ResumeSpec {
        crate::profile::ResumeSpec {
            new_id: vec!["--session-id".into(), "{id}".into()],
            with_id: vec!["--resume".into(), "{id}".into()],
            newest_here: vec!["--continue".into()],
            verify: Some("{home}/.claude/projects/*/{id}.jsonl".into()),
            ..Default::default()
        }
    }
    fn argv(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_string).collect()
    }
    const ID: &str = "11111111-1111-4111-8111-111111111111";

    #[test]
    fn both_process_choices_keep_the_same_new_conversation() {
        let mut spec = claude();
        spec.process_flag = Some("--own-process".into());
        let (line, session) = far_launch(Some(&spec), &argv("cli"), Resume::Fresh);
        let id = session.unwrap().id;
        assert_eq!(line.matches(&id).count(), 2, "both branches must hand over the remembered id: {line}");
        assert!(line.contains(&format!("then cli --session-id {id} --own-process")), "{line}");
        let s = Some("Codex CLI".into());
        let shown = far_launch_line(&argv("codex"), &s, Resume::Fresh, "NEW");
        assert!(shown.contains("--no-daemon"), "the preview hides the process option: {shown}");
    }

    /// A tab on a MicroVM starts its CLI with the arguments a tab here gets:
    /// a new conversation under an id this app chose, so the app knows which
    /// conversation the tab is having without being told
    #[test]
    fn a_new_conversation_is_started_under_our_id_there_too() {
        let (line, session) = far_launch(Some(&claude()), &argv("claude"), Resume::Fresh);
        let s = session.expect("the conversation is not known");
        assert_eq!(s.source, SessionSource::Minted);
        assert_eq!(line, format!("claude --session-id {}", s.id));
    }

    /// The conversation it was having is carried on where it is: the record is
    /// looked for on that machine as the line runs, and when it is gone a new
    /// one starts under the same id -- so the id remembered is right either way
    #[test]
    fn a_conversation_is_resumed_when_its_record_is_there() {
        let had = Session { id: ID.into(), source: SessionSource::Minted };
        let (line, session) = far_launch(Some(&claude()), &argv("claude --model opus"), Resume::Id(had.clone()));
        assert_eq!(session.map(|s| s.id), Some(ID.to_string()));
        assert_eq!(
            line,
            format!(
                "if ls $HOME/.claude/projects/*/{ID}.jsonl >/dev/null 2>&1; \
                 then claude --resume {ID} --model opus; else claude --session-id {ID} --model opus; fi"
            )
        );
    }

    /// An id that is not made of the characters ids are made of does not go
    /// into a pattern the shell expands; it is handed over as a word
    #[test]
    fn an_odd_id_is_not_put_into_the_shell_as_a_pattern() {
        let odd = Session { id: "a b;$(x)".into(), source: SessionSource::Hook };
        let (line, _) = far_launch(Some(&claude()), &argv("claude"), Resume::Id(odd));
        assert_eq!(line, "claude --resume 'a b;$(x)'");
    }

    /// A command that already says how to resume, and a program with no way of
    /// being told a conversation, are typed as they are written
    #[test]
    fn what_carries_nothing_is_typed_as_written() {
        let had = Session { id: ID.into(), source: SessionSource::Minted };
        let (line, session) = far_launch(Some(&claude()), &argv("claude --continue"), Resume::Id(had));
        assert_eq!(line, "claude --continue");
        assert!(session.is_none(), "a conversation it was not given is claimed");
        let (line, session) = far_launch(None, &argv("htop"), Resume::Fresh);
        assert_eq!(line, "htop");
        assert!(session.is_none());
    }

    /// The settings show a far tab's line as the launch types it: the
    /// conversation's arguments included, a new number shown as a word
    #[test]
    fn a_far_tabs_shown_line_is_the_one_typed_there() {
        let spec = Some("claude".to_string());
        let fresh = far_launch_line(&argv("claude"), &spec, Resume::Fresh, "NEW");
        let (typed, _) = far_launch(Tab::resolve_profile(&argv("claude"), &spec).resume.as_ref(), &argv("claude"), Resume::Fresh);
        assert_eq!(typed.split_whitespace().next(), Some("claude"));
        assert!(fresh.contains("NEW"), "{fresh}");
        assert_eq!(far_launch_line(&argv("htop"), &None, Resume::Fresh, "NEW"), "htop");
    }
}

#[cfg(test)]
mod far_hook_tests {
    use std::sync::{Arc, Mutex};

    /// What an AI's hook on another machine says to its terminal is taken off
    /// the stream as a report, and nothing of it is drawn on the screen
    #[test]
    fn a_far_hook_is_taken_off_the_terminal_stream() {
        use base64::Engine as _;
        struct Sink;
        impl std::io::Write for Sink {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                Ok(buf.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let far: super::FarHooks = Arc::new(Mutex::new(Vec::new()));
        let mut p = vt100::Parser::new_with_callbacks(
            4,
            40,
            0,
            super::QueryResponder {
                far_hooks: Arc::clone(&far),
                writer: Arc::new(Mutex::new(Box::new(Sink))),
                bell: Default::default(),
                notes: Default::default(),
                cwd: Default::default(),
                said_machine: Default::default(),
                holding: Default::default(),
                window_title: Default::default(),
                clipboard_writes: false,
                keyboard: Default::default(),
            },
        );
        let body = base64::engine::general_purpose::STANDARD.encode(br#"{"session_id":"abc"}"#);
        let said = format!("before\x1b]7727;shikisha-hook;session;1700000000123;{body}\x07after");
        p.process(said.as_bytes());
        let got = far.lock().unwrap().clone();
        assert_eq!(got.len(), 1, "the report was not taken");
        assert_eq!(got[0].0, "session");
        assert_eq!(got[0].1, 1_700_000_000_123);
        assert_eq!(got[0].2["session_id"], "abc");
        assert!(p.screen().contents().contains("beforeafter"), "the report was drawn on the screen");

        // A kind this app never writes is not a report
        p.process(format!("\x1b]7727;shikisha-hook;rm -rf;0;{body}\x07").as_bytes());
        assert_eq!(far.lock().unwrap().len(), 1);
    }
}

#[cfg(all(test, unix))]
mod unix_command_tests {
    use super::resolve_command;
    use std::os::unix::fs::PermissionsExt as _;

    /// Away from Windows a program is a file that may be run: found in PATH
    /// by its name, taken as written when it has a slash, and a file without
    /// the bit -- or a folder -- is not one
    #[test]
    fn a_program_is_a_file_that_may_be_run() {
        let sh = resolve_command("sh").expect("sh was not found in PATH");
        assert!(sh.is_absolute() && sh.ends_with("sh"), "{}", sh.display());
        assert_eq!(resolve_command("no-such-program-anywhere"), None);
        assert_eq!(resolve_command(""), None);

        let dir = crate::test_temp("resolve-unix");
        std::fs::create_dir_all(&dir).unwrap();
        let tool = dir.join("tool");
        std::fs::write(&tool, "#!/bin/sh\n").unwrap();
        let path = tool.display().to_string();
        assert_eq!(resolve_command(&path), None, "a file nobody may run was taken for a program");
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(resolve_command(&path), Some(tool.clone()));
        assert_eq!(resolve_command(&dir.display().to_string()), None, "a folder was taken for a program");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod width_change {
    //! What Windows' pseudo console sends around a change of width, as it
    //! sent it (`pty_probe --resize`, Windows build 26300, cmd.exe printing
    //! a line of 150 characters and then waiting at its prompt; the folder
    //! names in it replaced by others of the same length). It sends nothing
    //! at the change itself, and lays out its own screen again; what it
    //! writes next puts the cursor where its own laying out left it. The
    //! screen here, laid out again by this side, has to agree, or the next
    //! thing typed lands on the wrong row or column.

    const NARROW_BEFORE: &[u8] = b"\x1b[1t\x1b[6n\x1b[c\x1b[?1004h\x1b[?9001h\x1b[30;1H\x1b[?7l\x1b[?7h\x1b]0;cmd\x1b\\AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBCCCCCCCCCCCCCCCCCCCCCCCCCCCCCC\x0d\x0ashort line\x0d\x0a\x1b]0;cmd\x1b\\\x0d\x0aC:\\work\\projects\\example-app\\checkouts\\feature-branch-folder-xyz>";
    const NARROW_AFTER: &[u8] = b"\x1b[30;16Hecho PROBE_OK\x1b[30;29H\x1b[30;29H\x0d\x0a\x1b]0;cmd\x1b\\PROBE_OK\x0d\x0a\x1b]0;cmd\x1b\\\x0d\x0aC:\\work\\projects\\example-app\\checkouts\\feature-branch-folder-xyz>";
    const WIDE_BEFORE: &[u8] = b"\x1b[1t\x1b[6n\x1b[c\x1b[?1004h\x1b[?9001h\x1b[30;1H\x1b[?7l\x1b[?7h\x1b]0;cmd\x1b\\AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBCCCCCCCCCCCCCCCCCCCCCCCCCCCCCC\x0d\x0ashort line\x0d\x0a\x1b]0;cmd\x1b\\\x0d\x0aC:\\work\\projects\\example-app\\checkouts\\feature-branch-folder-xyz>";
    const WIDE_AFTER: &[u8] = b"\x1b[28;66Hecho PROBE_OK\x1b[28;79H\x1b[28;79H\x0d\x0a\x1b]0;cmd\x1b\\PROBE_OK\x0d\x0a\x1b]0;cmd\x1b\\\x0d\x0aC:\\work\\projects\\example-app\\checkouts\\feature-branch-folder-xyz>";

    fn replay(from: u16, to: u16, before: &[u8], after: &[u8]) -> vt100::Parser {
        let mut p = vt100::Parser::new(30, from, 1000);
        p.screen_mut().set_reflow_keeps_top(true);
        p.process(before);
        p.screen_mut().set_size(30, to);
        p.process(after);
        p
    }

    /// The rows of the screen with something on them, as they read
    fn rows(p: &vt100::Parser) -> Vec<String> {
        p.screen().rows(0, p.screen().size().1).map(|r| r.trim_end().to_string()).filter(|r| !r.is_empty()).collect()
    }

    #[test]
    fn narrowed_the_screen_agrees_with_the_pseudo_console() {
        let p = replay(100, 50, NARROW_BEFORE, NARROW_AFTER);
        let rows = rows(&p);
        let prompt = "C:\\work\\projects\\example-app\\checkouts\\feature-branch-folder-xyz>";
        // The prompt, laid out at fifty, and what was typed after it on the
        // same row -- not over it, and not on a row of its own
        let typed = rows.iter().position(|r| r.ends_with("echo PROBE_OK")).expect("what was typed is not on the screen");
        assert_eq!(format!("{}{}", rows[typed - 1], rows[typed]), format!("{prompt}echo PROBE_OK"), "{rows:#?}");
        assert!(rows.iter().any(|r| r == "PROBE_OK"), "{rows:#?}");
        // The long line laid out at fifty, whole
        let a = rows.iter().position(|r| r.starts_with("AAAA")).expect("the long line is gone");
        assert_eq!(rows[a..a + 3].concat(), format!("{}{}{}", "A".repeat(60), "B".repeat(60), "C".repeat(30)), "{rows:#?}");
    }

    /// The top row is found where its first character is laid out, wide
    /// characters that do not fit at a row's end included
    #[test]
    fn the_top_row_is_found_among_wide_characters() {
        let mut p = vt100::Parser::new(3, 2, 100);
        p.screen_mut().set_reflow_keeps_top(true);
        p.process("あいうえおかきく".as_bytes());
        p.process(b"\x1b[1;1H");
        p.screen_mut().set_size(3, 3);
        let shown: Vec<String> = p.screen().rows(0, 3).map(|r| r.trim_end().to_string()).collect();
        assert_eq!(shown, vec!["か", "き", "く"], "what was on the screen went: {shown:?}");
        assert_eq!(p.screen().cursor_position(), (0, 0));
        // A reset of the screen leaves the kind of terminal as it was
        p.process(b"\x1bc");
        assert!(p.screen().reflow_keeps_top(), "a reset forgot how this terminal lays itself out");
    }

    #[test]
    fn widened_the_screen_agrees_with_the_pseudo_console() {
        let p = replay(50, 100, WIDE_BEFORE, WIDE_AFTER);
        let rows = rows(&p);
        let prompt = "C:\\work\\projects\\example-app\\checkouts\\feature-branch-folder-xyz>";
        assert!(rows.iter().any(|r| *r == format!("{prompt}echo PROBE_OK")), "{rows:#?}");
        assert!(rows.iter().any(|r| r == "PROBE_OK"), "{rows:#?}");
        let a = rows.iter().position(|r| r.starts_with("AAAA")).expect("the long line is gone");
        assert_eq!(rows[a..a + 2].concat(), format!("{}{}{}", "A".repeat(60), "B".repeat(60), "C".repeat(30)), "{rows:#?}");
    }
}
