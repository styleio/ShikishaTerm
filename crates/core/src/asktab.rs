//! Asking another tab, and waiting for what it says back.
//!
//! `send_to_tab` puts words in front of another AI and returns at once, which
//! is right for a script with hooks to catch the answer and wrong for an AI
//! that wants the answer as the result of the call it made. `ask_tab` is the
//! second shape: the call stays open until the tab it went to has finished,
//! and what comes back is that tab's reply.
//!
//! **Why it is answered here and not in Lua.** A call through the pipe is
//! carried out on the main loop, and a primitive that stops to wait stops the
//! loop with it -- every screen, every detector, including the one that would
//! notice the other tab had finished. So the call is taken apart: Lua checks
//! it may be made (the permission table, the tab existing), the loop keeps the
//! line's answer channel, and a tick at a time looks at the other tab until
//! there is something to say.
//!
//! **Where the reply comes from.** The CLI's own record of the conversation,
//! read the way the reader (📖) reads it -- not the screen, which is a
//! picture of the reply cut to the window's width and wrapped in the tool's
//! own frame. A tab on another machine is read from the record kept there,
//! a look at a time on a thread of its own ([`FarRead`]). A tab whose profile
//! names no record, or whose machine has none by that name, falls back to the
//! screen.
//!
//! **The line for the chat.** Every ask carries a short line said beside it
//! (`crate::convo::confer`), and so does every answer. The answer's is asked
//! for when the tab ends its turn: a stop hook of this app's holds the end
//! back once, with the reply the tab just gave kept as the answer, and the
//! tab replies with the line alone ([`Ask::held`]). Taking the line from a
//! second message rather than from a command the tab runs keeps the answer
//! whole: an AI that ran a command after answering would say a word more
//! about it, and that word would be what the record calls its last.
//!
//! **What is never lost.** The caller may stop holding the line: its client
//! has a timeout of its own, or a person pressed Esc. The other tab goes on
//! working all the same, and when it finishes its reply goes into the
//! caller's inbox, and the caller is told so once it is free to read it.

use std::path::Path;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::detect::TabState;
use crate::reader::Who;
use crate::tab::Tab;

/// How long a caller is held when it names no time of its own. Shorter than
/// the hour this app writes into a CLI's settings for the call, so the answer
/// "still working" arrives before the client gives up on the line
pub const DEFAULT_WAIT: Duration = Duration::from_secs(50 * 60);

/// How long the pipe itself holds a line open for this one call. Longer than
/// anything a caller may ask for; the loop is what decides when to answer
pub const LINE_HOLD: Duration = Duration::from_secs(6 * 60 * 60);

/// The commands answered once another tab has finished, which can be an hour
/// of work: the pipe holds their line for [`LINE_HOLD`], and the `shikisha`
/// command gives them a wait shorter than an AI's shell will sit through
pub const HELD: [&str; 3] = ["ask_tab", "tab_run", "browser_do"];

/// A finished-looking tab has to stay finished this long before it counts. A
/// turn has quiet moments -- between a tool and the next thought -- that the
/// detector can read as the end
const SETTLE: Duration = Duration::from_millis(1500);

/// With no record to read, the screen is read instead once the tab has been
/// quiet this long
const SCREEN_SETTLE: Duration = Duration::from_secs(3);

/// How long a tab may sit with background work after its turn before the reply
/// it has written is taken as its answer. An AI that put a wait in the
/// background comes back and says more when it finishes; a tab that keeps a
/// server running never will, and the caller should not be held for an hour
/// on a reply that is already written
const BACKGROUND_GRACE: Duration = Duration::from_secs(180);

/// How long a tab that has said something so far ([`Ask::so_far`]) must stay
/// finished before what it said last is its answer. A helper coming back
/// wakes its AI a moment after the helper ends, and the tab reads as finished
/// in between (measured 2026-10-19: 0.4 s)
const SO_FAR_SETTLE: Duration = Duration::from_secs(10);

/// How long a tab that has said something so far may sit at rest with work
/// other than helpers still running behind its prompt, saying nothing more,
/// before what it said last is taken as its answer. A helper says when it is
/// back, and is waited for; a command left running may be a server that
/// never ends
const LEFT_RUNNING: Duration = Duration::from_secs(30 * 60);

/// How long a tab that keeps a record may sit finished without the record
/// giving its turn an answer, before its screen is taken instead. The record
/// catches up within seconds of a turn's end; one that has not in two minutes
/// will not, and an ask left waiting on it never ends (a turn whose answer was
/// cut short by the person speaking again, a CLI that filed it in a shape not
/// read here)
const RECORD_GIVES_NONE: Duration = Duration::from_secs(120);

/// How often the record is read for the answer while the tab sits finished.
/// The answer is written within moments of the end, and a second late is
/// nothing; a read every tick is a page of the record five times a second
const RECORD_SETTLED_AGAIN: Duration = Duration::from_secs(1);

/// A tab that never looked busy after being sent something is taken to have
/// started (and finished) quickly once this has passed
const NEVER_SEEN_BUSY: Duration = Duration::from_secs(8);

/// How often the record is looked at for the turn's end while the tab still
/// reads as busy. The record is the CLI's own word and costs a file read, so
/// not every tick; a few seconds late on an answer the screen held back for
/// hours is nothing
const RECORD_AGAIN: Duration = Duration::from_secs(5);

/// How long the screen must have read as busy, without a break, before the
/// record is asked whether the turn is over. What this is for is a screen
/// wrong for minutes (five, for a Codex whose connection died) or a night; a
/// screen that turned busy a moment ago is more likely a NEW turn whose first
/// line the record has not been given yet -- measured 2026-09-30: an AI woken
/// by its own background job was handed the answer of the turn before
const RECORD_TRUSTED_AFTER: Duration = Duration::from_secs(30);

/// How long a tab held back at the end of its turn may take to say its line
/// before its answer is given its first sentence instead. Saying a line is
/// one short message; this is for a tab that never does
pub const LINE_WAIT: Duration = Duration::from_secs(90);

/// How long a tab held back for its line may sit idle before it is taken to
/// be saying nothing more. A tab told to go on starts working within seconds;
/// one that does not has let the end of its turn stand (a CLI can drop the
/// "go on", measured 2026-10-01 with Codex 0.155: 2 of the first 13 asks), and
/// a line it is not going to say is not waited for to the end of [`LINE_WAIT`]
const HELD_IDLE: Duration = Duration::from_secs(20);

/// How long a finished-looking tab expected to call the stop hook is given
/// for it, before its answer is read the old way. The hook runs as the turn
/// ends and reaches the app in a fraction of a second; the screen can read as
/// finished a moment before it does
const HOOK_GRACE: Duration = Duration::from_secs(5);

/// How long a reply the stop hook brought waits for the list of what still
/// runs beside the conversation, from a CLI that hands one over. The hook
/// that brings the reply brings that list with it
/// (`agenthook::list_for_reply`), so this is for a hook that does not -- one
/// on another machine set up by an older app -- where the list comes by the
/// state hook the CLI runs at the same moment, either one first
const LIST_GRACE: Duration = Duration::from_secs(3);

/// How soon after a question was told another may be, while the tab has
/// stayed waiting on a person. A dialog redrawn -- a clock or a spinner left
/// in what it is about -- reads as another question, and was told 33 times
/// in as many seconds (2026-12-02)
const QUESTION_RETELL: Duration = Duration::from_secs(30);

/// How long a tab told to be waiting on a person has to be at work again
/// before a question it stops at is another one. A screen that reads as at
/// work for a moment between two looks at the same dialog has not moved on
const QUESTION_FORGOTTEN: Duration = Duration::from_secs(2);

/// How long a tab that answered is watched for what it goes on to say by
/// itself, woken by work it left running (a command, a helper) with nobody
/// speaking to it: a test suite run in the background is over in minutes,
/// a long one in an hour
pub const AFTER_WATCH: Duration = Duration::from_secs(2 * 60 * 60);

/// How long a tab watched after its answer has to be at rest before what it
/// said by itself is read: a woken turn ends, and the next may follow at once
const AFTER_SETTLE: Duration = Duration::from_secs(5);

/// How many times a tab is asked for its line. Once, and once more with the
/// reason when what it said could not be taken; after that its first
/// sentence is used
pub const LINE_TRIES: u8 = 2;

/// How much of what was sent is looked for in the record, to find the turn
/// the reply belongs to. Enough to tell two questions apart, short enough to
/// survive a CLI trimming the end of a long paste
const MATCH_CHARS: usize = 60;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Phase {
    /// Not sent yet: the other tab was busy, and words typed into a busy CLI
    /// are queued at best and lost at worst
    Queued,
    /// Sent; the caller is holding the line for the reply
    Waiting,
    /// The caller stopped holding the line. The reply goes into its tab
    Deliver,
    /// The reply is ready and waits for the caller's tab to be free
    Handing(String),
}

/// One ask in flight.
pub struct Ask {
    pub reply: Option<Sender<Result<Value, String>>>,
    pub caller: Option<String>,
    /// Who the caller is (`Tab::uid`), fixed as the ask was taken: the tab
    /// the answer goes back to. A caller closed since, and a tab given its
    /// name since, is not it. `None` when no tab was calling
    pub caller_uid: Option<String>,
    pub target: String,
    /// Who the tab asked is, fixed as the ask was taken: the tab followed,
    /// sent to and answered from. A tab closed since, and a tab given its
    /// name since, is not it. `None` when the name found no tab then, and the
    /// ask is followed by the name
    pub target_uid: Option<String>,
    pub text: String,
    pub phase: Phase,
    pub asked_at: Instant,
    pub sent_at: Option<Instant>,
    pub seen_busy: bool,
    pub quiet_since: Option<Instant>,
    /// Since when the tab has sat in `Background` after the turn
    pub background_since: Option<Instant>,
    pub deadline: Instant,
    pub round: u32,
    pub max_rounds: u32,
    /// A command typed into a shell (`tab_run`) rather than words to an AI:
    /// what comes back is what the terminal printed, from where its session
    /// log stood when the command went in
    pub run: Option<RunFrom>,
    /// The reply being looked for on the machine the tab runs on
    pub far: FarRead,
    /// When the record was last looked at for the turn's end while the
    /// screen still read as busy (see [`reply_when_over`])
    pub record_look: Option<Instant>,
    /// When the log was last told why the tab still reads as busy
    /// (see [`WHY_AGAIN`])
    pub why_said: Option<Instant>,
    /// How long the tab's record was when the words were sent: the question
    /// is looked for only after that (see [`asked_in`]). `None` until sent,
    /// for a tab not yet known to keep one then (a CLI writes its record at
    /// the first thing said: all of it is after), and for a record on
    /// another machine whose length could not be found out ([`Self::record_unsure`])
    pub record_from: Option<u64>,
    /// Since when the tab has read as busy without a break (see
    /// [`RECORD_TRUSTED_AFTER`])
    pub busy_since: Option<Instant>,
    /// How long a record on another machine is, being asked before the
    /// words go in (see [`far_len`]), and when it was asked
    pub far_len: Option<(std::sync::mpsc::Receiver<Result<u64, String>>, Instant)>,
    /// How long a record on another machine was as the words went in could
    /// not be found out. Its record is then not read for this answer: looked
    /// for anywhere in it, the question could be taken for an earlier one
    /// with the same opening words, and that one's answer handed back. The
    /// screen answers instead
    pub record_unsure: bool,
    /// The desk it was asked on, by uid: its tabs are the ones named, whichever
    /// desk is in front now. `None` is the desk in front
    pub desk: Option<String>,
    /// The asker's line for the chat (`crate::convo::confer`). Empty for a
    /// command typed into a terminal
    pub line: String,
    /// The ask as the conference keeps it, once sent
    pub ask_id: Option<i64>,
    /// The tab asked calls this app's stop hook as its turn ends (see
    /// `agenthook::LINE_ARG`): its answer waits a moment for it
    pub hook_expected: bool,
    /// The stop hook has been heard from for this ask
    pub hook_seen: bool,
    /// The reply the tab gave as its turn first ended, kept while it is asked
    /// for its line: the answer, whatever it says next
    pub held: Option<String>,
    /// When the reply was kept
    pub held_at: Option<Instant>,
    /// How many times the tab has been asked for its line
    pub line_asks: u8,
    /// The answer has its line, or will not get one of its own
    pub lined: bool,
    /// Since when a tab held back for its line has sat idle (see [`HELD_IDLE`])
    pub held_idle: Option<Instant>,
    /// The tab ended its turn again without the hook being told what it said
    /// last: its line is looked for in its record instead
    pub line_unheard: bool,
    /// The answer's line, found in the record rather than heard from the
    /// hook, for the loop to write down once the line is settled
    pub late_line: Option<String>,
    /// The caller has the answer kept in [`Self::held`]; the ask stays only
    /// for the answer's line (see [`Step::Lined`])
    pub answered: bool,
    /// What the tab said while work it started went on behind its prompt
    /// (`Tab::works_on`), passed on to the caller as said so far: the ask
    /// goes on for what it says once that work is over. Measured 2026-10-19:
    /// an AI asked for a long piece of work said "waiting for verify and the
    /// review; I'll go on when they end" with two helpers out, that went to
    /// the caller as the answer, and the report it gave 40 minutes later, once
    /// they were back, went to nobody
    pub so_far: Option<String>,
    /// The tab went quiet after the words were sent and then took up work
    /// again: what it shows now may be somebody else's turn, and is not
    /// taken for this ask's answer (see [`RECORD_GIVES_NONE`])
    pub overtaken: bool,
    /// The caller was told the tab is waiting for a person: when, and the
    /// question as its dialog asks it (`detect::question_region`, marked by
    /// `screen_mark`; `None` while only its hook has said so). Said once for
    /// each question it stops at, while the ask goes on for the answer
    pub question_told: Option<Told>,
    /// Since when the record has said the turn asked in was stopped by the
    /// person (see [`Ask::on_stopped`])
    pub stopped_since: Option<Instant>,
    /// ...and the tab took up work again after it: the person gave it other
    /// words in place of the refused request, and what it answers to them
    /// is what comes back
    pub redirected: bool,
    /// Another ask went into the same tab after this one: what is said after
    /// this one's turn is that ask's, not the person's other words
    pub superseded: bool,
    /// Who the words went to (`Tab::uid`), however the tab was named
    pub sent_to: Option<String>,
}

/// How long `t`'s record is now, for [`Ask::record_from`]. A record that
/// does not exist yet is empty: all of it will come after
pub fn record_len(t: &Tab) -> Option<u64> {
    t.record_at().filter(|r| !r.is_far())?;
    Some(t.record().and_then(|p| std::fs::metadata(p).ok()).map_or(0, |m| m.len()))
}

/// How often a tab that has held an answer back for a long time has the
/// reason it reads as busy, or as at work behind its prompt, written to the
/// log. Not sooner than an ask's ordinary wait: a turn of a few minutes is
/// not a mystery
pub const WHY_AGAIN: Duration = Duration::from_secs(10 * 60);

impl Ask {
    /// Whether it is time to write down why the tab it waits on still reads
    /// as busy or as at work behind its prompt, and if so, notes that it was
    /// written
    pub fn time_to_say_why(&mut self, state: TabState) -> bool {
        let waited = self.sent_at.unwrap_or(self.asked_at).elapsed();
        if !matches!(state, TabState::Busy | TabState::Background) || waited < WHY_AGAIN || self.why_said.is_some_and(|at| at.elapsed() < WHY_AGAIN) {
            return false;
        }
        self.why_said = Some(Instant::now());
        true
    }
}

/// Where a shell's output starts, for `tab_run`
#[derive(Debug, Clone, Default)]
pub struct RunFrom {
    /// The tab's session log, when it keeps one
    pub log: Option<std::path::PathBuf>,
    /// How far the log went before the command was typed
    pub from: u64,
}

impl RunFrom {
    /// Where the log of `t` stands now
    pub fn now(t: &Tab) -> Self {
        let log = t.log_path.clone();
        let from = log
            .as_ref()
            .and_then(|p| std::fs::metadata(p).ok())
            .map(|m| m.len())
            .unwrap_or(0);
        RunFrom { log, from }
    }
}

/// Most of a command's output handed back: the end of it, where the result
/// and the error usually are
const RUN_KEEP: usize = 8000;

/// What a command printed since it was typed, from the session log, or the
/// bottom of the screen when the tab keeps no log
fn run_output(t: &Tab, from: &RunFrom) -> (String, &'static str) {
    if let Some(log) = from.log.as_ref() {
        let (text, _) = crate::session_log::read_from(log, from.from);
        if !text.trim().is_empty() {
            let text = text.trim_end();
            let cut = text
                .char_indices()
                .rev()
                .nth(RUN_KEEP)
                .map(|(i, _)| i)
                .unwrap_or(0);
            return (text[cut..].to_string(), "log");
        }
    }
    (tail(&t.last_screen, 60), "screen")
}

