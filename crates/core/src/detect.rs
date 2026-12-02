//! State-detection engine: overlays several independent signals (screen
//! pattern / bell / silence timer / the program's own word) into a state
//! machine that decides tab state. DESIGN.md ch. 4.2.

use crate::profile::Profile;

/// Whether a line on screen offers a choice: a number and a dot, led by the
/// cursor (`›`, `❯`) or not
pub fn choice_line(l: &str) -> bool {
    let l = l.trim_start();
    let l = l.strip_prefix('›').or_else(|| l.strip_prefix('❯')).unwrap_or(l).trim_start();
    l.split_once('.').is_some_and(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
}

/// What question a dialog asks, from the screen where a question pattern
/// matched at byte `at`: what it is about -- the block of lines just above
/// the one it matched on, up to the blank line or the choice before it,
/// where a CLI shows the command or the file (Claude Code puts them above
/// "Do you want to proceed?") -- that line, and the lines after it up to
/// the first that offers a choice ([`choice_line`]).
///
/// A mark to tell questions apart, not a text to read: all space is taken
/// out, and so are rules (lines drawn of `─`, `╌` and the like, as wide as
/// the terminal). Which choice the cursor is on, a redraw, the same lines
/// wrapped at another width (a phone sizing the terminal): none of it
/// changes it. Another command is another question, wherever they differ
pub fn question_region(screen: &str, at: usize) -> String {
    let start = screen[..at].rfind('\n').map_or(0, |i| i + 1);
    let bare = |l: &str| l.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    let rule = |l: &str| !l.is_empty() && l.chars().all(|c| matches!(c, '─' | '━' | '╌' | '┄' | '┈' | '═' | '-' | '_' | '=' | '│' | '╭' | '╮' | '╰' | '╯'));
    // Above: back past the choices just above (the cursor on a later one),
    // up to a blank line or the next choice
    let mut above: Vec<String> = Vec::new();
    let mut rows = screen[..start].lines().rev().map(bare).skip_while(|l| l.is_empty() || choice_line(l));
    for l in rows.by_ref().filter(|l| !rule(l)).take(QUESTION_ABOVE) {
        if l.is_empty() || choice_line(&l) {
            break;
        }
        above.push(l);
    }
    above.reverse();
    let mut below = String::new();
    for (i, l) in screen[start..].lines().enumerate() {
        if choice_line(l) || i >= QUESTION_ABOVE {
            break;
        }
        let l = bare(l);
        if !rule(&l) {
            below.push_str(&l);
        }
    }
    format!("{}\n{below}", above.concat())
}

/// How many rows above and below a question are looked at for what it is
/// about ([`question_region`]): a block wrapped at a phone's width, with
/// room to spare, so a narrower terminal does not cut it in another place
const QUESTION_ABOVE: usize = 60;

/// If there was output within this many ms, treat it as "active"
const ACTIVITY_MS: u64 = 500;

/// What a tab is doing, said in the terms a person waiting on it cares about.
///
/// Every one of these answers a different "so what do I do now", and that is
/// the whole test for whether a state deserves to exist. Two states a person
/// would treat identically are one state wearing two hats.
///
///   - `Wait` -- say something to it
///   - `Busy` -- wait
///   - `Background` -- wait, but it can be spoken to
///   - `Question` -- answer it now; nothing moves until you do
///   - `Done` -- read it, say the next thing
///   - `Limit` -- wait for the clock, or change plan. Saying more won't help
///   - `Failed` -- say it again
///   - `Exited` -- open it again
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabState {
    /// Yellow: processing (output is flowing / matched a BUSY pattern)
    Busy,
    /// Yellow, not pulsing: the turn is over, but something the turn started
    /// is still alive in the tab's job. Derived from the job's population
    /// rather than from anything on screen -- see `Tab::background_now`
    Background,
    /// Green: response complete (silence or bell after activity)
    Done,
    /// Amber: the turn ended against the CLI's usage limit. Distinct from
    /// `Done` because the turn produced no answer and saying more won't get
    /// one -- the thing to wait for is a clock, not the tab
    Limit,
    /// Blue: waiting on a choice/confirmation (matched a QUESTION pattern)
    Question,
    /// Red: the turn ended in an error rather than an answer. Distinct from
    /// `Done` for the same reason `Limit` is: a green dot on a turn that threw
    /// sends a person away from the one tab that needs them back
    Failed,
    /// Blue: idle (no activity)
    Wait,
    /// Red: child process exited (set by Tab, not by Detector)
    Exited,
}

impl TabState {
    /// Stable internal name (used by logging, automation, remote UI judgments)
    pub fn label(&self) -> &'static str {
        match self {
            TabState::Busy => "BUSY",
            TabState::Background => "BACKGROUND",
            TabState::Done => "DONE",
            TabState::Limit => "LIMIT",
            TabState::Question => "QUESTION",
            TabState::Failed => "FAILED",
            TabState::Wait => "WAIT",
            TabState::Exited => "EXIT",
        }
    }

    /// A state named from outside this process, read back.
    ///
    /// Three of the eight are deliberately not here, and for the same reason:
    /// they are facts about the machine, not claims a program is entitled to
    /// make about itself.
    ///
    ///   - `EXIT` -- a program is dead when its process is dead, and nothing
    ///     else. An announcement to the contrary would paint a tab red while
    ///     the thing in it is still running
    ///   - `BACKGROUND` -- read from the tab's job object. A CLI saying it has
    ///     work in the background while its job is empty is simply wrong
    ///   - `LIMIT` -- read from the CLI's own notice on screen, which carries
    ///     the reset time a person actually wants. A bare "I am limited" with
    ///     no line to show would be a dot nobody can act on
    pub fn from_label(name: &str) -> Option<TabState> {
        Some(match name.trim().to_ascii_uppercase().as_str() {
            "BUSY" => TabState::Busy,
            "DONE" => TabState::Done,
            "QUESTION" => TabState::Question,
            "FAILED" => TabState::Failed,
            "WAIT" => TabState::Wait,
            _ => return None,
        })
    }

    /// Whether a turn just ended here, however it ended.
    ///
    /// Four of the eight mean "the AI has stopped and it is a person's move
    /// again", and everything that acts on the end of a turn -- the response
    /// handed to automation, the notification to a phone, the once-only thank
    /// you -- has to fire for all four or for none. Testing `== Done` was
    /// right while `Done` was the only way a turn could end; the moment a turn
    /// could end against a usage limit, or in an error, or with a shell still
    /// running behind it, that test started meaning "ended well" while every
    /// caller wanted "ended". The four that answer yes are the ones a person
    /// can reply to; `Busy` is still going, `Question` has not finished the
    /// turn it is in the middle of, `Wait` never started one, and `Exited` has
    /// nothing left to reply to
    pub fn turn_ended(&self) -> bool {
        matches!(
            self,
            TabState::Done | TabState::Background | TabState::Limit | TabState::Failed
        )
    }

    /// Name shown on screen (translated)
    pub fn display(&self) -> String {
        crate::i18n::t(match self {
            TabState::Busy => "state.busy",
            TabState::Background => "state.background",
            TabState::Done => "state.done",
            TabState::Limit => "state.limit",
            TabState::Question => "state.question",
            TabState::Failed => "state.failed",
            TabState::Wait => "state.wait",
            TabState::Exited => "state.exit",
        })
    }
}

/// Whether a tab is running something of its own beyond the CLI, and the
/// resting size to carry forward.
///
/// A tab's job holds the CLI and everything it starts, so "is there background
/// work" is "are there more processes in there than when nothing is going on".
/// The resting size cannot be a constant: `claude` resolved to an `.exe` rests
/// at one process, the same CLI installed as a `.cmd` shim rests at a `cmd.exe`
/// holding a `node`, and a job that could not be made rests at nothing at all.
/// So it is learned instead, as the smallest population ever seen while the
/// tab was not working.
///
/// Learning only from quiet moments is the point. While a turn runs, every
/// tool call is a process in the job, and calibrating against that would set
/// the resting size so high that real background work never showed. The one
/// way this can be wrong is to be slow: if the very first quiet moment already
/// had a background shell in it, the size starts too high and comes down at
/// the next quiet moment that doesn't. Late is the right direction to be wrong
/// -- a dot that appears one turn later is a nuisance, a dot that says "still
/// working" about an idle tab is a person not going to look at it.
pub fn background_now(now: Option<u32>, busy: bool, rest: Option<u32>) -> (bool, Option<u32>) {
    // No job, no count, no claim. Unix always lands here
    let Some(now) = now else { return (false, rest) };
    // A dead job reports nothing alive; that is Exited's business, not ours
    if now == 0 || busy {
        return (false, rest);
    }
    let rest = Some(rest.map_or(now, |r| r.min(now)));
    (Some(now) > rest, rest)
}

