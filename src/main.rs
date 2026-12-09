//! SHIKISHA-TERM: portable, multi-session AI orchestration TUI
//!
//! Phase 3: multi-tab + INDEX dashboard + config.json
//!
//! Launch:
//!   SHIKISHA-TERM.exe                 # tabs from config.json (falls back to 1 PowerShell tab)
//!   SHIKISHA-TERM.exe claude          # debug: launch the given command in a single tab
//!
//! Controls (prefix key Ctrl+B):
//!   Ctrl+B q      quit (asks first while an AI is at work) / Ctrl+B 0-9 switch tab (0=INDEX) / Ctrl+B n/p next/prev tab
//!   ✕ on the window puts it away in the notification area (a setting); the icon there opens it again or quits
//!   Ctrl+B [      copy mode / Ctrl+B b send a literal Ctrl+B
//! Mouse: wheel=scroll (copy mode) / left-drag=select & copy instantly / right-click=paste

// The UI draws into our own window. We don't need a black console, so don't let
// Windows allocate one. (Only the terminal-facing --settings mode opens one itself, on demand.)
#![windows_subsystem = "windows"]

use shikisha_core::tab::RecordedStep;
use shikisha_core::lastexit;
use shikisha_core::runtime::{WORDMARK, config_file_dir, WORDMARK_SMALL, keys_for, run, session_at, tab_cwd_abs};
use shikisha_core::view::{
    Size, ScreenPush, Ui, panes_json, screen_push, ui_state_of,
};
use shikisha_core::{
    append_hook_log,
    api,
    bridge,
    config,
    crypto,
    discover,
    exchange,
    hooks,
    i18n,
    instance,
    migrate,
    notify,
    pwa,
    shell,
    tab,
    update,
    webui,
};
mod browser;
mod dialog;
mod devtools;
mod picker;
mod hotkeys;
mod snip;
// A Mac's banners are macnote's; this one's would be built there for nobody
#[cfg(not(target_os = "macos"))]
mod wintoast;
#[cfg(target_os = "macos")]
mod macnote;
// The tests' temporary files in a folder of their own, as the library's are
#[cfg(test)]
#[path = "../crates/core/src/test_temp.rs"]
mod test_temp;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::Result;
use crossterm::event::Event;


use tab::Tab;

/// Records the reason for an abnormal exit. The TUI occupies the whole screen,
/// so this keeps a panic message from disappearing unseen.
fn install_crash_log() {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let where_ = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_default();
        append_hook_log(&format!("!!! Crashed {where_}: {info}"));
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(config::logs_dir().join("crash.log"))
        {
            use std::io::Write as _;
            let _ = writeln!(f, "{}", shikisha_core::lastexit::crash_entry(&format!("{where_}: {info}")));
        }
        prev(info);
    }));
}

/// Say something where it can be seen when there is no window yet.
///
/// This is a GUI subsystem binary, so it has no console: an error returned
/// from `main` is written to a stderr that nobody owns, and the program simply
/// vanishes. Anything that can fail before the first window exists has to
/// borrow the shell's own dialog or it says nothing at all -- which is what a
/// person who double-clicks the exe and gets no answer is looking at.
fn say_fatally(text: &str) {
    dialog::warn(&i18n::t("err.fatal.title"), text);
}

#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
fn say_fatally_with_page(text: &str, url: &str) {
    let pressed = dialog::ask(&i18n::t("err.fatal.title"), text, rfd::MessageLevel::Error, rfd::MessageButtons::OkCancel);
    // Having promised a page, hand over the address rather than doing nothing
    // where a button was pressed, on a machine with nothing to open it with
    if pressed == rfd::MessageDialogResult::Ok && !shikisha_core::webui::opened_external(url) {
        say_fatally(&shikisha_core::i18n::tp("err.webview2.address", &[("url", url)]));
    }
}

/// The system's allocator, with memory set aside for the moment the machine
/// has none (see `shikisha_core::reserve`). Without it, a build that uses up
/// the machine's commit for a second ends this program -- and every AI at
/// work in it -- over whatever few bytes it asked for next
#[cfg(windows)]
#[global_allocator]
static ALLOC: shikisha_core::reserve::Reserve = shikisha_core::reserve::Reserve;

fn main() -> Result<()> {
    // Before anything else: which thread may show a dialog on a Mac
    dialog::note_first_thread();
    // Started from the Finder on a Mac, it would otherwise know only the
    // system's own programs. First, while no other thread is running
    shikisha_core::loginpath::adopt();
    // This process owns a desktop, so it is the one that can put a banner on it.
    // Told once, before anything has cause to send one
    #[cfg(not(target_os = "macos"))]
    notify::use_local_banners(Box::new(wintoast::WindowsBanners));
    #[cfg(target_os = "macos")]
    notify::use_local_banners(Box::new(macnote::MacBanners::new()));
    webui::use_file_picker(Box::new(picker::DesktopPicker));
    let r = boot();
    if let Err(e) = &r {
        // The modes that run as somebody else's subprocess stay silent. A hook
        // must never make a sound the agent could mistake for its own, and a
        // dialog with nobody there to close it would hang the caller instead of
        // failing it.
        let quiet = matches!(
            std::env::args().nth(1).as_deref(),
            Some("--bridge") | Some("--hook") | Some("--mcp") | Some("--cli") | Some("--keeper") | Some("--keeper-launch")
        );
        if !quiet {
            say_fatally(&format!("{e}"));
        }
    }
    r
}

fn boot() -> Result<()> {
    // A tab whose terminal this PC's resident process holds reaches the app
    // through it (local-keeper plan §6): its `shikisha`, its hooks and its MCP
    // are pointed there before anything reads the environment
    // SAFETY: nothing else runs yet
    unsafe { shikisha_core::farlink::adopt_resident_door() };
    install_crash_log();
    // Child-process mode for the model bridge. It receives its connection info via env,
    // relays stdin -> response, then exits. It never spins up the main window/WebView etc.
    // (headless HTTP calls only)
    if std::env::args().nth(1).as_deref() == Some("--bridge") {
        return bridge::run();
    }
    // The resident process that holds this PC's terminals while the app is
    // closed, updated or gone (local-keeper plan): the same program, started
    // by the app in a role with no window. It ends by itself once it holds
    // nothing and no app is connected
    #[cfg(windows)]
    if std::env::args().nth(1).as_deref() == Some("--keeper-launch") {
        let home = std::env::args().nth(2).map(std::path::PathBuf::from).ok_or_else(|| anyhow::anyhow!("--keeper-launch needs its folder"))?;
        return shikisha_core::fardaemon::start_resident(&home, &["--keeper".into(), home.to_string_lossy().into_owned()]);
    }
    if std::env::args().nth(1).as_deref() == Some("--keeper") {
        let home = std::env::args().nth(2).map(std::path::PathBuf::from).ok_or_else(|| anyhow::anyhow!("--keeper needs its folder"))?;
        return shikisha_core::fardaemon::daemon(home);
    }
    // Hook mode. An AI CLI runs this from inside its own process tree when a
    // conversation starts, handing over its session id on stdin; this reports
    // it back through the pipe and exits.
    //
    // Which tab it belongs to is not worked out here, and does not have to be:
    // a tab's children are launched holding that tab's own API key, so the
    // report arrives already knowing who sent it. Nothing is printed — the
    // agent is reading this process's output, and a hook must never make a
    // sound the agent could mistake for its own
    if std::env::args().nth(1).as_deref() == Some("--hook") {
        return hook_mode(std::env::args().nth(2).unwrap_or_default());
    }
    // MCP mode. An AI client -- Claude Code and the others -- starts this and
    // speaks the Model Context Protocol down its own pipes: one JSON object per
    // line, the tools being this app's automation primitives and nothing else.
    //
    // It drives a *running* copy through the external API rather than starting
    // anything itself, and which copy is the caller's to say: the environment
    // for the one this is running inside, `--pid` for a separate one. Nothing
    // is printed but an answer, for the same reason hook mode stays silent --
    // the client is reading this process's output as the protocol itself.
    if std::env::args().nth(1).as_deref() == Some("--mcp") {
        return shikisha_core::mcp::run();
    }
    // Command mode: `shikisha` in a tab (see `cli`). An AI's shell runs it
    // and reads what it prints, so it prints only its answer and exits with
    // its own code
    if std::env::args().nth(1).as_deref() == Some("--cli") {
        let args: Vec<String> = std::env::args().skip(2).collect();
        std::process::exit(shikisha_core::cli::run(&args));
    }
    // Whether this copy is only a window onto a runtime somewhere else.
    //
    // Everything below this line that WRITES to the home folder is the
    // runtime's to do, and only the runtime's. A client window is started
    // while a runtime is very often already running out of the same folder --
    // that is the whole point of the local split -- and the housekeeping
    // below assumes it is alone with those files. Swept by a second copy, the
    // exchange area loses hand-offs a live tab is in the middle of, the
    // throwaway browser folders are deleted out from under open private
    // pages, and a migration rewrites the layout the running one is reading.
    //
    // Asked once, here, so that this and the branch further down can never
    // disagree about which copy this is
    let client = std::env::args().nth(1).as_deref() == Some("--connect");
    // A copy started to finish an update waits for the copy that started it
    // to leave, so nothing below reads files the old one is still writing
    update::wait_for_handoff();
    // Started with no words at all and a hook's event on its input: a CLI
    // read the hook this app wrote into its settings and ran the program
    // without what follows it. That is not somebody opening the app, and
    // nothing is opened -- nor claimed, nor carried forward
    if std::env::args().len() == 1 && shikisha_core::agenthook::started_as_a_hook_with_no_words() {
        return Ok(());
    }
    // One program per layout (see instance.rs), claimed before anything
    // below touches the layout's files: an update put right, a version on
    // trial judged (and perhaps gone back from), settings carried forward,
    // this machine's state taken across. Started again over the same folders
    // -- a second click on the shortcut while the first is put away in the
    // notification area -- this one asks the first to show its window and
    // leaves, the way any resident program does, having changed nothing and
    // counted as no start of a version on trial. A copy on another layout
    // (demo, portable beside a different exe) is not this one and runs. A
    // window onto a runtime elsewhere claims nothing. The two modes of their
    // own below run beside the program as well: they hold the claim when it
    // is free -- the program then waits for them -- and when it is not, they
    // run without it and touch none of the layout's housekeeping below
    let of_their_own = matches!(std::env::args().nth(1).as_deref(), Some("--settings") | Some("--cast-test"));
    let claim = match client {
        true => None,
        false => match instance::claim() {
            instance::Standing::First(claim) => Some(claim),
            instance::Standing::Second if of_their_own => None,
            instance::Standing::Second => {
                append_hook_log("Already running from this layout; asked the running copy to show its window");
                instance::ask_to_show();
                return Ok(());
            }
        },
    };
    // Only by the copy holding the layout: when a mode of its own runs beside
    // the program, the program is the one whose files these are
    if claim.is_some() {
        // Holding the layout alone -- the copy an update replaced, or one
        // started by hand, is gone and writes nothing more -- this copy takes
        // what the `data` folder holds across to this machine's state folder,
        // before anything kept there is read or opened
        config::take_over_state();
        // An update that was interrupted mid-swap is put back, and one that
        // finished is tidied, before any of the files it touched is read
        update::finish_last();
        // A version an update put in place that stopped twice while starting
        // is offered the way back here, before anything it might stop on --
        // the settings, where the button for it is, are never reached
        if let Some((failed, to)) = update::start_of_trial() {
            // Before the settings are read for anything else: only the language
            speak_the_persons_language();
            let words = shikisha_core::i18n::tp("tui.update.failed_starts", &[("failed", &failed), ("to", &to)]);
            #[cfg(windows)]
            let back = shikisha_core::resident::ask_yes_no("SHIKISHA-TERM", &words);
            #[cfg(not(windows))]
            let back = {
                shikisha_core::append_hook_log(&words);
                true
            };
            if !back {
                update::try_again(&failed, &to);
            } else {
                match update::go_back_from_failed_starts(&failed, &to) {
                    Ok(()) => std::process::exit(0),
                    Err(e) => shikisha_core::append_hook_log(&format!("Update: going back to {to} failed: {e:#}")),
                }
            }
        }
        // A settings save this program did not live to finish is put back to
        // what was there before it, before anything reads the settings
        webui::finish_settings_save(&config::config_file_path())?;
        // Old layouts are moved into place, and the first start of a version
        // keeps a copy of the files and carries them forward (migrate.rs). Before
        // anything reads them, so what is read is already in this version's shape
        migrate::prepare();
        // Clean up the exchange hand-off area. Sweep old run folders left behind by an abnormal
        // exit, collecting them at startup (temp files from a normal exit are already gone by
        // the time they're consumed). Anything older than 30 days.
        exchange::sweep_old(30);
        // Wipe the scratch area for private (throwaway) browsers. The premise is that it
        // disappears when closed, so if anything is left from a previous abnormal exit, it's
        // all garbage.
        browser::sweep_private();
        // What earlier layouts left and nothing has written for months: the
        // `data` folder's state once taken across, the browser store from
        // before each page had its own. Walked on a thread of its own, since
        // the `data` folder may be in a cloud drive
        std::thread::spawn(|| {
            let now = std::time::SystemTime::now();
            config::tidy_left_behind(now);
            browser::sweep_old_store(now);
        });
    }
    // Where WebView2's user data (cookies, cache) lives is decided per WebView, from
    // the folder config names — see browser::profiles_root. It is NOT set process-wide
    // here: WEBVIEW2_USER_DATA_FOLDER applies to every WebView at once, which quietly
    // undid the whole point of per-page profiles. Every tab shared one cookie jar, so
    // "separate profile" and "private" were settings that did nothing.
    speak_the_persons_language();
    // A window that is somebody else's client: the board is served by a runtime
    // running somewhere else, and this window shows it and drives it.
    //
    // None of the runtime starts here -- no tabs, no automation, no local page
    // server, and no single-instance lock. The lock in particular would be
    // wrong: connecting to a server is not a second copy of this app fighting
    // over this machine's files, and wanting both at once is the ordinary case.
    if client {
        return connect_to(&std::env::args().nth(2).unwrap_or_default());
    }
    // Settings-only mode (edit settings in a browser without launching the main app)
    if std::env::args().nth(1).as_deref() == Some("--settings") {
        // This is a text-conversation mode, so make sure there's somewhere to talk
        open_console();
        // We can still show a QR code even without the main app running (the connection
        // info is assembled from settings each time)
        let info = Arc::new(Mutex::new(webui::RemoteInfo::default()));
        // Standalone settings mode has no master password, since the main app isn't
        // running. Encrypted secrets can't be edited; the list shows them as locked.
        let pw = Arc::new(Mutex::new(None));
        let web = webui::WebUi::start_with(config::config_file_path(), info, pw)?;
        println!("{}", i18n::tp("msg.settings_opened", &[("url", &web.url)]));
        open_browser(&web.url);
        println!("{}", i18n::t("msg.settings_wait"));
        let mut line = String::new();
        let _ = std::io::stdin().read_line(&mut line);
        web.shutdown();
        return Ok(());
    }
    // Self-check for screen relaying: open a browser, save one CDP frame, and exit.
    // Looking at the saved image tells us whether frames come through even for a hidden WebView.
    if std::env::args().nth(1).as_deref() == Some("--cast-test") {
        open_console();
        let url = std::env::args().nth(2).unwrap_or_else(|| "https://example.com/".into());
        return cast_test(&url);
    }

    // The layout's claim, taken above, held for the life of the program
    let _instance = claim;

    // Which pseudo console this run got, written down before the first tab
    // opens. Both ways of ending up on the older one are silent -- a download
    // that arrived without the file, and the file arriving without the program
    // it starts -- so this line is where that silence gets a sentence.
    #[cfg(windows)]
    append_hook_log(&shikisha_core::conpty::report().line());

    // Ask what WSL distributions are installed, once, on a thread of its own.
    // A shell inside one announces its folder by the distribution's name, and
    // the only way to tell that name from a machine at the end of an ssh
    // session is to know what is installed here. Asking on the thread that
    // reads a tab's output would stop that tab for as long as wsl.exe takes.
    discover::learn_wsl_distros();

    // Two programs or one. Split, this process keeps the tabs and draws
    // nothing, and the window is started as a second copy of this same
    // executable -- so the window can be taken, for its memory or by a crash,
    // and everything at work in the tabs carries on. Together is still the
    // default, because the split costs a second process and a board on this
    // machine's loopback for the window to reach.
    //
    // Asked of the settings, or said on the command line for a run that is
    // trying it out
    let split = std::env::args().nth(1).as_deref() == Some("--split")
        || config::load().and_then(|c| c.split).unwrap_or(false);
    // Set aside here, in the process that holds the work and runs for hours,
    // and not in the short-lived ones above: a hook that runs for a moment
    // has nothing to ride out, and would only take commit from a machine
    // that may be short of it
    #[cfg(windows)]
    if !shikisha_core::reserve::arm() {
        shikisha_core::pressure::note("memory: no reserve could be set aside");
    }
    // A refusal too large for the reserve still ends the run; it is written
    // down as it happens, for the next start to say
    #[cfg(windows)]
    shikisha_core::reserve::write_refusals_to(&shikisha_core::lastexit::memory_notes_file());
    if split {
        return run_split();
    }
    // Running it pops up the window. Only add a launcher in front when there's a reason to.
    run_in_window()
}