/// Where a look out on its thread answers: what it found, what came after
/// the question, and the record's length before and after
type LookAnswer = std::sync::mpsc::Receiver<(Found, Option<After>, Option<(u64, u64)>)>;

/// The reply looked for in a record on the machine the tab runs on.
///
/// Reading it there is a round trip or several, and this is asked on the main
/// loop, a tick at a time: so a look is sent off on a thread of its own and
/// its answer picked up on a later tick, the way the reader (📖) answers
/// from a thread of its own.
#[derive(Default)]
pub struct FarRead {
    /// A look out on its thread, and whether it asked for the turn to be over
    /// too (see [`FarRead::reply`]). An answer to the other kind of look is
    /// not this one's
    pending: Option<(LookAnswer, Look)>,
    /// When the last look went out, so a record that has not caught up yet is
    /// looked at again every few seconds rather than every tick
    last: Option<Instant>,
    /// The machine keeps no record there by that name: the screen is what
    /// there is, as for a tab here with no record
    missing: bool,
    /// What the last look found of the tab going on to somebody else's turn
    /// (see [`moved_on_in`]): `None` while not known
    moved_on: Option<After>,
    /// How far the end of the turn asked in has been looked for without
    /// being found: where that turn begins, and where the next look resumes
    scanned: Option<(u64, u64)>,
    /// The tab it is read for (by uid), to tell its person's words from the
    /// app's ([`After`])
    pub tab: Option<String>,
}

/// What one look at a far record found
enum Found {
    Missing,
    NotYet,
    Is(Outcome),
}

/// How long after one look at a far record the next may go out
const FAR_AGAIN: Duration = Duration::from_secs(3);

impl FarRead {
    /// The reply to `sent` in `record`, once a look has come back with it.
    /// `None` while one is out or the record has not caught up.
    ///
    /// `from` is how long the record was when `sent` was sent, as for
    /// [`reply_in`]. `look` is how much of the record the answer is read
    /// from (see [`Look`])
    fn reply(&mut self, record: &crate::reader::Record, sent: &str, from: u64, look: Look) -> Option<Outcome> {
        if let Some((rx, kind)) = &self.pending {
            let kind = *kind;
            let got = rx.try_recv();
            // Every look says it anew, not knowing included: an ask the record
            // no longer shows is not still known to be alone
            if let Ok((_, moved, scanned)) = &got {
                self.moved_on = *moved;
                if scanned.is_some() {
                    self.scanned = *scanned;
                }
                // The next look waits from when this one came back: a look
                // that took longer than the pause is not followed at once
                self.last = Some(Instant::now());
            }
            match got.map(|(found, _, _)| found) {
                Ok(Found::Is(outcome)) => {
                    self.pending = None;
                    // A failure is one whichever kind of look found it
                    return (kind == look || matches!(outcome, Outcome::Failed { .. })).then_some(outcome);
                }
                Ok(Found::Missing) => {
                    self.pending = None;
                    self.missing = true;
                }
                Ok(Found::NotYet) | Err(std::sync::mpsc::TryRecvError::Disconnected) => self.pending = None,
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
            return None;
        }
        if self.missing || self.last.is_some_and(|at| at.elapsed() < FAR_AGAIN) {
            return None;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let (record, sent, scanned, tab) = (record.clone(), sent.to_string(), self.scanned, self.tab.clone());
        std::thread::spawn(move || {
            let (mut moved, mut read_to) = (None, None);
            // Where the record stood as its page was read, for a look that
            // waits for its last mark: a mark read after an answer written
            // since is not the page's (see [`decide`])
            let read_at = (look != Look::Turn).then(|| record.standing().map(|s| s.len)).flatten();
            let found = match record.page(u64::MAX, look.turns()) {
                None => Found::Missing,
                Some(Ok(page)) => match asked_in(&page, &sent, from) {
                    None => Found::NotYet,
                    // Read the way a record here is read: how the turn asked
                    // in ended, from that turn's own end, never the record's
                    // last -- a later turn's failure is not this one's
                    Some(asked) => {
                        moved = Some(after(&page, asked, tab.as_deref()));
                        let end = page.turns[asked].at.and_then(|begun| {
                            let resume = scanned.filter(|(b, _)| *b == begun).map_or(begun, |(_, to)| to);
                            let (end, to) = record.turn_end_after(begun, resume);
                            read_to = Some((begun, to));
                            end
                        });
                        let last_over = || {
                            record.standing().is_some_and(|s| {
                                s.mark.map(|(m, _)| m) == Some(crate::reader::TurnMark::Over) && Some(s.len) == read_at
                            })
                        };
                        decide(&page, asked, end, look, last_over).map_or(Found::NotYet, Found::Is)
                    }
                },
                Some(Err(_)) => Found::NotYet,
            };
            let _ = tx.send((found, moved, read_to));
        });
        self.pending = Some((rx, look));
        self.last = Some(Instant::now());
        None
    }
}

/// How long `record` is, looked up on a thread: for a record on another
/// machine, [`Ask::record_from`] has to be read over the network before the
/// words go out (see `runtime::tend_asks`)
pub fn far_len(record: crate::reader::Record) -> std::sync::mpsc::Receiver<Result<u64, String>> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(record.length());
    });
    rx
}

/// How long the words may wait for [`far_len`] before they go without it --
/// and the answer is then read from the screen (see [`Ask::record_unsure`])
pub const FAR_LEN_WAIT: Duration = Duration::from_secs(10);

/// Where the reply to an ask is read from: the record here, the record on the
/// machine the tab runs on, or -- with neither -- the screen
enum Source {
    Here(std::path::PathBuf),
    Far(Box<crate::reader::Record>),
    Screen,
}

impl Ask {
    fn source(&self, t: &Tab) -> Source {
        match t.record_at() {
            Some(record) if record.is_far() => {
                if self.far.missing || self.record_unsure { Source::Screen } else { Source::Far(Box::new(record)) }
            }
            _ => t.record().map_or(Source::Screen, Source::Here),
        }
    }

    /// The reply in the record, from wherever it is kept. `None` while it has
    /// not been found (yet)
    fn recorded(&mut self, t: &Tab) -> Option<String> {
        match self.outcome(t, false)? {
            Outcome::Reply(reply) => Some(reply),
            Outcome::Failed { .. } | Outcome::Stopped => None,
        }
    }

    /// What came of the ask, from the record wherever it is kept (see
    /// [`outcome_in`]; with `over`, [`outcome_when_over`]). `None` while it
    /// has not been found (yet). Once the tab has said something so far
    /// ([`Ask::so_far`]), its answer is all it said since the ask, read
    /// whatever `over` says ([`Look::On`])
    fn outcome(&mut self, t: &Tab, over: bool) -> Option<Outcome> {
        let from = self.record_from.unwrap_or(0);
        self.far.tab = Some(t.uid().to_string());
        let look = match (self.so_far.is_some(), over) {
            (true, _) => Look::On,
            (false, true) => Look::Over,
            (false, false) => Look::Turn,
        };
        match self.source(t) {
            Source::Here(path) => outcome(&path, &self.text, from, look),
            Source::Far(record) => {
                let text = self.text.clone();
                self.far.reply(&record, &text, from, look)
            }
            Source::Screen => None,
        }
    }
}

/// An answer that outlived the line it was asked on, waiting to be typed into
/// the caller's tab once that tab is free (a browser run, see `browser_do`)
pub fn handing(caller: String, caller_uid: Option<String>, target: String, text: String) -> Ask {
    let now = Instant::now();
    Ask {
        reply: None,
        caller: Some(caller),
        caller_uid,
        target,
        target_uid: None,
        text: String::new(),
        phase: Phase::Handing(text),
        asked_at: now,
        sent_at: Some(now),
        seen_busy: true,
        quiet_since: None,
        background_since: None,
        deadline: now,
        round: 0,
        max_rounds: 0,
        run: None,
        far: FarRead::default(),
        record_look: None,
        why_said: None,
        record_from: None,
        busy_since: None,
        far_len: None,
        record_unsure: false,
        desk: None,
        line: String::new(),
        ask_id: None,
        hook_expected: false,
        hook_seen: false,
        held: None,
        held_at: None,
        line_asks: 0,
        lined: false,
        held_idle: None,
        line_unheard: false,
        late_line: None,
        answered: false,
        so_far: None,
        overtaken: false,
        question_told: None,
        stopped_since: None,
        redirected: false,
        superseded: false,
        sent_to: None,
    }
}

/// What the loop should do for an ask this tick.
pub enum Step {
    Nothing,
    /// Send the words now
    Send,
    /// Answer the caller (or, with no line left, type it into the caller's tab)
    Answer(Value),
    /// Type the finished reply into the caller's tab now
    Hand(String),
    /// The answer went to the caller earlier, and its line is now said or
    /// given up on: write it down (the one found in the record, or the
    /// answer's first sentence) and forget the ask
    Lined,
    /// Forget it
    Drop,
}

/// Remove a wrapper only when it encloses the whole line. A quote around a
/// title or a code name inside the sentence belongs to what was said.
fn bare_line(said: &str) -> &str {
    let mut line = said.trim();
    loop {
        let inner = [('"', '"'), ('\'', '\''), ('`', '`'), ('「', '」'), ('“', '”')]
            .into_iter()
            .find_map(|(open, close)| {
                line.strip_prefix(open)?.strip_suffix(close).filter(|s| !s.contains([open, close]))
            });
        match inner {
            Some(s) => line = s.trim(),
            None => return line,
        }
    }
}

/// `tab_run(tab, command, {timeout_ms})` and `browser_do(tab, goal, ...)`,
/// taken apart. Only a tab's id names a tab here: a position changes when
/// tabs are moved, and a display name is not unique
pub fn parse(params: &[Value]) -> Result<(String, String, Duration), String> {
    let target = target_of(params, "the command")?;
    let text = params
        .get(1)
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .ok_or("this needs what to do second")?
        .to_string();
    Ok((target, text, wait_of(params.get(2))))
}

/// How an ask is written, for every refusal that has to say it
pub const ASK_FORM: &str = "ask_tab ID \"one short line for the chat\" \"everything you want it to do\"";

/// `ask_tab(tab, line, text, {timeout_ms})`, taken apart: the tab, the line
/// said beside the ask for the chat (checked against `line_max`, see
/// `crate::convo::confer::check_line`), everything the tab is sent, and how
/// long the caller waits.
///
/// The line comes second, before the text, the way a subject comes before a
/// letter. An ask written the old way, with the text second and nothing or
/// the options third, is refused with the new form rather than read in a way
/// nobody meant
pub fn parse_ask(params: &[Value], line_max: u32) -> Result<(String, String, String, Duration), String> {
    let target = target_of(params, "ask_tab")?;
    let text = match params.get(2) {
        Some(Value::String(s)) if !s.trim().is_empty() => s.clone(),
        Some(Value::String(_)) => return Err(format!("ask_tab needs what to ask third: {ASK_FORM}")),
        _ => {
            return Err(format!(
                "ask_tab needs a short line for the chat second and what to ask third: {ASK_FORM}"
            ));
        }
    };
    let line = params.get(1).and_then(Value::as_str).unwrap_or_default();
    let line = crate::convo::confer::check_line(line, line_max, "the line (second)")?;
    Ok((target, line, text, wait_of(params.get(3))))
}

/// The tab named first, handed over the way it appears in a message --
/// `<@codex>` -- or bare
fn target_of(params: &[Value], what: &str) -> Result<String, String> {
    Ok(params
        .first()
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| format!("{what} needs the tab's id first"))?
        .trim()
        .trim_start_matches('<')
        .trim_start_matches('@')
        .trim_end_matches('>')
        .to_string())
}

/// How long a caller is held: `{timeout_ms}` if it says, and never past the line
fn wait_of(options: Option<&Value>) -> Duration {
    options
        .and_then(|o| o.get("timeout_ms"))
        .and_then(Value::as_u64)
        .map(Duration::from_millis)
        .unwrap_or(DEFAULT_WAIT)
        .min(LINE_HOLD - Duration::from_secs(60))
}

/// What the stop hook of a tab ending its turn is answered, for the ask it
/// was answering (see [`Ask::held`]). `first` is what the tab said last;
/// `line_max` the settings' limit. `Some(reason)`: hold the end back, and
/// the reason is what the tab is told. `Hear::Line` is a line the tab said
#[derive(Debug, PartialEq, Eq)]
pub enum Hear {
    /// Let the turn end
    Go,
    /// Hold it: the tab is told this
    Hold(String),
    /// Let it end: this is the answer's line
    Line(String),
}

impl Ask {
    /// The tab gave its answer and has not yet said its line (nor been given
    /// up on): nothing more is sent to it, and the ask is kept for the line
    pub fn owes_line(&self) -> bool {
        self.held.is_some() && !self.lined
    }

    /// The tab asked ended its turn, saying `said` last
    pub fn hear_stop(&mut self, said: &str, line_max: u32) -> Hear {
        self.hook_seen = true;
        if self.lined || self.run.is_some() {
            return Hear::Go;
        }
        let said = said.trim();
        // The end of the turn it was told to go on in, with nothing said
        // in it as far as the hook knows. A CLI does not always hand the last
        // message to the hook (seen with Codex 0.155, 2026-10-01: its record
        // held the line, the hook got none) -- and asking again would be
        // refused, a turn goes on once. What it said is in its record
        if said.is_empty() && self.held.is_some() {
            self.line_unheard = true;
            return Hear::Go;
        }
        let Some(_) = self.held else {
            if said.is_empty() {
                // Nothing to pass on; the answer is read the ordinary way
                return Hear::Go;
            }
            self.held = Some(said.to_string());
            self.held_at = Some(Instant::now());
            self.line_asks = 1;
            return Hear::Hold(crate::convo::confer::stop_reason(line_max));
        };
        match crate::convo::confer::check_line(bare_line(said), line_max, "That line") {
            Ok(line) => {
                self.lined = true;
                Hear::Line(line)
            }
            Err(why) if self.line_asks < LINE_TRIES => {
                self.line_asks += 1;
                Hear::Hold(format!("{why}. Reply again with only the line."))
            }
            Err(_) => {
                self.lined = true;
                Hear::Go
            }
        }
    }
}

/// Words with their runs of space made single, for finding one text in another
fn flat(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The reply to `sent` in the record at `path`: the last thing the AI said
/// after the turn in which it was given `sent`. `None` while that turn has not
/// been written, or the AI has not said anything since.
///
/// `from` is how long the record was when `sent` was sent (see
/// [`Ask::record_from`]): the question is looked for only after it
pub fn reply_in(path: &Path, sent: &str, from: u64) -> Option<String> {
    match outcome_in(path, sent, from)? {
        Outcome::Reply(reply) => Some(reply),
        Outcome::Failed { .. } | Outcome::Stopped => None,
    }
}

/// What the record says came of the turn an ask was given in
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The AI's reply
    Reply(String),
    /// The turn ended in an error the CLI gave up on (see
    /// [`crate::reader::TurnMark::Failed`]): no answer came of it, whatever
    /// was said on the way. `error` is what the CLI showed, empty when it
    /// showed nothing; `kind` what kind of failure it was
    Failed { error: String, kind: crate::reader::FailKind },
    /// The person stopped the turn before it answered: a request of the
    /// AI's refused at its dialog, or Esc. What it said on the way is not
    /// an answer
    Stopped,
}

/// [`reply_in`], with a turn that failed told as such: one reading of the
/// record for both. `None` while the turn has not been written, or has said
/// nothing yet and not ended
pub fn outcome_in(path: &Path, sent: &str, from: u64) -> Option<Outcome> {
    outcome(path, sent, from, Look::Turn)
}

/// What went wrong, when the turn `sent` was given in ended in an error
/// ([`Outcome::Failed`]): the words the CLI showed, empty when it showed none.
/// `None` while that turn goes on, once it ended any other way, and for a
/// record that marks no ends of its own. `from` as for [`reply_in`]
pub fn failure_in(path: &Path, sent: &str, from: u64) -> Option<String> {
    match outcome_in(path, sent, from)? {
        Outcome::Failed { error, .. } => Some(error),
        Outcome::Reply(_) | Outcome::Stopped => None,
    }
}

/// How many things said are read back to find the turn a reply belongs to
const REPLY_TURNS: usize = 16;

/// ...and to find it behind the turns the tab's own work woke it for since
/// ([`Look::On`]): one for every helper back and every word it had on the
/// way, over a piece of work that can run for an hour
const ON_TURNS: usize = REPLY_TURNS * 4;

/// How much of a record an ask's answer is read from
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Look {
    /// The turn asked in, as far as it is written
    Turn,
    /// The turn asked in, once the record has ended it and begun no other
    /// since ([`reply_when_over`])
    Over,
    /// The turn asked in and those its own work woke the tab for after it,
    /// up to the next words given it, once the last of them has ended: the
    /// answer of a tab that has said something so far ([`Ask::so_far`])
    On,
}