/// How long something the CLI said is running beside its conversation is
/// believed without another word about it.
///
/// A helper's end can go missing -- the report sent while this app was being
/// restarted, a CLI that failed before it could say -- and a tab held "at work
/// behind its prompt" for the rest of the day is a dot nobody can trust. The
/// longest helper runs seen in this project's own work were about 100 minutes
/// (four of them, 50 to 100 minutes each, on 2026-09-30), so three hours is
/// nearly twice the longest seen: a helper silent past that is more likely an
/// end that never arrived than work. The parent's next end of turn carries
/// the whole list again and settles it sooner in the ordinary case
pub const ASIDE_TRUST: std::time::Duration = std::time::Duration::from_secs(3 * 60 * 60);

/// What an AI CLI has said is running beside its conversation: the helpers it
/// runs on the side, by its own id for each, and whether anything else it
/// started (a command left running) is still going -- each with when it was
/// last heard of.
///
/// Kept apart from the state the CLI reports for its own turn, because the two
/// end apart: a turn ends while its helpers go on, and pressing Esc ends the
/// turn and not them.
#[derive(Debug, Default, Clone)]
pub struct Aside {
    helpers: std::collections::HashMap<String, std::time::Instant>,
    other: Option<std::time::Instant>,
    /// Whether the CLI has handed over its whole list at least once: from
    /// then on it is the one that says what runs beside it (see [`Aside::speaks`])
    listed: bool,
    /// When it last handed over its whole list
    listed_at: Option<std::time::Instant>,
}

impl Aside {
    /// A helper began, or ended
    pub fn helper(&mut self, id: &str, up: bool, now: std::time::Instant) {
        match up {
            true => {
                self.helpers.insert(id.to_string(), now);
            }
            false => {
                self.helpers.remove(id);
            }
        }
    }

    /// The whole list as the CLI has it now. A helper already known keeps the
    /// time it was last heard of from its own events -- the list says it is
    /// still there, which is being heard of
    pub fn replace(&mut self, running: &crate::agenthook::Running, now: std::time::Instant) {
        self.helpers = running.helpers.iter().map(|id| (id.clone(), now)).collect();
        self.other = running.other.then_some(now);
        self.listed = true;
        self.listed_at = Some(now);
    }

    /// When the CLI last handed over its whole list of what runs beside it
    pub fn listed_at(&self) -> Option<std::time::Instant> {
        self.listed_at
    }

    /// Whether the CLI says for itself what runs beside its conversation: it
    /// has handed over its list of what it left running. Then its list is
    /// the answer, and a count of the processes in its tab is not asked.
    ///
    /// The count cannot tell work from what is left over: a command the CLI
    /// started to watch a log (`tail -F`) goes on in the tab's job after the
    /// shell the CLI ran it in has gone -- on Windows nothing ends it -- and
    /// the tab read as at work for hours after the CLI had said nothing of
    /// its own was running. The CLI knows what it started and what it ended;
    /// the count only knows how many
    pub fn speaks(&self) -> bool {
        self.listed
    }

    /// Whether anything is running beside the conversation, as of `now`.
    /// What has not been heard of for [`ASIDE_TRUST`] is let go of here
    pub fn running(&mut self, now: std::time::Instant) -> bool {
        let fresh = |at: &std::time::Instant| now.saturating_duration_since(*at) < ASIDE_TRUST;
        self.helpers.retain(|_, at| fresh(at));
        if self.other.is_some_and(|at| !fresh(&at)) {
            self.other = None;
        }
        !self.helpers.is_empty() || self.other.is_some()
    }

    /// [`Aside::running`] without letting go of anything: for those who only
    /// look
    pub fn any(&self, now: std::time::Instant) -> bool {
        self.helping(now) || self.other.is_some_and(|at| now.saturating_duration_since(at) < ASIDE_TRUST)
    }

    /// Whether any of its helpers is out, as of `now`, without letting go of
    /// anything
    pub fn helping(&self, now: std::time::Instant) -> bool {
        self.helpers.values().any(|at| now.saturating_duration_since(*at) < ASIDE_TRUST)
    }
}

/// The end of a turn can go missing: pressing Ctrl+C or Esc is something a
/// person does to a CLI, so most of them have no event for it, and the app can
/// also be started in the middle of a turn it never saw begin. A dot stuck on
/// "working" for the rest of the session is worse than a dot that goes back to
/// guessing, so a word that says "working" has two ways to stop standing.
///
/// This is the one for a CLI that shows nothing while it works: a full minute
/// without a single character on screen.
const BUSY_STALL_MS: u64 = 60_000;

/// What the program in the tab said about itself, in its own words.
#[derive(Debug, Clone, Copy)]
struct Word {
    state: TabState,
    /// The sender's clock. Hooks are separate processes, told not to block, so
    /// the order they were SENT is the only order that means anything -- two
    /// of them can arrive the other way round
    sent_ms: u64,
    /// Whether the screen has been still once since it was said.
    ///
    /// A dialog is being painted at the very moment its hook fires, so
    /// "the screen moved" can only mean "the person answered" after the
    /// screen has stopped moving at least once
    settled: bool,
}

pub struct Detector {
    profile: Profile,
    /// The screen's own judgment. Kept apart from what `tick` returns so that
    /// a hook's word can outrank it without rewriting the history the screen
    /// logic reasons from
    state: TabState,
    /// Whether there was "activity" recently (Done only fires on the activity-to-silence transition)
    was_active: bool,
    /// Whether the "working" indicator was showing on screen at the last tick.
    ///
    /// This is distinct from whether the screen changed. Rendering a paste
    /// also changes the screen, but the AI hasn't done anything. This is
    /// the actual evidence that it started working
    working_shown: bool,
    /// The string that actually matched (to trace false positives)
    working_matched: Option<String>,
    /// The question on screen at the last tick, as the dialog says it: the
    /// line it begins on and what follows it up to its first choice (see
    /// [`question_region`]). `None` while no question pattern matches
    question_matched: Option<String>,
    last_bell: u64,
    /// The last thing the program said about itself, while it still stands
    word: Option<Word>,
    /// Whether the window title is currently claiming a turn is running.
    ///
    /// A level, not an event: it is re-read from the title on every tick, so
    /// it withdraws itself the moment the CLI stops writing the mark. Nothing
    /// has to expire it and nothing has to be cleared by hand
    title_busy: bool,
    /// Whether the CLI's own record says a turn began and has not ended.
    ///
    /// A level, like the title: set on every look at the record (see
    /// `Tab::tick_state`), and gone the moment the record says the turn is
    /// over. Only for a CLI whose record marks both ends of every turn
    /// (`RecordSpec::turns`)
    record_busy: bool,
}

impl Detector {
    pub fn new(profile: Profile) -> Self {
        Self {
            profile,
            state: TabState::Wait,
            was_active: false,
            working_shown: false,
            working_matched: None,
            question_matched: None,
            last_bell: 0,
            word: None,
            title_busy: false,
            record_busy: false,
        }
    }

    /// What the CLI's own record says: `true` while a turn it began has not
    /// ended. Kept until told otherwise, since the record is looked at every
    /// few seconds rather than every tick
    pub fn record_says(&mut self, busy: bool) {
        self.record_busy = busy;
    }

    /// Whether the record said a turn is going on, at the last look
    pub fn record_busy(&self) -> bool {
        self.record_busy
    }

    /// The window title, as the program last set it.
    ///
    /// Called on every tick with whatever the title says right now, including
    /// an empty one. Only "a turn is running" is taken from it -- see
    /// `ProfileFile::title_busy` for why the resting states are not.
    pub fn title_says(&mut self, title: &str) {
        if self.profile.title_busy.is_empty() {
            return;
        }
        self.title_busy = self.profile.title_busy.iter().any(|m| title.contains(m));
    }

