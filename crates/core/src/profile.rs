//! Agent profiles: declaratively define state-detection rules per tool, in
//! external files. DESIGN.md section 4.3. Users can support a new tool just
//! by editing ./profiles/*.json.

use anyhow::{Context, Result};
use serde::Deserialize;

/// The profile a tab gets when no rule claimed its command: a shell, a build,
/// anything this app has no detection rules for. Named here because "is this
/// tab an AI" is answered by comparing against it
pub const GENERIC: &str = "GENERIC";

/// The raw shape of profiles/*.json
#[derive(Debug, Clone, Deserialize)]
pub struct ProfileFile {
    pub name: String,
    /// Applied when the command name contains this string (case-insensitive)
    #[serde(default)]
    pub command_match: Vec<String>,
    /// Where this CLI's own file lives inside the package it is installed as,
    /// for the CLIs that are a script rather than a program.
    ///
    /// `codex` and `gemini` are both `node` with a file to run, so their
    /// processes are called `node` and the name says nothing. The file does:
    /// `node_modules/@openai/codex/` is that package and nothing else. Written
    /// as a piece of the path, with either slash -- the comparison makes them
    /// agree (see `guest::of_script`)
    #[serde(default)]
    pub script_match: Vec<String>,
    /// Marks in the *window title* that say this CLI is the one running.
    ///
    /// Separate from `title_busy`, which says a turn is running: this says who
    /// is there. Kept in the profile rather than guessed from the CLI's name
    /// because a title is written by whatever is in the tab, and a word that
    /// appears in somebody's question must not rename their tab. Measured:
    /// Claude Code writes `✳ Claude Code` when it starts
    #[serde(default)]
    pub title_match: Vec<String>,
    /// The flags that mean "print one answer and exit" — `claude -p`.
    ///
    /// A one-shot run is a command somebody ran, not a conversation. Without
    /// this, a tab would be marked as an AI for the second one takes, and the
    /// notice that comes with the first AI seen in a tab would fire on it
    #[serde(default)]
    pub one_shot: Vec<String>,
    /// Regex: if it matches the screen, treat as BUSY (in progress)
    #[serde(default)]
    pub busy_patterns: Vec<String>,
    /// Regex: if it matches the screen, treat as QUESTION (waiting on a choice)
    #[serde(default)]
    pub question_patterns: Vec<String>,
    /// Regex: a line the CLI prints about its own usage limit ("you've hit
    /// your limit", "usage limit approaching"). Not a state -- it changes
    /// nothing about busy or done -- but a notice, shown beside the tab while
    /// it is being looked at. Written from what the CLI actually prints, never
    /// guessed: a pattern that matches the wrong line is a warning nobody can
    /// act on
    #[serde(default)]
    pub limit_patterns: Vec<String>,
    /// Regex: how this CLI shows a long paste it has folded up in its input
    /// box ("[Pasted Content 6115 chars]"). A long message is not on screen
    /// in its own words then, and this is what says it is still in the box
    /// after an Enter that started nothing (`send::Landing`). Written from
    /// what the CLI actually draws
    #[serde(default)]
    pub pasted_patterns: Vec<String>,
    /// If the screen doesn't change for this long (ms), treat as done/idle
    #[serde(default = "default_silence_ms")]
    pub silence_ms: u64,
    /// Number of bottom rows excluded from the screen-change check.
    /// Used to ignore status bars (e.g. byobu/tmux, whose clock updates
    /// every second)
    #[serde(default = "default_ignore_bottom_rows")]
    pub ignore_bottom_rows: u16,
    /// Regex: what the CLI draws only as decoration, taken out of every row
    /// before the screen-change check. Codex draws a field of twinkling
    /// braille dots around its input box while its model is Astra, so its
    /// screen never stops moving at rest -- and a screen that never stops is
    /// a tab read as at work forever, which nothing can be handed to
    /// (2026-10-01). Only what is decoration and nothing else: anything that
    /// matches here can no longer show that the tab is at work
    #[serde(default)]
    pub screen_decoration: Option<String>,
    /// How long to wait, after DONE first appears, before it's confirmed as
    /// truly finished.
    ///
    /// AI output can pause mid-stream, so mere silence isn't proof of
    /// completion. It's fine to switch the on-screen display right away
    /// (worst case it just flips back), but handing off to another tab
    /// can't be undone, so only that path waits for confirmation.
    ///
    /// If unset, uses the base config value. Override here only when a
    /// particular AI has its own quirks.
    #[serde(default)]
    pub done_confirm_ms: Option<u64>,
    /// Marks this CLI puts in the *window title* while a turn is running.
    /// Plain text, matched by "the title contains this" -- titles are short,
    /// and a regex that misfires on one costs more than it saves.
    ///
    /// Measured, not guessed (2026-08-31, `pty_probe --watch`): Claude Code
    /// spins `◐ ◑` and rests at `✳`, Codex spins the braille dots and rests
    /// with none, Gemini writes `✦  Working…` and rests at `◇  Ready`.
    ///
    /// Why the title at all, when the screen is already read: the screen is a
    /// reading of drawn output, and it wobbles as lines scroll past. A title
    /// is set on purpose, at the moment the turn starts and the moment it
    /// ends, and it holds still in between. It is the same evidence in a
    /// steadier place -- so a CLI nobody has written screen patterns for still
    /// gets its dot right, as long as it says this much.
    ///
    /// Only "working" and "not working" live here, deliberately. Which kind of
    /// rest a tab is in -- finished a turn, waiting at a prompt, waiting on a
    /// person -- is what the hand-over depends on, and no CLI puts that in its
    /// title. Letting a title claim a resting state would let it say WAIT over
    /// a turn that had just ended, and a turn that ends unnoticed is a rally
    /// that stops.
    ///
    /// There is no list for the other direction, and there does not need to be:
    /// a title with none of these marks in it is a title claiming nothing, and
    /// the screen decides again. `✳`, a dropped spinner and `◇  Ready` are
    /// three spellings of the same silence, and none of them needs configuring.
    #[serde(default)]
    pub title_busy: Vec<String>,
    /// How this CLI carries a conversation across a restart. Absent means it
    /// has none — an editor-style tool with no conversation to keep
    #[serde(default)]
    pub resume: Option<ResumeSpec>,
    /// The keys this CLI takes as "stop what you are doing", by name (`esc`,
    /// `ctrl+c`, `enter`, `tab`), sent in order. The emergency stop presses
    /// them in every tab whose turn is running or whose question is waiting.
    ///
    /// Read from what the CLI itself prints: Claude Code, Codex and Gemini
    /// say "esc to interrupt/cancel" while they work; Aider stops on Ctrl+C.
    /// Empty means the emergency stop has nothing to press here -- the right
    /// answer for a shell, where a Ctrl+C nobody asked for can end a build
    #[serde(default)]
    pub interrupt: Vec<String>,
    /// Programs the CLI keeps running for itself, by file name
    /// (`codex-code-mode-host.exe`). A tab counts what is still alive in its
    /// job after a turn as background work; a helper the CLI leaves up for
    /// minutes after it ran a command is not work anybody started, and without
    /// this the tab read as busy in the background after every command.
    /// Measured, never guessed: a name here hides that program's work for good
    #[serde(default)]
    pub helpers: Vec<String>,
    /// The folder this CLI reads skills from (`{home}/.claude/skills`), for
    /// the skill that teaches it to ask another tab (see `skill`). Absent:
    /// this CLI has none, and the @ list says so instead of offering it
    #[serde(default)]
    pub skills: Option<String>,
    /// Words added to the command when this app opens the tab itself
    /// (`open_ai_tab`: one AI handing work to another) rather than a person
    /// typing the command into a tab of their own.
    ///
    /// Such a tab is typed into by the app as soon as it is up, with nobody
    /// reading what it shows first. A CLI that opens on a question of its own
    /// -- Codex's "Update available: update now?" -- has the handed-over
    /// work typed into that question, and the Enter that sends it answers
    /// yes: the CLI updates itself, which nobody asked for, and the work is
    /// lost. The words here are the CLI's own way of not asking at start. A
    /// tab a person opens is not given them: there the question is theirs
    #[serde(default)]
    pub opened_args: Vec<String>,
    /// This CLI follows pasted text only when words typed at its prompt ask it
    /// to: what arrives as a paste it holds at arm's length, as something the
    /// person may not have written. So work handed to it (`orch`) is asked for
    /// in one typed line before the brief is pasted. Measured, not assumed:
    /// Claude Code does this; Codex drops typed words that share a write with
    /// a paste, so it must not be given one
    #[serde(default)]
    pub paste_needs_typed_request: bool,
    /// This CLI draws a dialog in place of its prompt, and never with its
    /// own "at work" mark (`busy_patterns`) on a line below it: words like a
    /// question with that mark below them are output it is working through.
    /// Claude Code: a tab running a command was told to be waiting on a
    /// person 33 times in as many seconds (2026-12-02). Not every CLI: Gemini
    /// draws "Waiting for user confirmation" under its dialog, and that is a
    /// busy pattern of its
    #[serde(default)]
    pub busy_below_is_output: bool,
    /// Where the person reads how to install this CLI, for a tab that could
    /// not start because it is not on this PC. The maker's own page: this app
    /// does not install anybody's program on this PC for them
    #[serde(default)]
    pub install_url: Option<String>,
    /// The line that installs this CLI on a fresh Linux machine, as its maker
    /// says to: what a MicroVM made for a project is given when somebody
    /// chose this AI for it. A machine this app made for the person, on their
    /// word, is not their PC -- and a machine with no AI on it is a machine
    /// nobody works in. Absent is an AI that is not offered there
    #[serde(default)]
    pub install_on_linux: Option<String>,
    /// A shell line that succeeds when this CLI is signed in on a Linux
    /// machine: its credentials file where it keeps one, or the key in the
    /// environment it reads. Run in a login shell on a MicroVM checkout
    /// before a worktree is copied from it, because a copy made before the
    /// sign-in has none. Absent is a CLI whose sign-in cannot be looked for
    #[serde(default)]
    pub signed_in_on_linux: Option<String>,
    /// A shell line that succeeds once the CLI has been through its first-run
    /// questions there, sign-in included. A CLI can hold its credentials
    /// before it has written down that it is set up -- Claude Code says "Login
    /// successful" and then asks about security and trust -- and a machine
    /// copied in between starts the copy's CLI on its first run again, sign-in
    /// and all. Absent is a CLI with nothing more than its sign-in to wait for
    #[serde(default)]
    pub set_up_on_linux: Option<String>,
    /// The command that signs this CLI in on a Linux machine with no browser
    /// of its own, when its first run cannot: one that prints an address and
    /// a code to enter on another device. Run in a tab of its own on a
    /// MicroVM checkout while the sign-in step is open. Absent is a CLI whose
    /// own first run signs it in there (Claude Code prints an address and
    /// asks for the code the browser gives back)
    #[serde(default)]
    pub login_on_linux: Option<String>,
}