impl Look {
    /// How many things said are read back for it
    fn turns(self) -> usize {
        match self {
            Look::On => ON_TURNS,
            Look::Turn | Look::Over => REPLY_TURNS,
        }
    }
}

/// The reply to `sent` in the record at `path`, but only once the record says
/// the turn it was given in has ended in an answer ([`crate::reader::turn_end_after`]).
///
/// This is the answer for a tab whose screen still reads as busy: the screen
/// is a guess at what the CLI is doing, the record is the CLI saying so. A
/// record with no marks of its own (Gemini) never answers here, and is left to
/// the screen as before. `from` as for [`reply_in`]
pub fn reply_when_over(path: &Path, sent: &str, from: u64) -> Option<String> {
    match outcome_when_over(path, sent, from)? {
        Outcome::Reply(reply) => Some(reply),
        Outcome::Failed { .. } | Outcome::Stopped => None,
    }
}

/// [`reply_when_over`], with a turn that failed told as such
pub fn outcome_when_over(path: &Path, sent: &str, from: u64) -> Option<Outcome> {
    outcome(path, sent, from, Look::Over)
}

/// What came of the turn `sent` was given in, read as `look` says; a failure
/// counts as soon as it is written, whichever
fn outcome(path: &Path, sent: &str, from: u64, look: Look) -> Option<Outcome> {
    let len = || std::fs::metadata(path).map(|m| m.len()).ok();
    let read_at = len();
    let page = crate::reader::read_back(path, u64::MAX, look.turns()).ok()?;
    let asked = asked_in(&page, sent, from)?;
    let end = page.turns[asked].at.and_then(|begun| crate::reader::turn_end_after(path, begun));
    // The last mark is the page's own only while nothing has been written
    // since the page was read (see [`decide`])
    decide(&page, asked, end, look, || {
        crate::reader::last_turn_mark(path).map(|(mark, _)| mark) == Some(crate::reader::TurnMark::Over) && len() == read_at
    })
}

/// What came of the turn at `asked` in `page`, given how the record says it
/// ended (`end`): the one reading for a record here and one on another
/// machine. `last_over` says whether the record's last mark ends a turn,
/// asked only when `look` waits for that -- and only of the record as `page`
/// was read: an answer written between the page and the mark would end the
/// turn on the mark and be missing from the page, and the words before it
/// taken for the answer (a review, 2026-10-20)
fn decide(
    page: &crate::reader::Page,
    asked: usize,
    end: Option<crate::reader::TurnEnd>,
    look: Look,
    last_over: impl FnOnce() -> bool,
) -> Option<Outcome> {
    if let Some(end) = &end
        && end.mark == crate::reader::TurnMark::Failed
    {
        return Some(Outcome::Failed { error: end.error.clone().unwrap_or_default(), kind: end.kind });
    }
    if end.as_ref().is_some_and(|e| e.stopped) {
        return Some(Outcome::Stopped);
    }
    if look != Look::Turn {
        end.as_ref()?;
        // And no turn has begun since. An AI that answered, left work running
        // in the background and was woken by it is still on the job: what it
        // said before it was woken is not the answer (measured 2026-09-30).
        // The ordinary road -- the screen going quiet -- waits for the answer then
        if !last_over() {
            return None;
        }
    }
    // Past the turn's own end, through the turns its work woke it for: what
    // it said last before anyone gave it words again
    let end = if look == Look::On { None } else { end.map(|e| e.at) };
    reply_after(page, asked, end).map(Outcome::Reply)
}

/// Whether the record shows anything said in the person's place after the
/// turn `sent` was given in: the tab has gone on to another turn, and its
/// screen is that turn's. `None` when the turn asked in is not found in the
/// part of the record read (cut off by later turns, or a conversation begun
/// anew), which says nothing either way
pub fn moved_on_in(path: &Path, sent: &str, from: u64) -> Option<bool> {
    after_in(path, sent, from, None).map(|a| a.person || a.app)
}

/// What was said in the person's place after an ask's turn, told apart
/// by who typed it: the person, or this app (an ask, a brief, a script, a
/// scheduled prompt -- `orch::glue::from_app`)
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct After {
    pub person: bool,
    pub app: bool,
}

/// [`After`] in the record at `path`, for the ask `sent` at `from` into the
/// tab `tab` (by uid; `None`: every word counts as the person's)
pub fn after_in(path: &Path, sent: &str, from: u64, tab: Option<&str>) -> Option<After> {
    let page = crate::reader::read_back(path, u64::MAX, REPLY_TURNS).ok()?;
    let asked = asked_in(&page, sent, from)?;
    Some(after(&page, asked, tab))
}

/// What the AI answered to the last thing the person typed into `tab` (by
/// uid; words this app typed there are passed over), once that turn is over
/// in the record (`None` while it goes on, and for one that failed or was
/// stopped too): the answer to words given after an ask was stopped -- not
/// the answer to another ask put in after them
pub fn latest_reply(path: &Path, tab: Option<&str>) -> Option<String> {
    let page = crate::reader::read_back(path, u64::MAX, REPLY_TURNS).ok()?;
    let last = page.turns.iter().rposition(|t| person_said(t, tab))?;
    let end = crate::reader::turn_end_after(path, page.turns[last].at?)?;
    if end.mark != crate::reader::TurnMark::Over || end.stopped {
        return None;
    }
    reply_after(&page, last, Some(end.at))
}

/// Whether a turn is the person typing: in the person's place, put there by
/// neither a hook nor this app
fn person_said(t: &crate::reader::Turn, tab: Option<&str>) -> bool {
    t.who == Who::You && !crate::reader::from_a_hook(&t.text) && !tab.is_some_and(|tab| crate::orch::glue::from_app(tab, &t.text))
}

fn after(page: &crate::reader::Page, asked: usize, tab: Option<&str>) -> After {
    let mut a = After::default();
    for t in page.turns[asked + 1..].iter().filter(|t| t.who == Who::You && !crate::reader::from_a_hook(&t.text)) {
        if person_said(t, tab) {
            a.person = true;
        } else {
            a.app = true;
        }
    }
    a
}

/// Where in a page of the record `sent` was given: the last turn of the
/// person's that holds its opening words, written at or after byte `from`.
///
/// The opening words alone are not enough. Asked twice in a row with the
/// same opening, the record looked at the moment after the second ask still
/// holds only the first -- and handed back the first ask's answer, five
/// seconds in, for a question that takes ninety (measured 2026-09-30). A turn
/// that says nothing of where it starts is not taken once `from` means
/// anything
fn asked_in(page: &crate::reader::Page, sent: &str, from: u64) -> Option<usize> {
    let want: String = flat(sent).chars().take(MATCH_CHARS).collect();
    page.turns.iter().rposition(|t| {
        t.who == Who::You
            && flat(&t.text).contains(&want)
            && (from == 0 || t.at.is_some_and(|at| at >= from))
    })
}

/// The last thing the AI said in the turn at `asked`. That turn ends where the
/// record says it does (`end`, the byte the line that ends it begins at): words the
/// person put in while it ran are still that turn, and its answer comes after
/// them. Where no end is written (yet, or ever), it ends where the person
/// speaks again -- a hook's words in the person's place are not that.
///
/// What came after the turn is never its answer: measured 2026-10-12, a review
/// that failed went unanswered, the person asked the reviewer something of
/// their own, and its answer to them was handed to the AI that had asked for
/// the review, as the review
fn reply_after(page: &crate::reader::Page, asked: usize, end: Option<u64>) -> Option<String> {
    let later = page.turns[asked + 1..].iter();
    let said: Vec<&crate::reader::Turn> = match end {
        // The end's own line is the turn's: Claude Code's answer is itself
        // the line that ends it
        Some(end) => later.take_while(|t| t.at.is_none_or(|at| at <= end)).collect(),
        None => later.take_while(|t| t.who != Who::You || crate::reader::from_a_hook(&t.text)).collect(),
    };
    said.into_iter().rfind(|t| t.who == Who::Ai && !t.text.trim().is_empty())
        .map(|t| t.text.trim().to_string())
}

/// The turn is over and nothing it started is still running. `Background` is
/// not quiet: an AI that put a long command in the background has ended its
/// turn without the answer, and asking it now gets "still waiting". The app's
/// own MCP server in the tab's job is not counted as background work
/// ([`crate::job::is_this_program`]), so an AI with nothing running does read
/// as `Done`
pub fn quiet(state: TabState) -> bool {
    matches!(state, TabState::Done | TabState::Wait)
}

/// The tab's turn is over, whether or not something it started runs on: free
/// to be typed into. A turn that ended in an error is over too, and saying it
/// again is the one thing that gets an answer out of it
pub fn turn_over(state: TabState) -> bool {
    quiet(state) || matches!(state, TabState::Background | TabState::Failed)
}

/// The answer sent back to the caller
fn answer(
    a: &Ask,
    state: &str,
    reply: Option<&str>,
    source: &str,
    same_folder: Option<bool>,
    note: Option<&str>,
) -> Value {
    let mut v = json!({
        "tab": a.target,
        "state": state,
        "reply": reply,
        "source": source,
        "round": a.round,
        "max_rounds": if a.max_rounds == 0 { Value::Null } else { json!(a.max_rounds) },
        "seconds": a.asked_at.elapsed().as_secs(),
    });
    if let Some(same) = same_folder {
        v["same_folder"] = json!(same);
    }
    if let Some(n) = note {
        v["note"] = json!(n);
    }
    v
}

/// What the caller is told of a tab that said something while work it started
/// goes on behind its prompt
const WORKS_ON: &str = "the tab still has work it started running behind its prompt; this is what it has said so far, and what it says once that work is over will be passed on too";

impl Ask {
    /// The tab said `reply` as its turn ended. While work it started goes on
    /// behind its prompt (`Tab::works_on`) that is what it has said so far:
    /// passed on once, and the ask goes on for what it says when that work is
    /// over -- it is told nothing more till then, so a tab woken a dozen
    /// times by its helpers does not wake the caller a dozen times. Otherwise
    /// it is the answer
    fn replied(&mut self, t: Option<&Tab>, reply: &str, source: &str, same_folder: Option<bool>, note: Option<&str>) -> Step {
        if t.is_some_and(Tab::works_on) {
            if self.so_far.is_some() {
                return Step::Nothing;
            }
            self.so_far = Some(reply.to_string());
            return Step::Answer(answer(self, "WORKING", Some(reply), source, same_folder, Some(WORKS_ON)));
        }
        // The answer: nothing is followed on for any more, and the line it
        // may yet say is this answer's (`carry_on`)
        self.so_far = None;
        Step::Answer(answer(self, "DONE", Some(reply), source, same_folder, note))
    }

    /// Whether the reply the stop hook brought waits for the list of what
    /// still runs beside the conversation ([`LIST_GRACE`]): the tab's CLI
    /// hands one over, nothing is known to run, and no list has come from
    /// the end of this turn -- one handed over a moment before the reply is
    /// this turn's too
    fn list_awaited(&self, t: &Tab) -> bool {
        let Some(at) = self.held_at else { return false };
        let listed = t.running_listed_at().is_some_and(|l| l + LIST_GRACE >= at);
        t.running_listed_at().is_some() && !listed && !t.works_on() && at.elapsed() < LIST_GRACE
    }

    /// The tab has said something so far and is followed for the rest:
    /// nothing more is sent it till then, or what it says next would be
    /// read for two asks at once
    pub fn follows_on(&self) -> bool {
        self.so_far.is_some()
    }

    /// The answer's line is settled. A tab that has said something so far
    /// ([`Ask::so_far`]) is followed on for the rest, and the line it said
    /// was that of what it said so far: the ask is kept, and true
    pub fn carry_on(&mut self) -> bool {
        if self.so_far.is_none() {
            return false;
        }
        self.answered = false;
        self.held = None;
        true
    }
}

/// A tab that answered an ask, watched for what it goes on to say by itself.
///
/// An AI can end its turn with work it started still running -- a test suite
/// put in the background -- say "waiting for the results", and be woken by
/// that work when it is over to write its report, with nobody speaking to
/// it. Where it said it was still at work, the ask follows it to that report
/// (`Ask::so_far`); where it was not seen to be, its words were the answer,
/// and the report went nowhere: three tabs asked to build something reported
/// to nobody, and the AI that asked waited an hour (2026-12-02). So a tab
/// that answered is watched a while ([`AFTER_WATCH`]), and what it says by
/// itself is passed on as more of the same answer. Read off its record, so
/// only a tab whose record is on this PC; anybody speaking to it -- the
/// person, another ask -- ends the watch, its turn being theirs
pub struct Afterword {
    /// The inbox the caller reads, and its name, for the log
    pub caller_box: String,
    pub caller_id: String,
    /// The tab that answered, by who it is and by its name
    pub target: String,
    pub target_uid: Option<String>,
    /// The desk it was asked on (`Ask::desk`)
    pub desk: Option<String>,
    path: std::path::PathBuf,
    /// Where its record stood as it answered: what it says after is read
    from: u64,
    /// The last thing it had said then, moved on to what it was last told
    /// to have said. What it says woken by its own work is read as more of
    /// that: the record keeps no turn of anybody's in between (the CLI's
    /// note that the work is over is nobody speaking), so the two are one
    /// thing said, and what is new is what it grew by
    said: String,
    /// Still writing as the watch began -- its line for the chat, given up
    /// on before it was said: what it said is taken once it rests, and is
    /// not something said by itself
    unsettled: bool,
    until: Instant,
    /// Seen at work since it was last read
    worked: bool,
    quiet_since: Option<Instant>,
}

/// What a tab watched after its answer has come to ([`after_step`])
#[derive(Debug, PartialEq, Eq)]
pub enum AfterSays {
    /// Nothing yet
    Nothing,
    /// The watch is over
    Drop,
    /// It said this by itself; `more` while work it started still runs
    Said { reply: String, more: bool },
}

/// The watch for what `t` says by itself after answering `a`, the ask now
/// over, for the inbox `caller_box`. `None` where there is nobody to tell or
/// no record on this PC to read it from
pub fn afterword(a: &Ask, t: &Tab, caller_box: &str, caller_id: &str) -> Option<Afterword> {
    if a.caller.is_none() || a.run.is_some() {
        return None;
    }
    let from = record_len(t)?;
    let path = t.record()?;
    let page = crate::reader::read_back(&path, u64::MAX, ON_TURNS).ok()?;
    let said = last_said(&page).unwrap_or_default();
    Some(Afterword {
        caller_box: caller_box.to_string(),
        caller_id: caller_id.to_string(),
        target: a.target.clone(),
        target_uid: a.target_uid.clone().or_else(|| Some(t.uid().to_string())),
        desk: a.desk.clone(),
        path,
        from,
        said,
        unsettled: !turn_over(t.state),
        until: Instant::now() + AFTER_WATCH,
        worked: t.state == TabState::Busy,
        quiet_since: None,
    })
}

/// One look at a tab watched after its answer (`None`: gone). It is read
/// only once it has been at work and come to rest again: what it said since
/// the answer, if nobody has spoken to it in that time
pub fn after_step(w: &mut Afterword, t: Option<&Tab>) -> AfterSays {
    let now = Instant::now();
    let Some(t) = t else { return AfterSays::Drop };
    if now >= w.until || matches!(t.state, TabState::Exited) {
        return AfterSays::Drop;
    }
    if !turn_over(t.state) {
        // At work, or waiting on a person: not over yet
        w.worked |= t.state == TabState::Busy;
        w.quiet_since = None;
        return AfterSays::Nothing;
    }
    if !w.worked || now.duration_since(*w.quiet_since.get_or_insert(now)) < AFTER_SETTLE {
        return AfterSays::Nothing;
    }
    w.worked = false;
    w.quiet_since = None;
    let Ok(page) = crate::reader::read_back(&w.path, u64::MAX, ON_TURNS) else { return AfterSays::Nothing };
    // Somebody spoke to it: what it says now is their answer
    let spoken = |x: &&crate::reader::Turn| x.who == Who::You && !crate::reader::from_a_hook(&x.text);
    if page.turns.iter().filter(|x| x.at.is_some_and(|at| at >= w.from)).any(|x| spoken(&x)) {
        return AfterSays::Drop;
    }
    let Some(now_said) = last_said(&page) else { return AfterSays::Nothing };
    if std::mem::take(&mut w.unsettled) {
        w.said = now_said;
        return AfterSays::Nothing;
    }
    if now_said == w.said {
        return AfterSays::Nothing;
    }
    // What it grew by since it was last read; all of it, where it is
    // something else
    let reply = now_said.strip_prefix(w.said.as_str()).map(str::trim).filter(|r| !r.is_empty()).unwrap_or(&now_said).to_string();
    w.said = now_said;
    AfterSays::Said { reply, more: t.works_on() }
}