    pub fn profile_name(&self) -> &str {
        &self.profile.name
    }

    /// Number of bottom rows excluded from screen-change detection (works around status bars like byobu's)
    pub fn ignore_bottom_rows(&self) -> u16 {
        self.profile.ignore_bottom_rows
    }

    /// What this CLI draws only as decoration, left out of the screen-change check
    pub fn decoration(&self) -> Option<&regex::Regex> {
        self.profile.decoration.as_ref()
    }

    /// Whether the window title carried the profile's busy mark at the last tick
    pub fn title_busy(&self) -> bool {
        self.title_busy
    }

    /// Whether the "working" indicator was showing at the last tick
    /// Whether the screen shows a paste folded up in the input box
    /// (`ProfileFile::pasted_patterns`)
    pub fn shows_pasted(&self, screen: &str) -> bool {
        self.profile.pasted.iter().any(|r| r.is_match(screen))
    }

    pub fn working_shown(&self) -> bool {
        self.working_shown
    }

    /// When the program said by its hook that it is asking a person (its
    /// own clock), while that still stands: a question its screen has not
    /// drawn is told apart from the next by this
    pub fn hook_question_at(&self) -> Option<u64> {
        self.word.filter(|w| w.state == TabState::Question).map(|w| w.sent_ms)
    }

    /// The question on screen at the last tick, as the dialog says it
    /// (`None` when none matched -- a question the program reported by its
    /// hook may be one the screen has not drawn yet)
    pub fn question_matched(&self) -> Option<&str> {
        self.question_matched.as_deref()
    }

    /// The string that triggered the "working" judgment (to trace false positives)
    pub fn working_matched(&self) -> Option<&str> {
        self.working_matched.as_deref()
    }

    /// Whether this AI shows a "working" indicator on screen (whether the profile specifies one)
    pub fn shows_working(&self) -> bool {
        !self.profile.busy.is_empty()
    }

    /// This AI's own confirmation delay, if specified
    pub fn done_confirm_ms(&self) -> Option<u64> {
        self.profile.done_confirm_ms
    }

    /// What the emergency stop presses in this program (empty: nothing)
    pub fn interrupt(&self) -> &[u8] {
        &self.profile.interrupt
    }

    /// The program's own helper processes, by file name (see
    /// `ProfileFile::helpers`)
    pub fn helpers(&self) -> &[String] {
        &self.profile.helpers
    }

    /// The program's own word about what it is doing, through its hook.
    ///
    /// `sent_ms` is the sender's clock at the moment it was said. Returns
    /// whether it was taken: a report older than the one already in hand is
    /// dropped rather than applied, because these arrive by way of separate
    /// processes that were told not to wait for each other -- "started
    /// working" landing after "finished" would otherwise leave a tab busy
    /// forever, and the two are milliseconds apart when a turn is short
    pub fn hook_says(&mut self, state: TabState, sent_ms: u64) -> bool {
        if self.word.is_some_and(|w| sent_ms < w.sent_ms) {
            return false;
        }
        self.word = Some(Word { state, sent_ms, settled: false });
        true
    }

    /// What the program last said about itself, while it still stands
    pub fn hook_word(&self) -> Option<TabState> {
        self.word.map(|w| w.state)
    }

    /// The word, if it still stands -- and this is also where it stops
    /// standing.
    ///
    /// Every CLI worth hooking announces the beginning of a turn, the opening
    /// of a permission dialog and the end of a turn, and **none of them
    /// announce the answer to the dialog**: approving, refusing and pressing
    /// Ctrl+C are things a person does to the CLI, not things the CLI does.
    /// So the rising edge comes from the hook and the falling edge comes from
    /// the screen: output moving again IS the answer. A tab left saying
    /// "waiting for you" after you already answered is worse than no dot at
    /// all, so nothing here is allowed to depend on an event that never comes.
    fn word_now(&mut self, ms_since_output: u64) -> Option<TabState> {
        // Read before the word is borrowed: this is the screen's evidence that
        // a turn is NOT running, and it is only evidence for the CLIs that
        // show something while one is. Those redraw a counting clock every
        // second, so a screen frozen this long with no indicator on it is not
        // a CLI at work -- it is the end of the turn having gone unreported
        let indicator_gone = !self.profile.busy.is_empty() && !self.working_shown;
        let long_enough = self
            .profile
            .done_confirm_ms
            .unwrap_or(crate::profile::DEFAULT_DONE_CONFIRM_MS);
        let w = self.word.as_mut()?;
        let still = ms_since_output >= ACTIVITY_MS;
        w.settled |= still;
        let spent = match w.state {
            // Answered: it had gone quiet waiting for a person, and now it is
            // moving again
            TabState::Question => w.settled && !still,
            // Working, with the end of the turn never delivered
            TabState::Busy => {
                (indicator_gone && ms_since_output >= long_enough)
                    || ms_since_output > BUSY_STALL_MS
            }
            // Resting states. They stand until the program says otherwise --
            // which it will, at the next prompt
            _ => false,
        };
        if spent {
            self.word = None;
            return None;
        }
        Some(w.state)
    }

    /// Runs periodically (roughly every 200ms).
    ///
    /// Priority: a question on screen > the program's own word > the screen's
    /// own reading of it. The word outranks the screen because it is not a
    /// reading at all -- the CLI fired it the instant the turn began or ended,
    /// in whatever language, under whatever theme, whether or not it happened
    /// to draw a word this app knows. A question on screen outranks even that,
    /// because not every question a CLI asks is one it reports (a menu, a
    /// login, a trust prompt), and a tab that says "working" while it is in
    /// fact waiting for a person is the one mistake with no way back: nobody
    /// goes to look at a tab that claims to be busy.
    pub fn tick(&mut self, screen_text: &str, ms_since_output: u64, bell_count: u64) -> TabState {
        let screen = self.screen_tick(screen_text, ms_since_output, bell_count);
        // Bookkeeping runs every tick, whichever signal ends up winning, so
        // that whoever takes over is never handed a stale reading
        let word = self.word_now(ms_since_output);
        if screen == TabState::Question {
            return screen;
        }
        if let Some(w) = word {
            return w;
        }
        // Then the record: the CLI writing down that a turn began and has not
        // ended. It outranks the title and the screen for the case they both
        // get wrong -- a Codex whose connection died waits five minutes before
        // asking again, and all that time its screen and title read exactly
        // like a Codex with nothing to do (measured 2026-09-30). Like the
        // title it can only say BUSY; the screen keeps every other verdict
        if self.record_busy {
            return TabState::Busy;
        }
        // Then the title, which outranks the screen for one reason: a CLI that
        // is thinking draws nothing, and a screen that has not moved for
        // silence_ms is read as a turn that ended. It has ended a few of them
        // early. The title is still saying otherwise, so believe it.
        //
        // It can only ever say BUSY, so the screen keeps every other verdict --
        // and it is dropped once the screen has been still for longer than any
        // turn plausibly is, in case a program leaves its own mark behind
        if self.title_busy && ms_since_output <= BUSY_STALL_MS {
            return TabState::Busy;
        }
        screen
    }

    /// The line on screen about the CLI's usage limit, if there is one.
    ///
    /// The whole line, not just the words that matched: "You've hit your
    /// limit · resets 3pm" is the notice, and the time is the half a person
    /// wants. Nothing about busy or done is decided here -- a limit is
    /// something to know about the tab, not something the tab is doing
    pub fn limit_line(&self, screen_text: &str) -> Option<String> {
        self.profile.limit.iter().find_map(|r| {
            r.find(screen_text).map(|m| {
                let head = screen_text[..m.start()].rfind('\n').map(|i| i + 1).unwrap_or(0);
                let tail = screen_text[m.end()..]
                    .find('\n')
                    .map(|i| m.end() + i)
                    .unwrap_or(screen_text.len());
                screen_text[head..tail].trim().to_string()
            })
        })
    }