/// An AI that can be installed on a MicroVM: its command, what it is called,
/// and the line that installs it
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct MachineAi {
    pub key: String,
    pub name: String,
    pub install: String,
    /// The line that says whether it is signed in there, when the profile
    /// knows one (`ProfileFile::signed_in_on_linux`)
    pub signed_in: Option<String>,
    /// The line that says whether it has been through its first run there
    /// (`ProfileFile::set_up_on_linux`)
    pub set_up: Option<String>,
    /// The command that signs it in there, when its first run cannot
    /// (`ProfileFile::login_on_linux`)
    pub login: Option<String>,
}

/// The AIs a MicroVM can be given, as the profiles say, in their order
pub fn machine_ais() -> Vec<MachineAi> {
    files()
        .into_iter()
        .filter_map(|pf| {
            let key = pf.command_match.first()?.trim().to_string();
            let install = pf.install_on_linux?.trim().to_string();
            let signed_in = pf.signed_in_on_linux.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
            let set_up = pf.set_up_on_linux.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
            let login = pf.login_on_linux.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
            (!key.is_empty() && !install.is_empty()).then_some(MachineAi { key, name: pf.name, install, signed_in, set_up, login })
        })
        .collect()
}

/// The AI a command names, among those a MicroVM can be given
pub fn machine_ai(key: &str) -> Option<MachineAi> {
    machine_ais().into_iter().find(|a| a.key.eq_ignore_ascii_case(key.trim()))
}