/// The runtime half of the pair: the same loop the window drives, given a
/// shell that draws nothing and keeps a window over it in another process.
///
/// Everything that made this hard is already elsewhere. `serve::run` is the
/// loop with no window; `split::Split` starts the window, watches it and puts
/// it back; the notification-area icon is this process's, because it is the
/// one that goes on running with nothing on screen. What is here is only the
/// joining of the three.
#[cfg(windows)]
fn run_split() -> Result<()> {
    append_hook_log("Starting as two programs: this one keeps the work, another draws it");
    let minder = Box::new(shikisha_core::split::Split::new());
    shikisha_core::serve::run_minded(minder)
}

/// Nowhere else yet. The pieces that make the pair work -- the icon, and the
/// invisible window it hangs on -- are Windows' own, and a runtime on a server
/// is already what `shikisha-server` is
#[cfg(not(windows))]
fn run_split() -> Result<()> {
    anyhow::bail!("running as two programs is only available on Windows")
}

/// `--cast-test <url>`: opens a browser, starts screen relaying, saves the first frame
/// to logs/cast-test.jpg, and exits. For self-checks that don't need a human's eyes.
fn cast_test(url: &str) -> Result<()> {
    use base64::Engine as _;
    let b64 = base64::engine::general_purpose::STANDARD;

    println!("{}", shikisha_core::i18n::tp("cli.cast_test.opening", &[("url", url)]));
    browser::Browser::host(url, "cast-test", false, move |browser| {
        browser.screencast(None, true)?;
        println!("{}", shikisha_core::i18n::t("cli.cast_test.relaying"));

        let status = config::logs_dir().join("cast-test.txt");
        // The very first frame tends to be blank white, before anything's drawn.
        // Collect for a few seconds and save the "last one" instead.
        let settle = Instant::now() + Duration::from_secs(5);
        let mut last: Option<(Vec<u8>, u32, u32)> = None;
        let mut count = 0u32;
        loop {
            for ev in browser.drain() {
                if let shikisha_shared::Ev::Frame { data, w, h, .. } = ev {
                    let bytes = b64.decode(data.as_bytes()).map_err(|e| {
                        anyhow::anyhow!(shikisha_core::i18n::tp(
                            "cli.cast_test.bad_base64",
                            &[("e", &e.to_string())]
                        ))
                    })?;
                    last = Some((bytes, w, h));
                    count += 1;
                }
            }
            if Instant::now() >= settle {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        match last {
            Some((bytes, w, h)) => {
                let path = config::logs_dir().join("cast-test.jpg");
                std::fs::write(&path, &bytes)?;
                let msg = format!(
                    "OK: {} ({}x{}, {} bytes, {} frames)\n",
                    path.display(),
                    w,
                    h,
                    bytes.len(),
                    count
                );
                let _ = std::fs::write(&status, &msg);
                print!("{}", shikisha_core::i18n::tp("cli.cast_test.saved", &[("msg", &msg)]));
            }
            None => {
                let _ = std::fs::write(&status, "TIMEOUT: no frame in 5s\n");
                println!("{}", shikisha_core::i18n::t("cli.cast_test.no_frame"));
            }
        }
        Ok(())
    })
}

/// The set of things needed to draw into our own window
struct WinSurface {
    /// What a person did, waiting for the loop to act on it. The window only
    /// ever posts into this; what the reports mean is the runtime's business
    mail: shikisha_core::mailbox::Mailbox,
    win: std::rc::Rc<crate::browser::Browser>,
    /// What the window measured for itself, in character cells.
    rows: u16,
    cols: u16,
    /// What a phone measured for its own screen, when one has said. Kept apart
    /// from the window's own numbers because they are two different answers to
    /// two different questions, and `terminal_size` picks between them.
    phone: Option<(u16, u16)>,
    /// The last state we sent. Only send again when it changes.
    last: Option<shikisha_core::uistate::UiState>,
    /// The last whole state sent, without what moves on its own
    /// (`UiState::without_pulse`): while a new state is this, only that moved
    last_bare: Option<shikisha_core::uistate::UiState>,
    /// Moves whenever `last` does (`Shell::drawn_gen`)
    drawn_gen: u64,
    /// The terminal contents as the page last got them, row by row. Kept in
    /// pieces because that is the shape of a change: an AI's spinner turning
    /// over moves one line, and the page can be told to repair just that one
    last_screen_rows: Vec<String>,
    /// What the picture was made from when those rows were built. Rendering
    /// the grid only to find it identical cost about a millisecond, sixty
    /// times a second, whether or not anything had happened
    last_screen_key: Option<ScreenKey>,
    /// The last cursor (row, col, shown) we sent. Placing the cursor forces the
    /// page to recompute layout, so re-sending an unchanged one every frame kept
    /// the WebView busy at ~60Hz for nothing. Only send again when it moves.
    last_cursor: Option<(u16, u16, bool)>,
    /// The content area (x, y, width, height). Where the browser gets placed.
    area: (i32, i32, i32, i32),
    /// Every pane as the page last measured it. One entry while the content
    /// area is undivided, one per pane once it is split. The page is the only
    /// one that can measure this, so it is reported rather than computed here
    pane_geom: Vec<shikisha_shared::PaneGeom>,
    /// The same, as a viewer from afar has laid them out. Never written over
    /// the window's: the window falls back to its own the moment nobody is
    /// watching from there (see `view::panes_geom`)
    phone_panes: Vec<shikisha_shared::PaneGeom>,
    /// The whole content area. Where a screen that covers the window goes
    full: (i32, i32, i32, i32),
    /// The pane tree as last sent to the page. Only send it again when it changes
    last_layout: String,
    /// The terminal contents last sent for each unfocused pane, and what they
    /// were made from. The focused pane goes through `last_screen_rows`, since
    /// it keeps the full renderer
    last_pane_screens: std::collections::HashMap<u32, (ScreenKey, String)>,
    /// Intents that arrived from the window, converted into the form the loop reads.
    /// The loop only understands terminal key input, so everything gets funneled there.
    /// Each is marked with whether it came from afar (`inject`)
    pending: std::collections::VecDeque<(Event, bool)>,
    /// Whether the event the loop was last handed came from afar
    polled_afar: bool,
    /// The window is put away. Drawing goes on regardless (the phone reads the
    /// same state), but a notification's click has to bring it back first
    hidden: bool,
    /// The keys that work from any program, while they are registered
    hotkeys: Option<crate::hotkeys::Hotkeys>,
    /// The board's page has said it is up since the window was last put away.
    /// Until it has, a script sent to it lands on a page that is not there yet
    page_up: bool,
    /// What a key from another program asked the board to open, kept until
    /// the page is up and has its state
    summoned: Option<String>,
    /// A PDF waiting on the save dialog: where it goes, once chosen
    printing: Option<std::sync::mpsc::Receiver<Option<std::path::PathBuf>>>,
}

impl WinSurface {
    // ── What this shell measured, as a runtime asks for it ──────────────
    /// Put the keyboard back where a person expects it after a placed page
    /// had it (the window's own view, not the page's)
    fn take_keyboard_back(&self) {
        let _ = self.win.focus(None);
    }

    fn geom_area(&self) -> (i32, i32, i32, i32) { self.area }
    fn geom_full(&self) -> (i32, i32, i32, i32) { self.full }
    fn geom_rows(&self) -> u16 { self.rows }
    fn geom_cols(&self) -> u16 { self.cols }
    fn geom_panes(&self) -> &[shikisha_shared::PaneGeom] { &self.pane_geom }
    fn phone_size(&self) -> Option<(u16, u16)> { self.phone }
    fn set_phone_size(&mut self, size: Option<(u16, u16)>) { self.phone = size; }
    fn phone_panes(&self) -> &[shikisha_shared::PaneGeom] { &self.phone_panes }
    fn set_phone_panes(&mut self, panes: Vec<shikisha_shared::PaneGeom>) { self.phone_panes = panes; }
    fn is_hidden(&self) -> bool { self.hidden }
    fn last_drawn(&self) -> Option<&shikisha_core::uistate::UiState> { self.last.as_ref() }
    fn drawn_gen(&self) -> Option<u64> { Some(self.drawn_gen) }
    fn queue_input(&mut self, ev: Event) { self.pending.push_back((ev, false)); }

    /// Puts an externally-arrived operation into the same queue as window keystrokes.
    /// The loop carries it out the same way, and can still ask where it came
    /// from (`polled_from_afar`): who answered a question, or stopped an AI,
    /// is written down with the place they did it from
    fn inject(&mut self, ev: Event) {
        self.pending.push_back((ev, true));
    }

    /// Put the tab bar away, or bring it back out.
    ///
    /// The page owns the width and answers with the new one, so this asks
    /// rather than decides -- there is one number and one place that holds it
    fn toggle_tab_bar(&self) {
        let _ = self.win.eval("window.__toggleTabBar && window.__toggleTabBar();");
    }

    /// Bring the right-hand column out, or put it away. Same contract as the
    /// tab bar: the page owns the width and answers with the new one
    fn toggle_side_bar(&self) {
        let _ = self.win.eval("window.__toggleSideBar && window.__toggleSideBar();");
    }


    /// The pending "open settings" request (section, return-on-save, the
    /// working folder to land on), if any, clearing it.
    fn take_open_settings(&mut self) -> Option<shikisha_core::mailbox::SettingsWanted> {
        self.mail.open_settings.take()
    }

    /// Open the Vault overlay on this window's page (the keyboard path; the
    /// click path opens it in the page directly)
    fn open_vault(&self) {
        let _ = self.win.eval("window.__openVault && window.__openVault();");
    }

    /// Open the command palette on this window's page.
    fn open_palette(&self) {
        let _ = self.win.eval("window.__openPalette && window.__openPalette();");
    }

    /// Bring up the quick commands on this window's page (the keyboard path;
    /// the button beside the scissors opens it in the page directly)
    fn open_quick(&self) {
        let _ = self.win.eval("window.__openQuick && window.__openQuick();");
    }

    /// Bring up the ideas on this window's page (the keyboard path; the bulb
    /// left of the scissors opens them in the page directly)
    fn open_ideas(&self) {
        let _ = self.win.eval("window.__openIdeas && window.__openIdeas();");
    }

    /// Hand one answer back to the git panel (already JSON-encoded)
    fn push_git(&self, json: &str) {
        let _ = self.win.eval(&format!("window.__git && window.__git({json});"));
    }


    /// Hand one answer back to the column's file list (already JSON-encoded)
    fn push_files(&self, json: &str) {
        let _ = self.win.eval(&format!("window.__files && window.__files({json});"));
    }
    /// Hand one answer back to the column's decision records (already JSON-encoded)
    fn push_adr(&self, json: &str) {
        let _ = self.win.eval(&format!("window.__adr && window.__adr({json});"));
    }
    /// The place for a PDF, once the save dialog has answered: the page
    /// printed there, and the page told how it went. Nothing chosen is the
    /// page put back as it was
    fn print_when_told(&mut self) {
        let Some(rx) = self.printing.as_ref() else { return };
        let chosen = match rx.try_recv() {
            Ok(c) => c,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => None,
        };
        self.printing = None;
        let said = match chosen {
            None => serde_json::json!({"ok": false, "cancelled": true}),
            Some(mut path) => {
                if path.extension().is_none() {
                    path.set_extension("pdf");
                }
                match self.win.print_pdf().and_then(|bytes| std::fs::write(&path, bytes).map_err(Into::into)) {
                    Ok(()) => serde_json::json!({"ok": true, "path": path.display().to_string()}),
                    Err(e) => serde_json::json!({"ok": false, "error": format!("{e:#}")}),
                }
            }
        };
        let _ = self.win.eval(&format!("window.__mdPdf && window.__mdPdf({said});"));
    }

    /// Hand one answer back to the notes on a drawn document (already JSON-encoded)
    fn push_notes(&self, json: &str) {
        let _ = self.win.eval(&format!("window.__notes && window.__notes({json});"));
    }
    fn push_console(&self, json: &str) {
        let _ = self.win.eval(&format!("window.__console && window.__console({json});"));
    }

    /// Hand one answer back to the column's conversation panel (already JSON-encoded)
    fn push_convo(&self, json: &str) {
        let _ = self.win.eval(&format!("window.__convo && window.__convo({json});"));
    }

    /// Hand one answer back to the Issue tab (already JSON-encoded)
    fn push_issues(&self, json: &str) {
        let _ = self.win.eval(&format!("window.__issues && window.__issues({json});"));
    }

    /// Hand where a past conversation was had to the page (already JSON-encoded)
    fn push_vault_where(&self, json: &str) {
        let _ = self.win.eval(&format!("window.__vaultWhere && window.__vaultWhere({json});"));
    }

    /// Hand one answer back to the ideas window (already JSON-encoded)
    fn push_ideas(&self, json: &str) {
        let _ = self.win.eval(&format!("window.__ideas && window.__ideas({json});"));
    }

    /// Hand one answer back to the transfer panel (already JSON-encoded)
    fn push_sftp(&self, json: &str) {
        let _ = self.win.eval(&format!("window.__sftp && window.__sftp({json});"));
    }

    /// Say what a place pressed on the terminal turned out to be (already JSON-encoded)
    fn push_folder_review(&self, json: &str) {
        let _ = self.win.eval(&format!("window.__folderReview && window.__folderReview({json});"));
    }

    /// Hand one answer back to the dialog that carries a conversation on
    /// with another AI (already JSON-encoded)
    fn push_hand_over(&self, json: &str) {
        let _ = self.win.eval(&format!("window.__handOver && window.__handOver({json});"));
    }

    fn push_link(&self, json: &str) {
        let _ = self.win.eval(&format!("window.__linkSaid && window.__linkSaid({json});"));
    }


    /// Deliver one recorded Lua line (already JSON-encoded) to the composer.
    fn push_recorded(&self, line_json: &str) {
        let _ = self.win.eval(&format!("window.__recorded({line_json});"));
    }

    /// Say what the words-driven run is doing, in the strip under the page
    fn push_words_note(&self, json: &str) {
        let _ = self.win.eval(&format!("window.__wordsNote({json});"));
    }

    /// Takes the pending ✨ suggestion requests since the last drain.
    /// Route a Vault intent that arrived from the phone into the same queues a
    /// window-origin one uses, so both are drained in one place
    fn queue_ui(&mut self, ev: shikisha_shared::Ev) {
        self.mail.queue_ui(ev);
    }

    /// Deliver a finished ✨ suggestion (JSON: {ok, cmd?/error?}) to the composer.
    fn push_suggested(&self, json: &str) {
        let _ = self.win.eval(&format!("window.__suggested({json});"));
    }


    /// Deliver 🔍 survey progress (JSON: {stage} / {ok, error?}) to the board.
    fn push_surveyed(&self, json: &str) {
        let _ = self.win.eval(&format!("window.__surveyed({json});"));
    }

    /// Deliver the verdict of a ▶ run (JSON: null = clean, string = the error).
    fn push_lua_done(&self, err_json: &str) {
        let _ = self.win.eval(&format!("window.__luaDone({err_json});"));
    }

    /// Push the current quick actions into the shell page so a settings edit
    /// reflects live — the window isn't reloaded on a config change. (The phone
    /// asks for them itself, at /api/actions, when its settings frame goes.)
    fn push_actions(&self, actions_json: &str) {
        let _ = self.win.eval(&format!("window.__setActions({actions_json});"));
    }

    /// Push the colours in, for the same reason and by the same road.
    ///
    /// A scheme picked in the settings has to land on the window that is open,
    /// not on the next one. Everything is a variable already, so this is one
    /// rule being replaced -- the terminal's sixteen included, since the cells
    /// name their colour rather than carry it
    fn push_theme(&self) {
        let look = shikisha_core::config::load().map(|c| c.appearance).unwrap_or_default();
        let scheme = look.scheme();
        let vars = serde_json::to_string(&scheme.css_vars()).unwrap_or_else(|_| "\"\"".into());
        let light = shikisha_core::theme::is_light(&scheme);
        let _ = self
            .win
            .eval(&format!("window.__setTheme({vars}, {light});"));
    }

    /// Puts the window away. Everything else goes on: the tabs, the phone,
    /// automation. The icon in the notification area is the way back
    fn hide(&mut self) {
        let _ = self.win.hide();
        self.hidden = true;
        self.page_up = false;
        append_hook_log("Window put away; the program goes on in the notification area");
    }

    /// Brings the window back in front of the person
    fn show(&mut self) {
        let _ = self.win.show();
        if self.hidden {
            append_hook_log("Window brought back from the notification area");
        }
        self.hidden = false;
    }

    /// A key from another program asked for `what` on the board.
    ///
    /// Pressed with this window already in front, it does what the key always
    /// did here: opens it, or closes it when it is open. Pressed from anywhere
    /// else it only opens -- the person is asking to see it, and closing what
    /// they cannot see would look like the key did nothing. A window put away
    /// has no page until it is back, so the opening waits for the page
    fn summon(&mut self, what: &str) {
        let open = match what {
            "quick_commands" => "__openQuick",
            "ideas" => "__openIdeas",
            _ => return,
        };
        let in_front = window_in_front();
        let js = format!("window.{open} && window.{open}({});", !in_front);
        if !in_front || self.hidden {
            self.show();
        }
        if self.page_up && !self.hidden {
            let _ = self.win.eval(&js);
        } else {
            self.summoned = Some(js);
        }
    }

    /// Says, the first time the window is put away, that the program is still
    /// there and where to find it. Once: after that the icon speaks for itself,
    /// and a banner on every ✕ would be nagging
    fn say_where_it_went(&self) {
        let told = config::state_path("tray-noticed");
        if told.exists() {
            return;
        }
        let _ = crypto::write_atomic(&told, "1");
        let _ = self.win.tray_notice("SHIKISHA-TERM", &i18n::t("msg.tray.resident"));
    }

    fn take_events(&mut self, active_tab: Option<&Tab>) {
        use shikisha_shared::Ev;
        self.print_when_told();
        for ev in self.win.drain() {
            match ev {
                Ev::Resize { rows, cols, area, full, panes } => {
                    self.rows = rows;
                    self.cols = cols;
                    self.area = area;
                    self.full = full;
                    self.pane_geom = panes;
                    // Only to wake the loop, so a window dragged to a new size
                    // reaches the terminals on the next pass instead of after a
                    // sleep. The numbers themselves are read off `self` where
                    // the choice between the viewers is made (`terminal_size`).
                    self.pending.push_back((Event::Resize(cols, rows), false));
                }
                Ev::FocusPane { id } => self.mail.focus_panes.push(id),
                Ev::ClosePane { id } => self.mail.close_panes.push(id),
                Ev::CloseTab { tab, key, sure } => self.mail.close_tabs.push((tab, key, sure)),
                Ev::CloseTabBack => self.mail.close_tab_back = true,
                Ev::ReopenTab { id } => self.mail.reopen_tabs.push(id),
                Ev::PaneRatio { divider, ratio } => self.mail.pane_ratios.push((divider, ratio)),
                Ev::SplitPane { id, down } => self.mail.pane_splits.push((id, down)),
                Ev::RestartPane { id, keep } => self.mail.restart_panes.push((id, keep)),
                Ev::FontSize { px } => self.mail.font_size = Some(px),
                Ev::TabWidth { px } => self.mail.tab_width = Some(px),
                Ev::SideWidth { px } => self.mail.side_width = Some(px),
                Ev::SidePanel { tab, panel } => self.mail.side_panels.push((tab, panel)),
                Ev::JsError { msg } => {
                    shikisha_core::append_hook_log(&format!("Screen failure: {msg}"));
                }
                // The window was closed. If we don't shut down here, a process with
                // nowhere left to draw stays alive unseen, still holding the listening port.
                Ev::Closed => self.mail.closed = true,
                Ev::CloseRequested => self.mail.close_requested = true,
                Ev::CloseFront => self.mail.close_front = true,
                Ev::TrayOpen => self.mail.tray_open = true,
                Ev::Summon { what } => self.summon(&what),
                Ev::TrayQuit => self.mail.tray_quit = true,
                Ev::Terminate => self.mail.told_to_end = true,
                // The settings page's "close settings" button. Where the tab actually
                // gets torn down (caps, active) isn't touched here — that's left to the loop.
                Ev::CloseSettings => self.mail.close_settings = true,
                Ev::SettingsFull => self.mail.settings_full = true,
                Ev::OpenSettings { section, ret, folder, tabpos, tabname, tabkey, sheet } => {
                    self.mail.open_settings = Some(shikisha_core::mailbox::SettingsWanted {
                        section,
                        ret,
                        folder,
                        tabpos,
                        tabname,
                        tabkey,
                        sheet,
                    })
                }
                ev @ (Ev::VaultSearch { .. }
                | Ev::VaultOpen { .. }
                | Ev::VaultWhere { .. }
                | Ev::Convo { .. }
                | Ev::PastList { .. }
                | Ev::PastResume { .. }
                | Ev::SeekAsk { .. }
                | Ev::DownloadAct { .. }) => self.mail.queue_ui(ev),
                // What a page's browser said about a search and a download. The
                // browser's own reports, sorted where every browser's are
                ev @ (Ev::Seek { .. } | Ev::Download { .. }) => self.mail.page_report(ev),
                ev @ Ev::Branch { .. } => {
                    self.mail.branches.extend(shikisha_shared::BranchAsk::of(ev));
                }
                Ev::KeepEnv { from } => self.mail.keep_envs.push(from),
                Ev::BringLines { from, lines, paths } => self.mail.bring_lines.push((from, lines, paths)),
                Ev::Repair { folder, choose, branch, take } => {
                    self.mail.repairs.push((folder, choose, branch, take))
                }
                Ev::FolderColor { folder, color } => self.mail.folder_colors.push((folder, color)),
                Ev::Browse { path, open, make } => self.mail.browses.push((path, open, make)),
                Ev::FolderName { folder, name } => self.mail.folder_names.push((folder, name)),
                Ev::TabName { tab, name } => self.mail.tab_names.push((tab, name)),
                // A tab that was waiting for somewhere to work was given a folder
                Ev::TabFolder { tab, folder } => self.mail.tab_folders.push((tab, folder)),
                Ev::FolderClose { folder } => self.mail.folder_closes.push(folder),
                Ev::FolderReview {folder, ask} => self.mail.folder_reviews.push((folder, ask)),
                Ev::FolderDiscard { folder, unasked, review } => self.mail.folder_discards.push((folder, unasked, review)),
                Ev::FarPorts { folder } => self.mail.far_ports.push(folder),
                Ev::HostKey { machine, fingerprint, trust } => self.mail.host_keys.push((machine, fingerprint, trust)),
                Ev::FarPage { folder, port } => self.mail.far_pages.push((folder, port)),
                Ev::FarServe { folder } => self.mail.far_serves.push(folder),
                Ev::Login { folder, act } => self.mail.logins.push((folder, act)),
                Ev::Skill { ai, act } => self.mail.skills.push((ai, act)),
                Ev::AgentHooks { answer, seq } => self.mail.agent_hooks.push((answer, seq)),
                Ev::Orch { act, job, decision, choice } => self.mail.orch.push((act, job, decision, choice)),
                Ev::FolderHide { folder, hide } => self.mail.folder_hides.push((folder, hide)),
                Ev::FolderManage { desk, act, folders, reviews } => self.mail.folder_manage.push((desk, act, folders, reviews)),
                Ev::FolderMove { folder, to } => self.mail.folder_moves.push((folder, to)),
                Ev::RemoteCut => self.mail.remote_cut = true,
                Ev::Coach { step } => self.mail.coach_done = Some(step),
                Ev::Thanks { open } => self.mail.thanks = Some(open),
                Ev::KeepNotice => self.mail.keep_notice_done = true,
                Ev::Update { open } => self.mail.update_card = Some(open),
                Ev::Help => self.mail.help_site = true,
                Ev::InstallHelp { prog: None } => self.mail.install_help = true,
                Ev::InstallHelp { prog: Some(prog) } => self.mail.install_pages.push(prog),
                Ev::Setup { ai, yolo } => self.mail.setup = Some((ai, yolo)),
                Ev::SetupRefresh { step } => self.mail.setup_refresh = Some(step),
                Ev::AddProject { how, text, parent, ask, host, project, ai, account, private } => {
                    self.mail.add_projects.push(shikisha_core::mailbox::AddAsk { how, text, parent, ask, host, project, ai, account, private })
                }
                Ev::RemoteList { host, path, ask } => self.mail.remote_lists.push((host, path, ask)),
                Ev::AddHost { name, at, key, password, ask, bridge } => {
                    self.mail.add_hosts.push(shikisha_core::mailbox::HostAsk { name, at, key, password, ask, bridge })
                }
                Ev::Bridge { host, on } => self.mail.bridges.push((host, on)),
                Ev::Found { family, act } => self.mail.found.push((family, act)),
                Ev::Making { id, act } => self.mail.makings.push((id, act)),
                // A tool from the left bar. The window thread owns the screen
                // and the tool's window; nothing about it is the runtime's
                Ev::Snip { tool, delay } => {
                    let _ = self.win.snip(&tool, delay);
                }
                // The tool page's question. Answered on a thread of its own:
                // reading a picture is an AI started and waited for, and the
                // loop draws the terminal meanwhile
                Ev::SnipAsk { msg } => {
                    let reply = self.win.snip_replier();
                    std::thread::spawn(move || {
                        let v = serde_json::from_str::<serde_json::Value>(&msg).unwrap_or_default();
                        reply.answer(shikisha_core::snip::answer(&v).to_string());
                    });
                }
                Ev::LimitAck { tab } => self.mail.limit_acks.push(tab),
                Ev::StayAwake { mode } => self.mail.stay_awake = Some(mode),
                Ev::Select { tab } => self.mail.selects.push(tab),
                Ev::Reveal { tab, line } => {
                    self.mail.selects.push(tab);
                    self.mail.reveals.push((tab, line));
                }
                Ev::FolderView { folder } => self.mail.folder_views.push(folder),
                // A Lua quick-action was tapped. Remember its index; the loop looks
                // up the code and runs it (it has the hook engine and config).
                Ev::RunAction { path } => self.mail.run_actions.push(path),
                // 🗣 drive the shown page from words
                Ev::Words { on, goal, agree } => self.mail.words.push((on, goal, agree)),
                // The notice about a run that ended badly
                Ev::WhyStopped { ask } => self.mail.why_stopped.push(ask),
                Ev::SoundSettings => self.mail.sound_settings = true,
                Ev::OpenBoard { name } => self.mail.open_boards.push(name),
                // A message for the page in view to draw; the loop knows which
                Ev::PageToast { text, warn } => self.mail.page_toasts.push((text, warn)),
                // ✨ suggestion request; the loop owns the assistant AI call.
                Ev::Suggest { text } => self.mail.suggests.push(text),
                // 🔍 survey request; the loop types the probe and captures it.
                Ev::Survey => self.mail.surveys += 1,
                // 📼 / ▶ from the composer, and recorded steps from pages. All
                // resolved by the loop (it knows the shown browser and the engine).
                Ev::Record { on } => self.mail.record_arms.push(on),
                // 🎯: the same resolution as 📼 (the loop knows the shown page)
                Ev::Pick { on, touch } => self.mail.pick_arms.push((on, touch)),
                Ev::Picked { from: Some(child), item } => self.mail.picked.push((child, item)),
                Ev::PageNotice { from: Some(child), site, title, body } => self.mail.page_notices.push((child, site, title, body)),
                Ev::NoticeAsk { from: Some(child), site, ask } => self.mail.notice_asks.push((child, site, ask)),
                Ev::NoticeAnswer { site, allow } => self.mail.notice_answers.push((site, allow)),
                Ev::DialogAnswer { page, id, accept, text } => self.mail.dialog_answers.push((page, id, accept, text)),
                Ev::TrustAnswer { ai, id, yes } => self.mail.trust_answers.push((ai, id, yes)),
                Ev::Design { page, act, args } => self.mail.designs.push((page, act, args)),
                Ev::Console { page, act, args } => self.mail.console_asks.push((page, act, args)),
                Ev::DevTools { page } => self.mail.devtools.push(page),
                Ev::PageView { page, what } => self.mail.page_views.push((page, what)),
                Ev::ConsoleLine { from: Some(child), entry } => self.mail.console_lines.push((child, entry)),
                Ev::RunLua { code } => self.mail.run_luas.push(code),
                Ev::Git { panel, act, args } => self.mail.gits.push((panel, act, args)),
                Ev::GitAccount { panel, account } => self.mail.git_accounts.push((panel, account)),
                Ev::Files { panel, act, args } => self.mail.files.push((panel, act, args)),
                Ev::Adr { panel, act, args } => self.mail.adr.push((panel, act, args)),
                Ev::Notes { act, args } => self.mail.notes.push((act, args)),
                Ev::PagePdf { page } => self.mail.page_pdfs.push(page),
                // Where the PDF goes is asked on a thread: the dialog holds
                // whoever asks until it is answered, and this loop draws the
                // terminals. The page is printed once the answer is back here,
                // where the window can be asked
                Ev::Print { name, folder } => {
                    let (tx, rx) = std::sync::mpsc::channel();
                    let title = shikisha_core::i18n::t("md.pdf.save_title");
                    std::thread::spawn(move || {
                        use shikisha_shared::FilePicker as _;
                        let start = Some(std::path::PathBuf::from(&folder)).filter(|p| !folder.is_empty() && p.is_dir());
                        let _ = tx.send(picker::DesktopPicker.save(&title, start.as_deref(), &name, ("PDF", "pdf")));
                    });
                    self.printing = Some(rx);
                }
                Ev::Issues { act, args } => self.mail.issues.push((act, args)),
                Ev::OpenIssues => self.mail.open_issues = true,
                Ev::EditOpen { panel, path, diff } => self.mail.edits.push((panel, path, diff)),
                Ev::LinkPress { tab, target, kind, act, ask } => {
                    self.mail.link_presses.push(shikisha_core::mailbox::LinkPress { tab, target, kind, act, ask })
                }
                Ev::Sftp { panel, act, args } => self.mail.sftps.push((panel, act, args)),
                Ev::Recorded {
                    from: Some(child),
                    act,
                    sel,
                    value,
                    xpath,
                    hint,
                } => self.mail.recorded.push(RecordedStep { child, act, sel, value, xpath, hint }),
                // Composer input while viewing a browser tab. Stash it; the loop
                // injects it into the shown browser via caps.browser_inject — the
                // same call the phone's relay makes, not a desktop-only path.
                Ev::Inject { input, .. } => self.mail.injects.push(input),
                // A file attached in the desktop composer. Save it beside the
                // active tab (the folder its AI runs in) and hand the path back to
                // the page. Same saver the phone's /api/attach route uses.
                Ev::Attach { id, name, data } => {
                    let cwd = active_tab.map(tab_cwd_abs).unwrap_or_default();
                    // A tab on another machine gets the file there, in its
                    // folder there: the AI reading it runs on that machine
                    let far = active_tab.and_then(shikisha_core::runtime::tab_far);
                    let result = shikisha_core::remote::attach_save_at(
                        &cwd,
                        far.as_ref().map(|(m, at)| (m, at.as_str())),
                        &name,
                        &data,
                    );
                    let _ = self
                        .win
                        .eval(&format!("window.__attachDone({id}, {result});"));
                }
                // The top bar was pressed. The destination is "whatever page is currently
                // showing", so the loop decides (only one bar is ever displayed).
                Ev::Go { go } => self.mail.gos.push(go),
                Ev::Scroll { by, row, col } => self.mail.scrolls.push((by, row, col)),
                Ev::Say { uid, text, .. } => self.mail.says.push((uid, text, shikisha_core::convo::Device::Window)),
                Ev::Quick { id, tab } => self.mail.quicks.push((id, tab, shikisha_core::convo::Device::Window)),
                Ev::Covered { on } => self.mail.covered = Some(on),
                Ev::Ideas { act, args } => self.mail.ideas.push((act, args)),
                Ev::Where {
                    from: Some(name),
                    url,
                    can_back,
                    can_forward,
                } => self.mail.wheres.push((name, url, can_back, can_forward)),
                // The bar on a placed page was pressed = a human finished their turn.
                // Who pressed it can only be told from the name attached to the report.
                Ev::Button { from: Some(name) } => self.mail.presses.push(name),
                // A placed page took the keyboard. Only pages placed in the
                // window report this; the shell's own presses already say
                // which pane they landed on
                Ev::Touched { from: Some(name) } => self.mail.touches.push(name),
                Ev::Touched { from: None } => {}
                // A tab was asked for from a pane with nothing in it. Note
                // which pane asked, then go on to open the form exactly as the
                // tab bar's + does -- one door, so the two cannot drift
                Ev::AddTab { pane, folder } => {
                    self.mail.add_tab_pane = pane.or(self.mail.add_tab_pane);
                    // A folder was named: the form has to be told, so remember
                    // it for the door below. Otherwise this is the tab bar's +,
                    // which goes through the same key the keyboard uses -- one
                    // door, so the two cannot drift
                    if let Some(f) = folder {
                        self.mail.add_tab_folder = Some(f);
                    }
                    for e in keys_for(&shikisha_shared::Ev::AddTab {
                        pane: None,
                        folder: None,
                    }) {
                        self.pending.push_back((e, false));
                    }
                }
                // The pen a placed page drew for itself was pressed
                Ev::Compose { .. } => {
                    let _ = self.win.eval("window.__composer && window.__composer();");
                }
                // The window's page says whether that pen should be showing
                Ev::Pen { on } => self.mail.pen = Some(on),
                // Our own page says it is up. It comes back blank — a reload
                // after an update, a first paint — and everything we send is
                // "what changed since last time", so unless the record of what
                // it already has is torn up here, the board stays empty until
                // something happens to move every part of it.
                Ev::Ready { from: None, .. } => {
                    self.page_up = true;
                    self.last = None;
                    self.last_bare = None;
                    self.drawn_gen += 1;
                    self.last_screen_rows.clear();
                    self.last_screen_key = None;
                    self.last_cursor = None;
                    self.last_layout.clear();
                    self.last_pane_screens.clear();
                }
                // A placed page finished loading (fires on every navigation)
                Ev::Ready {
                    from: Some(name),
                    url,
                    complete,
                } => self.mail.loads.push((name, url, complete)),
                // A browser started/finished loading. Conversion to the id happens on
                // the loop side — doing it here as a display name would make WinSurface
                // need to know about caps.
                Ev::Loading {
                    from: Some(name),
                    busy,
                } => self.mail.loading.push((name, busy)),
                // Treat the clipboard the same way the terminal side does
                Ev::Copy { text } => {
                    if let Ok(mut c) = arboard::Clipboard::new() {
                        let _ = c.set_text(text);
                    }
                }
                Ev::Paste => {
                    if let Some(t) = active_tab {
                        let _ = shikisha_core::paste::clipboard_into(t);
                    }
                }
                // A relay frame. Decode the base64 into a byte buffer and stash it;
                // the loop delivers it to phones.
                Ev::Frame { data, .. } => {
                    use base64::Engine as _;
                    if let Ok(bytes) =
                        base64::engine::general_purpose::STANDARD.decode(data.as_bytes())
                    {
                        self.mail.frames.push(bytes);
                    }
                }
                // Everything else can be converted into keystrokes. `keys_for` is the
                // single place that knows how.
                other => {
                    for e in keys_for(&other) {
                        self.pending.push_back((e, false));
                    }
                }
            }
        }
    }
}

/// The port the window's own page is served on, worked out from where this
/// copy of the program lives: the same install asks for the same port on every
/// start, and two installs on one machine (a test copy beside the one in use)
/// ask for different ones rather than taking turns with one. In the range no
/// service registers, so nothing else expects to find it free
fn shell_port(root: &std::path::Path) -> u16 {
    let mut h: u32 = 2166136261;
    for b in root.to_string_lossy().to_lowercase().bytes() {
        h = (h ^ b as u32).wrapping_mul(16777619);
    }
    49152 + (h % 16384) as u16
}

/// Opens our own window and runs the same loop on top of it
fn run_in_window() -> Result<()> {
    // Serve the shell page. file:// breaks wry's IPC, so serve it over local HTTP instead.
    //
    // On the same port every time when it can be had. What the page keeps for
    // itself -- how the list is grouped, how big the git panes are -- lives in
    // the browser's storage, and that storage belongs to an origin, port
    // included: served from a port picked afresh on every start, the window
    // forgot all of it every time it opened. Any free port is still better
    // than no window
    let server = tiny_http::Server::http(("127.0.0.1", shell_port(&config::root_dir())))
        .or_else(|_| tiny_http::Server::http("127.0.0.1:0"))
        .map_err(|e| {
            anyhow::anyhow!(shikisha_core::i18n::tp(
                "err.main.local_server",
                &[("e", &e.to_string())]
            ))
        })?;
    let port = server
        .server_addr()
        .to_ip()
        .ok_or_else(|| anyhow::anyhow!(shikisha_core::i18n::t("err.main.no_port")))?
        .port();
    let page = shell::page();
    std::thread::spawn(move || {
        for req in server.incoming_requests() {
            // The shell page and the pictures it names. The QR image rides
            // along inside the state, so there's no separate route for it
            // (works even when the window and the phone get served from
            // different origins).
            //
            // The pictures are here because the page asks for them wherever it
            // is served, and a page whose <link> answers with HTML is a page
            // that lies about itself. It is the same drawing the phone gets.
            let path = req.url().split('?').next().unwrap_or("/").to_string();
            // The editor's library, carried inside this program. Asked for only
            // when somebody opens a file, and answered from the same bytes the
            // phone is answered from
            if let Some((bytes, kind)) = shikisha_core::ace::carried(&path) {
                let r = tiny_http::Response::from_data(bytes)
                    .with_header(tiny_http::Header::from_bytes(&b"Content-Type"[..], kind.as_bytes()).expect("header"))
                    // It only changes when this program does
                    .with_header(
                        tiny_http::Header::from_bytes(
                            &b"Cache-Control"[..],
                            &b"public, max-age=86400"[..],
                        )
                        .expect("header"),
                    );
                let _ = req.respond(r);
                continue;
            }
            // The tools that start from a picture: the page, and the picture
            // itself, by the number it was kept under. Nothing but this
            // machine's own window asks this server for anything
            if path == "/snip" {
                let r = tiny_http::Response::from_string(shikisha_core::snip::page()).with_header(
                    tiny_http::Header::from_bytes(&b"Content-Type"[..], &b"text/html; charset=utf-8"[..])
                        .expect("header"),
                );
                let _ = req.respond(r);
                continue;
            }
            if path == "/snip/frame.bmp" {
                let n = req
                    .url()
                    .split_once("n=")
                    .and_then(|(_, v)| v.split('&').next())
                    .and_then(|v| v.parse::<u64>().ok())
                    .unwrap_or(0);
                let r = match snip::frame(n) {
                    Some(bytes) => tiny_http::Response::from_data((*bytes).clone())
                        .with_header(
                            tiny_http::Header::from_bytes(&b"Content-Type"[..], &b"image/bmp"[..]).expect("header"),
                        )
                        // Somebody's screen: never kept anywhere a later visit could find it
                        .with_header(
                            tiny_http::Header::from_bytes(&b"Cache-Control"[..], &b"no-store"[..]).expect("header"),
                        ),
                    None => tiny_http::Response::from_data(Vec::new()).with_status_code(404),
                };
                let _ = req.respond(r);
                continue;
            }
            if let Some(bytes) = pwa::icon(&path) {
                let r = tiny_http::Response::from_data(bytes).with_header(
                    tiny_http::Header::from_bytes(&b"Content-Type"[..], &b"image/png"[..])
                        .expect("header"),
                );
                let _ = req.respond(r);
                continue;
            }
            let r = tiny_http::Response::from_string(page.clone()).with_header(
                tiny_http::Header::from_bytes(
                    &b"Content-Type"[..],
                    &b"text/html; charset=utf-8"[..],
                )
                .expect("header"),
            );
            let _ = req.respond(r);
        }
    });

    // Ask before opening the first window, not through its failure. Without the
    // runtime the window thread dies at once and says so only to the log, while
    // this side waits out its twenty second timeout -- so the machine that
    // cannot run this program at all spends twenty seconds looking like one
    // that is merely slow, and then closes without a word.
    if browser::runtime_version().is_none() {
        // Said here rather than returned, because this is the one failure whose
        // answer is known: the generic path can only repeat an error, and this
        // one can hand over the page that fixes it.
        #[cfg(windows)]
        say_fatally_with_page(
            &shikisha_core::i18n::t("err.webview2.missing"),
            "https://developer.microsoft.com/microsoft-edge/webview2/",
        );
        // A Mac's Chromium comes inside the .app: without it, the copy is not
        // whole, and a whole one is where the program is handed out
        #[cfg(target_os = "macos")]
        say_fatally_with_page(
            &shikisha_core::i18n::t("err.cef.missing"),
            "https://github.com/styleio/ShikishaTerm/releases/latest",
        );
        #[cfg(not(any(windows, target_os = "macos")))]
        say_fatally(&shikisha_core::i18n::t("err.window.none"));
        std::process::exit(1);
    }
    // The window takes this thread, the program's first; the tabs and
    // everything that drives them run beside it (see `Browser::host`)
    browser::Browser::host(&format!("http://127.0.0.1:{port}/"), "SHIKISHA-TERM", true, move |opened| {
        let win = std::rc::Rc::new(opened);
        let mut surface = WinSurface {
            mail: Default::default(),
            win,
            rows: 40,
            cols: 120,
            phone: None,
            last: None,
            last_bare: None,
            drawn_gen: 0,
            last_screen_rows: Vec::new(),
            last_screen_key: None,
            last_cursor: None,
            area: (0, 0, 0, 0),
            pane_geom: Vec::new(),
            phone_panes: Vec::new(),
            full: (0, 0, 0, 0),
            last_layout: String::new(),
            last_pane_screens: std::collections::HashMap::new(),
            pending: std::collections::VecDeque::new(),
            polled_afar: false,
            hidden: false,
            hotkeys: None,
            page_up: false,
            summoned: None,
            printing: None,
        };
        // The keys that work from any program. The scissors' own key frames first
        // and chooses after; a tool's key opens that tool; the rest open something
        // on the board, which comes to the front for it
        // A notification clicked brings the window forward from wherever the
        // click is heard (a Mac's are heard on a thread of the system's)
        #[cfg(target_os = "macos")]
        {
            let raiser = surface.win.raiser();
            macnote::raise_by(move || raiser.raise());
        }
        let opener = surface.win.snip_opener();
        surface.hotkeys = hotkeys::Hotkeys::start(surface.win.keys_registrar(), move |action| {
            if shikisha_core::hotkeys::ON_THE_BOARD.contains(&action) {
                opener.summon(action);
            } else {
                opener.open(if action == "snip" { "" } else { action });
            }
        });
        // What the run before this one left behind, looked at before this one
        // claims the mark. Asking the machine *why* is slow, so it happens on a
        // thread of its own and the answer catches up with the window
        let left = shikisha_core::lastexit::left_behind();
        // ...and how the AI tabs come back because of it, decided before any
        // of them is launched
        shikisha_core::lastexit::decide_pace(left.as_ref());
        if let Some(mark) = left {
            shikisha_core::append_hook_log(&format!(
                "the run before this one (pid {}) did not close properly",
                mark.pid
            ));
            std::thread::spawn(move || {
                let ended = lastexit::why(&mark);
                shikisha_core::lastexit::remember(mark, ended);
            });
        }
        shikisha_core::lastexit::mark_running();
        // A version on trial after an update passes once it has run a while
        std::thread::spawn(|| {
            std::thread::sleep(update::TRIAL_LASTS);
            update::trial_passed();
            // ...and a run that has gone on a while is not one that stopped
            // soon after starting, however it ends
            std::thread::sleep(shikisha_core::lastexit::SETTLES_AFTER.saturating_sub(update::TRIAL_LASTS));
            shikisha_core::lastexit::mark_settled();
        });
        let out = run(&mut surface);
        // Only a run that got here finished. Anything else -- a crash, a power
        // cut, being killed -- leaves the mark for the next start. Being asked
        // to end (SIGTERM on a Mac) ends as Quit does, and gets here
        // (browser/frame.rs, end_when_told)
        shikisha_core::lastexit::mark_closed();
        // ...and a version on trial that was closed properly worked
        update::trial_passed();
        out
    })
}

/// Decide the display language (config, then OS; falls back to English if
/// untranslated). Done again wherever something has to be said before the
/// usual place for it: it only reads
fn speak_the_persons_language() {
    i18n::init(
        config::load().and_then(|c| c.language).as_deref(),
        // The exe's own folder first: the translations ship with the program and
        // are only ever read, so they stay where it was installed. Installed from
        // the Store, the config folder is somewhere else entirely -- looking only
        // there would find no ja.json and quietly fall back to English, on a
        // Japanese machine, with nothing to say it had happened.
        &[
            config::shipped_dir(),
            config_file_dir(),
            std::path::PathBuf::from("."),
        ],
    );
}

/// What a newly split pane should show.
///
/// The next surface that isn't already on screen, counting on from the one
/// being split — so splitting twice walks down the tab bar instead of asking
/// the same question twice. With nothing spare it falls back to the dashboard,
/// which is never wrong and never a duplicate.
use shikisha_core::agenthook::report_of as hook_report;
#[cfg(test)]
use shikisha_core::agenthook::Report;

/// Carry one hook event from an AI CLI back to the app.
///
/// Runs as a short-lived child of the agent. Reads the agent's JSON from stdin,
/// takes the one thing worth keeping, and hands it over the API pipe. Failure is
/// never reported to the agent — a hook that fails loudly would break the very
/// conversation it exists to preserve — so problems go to the log instead.
fn hook_mode(kind: String) -> Result<()> {
    use std::io::Read as _;
    // Claude Code runs its background jobs under one shared process, which
    // keeps the environment of whichever tab happened to start it -- that
    // tab's key included. A job's hooks would report into that tab as if its
    // AI had said them: working, done, a new conversation. Only a job has
    // this variable, and a job is no tab's conversation
    if std::env::var_os("CLAUDE_JOB_DIR").is_some_and(|d| !d.is_empty()) {
        return Ok(());
    }
    let mut body = String::new();
    let read = std::io::stdin().read_to_string(&mut body);
    let v: serde_json::Value = serde_json::from_str(&body).unwrap_or_default();
    if kind == shikisha_core::agenthook::LINE_ARG {
        line_hook(&v);
        return Ok(());
    }
    if kind == shikisha_core::agenthook::NOTICE_ARG {
        notice_hook(&v);
        return Ok(());
    }
    // Stamped where it was said, not where it lands. Hooks are separate
    // processes told not to block, so two of them race and the loser of the
    // race is not the loser of the argument
    let sent = hooks::epoch_ms() as i64;

    let report = hook_report(&kind, &v);
    // Which conversation says it, with everything it says: a conversation
    // an AI ran inside the tab (`claude -p`, `codex exec`) reports through
    // the same hooks, and the app drops what is not the tab's own
    let from: serde_json::Value = report.from.clone().map_or(serde_json::Value::Null, Into::into);
    let mut calls: Vec<(&str, Vec<serde_json::Value>)> = Vec::new();
    if let Some(id) = report.id {
        calls.push(("set_session", vec![id.into(), report.fresh.into(), report.started.into()]));
    }
    // What runs beside the conversation goes first: an end of turn that says
    // "done" and "a helper is still running" in one breath must never be read
    // as done for the moment in between
    if let Some(running) = report.running {
        calls.push(("set_running", vec![running.helpers.into(), running.other.into(), from.clone()]));
    }
    if let Some((id, up)) = report.helper {
        calls.push(("set_helper", vec![id.into(), up.into(), from.clone()]));
    }
    // What a person asked goes before the turn it begins: heard while the
    // tab is still at rest, it says which conversation the tab runs
    // (`Tab::asked_in`), and once the turn is under way a conversation the
    // tab had not written down would no longer be heard as its own
    if let Some(prompt) = report.prompt {
        calls.push(("report_prompt", vec![prompt.into(), from.clone(), sent.into()]));
    }
    if let Some(state) = report.state {
        calls.push(("set_state", vec![state.into(), sent.into(), from.clone()]));
    }
    if let Some((call, count)) = report.asked {
        calls.push(("report_asked", vec![call.into(), count.into(), from, sent.into()]));
    }
    if calls.is_empty() {
        // A hook that quietly does nothing is the worst way for this to fail —
        // the conversation is lost at the next restart and nobody finds out
        // until then. Say what arrived, in enough detail to tell "the CLI sent
        // nothing" from "the CLI sent something we didn't recognise"
        append_hook_log(&format!(
            "hook {kind}: nothing to report — stdin {read:?}, {} bytes, {} fields",
            body.len(),
            v.as_object().map(|o| o.len()).unwrap_or(0)
        ));
        return Ok(());
    }
    // The same CLI is also used on its own, outside this app, and then there
    // is no app to report to. That is not a failure and must not be written
    // down as one: it would be a line in a log file for every turn of every
    // conversation anyone ever has
    if std::env::var(api::ENV_PIPE).is_err() {
        return Ok(());
    }
    let mut client = match api::ApiClient::from_env() {
        Ok(c) => c,
        Err(e) => {
            append_hook_log(&format!("hook {kind} could not report: {e}"));
            return Ok(());
        }
    };
    for (method, params) in calls {
        match client.call(method, params) {
            Ok(answer) if answer["ok"] == serde_json::json!(true) => {}
            Ok(answer) => append_hook_log(&format!("hook {kind} refused: {answer}")),
            Err(e) => append_hook_log(&format!("hook {kind} could not report: {e}")),
        }
    }
    Ok(())
}

/// The start of a turn: what this app changed under the tab since it last
/// looked, printed as context for the turn (`shikisha_core::notice`). The
/// same CLI run outside this app has no app to ask, and is told nothing
fn notice_hook(v: &serde_json::Value) {
    let event = v.get("hook_event_name").and_then(|e| e.as_str()).unwrap_or("UserPromptSubmit");
    if std::env::var(api::ENV_PIPE).is_err() {
        return println!("{}", shikisha_core::notice::hook_output(event, None));
    }
    shikisha_core::notice::ask_and_print(event);
}

/// The end of a turn, for a tab that may owe the chat a line: the one hook
/// that answers back. The app is asked what to do (`confer_stop`, with what
/// the tab said last), and its answer is printed the way the CLI reads one:
/// `{"decision":"block","reason":...}` to hold the end back and tell the tab
/// why, `{}` to let it end.
///
/// Anything that goes wrong lets the turn end. A hook that failed must not be
/// the reason an AI cannot stop, and a CLI that is told nothing it can read
/// (Codex wants JSON on every exit 0) complains in the person's terminal
fn line_hook(v: &serde_json::Value) {
    let go = || println!("{{}}");
    if std::env::var(api::ENV_PIPE).is_err() {
        return go();
    }
    // A side thread's end is not the tab's: its answer is no line of the tab's
    if shikisha_core::agenthook::of_a_side_thread(v) {
        return go();
    }
    let said = v.get("last_assistant_message").and_then(|m| m.as_str()).unwrap_or_default().to_string();
    // Which conversation ended: one an AI ran inside the tab ends with the
    // tab's surroundings too, and its answer is not the tab's line
    let from: serde_json::Value = shikisha_core::agenthook::conversation_of(v).map_or(serde_json::Value::Null, Into::into);
    let list = shikisha_core::agenthook::list_for_reply(v);
    // Asked on a thread and waited for a little less than the CLI waits for
    // this hook (10 s): an app that stopped answering must still leave the
    // hook time to say "go on" itself
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let answer = api::ApiClient::from_env().and_then(|mut c| c.call("confer_stop", vec![said.into(), from, list]));
        let _ = tx.send(answer);
    });
    let answer = match rx.recv_timeout(std::time::Duration::from_secs(8)) {
        Ok(a) => a,
        Err(_) => {
            append_hook_log("hook line: the app did not answer in time; the turn ends");
            return go();
        }
    };
    match answer {
        Ok(answer) if answer["ok"] == serde_json::json!(true) => match answer["result"]["hold"].as_str() {
            Some(reason) if !reason.trim().is_empty() => {
                println!("{}", serde_json::json!({"decision": "block", "reason": reason}));
            }
            _ => go(),
        },
        Ok(answer) => {
            append_hook_log(&format!("hook line refused: {answer}"));
            go()
        }
        Err(e) => {
            append_hook_log(&format!("hook line could not ask: {e}"));
            go()
        }
    }
}