    /// The screen's own reading, on its own. Priority within it:
    /// QUESTION > BUSY (pattern) > bell completion > activity timer > silence timer
    fn screen_tick(&mut self, screen_text: &str, ms_since_output: u64, bell_count: u64) -> TabState {
        let bell_rang = bell_count > self.last_bell;
        self.last_bell = bell_count;

        let asked = self
            .profile
            .question
            .iter()
            .filter_map(|r| r.find(screen_text))
            // The match lowest on the screen -- a dialog is drawn under what
            // came before it, and words left above it may say the same --
            // and of those, its question rather than its choice: the line
            // under the cursor moves, and a choice wrapped onto two rows is
            // not a question
            .max_by_key(|m| {
                let line = screen_text[m.start()..].lines().next().unwrap_or_default();
                let head = screen_text[..m.start()].rsplit('\n').next().unwrap_or_default();
                (!choice_line(&format!("{head}{line}")), m.start())
            });
        // A dialog is the last thing a CLI draws, in place of its prompt. The
        // words of one with the CLI's own "at work" mark drawn below them on
        // a later line are something it printed or read on the way -- a
        // command's output, a file -- and it is working, not asking: such a
        // tab was told to be waiting on a person 33 times in as many seconds
        // (2026-12-02). Its hook still says when it truly asks. Only for a CLI
        // whose dialogs are drawn so (`ProfileFile::busy_below_is_output`):
        // Gemini writes a busy word of its under its own dialog
        let below = |at: usize| {
            if !self.profile.busy_below_is_output {
                return false;
            }
            let next_line = screen_text[at..].find('\n').map_or(screen_text.len(), |i| at + i);
            self.profile.busy.iter().any(|r| r.find_at(screen_text, next_line).is_some())
        };
        self.question_matched = asked
            .filter(|m| !below(m.start()))
            .map(|m| question_region(screen_text, m.start()));
        if self.question_matched.is_some() {
            self.state = TabState::Question;
            return self.state;
        }
        // Keep not just what matched, but the whole line it's on.
        // Looking at just the word can't tell decoration from the real thing
        self.working_matched = self.profile.busy.iter().find_map(|r| {
            r.find(screen_text).map(|m| {
                let head = screen_text[..m.start()].rfind('\n').map(|i| i + 1).unwrap_or(0);
                let tail = screen_text[m.end()..]
                    .find('\n')
                    .map(|i| m.end() + i)
                    .unwrap_or(screen_text.len());
                screen_text[head..tail].trim().to_string()
            })
        });
        self.working_shown = self.working_matched.is_some();
        if self.working_shown {
            self.was_active = true;
            self.state = TabState::Busy;
            return self.state;
        }
        if bell_rang && self.was_active {
            self.was_active = false;
            self.state = TabState::Done;
            return self.state;
        }
        if ms_since_output < ACTIVITY_MS {
            self.was_active = true;
            self.state = TabState::Busy;
        } else if ms_since_output >= self.profile.silence_ms {
            if self.was_active {
                self.was_active = false;
                self.state = TabState::Done;
            } else if self.state == TabState::Busy {
                self.state = TabState::Wait;
            }
            // Done / Wait are held until the next activity
        }
        // Between ACTIVITY_MS and silence_ms, hold the previous state (prevents flicker)
        self.state
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::{Profile, ProfileFile};

    fn claude_like() -> Profile {
        Profile::compile(ProfileFile {
            resume: None,
            interrupt: vec![],
            helpers: vec![],
            skills: None,

            opened_args: vec![],
            paste_needs_typed_request: false,
            busy_below_is_output: false,
            install_url: None,
            install_on_linux: None,
            signed_in_on_linux: None,
            set_up_on_linux: None,
            login_on_linux: None,
            name: "test".into(),
            command_match: vec![],
            script_match: vec![],
            title_match: vec![],
            one_shot: vec![],
            busy_patterns: vec!["esc to interrupt".into()],
            question_patterns: vec!["Do you want".into(), "❯\\s*1\\.".into()],
            silence_ms: 2000,
            ignore_bottom_rows: 2,
            screen_decoration: None,
            done_confirm_ms: None,
            title_busy: vec![],
            limit_patterns: vec!["hit your limit".into(), "Usage limit (reached|approaching)".into()],
            pasted_patterns: vec![],
        })
        .unwrap()
    }

    /// A limit notice is the whole line it is on, and it decides nothing
    /// about the state: the tab that printed it is exactly as done as it was.
    #[test]
    fn a_limit_notice_is_read_whole_and_changes_no_state() {
        let mut d = Detector::new(claude_like());
        let screen = "  > fix the tests\n\n  You've hit your limit · resets 3pm (Asia/Tokyo)\n\n  > ";
        assert_eq!(
            d.limit_line(screen).as_deref(),
            Some("You've hit your limit · resets 3pm (Asia/Tokyo)"),
            "the whole line was not taken"
        );
        assert_eq!(d.limit_line("  > \n  Usage limit approaching\n").as_deref(), Some("Usage limit approaching"));
        assert_eq!(d.limit_line("  > all good\n"), None);
        // The screen's verdict is what it always was
        d.tick("Thinking… (esc to interrupt)", 0, 0);
        assert_eq!(d.tick(screen, 5_000, 0), TabState::Done, "the limit notice changed the state");
    }

    /// Three signals now say what a tab is doing, so the order they are
    /// believed in has to be written down and held to: a question on the
    /// screen, then the program's own word through its hook, then the title,
    /// then the screen's own reading.
    ///
    /// The title sits third for a reason on each side. Above the screen,
    /// because a CLI that is thinking draws nothing and a still screen used to
    /// be read as a finished turn -- which handed the work on while the AI was
    /// still doing it. Below the hook, because anything running in that tab can
    /// write a title, while the hook is the CLI itself.
    /// The record sits between the hook and the title. Measured 2026-09-30: a
    /// Codex whose connection died waited five minutes before asking again,
    /// with a screen and a title exactly like a Codex with nothing to do, and
    /// its record saying a turn had begun and not ended. Below the hook,
    /// because the hook is the CLI speaking the instant it happens; above the
    /// title and the screen, because they are what got it wrong
    /// A dialog is the last thing drawn: a question's words with the CLI's
    /// own "at work" mark on a later line below them are output it is
    /// working through, not a person being asked (2026-12-02, told 33 times
    /// in as many seconds). The mark above a dialog is no such thing, and
    /// the CLI's hook still says when it asks
    #[test]
    fn words_like_a_question_above_the_work_going_on_are_not_one() {
        let printed = "● Bash(cargo test)\n  ⎿  Do you want to proceed? (y/n)\n     Allow network access?\n\n✽ Running… (12s · esc to interrupt)\n> ";
        let mut d = Detector::new(crate::profile::load_for_command("claude"));
        assert_eq!(d.tick(printed, 0, 0), TabState::Busy, "output read as a dialog");
        assert_eq!(d.question_matched(), None);
        // The mark above a dialog: a person is being asked
        let asking = "✽ Running… (12s · esc to interrupt)\n\nDo you want to proceed?\n❯ 1. Yes\n  2. No";
        assert_eq!(d.tick(asking, 0, 0), TabState::Question, "a dialog under the mark was missed");
        // Its hook still says it asks, whatever the screen holds
        let mut d = Detector::new(crate::profile::load_for_command("claude"));
        d.hook_says(TabState::Question, 1);
        assert_eq!(d.tick(printed, 10_000, 0), TabState::Question, "the hook's word was not taken");
        // Codex's own dialog with its mark left above it is still a question
        let mut d = Detector::new(crate::profile::load_for_command("codex"));
        let codex = "• Working (5s • esc to interrupt)\n\nWould you like to run the following command?\n\n  $ cargo test\n\n› 1. Yes, proceed\n  2. No";
        assert_eq!(d.tick(codex, 0, 0), TabState::Question);
        // Gemini writes a busy word of its under its dialog, and no hook of
        // its says it asks: a dialog for it whatever is below
        let mut d = Detector::new(crate::profile::load_for_command("gemini"));
        let gemini = "│ Allow execution of: 'cargo test'?\n│ ● 1. Yes, allow once\n│   2. No\n\n⠏ Waiting for user confirmation...";
        assert_eq!(d.tick(gemini, 0, 0), TabState::Question, "Gemini's dialog was taken for output");
    }

    #[test]
    fn a_turn_the_record_says_is_going_on_is_work_whatever_the_screen_shows() {
        let mut d = Detector::new(claude_like());
        d.tick("Thinking… (2s · esc to interrupt)", 0, 0);
        // The connection is gone; the screen has gone still and reads as idle
        d.record_says(true);
        assert_eq!(d.tick("> ", 120_000, 0), TabState::Busy, "an idle-looking screen mid-turn is still at work");
        assert!(d.record_busy());
        // The record says the turn ended: the screen decides again
        d.record_says(false);
        assert_eq!(d.tick("> ", 120_000, 0), TabState::Done);
        // A question on screen still comes first: nobody looks at a tab that claims to be busy
        d.record_says(true);
        assert_eq!(d.tick("Do you want to proceed?\n❯ 1. Yes", 120_000, 0), TabState::Question);
    }

    #[test]
    fn the_title_is_believed_after_the_hook_and_before_the_screen() {
        let mut p = claude_like();
        p.title_busy = vec!["◐".into(), "◑".into()];
        let mut d = Detector::new(p);

        // A turn runs, then the screen goes quiet and the title rests too
        d.title_says("◐ Claude Code");
        d.tick("Thinking… (2s · esc to interrupt)", 0, 0);
        d.title_says("✳ Arithmetic calculation");
        assert_eq!(
            d.tick("> ", 5_000, 0),
            TabState::Done,
            "a title that claims nothing gets in the way of reading the screen"
        );

        // The same quiet screen, but the title says the turn is running again
        d.title_says("◐ Arithmetic calculation");
        assert_eq!(
            d.tick("> ", 5_000, 0),
            TabState::Busy,
            "an AI that thinks without drawing is read as finished"
        );

        // ...and it lets go by itself as soon as the mark is gone
        d.title_says("✳ Arithmetic calculation");
        assert_eq!(
            d.tick("> ", 5_000, 0),
            TabState::Done,
            "the title keeps saying it is working"
        );

        // A question on screen outranks it: a tab that claims to be busy while
        // it is in fact waiting for a person is the one mistake with no way back
        d.title_says("◐ Arithmetic calculation");
        assert_eq!(
            d.tick("Do you want to continue?", 100, 0),
            TabState::Question,
            "it trusts the title over a screen waiting for a person"
        );

        // The hook outranks it too
        d.title_says("◐ Arithmetic calculation");
        d.hook_says(TabState::Question, 1);
        assert_eq!(
            d.tick("> ", 100, 0),
            TabState::Question,
            "it trusts the title over what the CLI itself reports"
        );
    }

    /// A mark nobody listed is not evidence. Titles are written by whatever
    /// happens to be running in the tab -- a shell prompt, a build script, an
    /// ssh session -- and believing an unlisted one would mean believing all
    /// of them.
    #[test]
    fn a_title_nobody_asked_about_says_nothing() {
        let mut d = Detector::new(claude_like()); // no title marks configured
        d.title_says("◐ some other program");
        assert_eq!(
            d.tick("> ", 5_000, 0),
            TabState::Wait,
            "it trusts a mark that is not in the profile"
        );

        // ...and neither is a mark that is listed, if it is not in the title
        let mut p = claude_like();
        p.title_busy = vec!["◐".into()];
        let mut d = Detector::new(p);
        d.title_says("bash -- ShikishaTerm2");
        assert_eq!(
            d.tick("> ", 5_000, 0),
            TabState::Wait,
            "a title with no mark is read as working"
        );
    }

    /// A program can leave its own mark behind -- killed mid-turn, or simply
    /// careless. Nothing else would ever take it down, so the claim expires on
    /// a screen that has been still for longer than a turn plausibly runs.
    #[test]
    fn a_title_left_behind_stops_being_believed() {
        let mut p = claude_like();
        p.title_busy = vec!["◐".into()];
        let mut d = Detector::new(p);
        d.title_says("◐ left behind");
        assert_eq!(d.tick("> ", 5_000, 0), TabState::Busy, "it is trusted while working");
        assert_eq!(
            d.tick("> ", 61_000, 0),
            TabState::Wait,
            "it keeps trusting a title left behind"
        );
    }

    /// Confirms the screen changing isn't confused with the AI starting to work.
    ///
    /// The screen changes even when a paste is only re-rendered into the
    /// `[Pasted Content …]` form. Counting that as the start of a response
    /// would pass the ball even though execution never actually happened
    #[test]
    fn a_redrawn_paste_is_not_the_ai_starting_work() {
        let mut d = Detector::new(claude_like());

        // Just a paste being re-rendered. No "working" indicator
        d.tick("> [Pasted Content 1917 chars]", 0, 0);
        assert!(
            !d.working_shown(),
            "a paste redrawing is counted as starting work"
        );

        // The indicator shows once it actually starts working
        d.tick("Thinking… (12s · esc to interrupt)", 0, 0);
        assert!(d.working_shown(), "it misses the working indicator");

        // Once the indicator disappears, it's not working again
        d.tick("> [Pasted Content 1917 chars]", 3000, 0);
        assert!(!d.working_shown(), "once the indicator is gone, it is not working");

        // Also confirms whether the profile has a "working" indicator at all
        assert!(d.shows_working(), "this AI shows on screen that it is working");
    }

    /// The shipped profiles, against titles taken off the real CLIs.
    ///
    /// These marks were measured, not guessed -- `pty_probe --watch <cli>` on
    /// 2026-08-31, reading the OSC 0 sequences each one actually wrote while a
    /// turn ran and after it ended. That is the only way they can be right, and
    /// this test is where the measurement is kept: if a CLI changes its spinner,
    /// the fix is a new measurement and a new line here, not a guess.
    #[test]
    fn the_shipped_profiles_read_the_titles_their_clis_really_write() {
        // (profile, a title seen while working, a title seen at rest)
        let seen = [
            ("claude", "◐ Arithmetic calculation", "✳ Arithmetic calculation"),
            ("codex", "⠹ ShikishaTerm2", "ShikishaTerm2"),
            ("gemini", "✦  Working… (ShikishaTerm2)", "◇  Ready (ShikishaTerm2)"),
        ];
        for (cli, working, resting) in seen {
            let mut d = Detector::new(crate::profile::load_for_command(cli));
            d.title_says(working);
            assert_eq!(
                d.tick("", 5_000, 0),
                TabState::Busy,
                "{cli}: it says it is working, but that is not read"
            );
            d.title_says(resting);
            assert_ne!(
                d.tick("", 5_000, 0),
                TabState::Busy,
                "{cli}: a title that is not working is read as working"
            );
        }
    }

    /// The real profile, read from `profiles/codex.json`, against the three
    /// screens that mattered.
    ///
    /// Codex stops on first launch in a folder and asks whether it is trusted.
    /// That prompt reads "…**Working** with untrusted contents comes with
    /// higher risk of prompt injection", so a busy pattern of bare `Working`
    /// showed a spinner on a tab that was in fact waiting for a person — and
    /// the same pattern hit any line of Codex's own output with the word in it,
    /// which does not go away, so the tab stayed "busy" for good.
    #[test]
    fn codexs_trust_prompt_is_a_question_and_not_work() {
        let profile = crate::profile::load_for_command("codex");
        let mut d = Detector::new(profile);

        let trust = "  Do you trust the contents of this directory? Working with untrusted \
                     contents comes with higher risk of prompt injection.\n\n› 1. Yes\n  2. No";
        assert_eq!(d.tick(trust, 100, 0), TabState::Question, "waiting for a person");

        let diff = "28 +    Write-Host \"Working tree is not clean. Commit or discard changes.\"";
        d.tick(diff, 5_000, 0);
        assert!(!d.working_shown(), "a word mixed into the output makes it count as working");

        let spinner = "• Working (0s • esc to interrupt)";
        d.tick(spinner, 100, 0);
        assert!(d.working_shown(), "it misses the real working indicator");
    }

    /// Which question a dialog asks is its own words, whichever choice the
    /// cursor is on; another command is another question; the dialog's
    /// sentence written on one line in code is no dialog
    #[test]
    fn a_question_is_the_dialogs_words_and_its_choice_starts_a_line() {
        let dialog = |cmd: &str, cursor: usize| {
            let mark = |n: usize| if n == cursor { "›" } else { " " };
            format!("• Ran git status\n\n  Would you like to run the following command?\n\n  $ {cmd}\n\n{} 1. Yes, proceed (y)\n{} 2. Yes, and don't ask again\n{} 3. No, and tell Codex what to do differently (esc)\n\n  Press enter to confirm or esc to cancel",
                mark(1), mark(2), mark(3))
        };
        let read = |screen: &str| {
            let mut d = Detector::new(crate::profile::load_for_command("codex"));
            let state = d.tick(screen, 100, 0);
            (state, d.question_matched().map(str::to_string))
        };
        let (on_yes, asked) = read(&dialog("pnpm test", 1));
        let (on_no, asked_no) = read(&dialog("pnpm test", 3));
        assert_eq!((on_yes, on_no), (TabState::Question, TabState::Question), "the cursor on No ended the question");
        assert_eq!(asked, asked_no, "the cursor moving made it another question");
        assert!(asked.as_deref().is_some_and(|q| q.contains("Wouldyouliketorun") && q.contains("pnpmtest") && !q.contains("Yes")), "{asked:?}");
        assert_ne!(read(&dialog("cargo build", 1)).1, asked, "another command, the same question");
        let code = r#"let dialog = "Would you like to run the following command?\n\n  $ pnpm test\n\n› 1. Yes, proceed (y)";"#;
        assert_ne!(read(code).0, TabState::Question, "a line of code read as a dialog");
        // The other dialogs Codex asks a person, and any of them wrapped at a
        // narrow width
        for screen in [
            "  Do you want to approve network access to \"api.example.com\"?\n\n› 1. Yes\n  2. No",
            "  Do you want to approve network access to\n  \"api.example.com\"?\n› 1. Yes\n  2. No",
            "  Approve app tool call?\n\n  github.create_issue\n\n› 1. Approve\n  2. Cancel this tool call.",
            "  Would you like to run the\n  following command?\n\n  $ pnpm test\n\n› 1. Yes, proceed (y)",
        ] {
            assert_eq!(read(screen).0, TabState::Question, "not read as a question: {screen:?}");
        }
    }

    /// Claude Code shows what it asks about above the question, and its
    /// cursor can stand on any choice: two commands are two questions, and
    /// the cursor on No is still the one question
    #[test]
    fn claudes_permission_prompt_is_known_by_its_command_whichever_choice_is_chosen() {
        let prompt = |cmd: &str, cursor: usize| {
            let mark = |n: usize| if n == cursor { "❯" } else { " " };
            format!("● I will check the status first.\n\n Bash command\n\n   {cmd}\n   Show the working tree status\n\n Do you want to proceed?\n {} 1. Yes\n {} 2. Yes, and don't ask again for {cmd} commands\n {} 3. No, and tell Claude what to do differently (esc)",
                mark(1), mark(2), mark(3))
        };
        let read = |screen: &str| {
            let mut d = Detector::new(crate::profile::load_for_command("claude"));
            let state = d.tick(screen, 100, 0);
            (state, d.question_matched().map(str::to_string))
        };
        let (state, status) = read(&prompt("git status", 1));
        assert_eq!(state, TabState::Question);
        assert!(status.as_deref().is_some_and(|q| q.contains("gitstatus") && q.contains("Doyouwanttoproceed?")), "{status:?}");
        assert_ne!(read(&prompt("git diff", 1)).1, status, "two commands read as one question");
        let (on_two, same) = read(&prompt("git status", 2));
        assert_eq!((on_two, same), (TabState::Question, status), "the cursor on another choice changed the question");
    }

    /// The screen a real Claude Code 2.1.296 stopped on, asked to write a
    /// file (taken with tools/debug/claude-question.win.mjs; the folder's name
    /// made up). Its command stands above the question, between two rules
    #[test]
    fn a_real_claude_prompt_is_known_by_its_command() {
        let real = " Bash command\n Tip: auto mode handles these prompts for you — choose \"switch to auto mode\" below\n Write \"hi\" to hello.txt\n╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌\n echo hi > hello.txt\n╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌\n Do you want to proceed?\n ❯ 1. Yes\n   2. Yes, and always allow access to D:\\work\\site from this project\n   3. Yes, and switch to auto mode · auto mode handles these prompts for you\n   4. No\n Esc to cancel · Tab to amend";
        let read = |screen: &str| {
            let mut d = Detector::new(crate::profile::load_for_command("claude"));
            let state = d.tick(screen, 100, 0);
            (state, d.question_matched().map(str::to_string))
        };
        let (state, asked) = read(real);
        assert_eq!(state, TabState::Question);
        assert!(asked.as_deref().is_some_and(|q| q.contains("echohi>hello.txt") && q.contains("Doyouwanttoproceed?")), "{asked:?}");
        // Its choices wrapped at a phone's width, the cursor on the last:
        // the same question, and the command's lines wrapped too
        let narrow = real
            .replace("   2. Yes, and always allow access to D:\\work\\site from this project", "   2. Yes, and always allow access to\n      D:\\work\\site from this project")
            .replace("   3. Yes, and switch to auto mode · auto mode handles these prompts for you", "   3. Yes, and switch to auto mode · auto\n      mode handles these prompts for you")
            .replace(" Tip: auto mode handles these prompts for you — choose \"switch to auto mode\" below", " Tip: auto mode handles these prompts for\n you — choose \"switch to auto mode\" below")
            .replace(" ❯ 1. Yes", "   1. Yes").replace("   4. No", " ❯ 4. No")
            .replace(&"╌".repeat(20), &"╌".repeat(38));
        assert_eq!(read(&narrow), (TabState::Question, asked.clone()), "wrapped at another width, it is another question");
        let wide = real.replace(&"╌".repeat(20), &"╌".repeat(200));
        assert_eq!(read(&wide), (TabState::Question, asked.clone()), "a wider terminal's rules made it another question");
        let wide_other = wide.replace("echo hi > hello.txt", "rm hello.txt");
        assert_ne!(read(&wide_other).1, asked, "at a wide terminal two commands read as one question");
        let on_no = real.replace(" ❯ 1. Yes", "   1. Yes").replace("   4. No", " ❯ 4. No");
        assert_eq!(read(&on_no), (TabState::Question, asked.clone()), "the cursor on No changed the question");
        let other = real.replace("echo hi > hello.txt", "rm hello.txt");
        assert_ne!(read(&other).1, asked, "another command read as the same question");
    }

    /// Measured 2026-10-12: a review asked of Codex said "sales agents ...
    /// approve or object". The words asked stood on its screen as it began,
    /// and the one word "approve" read them as Codex asking a person: the ask
    /// was answered "waiting for approval" in 3 s, the asker told the person
    /// so, and the review Codex went on to write reached nobody. A question is
    /// Codex's own dialog, never a word in what it was asked
    #[test]
    fn what_codex_was_asked_is_not_codex_asking() {
        let profile = crate::profile::load_for_command("codex");
        let mut d = Detector::new(profile);
        let asked = "› Code review (correctness) on branch fix-ui. Payment statements: sales agents \
                     see delivered payment statements and approve or object.\n\n• Working (0s • esc to interrupt)";
        assert_eq!(d.tick(asked, 100, 0), TabState::Busy, "the words it was asked read as a question");
        // ...nor the dialog's own words, quoted in what it was asked: a question
        // is the dialog with its choices under it, the one under the cursor
        let quoted = "› Review the profile: it now reads 'Would you like to run the following command?' \
                      and 'No, and tell Codex what to do differently' as Codex asking.\n\n• Working (0s • esc to interrupt)";
        let mut d = Detector::new(crate::profile::load_for_command("codex"));
        assert_eq!(d.tick(quoted, 100, 0), TabState::Busy, "the dialog's words, quoted, read as a question");
        for dialog in [
            "  Would you like to run the following command?\n\n  $ pnpm test\n\n› 1. Yes, proceed (y)\n  3. No, and tell Codex what to do differently (esc)",
            "  Would you like to make the following edits?\n\n› 1. Yes, proceed (y)",
            "  Would you like to grant these permissions?\n\n› 1. Yes",
        ] {
            let mut d = Detector::new(crate::profile::load_for_command("codex"));
            assert_eq!(d.tick(dialog, 100, 0), TabState::Question, "Codex's own dialog is missed: {dialog}");
        }
    }

    /// The real profile, read from `profiles/claude.json`, against the prompt
    /// Claude Code stops on the first time it is started in a folder -- a new
    /// worktree always is one. The choice under the cursor is "No, exit", so a
    /// tab taken for ready here and handed a line and Enter quits
    #[test]
    fn claudes_trust_prompt_is_a_question() {
        let profile = crate::profile::load_for_command("claude");
        let mut d = Detector::new(profile);
        let trust = r" Accessing workspace:

 C:\work\repo

 Quick safety check: Is this a project you created or one you trust?

 Security guide

 ❯ No, exit
   Yes, I trust this folder

 Enter to confirm · Esc to cancel";
        assert_eq!(d.tick(trust, 10_000, 0), TabState::Question, "taken for ready while it waits for a person");
    }

    #[test]
    fn busy_pattern_wins_over_silence() {
        let mut d = Detector::new(claude_like());
        assert_eq!(d.tick("... esc to interrupt ...", 10_000, 0), TabState::Busy);
    }

    #[test]
    fn question_has_top_priority() {
        let mut d = Detector::new(claude_like());
        let screen = "Do you want to proceed?\n❯ 1. Yes\n  2. No";
        assert_eq!(d.tick(screen, 100, 0), TabState::Question);
    }

    #[test]
    fn activity_then_silence_becomes_done() {
        let mut d = Detector::new(claude_like());
        assert_eq!(d.tick("output flowing", 100, 0), TabState::Busy);
        assert_eq!(d.tick("output stopped", 3000, 0), TabState::Done);
        // Holds Done unless activity happens in between
        assert_eq!(d.tick("output stopped", 10_000, 0), TabState::Done);
    }

    #[test]
    fn bell_after_activity_means_done() {
        let mut d = Detector::new(claude_like());
        d.tick("working", 100, 0);
        assert_eq!(d.tick("finished", 600, 1), TabState::Done);
    }

    #[test]
    fn grace_period_keeps_previous_state() {
        let mut d = Detector::new(claude_like());
        d.tick("working", 100, 0);
        // Between 500ms and 2000ms, hold the judgment and stay Busy (prevents flicker)
        assert_eq!(d.tick("quiet", 1000, 0), TabState::Busy);
    }

    /// The whole point of asking the CLI: it says it is working, and it stays
    /// working through a silence that the screen alone reads as "finished".
    ///
    /// This is the everyday case, not an edge one — the silence timer is two
    /// seconds, and any pause longer than that used to end the turn, hand the
    /// ball on, and fire on_done on a response that had not been written yet
    #[test]
    fn a_program_that_says_it_is_working_is_not_finished_by_silence() {
        let mut d = Detector::new(claude_like());
        d.tick("thinking", 100, 0);
        assert!(d.hook_says(TabState::Busy, 1_000));
        // The screen alone calls this finished. It is not
        assert_eq!(d.tick("nothing moving", 3_000, 0), TabState::Busy);
        assert_eq!(d.hook_word(), Some(TabState::Busy));
    }

    /// ...and the other half: the end of a turn is the CLI saying so, not the
    /// screen going quiet for two seconds
    #[test]
    fn the_end_of_a_turn_is_taken_from_the_program_at_once() {
        let mut d = Detector::new(claude_like());
        assert!(d.hook_says(TabState::Busy, 1_000));
        assert_eq!(d.tick("... esc to interrupt ...", 100, 0), TabState::Busy);
        assert!(d.hook_says(TabState::Done, 2_000));
        // The screen still holds the last frame of the spinner, and it no
        // longer matters
        assert_eq!(d.tick("... esc to interrupt ...", 100, 0), TabState::Done);
    }

    /// Hooks are separate processes told not to block each other, so a short
    /// turn can deliver "finished" and "started" in that order. Applying them
    /// as they land would leave the tab working with nothing running
    #[test]
    fn a_report_that_arrives_late_does_not_undo_a_newer_one() {
        let mut d = Detector::new(claude_like());
        assert!(d.hook_says(TabState::Done, 5_000));
        assert!(!d.hook_says(TabState::Busy, 4_900), "an old report is not applied");
        assert_eq!(d.tick("quiet", 3_000, 0), TabState::Done);
        // A genuinely newer one still gets through
        assert!(d.hook_says(TabState::Busy, 5_001));
        assert_eq!(d.tick("quiet", 3_000, 0), TabState::Busy);
    }

    /// Nothing is sent when a person approves, refuses or interrupts — the
    /// only event a CLI has to offer is the one that opened the dialog. So the
    /// answer has to be read off the screen, or the tab asks forever
    #[test]
    fn a_dialog_stops_waiting_when_the_screen_moves_again() {
        let mut d = Detector::new(claude_like());
        assert!(d.hook_says(TabState::Question, 1_000));
        // The dialog is still being painted as its hook fires
        assert_eq!(d.tick("Allow Bash?", 0, 0), TabState::Question);
        // Nobody has answered yet
        assert_eq!(d.tick("Allow Bash?", 8_000, 0), TabState::Question);
        // Answered: output moves again
        assert_eq!(d.tick("running npm test", 100, 0), TabState::Busy);
        assert_eq!(d.hook_word(), None, "answering clears the wait");
    }

    /// A question on screen outranks even the program's own word: not every
    /// question a CLI asks is one it reports, and "busy" on a tab that is in
    /// fact waiting for a person is the mistake nobody goes back to check
    #[test]
    fn a_question_on_screen_wins_over_a_word_that_says_working() {
        let mut d = Detector::new(claude_like());
        assert!(d.hook_says(TabState::Busy, 1_000));
        assert_eq!(d.tick("Do you want to proceed?\n❯ 1. Yes", 100, 0), TabState::Question);
        // The word is not thrown away by it: the menu belongs to a turn that
        // is still running, so the turn is still running once it is answered
        assert_eq!(d.hook_word(), Some(TabState::Busy), "a question on screen does not throw away the word");
        assert_eq!(d.tick("carrying on", 100, 0), TabState::Busy);
    }

    /// Pressing Esc is something a person does to a CLI, and most of them have
    /// no event for it: the turn ends and the last thing anyone said about it
    /// was "working". A CLI that shows a spinner is telling us the truth by
    /// not showing one, and after long enough that outweighs a word nobody
    /// came back to correct.
    #[test]
    fn an_interrupted_turn_is_noticed_by_the_missing_spinner() {
        let mut d = Detector::new(claude_like());
        d.tick("Thinking… (3s · esc to interrupt)", 100, 0);
        assert!(d.hook_says(TabState::Busy, 1_000));
        // Interrupted: the spinner is gone and the screen has stopped moving
        assert_eq!(d.tick("[Request interrupted by user]", 4_000, 0), TabState::Busy);
        assert_eq!(
            d.tick("[Request interrupted by user]", 11_000, 0),
            TabState::Done,
            "it goes back to reading the screen"
        );
        assert_eq!(d.hook_word(), None);
    }

    /// A CLI that shows nothing while it works gives the screen no evidence to
    /// weigh, so the only thing left is a stall long enough that no turn could
    /// still be running behind it
    #[test]
    fn with_nothing_to_show_a_word_stands_until_the_screen_is_long_dead() {
        let mut d = Detector::new(Profile::generic());
        d.tick("working", 100, 0);
        assert!(d.hook_says(TabState::Busy, 1_000));
        assert_eq!(d.tick("nothing", 30_000, 0), TabState::Busy, "a CLI that shows nothing works silently");
        assert_eq!(d.tick("nothing", 61_000, 0), TabState::Done, "it goes back to reading the screen");
        assert_eq!(d.hook_word(), None);
    }

    #[test]
    fn only_states_this_app_has_a_name_for_are_accepted() {
        assert_eq!(TabState::from_label("busy"), Some(TabState::Busy));
        assert_eq!(TabState::from_label(" DONE "), Some(TabState::Done));
        assert_eq!(TabState::from_label("QUESTION"), Some(TabState::Question));
        assert_eq!(TabState::from_label("WAIT"), Some(TabState::Wait));
        // A program is dead when its process is dead, and not because
        // something said so
        assert_eq!(TabState::from_label("EXIT"), None);
        assert_eq!(TabState::from_label("working"), None);
    }

    #[test]
    fn generic_profile_uses_timers_only() {
        let mut d = Detector::new(Profile::generic());
        assert_eq!(d.tick("anything", 100, 0), TabState::Busy);
        assert_eq!(d.tick("anything", 3000, 0), TabState::Done);
    }
}


#[cfg(test)]
mod aside_tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// A helper is running from its beginning to its end; the list at the end
    /// of a turn replaces what was known, which is how an end that went
    /// missing is put right
    #[test]
    fn helpers_are_counted_from_start_to_end_and_the_list_settles_them() {
        let t0 = Instant::now();
        let mut a = Aside::default();
        assert!(!a.running(t0));
        a.helper("a1", true, t0);
        a.helper("a2", true, t0);
        assert!(a.running(t0));
        a.helper("a1", false, t0);
        assert!(a.running(t0), "one helper ending ended the other");
        // The end of a2 never arrived; the parent's next list does not have it
        a.replace(&crate::agenthook::Running { helpers: vec![], other: false }, t0);
        assert!(!a.running(t0));
        // Something that is not a helper, still going
        a.replace(&crate::agenthook::Running { helpers: vec![], other: true }, t0);
        assert!(a.running(t0));
    }