/// The line that installs the AI a command names, on a MicroVM
pub fn install_on_linux(key: &str) -> Option<String> {
    machine_ais().into_iter().find(|a| a.key.eq_ignore_ascii_case(key.trim())).map(|a| a.install)
}

/// Where to read how to install the program a command starts, when a profile
/// knows it
pub fn install_url_for(prog: &str) -> Option<String> {
    let leaf = std::path::Path::new(prog.trim())
        .file_stem()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if leaf.is_empty() {
        return None;
    }
    files()
        .into_iter()
        .find(|pf| pf.command_match.iter().any(|m| m.trim().eq_ignore_ascii_case(&leaf)))
        .and_then(|pf| pf.install_url)
        .map(|u| u.trim().to_string())
        .filter(|u| u.starts_with("https://"))
}

/// The bytes a list of key names stands for, in order.
///
/// Names rather than escape codes, so a profile stays readable by the person
/// editing it; a small fixed vocabulary, so a typo is an error at load time
/// rather than a stray character typed into a working AI.
pub fn key_bytes(names: &[String]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    for name in names {
        let n = name.trim().to_ascii_lowercase();
        let bytes: &[u8] = match n.as_str() {
            "esc" | "escape" => b"\x1b",
            "enter" | "return" => b"\r",
            "tab" => b"\t",
            _ => match n.strip_prefix("ctrl+").map(str::as_bytes) {
                Some([c]) if c.is_ascii_lowercase() => {
                    out.push(c & 0x1f);
                    continue;
                }
                _ => anyhow::bail!(crate::i18n::tp("err.profile.bad_key", &[("name", name)])),
            },
        };
        out.extend_from_slice(bytes);
    }
    Ok(out)
}