#[cfg(test)]
mod hook_report_tests {
    use super::*;

    fn claude(event: &str) -> serde_json::Value {
        serde_json::json!({
            "session_id": "abc123",
            "transcript_path": "/home/u/.claude/projects/x/abc123.jsonl",
            "cwd": "/home/u/project",
            "hook_event_name": event,
        })
    }

    #[test]
    fn the_conversation_is_taken_from_the_event_that_carries_it() {
        assert_eq!(
            hook_report("session", &claude("SessionStart")),
            Report { id: Some("abc123".into()), from: Some("abc123".into()), ..Default::default() }
        );
    }

    #[test]
    fn a_state_event_says_the_state_and_nothing_else() {
        assert_eq!(
            hook_report("state:BUSY", &claude("UserPromptSubmit")),
            Report { id: None, state: Some("BUSY".into()), prompt: None, from: Some("abc123".into()), ..Default::default() }
        );
    }

    /// The request a person sent comes along with the event that says one was
    /// sent -- the one road that also sees what was typed straight into the
    /// terminal. A subagent's prompt is its parent talking, and is left out
    #[test]
    fn the_request_rides_along_with_the_event_that_carries_it() {
        let mut sent = claude("UserPromptSubmit");
        sent["prompt"] = serde_json::json!("  make the sidebar remember what was folded  ");
        assert_eq!(
            hook_report("state:BUSY", &sent),
            Report { id: None, state: Some("BUSY".into()), prompt: Some("make the sidebar remember what was folded".into()), from: Some("abc123".into()), ..Default::default() }
        );
        sent["agent_id"] = serde_json::json!("agent_42");
        assert_eq!(hook_report("state:BUSY", &sent).prompt, None, "a subagent's prompt was taken for a person's");
    }