    /// Nothing heard of for longer than it is believed is let go of: a tab is
    /// not held at work for good by an end that never came
    #[test]
    fn what_is_not_heard_of_for_hours_is_let_go_of() {
        let t0 = Instant::now();
        let mut a = Aside::default();
        a.helper("a1", true, t0);
        a.replace(&crate::agenthook::Running { helpers: vec!["a1".into()], other: true }, t0);
        assert!(a.running(t0 + ASIDE_TRUST - Duration::from_secs(1)));
        assert!(!a.running(t0 + ASIDE_TRUST + Duration::from_secs(1)));
        // Heard of again, it is believed again from then
        a.helper("a1", true, t0 + ASIDE_TRUST * 2);
        assert!(a.running(t0 + ASIDE_TRUST * 2 + Duration::from_secs(60)));
    }

    /// A CLI speaks for what runs beside it once it has handed over its list
    /// -- an empty one included, which is what a turn's end carries when
    /// nothing is left running (as Claude Code sends it, 2026-10-02). A
    /// helper's own events alone are not the whole list, and do not
    #[test]
    fn a_cli_that_lists_what_it_left_running_speaks_for_it() {
        let t0 = Instant::now();
        let mut a = Aside::default();
        assert!(!a.speaks());
        a.helper("a1", true, t0);
        assert!(!a.speaks(), "one helper's start is not the whole list");
        let stop = serde_json::json!({
            "session_id": "s", "hook_event_name": "Stop", "stop_hook_active": false,
            "last_assistant_message": "hi", "background_tasks": [], "session_crons": []
        });
        let listed = crate::agenthook::running_of(&stop).expect("an empty list is a list");
        a.replace(&listed, t0);
        assert!(a.speaks());
        assert!(!a.running(t0), "nothing listed, nothing running");
        let older = serde_json::json!({ "session_id": "s", "hook_event_name": "Stop" });
        assert_eq!(crate::agenthook::running_of(&older), None, "a CLI that sends no list says nothing");
    }
}