/// Everything about picking a conversation back up, as data.
///
/// Which arguments to pass is a fact about a CLI, not about this app, and CLIs
/// change theirs between releases. Keeping it in the profile means a new
/// release is a text edit rather than a build.
///
/// **The program is never named here.** These are arguments added to the
/// command the tab already runs, so a profile can change how a CLI is asked to
/// resume but can never point the tab at a different program. That is what
/// makes it safe to run one unattended, with no approval to click.
#[derive(Debug, Clone, Deserialize, Default)]
pub struct ResumeSpec {
    /// A boolean CLI option that gives this tab its own process. Added only
    /// when the installed program advertises it in --help, so older CLIs
    /// still start. The launch preview uses the same check as the launch.
    #[serde(default)]
    pub process_flag: Option<String>,
    /// Explicit connection options that must not be overridden by the above.
    #[serde(default)]
    pub process_unless: Vec<String>,
    /// Arguments that hand OUR id over at launch, for CLIs that accept one.
    /// The strongest form: nothing has to be attributed afterwards
    #[serde(default)]
    pub new_id: Vec<String>,
    /// Arguments that resume a conversation we know the id of
    #[serde(default)]
    pub with_id: Vec<String>,
    /// Arguments that continue whatever ran here last. A guess by definition —
    /// used only when this folder and CLI belong to exactly one tab
    #[serde(default)]
    pub newest_here: Vec<String>,
    /// Where this CLI keeps its own record of conversations, for CLIs that
    /// won't take an id and can't be hooked
    #[serde(default)]
    pub record: Option<RecordSpec>,
    /// Where the record of ONE conversation lives, as a path with `{id}` in
    /// it. Checked before resuming, so a conversation that has been deleted
    /// produces a sentence a person can act on instead of whatever the CLI
    /// says when handed an id it has never heard of. `*` stands for one
    /// folder name, and `{id:8}` for the id's first eight characters, for a
    /// CLI that names the file by the head of the id
    #[serde(default)]
    pub verify: Option<String>,
    /// How to ask this CLI to report its conversation as it starts
    #[serde(default)]
    pub hook: Option<HookSpec>,
    /// How to read a person's requests out of that record, for the folder's
    /// own name and summary (`crate::asks`). Nothing is installed anywhere to
    /// get them: the CLI already writes them down, and `verify` already says
    /// where
    #[serde(default)]
    pub asks: Option<AskSpec>,
}

/// How to tell a person's own words apart from everything else a CLI writes
/// into its record of a conversation.
///
/// A record holds far more than what was typed: what tools returned, what the
/// app injected, what the CLI told itself. Those arrive under the same `user`
/// as the person's words -- a tool's answer is written as something the model
/// was told -- so telling them apart is the whole job, and it is done from
/// here rather than in code, because each CLI writes them differently and a
/// new CLI is a file, not a release.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct AskSpec {
    /// Where the line says whose words these are (a JSON pointer)
    pub role_at: String,
    /// Whose words count. A person's
    pub role: String,
    /// Where the words themselves are (a JSON pointer)
    pub text_at: String,
    /// The kinds of content block that hold a person's words, where they come
    /// in blocks rather than as one string -- beside a picture, say. Empty
    /// means they only ever come as a string
    #[serde(default)]
    pub parts: Vec<String>,
    /// Pointers that, where they hold anything true, mean the line is not a
    /// person speaking however it is labelled
    #[serde(default)]
    pub skip_when: Vec<String>,
    /// Where the line says what kind of line it is (a JSON pointer), for a
    /// CLI that keeps more than the conversation in its record under the same
    /// role. Claude Code also writes down each message as it went to the model
    /// (`api-request-blob`): the person's words a second time, and words of
    /// the CLI's own -- a stop hook's reason, a tool's note -- that nobody typed
    #[serde(default)]
    pub kind_at: Option<String>,
    /// The kind of line a person's words are in, where `kind_at` is given
    #[serde(default)]
    pub kind: Option<String>,
}

/// A CLI's own record of its conversations, as far as we need to read it:
/// one file per conversation, the first line of which says which one it is.
#[derive(Debug, Clone, Deserialize)]
pub struct RecordSpec {
    /// Folder to look in. `{home}` is the user's home folder
    pub dir: String,
    /// Field holding the conversation id, in the first line's JSON.
    /// A dotted path steps into nested objects
    pub id: String,
    /// Field holding the folder that conversation was started in
    pub cwd: String,
    /// The record marks the two ends of every turn, and nothing else starts
    /// one: a turn it says began and has not ended is work, whatever the
    /// screen shows (see [`crate::reader::last_turn_mark`]). Only for a CLI
    /// that keeps to that -- Codex does; Claude Code files its own commands
    /// (`/model`, `/clear`) as things the person said, with no end after them,
    /// so a turn read off its record could begin and never end
    #[serde(default)]
    pub turns: bool,
}