    /// A subagent's events arrive under the parent's session id. Its "finished"
    /// is not the turn finishing — believing it puts a tab back to rest, fires
    /// on_done, and hands the ball on in the middle of the work.
    #[test]
    fn a_subagent_cannot_end_the_turn_but_can_still_ask() {
        let mut done = claude("Stop");
        done["agent_id"] = serde_json::json!("agent_42");
        assert_eq!(hook_report("state:DONE", &done).state, None, "a subagent finishing is not the main one finishing");

        let mut ask = claude("PermissionRequest");
        ask["agent_id"] = serde_json::json!("agent_42");
        ask["tool_name"] = serde_json::json!("Bash");
        assert_eq!(
            hook_report("state:QUESTION", &ask).state,
            Some("QUESTION".into()),
            "whoever put up the dialog, the person has to answer it"
        );
    }

    /// Codex spells the conversation the same way; the ones that don't are
    /// covered by reading every spelling anyone is known to use
    #[test]
    fn another_clis_spelling_of_the_same_fact_is_read_too() {
        let v = serde_json::json!({ "conversationId": "b5f6c1c2", "hook_event_name": "SessionStart" });
        assert_eq!(hook_report("session", &v).id.as_deref(), Some("b5f6c1c2"));
    }

    #[test]
    fn an_event_with_nothing_in_it_reports_nothing() {
        let v = serde_json::json!({});
        assert_eq!(hook_report("session", &v), Report::default());
    }
}