#[cfg(test)]
mod state_set_tests {
    use super::*;

    /// Every state, named once, so that adding a ninth has to come here and
    /// say which half of the board it belongs to. The split is not decoration:
    /// `turn_ended` is what fires the response handed to automation and the
    /// notification sent to a phone, and a state that quietly lands on the
    /// wrong side of it is a turn nobody is ever told about
    const ALL: [TabState; 8] = [
        TabState::Wait,
        TabState::Busy,
        TabState::Background,
        TabState::Question,
        TabState::Done,
        TabState::Limit,
        TabState::Failed,
        TabState::Exited,
    ];

    #[test]
    fn every_state_has_its_own_name_and_its_own_words() {
        let mut labels: Vec<&str> = ALL.iter().map(|s| s.label()).collect();
        labels.sort_unstable();
        let mut unique = labels.clone();
        unique.dedup();
        assert_eq!(labels, unique, "two states go by the same name");
        // The words a person reads are looked up, not built, so a missing key
        // shows up as the key itself rather than as a blank
        for s in ALL {
            let shown = s.display();
            assert!(!shown.is_empty(), "{} has no words to show", s.label());
            assert!(!shown.starts_with("state."), "the translation for {} is not found", s.label());
        }
    }

    /// Four states mean "a turn just ended", and everything that acts on the
    /// end of a turn has to fire for all four. This is the list
    #[test]
    fn a_turn_ends_four_ways_and_only_four() {
        let ended: Vec<&str> =
            ALL.iter().filter(|s| s.turn_ended()).map(|s| s.label()).collect();
        assert_eq!(ended, ["BACKGROUND", "DONE", "LIMIT", "FAILED"]);
        for s in [TabState::Wait, TabState::Busy, TabState::Question, TabState::Exited] {
            assert!(!s.turn_ended(), "{} is not the end of a turn", s.label());
        }
    }