/// How to ask a CLI to report on itself, by writing into its own config.
///
/// Two different things are asked for, which is why there are two lists. One
/// is a fact we cannot get any other way (which conversation this is). The
/// other is the tab's state — which we *can* get by reading the screen, and
/// read far better from the CLI itself: a hook fires the instant a turn
/// begins, a permission dialog opens, or a turn ends, in any language, under
/// any theme, whether or not the CLI happened to draw a word we know.
#[derive(Debug, Clone, Deserialize)]
pub struct HookSpec {
    /// The CLI's hook config file. `{home}` is the user's home folder
    pub file: String,
    /// The shape of that file. Two are known; both are JSON
    pub format: HookFormat,
    /// The events to register for. One is usually enough — the moment a
    /// conversation starts — but a CLI may name it differently
    #[serde(default)]
    pub events: Vec<String>,
    /// The events that ARE the state, and the state each one means:
    /// `{"UserPromptSubmit": "BUSY", "PermissionRequest": "QUESTION",
    /// "Stop": "DONE"}`. Which event means what is a fact about a CLI, so it
    /// belongs in the profile with the rest of them — nothing here is named
    /// in the app
    #[serde(default)]
    pub states: std::collections::BTreeMap<String, String>,
    /// The events that say a helper the CLI runs on the side -- a subagent --
    /// began or ended: `{"SubagentStart": "up", "SubagentStop": "down"}`.
    /// Such a helper can outlive the turn that started it, and while it runs
    /// the tab is still at work behind its prompt; nothing on the screen or in
    /// the tab's processes says so, because the helper runs inside the CLI
    #[serde(default)]
    pub helpers: std::collections::BTreeMap<String, String>,
    /// The event a turn ends at, when the CLI lets a hook hold the end back
    /// and tell it to go on: `"Stop"`. Where it is named, a tab that was
    /// asked something by another tab is asked there for one short line for
    /// the chat (`agenthook::LINE_ARG`). Absent: the answer's line is taken
    /// from its first sentence
    #[serde(default)]
    pub turn_end: Option<String>,
    /// The event a turn begins at, when the CLI takes what a hook prints
    /// there as something to know before it answers: `"UserPromptSubmit"`.
    /// Where it is named, a tab is told there -- once -- what this app
    /// changed under it since it last looked, such as the name of the branch
    /// it is on (`agenthook::NOTICE_ARG`). Absent: it is not told
    #[serde(default)]
    pub turn_start: Option<String>,
    /// The events that say the CLI asked the person something without
    /// stopping its turn, and the tool it asks with:
    /// `{"PreToolUse": "request_user_input_async"}`. The turn goes on while
    /// the question waits, so nothing else the CLI reports says a person is
    /// wanted. Written with a matcher on the tool's name, so the hook runs
    /// for that tool alone and not for every command the CLI runs
    #[serde(default)]
    pub asks: std::collections::BTreeMap<String, String>,
    /// What this CLI counts a hook's patience in. Absent is seconds, which is
    /// what most of them use -- and getting it wrong is not a rounding error:
    /// three seconds written where three milliseconds was meant kills every
    /// hook before it can run
    #[serde(default)]
    pub timeout_unit: TimeoutUnit,
    /// How the CLI is told that a hook written into its file is one the
    /// person agreed to. Absent: it runs whatever the file says
    #[serde(default)]
    pub trust: Option<HookTrust>,
    /// The oldest version of the CLI the entry may be written for
    /// (`"2.1.139"`), where an older one is harmed by it rather than merely
    /// not helped: one that does not know the way the entry is written, or
    /// that throws its whole settings file away over an event it has no
    /// name for. Asked of the CLI itself (`--version`) before writing.
    /// Absent: written for any version
    #[serde(default)]
    pub needs: Option<String>,
}

/// How a CLI that holds new hooks back until they are approved has one
/// approved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HookTrust {
    /// Codex CLI (0.155, measured 2026-09-30) runs a hook from its
    /// hooks.json only once the approval of that very hook is in its
    /// config.toml, and says "untrusted" of it until then. The approval is
    /// written by Codex itself, asked through `codex app-server`
    /// (`agenthook::trust`), so what it is computed from is Codex's business
    CodexAppServer,
}

/// What a CLI counts a hook's patience in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TimeoutUnit {
    #[default]
    Seconds,
    /// Measured against Gemini CLI 0.58 on Windows, which answered a timeout
    /// of `3` with "Hook timed out after 3ms"
    Milliseconds,
}

impl TimeoutUnit {
    /// A number of seconds, written the way this CLI reads one.
    pub fn from_seconds(self, seconds: u32) -> u32 {
        match self {
            Self::Seconds => seconds,
            Self::Milliseconds => seconds * 1_000,
        }
    }
}

/// How a CLI spells one hook handler.
///
/// Every known format groups the same way — `hooks.<Event>` is a list of
/// groups, each with a `hooks` list of handlers — and they differ only in how
/// the command is written. That difference matters: a handler that takes a
/// single command line has to have the path quoted, and a path with a space in
/// it is the normal case on Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HookFormat {
    /// `{ "type": "command", "command": "<program>", "args": [...] }`
    Args,
    /// `{ "type": "command", "command": "<one command line>" }`
    Shell,
    /// The same one command line, with **nothing quoted**.
    ///
    /// Two CLIs need this, for two different reasons that come to the same
    /// answer. Codex CLI splits the line itself, so a quote is part of the
    /// path it looks for and the program is never found. Gemini CLI hands the
    /// line to a shell, which strips the outer quotes and is left with a
    /// broken one. Either way the path has to be written in a form that has no
    /// space in it to begin with (see `agenthook::spaceless`).
    ///
    /// Measured on Windows — Codex CLI 0.150/0.151: a quoted path never ran,
    /// the same path bare ran, a bare path containing a space never ran.
    /// Gemini CLI 0.58: a quoted path was reported as failed, a bare path with
    /// a space **was reported as succeeded and did nothing at all**, and only
    /// the space-free spelling ran. The silent one is why this is not left to
    /// chance
    Bare,
}