/// The last thing the AI said on a page of its record
fn last_said(page: &crate::reader::Page) -> Option<String> {
    page.turns.iter().rfind(|x| x.who == Who::Ai && !x.text.trim().is_empty()).map(|x| x.text.trim().to_string())
}

/// What the caller is told of a tab that went on by itself after answering
pub fn afterword_text(target: &str, reply: &str, more: bool) -> String {
    let more = if more {
        "\n\n(It still has work running behind its prompt; what it says once that is over will come too.)"
    } else {
        ""
    };
    format!("<@{target}> went on by itself after answering you -- woken by work it had left running -- and said:\n\n{reply}{more}")
}

/// The answer for a turn that ended in an error: the bottom of the tab's
/// screen, where the CLI showed it, and what it said went wrong, from its
/// record where it keeps one (`error`, empty or `None` when it said nothing
/// there). The words were given and nothing came of them. What to do next
/// depends on the kind: an error on the way, ask again as it is; a refusal by
/// the AI's provider, the same words are refused again (`refused`)
fn failed(a: &Ask, t: &Tab, error: Option<String>, kind: crate::reader::FailKind, same_folder: Option<bool>) -> Value {
    let screen = tail(&t.last_screen, 12);
    let refused = kind == crate::reader::FailKind::Refused;
    let note = if refused {
        "the AI's provider would not answer this request on its own rules, and gave no answer; its screen is in reply. The same words will be refused again: put the request another way, or ask the person"
    } else {
        "the turn ended in an error and gave no answer; its screen is in reply. Ask again to have it tried again"
    };
    let mut v = answer(a, "FAILED", Some(&screen), "screen", same_folder, Some(note));
    if let Some(error) = error.filter(|e| !e.trim().is_empty()) {
        v["error"] = json!(error);
    }
    if refused {
        v["refused"] = json!(true);
    }
    v
}

/// A question told to the caller, and what tells it from the next one
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Told {
    /// When it was told
    pub at: Instant,
    /// The question as its dialog asks it, marked (`detect::question_region`,
    /// [`screen_mark`]); `None` while the screen has not drawn it
    pub words: Option<u64>,
    /// When the program's hook said it is asking (`Tab::hook_question_at`)
    pub hook: Option<u64>,
    /// Seen at work since it was told, if only for a moment
    pub worked: bool,
}

impl Told {
    /// Whether `now` is another question than this one: other words on its
    /// dialog, or -- with no words on either -- another word from its hook
    fn another(&self, now: &Told) -> bool {
        match (self.words, now.words) {
            (Some(was), Some(is)) => was != is,
            // Without words on one side or both, its hook says: another word
            // from it is another question, the same word with its words drawn
            // since -- or gone a moment -- the same one
            _ => matches!((self.hook, now.hook), (Some(was), Some(is)) if was != is),
        }
    }

    /// What is known of the same question now that was not when it was told
    fn fill_in(&mut self, now: &Told) {
        self.words = self.words.or(now.words);
        self.hook = self.hook.or(now.hook);
    }
}

impl Ask {
    /// The record says the person stopped the turn asked in: its dialog
    /// refused (Codex: "No, and tell Codex what to do differently"), or Esc.
    /// Not answered at once: the person may go on to give the tab other
    /// words, and what it answers to them is what the caller was promised.
    /// Seen at work again, it is followed to that answer; left quiet for
    /// [`RECORD_GIVES_NONE`], the turn was stopped and nothing came of it
    fn on_stopped(&mut self, t: &Tab, same_folder: Option<bool>) -> Option<Step> {
        let now = Instant::now();
        // The wait runs from the last the tab was seen at work: words given
        // after the stop are worked on, and that is not quiet
        if self.stopped_since.is_none() || matches!(t.state, TabState::Busy | TabState::Background) {
            self.stopped_since = Some(now);
        }
        let since = self.stopped_since.unwrap_or(now);
        // Other words given after it are read off the record -- the person
        // saying something after the ask -- not off a screen that may only
        // have passed through a state between two looks
        let from = self.record_from.unwrap_or(0);
        let source = self.source(t);
        let after = match &source {
            Source::Here(path) => after_in(path, &self.text, from, Some(t.uid())),
            Source::Far(_) => self.far.moved_on,
            Source::Screen => None,
        };
        // The person's own words after it are followed. Words this app typed
        // -- another ask, an orchestration's brief, a script, a scheduled
        // prompt -- are not theirs, and neither is work seen with no record
        // to say whose words began it: the stopped turn came to nothing
        if after.is_some_and(|a| a.person) {
            self.redirected = true;
        } else if after.is_some_and(|a| a.app) || self.overtaken {
            self.superseded = true;
        }
        if self.superseded && !self.redirected {
            return Some(Step::Answer(stopped(self, same_folder)));
        }
        if self.redirected {
            if !quiet(t.state) || t.reply_settling() {
                return None;
            }
            // What it answered to those words, once their turn is over
            let (reply, read) = match &source {
                Source::Here(path) => (latest_reply(path, Some(t.uid())), "record"),
                // Off another machine's screen there is no telling the
                // person's answer from an ask put in after it
                _ if self.superseded => return Some(Step::Answer(stopped(self, same_folder))),
                _ => (t.last_response.clone(), "screen"),
            };
            return match reply {
                Some(reply) => Some(Step::Answer(answer(self, "DONE", Some(&reply), read, same_folder,
                    Some("the person stopped the turn asked in and gave the tab other words; this is what it answered to them")))),
                None => (since.elapsed() >= RECORD_GIVES_NONE).then(|| Step::Answer(stopped(self, same_folder))),
            };
        }
        (quiet(t.state) && since.elapsed() >= RECORD_GIVES_NONE).then(|| Step::Answer(stopped(self, same_folder)))
    }
}

/// The answer for a turn the person stopped before it answered
fn stopped(a: &Ask, same_folder: Option<bool>) -> Value {
    let mut v = answer(a, "STOPPED", None, "record", same_folder,
        Some("the person stopped the turn before it answered (a request of the tab's refused, or Esc); nothing came of it"));
    v["by_person"] = json!(true);
    v
}

/// The answer for a turn the record says failed: at the usage limit, the
/// limit's answer (asking again will not help until it lifts); any other
/// failure, [`failed`]
fn ended_badly(a: &Ask, t: &Tab, error: String, kind: crate::reader::FailKind, same_folder: Option<bool>) -> Value {
    if kind != crate::reader::FailKind::Limit {
        return failed(a, t, Some(error), kind, same_folder);
    }
    let mut v = answer(a, "LIMIT", None, "record", same_folder, Some("the tab hit its usage limit"));
    if !error.trim().is_empty() {
        v["error"] = json!(error);
    }
    v
}

/// One tick of one ask, against the tab it went to (`None`: gone) and whether
/// the caller's tab is free to be typed into.
///
/// `shown` is whether the tab's desk is the one in front: words for a tab on
/// a desk not in front wait for it (they are typed through the desk in
/// front), and the wait for them is the same wait, with the same end
pub fn step(
    a: &mut Ask,
    target: Option<&Tab>,
    caller_free: bool,
    same_folder: Option<bool>,
    shown: bool,
) -> Step {
    let now = Instant::now();
    if let Phase::Handing(text) = &a.phase {
        return if caller_free {
            Step::Hand(text.clone())
        } else {
            Step::Nothing
        };
    }
    if a.answered {
        return line_step(a, target);
    }
    // A turn of this ask's stopped: the wait for words given after it runs
    // from the last the tab was seen at work, every tick (see `on_stopped`)
    if a.stopped_since.is_some() && target.is_some_and(|t| matches!(t.state, TabState::Busy | TabState::Background)) {
        a.stopped_since = Some(now);
    }
    // The tab gave its answer and is saying its line. The answer is the reply
    // kept as its turn first ended, whatever it says next -- its line said
    // already, or the tab closed since -- and it goes to the caller at once:
    // the line is for the chat, and nobody waits on it. The ask stays for the
    // line (`line_step`)
    if let Some(held) = a.held.clone().filter(|_| !a.answered) {
        // The end of the turn comes by two hooks at once: this reply, and
        // the CLI's list of what still runs beside its conversation. Taken
        // before the list, a reply said while a command it left running went
        // on was the answer, and what the tab said once that command was
        // over reached nobody (2026-12-02). A CLI that hands over such a list
        // is given a moment for it
        if target.is_some_and(|t| a.list_awaited(t)) {
            return Step::Nothing;
        }
        a.answered = true;
        return a.replied(target, &held, "record", same_folder, None);
    }
    let Some(t) = target else {
        return Step::Answer(answer(
            a,
            "GONE",
            None,
            "none",
            None,
            Some("the tab was closed"),
        ));
    };
    if a.phase == Phase::Queued {
        if matches!(t.state, TabState::Exited) {
            return Step::Answer(answer(
                a,
                "EXIT",
                None,
                "none",
                same_folder,
                Some("the tab's program has ended"),
            ));
        }
        if turn_over(t.state) && shown {
            return Step::Send;
        }
        if now >= a.deadline && !shown {
            return Step::Answer(answer(
                a,
                "BUSY",
                None,
                "none",
                same_folder,
                Some("the tab's desk was not shown before the wait ran out; nothing was sent"),
            ));
        }
        if now >= a.deadline {
            return Step::Answer(answer(
                a,
                "BUSY",
                None,
                "none",
                same_folder,
                Some("the tab stayed busy; nothing was sent"),
            ));
        }
        return Step::Nothing;
    }
    // Sent: watch it work. A stopped ask that other words not the person's
    // came after is over, whatever those words are doing to the tab now: its
    // question, its failure, its answer are theirs
    if a.superseded && a.stopped_since.is_some() && !a.redirected {
        return Step::Answer(stopped(a, same_folder));
    }
    if t.state != TabState::Busy {
        a.busy_since = None;
    }
    match t.state {
        TabState::Busy => {
            a.seen_busy = true;
            // Quiet, and now at work again: whatever it is doing now may be
            // somebody else's turn (see `RECORD_GIVES_NONE`)
            if a.quiet_since.take().is_some() {
                a.overtaken = true;
            }
            a.background_since = None;
            let busy_since = *a.busy_since.get_or_insert(now);
            // Answered, and at work again: a question it stops at next is told
            // anew. At work for a moment between two looks at the same dialog
            // is not that ([`QUESTION_FORGOTTEN`])
            if busy_since.elapsed() >= QUESTION_FORGOTTEN {
                a.question_told = None;
            } else if let Some(told) = a.question_told.as_mut() {
                told.worked = true;
            }
            // The screen says busy; the record may know better. A record here
            // is read every few seconds; one on another machine through
            // `FarRead`, on a thread, a look every few seconds
            let due = match a.source(t) {
                Source::Here(_) => a.record_look.is_none_or(|at| at.elapsed() >= RECORD_AGAIN),
                _ => true,
            };
            if a.run.is_none() && busy_since.elapsed() >= RECORD_TRUSTED_AFTER && due {
                if matches!(a.source(t), Source::Here(_)) {
                    a.record_look = Some(now);
                }
                match a.outcome(t, true) {
                    Some(Outcome::Reply(reply)) => {
                        return a.replied(
                            Some(t),
                            &reply,
                            "record",
                            same_folder,
                            Some("the tab's own record says the turn ended, though its screen still looked busy"),
                        );
                    }
                    Some(Outcome::Failed { error, kind }) => {
                        return Step::Answer(ended_badly(a, t, error, kind, same_folder));
                    }
                    Some(Outcome::Stopped) => {
                        if let Some(step) = a.on_stopped(t, same_folder) {
                            return step;
                        }
                    }
                    None => {}
                }
            }
        }
        TabState::Background => {
            a.seen_busy = true;
            a.quiet_since = None;
            let since = *a.background_since.get_or_insert(now);
            if a.so_far.is_some() {
                if !t.helpers_out() && since.elapsed() >= LEFT_RUNNING {
                    let reply = a.recorded(t).or_else(|| a.so_far.take());
                    a.so_far = None;
                    return Step::Answer(answer(a, "DONE", reply.as_deref(), "record", same_folder, Some(
                        "work it started still runs behind its prompt, and it has said nothing more for 30 minutes; this is the last it said",
                    )));
                }
            } else if since.elapsed() >= BACKGROUND_GRACE
                && let Some(reply) = a.recorded(t)
            {
                return a.replied(Some(t), &reply, "record", same_folder, None);
            }
        }
        TabState::Question => {
            // A tab waiting on a person is not going to answer by itself, and
            // holding the line until the deadline would hide that for an hour.
            // Said once; the ask then goes on, and the answer the tab gives
            // once the person has answered it is passed on as any other
            a.quiet_since = None;
            let screen = tail(&t.last_screen, 12);
            // Which question, by the dialog's own words: the cursor moved to
            // another choice, a redraw, a clock on screen ask nothing new. A
            // question its hook reported before the screen drew it has no
            // words yet, and is the same one when they come
            let seen = Told { at: now, words: t.question_matched().map(screen_mark), hook: t.hook_question_at(), worked: false };
            // Another one is told only once the last has stood a while: the
            // same dialog redrawn with a clock or a spinner in it reads as
            // another every tick ([`QUESTION_RETELL`]). A tab seen at work
            // since -- the first approved, the next tool's dialog drawn a
            // moment after -- has moved on to another sooner
            let new = a.question_told.is_none_or(|was| {
                let stood = if was.worked { QUESTION_FORGOTTEN } else { QUESTION_RETELL };
                was.another(&seen) && was.at.elapsed() >= stood
            });
            if !new {
                if let Some(was) = a.question_told.as_mut() {
                    was.fill_in(&seen);
                }
                // Told already. The record may know better than the screen:
                // words on the screen taken for a question while the turn
                // went on and ended would otherwise hold the answer back
                // for good
                let due = match a.source(t) {
                    Source::Here(_) => a.record_look.is_none_or(|at| at.elapsed() >= RECORD_AGAIN),
                    _ => true,
                };
                // Only once the question has stood a while, as the busy road
                // waits: a turn begun a moment ago may not be in the record yet
                let stood = a.question_told.is_some_and(|was| was.at.elapsed() >= RECORD_TRUSTED_AFTER);
                if a.run.is_none() && due && stood {
                    if matches!(a.source(t), Source::Here(_)) {
                        a.record_look = Some(now);
                    }
                    match a.outcome(t, true) {
                        Some(Outcome::Reply(reply)) => {
                            return Step::Answer(answer(a, "DONE", Some(&reply), "record", same_folder,
                                Some("the tab's own record says the turn ended, though its screen still looked like a question")));
                        }
                        Some(Outcome::Failed { error, kind }) => return Step::Answer(ended_badly(a, t, error, kind, same_folder)),
                        Some(Outcome::Stopped) => {
                        if let Some(step) = a.on_stopped(t, same_folder) {
                            return step;
                        }
                    }
                        None => {}
                    }
                }
                return Step::Nothing;
            }
            a.question_told = Some(seen);
            return Step::Answer(answer(
                a,
                "QUESTION",
                Some(&screen),
                "screen",
                same_folder,
                Some("the tab is waiting for someone to approve or choose; its screen is in reply"),
            ));
        }
        TabState::Exited => {
            return Step::Answer(answer(
                a,
                "EXIT",
                None,
                "none",
                same_folder,
                Some("the tab's program has ended"),
            ));
        }
        TabState::Limit => {
            return Step::Answer(answer(
                a,
                "LIMIT",
                None,
                "none",
                same_folder,
                Some("the tab hit its usage limit"),
            ));
        }
        TabState::Failed => {
            // The words went to a tab whose last turn had failed, and it reads
            // that way until it starts on them: that failure is not this one's
            let sent = a.sent_at.unwrap_or(a.asked_at);
            if a.seen_busy || sent.elapsed() >= NEVER_SEEN_BUSY {
                return Step::Answer(failed(a, t, t.record_failure().map(str::to_string), t.record_fail_kind(), same_folder));
            }
        }
        TabState::Done | TabState::Wait => {
            let sent = a.sent_at.unwrap_or(a.asked_at);
            if a.seen_busy || sent.elapsed() >= NEVER_SEEN_BUSY {
                a.quiet_since.get_or_insert(now);
            }
        }
    }
    if let Some(since) = a.quiet_since {
        // A command: done once the shell has been quiet a moment, and its
        // answer is what it printed
        if let Some(from) = a.run.as_ref() {
            if since.elapsed() >= SCREEN_SETTLE {
                let (out, source) = run_output(t, from);
                return Step::Answer(answer(a, "DONE", Some(&out), source, same_folder, None));
            }
            return if a.phase == Phase::Waiting && now >= a.deadline {
                Step::Answer(answer(
                    a,
                    "PENDING",
                    None,
                    "none",
                    same_folder,
                    Some("still running; when it finishes you will be told in your tab, and shikisha inbox has its output"),
                ))
            } else {
                Step::Nothing
            };
        }
        // A tab that calls the stop hook is given a moment to: the screen can
        // read as finished just before the turn's end reaches the hook
        if a.hook_expected && !a.hook_seen && since.elapsed() < HOOK_GRACE {
            return Step::Nothing;
        }
        match a.source(t) {
            source @ (Source::Here(_) | Source::Far(_)) => {
                // A record here is read a few times a second at most; one on
                // another machine paces itself (`FarRead`)
                let due = match source {
                    Source::Here(_) => a.record_look.is_none_or(|at| at.elapsed() >= RECORD_SETTLED_AGAIN),
                    _ => true,
                };
                let settle = if a.so_far.is_some() { SO_FAR_SETTLE } else { SETTLE };
                if since.elapsed() >= settle && due {
                    if matches!(source, Source::Here(_)) {
                        a.record_look = Some(now);
                    }
                    // Told by the record before the tab's own reading turns to
                    // it, and for a CLI that reads as failed only by its hook,
                    // which may not be there
                    match a.outcome(t, false) {
                        Some(Outcome::Reply(reply)) => {
                            return a.replied(Some(t), &reply, "record", same_folder, None);
                        }
                        Some(Outcome::Failed { error, kind }) => {
                            return Step::Answer(ended_badly(a, t, error, kind, same_folder));
                        }
                        Some(Outcome::Stopped) => {
                        if let Some(step) = a.on_stopped(t, same_folder) {
                            return step;
                        }
                    }
                        None => {}
                    }
                }
                // A record that never gives this turn an answer is not waited
                // on for good. While the tab has done nothing since, what its
                // screen shows is this turn's, and answer enough; once it has
                // gone on to other work, its screen is that work's, and is
                // nobody's answer to this. Gone on is read off the record --
                // the person saying something after the ask -- and off the
                // screen having been seen to settle and start again; a record
                // where the ask cannot be found at all says nothing for the
                // screen, and the screen is not taken then either
                if since.elapsed() >= RECORD_GIVES_NONE {
                    // Said something so far, and its work is over: what it
                    // said after cannot be read, and the caller is told so
                    // rather than kept waiting for it
                    if let Some(so_far) = a.so_far.take() {
                        return Step::Answer(answer(
                            a,
                            "DONE",
                            Some(&so_far),
                            "record",
                            same_folder,
                            Some("the work behind the tab's prompt is over, and nothing it said after this could be read from its record; ask it if you need more"),
                        ));
                    }
                    let record_says = match &source {
                        Source::Here(path) => moved_on_in(path, &a.text, a.record_from.unwrap_or(0)),
                        _ => a.far.moved_on.map(|m| m.person || m.app),
                    };
                    if a.overtaken || record_says != Some(false) {
                        return Step::Answer(answer(
                            a,
                            "NOREPLY",
                            None,
                            "none",
                            same_folder,
                            Some("no reply to this ask is in the tab's record, and the tab has gone on to other work since"),
                        ));
                    }
                    let reply = t.last_response.clone().unwrap_or_else(|| tail(&t.last_screen, 40));
                    return Step::Answer(answer(
                        a,
                        "DONE",
                        Some(&reply),
                        "screen",
                        same_folder,
                        Some("the tab's record holds no reply to this ask; this is what its screen shows"),
                    ));
                }
            }
            Source::Screen => {
                let settle = if a.so_far.is_some() { SO_FAR_SETTLE } else { SCREEN_SETTLE };
                if since.elapsed() >= settle {
                    let reply = t
                        .last_response
                        .clone()
                        .unwrap_or_else(|| tail(&t.last_screen, 40));
                    return a.replied(Some(t), &reply, "screen", same_folder, None);
                }
            }
        }
    }
    // The caller held the line past what the tab has said so far (a caller
    // with no tab to be told in, see `runtime::tend_asks`): those words, then
    if a.phase == Phase::Waiting
        && now >= a.deadline
        && let Some(so_far) = a.so_far.clone()
    {
        return Step::Answer(answer(a, "WORKING", Some(&so_far), "record", same_folder, Some(WORKS_ON)));
    }
    if a.phase == Phase::Waiting && now >= a.deadline {
        return Step::Answer(answer(
            a,
            "PENDING",
            None,
            "none",
            same_folder,
            Some("still working; when it finishes you will be told in your tab, and shikisha inbox has its reply"),
        ));
    }
    Step::Nothing
}