/// What decides whether a tab's picture differs from the one already on screen.
///
/// Every way the contents can move shows up in one of these: bytes arriving
/// from the program (counted by every path that writes to a screen, the app's
/// own notes included), a resize, scrolling back, and which tab is in front.
/// Asking is a mutex and five loads; rendering the grid to compare it against
/// the last one is a millisecond, sixty times a second, for an answer that is
/// almost always "nothing moved".
#[derive(Clone, Copy, PartialEq, Eq)]
struct ScreenKey {
    session: usize,
    bytes: u64,
    rows: u16,
    cols: u16,
    scrollback: usize,
}

fn screen_key(session: usize, t: &Tab) -> ScreenKey {
    let p = t.parser.lock().unwrap_or_else(|e| e.into_inner());
    let s = p.screen();
    let (rows, cols) = s.size();
    ScreenKey { session, bytes: t.output_count(), rows, cols, scrollback: s.scrollback() }
}


impl WinSurface {
    fn size(&self) -> Result<Size> {
        Ok(Size { width: self.cols, height: self.rows })
    }

    /// Waits for the next operation. Intents from the window arrive already
    /// converted into key operations the loop knows about.
    fn poll(&mut self, timeout: Duration, active_tab: Option<&Tab>) -> Result<Option<Event>> {
        self.take_events(active_tab);
        if self.mail.closed {
            return Ok(None);
        }
        if let Some((e, afar)) = self.pending.pop_front() {
            self.polled_afar = afar;
            return Ok(Some(e));
        }
        std::thread::sleep(timeout);
        Ok(None)
    }