fn default_silence_ms() -> u64 {
    2000
}

fn default_ignore_bottom_rows() -> u16 {
    2
}

/// Default wait time before response completion is confirmed.
///
/// The cost of waiting is only a few seconds' delay in hand-off, which
/// doesn't compare to the damage of jumping the gun and handing off a
/// mid-response answer. Err on the long side.
pub const DEFAULT_DONE_CONFIRM_MS: u64 = 10_000;

/// A compiled profile
pub struct Profile {
    pub name: String,
    pub busy: Vec<regex::Regex>,
    pub question: Vec<regex::Regex>,
    /// Lines about the CLI's usage limit (see `ProfileFile::limit_patterns`)
    pub limit: Vec<regex::Regex>,
    /// A paste folded up in the input box (see `ProfileFile::pasted_patterns`)
    pub pasted: Vec<regex::Regex>,
    /// Title marks. Plain text on purpose (see `ProfileFile::title_busy`)
    pub title_busy: Vec<String>,
    pub silence_ms: u64,
    pub ignore_bottom_rows: u16,
    /// Decoration left out of the screen-change check (see `ProfileFile::screen_decoration`)
    pub decoration: Option<regex::Regex>,
    pub done_confirm_ms: Option<u64>,
    pub resume: Option<ResumeSpec>,
    /// What the emergency stop presses here (see `ProfileFile::interrupt`),
    /// already as bytes. Empty: nothing
    pub interrupt: Vec<u8>,
    /// The CLI's own helper programs (see `ProfileFile::helpers`)
    pub helpers: Vec<String>,
    /// Where this CLI reads skills from (see `ProfileFile::skills`)
    pub skills: Option<String>,
    /// Typed words go before a paste (see `ProfileFile::paste_needs_typed_request`)
    pub typed_request: bool,
    /// See `ProfileFile::busy_below_is_output`
    pub busy_below_is_output: bool,
}

impl Profile {
    /// Generic fallback for when nothing matches any profile
    /// (judged only by the silence timer, bell, and process exit).
    pub fn generic() -> Self {
        Self {
            name: GENERIC.into(),
            busy: Vec::new(),
            question: Vec::new(),
            limit: Vec::new(),
            pasted: Vec::new(),
            title_busy: Vec::new(),
            silence_ms: default_silence_ms(),
            ignore_bottom_rows: default_ignore_bottom_rows(),
            decoration: None,
            done_confirm_ms: None,
            resume: None,
            interrupt: Vec::new(),
            helpers: Vec::new(),
            skills: None,
            typed_request: false,
            busy_below_is_output: false,
        }
    }

    pub fn compile(f: ProfileFile) -> Result<Self> {
        let compile_all = |patterns: &[String]| -> Result<Vec<regex::Regex>> {
            patterns
                .iter()
                .map(|p| {
                    regex::Regex::new(p).with_context(|| {
                        crate::i18n::tp("err.profile.bad_regex", &[("p", p)])
                    })
                })
                .collect()
        };
        Ok(Self {
            busy: compile_all(&f.busy_patterns)?,
            question: compile_all(&f.question_patterns)?,
            limit: compile_all(&f.limit_patterns)?,
            pasted: compile_all(&f.pasted_patterns)?,
            title_busy: f.title_busy,
            silence_ms: f.silence_ms,
            done_confirm_ms: f.done_confirm_ms,
            ignore_bottom_rows: f.ignore_bottom_rows,
            decoration: compile_all(f.screen_decoration.as_slice())?.pop(),
            resume: f.resume,
            interrupt: key_bytes(&f.interrupt)?,
            helpers: f.helpers,
            skills: f.skills,
            typed_request: f.paste_needs_typed_request,
            busy_below_is_output: f.busy_below_is_output,
            name: f.name,
        })
    }
}

/// Search beside the exe (portable layout) first, then directly under the
/// current directory.
fn candidate_dirs() -> Vec<std::path::PathBuf> {
    let mut dirs = vec![crate::config::shipped_dir().join("profiles")];
    // Also check beside the config file (so it's found even in setups where
    // the exe and data live in different places)
    if let Some(d) = crate::config::config_file_path().parent() {
        dirs.push(d.join("profiles"));
    }
    // Last, the working directory: how a dev build finds the shipped profiles,
    // and how a test does when it is run from the repository
    dirs.push(std::path::PathBuf::from("profiles"));
    #[cfg(test)]
    dirs.push(crate::repo_root().join("profiles"));
    dirs
}