    /// Three of the eight are facts about the machine, and a program saying
    /// one about itself would be saying something it cannot know
    #[test]
    fn only_the_states_a_program_can_claim_are_readable_back() {
        for s in ALL {
            let round = TabState::from_label(s.label());
            let claimable =
                !matches!(s, TabState::Exited | TabState::Background | TabState::Limit);
            assert_eq!(
                round.is_some(),
                claimable,
                "whether {} is accepted differs from what was decided",
                s.label()
            );
            if claimable {
                assert_eq!(round, Some(s));
            }
        }
        assert_eq!(TabState::from_label("failed"), Some(TabState::Failed));
        assert_eq!(TabState::from_label("BACKGROUND"), None);
        assert_eq!(TabState::from_label("LIMIT"), None);
    }

    /// The resting size is learned from quiet moments only. While a turn runs
    /// every tool call is a process in the job, and calibrating against that
    /// would set the bar so high that real background work never showed
    #[test]
    fn the_resting_size_is_learned_while_nothing_is_going_on() {
        // First quiet look: whatever is there is what resting looks like
        let (bg, rest) = background_now(Some(1), false, None);
        assert!(!bg, "the first quiet observation is always normal");
        assert_eq!(rest, Some(1));
        // A shell left running afterwards is one more than resting
        let (bg, rest) = background_now(Some(2), false, rest);
        assert!(bg, "more than normal = something is running in the background");
        assert_eq!(rest, Some(1), "the higher one must not become normal");
        // It ends; back to resting
        let (bg, _) = background_now(Some(1), false, rest);
        assert!(!bg);
    }