    /// Where browsers get placed. Placing them inside the window lets the OS handle
    /// position and stacking order for us.
    fn host(&self) -> Option<shikisha_shared::Seat> {
        Some((std::rc::Rc::clone(&self.win) as std::rc::Rc<dyn shikisha_shared::BrowserHost>, self.area))
    }

    /// The master password lock on this window: the board's prompt with no
    /// way to put it away, only to quit. Shown again with another note after
    /// a wrong password
    fn lock_show(&mut self, title: &str, note: &str) {
        let _ = self.win.eval(&format!(
            "return window.__password({},{},true);",
            serde_json::to_string(title).unwrap_or_default(),
            serde_json::to_string(note).unwrap_or_default()
        ));
    }

    fn lock_poll(&mut self, wait: Duration) -> shikisha_core::host::LockAnswer {
        use shikisha_core::host::LockAnswer;
        match self.win.poll_password(wait) {
            Ok(browser::Typed::Answer(Some(text))) => LockAnswer::Password(text),
            // The prompt's quit, the window's ✕ and the tray's Quit
            Ok(browser::Typed::Answer(None) | browser::Typed::Quit) | Err(_) => LockAnswer::Quit,
            Ok(browser::Typed::Nothing) => LockAnswer::Nothing,
        }
    }

    fn lock_hide(&mut self) {
        let _ = self.win.eval("return window.__passwordDone && window.__passwordDone();");
    }

    /// Asks for a password. Not shown on the phone (the page side doesn't show it there either).
    fn ask_password(&mut self, title: &str, note: &str) -> Result<Option<String>> {
        let _ = self.win.eval(&format!(
            "return window.__password({},{});",
            serde_json::to_string(title).unwrap_or_default(),
            serde_json::to_string(note).unwrap_or_default()
        ));
        // Wait until the human finishes typing. No reason to rush them.
        self.win.wait_password(Duration::from_secs(600))
    }

    /// Hand the page the terminal's contents, saying as little as will do.
    ///
    /// A screen almost never changes all over: an AI at work redraws its
    /// spinner, a build prints a line. Rewriting the whole grid for that makes
    /// the browser throw away and rebuild every element on it — and the next
    /// keystroke in the composer has to wait behind that layout, which is what
    /// made typing to a thinking AI feel like wading through mud. So the rows
    /// that moved are sent on their own, and the whole grid only when the
    /// screen changed shape, or when most of it moved anyway (one parse beats
    /// dozens of separate repairs).
    fn send_screen(&mut self, rows: Vec<String>) {
        match screen_push(&self.last_screen_rows, &rows) {
            ScreenPush::Nothing => return,
            ScreenPush::Rows(moved) => {
                let list: Vec<(usize, &str)> =
                    moved.iter().map(|&i| (i, rows[i].as_str())).collect();
                let _ = self.win.eval(&format!(
                    "return window.__rows({});",
                    serde_json::to_string(&list).unwrap_or_default()
                ));
            }
            ScreenPush::Whole => {
                // The screen was redrawn whole (new shape, or a switched tab),
                // so re-place the cursor once even if its row/col is the same.
                self.last_cursor = None;
                let _ = self.win.eval(&format!(
                    "return window.__screen({});",
                    serde_json::to_string(&rows.join("\n")).unwrap_or_default()
                ));
            }
        }
        self.last_screen_rows = rows;
    }

    fn draw(&mut self, tabs: &[Tab], ui: &Ui, flash: Option<&str>) -> Result<()> {
        {
            {
                let w = &mut *self;
                let state = ui_state_of(tabs, ui, flash);
                // Only the bars and costs moved: those, and not the whole state.
                // The page draws the rest from what it already has
                let bare = (w.last.as_ref() != Some(&state)).then(|| state.without_pulse());
                if let (Some(last), Some(bare)) = (w.last.as_ref(), bare.as_ref())
                    && w.last_bare.as_ref() == Some(bare)
                {
                    let pulse = state.pulse_since(last);
                    let _ = w.win.eval(&format!(
                        "return window.__pulse && window.__pulse({});",
                        serde_json::to_string(&pulse).unwrap_or_default()
                    ));
                    w.last = Some(state);
                    w.drawn_gen += 1;
                } else if w.last.as_ref() != Some(&state) {
                    let json = serde_json::to_string(&state).unwrap_or_default();
                    if w.last.is_none() {
                        shikisha_core::append_hook_log(&format!(
                            "Sending state: {} tabs, desk \"{}\", {} chars",
                            state.tabs.len(),
                            state.desk,
                            json.len()
                        ));
                    }
                    let _ = w.win.eval(&format!(
                        "return window.__state({});",
                        serde_json::to_string(&json).unwrap_or_default()
                    ));
                    w.last = Some(state);
                    w.last_bare = bare;
                    w.drawn_gen += 1;
                }
                // Opened only once the page has what it draws from: a page
                // that has just come back gets its state in the lines above
                if w.page_up
                    && let Some(js) = w.summoned.take()
                {
                    let _ = w.win.eval(&js);
                }
                // The division of the content area went with the state
                // above: it is part of it (`view::PanesState`). What is left
                // here is the bookkeeping that went with sending it -- the
                // read-only copies below are kept per pane, and a pane that is
                // gone, or has just taken the focus, must not be remembered as
                // already sent
                let lay = panes_json(&ui.layout);
                if w.last_layout != lay {
                    w.last_layout = lay;
                    let live: std::collections::HashSet<_> =
                        ui.layout.leaves().into_iter().map(|(id, _)| id).collect();
                    w.last_pane_screens.retain(|id, _| live.contains(id));
                    // The page empties the focused pane's read-only copy -- the
                    // full renderer draws over that rectangle instead. Forget
                    // what was last sent there, or the pane would stay empty
                    // after focus moved on: the copy it wants back is the one
                    // already recorded as sent, so nothing would be judged to
                    // have changed and nothing would be sent. The pane you had
                    // just left was the one that went blank
                    w.last_pane_screens.remove(&ui.layout.focus());
                }
                // Every pane that isn't focused gets a read-only view of its
                // terminal. A browser pane needs nothing here — the page placed
                // in the window covers that rectangle itself.
                for (id, surface) in ui.layout.leaves() {
                    if id == ui.layout.focus() {
                        continue;
                    }
                    let seat = session_at(&ui.surfaces, surface);
                    let Some((i, t)) = seat.and_then(|i| tabs.get(i).map(|t| (i, t))) else {
                        continue;
                    };
                    // A pane nobody is looking at changes as often as one they
                    // are, so it gets the same guard: build the picture only
                    // once something it is made of has moved
                    let key = screen_key(i, t);
                    if w.last_pane_screens.get(&id).map(|(k, _)| *k) == Some(key) {
                        continue;
                    }
                    let html = {
                        let p = t.parser.lock().unwrap_or_else(|e| e.into_inner());
                        shikisha_core::shell::screen_html(p.screen())
                    };
                    if w.last_pane_screens.get(&id).map(|(_, h)| h.as_str()) != Some(html.as_str()) {
                        let _ = w.win.eval(&format!(
                            "return window.__panescreen({},{});",
                            id,
                            serde_json::to_string(&html).unwrap_or_default()
                        ));
                    }
                    w.last_pane_screens.insert(id, (key, html));
                }
                // Only send the terminal contents for the tab currently being
                // viewed, and only once something it is made of has moved
                let seat = session_at(&ui.surfaces, ui.active);
                if let Some((i, t)) = seat.and_then(|i| tabs.get(i).map(|t| (i, t))) {
                    let key = screen_key(i, t);
                    if w.last_screen_key != Some(key) {
                        w.last_screen_key = Some(key);
                        let (rows, cursor) = {
                            let p = t.parser.lock().unwrap_or_else(|e| e.into_inner());
                            let s = p.screen();
                            let (r, c) = s.cursor_position();
                            (shikisha_core::shell::screen_rows(s), (r, c, !s.hide_cursor()))
                        };
                        w.send_screen(rows);
                        // Placing the cursor forces a layout recompute in the
                        // page, so only do it when the cursor actually moved —
                        // not 60x a second onto an unchanged position.
                        if w.last_cursor != Some(cursor) {
                            w.last_cursor = Some(cursor);
                            let (r, c, on) = cursor;
                            let _ = w
                                .win
                                .eval(&format!("return window.__cursor({r},{c},{on});"));
                        }
                    }
                }
                Ok(())
            }
        }
    }
}

fn open_browser(url: &str) {
    shikisha_core::webui::open_external(url);
}

/// Whether the window in front of the person is one of this program's
#[cfg(windows)]
fn window_in_front() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_null() {
        return false;
    }
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    pid == std::process::id()
}

/// Elsewhere the keys that ask this come with the window drawn there, and
/// until then nothing asks: taken as not in front, which only ever opens
#[cfg(not(windows))]
fn window_in_front() -> bool {
    false
}

/// Sets up a place to talk in text.
///
/// This executable is a windowed app, so Windows doesn't attach a console for
/// it. If the caller is a terminal, borrow that one. Otherwise, open one of
/// our own. If already attached, do nothing (both calls simply fail harmlessly in that case).
#[cfg(windows)]
fn open_console() {
    use windows_sys::Win32::System::Console::AllocConsole;
    if !borrow_console() {
        unsafe { AllocConsole() };
    }
}

/// Elsewhere a program started from a terminal is already talking to it,
/// and one started any other way has nowhere to open one
#[cfg(not(windows))]
fn open_console() {}