/// Read lazily in search order, so a single lookup stops at its first match.
fn profile_files(dirs: Vec<std::path::PathBuf>) -> impl Iterator<Item = (std::path::PathBuf, ProfileFile)> {
    dirs.into_iter()
        .filter_map(|dir| std::fs::read_dir(dir).ok())
        .flat_map(|entries| entries.flatten())
        .filter_map(|entry| {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) != Some("json") { return None; }
            let text = std::fs::read_to_string(&path).ok()?;
            Some((path, parse_file(&text)?))
        })
}

fn find_profile<F>(pred: F) -> Option<Profile>
where F: Fn(&std::path::Path, &ProfileFile) -> bool,
{
    profile_files(candidate_dirs()).find_map(|(path, pf)| {
        pred(&path, &pf).then(|| Profile::compile(pf).ok()).flatten()
    })
}

/// One profile file's text, read the way a person may have saved it.
///
/// Notepad and PowerShell put a byte-order mark in front when told "UTF-8",
/// which JSON does not allow; a profile written that way was skipped as if
/// the file were not there
fn parse_file(text: &str) -> Option<ProfileFile> {
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

/// Every profile there is, one per file, nearest folder first.
///
/// For the settings screen, which has to show what could be set up rather than
/// answer a question about one command. A name is only listed once, so a
/// profile beside the exe hides one further away — the same precedence the
/// lookups use
/// The profile files as written, before compiling. The Vault needs what the
/// compiled `Profile` throws away -- the command that launches this CLI and
/// the raw glob where it keeps its records -- so it reads the files directly.
/// Deduplicated by name, nearest source winning, the same as `all()`
pub fn files() -> Vec<ProfileFile> {
    let mut seen = std::collections::HashSet::new();
    profile_files(candidate_dirs()).filter_map(|(_, pf)| {
        seen.insert(pf.name.clone()).then_some(pf)
    }).collect()
}

pub fn all() -> Vec<Profile> {
    let mut seen = std::collections::HashSet::new();
    profile_files(candidate_dirs()).filter_map(|(_, pf)| {
        if seen.contains(&pf.name) { return None; }
        let p = Profile::compile(pf).ok()?;
        seen.insert(p.name.clone());
        Some(p)
    }).collect()
}

/// Return the profile matching the command name; falls back to generic if
/// none match.
pub fn load_for_command(cmd: &str) -> Profile {
    let needle = std::path::Path::new(cmd)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(cmd)
        .to_lowercase();
    find_profile(|_, pf| {
        pf.command_match
            .iter()
            .any(|m| needle.contains(&m.to_lowercase()))
    })
    .unwrap_or_else(Profile::generic)
}

/// Load a profile by explicit name (the file name, or its `name` field).
/// Used by config.json's tab definition "profile": "claude" (for cases like
/// an AI over ssh, where the command name alone can't identify it).
pub fn load_by_name(name: &str) -> Profile {
    let needle = name.to_lowercase();
    find_profile(|path, pf| named(path, pf, &needle)).unwrap_or_else(Profile::generic)
}

/// The profile file of that name as it is written, not made ready to read a
/// screen with: for what only needs a field of it. Making one ready builds
/// every pattern in it, and the skills list asks for three of them every few
/// seconds
pub fn file_by_name(name: &str) -> Option<ProfileFile> {
    let needle = name.to_lowercase();
    profile_files(candidate_dirs()).find_map(|(path, pf)| named(&path, &pf, &needle).then_some(pf))
}

/// Whether a profile file answers to `needle` (lower case): by its file's
/// name or by the name written in it
fn named(path: &std::path::Path, pf: &ProfileFile, needle: &str) -> bool {
    path.file_stem()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.to_lowercase() == needle)
        || pf.name.to_lowercase() == needle
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovery_keeps_directory_priority_and_skips_unreadable_profiles() {
        let dir = crate::test_temp("profile-discovery");
        let near = dir.join("near");
        let far = dir.join("far");
        std::fs::create_dir_all(&near).unwrap();
        std::fs::create_dir_all(&far).unwrap();
        std::fs::write(near.join("one.json"), "\u{feff}{\"name\":\"near\"}").unwrap();
        std::fs::write(near.join("broken.json"), "{unfinished").unwrap();
        std::fs::write(near.join("ignored.txt"), "{\"name\":\"ignored\"}").unwrap();
        std::fs::write(far.join("two.json"), "{\"name\":\"far\"}").unwrap();
        let found: Vec<_> = profile_files(vec![dir.join("absent"), near, far]).map(|(_, p)| p.name).collect();
        assert_eq!(found, ["near", "far"]);
    }

    /// A profile saved by a Windows editor is still a profile.
    #[test]
    fn a_profile_saved_by_a_windows_editor_is_read() {
        let text = std::fs::read_to_string(crate::repo_root().join("profiles/claude.json")).unwrap();
        let plain = parse_file(&text).expect("the bundled profile cannot be read");
        let marked = parse_file(&format!("\u{feff}{text}")).expect("with a BOM it cannot be read");
        assert_eq!(marked.name, plain.name);
    }

    fn names(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn interrupt_key_names_become_the_bytes_a_terminal_sends() {
        assert_eq!(key_bytes(&names(&["esc"])).unwrap(), b"\x1b");
        assert_eq!(key_bytes(&names(&["ctrl+c"])).unwrap(), b"\x03");
        assert_eq!(key_bytes(&names(&["Esc", "enter"])).unwrap(), b"\x1b\r");
        assert_eq!(key_bytes(&names(&["tab"])).unwrap(), b"\t");
        assert!(key_bytes(&[]).unwrap().is_empty());
    }

    #[test]
    fn a_key_name_nobody_defined_is_refused_at_load() {
        assert!(key_bytes(&names(&["ctrl+shift+c"])).is_err());
        assert!(key_bytes(&names(&["escape key"])).is_err());
        assert!(key_bytes(&names(&["ctrl+1"])).is_err());
    }

    #[test]
    fn a_profile_without_interrupt_compiles_to_nothing_to_press() {
        let f: ProfileFile = serde_json::from_str(r#"{"name":"x"}"#).unwrap();
        assert!(Profile::compile(f).unwrap().interrupt.is_empty());
        let f: ProfileFile =
            serde_json::from_str(r#"{"name":"x","interrupt":["esc"]}"#).unwrap();
        assert_eq!(Profile::compile(f).unwrap().interrupt, b"\x1b");
        let f: ProfileFile =
            serde_json::from_str(r#"{"name":"x","interrupt":["f13"]}"#).unwrap();
        assert!(Profile::compile(f).is_err());
    }

    /// The shipped profiles are the spec: each AI's stop key is written down,
    /// and the one that quits on a second Ctrl+C is not given Esc by mistake
    #[test]
    fn shipped_profiles_name_a_stop_key_each() {
        for (file, want) in [
            ("claude", b"\x1b".as_slice()),
            ("codex", b"\x1b".as_slice()),
            ("gemini", b"\x1b".as_slice()),
            ("aider", b"\x03".as_slice()),
        ] {
            let text = std::fs::read_to_string(crate::repo_root().join(format!("profiles/{file}.json"))).unwrap();
            let f: ProfileFile = serde_json::from_str(&text).unwrap();
            assert_eq!(Profile::compile(f).unwrap().interrupt, want, "{file}");
        }
    }

    /// What was measured about each CLI's hooks, kept where changing the
    /// profile will trip over it.
    ///
    /// A hook written in the wrong dialect does not fail loudly -- it is
    /// accepted and never runs -- so nothing here can be left to be noticed
    /// later by somebody wondering why a dot stopped moving
    #[test]
    fn each_profile_asks_for_hooks_the_way_that_cli_reads_them() {
        let hook_of = |file: &str| {
            let text =
                std::fs::read_to_string(crate::repo_root().join(format!("profiles/{file}.json")))
                    .unwrap();
            let f: ProfileFile = serde_json::from_str(&text).unwrap();
            Profile::compile(f).unwrap().resume.unwrap().hook.unwrap()
        };

        // Seconds, and a program named separately from its arguments
        let claude = hook_of("claude");
        assert_eq!(claude.format, HookFormat::Args);
        assert_eq!(claude.timeout_unit, TimeoutUnit::Seconds);

        // Seconds, and one command line it splits itself
        let codex = hook_of("codex");
        assert_eq!(codex.format, HookFormat::Bare);
        assert_eq!(codex.timeout_unit, TimeoutUnit::Seconds);

        // Measured against Gemini CLI 0.58 on Windows: one command line handed
        // to a shell, which cannot be quoted, and a patience counted in
        // milliseconds -- a `3` there came back as "Hook timed out after 3ms"
        let gemini = hook_of("gemini");
        assert_eq!(gemini.format, HookFormat::Bare);
        assert_eq!(gemini.timeout_unit, TimeoutUnit::Milliseconds);
        assert_eq!(gemini.timeout_unit.from_seconds(3), 3_000);
        // The four events it has are the four it has: no permission event and
        // no failure event, so those two states stay with the screen reading
        assert_eq!(gemini.events, ["BeforeAgent"], "the session id is reported at the first signal");
        assert_eq!(gemini.states.get("BeforeAgent").map(String::as_str), Some("BUSY"));
        assert_eq!(gemini.states.get("AfterAgent").map(String::as_str), Some("DONE"));
        for named in gemini.states.keys() {
            assert!(
                ["BeforeAgent", "AfterAgent", "BeforeTool", "AfterTool"].contains(&named.as_str()),
                "that event does not exist: {named}"
            );
        }
    }
}