    #[test]
    fn a_busy_turn_neither_reports_nor_teaches() {
        // Tool calls are processes too. Nothing is claimed from them...
        let (bg, rest) = background_now(Some(7), true, Some(1));
        assert!(!bg, "a working child process is not background work");
        assert_eq!(rest, Some(1), "it does not learn the normal level while working");
        // ...and a CLI installed as a .cmd shim simply rests higher
        let (bg, rest) = background_now(Some(2), false, None);
        assert!(!bg, "two is normal for a shim");
        assert_eq!(rest, Some(2));
        let (bg, _) = background_now(Some(3), false, rest);
        assert!(bg);
    }

    /// Being late is the one way this is allowed to be wrong: a tab whose very
    /// first quiet moment already had a background shell in it starts with the
    /// bar too high, and lowers it at the next quiet moment that doesn't
    #[test]
    fn a_bar_set_too_high_comes_back_down() {
        let (bg, rest) = background_now(Some(2), false, None);
        assert!(!bg, "failing to notice is forgivable");
        let (bg, rest) = background_now(Some(1), false, rest);
        assert!(!bg);
        assert_eq!(rest, Some(1), "it goes down to the smaller one seen while quiet");
        let (bg, _) = background_now(Some(2), false, rest);
        assert!(bg, "after going down, it notices the same situation");
    }

    /// No job, no count, no claim -- and a job with nobody in it is a tab that
    /// has ended, which is a different state's business
    #[test]
    fn no_answer_is_never_turned_into_a_claim() {
        assert_eq!(background_now(None, false, Some(1)), (false, Some(1)));
        assert_eq!(background_now(None, false, None), (false, None));
        assert_eq!(background_now(Some(0), false, Some(1)), (false, Some(1)));
    }
}