/// Borrow the terminal this was started from, if it was started from one.
///
/// True when there is now somewhere to print. False means nobody is reading:
/// started from a shortcut, from Explorer, or by another copy of this
/// program. For the window of a split pair that is the ordinary case and the
/// right answer is silence -- opening a console of its own would put a black
/// rectangle on the desktop beside the board, saying nothing, for as long as
/// the program ran
#[cfg(windows)]
fn borrow_console() -> bool {
    use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
    unsafe { AttachConsole(ATTACH_PARENT_PROCESS) != 0 }
}

/// Elsewhere there is nothing to borrow: a terminal it was started from is
/// already its output
#[cfg(not(windows))]
fn borrow_console() -> bool {
    use std::io::IsTerminal as _;
    std::io::stdout().is_terminal()
}

/// How to show the name. Shrink it if it doesn't fit the screen; if even that
/// doesn't fit, don't show it at all.
///
/// Forcing something that doesn't fit to draw anyway would wrap and break
/// apart, making the screen itself look broken, not just the name. Height is
/// checked too, so the name doesn't push the list off screen when there are many tabs.
pub fn wordmark_lines(width: u16, height: u16) -> Vec<String> {
    let need = WORDMARK
        .iter()
        .map(|l| l.chars().count())
        .max()
        .unwrap_or(0) as u16;
    // Measure with one extra column added for left padding. An exact fit touches the border and looks cramped.
    if width >= need + 2 && height >= 12 {
        return WORDMARK.iter().map(|l| format!(" {l}")).collect();
    }
    if width >= WORDMARK_SMALL.chars().count() as u16 + 2 {
        return vec![format!(" {WORDMARK_SMALL}")];
    }
    Vec::new()
}

/// How long a burst of output takes to reach the rows the window is handed.
///
/// The published figures for the two pseudo consoles were measured at the PTY
/// mouth: bytes out of the pipe, and nothing after that. Everything after that
/// is ours -- the vt100 parse, the row diff, the JSON that goes to the page --
/// and whatever extra the older console sends goes through every one of those
/// steps. So this measures the last point this program controls.
///
/// Two shapes, because the answer turned out to depend entirely on which:
///
/// The output comes from `vt_writer` (src/bin/vt_writer.rs), which announces
/// itself as a terminal program before it writes. `type` will not do: it writes
/// through a handle whose console mode says nothing about escape sequences, and
/// then both pseudo consoles behave identically because neither is being asked
/// to do the thing they differ at. Measured that way, they looked the same.
///
///   - **poured**: ten thousand lines of Japanese, written once, never
///     revisited. This is a build log, a `cat`.
///   - **redrawn**: the same characters put on screen over and over, each
///     frame beginning by sending the cursor home and colouring as it goes.
///     This is what an AI CLI looks like while it is thinking, and it is the
///     shape the older console re-renders rather than forwards.
///
/// Run by hand, twice, with `vendor\conpty` beside the test binary and then
/// moved aside:
///
///   cargo test -- --ignored a_burst_of_japanese --nocapture
///
/// Both runs print which console they used, so the pair cannot be mixed up.
#[cfg(all(test, windows))]
mod frame_bench {
    use super::*;
    use shikisha_core::tab::{Tab, TabOptions};
    use std::time::{Duration, Instant};

    const END: &str = "SHIKISHA-BURST-END";
    /// Where the stand-in terminal program is, beside the test binary or one
    /// folder up from it (`cargo test` puts tests under `deps/`).
    fn writer() -> std::path::PathBuf {
        let exe = std::env::current_exe().expect("current_exe");
        let here = exe.parent().expect("dir");
        for dir in [here, here.parent().unwrap_or(here)] {
            let p = dir.join("vt_writer.exe");
            if p.exists() {
                return p;
            }
        }
        panic!("vt_writer is not found (cargo build --bin vt_writer)");
    }

    /// Wait until the tab has stopped saying anything for `quiet`.
    fn settle(tab: &Tab, quiet: Duration, cap: Duration) {
        let start = Instant::now();
        let (mut last, mut still) = (0u64, Instant::now());
        while start.elapsed() < cap {
            std::thread::sleep(Duration::from_millis(50));
            let n = tab.output_count();
            if n != last {
                last = n;
                still = Instant::now();
            } else if last > 0 && still.elapsed() > quiet {
                return;
            }
        }
    }

    fn measure(tab: &Tab, writer: &std::path::Path, kind: &str) {
        let before = tab.output_count();
        let start = Instant::now();
        tab.write_bytes(format!("\"{}\" {kind}\r", writer.display()).as_bytes())
            .expect("write");

        // Exactly what the window does: read the parser at the rate the loop
        // polls at, work out which rows moved, and count what would have been
        // handed over.
        let mut had: Vec<String> = Vec::new();
        let (mut rows_sent, mut whole_sent, mut to_page) = (0usize, 0usize, 0usize);
        let mut arrived = None;
        while start.elapsed() < Duration::from_secs(60) {
            std::thread::sleep(Duration::from_millis(16));
            let now = {
                let p = tab.parser.lock().unwrap_or_else(|e| e.into_inner());
                shikisha_core::shell::screen_rows(p.screen())
            };
            match screen_push(&had, &now) {
                ScreenPush::Nothing => {}
                ScreenPush::Rows(moved) => {
                    rows_sent += 1;
                    let list: Vec<(usize, &str)> =
                        moved.iter().map(|&i| (i, now[i].as_str())).collect();
                    to_page += serde_json::to_string(&list).unwrap_or_default().len();
                }
                ScreenPush::Whole => {
                    whole_sent += 1;
                    to_page += serde_json::to_string(&now.join("\n")).unwrap_or_default().len();
                }
            }
            had = now;
            // What comes back from screen_rows is the HTML the page is handed,
            // not plain text, so the row is searched rather than compared. The
            // echo of the typed command holds the writer's path and the shape,
            // never this word, so finding it means the burst has landed.
            if had.iter().any(|r| r.contains(END)) {
                arrived = Some(start.elapsed());
                break;
            }
        }

        let Some(took) = arrived else {
            for (i, r) in had.iter().enumerate().rev().take(4).collect::<Vec<_>>().iter().rev() {
                println!("  row {i}: {:?}", r.chars().take(120).collect::<String>());
            }
            panic!("{kind}: time ran out before the last line showed on screen");
        };
        println!(
            "  {kind:>7}: {:>4}ms  {:>9} bytes from the pty  \
             {rows_sent} row updates + {whole_sent} whole redraws  \
             {to_page} bytes to the page",
            took.as_millis(),
            tab.output_count() - before,
        );
    }

    /// The same measurement with the writer as the tab's own program, and no
    /// shell under it.
    ///
    /// `cmd.exe` leans on the console API, which is the thing passthrough
    /// cannot serve -- a pseudo console in passthrough mode stops rendering on
    /// the child's behalf, and a program that expected it to renders nothing.
    /// So for that question the child has to be a program that speaks only VT.
    #[test]
    #[ignore]
    fn a_burst_from_a_vt_only_program() {
        println!("{}", shikisha_core::conpty::report().line());
        let writer = writer();
        for kind in ["poured", "redrawn", "sequences"] {
            let tab = Tab::spawn(
                writer.display().to_string(),
                &[writer.display().to_string(), kind.to_string()],
                None,
                40,
                120,
                TabOptions::default(),
            )
            .expect("started");
            let start = Instant::now();
            let mut had: Vec<String>;
            let mut arrived = None;
            while start.elapsed() < Duration::from_secs(30) {
                std::thread::sleep(Duration::from_millis(16));
                had = {
                    let p = tab.parser.lock().unwrap_or_else(|e| e.into_inner());
                    shikisha_core::shell::screen_rows(p.screen())
                };
                if had.iter().any(|r| r.contains(END)) {
                    arrived = Some(start.elapsed());
                    break;
                }
            }
            match arrived {
                Some(took) => println!(
                    "  {kind:>9}: {:>4}ms  {:>9} bytes from the pty",
                    took.as_millis(),
                    tab.output_count()
                ),
                None => println!("  {kind:>9}: timed out ({} bytes)", tab.output_count()),
            }
        }
    }

    /// Does what came out arrive in the order it went in?
    ///
    /// Read off the raw pipe rather than the screen: the sequences at issue --
    /// an image block, a Sixel, a hyperlink -- leave no text behind, so the
    /// only place their position is visible is the byte stream itself.
    #[test]
    #[ignore]
    fn what_came_out_is_still_in_order() {
        use portable_pty::{CommandBuilder, PtySize, native_pty_system};
        use std::io::Read as _;

        println!("{}", shikisha_core::conpty::report().line());
        let pair = native_pty_system()
            .openpty(PtySize { rows: 40, cols: 120, pixel_width: 0, pixel_height: 0 })
            .expect("openpty");
        let mut cmd = CommandBuilder::new(writer().display().to_string());
        cmd.arg("ordered");
        let mut child = pair.slave.spawn_command(cmd).expect("spawn");
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader().expect("reader");
        let mut writer_side = pair.master.take_writer().expect("writer");

        let (tx, rx) = std::sync::mpsc::channel::<Vec<u8>>();
        std::thread::spawn(move || {
            let mut buf = [0u8; 8192];
            while let Ok(n) = reader.read(&mut buf) {
                if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                    break;
                }
            }
        });

        let mut seen: Vec<u8> = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            match rx.recv_timeout(Duration::from_millis(200)) {
                Ok(chunk) => seen.extend_from_slice(&chunk),
                Err(_) => {
                    if child.try_wait().ok().flatten().is_some() {
                        break;
                    }
                }
            }
            // The console asks who it is talking to before it will go on. Not
            // answering is how a probe stops after forty bytes.
            if seen.windows(4).any(|w| w == b"\x1b[6n") {
                let _ = writer_side.write_all(b"\x1b[40;1R");
            }
        }
        let _ = child.kill();

        let text = String::from_utf8_lossy(&seen).to_string();
        let at = |needle: &str| text.find(needle);
        println!("  {} bytes", seen.len());
        for m in ["MARK1", "MARK2", "MARK3", "MARK4"] {
            println!("    {m}: {:?}", at(m));
        }
        for (name, needle) in [
            ("kitty APC", "\u{1b}_G"),
            ("Sixel DCS", "\u{1b}P"),
            ("OSC 8", "\u{1b}]8;;"),
        ] {
            println!("    {name}: {:?}", at(needle));
        }
        let marks: Vec<usize> = ["MARK1", "MARK2", "MARK3", "MARK4"]
            .iter()
            .filter_map(|m| at(m))
            .collect();
        println!(
            "    markers in order: {}",
            marks.len() == 4 && marks.windows(2).all(|w| w[0] < w[1])
        );
    }

    #[test]
    #[ignore]
    fn a_burst_of_japanese_reaches_the_window() {
        println!("{}", shikisha_core::conpty::report().line());
        let tab = Tab::spawn(
            "cmd.exe".into(),
            &["cmd.exe".into()],
            None,
            40,
            120,
            TabOptions::default(),
        )
        .expect("started");
        settle(&tab, Duration::from_millis(600), Duration::from_secs(10));
        // The codepage is the one condition worth being able to change.
        //
        // The published figures had the older console inflating Japanese by
        // 35%; measured here with the console told to be UTF-8, the two send
        // byte-identical output. Which raises the obvious question, and
        // SHIKISHA_BENCH_CHCP=0 is how it gets asked: leave the console on
        // whatever codepage the machine boots with, and measure again.
        let utf8 = std::env::var("SHIKISHA_BENCH_CHCP").unwrap_or_else(|_| "1".into()) != "0";
        println!(
            "  codepage: {}",
            if utf8 { "65001, set here" } else { "left as the machine had it" }
        );
        if utf8 {
            tab.write_bytes(b"chcp 65001 >nul\r").expect("chcp");
            settle(&tab, Duration::from_millis(600), Duration::from_secs(10));
        }

        let writer = writer();
        for kind in ["poured", "redrawn", "sequences"] {
            measure(&tab, &writer, kind);
            settle(&tab, Duration::from_millis(400), Duration::from_secs(10));
        }
    }
}

#[cfg(test)]
mod shell_port_tests {
    /// One install asks for one port, start after start, so what the page keeps
    /// in its storage is still there next time; another install asks for another
    #[test]
    fn the_same_install_asks_for_the_same_port() {
        let a = super::shell_port(std::path::Path::new(r"C:\google\SHIKISHA-TERM"));
        assert_eq!(a, super::shell_port(std::path::Path::new(r"C:\google\SHIKISHA-TERM")));
        assert_eq!(a, super::shell_port(std::path::Path::new(r"c:\GOOGLE\shikisha-term")), "a difference in case gave a different port");
        assert_ne!(a, super::shell_port(std::path::Path::new(r"D:\ShikishaTerm\target\debug")));
        assert!(a >= 49152, "it fell in the registered range: {a}");
    }
}

#[cfg(test)]
mod shutdown_tests {
    /// Must be built as a windowed app.
    ///
    /// Without this, Windows opens a black console alongside it.
    /// Since the UI draws into our own window, that console would show nothing at all.
    #[test]
    fn the_exe_asks_windows_for_no_console() {
        let src = include_str!("main.rs");
        assert!(
            src.contains("#![windows_subsystem = \"windows\"]"),
            "a console comes along"
        );
    }

    /// The run must end when the window closes.
    ///
    /// If it kept running after that, a process invisible to everyone would
    /// be left behind. Since it still holds the listening port, the next
    /// launch would fail with "address already in use".
    ///
    /// `keys_for` discards reports that can't be converted into keystrokes,
    /// so a close can't be routed through there. The loop has to see it directly.
    #[test]
    fn closing_the_window_ends_the_run() {
        use shikisha_shared::Ev;
        assert!(
            super::keys_for(&Ev::Closed).is_empty(),
            "closing is treated as a keystroke"
        );
        let src = include_str!("main.rs");
        assert!(
            src.contains("Ev::Closed => self.mail.closed = true"),
            "the window is not told it was closed"
        );
    }
}

/// The window, seen as "a shell the runtime can be driven by".
///
/// Every one of these already existed; the trait is what lets the loop be
/// written once, for this window and for no window at all.
impl shikisha_core::host::Shell for WinSurface {
    fn mail(&mut self) -> &mut shikisha_core::mailbox::Mailbox {
        &mut self.mail
    }