/// One tick of an ask whose answer went to the caller and whose line is still
/// to come. It waits for the line only so long: not past the tab stopping in
/// another way (a question, a limit, an error, the end of its program, the
/// tab closed), nor past it sitting idle, nor past [`LINE_WAIT`]. The caller's
/// own wait has no say in it -- the caller has its answer, and a caller that
/// let go of the line long ago (the `shikisha` command hands its wait over
/// after 100 s) would end every longer answer's line before it was said
fn line_step(a: &mut Ask, target: Option<&Tab>) -> Step {
    let (Some(t), Some(reply)) = (target, a.held.clone()) else {
        a.lined = true;
        return Step::Lined;
    };
    let now = Instant::now();
    let stopped = matches!(t.state, TabState::Question | TabState::Exited | TabState::Limit | TabState::Failed);
    if quiet(t.state) {
        a.held_idle.get_or_insert(now);
    } else {
        a.held_idle = None;
    }
    let idle = a.held_idle.is_some_and(|at| at.elapsed() >= HELD_IDLE);
    // Its line, from its record, when the hook did not bring it: the last
    // thing it said, if that is not the answer itself and can be a line
    if !a.lined
        && (a.line_unheard || idle)
        && let Some(last) = a.recorded(t)
        && last.trim() != reply.trim()
        && let Ok(line) = crate::convo::confer::check_line(bare_line(&last), crate::config::confer().line_max, "the line")
    {
        a.late_line = Some(line);
        a.lined = true;
    }
    if a.lined || stopped || idle || a.held_at.is_some_and(|at| at.elapsed() >= LINE_WAIT) {
        a.lined = true;
        return Step::Lined;
    }
    Step::Nothing
}

/// What tells one question from another, for one already told of
/// ([`Ask::question_told`])
fn screen_mark(screen: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    screen.hash(&mut h);
    h.finish()
}

/// The last `n` lines of a screen with the blank ones at the bottom dropped
fn tail(screen: &str, n: usize) -> String {
    let lines: Vec<&str> = screen.lines().collect();
    let end = lines
        .iter()
        .rposition(|l| !l.trim().is_empty())
        .map(|i| i + 1)
        .unwrap_or(0);
    lines[end.saturating_sub(n)..end].join("\n")
}

/// What a named tab is, for deciding which command reaches it
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// An AI in a terminal, or a model tab: asked in words (`ask_tab`)
    Ai,
    /// A terminal running anything else: given a command (`tab_run`)
    Shell,
    /// A page: driven toward a goal (`browser_do`), with its pane
    Browser(usize),
    /// Nothing on this desk answers to it
    Missing,
}

/// What the tab `id` is on this desk. A page is found among the screens,
/// where its key is its id; everything else among the terminal tabs
pub fn kind_of(id: &str, surfaces: &[crate::view::Surface], tabs: &[Tab]) -> Kind {
    if let Some(pane) = surfaces
        .iter()
        .position(|s| matches!(s, crate::view::Surface::Browser { key, .. } if key == id))
    {
        return Kind::Browser(pane + 1);
    }
    match tabs
        .iter()
        .find(|t| t.id.as_deref() == Some(id) || t.called() == id)
    {
        Some(t) if t.is_ai() => Kind::Ai,
        Some(_) => Kind::Shell,
        None => Kind::Missing,
    }
}

/// The ids a person named in what they sent (`<@finch>`). Only these tabs may
/// be driven -- a shell typed into, a page operated -- by the AI that was
/// sent it, until the person sends that AI something else
pub fn named_in(text: &str) -> std::collections::HashSet<String> {
    let mut out = std::collections::HashSet::new();
    let mut rest = text;
    while let Some(at) = rest.find("<@") {
        rest = &rest[at + 2..];
        let Some(end) = rest.find('>') else { break };
        let id = &rest[..end];
        if !id.is_empty()
            && id
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.'))
        {
            out.insert(id.to_string());
        }
        rest = &rest[end + 1..];
    }
    out
}

/// Why a command does not reach a tab of the other kind, with the one that does
pub fn wrong_command(command: &str, id: &str, kind: Kind) -> Option<String> {
    let right = match kind {
        Kind::Ai => "ask_tab",
        Kind::Shell => "tab_run",
        Kind::Browser(_) => "browser_do",
        Kind::Missing => return None,
    };
    if right == command {
        return None;
    }
    let what = match kind {
        Kind::Ai => format!("<@{id}> is an AI: use ask_tab (`shikisha ask_tab {id} \"a line for the chat\" \"what you want it to do\"`)"),
        Kind::Shell => {
            format!("<@{id}> is a terminal, not an AI: use tab_run (`shikisha tab_run {id} \"a command\"`)")
        }
        Kind::Browser(_) => {
            format!("<@{id}> is a web page: use browser_do (`shikisha browser_do {id} \"what to get done on it\"`)")
        }
        Kind::Missing => unreachable!(),
    };
    Some(what)
}

/// A page being driven toward a goal for another tab (`browser_do`), waited on
pub struct WordsCall {
    pub reply: Option<Sender<Result<Value, String>>>,
    pub caller: Option<String>,
    /// Who the caller is, fixed as the run was asked for: the tab a late
    /// answer is typed into ([`handing`])
    pub caller_uid: Option<String>,
    pub target: String,
    pub pane: usize,
    pub goal: String,
    pub asked_at: Instant,
    pub deadline: Instant,
}

/// What the caller of `browser_do` is handed: how the run ended, and what the
/// page showed about the goal
pub fn words_answer(w: &WordsCall, code: i64, why: &str, found: &str) -> Value {
    let state = match code {
        0 => "DONE",
        -1 => "STOPPED",
        _ => "STUCK",
    };
    let reply = if found.trim().is_empty() { why } else { found };
    json!({
        "tab": w.target,
        "state": state,
        "reply": reply,
        "note": why,
        "source": "page",
        "seconds": w.asked_at.elapsed().as_secs(),
    })
}

/// What a reply that outlived the line it was asked on is filed under in the
/// caller's inbox (the caller is told it is there once it is free)
pub fn handed_subject(target: &str) -> String {
    format!("The reply of <@{target}> to what you asked earlier")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;

    struct Record(std::path::PathBuf);
    impl Record {
        fn path(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for Record {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    fn record(lines: &[Value]) -> Record {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!("asktab-{}-{n}.jsonl", std::process::id()));
        let mut f = std::fs::File::create(&path).unwrap();
        for l in lines {
            writeln!(f, "{l}").unwrap();
        }
        Record(path)
    }

    fn said(role: &str, text: &str) -> Value {
        json!({"type": role, "message": {"role": role, "content": [{"type": "text", "text": text}]}})
    }

    #[test]
    fn an_ask_carries_a_line_for_the_chat_and_the_old_form_is_refused_with_the_new() {
        let (t, line, text, _) = parse_ask(&[json!("<@otter>"), json!(" Review this? "), json!("the diff in src/p.rs")], 80).unwrap();
        assert_eq!((t.as_str(), line.as_str(), text.as_str()), ("otter", "Review this?", "the diff in src/p.rs"));
        let old = parse_ask(&[json!("otter"), json!("review the diff in src/p.rs")], 80).unwrap_err();
        assert!(old.contains(ASK_FORM), "{old}");
        let old = parse_ask(&[json!("otter"), json!("review"), json!({"timeout_ms": 5})], 80).unwrap_err();
        assert!(old.contains(ASK_FORM), "the options where the text now goes: {old}");
        let long = parse_ask(&[json!("otter"), json!("x".repeat(81)), json!("y")], 80).unwrap_err();
        assert!(long.contains("the most is 80"), "{long}");
        let (_, _, _, wait) = parse_ask(&[json!("otter"), json!("a"), json!("b"), json!({"timeout_ms": 5000})], 80).unwrap();
        assert_eq!(wait, Duration::from_millis(5000));
        // A command keeps its old form
        assert_eq!(parse(&[json!("sh"), json!("make")]).unwrap().1, "make");
    }

    fn sent_ask() -> Ask {
        let mut a = handing("caller".into(), None, "otter".into(), String::new());
        a.phase = Phase::Waiting;
        a.text = "review it".into();
        a.deadline = Instant::now() + Duration::from_secs(600);
        a.hook_expected = true;
        a
    }

    #[test]
    fn a_line_keeps_quotes_that_belong_to_the_sentence() {
        for line in ["「白鳥」、弾けたら素敵だね！", "`readDocument` を直しました。", "\"read\" calls \"check\"", "「認証」と「認可」"] {
            assert_eq!(bare_line(line), line);
        }
        assert_eq!(bare_line("  \"Ship it.\"  "), "Ship it.");
        assert_eq!(bare_line("「修正を確認しました。」"), "修正を確認しました。");
        assert_eq!(bare_line("`\"Ready.\"`"), "Ready.");
    }

    #[test]
    fn the_end_of_a_turn_keeps_the_reply_and_asks_once_for_the_line() {
        let mut a = sent_ask();
        let Hear::Hold(why) = a.hear_stop("Two findings: the parser drops the tail; the test is missing.", 80) else {
            panic!("the first end is held back")
        };
        assert!(why.contains("only one short line") && why.contains("at most 80 characters"), "{why}");
        assert_eq!(a.held.as_deref(), Some("Two findings: the parser drops the tail; the test is missing."));
        // Said too long: asked again with the reason, the reply kept as it was
        let Hear::Hold(again) = a.hear_stop(&"x".repeat(200), 80) else { panic!("asked again") };
        assert!(again.contains("the most is 80"), "{again}");
        assert_eq!(a.hear_stop("\"Two small things, both fixable.\"", 80), Hear::Line("Two small things, both fixable.".into()));
        assert!(a.lined);
        assert!(a.held.as_deref().unwrap().starts_with("Two findings"), "the answer is the reply, not the line");
        assert_eq!(a.hear_stop("anything", 80), Hear::Go, "once it has its line, the turn ends");
    }

    #[test]
    fn a_reply_kept_is_the_answer_and_goes_to_the_caller_at_once() {
        let mut t = Tab::spawn("otter".into(), &[crate::test_shell()], None, 10, 40, Default::default()).unwrap();
        // Busy saying its line: the caller is not kept waiting for it
        t.state = TabState::Busy;
        let mut a = sent_ask();
        assert!(matches!(a.hear_stop("The memo says ABC.", 80), Hear::Hold(_)));
        let Step::Answer(v) = step(&mut a, Some(&t), false, None, true) else { panic!("the caller was kept waiting for a line") };
        assert_eq!((v["state"].as_str(), v["reply"].as_str()), (Some("DONE"), Some("The memo says ABC.")));
        assert!(a.answered && a.owes_line(), "the ask is kept for the line");
        assert!(matches!(step(&mut a, Some(&t), false, None, true), Step::Nothing), "answered once, then the line is waited for");
        // Its line said: written down, and the ask forgotten
        assert_eq!(a.hear_stop("Read it: ABC.", 80), Hear::Line("Read it: ABC.".into()));
        assert!(!a.owes_line());
        assert!(matches!(step(&mut a, Some(&t), false, None, true), Step::Lined));
    }

    #[test]
    fn the_answer_kept_is_passed_on_even_when_the_line_or_the_closing_came_first() {
        let mut t = Tab::spawn("otter".into(), &[crate::test_shell()], None, 10, 40, Default::default()).unwrap();
        t.state = TabState::Busy;
        // The stop hook's calls are served before the asks are stepped: the
        // line can be heard before the answer has gone anywhere
        let mut a = sent_ask();
        assert!(matches!(a.hear_stop("The memo says ABC.", 80), Hear::Hold(_)));
        assert_eq!(a.hear_stop("Read it: ABC.", 80), Hear::Line("Read it: ABC.".into()));
        let Step::Answer(v) = step(&mut a, Some(&t), false, None, true) else { panic!("the answer was not passed on") };
        assert_eq!(v["reply"].as_str(), Some("The memo says ABC."), "the line was taken for the answer");
        assert!(!a.owes_line(), "nothing left to wait for");
        // The tab closed between giving its answer and the next look: the
        // answer it gave still goes, not "the tab was closed"
        let mut a = sent_ask();
        assert!(matches!(a.hear_stop("The memo says ABC.", 80), Hear::Hold(_)));
        let Step::Answer(v) = step(&mut a, None, false, None, true) else { panic!("the answer was not passed on") };
        assert_eq!((v["state"].as_str(), v["reply"].as_str()), (Some("DONE"), Some("The memo says ABC.")));
        assert!(matches!(step(&mut a, None, false, None, true), Step::Lined), "the closed tab says no line");
    }

    #[test]
    fn a_line_is_waited_for_past_the_callers_wait_but_not_past_the_tab_stopping() {
        let mut t = Tab::spawn("otter".into(), &[crate::test_shell()], None, 10, 40, Default::default()).unwrap();
        let answered = |t: &Tab| {
            let mut a = sent_ask();
            assert!(matches!(a.hear_stop("The memo says ABC.", 80), Hear::Hold(_)));
            assert!(matches!(step(&mut a, Some(t), false, None, true), Step::Answer(_)));
            a
        };
        // The caller let go long ago (the `shikisha` command hands its wait
        // over after 100 s, and every longer answer ended here): the line is
        // still waited for. Measured 2026-10-02: 3 of 3 such answers lost it
        t.state = TabState::Busy;
        let mut a = answered(&t);
        a.phase = Phase::Deliver;
        a.deadline = Instant::now() - Duration::from_secs(600);
        assert!(matches!(step(&mut a, Some(&t), false, None, true), Step::Nothing), "the caller's wait ended the line");
        // ...but not past the line's own wait
        a.held_at = Some(Instant::now() - LINE_WAIT);
        assert!(matches!(step(&mut a, Some(&t), false, None, true), Step::Lined));
        // Nor past the tab stopping in another way, or closing
        for state in [TabState::Question, TabState::Limit, TabState::Failed, TabState::Exited] {
            t.state = TabState::Busy;
            let mut a = answered(&t);
            t.state = state;
            assert!(matches!(step(&mut a, Some(&t), false, None, true), Step::Lined), "{state:?}");
        }
        t.state = TabState::Busy;
        let mut a = answered(&t);
        assert!(matches!(step(&mut a, None, false, None, true), Step::Lined), "the tab closed");
        // Nor while it sits idle, told to go on and not going
        t.state = TabState::Done;
        let mut a = answered(&t);
        assert!(matches!(step(&mut a, Some(&t), false, None, true), Step::Nothing), "idle a moment: still waiting");
        a.held_idle = Some(Instant::now() - HELD_IDLE);
        assert!(matches!(step(&mut a, Some(&t), false, None, true), Step::Lined), "idle too long");
    }

    #[test]
    fn a_line_the_hook_did_not_hear_is_read_from_the_record() {
        // The hook's ask for the line, put in the person's place the way
        // Codex files it: in a tag of its own
        let rec = record(&[
            said("user", "review it"),
            said("assistant", "The memo says ABC."),
            json!({"type": "response_item", "payload": {"type": "message", "role": "user", "content": [
                {"type": "input_text", "text": "<hook_prompt hook_run_id=\"stop:4:hooks.json\">Your full answer is kept separately. Reply with only one short line.</hook_prompt>"}
            ]}}),
            said("assistant", "I sent the memo's exact text."),
        ]);
        let mut a = sent_ask();
        assert!(matches!(a.hear_stop("The memo says ABC.", 80), Hear::Hold(_)));
        assert_eq!(a.hear_stop("", 80), Hear::Go, "nothing heard: the turn ends, not held again");
        assert!(a.line_unheard && !a.lined);
        // The record is where the line is (a tab with no record of its own
        // leaves it to the first sentence)
        let last = reply_in(rec.path(), "review it", 0).unwrap();
        assert_eq!(last, "I sent the memo's exact text.");
        assert_eq!(bare_line("\u{201c}Done.\u{201d}"), "Done.");
    }

    #[test]
    fn a_line_that_cannot_be_taken_twice_lets_the_turn_end() {
        let mut a = sent_ask();
        assert!(matches!(a.hear_stop("The answer.", 80), Hear::Hold(_)));
        assert!(matches!(a.hear_stop("one\ntwo", 80), Hear::Hold(_)));
        assert_eq!(a.hear_stop("one\ntwo", 80), Hear::Go);
        assert!(a.lined, "no line of its own: its first sentence is taken");
        let mut quiet = sent_ask();
        assert_eq!(quiet.hear_stop("   ", 80), Hear::Go, "nothing said, nothing to keep");
        let mut run = sent_ask();
        run.run = Some(RunFrom::default());
        assert_eq!(run.hear_stop("done", 80), Hear::Go, "a terminal's command owes no line");
    }

    /// The night of 2026-09-30: a Codex tab finished at 00:58 and its screen
    /// went on reading as busy until 09:26, so the answer sat in its record
    /// all night. The record said the turn was over; that is enough
    #[test]
    fn a_turn_the_record_says_is_over_is_answered_whatever_the_screen_says() {
        let q = "Review far-keep-plan.ja.md adversarially and reply with the findings only.";
        let codex_said = |role: &str, kind: &str, text: &str| {
            json!({"type": "response_item", "payload": {"type": "message", "role": role, "content": [{"type": kind, "text": text}]}})
        };
        let event = |kind: &str| json!({"type": "event_msg", "payload": {"type": kind, "turn_id": "t4"}});
        let mut lines = vec![
            codex_said("user", "input_text", "an earlier review"),
            codex_said("assistant", "output_text", "the earlier findings"),
            event("task_complete"),
            event("task_started"),
            codex_said("user", "input_text", q),
            codex_said("assistant", "output_text", "Reading the plan first."),
        ];
        let working = record(&lines);
        assert_eq!(
            reply_when_over(working.path(), q, 0),
            None,
            "a turn still going on is not answered from the record, however much it has said"
        );
        lines.push(codex_said("assistant", "output_text", "Section 5 is not enough: ..."));
        lines.push(event("task_complete"));
        let over = record(&lines);
        // What the AI said in one breath is read as one answer, as `reply_in` reads it
        let reply = reply_when_over(over.path(), q, 0).expect("the turn is over and its answer is in the record");
        assert!(reply.ends_with("Section 5 is not enough: ..."), "{reply}");
        assert_eq!(Some(reply), reply_in(over.path(), q, 0), "the same answer the quiet screen would have fetched");
        // The end of an EARLIER turn is not the end of this one
        let early = record(&lines[..5]);
        assert_eq!(reply_when_over(early.path(), q, 0), None);
    }

    /// Claude Code: an answer that stops for a tool is the middle of the turn
    #[test]
    fn a_claude_turn_is_over_at_the_answer_that_says_it_ended() {
        let q = "What is in secret.txt? Reply with only its contents.";
        let stop = |text: &str, why: &str| {
            json!({"type": "assistant", "message": {"role": "assistant", "stop_reason": why, "content": [{"type": "text", "text": text}]}})
        };
        let mid = record(&[said("user", q), stop("Let me look.", "tool_use")]);
        assert_eq!(reply_when_over(mid.path(), q, 0), None);
        // Measured 2026-09-30: the model's thinking is filed first, stamped
        // with the answer's `end_turn`, minutes before the words arrive. An
        // aside said on the way is not the answer
        let thinking = json!({"type": "assistant", "message": {"role": "assistant", "stop_reason": "end_turn", "content": [{"type": "thinking", "thinking": ""}]}});
        let early = record(&[said("user", q), thinking.clone(), stop("Let me look.", "tool_use")]);
        assert_eq!(reply_when_over(early.path(), q, 0), None, "a line of thinking is not the end of the turn");
        // The line Claude Code files once, last, at the end of every turn
        let ended = record(&[
            said("user", q),
            thinking,
            stop("Let me look.", "tool_use"),
            json!({"type": "system", "subtype": "turn_duration", "durationMs": 9000}),
        ]);
        assert!(reply_when_over(ended.path(), q, 0).is_some_and(|r| r.ends_with("Let me look.")));
        let done = record(&[said("user", q), stop("Let me look.", "tool_use"), stop("ALPHA-42", "end_turn")]);
        let reply = reply_when_over(done.path(), q, 0).expect("the turn ended");
        assert!(reply.ends_with("ALPHA-42"), "{reply}");
        assert_eq!(Some(reply), reply_in(done.path(), q, 0));
    }

    /// Measured 2026-09-30: an AI answered "still waiting", left the wait in
    /// the background and ended its turn; woken by that job, it began a new
    /// one, and its screen turned busy. The turn asked in is over -- but it is
    /// still on the job, and what it said before is not the answer
    #[test]
    fn a_turn_begun_since_holds_the_answer_back() {
        let q = "Wait 90 seconds, then tell me what is in memo-3.txt.";
        let turn_end = json!({"type": "system", "subtype": "turn_duration", "durationMs": 15000});
        let mut lines = vec![
            said("user", q),
            json!({"type": "assistant", "message": {"role": "assistant", "stop_reason": "end_turn", "content": [{"type": "text", "text": "Waiting in the background; I will read it after."}]}}),
            turn_end.clone(),
        ];
        let answered = record(&lines);
        assert!(reply_when_over(answered.path(), q, 0).is_some(), "nothing began since: that is the answer");
        lines.push(json!({"type": "user", "message": {"role": "user", "content": "<task-notification>the wait is over</task-notification>"}}));
        let woken = record(&lines);
        assert_eq!(reply_when_over(woken.path(), q, 0), None, "a new turn is going on");
        lines.push(json!({"type": "assistant", "message": {"role": "assistant", "stop_reason": "end_turn", "content": [{"type": "text", "text": "memo-3 says ZETA-9"}]}}));
        lines.push(turn_end);
        let done = record(&lines);
        assert!(reply_when_over(done.path(), q, 0).is_some_and(|r| r.ends_with("memo-3 says ZETA-9")));
    }

    /// Measured 2026-10-19: asked for a long piece of work, an AI ended its
    /// turn with two helpers out ("waiting for verify and the review"), was
    /// woken as each came back, and gave its report 40 minutes on. The
    /// report is in the turns its helpers woke it for, and is read once the
    /// last of them has ended
    #[test]
    fn the_answer_of_a_tab_that_worked_on_is_what_it_said_last() {
        let q = "Make the console run on the staging stack, then open a PR.";
        let turn_end = json!({"type": "system", "subtype": "turn_duration", "durationMs": 15000});
        let ended = |text: &str| json!({"type": "assistant", "message": {"role": "assistant", "stop_reason": "end_turn", "content": [{"type": "text", "text": text}]}});
        let woken = json!({"type": "user", "message": {"role": "user", "content": "<task-notification>\n<task-id>a1</task-id>\n</task-notification>"}});
        let mut lines = vec![
            said("user", q),
            ended("Waiting for verify and the review; I will go on when they end."),
            turn_end.clone(),
            woken.clone(),
            ended("Verify passed; the review is still going."),
            turn_end.clone(),
            woken,
        ];
        let going = record(&lines);
        assert!(matches!(outcome(going.path(), q, 0, Look::Turn), Some(Outcome::Reply(_))), "the turn asked in has ended");
        assert_eq!(outcome(going.path(), q, 0, Look::On), None, "a turn it was woken for is going on");
        lines.push(ended("Done: the console runs on staging, and PR #12 is open."));
        lines.push(turn_end);
        let done = record(&lines);
        let reply = |path: &Path| match outcome(path, q, 0, Look::On) {
            Some(Outcome::Reply(r)) => r,
            other => panic!("{other:?}"),
        };
        assert!(reply(done.path()).ends_with("Done: the console runs on staging, and PR #12 is open."), "{}", reply(done.path()));
        // Words given it after are somebody else's turn, and their answer
        // is not this one's
        lines.push(said("user", "Thanks. Now tidy the README."));
        lines.push(ended("The README is tidied."));
        lines.push(json!({"type": "system", "subtype": "turn_duration", "durationMs": 900}));
        let later = record(&lines);
        let said = reply(later.path());
        assert!(said.ends_with("PR #12 is open.") && !said.contains("README"), "{said}");
    }

    /// The same in a record as Claude Code 2.1.303 writes it (measured
    /// 2026-10-19): beside each message it keeps a copy of what it sent the
    /// model, the person's words and the stop hook's reason among them. Read
    /// as said, the hook's reason was the person speaking, and the answer
    /// ended at the words said so far
    #[test]
    fn what_was_sent_to_the_model_does_not_cut_the_answer_short() {
        let q = "Start one helper in the background, then report what it found.";
        let ended = |text: &str| json!({"type": "assistant", "message": {"role": "assistant", "stop_reason": "end_turn", "content": [{"type": "text", "text": text}]}});
        let sent = |content: Value| json!({"type": "api-request-blob", "sessionId": "s", "hash": "h", "message": {"role": "user", "content": content}});
        let reason = "Stop hook feedback:
Your full answer is kept separately. Reply with only one short line.";
        let rec = record(&[
            said("user", q),
            sent(json!([{"type": "text", "text": q}])),
            ended("WAITING FOR THE HELPER"),
            sent(json!(reason)),
            json!({"type": "user", "isMeta": true, "message": {"role": "user", "content": reason}}),
            ended("Waiting on one helper."),
            json!({"type": "system", "subtype": "turn_duration", "durationMs": 4000}),
            json!({"type": "user", "message": {"role": "user", "content": "<task-notification>
<task-id>a1</task-id>
<result>K7</result>
</task-notification>"}}),
            ended("FINAL: K7"),
            json!({"type": "system", "subtype": "turn_duration", "durationMs": 3000}),
        ]);
        let Some(Outcome::Reply(reply)) = outcome(rec.path(), q, 0, Look::On) else { panic!("no answer") };
        assert!(reply.ends_with("FINAL: K7"), "{reply}");
    }

    /// The same, as the caller hears it: what was said while the helpers
    /// were out is passed on once as said so far, nothing more while they
    /// are, and the ask goes on past its line for the answer at the end
    #[test]
    fn a_tab_with_work_going_on_is_followed_to_its_end() {
        let mut t = Tab::spawn("otter".into(), &[crate::test_shell()], None, 10, 40, Default::default()).unwrap();
        t.state = TabState::Busy;
        t.helper_says("a1", true);
        let mut a = sent_ask();
        assert!(matches!(a.hear_stop("Waiting for verify and the review.", 80), Hear::Hold(_)));
        let Step::Answer(v) = step(&mut a, Some(&t), false, None, true) else { panic!("what it said so far was kept back") };
        assert_eq!((v["state"].as_str(), v["reply"].as_str()), (Some("WORKING"), Some("Waiting for verify and the review.")));
        assert_eq!(a.so_far.as_deref(), Some("Waiting for verify and the review."));
        // Its line said, and settled: the ask is kept, for what comes after
        assert_eq!(a.hear_stop("Two checks still out.", 80), Hear::Line("Two checks still out.".into()));
        assert!(matches!(step(&mut a, Some(&t), false, None, true), Step::Lined));
        assert!(a.carry_on(), "the ask was let go of at its line");
        assert!(a.follows_on(), "nothing more is sent it till its work is over");
        a.phase = Phase::Deliver;
        // Woken by its helpers and back at rest with one still out: the caller
        // is not told again
        for state in [TabState::Busy, TabState::Background] {
            t.state = state;
            assert!(matches!(step(&mut a, Some(&t), false, None, true), Step::Nothing), "{state:?}");
        }
        // All of it back, and the tab at rest: that is the answer
        t.helper_says("a1", false);
        t.state = TabState::Done;
        t.last_response = Some("Done: PR #12 is open.".into());
        assert!(matches!(step(&mut a, Some(&t), false, None, true), Step::Nothing), "not settled yet");
        a.quiet_since = Some(Instant::now() - SCREEN_SETTLE);
        assert!(
            matches!(step(&mut a, Some(&t), false, None, true), Step::Nothing),
            "a helper back wakes its AI a moment after, and the tab reads as finished in between"
        );
        a.quiet_since = Some(Instant::now() - SO_FAR_SETTLE);
        let Step::Answer(v) = step(&mut a, Some(&t), false, None, true) else { panic!("the end was not passed on") };
        assert_eq!((v["state"].as_str(), v["reply"].as_str()), (Some("DONE"), Some("Done: PR #12 is open.")));
        assert!(!a.follows_on(), "answered: free to be asked again");
        // A tab with nothing going on behind its prompt answers as before
        let mut t = Tab::spawn("finch".into(), &[crate::test_shell()], None, 10, 40, Default::default()).unwrap();
        t.state = TabState::Busy;
        let mut a = sent_ask();
        assert!(matches!(a.hear_stop("The memo says ABC.", 80), Hear::Hold(_)));
        let Step::Answer(v) = step(&mut a, Some(&t), false, None, true) else { panic!() };
        assert_eq!(v["state"].as_str(), Some("DONE"));
        assert!(!a.carry_on(), "an answer that is the answer lets the ask go at its line");
    }

    /// A review, 2026-10-20: what it said so far was read from its record
    /// (its stop hook heard nothing), and its answer came through the hook
    /// with a line. Once that line is said the ask is over: it is not taken
    /// up again for having said something so far once
    #[test]
    fn an_answer_given_is_not_followed_on_again() {
        let mut t = Tab::spawn("otter".into(), &[crate::test_shell()], None, 10, 40, Default::default()).unwrap();
        t.state = TabState::Busy;
        let mut a = sent_ask();
        a.phase = Phase::Deliver;
        a.so_far = Some("Waiting for the review.".into());
        assert!(matches!(a.hear_stop("The review found one bug.", 80), Hear::Hold(_)));
        let Step::Answer(v) = step(&mut a, Some(&t), false, None, true) else { panic!("the answer was not passed on") };
        assert_eq!((v["state"].as_str(), v["reply"].as_str()), (Some("DONE"), Some("The review found one bug.")));
        assert_eq!(a.hear_stop("One bug found.", 80), Hear::Line("One bug found.".into()));
        assert!(matches!(step(&mut a, Some(&t), false, None, true), Step::Lined));
        assert!(!a.carry_on() && !a.follows_on(), "taken up again after its answer");
    }

    /// A caller with no tab to be told in later holds the line for the
    /// answer; if its wait runs out first, it hears what was said so far
    #[test]
    fn a_wait_that_runs_out_hears_what_was_said_so_far() {
        let mut t = Tab::spawn("otter".into(), &[crate::test_shell()], None, 10, 40, Default::default()).unwrap();
        t.state = TabState::Background;
        let mut a = sent_ask();
        a.caller = None;
        a.so_far = Some("Waiting for the review.".into());
        assert!(matches!(step(&mut a, Some(&t), false, None, true), Step::Nothing));
        a.deadline = Instant::now() - Duration::from_secs(1);
        let Step::Answer(v) = step(&mut a, Some(&t), false, None, true) else { panic!("the wait ran out unheard") };
        assert_eq!((v["state"].as_str(), v["reply"].as_str()), (Some("WORKING"), Some("Waiting for the review.")));
    }

    /// A helper says when it is back and is waited for however long; a
    /// command left running may be a server that never ends, and the caller
    /// is not kept waiting on it for good
    #[test]
    fn work_left_running_is_not_waited_on_for_good() {
        let mut t = Tab::spawn("otter".into(), &[crate::test_shell()], None, 10, 40, Default::default()).unwrap();
        t.state = TabState::Background;
        let mut a = sent_ask();
        a.phase = Phase::Deliver;
        a.so_far = Some("The dev server is up; checking the pages.".into());
        a.background_since = Some(Instant::now() - LEFT_RUNNING);
        t.helper_says("a1", true);
        assert!(matches!(step(&mut a, Some(&t), false, None, true), Step::Nothing), "a helper out is waited for");
        t.helper_says("a1", false);
        a.background_since = Some(Instant::now() - LEFT_RUNNING / 2);
        assert!(matches!(step(&mut a, Some(&t), false, None, true), Step::Nothing), "not yet");
        a.background_since = Some(Instant::now() - LEFT_RUNNING);
        let Step::Answer(v) = step(&mut a, Some(&t), false, None, true) else { panic!("waited on for good") };
        assert_eq!((v["state"].as_str(), v["reply"].as_str()), (Some("DONE"), Some("The dev server is up; checking the pages.")));
    }

    /// A tab that reads as at work behind its prompt for long has the reason
    /// written down, as a busy one has: a command answered ten minutes after
    /// it ended left nothing to say what had held it (2026-10-20)
    #[test]
    fn a_long_wait_on_work_behind_the_prompt_says_why() {
        let mut a = sent_ask();
        a.sent_at = Some(Instant::now() - WHY_AGAIN);
        assert!(a.time_to_say_why(TabState::Background));
        assert!(!a.time_to_say_why(TabState::Background), "not again so soon");
        a.why_said = None;
        assert!(a.time_to_say_why(TabState::Busy));
        a.why_said = None;
        assert!(!a.time_to_say_why(TabState::Done), "nothing held up");
    }

    /// A record with no marks (Gemini) is never answered from here: the
    /// screen goes on deciding, as before
    #[test]
    fn a_record_without_marks_leaves_it_to_the_screen() {
        let q = "Summarise the log.";
        let f = record(&[
            json!({"type": "user", "content": q}),
            json!({"type": "gemini", "content": "The log shows three errors."}),
        ]);
        assert_eq!(reply_when_over(f.path(), q, 0), None);
    }

    /// Measured 2026-10-12: a Codex review stopped at "Selected model is at
    /// capacity". Its record filed a completion carrying the error and no
    /// answer, the ask looked for an answer that would never come, and the
    /// AI that asked for the review waited for good. Then the person asked
    /// the reviewer something of their own -- and its answer to them was
    /// handed over as the review
    #[test]
    fn a_turn_the_model_could_not_take_is_a_failure_and_not_an_answer() {
        let q = "Adversarially review commit 5ced063 and reply with the findings only.";
        let codex_said = |role: &str, kind: &str, text: &str| {
            json!({"type": "response_item", "payload": {"type": "message", "role": role, "content": [{"type": kind, "text": text}]}})
        };
        let started = json!({"type": "event_msg", "payload": {"type": "task_started"}});
        let error = "Selected model is at capacity. Please try a different model.";
        let mut lines = vec![
            started.clone(),
            codex_said("user", "input_text", q),
            codex_said("assistant", "output_text", "Checking the diff against the design first."),
            json!({"type": "event_msg", "payload": {"type": "task_complete", "last_agent_message": null,
                "error": {"message": error, "codex_error_info": "server_overloaded"}}}),
        ];
        let failed = record(&lines);
        assert_eq!(reply_in(failed.path(), q, 0), None, "what it said on the way is not an answer");
        assert_eq!(reply_when_over(failed.path(), q, 0), None);
        assert_eq!(failure_in(failed.path(), q, 0).as_deref(), Some(error));

        // The person's own question afterwards, and its answer: not the review's
        lines.push(started);
        lines.push(codex_said("user", "input_text", "Why did the collaboration stop?"));
        lines.push(codex_said("assistant", "output_text", "The model was at capacity."));
        lines.push(json!({"type": "event_msg", "payload": {"type": "task_complete", "last_agent_message": "The model was at capacity.", "error": null}}));
        let later = record(&lines);
        assert_eq!(reply_in(later.path(), q, 0), None);
        assert_eq!(reply_when_over(later.path(), q, 0), None);
        assert_eq!(failure_in(later.path(), q, 0).as_deref(), Some(error), "the review still failed");
        assert_eq!(failure_in(later.path(), "Why did the collaboration stop?", 0), None);
        // The record says the tab went on to the person's turn: its screen is
        // not the review's answer
        assert_eq!(moved_on_in(later.path(), q, 0), Some(true));
        assert_eq!(moved_on_in(failed.path(), q, 0), Some(false));
        assert_eq!(moved_on_in(failed.path(), "never asked", 0), None, "not found says nothing");
        assert_eq!(
            reply_in(later.path(), "Why did the collaboration stop?", 0).as_deref(),
            Some("The model was at capacity.")
        );
    }

    /// Where the record marks the turn's end, that is where its answer ends:
    /// words the person put in while it ran are still that turn, and what
    /// follows the end is not. A Codex at its usage limit is the limit, not a
    /// failure to try again
    #[test]
    fn the_turn_ends_where_its_record_says_and_a_limit_is_a_limit() {
        let q = "Review the parser change.";
        let codex_said = |role: &str, kind: &str, text: &str| {
            json!({"type": "response_item", "payload": {"type": "message", "role": role, "content": [{"type": kind, "text": text}]}})
        };
        let started = json!({"type": "event_msg", "payload": {"type": "task_started"}});
        let complete = json!({"type": "event_msg", "payload": {"type": "task_complete", "error": null}});
        let steered = record(&[
            started.clone(),
            codex_said("user", "input_text", q),
            codex_said("assistant", "output_text", "Looking at the diff."),
            codex_said("user", "input_text", "also check the tests"),
            codex_said("assistant", "output_text", "Two findings, and the tests miss the tail."),
            complete.clone(),
            started,
            codex_said("user", "input_text", "something else"),
            codex_said("assistant", "output_text", "An answer to something else."),
            complete,
        ]);
        assert_eq!(
            reply_in(steered.path(), q, 0).as_deref(),
            Some("Two findings, and the tests miss the tail."),
            "the answer after the person's words in the same turn, and not the next turn's"
        );
        let limited = record(&[
            codex_said("user", "input_text", q),
            json!({"type": "event_msg", "payload": {"type": "task_complete", "error":
                {"message": "You've hit your usage limit.", "codex_error_info": "usage_limit_exceeded"}}}),
        ]);
        assert_eq!(
            outcome_in(limited.path(), q, 0),
            Some(Outcome::Failed { error: "You've hit your usage limit.".into(), kind: crate::reader::FailKind::Limit })
        );
        // A request the provider would not answer is a failure of its own kind
        let refused = record(&[
            codex_said("user", "input_text", q),
            json!({"type": "event_msg", "payload": {"type": "task_complete", "last_agent_message": null, "error":
                {"message": "This content was flagged for possible cybersecurity risk.", "codex_error_info": "cyber_policy"}}}),
        ]);
        assert_eq!(
            outcome_in(refused.path(), q, 0).map(|o| match o {
                Outcome::Failed { kind, .. } => kind,
                other => panic!("a refusal is not {other:?}"),
            }),
            Some(crate::reader::FailKind::Refused)
        );
        // A turn the person stopped -- its dialog refused, or Esc -- is not
        // answered with what it said on the way
        let stopped = record(&[
            codex_said("user", "input_text", q),
            codex_said("assistant", "output_text", "I will run the test suite first."),
            json!({"type": "event_msg", "payload": {"type": "turn_aborted", "reason": "interrupted"}}),
        ]);
        assert_eq!(outcome_in(stopped.path(), q, 0), Some(Outcome::Stopped));
        assert_eq!(reply_in(stopped.path(), q, 0), None);
        assert_eq!(outcome_when_over(stopped.path(), q, 0), Some(Outcome::Stopped));
    }

    /// What the AI said to the person's next words is the person's answer,
    /// even where the record marks no ends at all
    #[test]
    fn the_reply_ends_where_the_person_speaks_again() {
        let q = "Summarise the log.";
        let f = record(&[
            said("user", q),
            said("assistant", "Three errors, all in the parser."),
            said("user", "something else"),
            said("assistant", "An answer to something else."),
        ]);
        assert_eq!(reply_in(f.path(), q, 0).as_deref(), Some("Three errors, all in the parser."));
        let none_yet = record(&[said("user", q), said("user", "something else"), said("assistant", "theirs")]);
        assert_eq!(reply_in(none_yet.path(), q, 0), None);
    }

    /// A tab that stops to ask a person is said to the caller once, and the
    /// ask goes on: once the person answers and the tab finishes, its answer
    /// is the caller's like any other (2026-10-12: a review answered "waiting
    /// for approval" went on to be written, and reached nobody)
    #[test]
    fn a_question_is_told_once_and_the_answer_after_it_still_comes() {
        let mut t = Tab::spawn("otter".into(), &[crate::test_shell()], None, 10, 40, Default::default()).unwrap();
        let mut a = sent_ask();
        a.hook_expected = false;
        t.state = TabState::Question;
        let Step::Answer(v) = step(&mut a, Some(&t), false, None, true) else { panic!("the question is not told") };
        assert_eq!(v["state"], "QUESTION");
        a.phase = Phase::Deliver;
        assert!(matches!(step(&mut a, Some(&t), false, None, true), Step::Nothing), "told again while it still waits");
        // At work for a moment between two looks: the same dialog
        t.state = TabState::Busy;
        assert!(matches!(step(&mut a, Some(&t), false, None, true), Step::Nothing));
        t.state = TabState::Question;
        assert!(matches!(step(&mut a, Some(&t), false, None, true), Step::Nothing), "a moment at work read as the question answered");
        // At work a while: answered, and the next is another
        t.state = TabState::Busy;
        a.busy_since = Some(Instant::now() - QUESTION_FORGOTTEN);
        assert!(matches!(step(&mut a, Some(&t), false, None, true), Step::Nothing));
        t.state = TabState::Question;
        assert!(matches!(step(&mut a, Some(&t), false, None, true), Step::Answer(_)), "a second question, once answered the first, is told");
        assert!(matches!(step(&mut a, Some(&t), false, None, true), Step::Nothing), "the same question, told again");
        t.state = TabState::Done;
        assert!(matches!(step(&mut a, Some(&t), false, None, true), Step::Nothing), "settling");
        a.quiet_since = Some(Instant::now() - SCREEN_SETTLE - Duration::from_secs(1));
        let Step::Answer(v) = step(&mut a, Some(&t), false, None, true) else { panic!("the answer after the question did not come") };
        assert_eq!(v["state"], "DONE");
    }

    /// Another question while the tab still waits is told once the last has
    /// stood a while, not as often as the screen redraws it
    #[test]
    fn another_question_is_not_told_as_often_as_the_screen_redraws() {
        let mut t = Tab::spawn("otter".into(), &[crate::test_shell()], None, 10, 40, Default::default()).unwrap();
        let mut a = sent_ask();
        a.hook_expected = false;
        a.phase = Phase::Deliver;
        t.state = TabState::Question;
        t.hook_says(TabState::Question, 1);
        assert!(matches!(step(&mut a, Some(&t), false, None, true), Step::Answer(_)), "the first is told");
        for ms in 2..40 {
            t.hook_says(TabState::Question, ms);
            assert!(matches!(step(&mut a, Some(&t), false, None, true), Step::Nothing), "told again at {ms}");
        }
        if let Some(told) = a.question_told.as_mut() {
            told.at = Instant::now() - QUESTION_RETELL;
        }
        t.hook_says(TabState::Question, 41);
        assert!(matches!(step(&mut a, Some(&t), false, None, true), Step::Answer(_)), "another, once the last has stood a while");
        // The first approved and the next tool's dialog drawn a moment after:
        // at work in between, if only for a moment, it is told sooner
        t.state = TabState::Busy;
        assert!(matches!(step(&mut a, Some(&t), false, None, true), Step::Nothing));
        t.state = TabState::Question;
        t.hook_says(TabState::Question, 50);
        assert!(matches!(step(&mut a, Some(&t), false, None, true), Step::Nothing), "not on the very next look");
        if let Some(told) = a.question_told.as_mut() {
            told.at = Instant::now() - QUESTION_FORGOTTEN;
        }
        assert!(matches!(step(&mut a, Some(&t), false, None, true), Step::Answer(_)), "the next dialog was held back half a minute");
    }

    /// The end of a turn comes by two hooks: the reply, and the list of what
    /// still runs beside the conversation. A reply that comes first waits a
    /// moment for the list, and a command left running then makes it what
    /// the tab has said so far, not the answer (2026-12-02)
    #[test]
    fn a_reply_waits_a_moment_for_the_list_of_what_still_runs() {
        let mut t = Tab::spawn("otter".into(), &[crate::test_shell()], None, 10, 40, Default::default()).unwrap();
        t.state = TabState::Busy;
        // A CLI that says what runs beside it, nothing running as of its last turn
        t.running_says(&crate::agenthook::Running::default());
        let mut a = sent_ask();
        assert!(matches!(a.hear_stop("Running the tests in the background; waiting for the results.", 80), Hear::Hold(_)));
        // The reply came a while after that list: this turn's has not come yet
        a.held_at = Some(Instant::now() + LIST_GRACE * 2);
        assert!(matches!(step(&mut a, Some(&t), false, None, true), Step::Nothing), "taken before the list came");
        t.running_says(&crate::agenthook::Running { helpers: vec![], other: true });
        let Step::Answer(v) = step(&mut a, Some(&t), false, None, true) else { panic!("held back past the list") };
        assert_eq!(v["state"], "WORKING", "{v}");
        // A CLI that never hands over a list is not waited on
        let mut t = Tab::spawn("finch".into(), &[crate::test_shell()], None, 10, 40, Default::default()).unwrap();
        t.state = TabState::Busy;
        let mut a = sent_ask();
        assert!(matches!(a.hear_stop("The memo says ABC.", 80), Hear::Hold(_)));
        assert!(matches!(step(&mut a, Some(&t), false, None, true), Step::Answer(_)));
        // A list that came a moment before the reply is this turn's: nothing
        // runs, and the reply is the answer at once
        let mut t = Tab::spawn("heron".into(), &[crate::test_shell()], None, 10, 40, Default::default()).unwrap();
        t.state = TabState::Busy;
        t.running_says(&crate::agenthook::Running::default());
        let mut a = sent_ask();
        assert!(matches!(a.hear_stop("The memo says ABC.", 80), Hear::Hold(_)));
        let Step::Answer(v) = step(&mut a, Some(&t), false, None, true) else { panic!("waited for a list it had") };
        assert_eq!(v["state"], "DONE");
    }

    /// A conversation taken up again (`--resume`) has handed over no list yet
    /// when its first reply comes: the list comes with that reply, and a
    /// command left running makes it what the tab has said so far
    #[test]
    fn a_resumed_conversation_has_its_list_with_its_first_reply() {
        let mut t = Tab::spawn("otter".into(), &[crate::test_shell()], None, 10, 40, Default::default()).unwrap();
        t.state = TabState::Busy;
        assert!(t.running_listed_at().is_none(), "no list before its first reply");
        let mut a = sent_ask();
        // As `confer_stop` takes it: the list first, then what was said
        let stop = json!({"background_tasks": [{"id": "b1", "type": "local_bash", "status": "running"}]});
        let running = crate::agenthook::list_with_reply(Some(&crate::agenthook::list_for_reply(&stop))).unwrap();
        t.running_says(&running);
        assert!(matches!(a.hear_stop("Running the suite in the background; waiting for the results.", 80), Hear::Hold(_)));
        let Step::Answer(v) = step(&mut a, Some(&t), false, None, true) else { panic!("no answer") };
        assert_eq!(v["state"], "WORKING", "{v}");
    }

    /// A tab that answered and went on by itself -- woken by a command it
    /// left running -- has what it said then passed on; anybody speaking to
    /// it ends the watch (2026-12-02: three reports reached nobody)
    #[test]
    fn what_a_tab_says_by_itself_after_its_answer_is_passed_on() {
        let q = "Implement the parser change and run the full test suite.";
        let ended = |text: &str| json!({"type": "assistant", "message": {"role": "assistant", "stop_reason": "end_turn", "content": [{"type": "text", "text": text}]}});
        let turn_end = json!({"type": "system", "subtype": "turn_duration", "durationMs": 4000});
        let mut lines = vec![said("user", q), ended("Running the suite in the background; waiting for the results."), turn_end.clone()];
        let rec = record(&lines);
        let mut t = Tab::spawn("otter".into(), &[crate::test_shell()], None, 10, 40, Default::default()).unwrap();
        let mut w = Afterword {
            caller_box: "box".into(),
            caller_id: "lead".into(),
            target: "otter".into(),
            target_uid: Some(t.uid().to_string()),
            desk: None,
            path: rec.path().to_path_buf(),
            from: std::fs::metadata(rec.path()).unwrap().len(),
            said: "Running the suite in the background; waiting for the results.".into(),
            unsettled: false,
            until: Instant::now() + AFTER_WATCH,
            worked: false,
            quiet_since: None,
        };
        let settle = |w: &mut Afterword| w.quiet_since = Some(Instant::now() - AFTER_SETTLE);
        t.state = TabState::Done;
        assert_eq!(after_step(&mut w, Some(&t)), AfterSays::Nothing, "at rest since its answer: nothing to read");
        // Woken by the suite, it writes its report
        t.state = TabState::Busy;
        assert_eq!(after_step(&mut w, Some(&t)), AfterSays::Nothing);
        lines.push(json!({"type": "user", "message": {"role": "user", "content": "<task-notification>\n<task-id>b1</task-id>\n</task-notification>"}}));
        lines.push(ended("All 2,365 tests pass; the change is committed as abc123."));
        lines.push(turn_end.clone());
        std::fs::write(rec.path(), lines.iter().map(|l| format!("{l}\n")).collect::<String>()).unwrap();
        t.state = TabState::Done;
        assert_eq!(after_step(&mut w, Some(&t)), AfterSays::Nothing, "settling");
        settle(&mut w);
        assert_eq!(
            after_step(&mut w, Some(&t)),
            AfterSays::Said { reply: "All 2,365 tests pass; the change is committed as abc123.".into(), more: false }
        );
        // Nothing new said: not told twice
        t.state = TabState::Busy;
        after_step(&mut w, Some(&t));
        t.state = TabState::Done;
        settle(&mut w);
        assert_eq!(after_step(&mut w, Some(&t)), AfterSays::Nothing);
        // Woken again by a second command: only what is new
        lines.push(json!({"type": "user", "message": {"role": "user", "content": "<task-notification>\n<task-id>b2</task-id>\n</task-notification>"}}));
        lines.push(ended("The benchmark is 4% faster."));
        lines.push(turn_end.clone());
        std::fs::write(rec.path(), lines.iter().map(|l| format!("{l}\n")).collect::<String>()).unwrap();
        t.state = TabState::Busy;
        after_step(&mut w, Some(&t));
        t.state = TabState::Done;
        settle(&mut w);
        assert_eq!(after_step(&mut w, Some(&t)), AfterSays::Said { reply: "The benchmark is 4% faster.".into(), more: false });
        // The person speaks to it: what it says now is theirs
        lines.push(said("user", "Thanks. Now tidy the README."));
        lines.push(ended("The README is tidied."));
        lines.push(turn_end);
        std::fs::write(rec.path(), lines.iter().map(|l| format!("{l}\n")).collect::<String>()).unwrap();
        t.state = TabState::Busy;
        after_step(&mut w, Some(&t));
        t.state = TabState::Done;
        settle(&mut w);
        assert_eq!(after_step(&mut w, Some(&t)), AfterSays::Drop);
        // Closed, or the watch run out: over
        assert_eq!(after_step(&mut w, None), AfterSays::Drop);
        w.until = Instant::now();
        assert_eq!(after_step(&mut w, Some(&t)), AfterSays::Drop);
        // Still writing as the watch began (its line, given up on before it
        // was said): what it says then is not said by itself
        let lined = record(&[said("user", q), ended("The answer."), ended("One short line."), json!({"type": "system", "subtype": "turn_duration", "durationMs": 900})]);
        w.path = lined.path().to_path_buf();
        w.from = std::fs::metadata(lined.path()).unwrap().len() - 1;
        w.said = "The answer.".into();
        w.unsettled = true;
        w.until = Instant::now() + AFTER_WATCH;
        w.worked = true;
        settle(&mut w);
        assert_eq!(after_step(&mut w, Some(&t)), AfterSays::Nothing, "its line was passed on as said by itself");
        assert!(!w.unsettled && w.said.ends_with("One short line."));
    }

    /// A question is told again only when it is another: other words on its
    /// dialog, or -- with no words yet on either -- another word from its hook
    #[test]
    fn a_question_is_another_by_its_words_or_else_by_its_hook() {
        let at = Instant::now();
        let q = |words, hook| Told { at, words, hook, worked: false };
        assert!(q(Some(1), None).another(&q(Some(2), None)), "other words");
        assert!(!q(Some(1), Some(5)).another(&q(Some(1), Some(9))), "the same words");
        assert!(q(None, Some(5)).another(&q(None, Some(9))), "two hook-only questions");
        assert!(!q(None, Some(5)).another(&q(Some(1), Some(5))), "its words drawn after its hook");
        let mut told = q(None, Some(5));
        told.fill_in(&q(Some(1), Some(5)));
        assert_eq!((told.words, told.hook), (Some(1), Some(5)));
    }

    /// A turn the person stopped is not answered at once: given other words
    /// after it, the tab's answer to them comes back; left quiet, STOPPED
    #[test]
    fn a_stopped_turn_waits_for_the_words_given_after_it() {
        let mut t = Tab::spawn("otter".into(), &[crate::test_shell()], None, 10, 40, Default::default()).unwrap();
        let mut a = sent_ask();
        t.state = TabState::Done;
        assert!(a.on_stopped(&t, None).is_none(), "answered at once");
        a.stopped_since = Some(Instant::now() - RECORD_GIVES_NONE);
        let Some(Step::Answer(v)) = a.on_stopped(&t, None) else { panic!("left quiet, it is never said") };
        assert_eq!((v["state"].as_str(), v["by_person"].as_bool()), (Some("STOPPED"), Some(true)));
        // The person's other words found (read off a record, below): the
        // answer to them is waited for while the tab works on them
        let mut b = sent_ask();
        b.redirected = true;
        t.state = TabState::Busy;
        assert!(b.on_stopped(&t, None).is_none(), "answered while it works on the person's words");
        t.state = TabState::Done;
        t.last_response = Some("Reviewed with the tests skipped: one finding.".into());
        let Some(Step::Answer(v)) = b.on_stopped(&t, None) else { panic!("the answer to the other words did not come") };
        assert_eq!(v["state"], "DONE");
        assert!(v["reply"].as_str().is_some_and(|r| r.contains("one finding")), "{v}");
        // Another ask put in after it is no word of the person's: the stopped
        // turn came to nothing, and that ask's answer is not this one's
        let mut c = sent_ask();
        c.superseded = true;
        c.overtaken = true;
        t.state = TabState::Busy;
        let Some(Step::Answer(v)) = c.on_stopped(&t, None) else { panic!("superseded, it is never answered") };
        assert_eq!(v["state"], "STOPPED", "another ask's answer was handed over as this one's");
        // ...and work seen with no record to say whose words began it is not
        // taken for the person's
        let mut d = sent_ask();
        d.overtaken = true;
        let Some(Step::Answer(v)) = d.on_stopped(&t, None) else { panic!("work of unknown words taken for the person's") };
        assert_eq!(v["state"], "STOPPED");
        // Over before any arm can take what those words do for its own
        let mut e = sent_ask();
        e.superseded = true;
        e.stopped_since = Some(Instant::now());
        t.state = TabState::Question;
        let Step::Answer(v) = step(&mut e, Some(&t), false, None, true) else { panic!("the next ask's question taken for this one's") };
        assert_eq!(v["state"], "STOPPED");
    }

    /// The words the person gave after stopping an ask, and the answer to
    /// them, read off the record: the person spoke after the ask, and the
    /// answer is the one to their words once that turn is over
    #[test]
    fn the_answer_to_words_given_after_a_stop_is_read_off_the_record() {
        let q = "Review the parser change and run the tests.";
        let codex_said = |role: &str, kind: &str, text: &str| {
            json!({"type": "response_item", "payload": {"type": "message", "role": role, "content": [{"type": kind, "text": text}]}})
        };
        let mut lines = vec![
            codex_said("user", "input_text", q),
            codex_said("assistant", "output_text", "I will run the test suite first."),
            json!({"type": "event_msg", "payload": {"type": "turn_aborted", "reason": "interrupted"}}),
        ];
        let stopped = record(&lines);
        assert_eq!(moved_on_in(stopped.path(), q, 0), Some(false));
        assert_eq!(latest_reply(stopped.path(), None), None, "the stopped turn's words are no answer");
        lines.push(codex_said("user", "input_text", "Skip the tests and just read the diff."));
        let going = record(&lines);
        assert_eq!(moved_on_in(going.path(), q, 0), Some(true), "the person's words after the stop are missed");
        assert_eq!(latest_reply(going.path(), None), None, "answered before the turn ended");
        lines.push(codex_said("assistant", "output_text", "One finding: the parser drops the tail."));
        lines.push(json!({"type": "event_msg", "payload": {"type": "task_complete", "error": null}}));
        let done = record(&lines);
        assert_eq!(latest_reply(done.path(), None).as_deref(), Some("One finding: the parser drops the tail."));
        assert_eq!(after_in(done.path(), q, 0, Some("tab-person")), Some(After { person: true, app: false }));
        // The same words typed by this app -- another ask, a brief, a script,
        // a scheduled prompt -- are not the person's: nothing to follow, and
        // their answer is not handed over as the answer to the person
        crate::orch::glue::note_from_app("tab-app", "Skip the tests and just read the diff.");
        assert_eq!(after_in(done.path(), q, 0, Some("tab-app")), Some(After { person: false, app: true }));
        assert_eq!(latest_reply(done.path(), Some("tab-app")), None, "the app's words' answer taken for the person's");
        assert_eq!(outcome_in(done.path(), q, 0), Some(Outcome::Stopped), "the asked turn itself is still the one stopped");
    }

    /// A failed tab is free to be typed into, and saying it again is the way
    /// on. Once the words went in, the failure before them is not their answer
    #[test]
    fn a_failed_tab_is_asked_again_and_answers_failed_only_for_its_own_turn() {
        assert!(turn_over(TabState::Failed));
        assert!(!quiet(TabState::Failed), "a failed tab has not answered");
        let mut t = Tab::spawn("otter".into(), &[crate::test_shell()], None, 10, 40, Default::default()).unwrap();
        t.state = TabState::Failed;
        let mut queued = sent_ask();
        queued.phase = Phase::Queued;
        assert!(matches!(step(&mut queued, Some(&t), false, None, true), Step::Send), "a failed tab takes the words");

        let mut a = sent_ask();
        a.hook_expected = false;
        a.sent_at = Some(Instant::now());
        a.seen_busy = false;
        assert!(
            matches!(step(&mut a, Some(&t), false, None, true), Step::Nothing),
            "still reading as the last turn's failure"
        );
        t.state = TabState::Busy;
        assert!(matches!(step(&mut a, Some(&t), false, None, true), Step::Nothing));
        t.state = TabState::Failed;
        let Step::Answer(v) = step(&mut a, Some(&t), false, None, true) else { panic!("its own failure is its answer") };
        assert_eq!(v["state"], "FAILED");
        assert!(v["note"].as_str().is_some_and(|n| n.contains("Ask again")), "{v}");
    }

    #[test]
    fn the_reply_is_what_followed_the_question_and_nothing_before_it() {
        let f = record(&[
            said("user", "an older question"),
            said("assistant", "an older answer"),
            said(
                "user",
                "What is in secret.txt?  Reply with only its contents.",
            ),
            said("assistant", "Let me look."),
            said("assistant", "ALPHA-42"),
        ]);
        let got = reply_in(
            f.path(),
            "What is in secret.txt? Reply with only its contents.",
            0,
        );
        // One turn of the AI, read as the reader reads it: its paragraphs together
        assert_eq!(
            got.as_deref(),
            Some(
                "Let me look.

ALPHA-42"
            )
        );
    }

    #[test]
    fn no_reply_until_the_question_is_in_the_record() {
        let f = record(&[
            said("user", "an older question"),
            said("assistant", "an older answer"),
        ]);
        assert_eq!(reply_in(f.path(), "a new question", 0), None);
        let f = record(&[said("user", "a new question")]);
        assert_eq!(reply_in(f.path(), "a new question", 0), None);
    }

    /// Measured 2026-09-30: the same question asked twice in a row, looked for
    /// five seconds after the second ask, found the FIRST ask in the record and
    /// handed back its answer. Only what was written after the ask counts
    #[test]
    fn a_question_asked_again_is_not_answered_with_the_last_answer() {
        let q = "Run sleep 90, then tell me what is in secret-7.txt.";
        let turn_end = json!({"type": "system", "subtype": "turn_duration", "durationMs": 91000});
        let first = [
            said("user", q),
            json!({"type": "assistant", "message": {"role": "assistant", "stop_reason": "end_turn", "content": [{"type": "text", "text": "OLD-ANSWER"}]}}),
            turn_end.clone(),
        ];
        let before = record(&first);
        let asked_at = std::fs::metadata(before.path()).unwrap().len();
        // Right after the second ask: the record does not hold it yet
        assert_eq!(reply_when_over(before.path(), q, asked_at), None, "the last ask's answer is not this one's");
        assert_eq!(reply_in(before.path(), q, asked_at), None);
        // Without knowing where the record stood, the old answer is what is found -- the bug
        assert_eq!(reply_in(before.path(), q, 0).as_deref(), Some("OLD-ANSWER"));
        // Once the second ask and its answer are written, that is what comes back
        let mut both = first.to_vec();
        both.push(said("user", q));
        both.push(json!({"type": "assistant", "message": {"role": "assistant", "stop_reason": "end_turn", "content": [{"type": "text", "text": "NEW-ANSWER"}]}}));
        both.push(turn_end);
        let after = record(&both);
        assert_eq!(reply_when_over(after.path(), q, asked_at).as_deref(), Some("NEW-ANSWER"));
        assert_eq!(reply_in(after.path(), q, asked_at).as_deref(), Some("NEW-ANSWER"));
    }

    #[test]
    fn only_the_ids_written_as_mentions_are_named() {
        let got = named_in("Run the tests in <@shell-2>, then ask <@finch> -- not <@ bad> or <@x");
        assert!(got.contains("shell-2") && got.contains("finch"));
        assert_eq!(got.len(), 2);
        // Japanese puts no spaces around it, and the input bar adds none
        let got = named_in("テストを直して、<@codex>にレビューしてもらって");
        assert!(got.contains("codex") && got.len() == 1, "{got:?}");
    }

    #[test]
    fn a_tab_is_named_by_its_id_as_a_mention_or_bare() {
        let (t, _, _) = parse(&[json!("<@codex>"), json!("hi")]).unwrap();
        assert_eq!(t, "codex");
        let (t, x, w) = parse(&[json!("@codex"), json!("hi")]).unwrap();
        assert_eq!((t.as_str(), x.as_str(), w), ("codex", "hi", DEFAULT_WAIT));
        let (_, _, w) = parse(&[json!("codex"), json!("hi"), json!({"timeout_ms": 5000})]).unwrap();
        assert_eq!(w, Duration::from_secs(5));
        assert!(parse(&[json!("codex")]).is_err());
    }
}