    #[cfg(windows)]
    fn confirm_quit(&mut self, ask: &shikisha_core::host::QuitAsk) -> shikisha_core::host::Quit {
        shikisha_core::resident::ask_quit(ask)
    }

    /// The same question in the system's own dialog, with its own Yes, No and
    /// Cancel, which the question's words name
    #[cfg(not(windows))]
    fn confirm_quit(&mut self, ask: &shikisha_core::host::QuitAsk) -> shikisha_core::host::Quit {
        use rfd::{MessageButtons, MessageDialogResult, MessageLevel};
        use shikisha_core::host::{Pressed, Quit};
        if !ask.worth_asking() {
            return Quit::Yes;
        }
        let buttons = if ask.goes_on() { MessageButtons::YesNoCancel } else { MessageButtons::YesNo };
        ask.answered(match dialog::ask("SHIKISHA-TERM", &ask.words(), MessageLevel::Info, buttons) {
            MessageDialogResult::Yes => Pressed::Yes,
            MessageDialogResult::No => Pressed::No,
            _ => Pressed::Neither,
        })
    }

    fn install_store_update(&mut self) -> Result<()> {
        shikisha_core::update::store::install(browser::main_hwnd());
        Ok(())
    }

    fn take_keyboard_back(&self) { WinSurface::take_keyboard_back(self) }
    fn geom_area(&self) -> (i32, i32, i32, i32) { WinSurface::geom_area(self) }
    fn geom_full(&self) -> (i32, i32, i32, i32) { WinSurface::geom_full(self) }
    fn geom_rows(&self) -> u16 { WinSurface::geom_rows(self) }
    fn geom_cols(&self) -> u16 { WinSurface::geom_cols(self) }
    fn geom_panes(&self) -> &[shikisha_shared::PaneGeom] { WinSurface::geom_panes(self) }
    fn phone_size(&self) -> Option<(u16, u16)> { WinSurface::phone_size(self) }
    fn set_phone_size(&mut self, size: Option<(u16, u16)>) { WinSurface::set_phone_size(self, size) }
    fn phone_panes(&self) -> &[shikisha_shared::PaneGeom] { WinSurface::phone_panes(self) }
    fn set_phone_panes(&mut self, panes: Vec<shikisha_shared::PaneGeom>) { WinSurface::set_phone_panes(self, panes) }
    fn is_hidden(&self) -> bool { WinSurface::is_hidden(self) }
    fn pages_find_themselves(&self) -> bool { browser::Browser::pages_find_themselves() }
    fn last_drawn(&self) -> Option<&shikisha_core::uistate::UiState> { WinSurface::last_drawn(self) }
    fn drawn_gen(&self) -> Option<u64> { WinSurface::drawn_gen(self) }
    fn queue_input(&mut self, ev: Event) { WinSurface::queue_input(self, ev) }
    fn inject(&mut self, ev: Event) { WinSurface::inject(self, ev) }
    fn polled_from_afar(&self) -> bool { self.polled_afar }
    fn toggle_tab_bar(&self) { WinSurface::toggle_tab_bar(self) }
    fn toggle_side_bar(&self) { WinSurface::toggle_side_bar(self) }
    fn show_panel(&self, name: &str) {
        // As a JSON string, so a name is only ever a value in the page
        let arg = serde_json::to_string(name).unwrap_or_else(|_| "\"\"".into());
        let _ = self.win.eval(&format!("window.__sideReveal && window.__sideReveal({arg});"));
    }
    fn take_open_settings(&mut self) -> Option<shikisha_core::mailbox::SettingsWanted> {
        WinSurface::take_open_settings(self)
    }
    fn open_vault(&self) { WinSurface::open_vault(self) }
    fn open_palette(&self) { WinSurface::open_palette(self) }
    fn open_quick(&self) { WinSurface::open_quick(self) }
    fn open_ideas(&self) { WinSurface::open_ideas(self) }
    fn push_git(&self, json: &str) { WinSurface::push_git(self, json) }
    fn push_files(&self, json: &str) { WinSurface::push_files(self, json) }
    fn push_adr(&self, json: &str) { WinSurface::push_adr(self, json) }
    fn push_notes(&self, json: &str) { WinSurface::push_notes(self, json) }
    fn push_console(&self, json: &str) { WinSurface::push_console(self, json) }
    fn push_convo(&self, json: &str) { WinSurface::push_convo(self, json) }
    fn push_issues(&self, json: &str) { WinSurface::push_issues(self, json) }
    fn push_ideas(&self, json: &str) { WinSurface::push_ideas(self, json) }
    fn push_vault_where(&self, json: &str) { WinSurface::push_vault_where(self, json) }
    fn push_sftp(&self, json: &str) { WinSurface::push_sftp(self, json) }
    fn push_link(&self, json: &str) { WinSurface::push_link(self, json) }
    fn push_folder_review(&self, json: &str) { WinSurface::push_folder_review(self, json) }
    fn push_hand_over(&self, json: &str) { WinSurface::push_hand_over(self, json) }
    fn push_recorded(&self, line_json: &str) { WinSurface::push_recorded(self, line_json) }
    fn push_words_note(&self, json: &str) { WinSurface::push_words_note(self, json) }
    fn queue_ui(&mut self, ev: shikisha_shared::Ev) { WinSurface::queue_ui(self, ev) }
    fn push_suggested(&self, json: &str) { WinSurface::push_suggested(self, json) }
    fn push_surveyed(&self, json: &str) { WinSurface::push_surveyed(self, json) }
    fn push_lua_done(&self, err_json: &str) { WinSurface::push_lua_done(self, err_json) }
    fn push_actions(&self, actions_json: &str) { WinSurface::push_actions(self, actions_json) }
    fn push_theme(&self) { WinSurface::push_theme(self) }
    fn settings_reloaded(&self) {
        if let Some(h) = &self.hotkeys {
            h.reload();
        }
    }
    fn hide(&mut self) { WinSurface::hide(self) }
    fn show(&mut self) { WinSurface::show(self) }
    fn say_where_it_went(&self) { WinSurface::say_where_it_went(self) }
    fn size(&self) -> Result<Size> { WinSurface::size(self) }
    fn poll(&mut self, timeout: Duration, active_tab: Option<&Tab>) -> Result<Option<Event>> { WinSurface::poll(self, timeout, active_tab) }
    fn host(&self) -> Option<shikisha_shared::Seat> { WinSurface::host(self) }
    fn ask_password(&mut self, title: &str, note: &str) -> Result<Option<String>> { WinSurface::ask_password(self, title, note) }
    fn lock_show(&mut self, title: &str, note: &str) { WinSurface::lock_show(self, title, note) }
    fn lock_poll(&mut self, wait: Duration) -> shikisha_core::host::LockAnswer { WinSurface::lock_poll(self, wait) }
    fn lock_hide(&mut self) { WinSurface::lock_hide(self) }
    fn draw(&mut self, tabs: &[Tab], ui: &Ui, flash: Option<&str>) -> Result<()> { WinSurface::draw(self, tabs, ui, flash) }
}

/// Show the board that a runtime somewhere else is serving.
///
/// The page is the one this window has always drawn. It lives in
/// `core::shell` and both the window and the phone are served the very same
/// thing; what differs is only how state reaches it. Served from here, this
/// process pushes state in. Served by a remote, the page opens the socket
/// itself and asks this process for nothing at all.
///
/// So the whole client is: a window, pointed somewhere, kept alive until it
/// closes. What you get is the phone's capabilities in a native window -- the
/// board, the terminals, the composer. Pages placed in panes come across as
/// the phone sees them rather than as WebView2 windows of their own, because
/// those belong to whichever machine the runtime is on.
fn connect_to(url: &str) -> Result<()> {
    use shikisha_shared::Ev;
    // Borrowed, never opened. Run by hand from a terminal there is somebody to
    // tell; started by a runtime this is the window of, there is not
    let told = borrow_console();
    if url.trim().is_empty() {
        anyhow::bail!(i18n::t("err.connect.no_url"));
    }
    let url = url.trim();
    if !shikisha_shared::is_openable(url) {
        anyhow::bail!(i18n::tp("err.connect.bad_url", &[("url", url)]));
    }
    // Started by the runtime of a program split in two, this window is that
    // PC's own screen, and it was handed the key that says so. Read once and
    // taken out of the environment, so nothing this window starts inherits it
    #[cfg(windows)]
    let here = std::env::var(shikisha_core::split::HERE_KEY_ENV).unwrap_or_default();
    // SAFETY: nothing else is running yet -- the window and its threads are
    // started below -- so nobody is reading the environment while it changes
    #[cfg(windows)]
    unsafe { std::env::remove_var(shikisha_core::split::HERE_KEY_ENV) };
    // Only Windows runs the program split in two, so only there is a window
    // handed that key
    #[cfg(not(windows))]
    let here = String::new();
    // A server version's board, opened by this PC that was paired with it:
    // the ticket it was handed for this window, used once (far-keep plan §6.2)
    let ticket = std::env::var(shikisha_core::pairing::TICKET_ENV).unwrap_or_default();
    // SAFETY: as above, nothing else is running yet
    unsafe { std::env::remove_var(shikisha_core::pairing::TICKET_ENV) };
    let opened = match (here.trim(), ticket.trim()) {
        ("", "") => url.to_string(),
        ("", t) => format!("{url}{}ticket={t}", if url.contains('?') { "&" } else { "?" }),
        (key, _) => format!("{url}{}here={key}", if url.contains('?') { "&" } else { "?" }),
    };
    let url = url.to_string();
    browser::Browser::host(&opened, "SHIKISHA-TERM", false, move |shown| {
        let url = url.as_str();
        let win = std::sync::Arc::new(shown);
        // Named without its query, because the query is the key to the board and
        // this line goes to a console somebody may well be sharing a screen of
        let host = url.split('?').next().unwrap_or(url);
        if told {
            println!("{}", i18n::tp("msg.connected", &[("url", host)]));
        }

        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        // One place reads what the window says, because there is one queue and
        // whoever reads it takes what they read. Reports about pages are passed
        // on to the line that is drawing them
        let (reports, arriving) = std::sync::mpsc::channel::<Ev>();
        draw_for_server(url, here.trim(), &win, &stop, arriving);

        // The window's loop has the program's first thread. This only waits
        // for the window to be closed, and returning is what closes it
        loop {
            for ev in win.drain() {
                // Both endings, and both are simply an ending. The ✕ asks rather
                // than closing (`CloseRequested`) because at a window with the
                // runtime behind it the answer is the runtime's to give -- put
                // away, or quit, as the setting says. Here there is no runtime to
                // ask: this process is a window and nothing else, and the way it
                // answers is by leaving. The runtime it was drawing for reads that
                // leaving as the ✕ it was (see `keeper::Parting`), and the setting
                // is applied there, once, where it always was
                if matches!(ev, Ev::Closed | Ev::CloseRequested) {
                    stop.store(true, std::sync::atomic::Ordering::Relaxed);
                    return Ok(());
                }
                // What happened to a page, and nothing else. An evaluation's
                // answer is on that list too -- a page is allowed to answer what
                // it was asked -- but it belongs to whoever asked, who is inside
                // `Browser` waiting for it
                // What it saved, and Ctrl+F pressed in one of the pages: the
                // browser's own reports, which the board over there answers
                let ours = matches!(ev, Ev::Download { .. } | Ev::SeekAsk { from: Some(_), .. });
                if ours || (shikisha_shared::allowed_from_page(&ev) && !matches!(ev, Ev::Result { .. })) {
                    let _ = reports.send(ev);
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(120));
        }
    })
}

/// Offer this window's browser to the board it is connected to.
///
/// A board can draw its pages on its own machine or on the device looking at
/// it, and the person says which. Offering costs nothing when the answer is
/// "its own": the board never asks, and this line sits idle.
///
/// Everything such a page fetches goes back out through the board's machine
/// (`shikisha_core::tunnel`), which is the only reason drawing it here is
/// worth anything -- `localhost` has to mean the same thing on both sides.
fn draw_for_server(
    url: &str,
    here: &str,
    win: &std::sync::Arc<browser::Browser>,
    stop: &std::sync::Arc<std::sync::atomic::AtomicBool>,
    arriving: std::sync::mpsc::Receiver<shikisha_shared::Ev>,
) {
    let (base, token) = match url.split_once("?t=") {
        Some((base, rest)) => (
            base.trim_end_matches('/').to_string(),
            rest.split('&').next().unwrap_or_default().to_string(),
        ),
        // No key in the address means this window was pointed at a board it
        // has already paired with, and the key is in its cookie jar -- which
        // this side cannot read. Nothing to offer
        None => return,
    };
    let here = here.to_string();
    let win = std::sync::Arc::clone(win);
    let stop = std::sync::Arc::clone(stop);
    std::thread::spawn(move || {
        let joined = match shikisha_core::faraway::join(&base, &token, &here) {
            Ok(cookie) => cookie,
            Err(e) => {
                append_hook_log(&format!("pages: not let in by {base}: {e}"));
                return;
            }
        };
        // The way out to the board's network, before any page is drawn: a
        // page opened first would reach the network from this desk, which is
        // the wrong machine
        let out = match shikisha_core::tunnel::Proxy::start(&base, &token, &joined) {
            Ok(proxy) => proxy,
            Err(e) => {
                append_hook_log(&format!("pages: no way out through {base}: {e}"));
                return;
            }
        };
        win.browse_through(out.port());
        append_hook_log(&format!(
            "pages: drawing for {base}, its network reached through it (proxy on {})",
            out.port()
        ));
        let said = shikisha_core::faraway::draw_for(
            &base,
            &token,
            &joined,
            win.as_ref(),
            move || arriving.try_iter().collect(),
            std::sync::Arc::clone(&stop),
        );
        if let Err(e) = said {
            append_hook_log(&format!("pages: the line to {base} ended: {e}"));
        }
        drop(out);
    });
}


// Pressed on the real window, which only Windows can open yet
#[cfg(all(test, windows))]
mod settings_confirm_tests;
