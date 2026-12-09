//! Lua hook engine. See DESIGN.md chapter 8.
//!
//! - Sandbox: only string/table/math/coroutine are loaded (no io/os/network)
//! - Capability injection: only the shikisha.* functions implemented on the
//!   Rust side are windows to the outside world
//! - Coroutine execution model: shikisha.wait/sleep use coroutine.yield to
//!   wait for the next detection tick (200ms) without blocking the UI
//! - Auto-sent prompts inherit the calling tab's chain depth + 1 (runaway
//!   protection lives on the main side)

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result};
use mlua::thread::ThreadStatus;
use mlua::{Lua, LuaOptions, MultiValue, RegistryKey, StdLib, Table, Thread, Value};

/// Returns the current date/time formatted per the given directives (local clock).
///
/// The directives match `os.date`, since anyone writing Lua already knows
/// them — no need to make them learn a new set. Only the directives needed
/// for dates/times are supported:
///
/// | Directive | Meaning              | Example  |
/// |-----------|----------------------|----------|
/// | `%Y` | Year (4 digits)           | `2026`   |
/// | `%y` | Year (last 2 digits)      | `26`     |
/// | `%m` | Month                     | `08`     |
/// | `%d` | Day                       | `07`     |
/// | `%H` | Hour (24h)                | `01`     |
/// | `%M` | Minute                    | `05`     |
/// | `%S` | Second                    | `09`     |
/// | `%%` | Literal `%`               | `%`      |
///
/// Unknown directives are left as-is. Silently dropping them would make it
/// impossible to notice that what was written has disappeared.
/// The local date and time, as year, month, day, hour, minute, second.
#[cfg(windows)]
fn local_now() -> (u16, u16, u16, u16, u16, u16) {
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    let mut t = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut t) };
    (t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

/// The same six numbers, from the machine's own idea of local time --
/// `localtime_r` reads `/etc/localtime` and the `TZ` the process was given.
#[cfg(not(windows))]
fn local_now() -> (u16, u16, u16, u16, u16, u16) {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: `now` is a plain number and `tm` is ours to write into. The `_r`
    // form writes only there, so nothing is shared between threads
    unsafe { libc::localtime_r(&now as *const i64 as *const libc::time_t, &mut tm) };
    (
        (tm.tm_year + 1900) as u16,
        (tm.tm_mon + 1) as u16,
        tm.tm_mday as u16,
        tm.tm_hour as u16,
        tm.tm_min as u16,
        tm.tm_sec as u16,
    )
}

/// The local clock time a moment `epoch` (seconds since 1970) will be, as
/// "22:40" -- "22:40 (tomorrow)" in the words of the language on screen when
/// it falls on a later day
pub fn local_clock_at(epoch: u64) -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    // Both moments turned into the clock on the wall by the system's own
    // rules -- summer time included -- and the day told apart by the date
    let (then, today) = (local_at(epoch), local_at(now));
    let clock = format!("{:02}:{:02}", then.3, then.4);
    let days = day_number(then) - day_number(today);
    match days {
        ..=0 => clock,
        1 => crate::i18n::tp("time.tomorrow_at", &[("clock", &clock)]),
        n => crate::i18n::tp("time.days_later_at", &[("clock", &clock), ("n", &n.to_string())]),
    }
}

/// A date as a count of days, for telling how many days apart two are
fn day_number((y, m, d, _, _): (u16, u16, u16, u16, u16)) -> i64 {
    // Days from a fixed point (the civil calendar), month by month
    let (y, m) = if m <= 2 { (i64::from(y) - 1, i64::from(m) + 9) } else { (i64::from(y), i64::from(m) - 3) };
    365 * y + y / 4 - y / 100 + y / 400 + (153 * m + 2) / 5 + i64::from(d)
}

/// The local date and time of a moment, as year, month, day, hour, minute
#[cfg(windows)]
pub(crate) fn local_at(epoch: u64) -> (u16, u16, u16, u16, u16) {
    use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    // 100-nanosecond steps since 1601
    let ticks = (epoch + 11_644_473_600) * 10_000_000;
    let ft = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    // SAFETY: plain structures of the caller's, read and written in place
    unsafe {
        let mut utc: SYSTEMTIME = std::mem::zeroed();
        let mut local: SYSTEMTIME = std::mem::zeroed();
        if FileTimeToSystemTime(&ft, &mut utc) == 0 || SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local) == 0 {
            let (y, mo, d, h, mi, _) = local_now();
            return (y, mo, d, h, mi);
        }
        (local.wYear, local.wMonth, local.wDay, local.wHour, local.wMinute)
    }
}

#[cfg(not(windows))]
pub(crate) fn local_at(epoch: u64) -> (u16, u16, u16, u16, u16) {
    let at = epoch as i64;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: as in `local_now`
    unsafe { libc::localtime_r(&at as *const i64 as *const libc::time_t, &mut tm) };
    ((tm.tm_year + 1900) as u16, (tm.tm_mon + 1) as u16, tm.tm_mday as u16, tm.tm_hour as u16, tm.tm_min as u16)
}

pub fn local_stamp(fmt: &str) -> String {
    let (year, month, day, hour, minute, second) = local_now();
    let mut out = String::with_capacity(fmt.len() + 8);
    let mut it = fmt.chars();
    while let Some(c) = it.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('Y') => out.push_str(&format!("{:04}", year)),
            Some('y') => out.push_str(&format!("{:02}", year % 100)),
            Some('m') => out.push_str(&format!("{:02}", month)),
            Some('d') => out.push_str(&format!("{:02}", day)),
            Some('H') => out.push_str(&format!("{:02}", hour)),
            Some('M') => out.push_str(&format!("{:02}", minute)),
            Some('S') => out.push_str(&format!("{:02}", second)),
            Some('%') => out.push('%'),
            // Unknown directives are kept. Dropping them would hide the fact that what was written disappeared
            Some(other) => {
                out.push('%');
                out.push(other);
            }
            None => out.push('%'),
        }
    }
    out
}

/// mlua errors aren't Send+Sync, so convert them to anyhow via a string
fn lerr(e: mlua::Error) -> anyhow::Error {
    anyhow::anyhow!("{e}")
}

/// Wall-clock milliseconds. Used to stamp what one process tells another, so
/// the order things were said survives the order they arrive in
pub fn epoch_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Location of the rally replay script. Executed browser-operation Lua is
/// appended here. Only the statement body is written, so it can be pasted
/// straight into on_done.lua to replay
fn rally_record_path() -> std::path::PathBuf {
    // Under test this is a file of the run's own (see `tests::OwnRally`). The
    // real one lives beside the program's other state, which every checkout on
    // a machine shares -- so two test runs at once would be editing one file.
    #[cfg(test)]
    if let Some(p) = tests::rally_path_override() {
        return p;
    }
    crate::config::state_path("last-rally.lua")
}

/// Restart recording (clears the previous run and writes only the header)
fn rally_record_reset() -> std::io::Result<()> {
    std::fs::write(
        rally_record_path(),
        crate::i18n::t("transcript.record.header"),
    )
}

/// Append one executed Lua move to the record
fn rally_record_append(text: &str) -> std::io::Result<()> {
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(rally_record_path())?;
    writeln!(f, "{}", text.trim_end())
}

/// Resolve a selector spec: "#id" (CSS) or { xpath = "..." } / { css = "..." }
fn sel_of(v: &Value) -> mlua::Result<shikisha_shared::Sel> {
    match v {
        Value::String(s) => Ok(shikisha_shared::Sel::Css(s.to_str()?.to_string())),
        // A bare number is a digest ref — the friendliest spelling for a
        // small model: browser_click(BR, 12)
        Value::Integer(n) => u32::try_from(*n)
            .map(shikisha_shared::Sel::Ref)
            .map_err(|_| mlua::Error::runtime(crate::i18n::t("err.hooks.selector"))),
        Value::Table(t) => {
            if let Ok(n) = t.get::<u32>("ref") {
                Ok(shikisha_shared::Sel::Ref(n))
            } else if let Ok(x) = t.get::<String>("xpath") {
                Ok(shikisha_shared::Sel::Xpath(x))
            } else if let Ok(x) = t.get::<String>("css") {
                Ok(shikisha_shared::Sel::Css(x))
            } else {
                Err(mlua::Error::runtime(crate::i18n::t("err.hooks.selector")))
            }
        }
        _ => Err(mlua::Error::runtime(crate::i18n::t("err.hooks.selector"))),
    }
}

/// Resolve a browser_go spec (back / forward / reload / to(URL))
fn go_of(what: &str, url: Option<String>) -> mlua::Result<shikisha_shared::Go> {
    use shikisha_shared::Go;
    Ok(match what {
        "back" => Go::Back,
        "forward" => Go::Forward,
        "reload" => Go::Reload,
        "to" => Go::To(url.unwrap_or_default()),
        _ => return Err(mlua::Error::runtime(crate::i18n::t("err.hooks.browser_go"))),
    })
}

/// Whether to stop or continue when not found (selectable per call)
fn missing_ok(opts: &Option<Table>) -> bool {
    opts.as_ref()
        .and_then(|t| t.get::<String>("on_missing").ok())
        .is_some_and(|s| s == "continue")
}

fn check(what: &str, state: &str, opts: &Option<Table>) -> mlua::Result<String> {
    if state == "not_found" && !missing_ok(opts) {
        return Err(mlua::Error::runtime(crate::i18n::tp(
            "err.hooks.not_found",
            &[("what", what)],
        )));
    }
    Ok(state.to_string())
}

/// A Lua string literal for `s`, safe for any content (quotes, newlines, \)
fn lua_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The durable Lua spelling of a selector, for the replay journal.
/// css/xpath pass through as they were written; a `{ref=N}` is replaced by
/// the anchor derived from the element it actually touched. None = a ref
/// with nothing durable to anchor to (the journal notes it instead of lying)
fn sel_replay(sel: &shikisha_shared::Sel, anchor: &Option<(String, String)>) -> Option<String> {
    use shikisha_shared::Sel;
    match sel {
        Sel::Css(s) => Some(lua_str(s)),
        Sel::Xpath(x) => Some(format!("{{xpath={}}}", lua_str(x))),
        Sel::Ref(_) => anchor.as_ref().map(|(kind, v)| {
            if kind == "css" {
                lua_str(v)
            } else {
                format!("{{xpath={}}}", lua_str(v))
            }
        }),
    }
}

/// Convert browser_fetch's opts (a Lua table) into JSON
fn fetch_opts_json(opts: &Option<Table>) -> serde_json::Value {
    let mut o = serde_json::Map::new();
    if let Some(t) = opts {
        if let Ok(Some(m)) = t.get::<Option<String>>("method") {
            o.insert("method".into(), m.into());
        }
        if let Ok(Some(b)) = t.get::<Option<String>>("body") {
            o.insert("body".into(), b.into());
        }
        if let Ok(Some(h)) = t.get::<Option<Table>>("headers") {
            let mut hm = serde_json::Map::new();
            for pair in h.pairs::<String, String>().flatten() {
                hm.insert(pair.0, pair.1.into());
            }
            o.insert("headers".into(), serde_json::Value::Object(hm));
        }
    }
    serde_json::Value::Object(o)
}

/// Run Lua written by the AI in a restricted environment (P3 sandbox).
///
/// Only the browser functions (limited to a single allowed tab) and log are
/// exposed. file/http/os/io/load/require/debug/coroutine, recording,
/// sending, raw secret values, and every other browser are completely off
/// limits. Even an attempt to touch them fails with nil, since those names
/// don't exist in the environment (`_ENV` is replaced, with no __index
/// fallback to globals). Returns nil on success, or an error string on
/// failure (so the orchestrator can relay it back to the AI)
/// Syntax-check a Lua snippet without running it — the same compile-only check
/// `shikisha.lint` exposes to automations, callable off the engine (the settings
/// server lints a quick action's Lua before letting it be saved). Returns the
/// compiler's message, or None if it parses. Catches broken syntax only, not
/// calls to names that don't exist at run time (Lua resolves those lazily).
pub fn lint_lua(code: &str) -> Option<String> {
    let lua = mlua::Lua::new();
    // Name the chunk "action" so a syntax error reads cleanly, instead of citing
    // this Rust file:line (mlua's default names the chunk after the caller).
    match lua.load(code).set_name("action").into_function() {
        Ok(_) => None,
        // A bare expression is accepted at run time (run_scoped compiles it
        // REPL-style), so it must pass lint too — the two disagreeing would
        // reject code that actually runs
        Err(e) => match lua.load(format!("return {code}")).set_name("action").into_function() {
            Ok(_) => None,
            Err(_) => Some(e.to_string()),
        },
    }
}

/// Render one Lua value for the AI's eyes (the "what came back" trace).
/// Tables are walked a few levels deep; beyond that, `{…}` says "there was
/// more" instead of pretending there wasn't
fn stringify_lua(v: &Value, depth: usize, out: &mut String) {
    match v {
        Value::Nil => out.push_str("nil"),
        Value::Boolean(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Integer(i) => out.push_str(&i.to_string()),
        Value::Number(n) => out.push_str(&n.to_string()),
        Value::String(s) => out.push_str(&s.to_string_lossy()),
        Value::Table(t) => {
            if depth == 0 {
                out.push_str("{…}");
                return;
            }
            out.push('{');
            let mut first = true;
            let mut count = 0;
            for pair in t.clone().pairs::<Value, Value>() {
                let Ok((k, val)) = pair else { continue };
                if count >= 40 {
                    out.push_str(", …");
                    break;
                }
                if !first {
                    out.push_str(", ");
                }
                first = false;
                count += 1;
                match &k {
                    // The array part reads best without its indexes
                    Value::Integer(_) => {}
                    other => {
                        stringify_lua(other, 1, out);
                        out.push('=');
                    }
                }
                stringify_lua(&val, depth - 1, out);
            }
            out.push('}');
        }
        other => {
            out.push('<');
            out.push_str(other.type_name());
            out.push('>');
        }
    }
}

/// The environment a whole script runs in: an empty table that falls through
/// to the globals for reading, so two scripts defining `on_done` don't collide
/// and neither can overwrite the other's world by assigning a global.
///
/// Shared by the two places that run full-powered Lua — loading a script file
/// and `shikisha.lua(code)`. One builder on purpose: two would drift, and the
/// day they drift is the day one of them is handing out something the other
/// deliberately withholds.
fn full_env(lua: &mlua::Lua) -> mlua::Result<Table> {
    let env = lua.create_table()?;
    let mt = lua.create_table()?;
    mt.set("__index", lua.globals())?;
    env.set_metatable(Some(mt))?;
    Ok(env)
}

/// Compile a chunk REPL-style: a bare expression is worth its value.
///
/// `browser_text(BR, "body")` on its own line should answer, not vanish, so
/// `return` is prepended first and the plain statement form is the fallback
fn compile_repl(
    lua: &mlua::Lua,
    env: Table,
    name: &str,
    code: &str,
) -> mlua::Result<mlua::Function> {
    lua.load(format!("return {code}"))
        .set_name(name)
        .set_environment(env.clone())
        .into_function()
        .or_else(|_| {
            lua.load(code)
                .set_name(name)
                .set_environment(env)
                .into_function()
        })
}

/// The name of every primitive that exists, read off the `shikisha` table.
///
/// This table *is* the registry. Registering a primitive for Lua is what makes
/// it callable from outside, and renaming one renames it for both — there is no
/// second list, no mapping table, nothing to forget to update. Keys that don't
/// hold a function (`__vars`) are not commands and are left out.
fn primitive_names(lua: &mlua::Lua) -> mlua::Result<Vec<String>> {
    let sh: Table = lua.globals().get("shikisha")?;
    let mut names = Vec::new();
    for pair in sh.pairs::<Value, Value>() {
        if let Ok((Value::String(k), Value::Function(_))) = pair {
            names.push(k.to_string_lossy().to_string());
        }
    }
    Ok(names)
}

/// Lua in, JSON out. A table numbered 1..n comes back as an array and anything
/// else as an object; a value with no JSON counterpart (a function, userdata)
/// comes back as null rather than as a lie about what it was
fn lua_to_json(v: &Value) -> serde_json::Value {
    use serde_json::Value as J;
    match v {
        Value::Boolean(b) => J::Bool(*b),
        Value::Integer(i) => J::from(*i),
        Value::Number(n) => serde_json::Number::from_f64(*n).map_or(J::Null, J::Number),
        Value::String(s) => J::String(s.to_string_lossy().to_string()),
        Value::Table(t) => {
            let len = t.raw_len();
            let pairs: Vec<(Value, Value)> =
                t.clone().pairs::<Value, Value>().filter_map(|p| p.ok()).collect();
            // An empty table is written the same way in Lua whether it was
            // meant as a list or as a map, so something has to be decided
            // here -- and every primitive that can hand one back means "the
            // list is empty" (no changes, no conflicts, no commands you may
            // call). Answering `{}` made a caller that iterates fall over on
            // exactly the day there was nothing to iterate.
            if pairs.is_empty() || (len > 0 && pairs.len() == len) {
                J::Array((1..=len).map(|i| lua_to_json(&t.get(i).unwrap_or(Value::Nil))).collect())
            } else {
                let mut o = serde_json::Map::new();
                for (k, val) in pairs {
                    let key = match &k {
                        Value::String(s) => s.to_string_lossy().to_string(),
                        Value::Integer(i) => i.to_string(),
                        Value::Number(n) => n.to_string(),
                        _ => continue,
                    };
                    o.insert(key, lua_to_json(&val));
                }
                J::Object(o)
            }
        }
        _ => J::Null,
    }
}

/// The repository a git command runs in.
///
/// `nil` means the tab that called, which is the same rule `set_status` uses.
/// The answer is the top of the working tree rather than the tab's own folder,
/// so paths coming back from `status` and paths going in to `stage` are
/// written the same way whichever subfolder a tab happens to sit in.
fn git_folder(
    places: &RefCell<Vec<TabPlace>>,
    origin: &Cell<usize>,
    tab: &Value,
) -> mlua::Result<std::path::PathBuf> {
    git_place(places, origin, tab).map(|(dir, ..)| dir)
}

/// The same folder, with who git runs as there. `sign_in` is whether it is
/// about to talk to a server (see [`crate::config::GitUse::to_git`])
fn git_as(
    places: &RefCell<Vec<TabPlace>>,
    origin: &Cell<usize>,
    tab: &Value,
    caps: &Caps,
    sign_in: bool,
) -> mlua::Result<(std::path::PathBuf, Vec<String>, crate::git::As)> {
    let (dir, protect, git) = git_place(places, origin, tab)?;
    let who = git
        .to_git(sign_in, &|k| caps.secret_value(k).ok())
        .map_err(mlua::Error::runtime)?;
    Ok((dir, protect, who))
}

/// The GitHub repository a tab works in, and a connection signed in as the
/// git account its project chose
fn github_hub(
    places: &RefCell<Vec<TabPlace>>,
    origin: &Cell<usize>,
    tab: &Value,
    caps: &Caps,
) -> mlua::Result<(crate::github::Repo, crate::github::Hub)> {
    let (dir, _, git) = git_place(places, origin, tab)?;
    let (repo, token) = crate::github::target(&dir, &git, &|k| caps.secret_value(k).ok())
        .map_err(|e| mlua::Error::runtime(format!("{e:#}")))?;
    Ok((repo, crate::github::Hub::new(token)))
}

/// Which machine a tab is on, for the file commands.
///
/// Named the same way a repository is named -- by the tab that sits there --
/// so that `sftp_put("prod", ...)` and `git_commit("prod", ...)` read alike and
/// neither needs a second thing to register. A tab that is not a remote one
/// says so plainly, because "nothing happened" is the worst possible answer
/// The machine a tab reaches, and how far a command told that tab may go on
/// either end. Answered together because they are one fact about the tab, and
/// looking them up apart is how the fence comes to be read off one tab and
/// applied to another
fn reach_of(
    places: &RefCell<Vec<TabPlace>>,
    origin: &Cell<usize>,
    tab: &Value,
) -> mlua::Result<(crate::elsewhere::Elsewhere, crate::transfer::Fences)> {
    let list = places.borrow();
    let index = match tab {
        Value::Nil => origin.get(),
        other => {
            let keys: Vec<TabKey> = list.iter().map(|p| p.key.clone()).collect();
            tab_ref_of(other)?.resolve(&keys).unwrap_or(0)
        }
    };
    let place = list
        .get(index.wrapping_sub(1))
        .filter(|p| p.remote.is_some())
        .ok_or_else(|| mlua::Error::runtime(crate::i18n::t("err.hooks.not_remote")))?;
    Ok((
        place.remote.clone().expect("filtered on being there"),
        crate::transfer::Fences {
            here: (!place.dir.as_os_str().is_empty()).then(|| place.dir.clone()),
            there: place.remote_dir.clone(),
        },
    ))
}

/// The same folder, with the branches it will not take a direct commit onto.
///
/// Asked together because they are answered together: which repository a tab
/// sits in and what that project guards are both facts about the folder behind
/// the tab, and looking them up separately is how the two come to disagree
fn git_place(
    places: &RefCell<Vec<TabPlace>>,
    origin: &Cell<usize>,
    tab: &Value,
) -> mlua::Result<(std::path::PathBuf, Vec<String>, crate::config::GitUse)> {
    let list = places.borrow();
    let index = match tab {
        Value::Nil => origin.get(),
        other => {
            let keys: Vec<TabKey> = list.iter().map(|p| p.key.clone()).collect();
            tab_ref_of(other)?.resolve(&keys).unwrap_or(0)
        }
    };
    let Some(place) = index.checked_sub(1).and_then(|i| list.get(i)) else {
        return Err(mlua::Error::runtime(crate::i18n::t("err.git.no_tab")));
    };
    // A tab that is nowhere carries an empty path rather than the app's own
    // folder, so that "no folder" is said plainly instead of quietly answering
    // about whatever repository this app happens to be running from
    if place.dir.as_os_str().is_empty() {
        return Err(mlua::Error::runtime(crate::i18n::t("err.git.no_tab")));
    }
    // Where the folder is, said to git before git is asked about it: a
    // folder on another machine has its git there (see `git::there`)
    crate::git::there(&place.dir, place.remote.as_ref());
    let root = crate::git::root(&place.dir).map_err(|e| mlua::Error::runtime(e.to_string()))?;
    Ok((root, place.protect.clone(), place.git.clone()))
}

/// The file job a script's file command names: `a` and `b` are the paths, in
/// the order the command takes them
fn file_job_of(act: &str, a: String, b: String, over: bool) -> anyhow::Result<crate::ssh::FileJob> {
    use crate::ssh::FileJob;
    Ok(match act {
        "ls" => FileJob::List { path: a },
        "stat" => FileJob::Stat { path: a },
        "read" => FileJob::Read { path: a },
        "mkdir" => FileJob::MakeDir { path: a },
        "rm" => FileJob::Remove { path: a },
        "rename" => FileJob::Rename { from: a, to: b },
        "get" => FileJob::Get { from: a, to: b.into(), overwrite: over },
        "put" => FileJob::Put { from: a.into(), to: b, overwrite: over },
        other => anyhow::bail!(crate::i18n::tp("err.hooks.unknown_yield", &[("other", other)])),
    })
}

/// One sentence out of what Lua said, for a screen rather than a log.
///
/// The same trimming the git panel does to a primitive's error: the marks of
/// where it came from -- "runtime error:" in front, a traceback behind -- belong
/// in the log, not in front of somebody waiting for a commit message
fn plain_lua_error(said: &str) -> String {
    let said = said
        .split("stack traceback:")
        .next()
        .unwrap_or(said)
        .trim()
        .trim_start_matches("runtime error:")
        .trim();
    // `error("...")` puts where it was raised in front -- `[string "snippet"]:9: `
    // -- which is the code's address, not anything the person can act on. The
    // log keeps the whole of it
    let place = said.strip_prefix("[string \"").and_then(|rest| {
        let (_, after) = rest.split_once("\"]:")?;
        let (line, msg) = after.split_once(':')?;
        line.chars().all(|c| c.is_ascii_digit()).then_some(msg)
    });
    place.unwrap_or(said).trim().to_string()
}

/// A tab line put on the desk, as `open_tab` and `open_ai_tab` both do: in the
/// folder it names, or the caller's own, through the same door the tab bar's
/// + uses. Answers the id it went in under, the folder, and the machine
fn open_line(
    lua: &mlua::Lua,
    mut line: serde_json::Map<String, serde_json::Value>,
    c: &Rc<RefCell<Vec<Command>>>,
    o: &Rc<Cell<usize>>,
    pl: &Rc<RefCell<Vec<TabPlace>>>,
    dk: &Rc<RefCell<Option<String>>>,
) -> mlua::Result<Table> {
    let fail = |key: &str, vars: &[(&str, &str)]| mlua::Error::runtime(crate::i18n::tp(key, vars));
    // Where it works is said beside the line, not in it: the settings file
    // says it by which folder the line is in, and by which machine that
    // folder is on
    let text = |v: Option<serde_json::Value>, key: &str| match v {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::String(f)) if !f.trim().is_empty() => Ok(Some(f.trim().to_string())),
        Some(_) => Err(fail(key, &[])),
    };
    let folder = text(line.shift_remove("folder"), "err.tab_add.folder_type")?
        .map(|f| crate::config::resolve_folder_cwd(&f));
    let host = text(line.shift_remove("host"), "err.tab_add.host_type")?;
    let line = serde_json::Value::Object(line);
    let cfg = serde_json::from_value::<crate::config::TabConfig>(line.clone())
        .map_err(|e| fail("err.tab_add.bad_line", &[("why", &e.to_string())]))?;
    if cfg.command.argv().is_empty() {
        return Err(fail("err.tab_add.no_command", &[]));
    }
    // Left unsaid, it is the caller's own folder -- and the answer says which
    // that was, so nothing is decided out of sight. A caller in no folder has
    // to say one
    let (folder, host) = match folder {
        Some(f) => (f, host),
        None => o
            .get()
            .checked_sub(1)
            .and_then(|i| pl.borrow().get(i).map(|p| (p.dir.clone(), p.host.clone())))
            .filter(|(d, _)| !d.as_os_str().is_empty())
            .ok_or_else(|| fail("err.tab_add.which_folder", &[]))?,
    };
    let desk = dk.borrow().clone().ok_or_else(|| fail("err.tab_add.no_desk_yet", &[]))?;
    let (id, uid) = crate::config::add_tab_with_uid_at(
        &crate::config::config_file_path(),
        &desk,
        line,
        Some(&folder),
        host.as_deref(),
        crate::config::NewFolder::Refused,
    )
    .map_err(mlua::Error::runtime)?;
    c.borrow_mut().push(Command::OpenedTab { id: id.clone(), uid: uid.clone() });
    let out = lua.create_table()?;
    out.set("id", id)?;
    // Who it is, for the app's own bookkeeping (a job that opened it). Taken
    // off the answer before an AI sees it: what an AI calls a tab is its id
    out.set("uid", uid)?;
    out.set("folder", folder.display().to_string())?;
    out.set("host", host)?;
    Ok(out)
}

/// The one place a refusal is decided, said, and written down.
///
/// Said: the caller gets a sentence naming the command and who it was closed
/// to, because an AI that is refused in silence simply stalls and nobody ever
/// learns why. Written down: the refusal goes to `logs/hooks.log`, so the
/// person finds out without having to be watching the tab at the time
fn permit(name: &str, caps: &Caps, who: crate::grants::Subject) -> mlua::Result<()> {
    if caps.allows(name, who) {
        return Ok(());
    }
    let who_text = crate::i18n::t(&format!("grant.who.{}", who.id()));
    crate::append_hook_log(&format!("refused {name} ({})", who.id()));
    Err(mlua::Error::runtime(crate::i18n::tp(
        "err.hooks.not_permitted",
        &[("name", name), ("who", &who_text)],
    )))
}

/// Put the permission table in front of every function the table holds.
///
/// Applied once, to the finished table, so it covers what Rust registered and
/// what the prelude defined without either having to remember. Wrapping rather
/// than removing is deliberate: a command that is switched off answers with a
/// sentence, where a missing one would only say "attempt to call a nil value".
///
/// It also makes the unwalled evaluator safe to hand out: code run through
/// `lua` calls these same wrappers, in the same name, so switching it on for an
/// AI widens what it can *write*, never what it can *reach*.
fn guard_table(
    lua: &mlua::Lua,
    caps: &Caps,
    subject: &Rc<Cell<crate::grants::Subject>>,
) -> mlua::Result<()> {
    let sh: Table = lua.globals().get("shikisha")?;
    let c = Caps::clone(caps);
    let who = Rc::clone(subject);
    let ask = lua.create_function(move |_, name: String| permit(&name, &c, who.get()))?;
    // The wrapper is written in Lua, not in Rust, and that is not a style
    // choice: `wait` and `sleep` suspend the thread they are running in, and a
    // Rust function in the middle of that call is a wall a yield cannot cross.
    // A Lua closure that tail-calls the original is transparent to all of it --
    // yields, several return values, everything
    let wrap: mlua::Function = lua
        .load(
            r#"
local ask = ...
return function(sh)
  for name, fn in pairs(sh) do
    if type(fn) == "function" then
      sh[name] = function(...) ask(name) return fn(...) end
    end
  end
end
"#,
        )
        .call(ask)?;
    wrap.call::<()>(sh)?;
    Ok(())
}

fn run_scoped(
    lua: &mlua::Lua,
    caps: &Caps,
    subject: &Rc<Cell<crate::grants::Subject>>,
    browser: &str,
    code: &str,
) -> mlua::Result<(Value, Value)> {
    let env = build_sandbox_env(lua, caps, subject, browser)?;
    let func = compile_repl(lua, env, "ai-lua", code);
    match func.and_then(|f| f.call::<MultiValue>(())) {
        Ok(vals) => {
            let mut out = String::new();
            for (i, v) in vals.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                stringify_lua(v, 3, &mut out);
            }
            // A lone `nil` return says nothing worth relaying
            if out.is_empty() || out == "nil" {
                Ok((Value::Nil, Value::Nil))
            } else {
                Ok((Value::Nil, Value::String(lua.create_string(&out)?)))
            }
        }
        Err(e) => Ok((
            Value::String(lua.create_string(e.to_string())?),
            Value::Nil,
        )),
    }
}

/// Build the sandbox's `_ENV`. Contains only safe standard functions plus a restricted shikisha table
fn build_sandbox_env(
    lua: &mlua::Lua,
    caps: &Caps,
    subject: &Rc<Cell<crate::grants::Subject>>,
    browser: &str,
) -> mlua::Result<Table> {
    let env = lua.create_table()?;
    // Copy over only the safe standard functions. load/require/os/io/debug/coroutine/getmetatable etc. are excluded
    let g = lua.globals();
    for name in [
        "assert", "error", "ipairs", "pairs", "next", "pcall", "xpcall", "select", "tonumber",
        "tostring", "type", "string", "table", "math",
    ] {
        if let Ok(v) = g.get::<Value>(name) {
            env.set(name, v)?;
        }
    }
    let sh = room_verbs(lua, caps, subject, Some(browser))?;
    // Anything the catalog marks as part of this room, taken from the outside
    // table as it stands. Browser verbs are bound in `room_verbs` with a page
    // guard of their own; this is how a command with no page to guard (a
    // query, say) joins the vocabulary by being marked rather than by being
    // written twice
    let outside: Table = lua.globals().get("shikisha")?;
    for c in crate::grants::CATALOG.iter().filter(|c| c.scoped) {
        if sh.contains_key(c.name)? {
            continue;
        }
        if let Ok(Value::Function(f)) = outside.get::<Value>(c.name) {
            sh.set(c.name, f)?;
        }
    }
    // In the one-line Lua the AI writes, calling by bare name
    // (browser_go(...)) reads naturally. Place the same functions as
    // shikisha.* directly on the sandbox env's bare globals too (this adds
    // no new capability — it's just an alias for the same function). This
    // also matches how the prompt describes them
    for pair in sh.pairs::<String, Value>() {
        let (k, v) = pair?;
        env.set(k, v)?;
    }
    env.set("shikisha", sh)?;
    Ok(env)
}

/// The page verbs, each bound once: to one page for the room an AI's Lua runs
/// in (`allowed`), or to any page for the outside table (`None`), which takes
/// the ones it has no version of its own of.
///
/// One set for both, because the built-in page drivers run in the outside
/// table and call the same verbs the room hands an AI. Bound only in the room,
/// `browser_elements`, `browser_settle`, `browser_scroll`, `browser_select`
/// and the model questions were nil where the words run looked for them, and
/// the run stopped at its first move with "the page could not be read"
fn room_verbs(
    lua: &mlua::Lua,
    caps: &Caps,
    subject: &Rc<Cell<crate::grants::Subject>>,
    allowed: Option<&str>,
) -> mlua::Result<Table> {
    let sh = lua.create_table()?;
    let allowed: Option<String> = allowed.map(str::to_string);
    // Check whether the called browser name matches the one allowed for this rally
    fn guard(name: &str, allowed: &Option<String>) -> mlua::Result<()> {
        match allowed {
            Some(only) if name != only => Err(mlua::Error::runtime(crate::i18n::tp(
                "err.hooks.browser_not_allowed",
                &[("name", name), ("allowed", only)],
            ))),
            _ => Ok(()),
        }
    }
    macro_rules! bind {
        ($n:literal, $args:ty, |$lua:ident, $c:ident, $a:ident, $p:pat_param| $body:expr) => {{
            let $c = Caps::clone(caps);
            let $a = allowed.clone();
            // The same permission table the outside table is behind. This is a
            // narrower room, not a second set of rules: the table says who may
            // call a command at all, and this room says "on one page, and only
            // these verbs"
            let permitted = Caps::clone(caps);
            let who = Rc::clone(subject);
            sh.set(
                $n,
                lua.create_function(move |$lua, $p: $args| {
                    let _ = &$lua;
                    permit($n, &permitted, who.get())?;
                    $body
                })?,
            )?;
        }};
    }
    bind!("browser_open", (String, String, Option<String>, Option<bool>), |lua_, c, al, (name, url, profile, private)| {
        guard(&name, &al)?;
        c.automation_url(&url).map_err(|e| mlua::Error::runtime(e.to_string()))?;
        let prof = shikisha_shared::BrowserProfile::new(
            profile.as_deref().unwrap_or_default(),
            private.unwrap_or(false),
        );
        c.browser_open(&name, &url, prof)
            .map_err(|e| mlua::Error::runtime(e.to_string()))?;
        c.push_replay(format!("browser_open({}, {})", lua_str(&name), lua_str(&url)));
        Ok(())
    });
    bind!("browser_go", (String, String, Option<String>), |lua_, c, al, (name, what, url)| {
        guard(&name, &al)?;
        let go = go_of(&what, url.clone())?;
        if let shikisha_shared::Go::To(ref url) = go {
            c.automation_url(url).map_err(|e| mlua::Error::runtime(e.to_string()))?;
        }
        c.browser_go(&name, go)
            .map_err(|e| mlua::Error::runtime(e.to_string()))?;
        let mut line = format!("browser_go({}, {}", lua_str(&name), lua_str(&what));
        if let Some(u) = &url {
            line.push_str(&format!(", {}", lua_str(u)));
        }
        line.push(')');
        c.push_replay(line);
        Ok(())
    });
    bind!("browser_find", (String, Value), |lua_, c, al, (name, sel)| {
        guard(&name, &al)?;
        c.browser_find(&name, &sel_of(&sel)?)
            .map(|s| s.to_string())
            .map_err(|e| mlua::Error::runtime(e.to_string()))
    });
    // Click/fill return two values: the state, and — on the {ref=N} path —
    // an echo of what was really operated on. A wrong ref number answers
    // for itself instead of failing silently. Each executed op is also
    // journaled in its durable spelling for replay.lua (a ref becomes the
    // anchor of the element it touched; digest never appears in a replay)
    bind!("browser_click", (String, Value, Option<Table>), |lua_, c, al, (name, sel, opts)| {
        guard(&name, &al)?;
        let sel = sel_of(&sel)?;
        let rep = c
            .browser_click(&name, &sel)
            .map_err(|e| mlua::Error::runtime(e.to_string()))?;
        match sel_replay(&sel, &rep.anchor) {
            Some(s) => c.push_replay(format!("browser_click({}, {})", lua_str(&name), s)),
            None => c.push_replay(format!(
                "-- click ({}): {}",
                crate::i18n::t("replay.no_anchor"),
                rep.echo.clone().unwrap_or_default()
            )),
        }
        Ok((check("browser_click", rep.state.as_str(), &opts)?, rep.echo))
    });
    bind!("browser_fill", (String, Value, String, Option<Table>), |lua_, c, al, (name, sel, value, opts)| {
        guard(&name, &al)?;
        let sel = sel_of(&sel)?;
        let rep = c
            .browser_fill(&name, &sel, &value)
            .map_err(|e| mlua::Error::runtime(e.to_string()))?;
        match sel_replay(&sel, &rep.anchor) {
            Some(s) => c.push_replay(format!(
                "browser_fill({}, {}, {})",
                lua_str(&name),
                s,
                lua_str(&value)
            )),
            None => c.push_replay(format!(
                "-- fill ({}): {}",
                crate::i18n::t("replay.no_anchor"),
                rep.echo.clone().unwrap_or_default()
            )),
        }
        Ok((check("browser_fill", rep.state.as_str(), &opts)?, rep.echo))
    });
    // Ask a model to decide between answers that are spelled out for it, and
    // get back which one and how sure it was. The whole point is that the
    // caller writes this once: a service built for choosing and an ordinary
    // conversational model both answer it, and only the speed differs
    bind!("ai_choose", Table, |lua_, c, _al, spec| {
        let model: Option<String> = spec.get("model").ok();
        let ask = serde_json::json!({
            "state": lua_to_json(&spec.get::<Value>("state").unwrap_or(Value::Nil)),
            "questions": lua_to_json(&spec.get::<Value>("questions").unwrap_or(Value::Nil)),
        });
        let out = c
            .ai_choose(model.as_deref(), &ask)
            .map_err(|e| mlua::Error::runtime(e.to_string()))?;
        json_to_lua(lua_, &out)
    });
    // Ask a model for words. `shape` (a JSON Schema) makes the answer a shape
    // instead of a paragraph, which is how a field value or an extracted
    // record comes back usable rather than wrapped in pleasantries
    bind!("ai_text", Table, |lua_, c, _al, spec| {
        let model: Option<String> = spec.get("model").ok();
        let system: Option<String> = spec.get("system").ok();
        let prompt: String = spec.get("prompt").unwrap_or_default();
        let shape = match spec.get::<Value>("shape") {
            Ok(Value::Nil) | Err(_) => None,
            Ok(v) => Some(lua_to_json(&v)),
        };
        c.ai_text(model.as_deref(), &prompt, system.as_deref(), shape.as_ref())
            .map_err(|e| mlua::Error::runtime(e.to_string()))
    });
    // A native dropdown is not a menu drawn on the page: clicking one opens
    // something the page cannot see into, so it gets its own verb. The value
    // is the text a person reads ("Economy"), not the value attribute
    bind!("browser_select", (String, Value, String, Option<Table>), |lua_, c, al, (name, sel, value, opts)| {
        guard(&name, &al)?;
        let sel = sel_of(&sel)?;
        let rep = c
            .browser_select(&name, &sel, &value)
            .map_err(|e| mlua::Error::runtime(e.to_string()))?;
        match sel_replay(&sel, &rep.anchor) {
            Some(s) => c.push_replay(format!(
                "browser_select({}, {}, {})",
                lua_str(&name),
                s,
                lua_str(&value)
            )),
            None => c.push_replay(format!(
                "-- select ({}): {}",
                crate::i18n::t("replay.no_anchor"),
                rep.echo.clone().unwrap_or_default()
            )),
        }
        Ok((check("browser_select", rep.state.as_str(), &opts)?, rep.echo))
    });
    // Scroll by screenfuls. Without a selector the page moves; with one, the
    // box that selector names moves instead. The second return value says how
    // far it actually went, so "there is more" and "that was the end" are
    // different answers rather than the same silence
    bind!("browser_scroll", (String, Value, Option<Value>), |lua_, c, al, (name, amount, sel)| {
        guard(&name, &al)?;
        let amount = match &amount {
            Value::String(s) => serde_json::Value::String(s.to_str()?.to_string()),
            Value::Integer(i) => serde_json::json!(*i),
            Value::Number(n) => serde_json::json!(*n),
            _ => return Err(mlua::Error::runtime(crate::i18n::t("err.browser.scroll_amount"))),
        };
        let sel = match sel {
            Some(Value::Nil) | None => None,
            Some(v) => Some(sel_of(&v)?),
        };
        let (state, how_far) = c
            .browser_scroll(&name, sel.as_ref(), &amount)
            .map_err(|e| mlua::Error::runtime(e.to_string()))?;
        // How far to go, spelled the way Lua would have said it
        let far = match &amount {
            serde_json::Value::String(s) => lua_str(s),
            other => other.to_string(),
        };
        match sel.as_ref().map(|s| sel_replay(s, &None)) {
            // The page itself: nothing to address, so the line is complete
            None => c.push_replay(format!("browser_scroll({}, {})", lua_str(&name), far)),
            Some(Some(spelled)) => c.push_replay(format!(
                "browser_scroll({}, {}, {})",
                lua_str(&name),
                far,
                spelled
            )),
            // A ref with nothing durable behind it: the journal says so
            // rather than writing a line that would scroll the wrong thing
            Some(None) => c.push_replay(format!(
                "-- scroll ({})",
                crate::i18n::t("replay.no_anchor")
            )),
        }
        Ok((state.as_str().to_string(), how_far))
    });
    // Wait for the page to stop reacting to the last move, rather than
    // sleeping a fixed amount and hoping. Returns how many milliseconds it
    // waited and whether the page really went still
    bind!("browser_settle", (String, Option<Table>), |lua_, c, al, (name, opts)| {
        guard(&name, &al)?;
        let expect = opts
            .as_ref()
            .and_then(|t| t.get::<String>("expect").ok())
            .unwrap_or_else(|| "quiet".to_string());
        let cap = opts
            .as_ref()
            .and_then(|t| t.get::<u64>("ms").ok())
            .unwrap_or(1_200);
        // How long to wait for the page to react at all before believing it
        // never will. The page's own default, said in one place
        let first = opts
            .as_ref()
            .and_then(|t| t.get::<u64>("first").ok())
            .unwrap_or(300);
        let (ms, why) = c
            .browser_settle(&name, &expect, cap, first)
            .map_err(|e| mlua::Error::runtime(e.to_string()))?;
        Ok((ms, why))
    });
    // Press a single named key (enter/tab/escape/…) on the focused element.
    // browser_fill only sets a value; this is how the AI submits a form or
    // runs a search: fill the box, then browser_press(BR, "enter").
    bind!("browser_press", (String, String), |lua_, c, al, (name, key)| {
        guard(&name, &al)?;
        c.browser_press(&name, &key)
            .map_err(|e| mlua::Error::runtime(e.to_string()))?;
        c.push_replay(format!("browser_press({}, {})", lua_str(&name), lua_str(&key)));
        Ok(())
    });
    // Fill a field with a secret value. The script names the secret; Rust
    // finds it, checks the page is the site that password belongs to, and
    // types it. The AI never sees the value (only the state is returned)
    let who_fill = Rc::clone(subject);
    bind!("browser_fill_secret", (String, Value, String), |lua_, c, al, (name, sel, secret_key)| {
        guard(&name, &al)?;
        let sel = sel_of(&sel)?;
        // The echo names only the field (attributes), never its value —
        // still safe to relay for a secret fill. The journal keeps the key
        // NAME, exactly like the human recorder does
        let rep = c
            .browser_fill_secret(&name, &sel, &secret_key, who_fill.get())
            .map_err(|e| mlua::Error::runtime(e.to_string()))?;
        if let Some(s) = sel_replay(&sel, &rep.anchor) {
            c.push_replay(format!(
                "browser_fill_secret({}, {}, {})",
                lua_str(&name),
                s,
                lua_str(&secret_key)
            ));
        }
        Ok((rep.state.as_str().to_string(), rep.echo))
    });
    // Set up basic auth (the credential comes from the desk's own
    // secrets, and the value never reaches the AI)
    let who_auth = Rc::clone(subject);
    bind!("browser_auth", (String, String), |lua_, c, al, (name, secret_key)| {
        guard(&name, &al)?;
        c.browser_auth(&name, &secret_key, who_auth.get())
            .map_err(|e| mlua::Error::runtime(e.to_string()))
    });
    bind!("browser_text", (String, Value), |lua_, c, al, (name, sel)| {
        guard(&name, &al)?;
        // The read result goes to the AI, so redact any known secret values
        c.browser_text(&name, &sel_of(&sel)?)
            .map(|o| o.map(|s| c.redact(&s)))
            .map_err(|e| mlua::Error::runtime(e.to_string()))
    });
    bind!("browser_html", String, |lua_, c, al, name| {
        guard(&name, &al)?;
        c.browser_html(&name)
            .map(|h| c.redact(&h))
            .map_err(|e| mlua::Error::runtime(e.to_string()))
    });
    // The page distilled to its operable elements, each numbered for
    // {ref=N} clicks/fills. The intended first move on any new page
    bind!("browser_digest", String, |lua_, c, al, name| {
        guard(&name, &al)?;
        c.browser_digest(&name)
            .map(|s| c.redact(&s))
            .map_err(|e| mlua::Error::runtime(e.to_string()))
    });
    // The same reading as browser_digest, as a table: one row per element,
    // carrying its number, what it is, what it says, and which verbs apply.
    // For automation that builds a question out of the page rather than
    // showing it to somebody
    bind!("browser_elements", String, |lua_, c, al, name| {
        guard(&name, &al)?;
        let rows = c
            .browser_elements(&name)
            .map_err(|e| mlua::Error::runtime(e.to_string()))?;
        json_to_lua(lua_, &rows)
    });
    bind!("browser_fetch", (String, String, Option<Table>), |lua_, c, al, (name, url, opts)| {
        guard(&name, &al)?;
        let json = c
            .browser_fetch(&name, &url, &fetch_opts_json(&opts))
            .map_err(|e| mlua::Error::runtime(e.to_string()))?;
        // Even if secrets appear in the body/headers, redact them before they reach the AI
        let json = c.redact(&json);
        let v: serde_json::Value =
            serde_json::from_str(&json).map_err(|e| mlua::Error::runtime(e.to_string()))?;
        json_to_lua(lua_, &v)
    });
    // Sign in once, save it, load it forever. The count comes back so a rally
    // can tell an empty save (nothing was logged in) from a real one
    bind!("browser_state_save", (String, String), |lua_, c, al, (name, label)| {
        guard(&name, &al)?;
        let n = c.browser_state_save(&name, &label)
            .map_err(|e| mlua::Error::runtime(e.to_string()))?;
        c.push_replay(format!("browser_state_save({}, {})", lua_str(&name), lua_str(&label)));
        Ok(n)
    });
    bind!("browser_state_load", (String, String), |lua_, c, al, (name, label)| {
        guard(&name, &al)?;
        c.browser_state_load(&name, &label)
            .map_err(|e| mlua::Error::runtime(e.to_string()))?;
        c.push_replay(format!("browser_state_load({}, {})", lua_str(&name), lua_str(&label)));
        Ok(())
    });
    // Take a picture of the page and save it; returns the file path
    bind!("browser_snapshot", (String, String), |lua_, c, al, (name, label)| {
        guard(&name, &al)?;
        let path = c.browser_snapshot(&name, &label)
            .map_err(|e| mlua::Error::runtime(e.to_string()))?;
        c.push_replay(format!("browser_snapshot({}, {})", lua_str(&name), lua_str(&label)));
        Ok(path)
    });
    bind!("browser_ask", (String, String, Option<String>), |lua_, c, al, (name, text, label)| {
        guard(&name, &al)?;
        c.browser_ask(&name, &text, label.as_deref().unwrap_or("OK"))
            .map_err(|e| mlua::Error::runtime(e.to_string()))
    });
    bind!("browser_unask", String, |lua_, c, al, name| {
        guard(&name, &al)?;
        c.browser_unask(&name)
            .map_err(|e| mlua::Error::runtime(e.to_string()))
    });
    bind!("browser_pressed", String, |lua_, c, al, name| {
        guard(&name, &al)?;
        c.browser_pressed(&name)
            .map_err(|e| mlua::Error::runtime(e.to_string()))
    });
    // The alert, confirm or prompt the page has open: read with the page
    // alone, answered with "accept" (and a prompt's words) or "dismiss".
    // Whatever else is asked of the page while one is open fails saying so
    bind!("browser_dialog", (String, Option<String>, Option<String>), |lua_, c, al, (name, act, text)| {
        guard(&name, &al)?;
                let Some(d) = c.browser_dialog(&name, act.as_deref(), text.as_deref()).map_err(|e| mlua::Error::runtime(e.to_string()))? else {
                return Ok(mlua::Value::Nil);
            };
            let t = lua_.create_table()?;
            t.set("type", d.kind)?;
            t.set("message", d.message)?;
            t.set("default", d.preset)?;
            Ok(mlua::Value::Table(t))
    });
    // Only logging is allowed (so the AI can explain its own moves). No
    // other side effects. Even if the AI tries to log a secret value, it
    // gets redacted here
    {
        let c = Caps::clone(caps);
        sh.set(
            "log",
            lua.create_function(move |_, text: String| {
                crate::append_hook_log(&format!("[ai] {}", c.redact(&text)));
                Ok(())
            })?,
        )?;
    }
    Ok(sh)
}

/// Map a JSON value directly to a Lua value (so browser_fetch results can be
/// returned as a table, and so the external API can hand a call its arguments).
/// Objects become keyed tables, arrays become 1-indexed sequences
fn json_to_lua(lua: &mlua::Lua, v: &serde_json::Value) -> mlua::Result<Value> {
    Ok(match v {
        serde_json::Value::Null => Value::Nil,
        serde_json::Value::Bool(b) => Value::Boolean(*b),
        serde_json::Value::Number(n) => match n.as_i64() {
            Some(i) => Value::Integer(i),
            None => Value::Number(n.as_f64().unwrap_or(0.0)),
        },
        serde_json::Value::String(s) => Value::String(lua.create_string(s)?),
        serde_json::Value::Array(a) => {
            let t = lua.create_table()?;
            for (i, e) in a.iter().enumerate() {
                t.set(i + 1, json_to_lua(lua, e)?)?;
            }
            Value::Table(t)
        }
        serde_json::Value::Object(m) => {
            let t = lua.create_table()?;
            for (k, e) in m {
                t.set(k.as_str(), json_to_lua(lua, e)?)?;
            }
            Value::Table(t)
        }
    })
}

/// How to specify a tab. Index numbers change on reorder, so specifying by name is safer
#[derive(Debug, Clone)]
pub enum TabRef {
    Index(usize),
    Name(String),
}

/// How automation identifies a tab: by its id, and only by its id.
///
/// The name on screen is a label -- free to change, free to be the same as
/// another tab's -- so it was never something to send work to. It used to be
/// accepted as a fallback, and two tabs called "claude" meant whichever came
/// first in the list quietly received everything addressed to either, with no
/// error and a different answer after a reorder. Every tab is given an id on
/// the way in now (`config::settle_tab_ids`), so there is always one to use.
#[derive(Debug, Clone, Default)]
pub struct TabKey {
    /// `None` for a tab that somehow reached here without one, which is
    /// therefore a tab automation cannot reach -- the safe way round
    pub id: Option<String>,
}

impl TabKey {
    /// Whether this key is the one a person named. Public because the loop
    /// looks a panel up the same way Lua looks a tab up -- one rule for what a
    /// name means, not two
    pub fn matches(&self, s: &str) -> bool {
        self.id.as_deref() == Some(s)
    }
}

/// Where a tab works, and what that folder will not take a direct commit onto.
///
/// One row rather than two lists side by side: the folder and the rule about
/// it are read together every single time, and two lists kept in the same
/// order are two lists that can fall out of step
#[derive(Debug, Clone, Default)]
pub struct TabPlace {
    pub key: TabKey,
    /// The tab's working folder. Empty for a tab that is in none
    pub dir: std::path::PathBuf,
    /// The machine it is on, for a tab whose terminal is not on this one. The
    /// file commands are told a tab and reach this
    pub remote: Option<crate::elsewhere::Elsewhere>,
    /// The folder on that machine this tab was given. Empty means it was given
    /// none, and then there is nothing for a path to be outside of
    pub remote_dir: String,
    /// The machine the folder is on, by the name the settings give it: `None`
    /// for this one. What `open_tab` adds beside a tab by: the path alone can
    /// be a folder on two machines
    pub host: Option<String>,
    /// The branches this folder guards, already settled by the settings
    pub protect: Vec<String>,
    /// The git account chosen for it: on a git tab, the tab's own; beside a
    /// folder, its project's
    pub git: crate::config::GitUse,
}

impl TabPlace {
    /// Its folder as a place key (see [`crate::uistate::place_key`]): the
    /// folder and the machine that folder is on
    pub fn place(&self) -> std::path::PathBuf {
        std::path::PathBuf::from(crate::uistate::place_key(self.host.as_deref(), &self.dir))
    }
}

impl TabRef {
    /// Resolve the actual (1-indexed) number from a tab list.
    /// A string spec is the tab's id -- see [`TabKey`] for why the name on
    /// screen is not accepted
    pub fn resolve(&self, keys: &[TabKey]) -> Option<usize> {
        match self {
            TabRef::Index(i) => (*i >= 1 && *i <= keys.len()).then_some(*i),
            TabRef::Name(s) => keys.iter().position(|k| k.matches(s)).map(|i| i + 1),
        }
    }
}

/// The panels the right-hand column can be opened on, by the names the board
/// page gives them (`SIDE_PANELS` in `shell.rs`)
pub const PANEL_NAMES: &[&str] = &["files", "git", "convo", "console", "picks", "ports"];

/// Operations requested from hooks to the Rust side. Executed by main
#[derive(Debug)]
pub enum Command {
    /// Send as a prompt to another tab (bracketed paste + Enter, inherits chain depth)
    SendPrompt {
        target: TabRef,
        text: String,
        origin: usize,
    },
    /// Send a raw key sequence (e.g. on_question auto-replies; sent as-is, unencoded)
    SendKeys { target: TabRef, keys: String },
    /// Place into the input field without sending (a human can add to it and send it themselves)
    DraftPrompt {
        target: TabRef,
        text: String,
        origin: usize,
    },
    /// Switch the displayed tab (spectator mode: lets a human watch the
    /// AI<->browser turns). 0 = the dashboard (INDEX)
    ShowTab { target: TabRef },
    /// Open the right-hand column on one of its panels and switch to it, the
    /// way a button that calls a panel up does (one of [`PANEL_NAMES`])
    ShowPanel { name: String },
    /// Put a line on a tab's screen for the person watching. Nothing is sent
    /// to the peer and nothing is expected back -- the counterpart of
    /// `SendPrompt` for a pane that must be told something without being asked
    /// anything
    Note { target: TabRef, text: String },
    /// A line about a run being driven from words, for the panel on the page
    /// it is driving. A browser tab has no screen to write a `Note` on -- the
    /// page is drawn over it -- so what is happening is said in the one strip
    /// the person is already looking at
    WordsNote { text: String, bad: bool },
    /// The rally's final result (an exit code and reason the AI produces by
    /// judging whether the goal was met). Written to data/last-result.json,
    /// the log, and the UI
    SetResult {
        code: i32,
        reason: String,
        origin: usize,
    },
    /// Notify a destination. `None` = the primary (config's primary_notify,
    /// or the single configured destination)
    Notify { dest: Option<String>, text: String },
    /// Restart a tab (recovery from an SSH disconnect or a CLI self-update).
    /// The conversation is carried over unless `fresh` asks for a clean one
    Restart { target: TabRef, fresh: bool },
    /// A tab `open_tab` has just written into the settings, by the automation
    /// name it went in under. The line is already written; this asks the loop
    /// to read the settings again, which is what starts the tab, and to hold
    /// work sent to that name until the tab is there to take it
    OpenedTab { id: String, uid: String },
    /// Close a tab through the same door as its ✕: a tab whose AI is working
    /// or asking is not closed without the person being asked
    CloseTab { target: TabRef },
    /// Rearrange the panes. One request, because they are one subject: the
    /// division of the screen belongs to the main loop, which owns the tree
    Pane(PaneOp),
    /// "The conversation running in this tab is <id>." Reported by the tab
    /// itself — from its own hook, or by anything else speaking for it — so the
    /// tab is `origin`, never a name the caller chose to give. `fresh`: it
    /// begins afresh; `started`: it begins because a program started up
    /// (`agenthook::Report::started`)
    SetSession { id: String, fresh: bool, started: bool, origin: usize },
    /// "I was just asked this." Reported by the tab itself, the same way as
    /// `SetSession`. What a folder's automatic name is written from
    ReportPrompt { text: String, from: Option<String>, sent_ms: u64, origin: usize },
    /// "This is what I am doing", from the program itself. The state dot is
    /// otherwise read off the screen, which is a guess -- a good one, and
    /// still a guess. A program that will say so outright is believed
    SetState { state: String, sent_ms: u64, from: Option<String>, origin: usize },
    /// "A helper of mine began / ended", from the program in the tab itself --
    /// a subagent it runs on the side, by the program's own id for it
    SetHelper { id: String, running: bool, from: Option<String>, origin: usize },
    /// "This is everything I still have running beside the conversation":
    /// the helpers by id, and whether anything else is still going
    SetRunning { helpers: Vec<String>, other: bool, from: Option<String>, origin: usize },
    ReportAsked { call: String, count: usize, from: Option<String>, sent_ms: u64, origin: usize },
    /// "This is what I am doing." The caller's own tab unless it names another
    /// — a build script run by hand is nobody's tab and still has something to
    /// say. An empty value takes the entry away, so finishing needs no second verb
    SetStatus { key: String, value: String, target: Option<TabRef>, origin: usize },
    /// "This is how far along I am." `None` takes the bar away
    SetProgress { value: Option<f32>, label: String, target: Option<TabRef>, origin: usize },
    Log(String),
}

/// What a pane request asks for. Each one is a Lua primitive of the same name,
/// so what is written and what happens are the same idea.
///
/// Deliberately NOT one command per compound gesture: "divide and put the
/// browser there" is `split_pane` followed by `show`, written by whoever wants
/// it. Two primitives compose; a fused `split_with_browser` would only ever be
/// the one arrangement somebody thought of first
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PaneOp {
    /// Divide the focused pane. The new half takes the surface nothing else shows
    Split(crate::layout::Dir),
    /// Close the focused pane. The tab behind it keeps running
    Close,
    /// Move focus to the neighbour in a direction
    Focus(crate::layout::Move),
    /// Put every divider back to even halves
    Equalize,
}

/// Read a direction the way a person would write it.
///
/// Both spellings of each axis are taken: "right" is what you mean, "row" is
/// what the tree calls it, and refusing either would be pedantry
fn split_dir_of(word: Option<String>) -> mlua::Result<crate::layout::Dir> {
    match word.unwrap_or_else(|| "right".into()).to_ascii_lowercase().as_str() {
        "right" | "row" | "side" => Ok(crate::layout::Dir::Row),
        "down" | "col" | "below" => Ok(crate::layout::Dir::Col),
        other => Err(mlua::Error::runtime(crate::i18n::tp(
            "err.hooks.split_dir",
            &[("other", other)],
        ))),
    }
}

fn move_dir_of(word: &str) -> mlua::Result<crate::layout::Move> {
    match word.to_ascii_lowercase().as_str() {
        "left" => Ok(crate::layout::Move::Left),
        "right" => Ok(crate::layout::Move::Right),
        "up" => Ok(crate::layout::Move::Up),
        "down" => Ok(crate::layout::Move::Down),
        other => Err(mlua::Error::runtime(crate::i18n::tp(
            "err.hooks.focus_dir",
            &[("other", other)],
        ))),
    }
}

/// Page state passed to browser hooks
#[derive(Clone)]
pub struct PageCtx {
    /// The screen's index (same number a human would press)
    pub index: usize,
    /// The name automation refers to it by
    pub id: String,
    /// The human-readable name
    pub name: String,
    pub url: String,
    /// Whether everything the page references has finished loading.
    /// false means "load hasn't fired yet, so this arrived at the DOM-only stage"
    pub complete: bool,
}

/// A snapshot of tab info passed to Lua when a hook fires
#[derive(Clone)]
pub struct TabCtx {
    pub index: usize,
    pub name: String,
    /// The automation name given in the settings, when there is one. This is the
    /// one handle that survives a rename, so it is what a hook should branch on
    /// ("is this the reviewer?") — the number shifts when tabs are reordered and
    /// the display name is the very thing a person changes. `nil` when unset
    pub id: Option<String>,
    pub state: String,
    pub profile: String,
    pub output: String,
    /// Depth of the automation chain. 0 = a conversation started by a human.
    /// Writing `if tab.chain_depth == 0 then return end` lets a hook ignore
    /// human-issued instructions
    pub chain_depth: u32,
    pub locked: bool,
    /// Whether this tab is a model bridge (API)
    pub is_model: bool,
    /// For a browser-brain model, its latest reply verbatim (exposed as
    /// `tab.reply`). The orchestrator pulls the ```lua block from this rather
    /// than `output`, whose screen copy is line-wrapped to the tab width and
    /// would split long URLs. None for CLI tabs and plain chat.
    pub reply: Option<String>,
}

/// Who `shikisha.ai_ask` puts its question to
enum AiAsk {
    /// An assistant AI on this machine, by name; None is the one chosen under
    /// Basic, or the first installed
    Cli(Option<String>),
    /// One of the desk's model connections
    Model(crate::bridge::ModelConn),
}

enum WaitKind {
    Sleep {
        deadline: Instant,
    },
    /// Waiting on an AI. The asking happens on a thread of its own,
    /// because it takes tens of seconds and the engine runs on the main loop --
    /// so the coroutine yields here and the loop keeps drawing until the answer
    /// arrives down this channel
    Ai {
        rx: std::sync::mpsc::Receiver<Result<String, String>>,
        deadline: Instant,
    },
    /// Waiting on a model's decision or its words (`ai_choose`, `ai_text`),
    /// asked on a thread of its own for the same reason. The answer is JSON:
    /// a decision is a table, words are a string
    Model {
        rx: std::sync::mpsc::Receiver<Result<serde_json::Value, String>>,
        deadline: Instant,
    },
    Screen {
        tab: usize,
        re: regex::Regex,
        deadline: Instant,
    },
    /// Waiting on a file on another machine. A transfer over a slow link takes
    /// as long as the link takes, and the engine runs on the main loop -- so it
    /// goes to a thread and the coroutine waits here, exactly as asking the AI
    /// does. Without this, one `sftp_put` stopped every tab on screen for as
    /// long as the file took
    File {
        /// Which command asked, because the answer is shaped to fit it
        act: String,
        rx: std::sync::mpsc::Receiver<Result<crate::ssh::FileAnswer, String>>,
        deadline: Instant,
    },
}

struct Pending {
    key: RegistryKey,
    hook: String,
    origin: usize,
    wait: WaitKind,
}

/// `browser_settle` for the outside table: the same wait, taken a slice at a
/// time with the program going on between slices.
///
/// Waiting for a page to stop moving is waiting on the page, and the page is
/// reached from the program's own loop. Taken whole, the wait held every tab
/// still for as long as it lasted -- a second and a half after each thing
/// typed, since the suggestions it waits for there never come on most forms.
/// The room keeps the whole wait: a rally's Lua is run straight through, not
/// as something that can stop in the middle.
///
/// The answer is the whole wait's: how long it took, and `still`,
/// `nothing_happened` or `gave_up`, as the page would have said it
const SLICED_SETTLE: &str = r#"
local once = shikisha.browser_settle
local SLICE_MS = 100
function shikisha.browser_settle(name, opts)
  opts = opts or {}
  local cap = opts.ms or 1200
  local grace = math.min(opts.first or 300, cap)
  local spent, moved = 0, false
  while true do
    local slice = math.min(SLICE_MS, cap - spent)
    if slice <= 0 then return spent, "gave_up" end
    -- The grace is the whole wait's, not each slice's: once it is used up,
    -- a slice leaves on the first quiet it sees
    local first = math.max(0, math.min(grace - spent, slice))
    local ms, why = once(name, { ms = slice, expect = opts.expect, first = first })
    -- A slice past the grace that ran out was a page still moving
    if why == "gave_up" and spent >= grace then moved = true end
    spent = spent + math.max(tonumber(ms) or 0, 1)
    if why == "still" then return spent, "still" end
    if why == "nothing_happened" then return spent, moved and "still" or "nothing_happened" end
    shikisha.sleep(0)
  end
end
"#;

const PRELUDE: &str = r#"
shikisha.__vars = {}
function shikisha.get_var(k) return shikisha.__vars[k] end
function shikisha.set_var(k, v) shikisha.__vars[k] = v end
-- Files on another machine. Each one hands the work over and stops there: the
-- transfer runs on a thread of its own and the window carries on drawing,
-- exactly the way asking the AI does. Written here rather than in Rust because
-- only a Lua function can stop in the middle.
--
-- Two values come back: what was wanted, and why it is not there. The second is
-- raised, so a script reads the first and nothing else
local function file(act, tab, a, b, opts)
  local got, err = coroutine.yield({
    op = "file", act = act, tab = tab, a = a, b = b,
    overwrite = opts ~= nil and opts.overwrite == true,
  })
  if err then error(err, 0) end
  return got
end
function shikisha.sftp_ls(tab, path) return file("ls", tab, path) end
-- ...and this machine's side of the same transfer. Told the same tab and fenced
-- by the same folder, so a walk written for one side reads the same written for
-- the other. It touches no network, but it is answered here so that "which
-- folder may I see" has one answer for both ends of a transfer
function shikisha.sftp_ls_here(tab, rel) return file("ls_here", tab, rel) end
function shikisha.sftp_stat(tab, path) return file("stat", tab, path) end
function shikisha.sftp_read(tab, path) return file("read", tab, path) end
function shikisha.sftp_mkdir(tab, path) return file("mkdir", tab, path) end
function shikisha.sftp_rm(tab, path) return file("rm", tab, path) end
function shikisha.sftp_rename(tab, from, to) return file("rename", tab, from, to) end
function shikisha.sftp_get(tab, from, to, opts) return file("get", tab, from, to, opts) end
function shikisha.sftp_put(tab, from, to, opts) return file("put", tab, from, to, opts) end
-- Several of the commands above at once, over one connection rather than one
-- each. Each job is written the way the command alone takes it --
-- { "put", from, to, overwrite = true }, { "mkdir", path }, { "ls", path } --
-- and run in the order given; one that fails does not stop the rest. What
-- comes back says how each went, in its place: { ok = true, value = ... } or
-- { ok = false, error = why }
function shikisha.sftp_each(tab, jobs)
  local got, err = coroutine.yield({ op = "file", act = "each", tab = tab, jobs = jobs })
  if err then error(err, 0) end
  return got
end
-- Wait until the state changes (built from state + sleep, so it's implemented on the Lua side)
function shikisha.wait_state(tab, want, timeout_ms)
  local left = timeout_ms or 60000
  while left > 0 do
    if shikisha.state(tab) == want then return true end
    shikisha.sleep(200)
    left = left - 200
  end
  return false
end
-- Whichever comes first wins: the page reaching a state, a human pressing
-- the button, or a timeout.
-- Always show the button: so it doesn't get stuck if the selector misses
function shikisha.browser_wait(name, opts)
  opts = opts or {}
  local left = opts.timeout_ms or 300000
  local step = 300
  if opts.ask then
    shikisha.browser_ask(name, opts.ask, opts.label or shikisha.t("agent.browser.wait.label"))
  end
  while left > 0 do
    if opts.selector then
      -- Looked for with the bar still to be taken away if looking fails (the
      -- page went, or opened an alert, confirm or prompt): a bar left up
      -- would ask the person about something that is no longer waiting
      local ok, found = pcall(shikisha.browser_find, name, opts.selector)
      if not ok then
        if opts.ask then pcall(shikisha.browser_unask, name) end
        error(found, 0)
      end
      if found == "visible" then
        if opts.ask then shikisha.browser_unask(name) end
        return "selector"
      end
    end
    if opts.ask and shikisha.browser_pressed(name) then
      shikisha.browser_unask(name)
      return "button"
    end
    shikisha.sleep(step)
    left = left - step
  end
  if opts.ask then shikisha.browser_unask(name) end
  return "timeout"
end
-- What a tab is asked to promise while it holds a turn. Handed over once, with
-- the opening instruction -- not every turn, because four lines repeated on
-- every hand-over cost tokens on every hand-over, and rules an agent reads
-- twenty times are rules it stops reading.
--
-- One text in one place: every orchestrator hands over the same promises, and
-- so does anyone writing their own. Each line exists because of a way a chain
-- actually stops: a prompt nobody can answer, a second "done" that ends the
-- next turn as well, a report with nothing in it, and work nobody asked for.
--
-- The promises are in English, as every instruction to a model is; what the
-- agent writes for a person is in the language of the screen
function shikisha.contract()
  return table.concat({
    shikisha.t("agent.contract.ask"),
    shikisha.t("agent.contract.once"),
    shikisha.t("agent.contract.summary"),
    shikisha.t("agent.contract.wait"),
    shikisha.tf("agent.contract.language", { language = shikisha.t("lang.self") }),
  }, "\n")
end
function shikisha.wait(tab, pattern, timeout_ms)
  local idx = (type(tab) == "table") and tab.index or tab
  return coroutine.yield({ op = "wait", tab = idx, pattern = pattern, timeout_ms = timeout_ms or 10000 })
end
-- Ask the assistant AI (the one in Settings > Basic) and get its answer back.
-- Written as a yield so the app keeps running while it thinks: everything else
-- -- other tabs, the screen, this hook's own siblings -- carries on.
-- opts.light asks for a short answer as cheaply as the AI can give one: its
-- smallest model where it has a choice, no tools, no long instructions.
-- opts.ai names who answers instead: "claude", "codex", "gemini", or
-- "model <connection>/<model>" for one of this desk's model connections.
-- Returns the text, or nil and the reason.
function shikisha.ai_ask(prompt, opts)
  opts = opts or {}
  return coroutine.yield({op = "ai", prompt = prompt, timeout_ms = opts.timeout_ms,
    light = opts.light and true or false, ai = opts.ai})
end
-- Ask another tab and wait for its reply. Carried out by the app loop when it
-- comes through the pipe or MCP (see asktab.rs): what runs here is only the
-- check that the tab exists, made under the permission table like any call
function shikisha.ask_tab(tab, line, text, opts)
  return { accepted = true, state = shikisha.state(tab) }
end
-- A tab's own words to the others, a mark on what one said, a card shown to
-- them (see convo/confer.rs). Carried out by the app loop, which knows which
-- tab is calling; what runs here is the permission check
function shikisha.say(line)
  return { accepted = true }
end
function shikisha.react(tab, mark)
  return { accepted = true }
end
function shikisha.share(kind, target, title)
  return { accepted = true }
end
-- The same wait, for a command typed into a terminal the person named
function shikisha.tab_run(tab, command, opts)
  return { accepted = true, state = shikisha.state(tab) }
end
-- A page driven toward a goal by its 🗣 run, for a tab the person named it to
function shikisha.browser_do(tab, goal, opts)
  return { accepted = true }
end
-- Another tab's conversation, read from its CLI's own record the way the
-- reader (📖) reads it -- here or on the machine the tab runs on. Answered
-- by the app loop when it comes through the pipe or MCP (a record on another
-- machine is a round trip away); what runs here is only the check that the
-- call may be made
function shikisha.tab_conversation(tab, opts)
  return { accepted = true, state = shikisha.state(tab) }
end
-- The decision records of the caller's project. Answered by the app loop
-- when it comes through the pipe or MCP (the records may be on another
-- machine); what runs here is only the check that the call may be made
function shikisha.adr_list()
  return { accepted = true }
end
-- The tabs of this desk, as another tab's AI addresses them
function shikisha.tab_list()
  error("tab_list is answered by the app through the pipe or MCP")
end
-- Orchestration: a job one AI tab hands out to others and sees through (see
-- orch/mod.rs). Answered by the app loop when they come through the pipe or
-- MCP, where the record of the job is kept; what runs here is only the check,
-- under the permission table, that the call may be made
function shikisha.job_open(goal, opts) return { accepted = true } end
function shikisha.job_status(opts) return { accepted = true } end
function shikisha.job_close(outcome, opts) return { accepted = true } end
function shikisha.task_add(task, opts) return { accepted = true } end
function shikisha.task_list(opts) return { accepted = true } end
function shikisha.task_drop(task, why) return { accepted = true } end
function shikisha.assign(task, tab, opts) return { accepted = true } end
function shikisha.report(outcome, did, found, left, opts) return { accepted = true } end
function shikisha.ask_lead(question, opts) return { accepted = true } end
function shikisha.answer(question, text) return { accepted = true } end
function shikisha.tell(to, text, opts) return { accepted = true } end
function shikisha.inbox(opts) return { accepted = true } end
function shikisha.decision_open(task, question, opts) return { accepted = true } end
function shikisha.decision_make(decision, choice) return { accepted = true } end
function shikisha.let_go(assignment) return { accepted = true } end
function shikisha.keep(assignment) return { accepted = true } end
function shikisha.stop(assignment) return { accepted = true } end
-- A working folder for a branch, made the way the worktree dialog makes one
function shikisha.worktree_add(branch, opts) return { accepted = true } end
-- And one an AI made, removed again: its branch and commits stay
function shikisha.worktree_remove(folder) return { accepted = true } end
function shikisha.worktree_list() return { accepted = true } end
function shikisha.sleep(ms)
  return coroutine.yield({ op = "sleep", ms = ms })
end
-- Ask a model to decide, or to write. The same questions the room's versions
-- ask, written as a yield: a model takes seconds to answer, an installed AI
-- several more, and the program goes on drawing every tab meanwhile. Raises
-- on failure, as those do
local function model(op, spec)
  local got, err = coroutine.yield({ op = op, spec = spec })
  if err then error(err, 0) end
  return got
end
function shikisha.ai_choose(spec) return model("ai_choose", spec) end
function shikisha.ai_text(spec) return model("ai_text", spec) end
"#;

/// A single Lua script. Loaded with its own environment (_ENV), so
/// multiple files defining the same `on_done` don't collide
struct Script {
    /// Path used for display
    path: String,
    /// This script's environment table (hook functions are looked up from here)
    env: Table,
    defined: HashSet<String>,
}

/// A hook named after a time, as the loop that keeps the clock sees it
#[derive(Debug, Clone)]
pub struct Timed {
    /// The script it is in, by the path it was loaded from
    pub script: String,
    pub hook: String,
    pub when: crate::schedule::When,
    /// The tabs it runs for, by number; empty for a desk's or the
    /// program's script, which runs it once for no tab
    pub tabs: Vec<usize>,
}

/// Where a hook resolves to. The more specific one wins (tab > desk > base)
#[derive(Default)]
struct Attach {
    base: Option<usize>,
    desk: Option<usize>,
    tabs: std::collections::HashMap<usize, usize>,
    /// What a pane had before a run (🗣) took it over, so stopping the run
    /// gives the tab its own automation back. A run is a borrowed turn, not a
    /// replacement -- the two used to fight, and whichever was set last won for
    /// good.
    lent: std::collections::HashMap<usize, Option<usize>>,
}

/// Capabilities granted to automation (default is empty = no file or network access)
pub type Caps = std::rc::Rc<crate::caps::Capabilities>;

/// How often the VM stops to let us count, and how much one entry into Lua
/// may spend before it is called a runaway.
///
/// Nothing this app runs in Lua is compute — it is glue that calls straight
/// back into Rust — so a chunk burning tens of millions of VM instructions is
/// not working, it is spinning. Without a ceiling, `while true do end` freezes
/// the window outright: the engine runs on the main loop, and the loop cannot
/// come back until Lua returns. Three doors accept hand-written code (the
/// composer's ▶, the same ▶ from a phone over the network, and the external
/// API), and all of them pass through here.
///
/// The budget counts *instructions*, never wall time. Waiting inside a
/// primitive — an auto-waiting click is allowed 30 seconds — executes no VM
/// instructions at all, so a slow page can never be mistaken for a loop.
const LUA_STEP_TRIGGER: u32 = 500_000;
const LUA_STEP_BUDGET: u64 = 20_000_000;

/// How `shikisha.skip` leaves: by raising, so nothing written after it runs.
/// The text is never shown to anyone -- `resume_thread` matches on it to tell
/// "this run decided there was nothing to do" apart from "this run broke",
/// and only the second is worth logging as a fault.
/// How long a file command waits for the far end. A transfer over a slow link
/// is still a transfer; a connection that has gone is what this catches
const FILE_WAIT_MS: u64 = 120_000;

const SKIP_MARKER: &str = "__shikisha_skip__";

/// What a running snippet's `hook` name starts with.
///
/// A snippet is Lua the app runs on somebody's behalf and then wants the answer
/// from -- the git panel's commit message, and whatever else grows one. It goes
/// through the same coroutine machinery as a hook, so it can wait on the AI
/// without stopping the loop; this prefix is how the finish is told apart from
/// a hook's, which nobody is waiting on
const SNIPPET: &str = "snippet:";

/// The name a template started from a panel runs under. Kept apart from
/// "action" -- a quick command -- because stopping automation should stop a
/// quick command and should not stop a person's own transfer
pub const PANEL_HOOK: &str = "panel";

/// What the file panel runs when a folder is sent or brought back.
///
/// Lua rather than Rust because a folder transfer is a walk and a series of
/// moves, and there are several right ways to arrange one -- deepest first,
/// biggest first, skip what matches, stop on the first refusal. A command that
/// did it would be one arrangement with no way in. This is the arrangement the
/// panel's button uses; anybody can write another beside it.
///
/// `job` is what the panel asked for: which tab, which way, where each side is
/// standing, the names that were ticked, and whether what is already there may
/// be replaced. Everything else is these commands in a loop.
pub const FOLDER_MOVE_LUA: &str = r#"
local at, out = job.tab, job.send
local list = out and shikisha.sftp_ls_here or shikisha.sftp_ls
local from = out and job.here or job.there
local to = out and job.there or job.here

local function join(a, b)
  if a == nil or a == "" or a == "." then return b end
  if b == nil or b == "" then return a end
  return a .. "/" .. b
end

-- Handed over a batch at a time, each batch over one connection: a folder of
-- a thousand files sent a file to a connection was a thousand connections
-- opened and closed. A batch is a few dozen files, or a few megabytes
local JOBS_AT_ONCE, BYTES_AT_ONCE = 64, 8 * 1024 * 1024

local function each(jobs)
  local said = {}
  for s = 1, #jobs, JOBS_AT_ONCE do
    local some = {}
    for i = s, math.min(s + JOBS_AT_ONCE - 1, #jobs) do some[#some + 1] = jobs[i] end
    for k, a in ipairs(shikisha.sftp_each(at, some)) do said[s + k - 1] = a end
  end
  return said
end

-- The folders of one level, all listed together: over there, a batch to the
-- connection; here, where nothing is waited for, one by one
local function listed(rels)
  local got = {}
  if out then
    for i, rel in ipairs(rels) do got[i] = list(at, join(from, rel)) end
    return got
  end
  local jobs = {}
  for i, rel in ipairs(rels) do jobs[i] = { "ls", join(from, rel) } end
  for i, a in ipairs(each(jobs)) do
    if not a.ok then error(a.error, 0) end
    got[i] = a.value
  end
  return got
end

-- What was ticked, and everything under it, a level at a time. Folders are
-- collected on the way so that a file never lands before the folder it goes
-- in exists: a level's folders come before the next level's
local want, files, dirs = {}, {}, {}
for _, name in ipairs(job.names) do want[name] = true end

-- A name ticked that is no longer there is said, not passed over: the rest
-- would go and the send would say it finished
local level, seen, top = {}, {}, list(at, from)
for _, e in ipairs(top) do
  seen[e.name] = true
end
for _, name in ipairs(job.names) do
  if not seen[name] then
    shikisha.set_progress(nil, name .. ": " .. shikisha.t("err.files.gone"), at)
    return
  end
end
-- Ticked as files, and one is a folder now: not walked into, since what is
-- in a folder was never asked about
if job.files_only then
  for _, e in ipairs(top) do
    if want[e.name] and e.dir then
      shikisha.set_progress(nil, e.name .. ": " .. shikisha.t("err.files.became_folder"), at)
      return
    end
  end
end
for _, e in ipairs(top) do
  if want[e.name] then
    if e.dir then
      dirs[#dirs + 1] = e.name
      level[#level + 1] = e.name
    else
      files[#files + 1] = { path = e.name, size = e.size or 0 }
    end
  end
end
while #level > 0 do
  local below = {}
  for i, entries in ipairs(listed(level)) do
    for _, e in ipairs(entries) do
      local path = join(level[i], e.name)
      if e.dir then
        dirs[#dirs + 1] = path
        below[#below + 1] = path
      else
        files[#files + 1] = { path = path, size = e.size or 0 }
      end
    end
  end
  level = below
end

-- The places, before the things that go in them. Only going out: a file
-- brought back makes its own folders on the way in.
--
-- Making one that is already there is not a fault -- it is the ordinary case
-- the second time a folder is sent -- so the refusal is passed over here
-- rather than asked about first, which would be a second question per folder
if out and #dirs > 0 then
  local jobs = {}
  for i, d in ipairs(dirs) do jobs[i] = { "mkdir", join(to, d) } end
  each(jobs)
end

-- `nil` as the amount means "nothing is running"; a word beside it then means
-- something went wrong, and no word means it finished. Stopped at the end of
-- the batch the first refusal is in
local act = out and "put" or "get"
local total, done, i = #files, 0, 1
while i <= total do
  local some, bytes = {}, 0
  while i <= total and #some < JOBS_AT_ONCE and (#some == 0 or bytes + files[i].size <= BYTES_AT_ONCE) do
    local f = files[i]
    some[#some + 1] = { act, join(from, f.path), join(to, f.path), overwrite = job.overwrite }
    bytes = bytes + f.size
    i = i + 1
  end
  shikisha.set_progress(done / total, files[done + 1].path, at)
  local ok, said = pcall(shikisha.sftp_each, at, some)
  if not ok then
    shikisha.set_progress(nil, tostring(said), at)
    return
  end
  for k, a in ipairs(said) do
    if not a.ok then
      shikisha.set_progress(nil, files[done + k].path .. ": " .. tostring(a.error), at)
      return
    end
  end
  done = done + #some
  shikisha.set_progress(done / total, files[done].path, at)
end
shikisha.set_progress(nil, "", at)
"#;

/// Something written by the AI in a shape a form can be filled from: an
/// issue from somebody's notes, a pull request from a branch's commits. The
/// prompt comes from the settings with its words already filled in, then the
/// shape of the answer -- JSON -- and what comes back is asked for again, with
/// the reason, when it cannot be read. Returns the JSON text; which fields
/// beyond a title it must hold, and which of them are kept, the form decides
pub const DRAFT_LUA: &str = r#"
local prompt = shikisha.get_var("draft_prompt") or ""
local shape  = shikisha.get_var("draft_shape") or ""
local ask = prompt .. "\n\n" .. shape
for try = 1, 3 do
  local said, why = shikisha.ai_ask(ask)
  if not said then error(why) end
  -- A fence around the answer is not part of it
  local body = said:gsub("^%s*```%w*%s*", "")
  body = body:gsub("%s*```%s*$", "")
  local got, bad = shikisha.json_decode(body)
  if type(got) == "table" and type(got.title) == "string" and got.title ~= "" then
    return shikisha.json_encode(got)
  end
  ask = prompt .. "\n\n" .. shape .. "\n\n"
    .. shikisha.tf("ai.draft.retry", { error = bad or "no title" })
end
error(shikisha.t("err.draft.failed"))
"#;

/// What writes a working folder's name and summary from what its AIs were
/// asked (see `crate::labels`). The prompt comes filled in; what it must
/// return is `{"name": ..., "summary": ...}` as JSON, and the loop decides
/// whether the folder still wants it written.
///
/// Lua rather than Rust for the same reason as the commit message: a person
/// who wants the name written another way -- a ticket number in front, their
/// own model -- changes this text, not the program
pub const LABEL_LUA: &str = r#"
local prompt = shikisha.get_var("label_prompt") or ""
local ai     = shikisha.get_var("label_ai") or ""
local opts = { light = true }
if ai ~= "" then opts.ai = ai end
local ask = prompt
for try = 1, 2 do
  local said, why = shikisha.ai_ask(ask, opts)
  if not said then error(why) end
  -- The object, wherever the AI put it: a fence or a preamble around it is
  -- not part of the answer
  local body = said:match("%b{}")
  local got, bad = nil, "no JSON object"
  if body then got, bad = shikisha.json_decode(body) end
  if type(got) == "table" and type(got.name) == "string" and got.name ~= "" then
    return shikisha.json_encode({
      name = got.name,
      summary = type(got.summary) == "string" and got.summary or "",
      -- The same work as a branch name. Missing is not a failure: the folder
      -- has its name, and the branch keeps the one it was drawn
      slug = type(got.slug) == "string" and got.slug or "",
    })
  end
  ask = prompt .. "\n\n" .. shikisha.tf("ai.draft.retry", { error = bad or "no name" })
end
error(shikisha.t("err.label.failed"))
"#;

/// What names the servers listening in a folder, for the ports panel
/// (`crate::portinfo`). Asked the same light way as a folder's name, by the
/// same AI; the answer is an object of port numbers to names, and which of
/// them are kept is decided where it comes back
pub const PORT_NAME_LUA: &str = r#"
local prompt = shikisha.get_var("port_prompt") or ""
local ai     = shikisha.get_var("port_ai") or ""
local opts = { light = true }
if ai ~= "" then opts.ai = ai end
local ask = prompt
for try = 1, 2 do
  local said, why = shikisha.ai_ask(ask, opts)
  if not said then error(why) end
  local body = said:match("%b{}")
  local got, bad = nil, "no JSON object"
  if body then got, bad = shikisha.json_decode(body) end
  if type(got) == "table" then
    local named = {}
    local any = false
    for k, v in pairs(got) do
      if type(v) == "string" and v ~= "" then
        named[tostring(k)] = v
        any = true
      end
    end
    if any then return shikisha.json_encode(named) end
    bad = "no port was named"
  end
  ask = prompt .. "\n\n" .. shikisha.tf("ai.draft.retry", { error = bad or "no name" })
end
error(shikisha.t("err.ports.name_failed"))
"#;

/// What the commit-message button runs when nobody has written their own.
///
/// It is Lua rather than Rust so that "I want it in English" and "I want a
/// ticket number from the database in front" are the same kind of change --
/// one edits the added instruction, the other replaces this text. What it must
/// do is return the message as a string; where that string goes is the panel's
/// business, not this template's.
pub const COMMIT_MESSAGE_LUA: &str = r#"
local tab    = shikisha.get_var("git_tab")
-- The whole prompt, as written in the settings
local prompt = shikisha.get_var("git_prompt") or ""
-- What is staged is what is about to be committed. With nothing staged there
-- is still a change to talk about: the one in front of them
local staged = true
local diff = shikisha.git_diff(tab, { staged = true })
if diff == "" then staged = false; diff = shikisha.git_diff(tab, { staged = false }) end
if diff == "" then error(shikisha.t("err.git.nothing_to_describe")) end
-- A diff can be a megabyte. The shape of the change is in the first pages,
-- cut at the end of a line (never inside a character). A replace across a
-- project touches thousands of files, and its first pages are a few of them:
-- which files it touches comes first, so the message is about all of them
if #diff > 12000 then
  diff = (diff:sub(1, 12000):match("^(.*\n)") or "") .. "...\n"
  local files, n = {}, 0
  for _, r in ipairs(shikisha.git_status(tab) or {}) do
    if (staged and r.staged) or (not staged and r.unstaged) then
      n = n + 1
      if n <= 100 then files[#files + 1] = r.path end
    end
  end
  if n > #files then files[#files + 1] = "... and " .. (n - #files) .. " more" end
  diff = n .. " files changed:\n" .. table.concat(files, "\n") .. "\n\nThe first part of the diff:\n" .. diff
end
-- The change goes where the prompt says {diff}, or after it
local at = prompt:find("{diff}", 1, true)
if at then
  prompt = prompt:sub(1, at - 1) .. diff .. prompt:sub(at + #"{diff}")
elseif prompt == "" then
  prompt = diff
else
  prompt = prompt .. "\n\n" .. diff
end
local said, why = shikisha.ai_ask(prompt)
if not said then error(why) end
return said
"#;

/// A question put to the assistant AI, its answer handed back as it was
/// written. The prompt comes whole: what it is asked from (the decision
/// records, for the panel that asks) is put in before it gets here
pub const ASK_LUA: &str = r#"
local said, why = shikisha.ai_ask(shikisha.get_var("ask_prompt") or "")
if not said then error(why) end
return said
"#;

/// A decision record proposed in a pull request: the record's file alone
/// committed, pushed, and a pull request opened for it, with the same
/// commands a person's own automation has. On a protected branch the record
/// gets a branch of its own first, into the branch it was standing on;
/// anywhere else it goes on the branch in front, into the one that branch
/// was cut from. Returns the pull request as JSON
pub const ADR_PROPOSE_LUA: &str = r#"
local tab    = shikisha.get_var("adr_tab")
local file   = shikisha.get_var("adr_file")
local branch = shikisha.get_var("adr_branch")
-- Only the record goes into the commit: something else already staged is
-- somebody's other work, and a proposal must not carry it along
for _, row in ipairs(shikisha.git_status(tab)) do
  if row.staged and row.path ~= file then
    error(shikisha.tf("err.adr.other_staged", { path = row.path }))
  end
end
local here = shikisha.git_branch(tab)
if not here then error(shikisha.t("err.adr.detached")) end
local head, base = here.name, nil
if here.protected then
  base = here.name
  shikisha.git_branch_create(tab, branch)
  head = branch
else
  if here.base and here.base ~= "" then
    base = here.base:gsub("^origin/", "")
  end
  if not base or base == "" then error(shikisha.t("err.adr.no_base")) end
end
shikisha.git_stage(tab, file)
shikisha.git_commit(tab, shikisha.get_var("adr_message"))
shikisha.git_push(tab)
local pr = shikisha.github_pr_create(tab, {
  title = shikisha.get_var("adr_title"),
  body  = shikisha.get_var("adr_body"),
  head  = head,
  base  = base,
})
return shikisha.json_encode({ number = pr.number, url = pr.url, branch = head, base = base })
"#;

/// The instruction allowance of the entry into Lua that is currently running.
///
/// Shared with the VM hook, which charges it every `LUA_STEP_TRIGGER`
/// instructions and raises once it is overdrawn. `depth` is what makes the
/// allowance belong to the *entry* rather than to each call: a primitive that
/// runs more Lua (`shikisha.run_scoped`) must not hand the loop it is nested
/// in a fresh budget, or the ceiling never arrives.
#[derive(Clone, Default)]
struct StepBudget {
    spent: Rc<Cell<u64>>,
    depth: Rc<Cell<u32>>,
}

impl StepBudget {
    /// Arm the budget for one entry into Lua. Dropping the guard disarms it
    fn arm(&self) -> StepGuard {
        if self.depth.get() == 0 {
            self.spent.set(0);
        }
        self.depth.set(self.depth.get() + 1);
        StepGuard(self.clone())
    }

    /// Charge one trigger interval to the running entry
    fn charge(&self) -> mlua::Result<()> {
        // Lua running outside any armed entry is not ours to police
        if self.depth.get() == 0 {
            return Ok(());
        }
        let spent = self.spent.get() + LUA_STEP_TRIGGER as u64;
        self.spent.set(spent);
        if spent > LUA_STEP_BUDGET {
            return Err(mlua::Error::runtime(crate::i18n::t("err.hooks.step_limit")));
        }
        Ok(())
    }
}

struct StepGuard(StepBudget);

impl Drop for StepGuard {
    fn drop(&mut self) {
        self.0.depth.set(self.0.depth.get().saturating_sub(1));
    }
}

pub struct HookEngine {
    lua: Lua,
    commands: Rc<RefCell<Vec<Command>>>,
    current_origin: Rc<Cell<usize>>,
    /// Each tab's (identifier, current state). Made readable from inside loops
    states: Rc<RefCell<Vec<(TabKey, String)>>>,
    /// Each tab's (identifier, latest captured reply), same order as `states`. Lets
    /// an operator read the tab it's driving (shikisha.tab_output) when that tab is
    /// another AI rather than a browser.
    outputs: Rc<RefCell<Vec<(TabKey, String)>>>,
    /// Each tab's (identifier, screen as it is drawn right now), same order as
    /// `states`. The reply is what a turn produced; this is what is on the
    /// glass -- which for a full-screen program is the only thing there is
    screens: Rc<RefCell<Vec<(TabKey, String)>>>,
    /// Each tab's (identifier, the file its output is being written to), for
    /// reading a long run in pieces. Absent for a tab that is not being
    /// recorded
    logs: Rc<RefCell<Vec<(TabKey, std::path::PathBuf)>>>,
    /// Each tab's working folder and what that folder guards, same order as
    /// `states`. The repository a git command runs in is found through here
    places: Rc<RefCell<Vec<TabPlace>>>,
    /// The desk this engine runs for, by the name its settings are written
    /// under. What `open_tab` adds a tab to; `None` until the loop says
    desk: Rc<RefCell<Option<String>>>,
    pending: Vec<Pending>,
    scripts: Vec<Script>,
    attach: Attach,
    /// Kept so composer-typed Lua (▶ run mode) can enter the same run_scoped
    /// sandbox the rally uses, without threading capabilities through the loop.
    caps: Caps,
    /// The phone board's URL (with token), pushed in by the main loop.
    /// None while remote is off
    remote_url: Rc<RefCell<Option<String>>>,
    /// Where reply pages live, and the table their tickets are written in.
    /// `None` while the remote is off -- there is nowhere for a link to point
    replies: Rc<RefCell<Option<crate::reply::Where>>>,
    /// Which assistant AI to ask (Settings > Basic). None means "whichever is
    /// installed", which is what the rest of the app does with it
    ai_engine: Rc<RefCell<Option<String>>>,
    /// Snippets that have finished since the loop last looked: (tag, answer or
    /// the reason there is none)
    snippets: Vec<(String, Result<String, String>)>,
    /// The runaway ceiling, armed at every door that enters Lua
    budget: StepBudget,
    /// Who is running the code that is currently inside Lua.
    ///
    /// Set by the door rather than by the code: a hook and the composer's run
    /// button are a person, a call carrying an AI tab's token and anything
    /// inside `run_scoped` are an AI. Every primitive reads it, so a nested
    /// call cannot quietly become somebody else on the way down
    subject: Rc<Cell<crate::grants::Subject>>,
}

/// The hooks a tab can define.
///
/// `on_done` is the one every ending reaches. The three beside it -- failed,
/// stopped at the usage limit, still running in the background -- are chosen
/// instead of it when a script defines them, never as well as it: see
/// [`Engine::fire_ending`]. So a script that only knows about `on_done` keeps
/// seeing all four endings, and a script that wants to treat a failure
/// differently says so by writing the function
pub const HOOK_NAMES: [&str; 9] = [
    "on_start",
    "on_question",
    "on_busy",
    "on_done",
    "on_failed",
    "on_limit",
    "on_background",
    "on_exit",
    "on_notify",
];

/// The hook that speaks for one way a turn ended.
///
/// Anything that is not an ending answers `on_done`, because the caller only
/// asks this when a turn has ended and a fallback that fires the general hook
/// is better than one that fires nothing
pub fn ending_hook(state: crate::detect::TabState) -> &'static str {
    use crate::detect::TabState;
    match state {
        TabState::Failed => "on_failed",
        TabState::Limit => "on_limit",
        TabState::Background => "on_background",
        _ => "on_done",
    }
}

/// Hooks available on a browser tab.
///
/// Session state doesn't apply to a page, so the vocabulary is kept
/// separate. Add more only once there's a reason to
pub const PAGE_HOOK_NAMES: [&str; 2] = ["on_load", "on_press"];

/// The one move of a run driven from plain words, asked for by the loop
/// rather than set off by anything a tab did (see [`HookEngine::step_words`]).
///
/// Nobody writes one in a file, so it is in neither list above; a loaded
/// script that defines it is still found by it. Left out of what a script
/// was looked through for, the words run started and then never moved: every
/// pass asked for a move and found nothing to ask
pub const STEP_HOOK: &str = "on_step";

impl HookEngine {
    /// Load a single script and attach it as the base config (for tests / simple setups)
    #[cfg(test)]
    pub fn from_source(source: &str) -> Result<Self> {
        let mut e = Self::new()?;
        let id = e.load_source("(inline)", source)?;
        e.attach.base = Some(id);
        Ok(e)
    }

    /// An engine with no capabilities granted (for tests / simple setups)
    #[cfg(test)]
    pub fn new() -> Result<Self> {
        Self::with_caps(std::rc::Rc::new(crate::caps::Capabilities::disabled()))
    }

    pub fn with_caps(caps: Caps) -> Result<Self> {
        let lua = Lua::new_with(
            StdLib::STRING | StdLib::TABLE | StdLib::MATH | StdLib::COROUTINE,
            LuaOptions::default(),
        )
        .map_err(lerr)?;
        lua.set_memory_limit(64 * 1024 * 1024).map_err(lerr)?;

        // The runaway ceiling. Set globally rather than per-thread so every
        // coroutine mlua makes later (wait/sleep run inside one) inherits it —
        // a per-thread hook would leave exactly the long-running code unguarded
        let budget = StepBudget::default();
        {
            let b = budget.clone();
            lua.set_global_hook(
                mlua::HookTriggers::new().every_nth_instruction(LUA_STEP_TRIGGER),
                move |_, _| b.charge().map(|()| mlua::VmState::Continue),
            )
            .map_err(lerr)?;
        }

        let commands: Rc<RefCell<Vec<Command>>> = Rc::new(RefCell::new(Vec::new()));
        let current_origin = Rc::new(Cell::new(1usize));
        // Nobody has come through a door yet. A person is the honest starting
        // point: the scripts loaded at startup are the ones they wrote
        let subject = Rc::new(Cell::new(crate::grants::Subject::Human));
        let states: Rc<RefCell<Vec<(TabKey, String)>>> = Rc::new(RefCell::new(Vec::new()));
        let outputs: Rc<RefCell<Vec<(TabKey, String)>>> = Rc::new(RefCell::new(Vec::new()));
        let screens: Rc<RefCell<Vec<(TabKey, String)>>> = Rc::new(RefCell::new(Vec::new()));
        let logs: Rc<RefCell<Vec<(TabKey, std::path::PathBuf)>>> =
            Rc::new(RefCell::new(Vec::new()));
        // Each tab's working folder, same order as `states`. This is how a
        // repository is named: by the tab sitting in it, never by a path a
        // script assembled (see docs/design/git-access.ja.md §1)
        let places: Rc<RefCell<Vec<TabPlace>>> = Rc::new(RefCell::new(Vec::new()));
        let remote_url: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
        let replies: Rc<RefCell<Option<crate::reply::Where>>> = Rc::new(RefCell::new(None));
        let ai_engine: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
        let desk: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));

        let shikisha = lua.create_table().map_err(lerr)?;
        {
            // Where a phone can reach this app (None while remote is off).
            // Lets a "human needed" notification carry a tappable way in
            let u = Rc::clone(&remote_url);
            shikisha
                .set(
                    "remote_url",
                    lua.create_function(move |_, ()| Ok(u.borrow().clone()))
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            // A link to a page holding this tab's last answer and a box to
            // reply in -- the same page the built-in "tell me when it answers"
            // can carry, for a hook that wants to word its own message.
            //
            // A function and not a value: each call writes a ticket for one
            // tab and one answer, and a ticket is the whole credential. It can
            // say something to that tab and nothing else -- no board, no
            // settings, no files -- and it dies with the run, at its expiry,
            // or when somebody presses disconnect.
            //
            // The second argument names where to report back that the reply
            // landed; without it that goes to the primary destination.
            //
            // Handing this link out is handing out the ability to type into
            // that tab, to whoever can reach it on this machine's private
            // network. If that is more than one person, they are using one AI
            // account, which most subscriptions forbid -- see AUTOMATION.md.
            let r = Rc::clone(&replies);
            shikisha
                .set(
                    "reply_url",
                    lua.create_function(move |_, (tab, dest): (Table, Option<String>)| {
                        let Some((origin, book)) = r.borrow().clone() else {
                            return Ok(None);
                        };
                        let name: String = tab.get("name").unwrap_or_default();
                        let ticket = crate::reply::Ticket::new(
                            tab.get::<Option<String>>("id").unwrap_or(None),
                            tab.get("index").unwrap_or(0),
                            name,
                            tab.get("output").unwrap_or_default(),
                            dest.unwrap_or_default(),
                        );
                        Ok(Some(crate::reply::link(&origin, &book.mint(ticket))))
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            // Read the current state. Used as a loop's exit condition
            // (the tab.state hook argument is a snapshot at fire time and never changes)
            let s = Rc::clone(&states);
            shikisha
                .set(
                    "state",
                    lua.create_function(move |_, tab: Value| {
                        let r = tab_ref_of(&tab)?;
                        let states = s.borrow();
                        let keys: Vec<TabKey> = states.iter().map(|(k, _)| k.clone()).collect();
                        Ok(r.resolve(&keys)
                            .and_then(|i| states.get(i - 1).map(|(_, st)| st.clone()))
                            .unwrap_or_else(|| "EXIT".to_string()))
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            // Read another tab's latest reply — used by an operator driving a
            // second AI tab to see what it answered. Empty string if unknown.
            let o = Rc::clone(&outputs);
            shikisha
                .set(
                    "tab_output",
                    lua.create_function(move |_, tab: Value| {
                        let r = tab_ref_of(&tab)?;
                        let outputs = o.borrow();
                        let keys: Vec<TabKey> = outputs.iter().map(|(k, _)| k.clone()).collect();
                        Ok(r.resolve(&keys)
                            .and_then(|i| outputs.get(i - 1).map(|(_, out)| out.clone()))
                            .unwrap_or_default())
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            // What is on another tab's screen right now.
            //
            // `tab_output` answers "what did the turn produce"; a full-screen
            // program never produces one -- it draws, and the drawing IS the
            // output. Reading a pager, a menu, a progress bar or a TUI's own
            // panel needs the glass, not the transcript.
            let sc = Rc::clone(&screens);
            shikisha
                .set(
                    "tab_screen",
                    lua.create_function(move |_, tab: Value| {
                        let r = tab_ref_of(&tab)?;
                        let screens = sc.borrow();
                        let keys: Vec<TabKey> = screens.iter().map(|(k, _)| k.clone()).collect();
                        Ok(r.resolve(&keys)
                            .and_then(|i| screens.get(i - 1).map(|(_, s)| s.clone()))
                            .unwrap_or_default())
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            // Read a tab's output from where you left off.
            //
            // The screen holds the last two dozen lines and the reply holds one
            // turn; a build that printed four thousand lines is in neither. This
            // reads the recording instead, from a mark the caller keeps, and
            // hands back a new mark -- so a long run can be followed in pieces
            // without holding all of it at once, and without reading the same
            // piece twice.
            //
            // The recording is the one the app already keeps, with the terminal
            // escapes stripped out of it. A tab that is not being recorded reads
            // as empty and gives the mark straight back, so a caller written
            // against it does not have to ask first.
            let lg = Rc::clone(&logs);
            shikisha
                .set(
                    "tab_read",
                    lua.create_function(move |_, (tab, from): (Value, Option<u64>)| {
                        let r = tab_ref_of(&tab)?;
                        let logs = lg.borrow();
                        let keys: Vec<TabKey> = logs.iter().map(|(k, _)| k.clone()).collect();
                        let from = from.unwrap_or(0);
                        let path = r
                            .resolve(&keys)
                            .and_then(|i| logs.get(i - 1).map(|(_, p)| p.clone()))
                            .filter(|p| !p.as_os_str().is_empty());
                        let Some(path) = path else {
                            return Ok((String::new(), from));
                        };
                        Ok(crate::session_log::read_from(&path, from))
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            // Translate display text. en.json base + language overlay (i18n).
            // Keeps the strings the built-in orchestrators (discussion / browser
            // operation) send to the AI, and the transcript headings, English-first.
            // Where interpolation is needed, tf(key, {name="…"}) substitutes {name}
            shikisha
                .set(
                    "t",
                    lua.create_function(|_, key: String| Ok(crate::i18n::t(&key)))
                        .map_err(lerr)?,
                )
                .map_err(lerr)?;
            shikisha
                .set(
                    "tf",
                    lua.create_function(
                        |_, (key, args): (String, std::collections::HashMap<String, String>)| {
                            let mut s = crate::i18n::t(&key);
                            for (k, v) in args {
                                s = s.replace(&format!("{{{k}}}"), &v);
                            }
                            Ok(s)
                        },
                    )
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            let c = Rc::clone(&commands);
            let o = Rc::clone(&current_origin);
            shikisha
                .set(
                    "send_to_tab",
                    // Take the text as a raw Lua string, not `String`: a turn's
                    // relayed context can carry stray invalid UTF-8 from the
                    // terminal capture, and a strict conversion would raise here
                    // and abort the whole discussion mid-round. Lossy-decode so
                    // the round keeps going (a bad byte becomes U+FFFD).
                    lua.create_function(move |_, (target, text): (Value, mlua::LuaString)| {
                        c.borrow_mut().push(Command::SendPrompt {
                            target: tab_ref_of(&target)?,
                            text: text.to_string_lossy(),
                            origin: o.get(),
                        });
                        Ok(())
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            // Say something ON a tab's screen without saying it TO the tab.
            // send_to_tab is a turn: the peer is handed text and expected to
            // answer. A stateless model bridge cannot take a turn before there
            // is anything to answer, yet the person watching still has to be
            // able to see who is in the room and what they stand for. Those are
            // two different acts, so they are two primitives -- not one with a
            // flag.
            let c = Rc::clone(&commands);
            shikisha
                .set(
                    "note",
                    lua.create_function(move |_, (target, text): (Value, mlua::LuaString)| {
                        c.borrow_mut().push(Command::Note {
                            target: tab_ref_of(&target)?,
                            text: text.to_string_lossy(),
                        });
                        Ok(())
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            // The same act as `note`, for a run that is being watched on a
            // page rather than on a screen of text. A browser tab's own screen
            // is the page itself, so there is nowhere to write a line: this
            // goes to the strip under the page, where the person already is
            let c = Rc::clone(&commands);
            shikisha
                .set(
                    "words_note",
                    lua.create_function(move |_, (_browser, text, bad): (Value, mlua::LuaString, Option<bool>)| {
                        c.borrow_mut().push(Command::WordsNote {
                            text: text.to_string_lossy(),
                            bad: bad.unwrap_or(false),
                        });
                        Ok(())
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            // Switch the displayed tab. The core of spectator mode (moves the
            // visible screen on each turn). The target may be a session or a
            // browser (addressable by index, name, id, or a tab table)
            let c = Rc::clone(&commands);
            shikisha
                .set(
                    "show",
                    lua.create_function(move |_, target: Value| {
                        c.borrow_mut().push(Command::ShowTab {
                            target: tab_ref_of(&target)?,
                        });
                        Ok(())
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            // Open the right-hand column on a panel, as a button that calls
            // one up does. The page knows which panels there are; a name it
            // does not know is refused here so the script hears about it
            let c = Rc::clone(&commands);
            shikisha
                .set(
                    "show_panel",
                    lua.create_function(move |_, name: String| {
                        if !PANEL_NAMES.contains(&name.as_str()) {
                            return Err(mlua::Error::RuntimeError(format!(
                                "show_panel: no panel called {name:?} (one of {})",
                                PANEL_NAMES.join(", ")
                            )));
                        }
                        c.borrow_mut().push(Command::ShowPanel { name });
                        Ok(())
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            // The rally's final result: an exit code and reason the AI produces by judging whether the goal was met
            let c = Rc::clone(&commands);
            let o = Rc::clone(&current_origin);
            shikisha
                .set(
                    "set_result",
                    lua.create_function(move |_, (code, reason): (i64, Option<String>)| {
                        c.borrow_mut().push(Command::SetResult {
                            code: code as i32,
                            reason: reason.unwrap_or_default(),
                            origin: o.get(),
                        });
                        Ok(())
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            // "There was nothing to do this time." Ends this run of the hook
            // where it is called -- nothing written after it happens -- and
            // says so where the person can see it.
            //
            // The saying-so is the whole point, and the reason this is a
            // primitive rather than a `return`. A check that quietly declines
            // to run is a check that can decline for three days with nobody
            // noticing; the screen line and the log line are what make "it
            // didn't run" a fact somebody can find.
            //
            // The twin of `set_result`, and deliberately not the same verb:
            // that one is the verdict on a run that happened, this one is the
            // record of a run that did not.
            let c = Rc::clone(&commands);
            let o = Rc::clone(&current_origin);
            shikisha
                .set(
                    "skip",
                    lua.create_function(move |_, reason: Option<String>| {
                        let reason = reason.unwrap_or_default();
                        let line = if reason.trim().is_empty() {
                            crate::i18n::t("msg.skipped_bare")
                        } else {
                            crate::i18n::tp("msg.skipped", &[("reason", &reason)])
                        };
                        let mut cmds = c.borrow_mut();
                        cmds.push(Command::Note {
                            target: TabRef::Index(o.get()),
                            text: line.clone(),
                        });
                        cmds.push(Command::Log(line));
                        // Leave by raising, the way the step limit does, so the
                        // rest of the hook does not run. Nothing reads this text
                        // but `resume_thread`, which knows it is not a fault
                        Err::<(), _>(mlua::Error::runtime(SKIP_MARKER))
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            // Open the result view for a finished run (discussion / rally).
            // Hands the run folder over; the main loop turns its transcript.md
            // into the chat-style result tab and switches to it. A thin signal,
            // not a merged primitive: the orchestrator decides *when* a run is
            // done, the main loop decides *how* the page is shown.
            let c = Caps::clone(&caps);
            shikisha
                .set(
                    "open_result",
                    lua.create_function(move |_, run: String| {
                        c.request_open_result(&run);
                        Ok(())
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        // ── Browser ──────────────────────────────
        // Selector / on_missing interpretation lives in the module functions
        // sel_of / check (the sandboxed run_scoped uses the same ones)
        {
            let c = Caps::clone(&caps);
            shikisha
                .set(
                    "browser_open",
                    lua.create_function(move |_, (name, url, profile, private): (String, String, Option<String>, Option<bool>)| {
                        let prof = shikisha_shared::BrowserProfile::new(
                            profile.as_deref().unwrap_or_default(),
                            private.unwrap_or(false),
                        );
                        c.browser_open(&name, &url, prof)
                            .map_err(|e| mlua::Error::runtime(e.to_string()))
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            // Drive the current tab in place: back / forward / reload /
            // to(URL). Unlike browser_open, this doesn't recreate the
            // webview, so any auth already set up survives
            let c = Caps::clone(&caps);
            shikisha
                .set(
                    "browser_go",
                    lua.create_function(move |_, (name, what, url): (String, String, Option<String>)| {
                        let go = go_of(&what, url)?;
                        c.browser_go(&name, go)
                            .map_err(|e| mlua::Error::runtime(e.to_string()))
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            let c = Caps::clone(&caps);
            shikisha
                .set(
                    "browser_find",
                    lua.create_function(move |_, (name, sel): (String, Value)| {
                        c.browser_find(&name, &sel_of(&sel)?)
                            .map(|s| s.to_string())
                            .map_err(|e| mlua::Error::runtime(e.to_string()))
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            let c = Caps::clone(&caps);
            shikisha
                .set(
                    "browser_click",
                    lua.create_function(
                        move |_, (name, sel, opts): (String, Value, Option<Table>)| {
                            let rep = c
                                .browser_click(&name, &sel_of(&sel)?)
                                .map_err(|e| mlua::Error::runtime(e.to_string()))?;
                            Ok((check("browser_click", rep.state.as_str(), &opts)?, rep.echo))
                        },
                    )
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            let c = Caps::clone(&caps);
            shikisha
                .set(
                    "browser_fill",
                    lua.create_function(
                        move |_, (name, sel, value, opts): (String, Value, String, Option<Table>)| {
                            let rep = c
                                .browser_fill(&name, &sel_of(&sel)?, &value)
                                .map_err(|e| mlua::Error::runtime(e.to_string()))?;
                            Ok((check("browser_fill", rep.state.as_str(), &opts)?, rep.echo))
                        },
                    )
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            // Press a single named key (enter/tab/escape/...) on the focused
            // element. browser_fill only sets a value, so this is how a form
            // is submitted: fill the box, then browser_press(id, "enter").
            //
            // It lived only inside the walled evaluator until the permission
            // table was written and the two lists were put side by side: the
            // manual has always documented it, and an AI could press keys
            // where the person's own automation could not
            let c = Caps::clone(&caps);
            shikisha
                .set(
                    "browser_press",
                    lua.create_function(move |_, (name, key): (String, String)| {
                        c.browser_press(&name, &key)
                            .map_err(|e| mlua::Error::runtime(e.to_string()))
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            // Fill a field with a secret value. Referenced by name and
            // resolved/filled by Rust, so the value never reaches Lua/the
            // AI. Only the key name is kept in the record (so it can still
            // be pasted to replay)
            let c = Caps::clone(&caps);
            let who = Rc::clone(&subject);
            shikisha
                .set(
                    "browser_fill_secret",
                    lua.create_function(move |_, (name, sel, key): (String, Value, String)| {
                        // The echo names only the field, never its value
                        c.browser_fill_secret(&name, &sel_of(&sel)?, &key, who.get())
                            .map(|rep| (rep.state.as_str().to_string(), rep.echo))
                            .map_err(|e| mlua::Error::runtime(e.to_string()))
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            // Set up basic auth. Credentials are resolved from an
            // allowlisted secret. Calling this before navigating to /
            // reloading a protected page answers the 401 automatically
            let c = Caps::clone(&caps);
            let who = Rc::clone(&subject);
            shikisha
                .set(
                    "browser_auth",
                    lua.create_function(move |_, (name, key): (String, String)| {
                        c.browser_auth(&name, &key, who.get())
                            .map_err(|e| mlua::Error::runtime(e.to_string()))
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            let c = Caps::clone(&caps);
            shikisha
                .set(
                    "browser_text",
                    // For the orchestrator's control loop: when unreadable
                    // (no response, timeout, etc.) return nil instead of
                    // raising, so a single failed move doesn't take down the
                    // whole loop (the judge's safety net keeps running).
                    // The error is only recorded to the log
                    lua.create_function(move |_, (name, sel): (String, Value)| {
                        match c.browser_text(&name, &sel_of(&sel)?) {
                            Ok(v) => Ok(v),
                            Err(e) => {
                                crate::append_hook_log(&crate::i18n::tp(
                                    "err.hooks.browser_text_unreadable",
                                    &[("e", &format!("{e}"))],
                                ));
                                Ok(None)
                            }
                        }
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            let c = Caps::clone(&caps);
            shikisha
                .set(
                    "browser_html",
                    // Same as browser_text: return nil instead of raising when unreadable
                    lua.create_function(move |lua, name: String| match c.browser_html(&name) {
                        Ok(h) => Ok(Value::String(lua.create_string(&h)?)),
                        Err(e) => {
                            crate::append_hook_log(&crate::i18n::tp(
                                "err.hooks.browser_html_unreadable",
                                &[("e", &format!("{e}"))],
                            ));
                            Ok(Value::Nil)
                        }
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            // The page distilled to its operable elements, numbered for
            // {ref=N} operations. Raises on failure (unlike browser_html:
            // an automation asking for a digest wants to know why it failed)
            let c = Caps::clone(&caps);
            shikisha
                .set(
                    "browser_digest",
                    lua.create_function(move |_, name: String| {
                        c.browser_digest(&name)
                            .map(|s| c.redact(&s))
                            .map_err(|e| mlua::Error::runtime(e.to_string()))
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            // Make a request from inside the page. Returns a table of
            // {status,ok,url,headers,body}. opts is
            // {method=..,headers={..},body=..} (optional)
            let c = Caps::clone(&caps);
            shikisha
                .set(
                    "browser_fetch",
                    lua.create_function(
                        move |lua, (name, url, opts): (String, String, Option<Table>)| {
                            let mut o = serde_json::Map::new();
                            if let Some(t) = &opts {
                                if let Ok(Some(m)) = t.get::<Option<String>>("method") {
                                    o.insert("method".into(), m.into());
                                }
                                if let Ok(Some(b)) = t.get::<Option<String>>("body") {
                                    o.insert("body".into(), b.into());
                                }
                                if let Ok(Some(h)) = t.get::<Option<Table>>("headers") {
                                    let mut hm = serde_json::Map::new();
                                    for pair in h.pairs::<String, String>().flatten() {
                                        hm.insert(pair.0, pair.1.into());
                                    }
                                    o.insert("headers".into(), serde_json::Value::Object(hm));
                                }
                            }
                            let json = c
                                .browser_fetch(&name, &url, &serde_json::Value::Object(o))
                                .map_err(|e| mlua::Error::runtime(e.to_string()))?;
                            let v: serde_json::Value = serde_json::from_str(&json)
                                .map_err(|e| mlua::Error::runtime(e.to_string()))?;
                            json_to_lua(lua, &v)
                        },
                    )
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            // Save a page's login (its cookies) under a name, and put it back
            // later. The count comes back so an empty save is distinguishable
            // from a real one
            let c = Caps::clone(&caps);
            shikisha
                .set(
                    "browser_state_save",
                    lua.create_function(move |_, (name, label): (String, String)| {
                        c.browser_state_save(&name, &label)
                            .map_err(|e| mlua::Error::runtime(e.to_string()))
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            let c = Caps::clone(&caps);
            shikisha
                .set(
                    "browser_state_load",
                    lua.create_function(move |_, (name, label): (String, String)| {
                        c.browser_state_load(&name, &label)
                            .map_err(|e| mlua::Error::runtime(e.to_string()))
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            let c = Caps::clone(&caps);
            shikisha
                .set(
                    "browser_snapshot",
                    lua.create_function(move |_, (name, label): (String, String)| {
                        c.browser_snapshot(&name, &label)
                            .map_err(|e| mlua::Error::runtime(e.to_string()))
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            let c = Caps::clone(&caps);
            shikisha
                .set(
                    "browser_ask",
                    lua.create_function(move |_, (name, text, label): (String, String, Option<String>)| {
                        c.browser_ask(&name, &text, label.as_deref().unwrap_or("OK"))
                            .map_err(|e| mlua::Error::runtime(e.to_string()))
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            let c = Caps::clone(&caps);
            shikisha
                .set(
                    "browser_unask",
                    lua.create_function(move |_, name: String| {
                        c.browser_unask(&name)
                            .map_err(|e| mlua::Error::runtime(e.to_string()))
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            // 🎯 arm or put away picking on a page: while armed, a person's
            // press on it picks the element under it instead of doing what it
            // would do (the same as the panel's button)
            let c = Caps::clone(&caps);
            shikisha
                .set(
                    "browser_pick",
                    lua.create_function(move |_, (name, on): (String, bool)| {
                        c.browser_pick(&name, on, false)
                            .map_err(|e| mlua::Error::runtime(e.to_string()))
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            // A page's DevTools as a page of its own: answers its name (to
            // `show`, or to put beside the page with `split_pane`) and whether
            // it was opened just now
            let c = Caps::clone(&caps);
            shikisha
                .set(
                    "browser_devtools",
                    lua.create_function(move |_, name: String| {
                        c.browser_devtools(&name).map_err(|e| mlua::Error::runtime(e.to_string()))
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            // What a page said on its console after line `since` (0 or
            // nothing: everything kept), and the number of its newest line to
            // ask after next time. The first call starts listening, so a page
            // is heard from then on -- not before
            let c = Caps::clone(&caps);
            shikisha
                .set(
                    "browser_console",
                    lua.create_function(move |lua_, (name, since): (String, Option<u64>)| {
                        c.console_listen(&name).map_err(|e| mlua::Error::runtime(e.to_string()))?;
                        let (lines, last, _) = c.console_after(&name, since.unwrap_or(0));
                        let rows = serde_json::to_value(&lines).map_err(|e| mlua::Error::runtime(e.to_string()))?;
                        let rows = serde_json::Value::String(c.redact(&rows.to_string()));
                        let rows: serde_json::Value = rows
                            .as_str()
                            .and_then(|s| serde_json::from_str(s).ok())
                            .unwrap_or(serde_json::Value::Array(Vec::new()));
                        Ok((json_to_lua(lua_, &rows)?, last))
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            // What has been picked on a page, oldest first: one table per
            // element (its number, the person's note, and what the page said
            // of it), and the same list written out the way an AI is handed
            // it. `clear` empties the list as it is read
            let c = Caps::clone(&caps);
            shikisha
                .set(
                    "browser_picks",
                    lua.create_function(move |lua_, (name, clear): (String, Option<bool>)| {
                        let picks = c.browser_picks(&name, clear.unwrap_or(false));
                        let text = crate::pick::describe(&picks);
                        let rows: Vec<serde_json::Value> = picks
                            .into_iter()
                            .map(|p| {
                                let mut v = p.item;
                                if let Some(o) = v.as_object_mut() {
                                    o.insert("n".into(), p.n.into());
                                    o.insert("note".into(), p.note.into());
                                }
                                v
                            })
                            .collect();
                        let t = json_to_lua(lua_, &serde_json::Value::Array(rows))?;
                        Ok((t, c.redact(&text)))
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            let c = Caps::clone(&caps);
            shikisha
                .set(
                    "browser_nav",
                    lua.create_function(move |_, (name, opts): (String, Option<mlua::Table>)| {
                        // If nothing is passed, show everything. Picking
                        // individually is only for those who want to
                        let spec = match opts {
                            None => crate::config::NavSpec::all(),
                            Some(t) => {
                                let get = |k: &str| t.get::<Option<bool>>(k).ok().flatten().unwrap_or(false);
                                crate::config::NavSpec {
                                    back: get("back"),
                                    forward: get("forward"),
                                    reload: get("reload"),
                                    develop: get("develop"),
                                    url: get("url"),
                                    point: get("point"),
                                    find: get("find"),
                                    menu: get("menu"),
                                }
                            }
                        };
                        c.browser_nav(&name, spec)
                            .map_err(|e| mlua::Error::runtime(e.to_string()))
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            let c = Caps::clone(&caps);
            shikisha
                .set(
                    "browser_unnav",
                    lua.create_function(move |_, name: String| {
                        c.browser_unnav(&name)
                            .map_err(|e| mlua::Error::runtime(e.to_string()))
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            // Every file a page saved this run, newest first: the same lines
            // the list beside the page shows. A script that clicked a download
            // link waits here for its line to say "done" and reads the path
            let c = Caps::clone(&caps);
            shikisha
                .set(
                    "downloads",
                    lua.create_function(move |lua_, ()| {
                        let rows = serde_json::to_value(c.downloads()).unwrap_or_default();
                        json_to_lua(lua_, &rows)
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            // The alert, confirm or prompt a page has open: read, or answered
            let c = Caps::clone(&caps);
            shikisha
                .set(
                    "browser_dialog",
                    lua.create_function(move |lua, (name, act, text): (String, Option<String>, Option<String>)| {
                        let Some(d) = c.browser_dialog(&name, act.as_deref(), text.as_deref()).map_err(|e| mlua::Error::runtime(e.to_string()))? else {
                            return Ok(mlua::Value::Nil);
                        };
                        let t = lua.create_table()?;
                        t.set("type", d.kind)?;
                        t.set("message", d.message)?;
                        t.set("default", d.preset)?;
                        Ok(mlua::Value::Table(t))
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            let c = Caps::clone(&caps);
            shikisha
                .set(
                    "browser_pressed",
                    lua.create_function(move |_, name: String| {
                        c.browser_pressed(&name)
                            .map_err(|e| mlua::Error::runtime(e.to_string()))
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            let c = Caps::clone(&caps);
            shikisha
                .set(
                    "browser_close",
                    lua.create_function(move |_, name: String| {
                        c.browser_close(&name)
                            .map_err(|e| mlua::Error::runtime(e.to_string()))
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            let c = Rc::clone(&commands);
            let o = Rc::clone(&current_origin);
            shikisha
                .set(
                    "draft_to_tab",
                    lua.create_function(move |_, (target, text): (Value, String)| {
                        c.borrow_mut().push(Command::DraftPrompt {
                            target: tab_ref_of(&target)?,
                            text,
                            origin: o.get(),
                        });
                        Ok(())
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            let c = Rc::clone(&commands);
            shikisha
                .set(
                    "send",
                    lua.create_function(move |_, (tab, keys): (Value, String)| {
                        c.borrow_mut().push(Command::SendKeys {
                            target: tab_ref_of(&tab)?,
                            keys,
                        });
                        Ok(())
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            let c = Rc::clone(&commands);
            shikisha
                .set(
                    "notify",
                    // notify(text) reaches the primary destination;
                    // notify(dest, text) names one (the original two-arg
                    // spelling keeps working unchanged)
                    lua.create_function(move |_, (a, b): (String, Option<String>)| {
                        let (dest, text) = match b {
                            Some(text) => (Some(a), text),
                            None => (None, a),
                        };
                        c.borrow_mut().push(Command::Notify { dest, text });
                        Ok(())
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            let c = Rc::clone(&commands);
            shikisha
                .set(
                    "restart",
                    // The conversation carries over by default, because the
                    // reasons to restart a tab (it died, it hung, it updated
                    // itself) are reasons to want it back. `"fresh"` asks for
                    // a clean one
                    lua.create_function(move |_, (tab, how): (Value, Option<String>)| {
                        c.borrow_mut().push(Command::Restart {
                            target: tab_ref_of(&tab)?,
                            fresh: how.as_deref() == Some("fresh"),
                        });
                        Ok(())
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            // A new tab, written the way the settings write one.
            //
            // One command for every kind of tab: what a tab is -- an AI, a
            // shell, a server, a page -- is already said by its `command`, so
            // a kind added later is a new way of writing that, and not a new
            // command here. It goes in through the same door the tab bar's +
            // and the Vault use (`config::add_tab_at`), and the answer is the
            // name it went in under, to hand straight to `send_to_tab`.
            //
            // It does one thing. Waiting for the program, putting the tab on
            // screen and telling it what to do are `wait_state`, `show` and
            // `send_to_tab`, in whatever order the caller wants them
            let c = Rc::clone(&commands);
            let o = Rc::clone(&current_origin);
            let pl = Rc::clone(&places);
            let dk = Rc::clone(&desk);
            shikisha
                .set(
                    "open_tab",
                    lua.create_function(move |lua, spec: Value| {
                        let serde_json::Value::Object(line) = lua_to_json(&spec) else {
                            return Err(mlua::Error::runtime(crate::i18n::t("err.tab_add.not_a_table")));
                        };
                        open_line(lua, line, &c, &o, &pl, &dk)
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
            // A new tab running one of the AI CLIs, and nothing else. Open to
            // an AI where `open_tab` is not: what starts is an AI that asks
            // before it acts (or does not, exactly as the person's Yolo setting
            // says for any new AI tab), never a command the caller wrote --
            // which is how one AI opens a tab for another to work in (`orch`)
            let c = Rc::clone(&commands);
            let o = Rc::clone(&current_origin);
            let pl = Rc::clone(&places);
            let dk = Rc::clone(&desk);
            shikisha
                .set(
                    "open_ai_tab",
                    lua.create_function(move |lua, (ai, opts): (String, Option<Value>)| {
                        let command = crate::orch::ai_command(&ai).map_err(mlua::Error::runtime)?;
                        let mut line = serde_json::Map::new();
                        line.insert("command".into(), serde_json::json!(command));
                        // Options that are not a table are refused, not passed
                        // over: an AI's JSON that its shell broke on the way
                        // arrives as text, and a folder dropped in silence
                        // opened the tab in the caller's folder instead
                        match opts.as_ref().map(lua_to_json) {
                            None | Some(serde_json::Value::Null) => {}
                            Some(serde_json::Value::Object(given)) => {
                                for key in ["folder", "host", "name"] {
                                    if let Some(v) = given.get(key) {
                                        line.insert(key.into(), v.clone());
                                    }
                                }
                            }
                            Some(other) => {
                                let got = match other {
                                    serde_json::Value::String(s) => s,
                                    v => v.to_string(),
                                };
                                return Err(mlua::Error::runtime(crate::i18n::tp("err.tab_add.options_type", &[("got", &got)])));
                            }
                        }
                        open_line(lua, line, &c, &o, &pl, &dk)
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
            // Checked here, while the caller is still waiting for an answer: a
            // name nothing answers to said only on the screen is a close that
            // an AI driving this from elsewhere is told went fine
            let c = Rc::clone(&commands);
            let pl = Rc::clone(&places);
            shikisha
                .set(
                    "close_tab",
                    lua.create_function(move |_, tab: Value| {
                        let target = tab_ref_of(&tab)?;
                        let keys: Vec<TabKey> = pl.borrow().iter().map(|p| p.key.clone()).collect();
                        if target.resolve(&keys).is_none() {
                            let named = match &target {
                                TabRef::Index(i) => i.to_string(),
                                TabRef::Name(s) => s.clone(),
                            };
                            return Err(mlua::Error::runtime(crate::i18n::tp(
                                "err.tab_close.not_found",
                                &[("tab", &named)],
                            )));
                        }
                        c.borrow_mut().push(Command::CloseTab { target });
                        Ok(())
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            // Date/time. Using it in file names is a common enough need
            // that this is exposed on its own. Handing over the whole os
            // module would also hand over the tools for spawning
            // processes. The caller decides the format; the default
            // sorts chronologically when reordered
            shikisha
                .set(
                    "now",
                    lua.create_function(|_, fmt: Option<String>| {
                        Ok(local_stamp(fmt.as_deref().unwrap_or("%Y%m%d%H%M%S")))
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
            // For measuring elapsed time: milliseconds since the UNIX
            // epoch. Used by the judge's "time" stop condition (now is for
            // display/filenames and has no %s, so a separate numeric clock
            // is exposed)
            shikisha
                .set(
                    "epoch_ms",
                    lua.create_function(|_, ()| {
                        Ok(std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|d| d.as_millis() as i64)
                            .unwrap_or(0))
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
            // Text to a value and back. They reach nothing and change nothing:
            // what an AI answers in JSON is read with the first, and a table
            // handed to the page or put in a prompt is written with the second
            shikisha
                .set(
                    "json_decode",
                    lua.create_function(|lua, text: String| {
                        match serde_json::from_str::<serde_json::Value>(text.trim()) {
                            Ok(v) => Ok((json_to_lua(lua, &v)?, Value::Nil)),
                            Err(e) => Ok((Value::Nil, Value::String(lua.create_string(e.to_string())?))),
                        }
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
            shikisha
                .set(
                    "json_encode",
                    lua.create_function(|_, v: Value| Ok(lua_to_json(&v).to_string()))
                        .map_err(lerr)?,
                )
                .map_err(lerr)?;
            // What changed between two texts, written the way git writes a
            // diff. It is handed the texts, never told where to find them --
            // so the same command serves a file, a page, a reply and a
            // recording, and none of them had to be built into it
            shikisha
                .set(
                    "diff",
                    lua.create_function(
                        |_, (before, after, opts): (String, String, Option<Table>)| {
                            let name = match &opts {
                                Some(t) => t.get::<Option<String>>("name")?.unwrap_or_default(),
                                None => String::new(),
                            };
                            let context = match &opts {
                                Some(t) => t.get::<Option<usize>>("context")?,
                                None => None,
                            };
                            Ok(crate::diff::unified(
                                &before,
                                &after,
                                &name,
                                context.unwrap_or(crate::diff::CONTEXT),
                            ))
                        },
                    )
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            let c = Rc::clone(&commands);
            shikisha
                .set(
                    "log",
                    lua.create_function(move |_, text: String| {
                        c.borrow_mut().push(Command::Log(text));
                        Ok(())
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        // File/HTTP access is only allowed through a "registered gateway"
        // (caps.rs). Raw io/os is never granted; only Rust-side functions
        // are injected
        {
            let c = Caps::clone(&caps);
            shikisha
                .set(
                    "write_file",
                    lua.create_function(move |_, (name, rel, data): (String, String, String)| {
                        c.write(&name, &rel, &data)
                            .map_err(|e| mlua::Error::runtime(e.to_string()))
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            let c = Caps::clone(&caps);
            shikisha
                .set(
                    "read_file",
                    lua.create_function(move |_, (name, rel): (String, String)| {
                        c.read(&name, &rel)
                            .map_err(|e| mlua::Error::runtime(e.to_string()))
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            // What is in a folder. The shape `sftp_ls` answers in, so that the
            // two sides of a transfer are read the same way and a walk written
            // for one reads the same written for the other
            let rows = |lua: &mlua::Lua, list: Vec<crate::ssh::Entry>| -> mlua::Result<Table> {
                let out = lua.create_table()?;
                for (i, e) in list.into_iter().enumerate() {
                    let row = lua.create_table()?;
                    row.set("name", e.name)?;
                    row.set("dir", e.dir)?;
                    row.set("size", e.size)?;
                    row.set("modified", e.modified)?;
                    out.set(i + 1, row)?;
                }
                Ok(out)
            };
            let c = Rc::clone(&caps);
            shikisha
                .set(
                    "list_files",
                    lua.create_function(move |lua, (name, rel): (String, Option<String>)| {
                        rows(lua, c.list(&name, rel.as_deref().unwrap_or(""))
                            .map_err(|e| mlua::Error::runtime(e.to_string()))?)
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
            let c = Rc::clone(&caps);
            shikisha
                .set(
                    "list_path",
                    lua.create_function(move |lua, p: String| {
                        rows(lua, c.list_raw(&p)
                            .map_err(|e| mlua::Error::runtime(e.to_string()))?)
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            let c = Caps::clone(&caps);
            shikisha
                .set(
                    "http",
                    lua.create_function(move |_, (name, body): (String, String)| {
                        c.http(&name, &body)
                            .map_err(|e| mlua::Error::runtime(e.to_string()))
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        // For power users: raw paths / raw URLs (always fails if allow_dirs / allow_hosts is empty)
        {
            let c = Caps::clone(&caps);
            shikisha
                .set(
                    "write_path",
                    lua.create_function(move |_, (p, data): (String, String)| {
                        c.write_raw(&p, &data)
                            .map_err(|e| mlua::Error::runtime(e.to_string()))
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            let c = Caps::clone(&caps);
            shikisha
                .set(
                    "read_path",
                    lua.create_function(move |_, p: String| {
                        c.read_raw(&p)
                            .map_err(|e| mlua::Error::runtime(e.to_string()))
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            let c = Caps::clone(&caps);
            shikisha
                .set(
                    "http_raw",
                    lua.create_function(move |_, (url, body): (String, String)| {
                        c.http_raw(&url, &body)
                            .map_err(|e| mlua::Error::runtime(e.to_string()))
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            // Rally recording. The orchestrator appends each turn's
            // executed Lua, keeping it in a form that can be pasted back in
            // to replay. Trusted (orchestrator) side only — never exposed
            // to the AI-authored Lua sandbox
            shikisha
                .set(
                    "record_reset",
                    lua.create_function(|_, ()| {
                        rally_record_reset().map_err(|e| mlua::Error::runtime(e.to_string()))
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
            shikisha
                .set(
                    "record",
                    lua.create_function(|_, text: String| {
                        rally_record_append(&text).map_err(|e| mlua::Error::runtime(e.to_string()))
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            // The rally hand-off area (exchange). A bridge for receiving
            // raw Lua the AI wrote byte-exact from a file, rather than by
            // "reading the screen". Orchestrator only (never exposed to
            // the sandbox).
            // exchange_new: create a folder for this run and return its
            // path (forward slashes normalized)
            shikisha
                .set(
                    "exchange_new",
                    lua.create_function(|_, ()| {
                        crate::exchange::new_run()
                            .map(|p| p.display().to_string().replace('\\', "/"))
                            .map_err(|e| mlua::Error::runtime(e.to_string()))
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
            // exchange_take: read the file, delete it, and return its contents (nil if absent). Consumes a temp file
            shikisha
                .set(
                    "exchange_take",
                    lua.create_function(|_, path: String| {
                        Ok(crate::exchange::take(std::path::Path::new(&path)))
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
            // exchange_append: append one move's worth to the record (record.lua)
            shikisha
                .set(
                    "exchange_append",
                    // `text` as a raw Lua string (see send_to_tab): an AI turn
                    // recorded into the transcript can carry invalid UTF-8, and
                    // a strict String conversion would raise and abort the round.
                    lua.create_function(|_, (path, text): (String, mlua::LuaString)| {
                        crate::exchange::append(std::path::Path::new(&path), &text.to_string_lossy())
                            .map_err(|e| mlua::Error::runtime(e.to_string()))
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
            // exchange_write: overwrite a file (stage the current screen for a
            // file-reading CLI operator). Same raw-string handling as append.
            shikisha
                .set(
                    "exchange_write",
                    lua.create_function(|_, (path, text): (String, mlua::LuaString)| {
                        crate::exchange::write(std::path::Path::new(&path), &text.to_string_lossy())
                            .map_err(|e| mlua::Error::runtime(e.to_string()))
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
            // lint: syntax-check the Lua only (never executes it). Returns
            // an error string if broken, nil if sound. The actual
            // permission sandboxing is enforced at run time by
            // run_scoped's environment
            shikisha
                .set(
                    "lint",
                    lua.create_function(|lua, code: String| match lint_lua(&code) {
                        None => Ok(Value::Nil),
                        Some(e) => Ok(Value::String(lua.create_string(e)?)),
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            // Run Lua written by the AI in a restricted environment
            // (browser functions only, on a single allowed tab). The
            // boundary that lets the orchestrator run untrusted input
            // (Lua generated from web content) without touching
            // file/http/raw secret values/other tabs
            let c = Caps::clone(&caps);
            // Whoever called this, the code being run was written by an AI --
            // that is the whole reason this door exists -- so it runs in the
            // AI's name and the name goes back afterwards
            let who = Rc::clone(&subject);
            shikisha
                .set(
                    "run_scoped",
                    lua.create_function(move |lua, (browser, code): (String, String)| {
                        let before = who.replace(crate::grants::Subject::Ai);
                        let out = run_scoped(lua, &c, &who, &browser, &code);
                        who.set(before);
                        out
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            // Drain the replay journal: the durable spellings of every op
            // executed since the last take. The orchestrator appends them to
            // the run's replay.lua — a script with no digest/ref dependency
            let c = Caps::clone(&caps);
            shikisha
                .set(
                    "take_replay",
                    lua.create_function(move |lua, ()| {
                        let t = lua.create_table()?;
                        for (i, line) in c.take_replay().into_iter().enumerate() {
                            t.set(i + 1, line)?;
                        }
                        Ok(t)
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            // The tab says which conversation it is running.
            //
            // No tab argument: the caller IS the tab. Inside the app that is
            // the tab whose hook fired; over the external API it is the tab
            // whose key opened the connection. Letting a caller name someone
            // else's tab would turn an authenticated report into a claim
            let c = Rc::clone(&commands);
            let o = Rc::clone(&current_origin);
            shikisha
                .set(
                    "set_session",
                    // A second argument `true`: the conversation begins
                    // afresh, not taken up again. A third `true`: it begins
                    // because a program started up, not because a person
                    // cleared the one running (see `Tab::hears_session`)
                    lua.create_function(move |_, (id, fresh, started): (String, Option<bool>, Option<bool>)| {
                        c.borrow_mut().push(Command::SetSession {
                            id,
                            fresh: fresh.unwrap_or(false),
                            started: started.unwrap_or(false),
                            origin: o.get(),
                        });
                        Ok(())
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            // The tab says what a person just asked the program in it. An AI
            // CLI's own hook reports it the moment a request is sent, which
            // also catches what was typed straight into the terminal -- the
            // input bar only sees what went through it.
            //
            // Same rule as set_session: the caller IS the tab
            let c = Rc::clone(&commands);
            let o = Rc::clone(&current_origin);
            shikisha
                .set(
                    "report_prompt",
                    // A second argument: the conversation it was asked in;
                    // a third, the sender's clock
                    lua.create_function(move |_, (text, from, sent): (String, Option<String>, Option<i64>)| {
                        c.borrow_mut().push(Command::ReportPrompt { text, from, sent_ms: sent.map_or(0, |v| v.max(0) as u64), origin: o.get() });
                        Ok(())
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            // The tab saying what it is doing, in the app's own vocabulary:
            // BUSY, QUESTION, DONE, WAIT.
            //
            // Same rule as set_session -- the caller IS the tab. This is how
            // an AI CLI's own hooks reach the state dot (`--hook state:BUSY`
            // and friends), and it is open to Lua for the same reason
            // set_status is: a script that knows something the screen cannot
            // show should not have to draw it and hope we read it back.
            //
            // The second argument is the sender's clock, and it exists
            // because these arrive by way of separate processes that were
            // told not to wait for each other: without it, "started working"
            // landing a moment after "finished" leaves the tab busy for good.
            let c = Rc::clone(&commands);
            let o = Rc::clone(&current_origin);
            shikisha
                .set(
                    "set_state",
                    // A third argument: the conversation that says it
                    lua.create_function(move |_, (state, sent, from): (String, Option<i64>, Option<String>)| {
                        // Refused here rather than dropped later: a name this
                        // app has never heard of is a mistake in whatever
                        // wrote it, and a silent one would show up as a dot
                        // that simply never moves
                        let known = crate::detect::TabState::from_label(&state).ok_or_else(|| {
                            mlua::Error::runtime(crate::i18n::tp(
                                "err.hooks.state",
                                &[("state", &state)],
                            ))
                        })?;
                        c.borrow_mut().push(Command::SetState {
                            state: known.label().to_string(),
                            sent_ms: sent.map(|v| v.max(0) as u64).unwrap_or_else(epoch_ms),
                            from,
                            origin: o.get(),
                        });
                        Ok(())
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            // What runs beside the conversation in this tab: helpers the
            // program runs on the side, which outlive the turn that started
            // them and are no process of the tab's, so nothing but the
            // program's own word can say they are there. The caller IS the
            // tab, as for set_state; an AI CLI's hooks report through these
            // (`--hook helper:up` and the list its end of turn carries).
            //
            // `set_helper(id, running)`: one helper began or ended.
            // `set_running({ids...}, other)`: the whole list as it stands, and
            // whether anything that is not a helper is still going
            let c = Rc::clone(&commands);
            let o = Rc::clone(&current_origin);
            shikisha
                .set(
                    "set_helper",
                    lua.create_function(move |_, (id, running, from): (String, bool, Option<String>)| {
                        let id = id.trim().to_string();
                        if id.is_empty() {
                            return Err(mlua::Error::runtime(crate::i18n::t("err.hooks.helper_id")));
                        }
                        c.borrow_mut().push(Command::SetHelper { id, running, from, origin: o.get() });
                        Ok(())
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
            let c = Rc::clone(&commands);
            let o = Rc::clone(&current_origin);
            shikisha
                .set(
                    "set_running",
                    lua.create_function(move |_, (ids, other, from): (Option<Vec<String>>, Option<bool>, Option<String>)| {
                        let helpers = ids
                            .unwrap_or_default()
                            .into_iter()
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                            .collect();
                        c.borrow_mut().push(Command::SetRunning { helpers, other: other.unwrap_or(false), from, origin: o.get() });
                        Ok(())
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
            // `report_asked(call, count, conversation)`: the program asked a
            // person `count` questions in its call `call` and went on
            // working. The tab says a person is wanted until they are
            // answered, or a message of the person's or the end of the turn
            // leaves them behind
            let c = Rc::clone(&commands);
            let o = Rc::clone(&current_origin);
            shikisha
                .set(
                    "report_asked",
                    lua.create_function(move |_, (call, count, from, sent): (String, usize, Option<String>, Option<i64>)| {
                        let sent_ms = sent.map_or(0, |v| v.max(0) as u64);
                        c.borrow_mut().push(Command::ReportAsked { call: call.trim().to_string(), count, from, sent_ms, origin: o.get() });
                        Ok(())
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            // What the thing in this tab is doing, in its own words.
            //
            // The state dot is READ OFF THE SCREEN and can only ever say
            // "busy" or "waiting"; this is the other half — an agent that
            // knows what it is doing saying so. Detection is for the CLIs that
            // will not tell us; this is for the ones that will.
            //
            // Keyed, so a build script and the agent driving it can both speak
            // without overwriting each other. No icon, no colour, no priority:
            // a tab row is eighteen columns wide, and a row that cannot show
            // them should not accept them
            let c = Rc::clone(&commands);
            let o = Rc::clone(&current_origin);
            shikisha
                .set(
                    "set_status",
                    lua.create_function(
                        move |_, (key, value, tab): (String, Option<String>, Option<Value>)| {
                            c.borrow_mut().push(Command::SetStatus {
                                key,
                                value: value.unwrap_or_default(),
                                target: tab.as_ref().map(tab_ref_of).transpose()?,
                                origin: o.get(),
                            });
                            Ok(())
                        },
                    )
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
            let c = Rc::clone(&commands);
            let o = Rc::clone(&current_origin);
            shikisha
                .set(
                    "set_progress",
                    lua.create_function(
                        move |_, (value, label, tab): (Option<f32>, Option<String>, Option<Value>)| {
                            c.borrow_mut().push(Command::SetProgress {
                                value: value.map(|v| v.clamp(0.0, 1.0)),
                                label: label.unwrap_or_default(),
                                target: tab.as_ref().map(tab_ref_of).transpose()?,
                                origin: o.get(),
                            });
                            Ok(())
                        },
                    )
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            // The division of the screen, in the same words the keys use.
            // Composable on purpose: "divide, and put the browser in the new
            // half" is these two lines, not a command of its own —
            //   shikisha.split_pane("right"); shikisha.show("br")
            let c = Rc::clone(&commands);
            shikisha
                .set(
                    "split_pane",
                    lua.create_function(move |_, dir: Option<String>| {
                        c.borrow_mut().push(Command::Pane(PaneOp::Split(split_dir_of(dir)?)));
                        Ok(())
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
            let c = Rc::clone(&commands);
            shikisha
                .set(
                    "close_pane",
                    lua.create_function(move |_, ()| {
                        c.borrow_mut().push(Command::Pane(PaneOp::Close));
                        Ok(())
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
            let c = Rc::clone(&commands);
            shikisha
                .set(
                    "focus_pane",
                    lua.create_function(move |_, dir: String| {
                        c.borrow_mut().push(Command::Pane(PaneOp::Focus(move_dir_of(&dir)?)));
                        Ok(())
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
            let c = Rc::clone(&commands);
            shikisha
                .set(
                    "equalize_panes",
                    lua.create_function(move |_, ()| {
                        c.borrow_mut().push(Command::Pane(PaneOp::Equalize));
                        Ok(())
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            // Run a whole chunk with everything in reach — loops, branches and
            // several primitives in one go. `run_scoped` is the walled version
            // of this (one browser, nothing else) and stays the one AI-authored
            // code gets; this one is for the people and programs that already
            // hold the keys: a script file, and the external API.
            //
            // Returns `(err, ...)`: the error text (nil when it ran) followed by
            // whatever the chunk returned — the values themselves, not a
            // rendering of them, so a caller can go on using them.
            //
            // Always at least two values, even when there is nothing to say.
            // Over the external API those become a JSON array, and a lone value
            // would collapse to a bare one: an answer of `"..."` would then read
            // as either an error or a returned string, with no way to tell
            shikisha
                .set(
                    "lua",
                    lua.create_function(move |lua, code: String| {
                        let mut out = MultiValue::new();
                        match compile_repl(lua, full_env(lua)?, "lua", &code)
                            .and_then(|f| f.call::<MultiValue>(()))
                        {
                            Ok(vals) => {
                                out.push_back(Value::Nil);
                                out.extend(vals);
                            }
                            Err(e) => {
                                out.push_back(Value::String(lua.create_string(e.to_string())?));
                            }
                        }
                        while out.len() < 2 {
                            out.push_back(Value::Nil);
                        }
                        Ok(out)
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            // git. The reading side of this app already has a path that never
            // launches git (`repo.rs`, which reads `.git/HEAD` so the sidebar
            // can answer during a rebase), and that stays as it is -- these are
            // the list and the diffs a person asked to see, which cannot be
            // read correctly without git itself. See docs/design/git-access.ja.md
        }
        // ── Files on another machine ──────────────────────────────
        // Written in Lua (see PRELUDE), because every one of them has to be
        // able to stop and let the window carry on. A transfer takes as long
        // as the link takes, and the engine runs on the main loop -- so the
        // command hands the work over and waits, the way asking the AI waits.
        // What each one means is `transfer`, reached from `parse_yield`
        {
            // The git panel's calls (see `crate::gitops`): the one answer a
            // script and the panel both get. Each finds the repository of the
            // tab it names -- nil is the caller -- and hands what came after
            // the tab over as it is
            for name in crate::gitops::PANEL {
                let c = Rc::clone(&places);
                let o = Rc::clone(&current_origin);
                let k = Caps::clone(&caps);
                let method = *name;
                shikisha
                    .set(
                        method,
                        lua.create_function(move |lua, args: mlua::Variadic<Value>| {
                            let tab = args.first().cloned().unwrap_or(Value::Nil);
                            let (dir, protect, git) = git_place(&c, &o, &tab)?;
                            let who = match crate::gitops::signs_in(method) {
                                Some(to_server) => Some(
                                    git.to_git(to_server, &|key| k.secret_value(key).ok())
                                        .map_err(mlua::Error::runtime)?,
                                ),
                                None => None,
                            };
                            let rest: Vec<serde_json::Value> = args.iter().skip(1).map(lua_to_json).collect();
                            let answer = crate::gitops::call(method, &dir, &protect, who.as_ref(), &rest)
                                .map_err(mlua::Error::runtime)?;
                            json_to_lua(lua, &answer)
                        })
                        .map_err(lerr)?,
                    )
                    .map_err(lerr)?;
            }
        }
        {
        }
        {
            // Only the files with a conflict. The first thing an AI asked to
            // untangle a merge needs, and the last thing to disappear
            let c = Rc::clone(&places);
            let o = Rc::clone(&current_origin);
            shikisha
                .set(
                    "git_conflicts",
                    lua.create_function(move |lua, tab: Value| {
                        let dir = git_folder(&c, &o, &tab)?;
                        let files = crate::git::conflicts(&dir)
                            .map_err(|e| mlua::Error::runtime(e.to_string()))?;
                        lua.create_sequence_from(files)
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
        }
        {
            let c = Rc::clone(&places);
            let o = Rc::clone(&current_origin);
            shikisha
                .set(
                    "git_log",
                    lua.create_function(move |lua, (tab, count): (Value, Option<u32>)| {
                        let dir = git_folder(&c, &o, &tab)?;
                        let commits = crate::git::log(&dir, count.unwrap_or(20))
                            .map_err(|e| mlua::Error::runtime(e.to_string()))?;
                        let out = lua.create_table()?;
                        for cm in commits {
                            let row = lua.create_table()?;
                            row.set("hash", cm.hash)?;
                            row.set("short", cm.short)?;
                            row.set("author", cm.author)?;
                            row.set("date", cm.date)?;
                            row.set("subject", cm.subject)?;
                            out.push(row)?;
                        }
                        Ok(out)
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
        }
        {
        }
        {
        }
        {
        }
        {
            // Write down what the branch in front was cut from
            let c = Rc::clone(&places);
            let o = Rc::clone(&current_origin);
            shikisha
                .set(
                    "git_set_base",
                    lua.create_function(move |_, (tab, base): (Value, String)| {
                        let dir = git_folder(&c, &o, &tab)?;
                        let here = crate::git::branch(&dir)
                            .map_err(|e| mlua::Error::runtime(e.to_string()))?
                            .ok_or_else(|| mlua::Error::runtime(crate::i18n::t("err.git.empty_branch")))?;
                        crate::git::record_base(&dir, &here, &base).map_err(|e| mlua::Error::runtime(e.to_string()))
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
        }
        {
            // The three that talk to a server. A script calling one of these
            // waits for it, and so does everything else in the app -- the
            // engine runs on the main loop. The panel does not call these: it
            // asks the same permission table and then hands the work to a
            // thread, because a window cannot wait on somebody's network
            // Each signs in as the account chosen for that folder, and does not
            // run at all where nobody has chosen one
            macro_rules! network {
                ($name:literal, $f:path) => {{
                    let c = Rc::clone(&places);
                    let o = Rc::clone(&current_origin);
                    let k = Caps::clone(&caps);
                    shikisha
                        .set(
                            $name,
                            lua.create_function(move |_, tab: Value| {
                                let (dir, _, who) = git_as(&c, &o, &tab, &k, true)?;
                                $f(&dir, &who).map_err(|e| mlua::Error::runtime(e.to_string()))
                            })
                            .map_err(lerr)?,
                        )
                        .map_err(lerr)?;
                }};
            }
            network!("git_fetch", crate::git::fetch);
            network!("git_pull", crate::git::pull);
            network!("git_push", crate::git::push);
            // The latest of a base, fetched from its server and merged in
            let c = Rc::clone(&places);
            let o = Rc::clone(&current_origin);
            let k = Caps::clone(&caps);
            shikisha
                .set(
                    "git_catch_up",
                    // With a third argument, the branch as pushed is fetched too,
                    // and a folder behind it refused -- a pull request's branch
                    lua.create_function(move |lua, (tab, base, head): (Value, String, Option<String>)| {
                        let (dir, _, who) = git_as(&c, &o, &tab, &k, true)?;
                        let taken = crate::git::catch_up_for(&dir, head.as_deref(), &base, &who)
                            .map_err(|e| mlua::Error::runtime(e.to_string()))?;
                        let row = lua.create_table()?;
                        row.set("taken", taken)?;
                        Ok(row)
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
        }
        {
            // The floor everything else is sugar over. Whatever git can do,
            // this can do -- which is why it is closed to an AI by default and
            // never appears on a screen. The words are split here rather than
            // handed to a shell, so `;` and `&&` reach git as arguments and
            // git refuses them
            // Anything here may talk to a server, so it runs as the account
            // chosen for the folder -- and, where none was chosen, with no
            // credentials at all rather than this machine's
            let c = Rc::clone(&places);
            let o = Rc::clone(&current_origin);
            let k = Caps::clone(&caps);
            shikisha
                .set(
                    "git_run",
                    lua.create_function(move |_, (tab, line): (Value, String)| {
                        let (dir, _, git) = git_place(&c, &o, &tab)?;
                        let who = git
                            .to_git(true, &|key| k.secret_value(key).ok())
                            .map_err(mlua::Error::runtime)?;
                        let args = crate::git::split_args(&line);
                        if args.is_empty() {
                            return Err(mlua::Error::runtime(crate::i18n::t("err.git.empty_run")));
                        }
                        let borrowed: Vec<&str> = args.iter().map(String::as_str).collect();
                        crate::git::run_as(&dir, &borrowed, "", crate::git::LIMIT, &who)
                            .map_err(|e| mlua::Error::runtime(e.to_string()))
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        {
            // GitHub: the issues and pull requests of the repository a tab
            // works in, as the git account that repository's project chose.
            // Each waits for GitHub like the git commands that talk to a
            // server do; the Issue tab asks the same permission table and
            // hands the work to a thread
            macro_rules! github {
                ($name:literal, |$lua:ident, $repo:ident, $hub:ident, $args:ident| $body:expr) => {{
                    let c = Rc::clone(&places);
                    let o = Rc::clone(&current_origin);
                    let k = Caps::clone(&caps);
                    shikisha
                        .set(
                            $name,
                            lua.create_function(
                                move |$lua, (tab, $args): (Value, mlua::Variadic<Value>)| {
                                    let ($repo, $hub) = github_hub(&c, &o, &tab, &k)?;
                                    let out: anyhow::Result<serde_json::Value> = $body;
                                    out.map_err(|e| mlua::Error::runtime(format!("{e:#}")))
                                        .and_then(|v| json_to_lua($lua, &v))
                                },
                            )
                            .map_err(lerr)?,
                        )
                        .map_err(lerr)?;
                }};
            }
            let arg = |args: &mlua::Variadic<Value>, i: usize| args.get(i).map(lua_to_json).unwrap_or(serde_json::Value::Null);
            // A number as Lua writes one, or as a person does: 12, 12.0, "12", "#12"
            let number = |v: &serde_json::Value| -> anyhow::Result<u64> {
                v.as_u64()
                    .or_else(|| v.as_f64().filter(|f| *f >= 1.0 && f.fract() == 0.0).map(|f| f as u64))
                    .or_else(|| v.as_str().and_then(|s| s.trim().trim_start_matches('#').parse().ok()))
                    .ok_or_else(|| anyhow::anyhow!(crate::i18n::t("err.github.number")))
            };
            // One name or a list of them
            let strings = |v: &serde_json::Value| -> Vec<String> {
                match v {
                    serde_json::Value::String(s) => vec![s.clone()],
                    serde_json::Value::Array(a) => a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect(),
                    _ => Vec::new(),
                }
            };
            github!("github_issues", |lua, repo, hub, args| {
                hub.issues(&repo, &crate::github::Query::from_json(&arg(&args, 0)))
            });
            github!("github_prs", |lua, repo, hub, args| {
                hub.pulls(&repo, &crate::github::Query::from_json(&arg(&args, 0)))
            });
            // An issue or pull request named by its number in the tab's own
            // repository, or -- one of another repository the account sees,
            // as a GitHub Project's cards can be -- as "owner/repo#12"
            let target = move |repo: &crate::github::Repo, v: &serde_json::Value| -> anyhow::Result<(crate::github::Repo, u64)> {
                if let Some((slug, n)) = v.as_str().and_then(|s| s.trim().split_once('#')).filter(|(slug, _)| slug.contains('/')) {
                    let other = crate::github::Repo::parse(slug).ok_or_else(|| anyhow::anyhow!(crate::i18n::t("err.ghproject.bad_repo")))?;
                    return Ok((other, number(&serde_json::json!(n))?));
                }
                Ok((repo.clone(), number(v)?))
            };
            github!("github_issue", |lua, repo, hub, args| {
                target(&repo, &arg(&args, 0)).and_then(|(repo, n)| hub.issue(&repo, n))
            });
            github!("github_pr", |lua, repo, hub, args| {
                target(&repo, &arg(&args, 0)).and_then(|(repo, n)| hub.pull(&repo, n))
            });
            github!("github_issue_edit", |lua, repo, hub, args| {
                target(&repo, &arg(&args, 0)).and_then(|(repo, n)| hub.edit_issue(&repo, n, &arg(&args, 1)))
            });
            github!("github_sub_issue_add", |lua, repo, hub, args| {
                let replace = arg(&args, 2).get("replace").and_then(|r| r.as_bool()).unwrap_or(false);
                target(&repo, &arg(&args, 0)).and_then(|(repo, n)| {
                    hub.sub_add(&repo, n, arg(&args, 1).as_str().unwrap_or_default(), replace).map(|()| serde_json::Value::Bool(true))
                })
            });
            github!("github_sub_issue_remove", |lua, repo, hub, args| {
                target(&repo, &arg(&args, 0)).and_then(|(repo, n)| {
                    hub.sub_remove(&repo, n, arg(&args, 1).as_str().unwrap_or_default()).map(|()| serde_json::Value::Bool(true))
                })
            });
            github!("github_sub_issue_move", |lua, repo, hub, args| {
                let after = arg(&args, 2);
                target(&repo, &arg(&args, 0)).and_then(|(repo, n)| {
                    hub.sub_move(&repo, n, arg(&args, 1).as_str().unwrap_or_default(), after.as_str()).map(|()| serde_json::Value::Bool(true))
                })
            });
            github!("github_issue_create", |lua, repo, hub, args| {
                let o = arg(&args, 0);
                let s = |k: &str| o.get(k).and_then(|x| x.as_str()).unwrap_or_default().to_string();
                let none = serde_json::Value::Null;
                hub.create_issue(
                    &repo,
                    &s("title"),
                    &s("body"),
                    &strings(o.get("labels").unwrap_or(&none)),
                    &strings(o.get("assignees").unwrap_or(&none)),
                )
            });
            github!("github_pr_create", |lua, repo, hub, args| {
                let o = arg(&args, 0);
                let s = |k: &str| o.get(k).and_then(|x| x.as_str()).unwrap_or_default().to_string();
                hub.create_pull(
                    &repo,
                    &s("title"),
                    &s("body"),
                    &s("head"),
                    &s("base"),
                    o.get("draft").and_then(|d| d.as_bool()).unwrap_or(false),
                )
            });
            github!("github_comment", |lua, repo, hub, args| {
                target(&repo, &arg(&args, 0)).and_then(|(repo, n)| hub.comment(&repo, n, arg(&args, 1).as_str().unwrap_or_default()))
            });
            github!("github_issue_state", |lua, repo, hub, args| {
                let state = arg(&args, 1).as_str().unwrap_or_default().to_string();
                let of = arg(&args, 2).get("duplicate_of").and_then(|d| number(d).ok());
                target(&repo, &arg(&args, 0))
                    .and_then(|(repo, n)| hub.set_issue_state(&repo, n, &state, of).map(|()| serde_json::Value::Bool(true)))
            });
            github!("github_pr_state", |lua, repo, hub, args| {
                let open = arg(&args, 1).as_str() == Some("open");
                target(&repo, &arg(&args, 0)).and_then(|(repo, n)| hub.set_pull_state(&repo, n, open).map(|()| serde_json::Value::Bool(true)))
            });
            github!("github_pr_merge", |lua, repo, hub, args| {
                // An automation says how, and may say the commit it read the
                // checks of (`{head = "<sha>"}`): merged only if still there
                let head = arg(&args, 2).get("head").and_then(|h| h.as_str()).map(str::to_string);
                number(&arg(&args, 0)).and_then(|n| hub.merge_pull(&repo, n, arg(&args, 1).as_str().unwrap_or_default(), head.as_deref()))
            });
            github!("github_labels", |lua, repo, hub, args| {
                let _ = &args;
                hub.labels(&repo).map(|l| serde_json::json!(l))
            });
            github!("github_assignees", |lua, repo, hub, args| {
                let _ = &args;
                hub.assignees(&repo).map(|l| serde_json::json!(l))
            });
            // GitHub Projects, read and written as the account of the project
            // the tab is in: the ones that matter to its repository, one as a
            // view of it shows it, and one card's value in one field
            github!("github_projects", |lua, repo, hub, args| {
                let _ = &args;
                crate::ghproject::list(&hub, &repo)
            });
            github!("github_project", |lua, repo, hub, args| {
                let _ = &repo;
                let at = arg(&args, 0);
                let opts = arg(&args, 1);
                crate::ghproject::GhRef::parse(at.as_str().unwrap_or_default())
                    .ok_or_else(|| anyhow::anyhow!(crate::i18n::t("err.ghproject.bad_ref")))
                    .and_then(|at| {
                        crate::ghproject::read(
                            &hub,
                            &at,
                            crate::ghproject::Want {
                                view: opts.get("view").and_then(|v| number(v).ok()),
                                filter: opts.get("filter").and_then(|f| f.as_str()),
                                most: opts.get("most").and_then(|m| number(m).ok()),
                                archived: opts.get("archived").and_then(|a| a.as_bool()).unwrap_or(false),
                            },
                        )
                    })
            });
            github!("github_project_set", |lua, repo, hub, args| {
                let _ = &repo;
                let id = |i: usize| arg(&args, i).as_str().unwrap_or_default().to_string();
                crate::ghproject::set_value(&hub, &id(0), &id(1), &id(2), &arg(&args, 3)).map(|()| serde_json::Value::Bool(true))
            });
            // The cards themselves: a new one (a draft, or an issue or pull
            // request put on the board) with the values and place it starts
            // with, a card's place, one archived or brought back, one taken
            // off, a draft's words, and the issue made of a draft
            github!("github_project_add", |lua, repo, hub, args| {
                let _ = &repo;
                let opts = arg(&args, 2);
                let values: Vec<serde_json::Value> = match opts.get("values") {
                    // Given as a table of field id = value, the way Lua writes it
                    Some(serde_json::Value::Object(m)) => {
                        m.iter().map(|(k, v)| serde_json::json!({"field": k, "value": v})).collect()
                    }
                    _ => Vec::new(),
                };
                crate::ghproject::add(
                    &hub,
                    arg(&args, 0).as_str().unwrap_or_default(),
                    &arg(&args, 1),
                    &values,
                    opts.get("after").and_then(|a| a.as_str()),
                )
            });
            github!("github_project_move", |lua, repo, hub, args| {
                let _ = &repo;
                let id = |i: usize| arg(&args, i).as_str().unwrap_or_default().to_string();
                let after = arg(&args, 2);
                crate::ghproject::move_card(&hub, &id(0), &id(1), after.as_str()).map(|()| serde_json::Value::Bool(true))
            });
            github!("github_project_archive", |lua, repo, hub, args| {
                let _ = &repo;
                let id = |i: usize| arg(&args, i).as_str().unwrap_or_default().to_string();
                let restore = arg(&args, 2).get("restore").and_then(|r| r.as_bool()).unwrap_or(false);
                crate::ghproject::archive(&hub, &id(0), &id(1), restore).map(|()| serde_json::Value::Bool(true))
            });
            github!("github_project_remove", |lua, repo, hub, args| {
                let _ = &repo;
                let id = |i: usize| arg(&args, i).as_str().unwrap_or_default().to_string();
                crate::ghproject::remove(&hub, &id(0), &id(1)).map(|()| serde_json::Value::Bool(true))
            });
            github!("github_project_draft", |lua, repo, hub, args| {
                let _ = &repo;
                let o = arg(&args, 1);
                let s = |k: &str| o.get(k).and_then(|x| x.as_str());
                let draft = arg(&args, 0).as_str().unwrap_or_default().to_string();
                let given = |k: &str| o.get(k).map(&strings).unwrap_or_default();
                // Said whole, or as who is put on and taken off those it has now
                let _turn = crate::ghproject::turn();
                let people = if o.get("add_assignees").is_some() || o.get("remove_assignees").is_some() {
                    crate::ghproject::draft_people(&hub, &draft, &given("add_assignees"), &given("remove_assignees")).map(Some)
                } else {
                    Ok(o.get("assignees").map(&strings))
                };
                people
                    .and_then(|people| crate::ghproject::draft(&hub, &draft, s("title"), s("body"), people.as_deref()))
                    .map(|()| serde_json::Value::Bool(true))
            });
            github!("github_project_to_issue", |lua, repo, hub, args| {
                // Into the tab's own repository unless another is named
                let into = arg(&args, 1).as_str().map(str::to_string).unwrap_or_else(|| format!("{}/{}", repo.owner, repo.name));
                crate::ghproject::to_issue(&hub, arg(&args, 0).as_str().unwrap_or_default(), &into, None, None)
            });
            // The board itself: its views, its fields and their choices, its
            // own words, the reports of how it stands, what it is linked to,
            // who may do what on it, and a workflow taken off
            github!("github_project_view_add", |lua, repo, hub, args| {
                let _ = &repo;
                let id = |i: usize| arg(&args, i).as_str().unwrap_or_default().to_string();
                crate::ghproject::view_make(&hub, &id(0), &id(1), arg(&args, 2).as_str().unwrap_or("table"))
            });
            github!("github_project_view_set", |lua, repo, hub, args| {
                let _ = &repo;
                crate::ghproject::view_change(&hub, arg(&args, 0).as_str().unwrap_or_default(), &arg(&args, 1)).map(|()| serde_json::Value::Bool(true))
            });
            github!("github_project_view_remove", |lua, repo, hub, args| {
                let _ = &repo;
                crate::ghproject::view_remove(&hub, arg(&args, 0).as_str().unwrap_or_default()).map(|()| serde_json::Value::Bool(true))
            });
            github!("github_project_field_add", |lua, repo, hub, args| {
                let _ = &repo;
                crate::ghproject::field_make(&hub, arg(&args, 0).as_str().unwrap_or_default(), &arg(&args, 1))
            });
            github!("github_project_field_set", |lua, repo, hub, args| {
                let _ = &repo;
                crate::ghproject::field_change(&hub, arg(&args, 0).as_str().unwrap_or_default(), &arg(&args, 1)).map(|()| serde_json::Value::Bool(true))
            });
            github!("github_project_field_remove", |lua, repo, hub, args| {
                let _ = &repo;
                crate::ghproject::field_remove(&hub, arg(&args, 0).as_str().unwrap_or_default()).map(|()| serde_json::Value::Bool(true))
            });
            github!("github_project_about", |lua, repo, hub, args| {
                let _ = &repo;
                crate::ghproject::GhRef::parse(arg(&args, 0).as_str().unwrap_or_default())
                    .ok_or_else(|| anyhow::anyhow!(crate::i18n::t("err.ghproject.bad_ref")))
                    .and_then(|at| crate::ghproject::about(&hub, &at))
            });
            github!("github_project_create", |lua, repo, hub, args| {
                // The tab's own repository's owner unless another is named;
                // linked to the tab's repository unless told not to
                let o = arg(&args, 1);
                let owner = o.get("owner").and_then(|x| x.as_str()).unwrap_or(&repo.owner).to_string();
                let linked = match o.get("link") {
                    Some(serde_json::Value::Bool(false)) => None,
                    Some(serde_json::Value::String(r)) => Some(r.clone()),
                    _ => Some(format!("{}/{}", repo.owner, repo.name)),
                };
                crate::ghproject::make(&hub, &owner, arg(&args, 0).as_str().unwrap_or_default(), linked.as_deref())
            });
            github!("github_project_copy", |lua, repo, hub, args| {
                let o = arg(&args, 2);
                let owner = o.get("owner").and_then(|x| x.as_str()).unwrap_or(&repo.owner).to_string();
                crate::ghproject::copy(
                    &hub,
                    arg(&args, 0).as_str().unwrap_or_default(),
                    &owner,
                    arg(&args, 1).as_str().unwrap_or_default(),
                    o.get("drafts").and_then(|d| d.as_bool()).unwrap_or(false),
                )
            });
            github!("github_project_update", |lua, repo, hub, args| {
                let _ = &repo;
                crate::ghproject::change(&hub, arg(&args, 0).as_str().unwrap_or_default(), &arg(&args, 1)).map(|()| serde_json::Value::Bool(true))
            });
            github!("github_project_delete", |lua, repo, hub, args| {
                let _ = &repo;
                crate::ghproject::delete(&hub, arg(&args, 0).as_str().unwrap_or_default()).map(|()| serde_json::Value::Bool(true))
            });
            github!("github_project_template", |lua, repo, hub, args| {
                let _ = &repo;
                let on = arg(&args, 1).as_bool().unwrap_or(true);
                crate::ghproject::template(&hub, arg(&args, 0).as_str().unwrap_or_default(), on).map(|()| serde_json::Value::Bool(true))
            });
            github!("github_project_status", |lua, repo, hub, args| {
                let _ = &repo;
                let what = arg(&args, 1);
                let update = what.get("update").and_then(|u| u.as_str()).map(str::to_string);
                crate::ghproject::status_write(&hub, arg(&args, 0).as_str().unwrap_or_default(), update.as_deref(), &what)
            });
            github!("github_project_status_remove", |lua, repo, hub, args| {
                let _ = &repo;
                crate::ghproject::status_remove(&hub, arg(&args, 0).as_str().unwrap_or_default()).map(|()| serde_json::Value::Bool(true))
            });
            github!("github_project_link", |lua, repo, hub, args| {
                // The tab's own repository unless another is named
                let o = arg(&args, 1);
                let to = o.get("repo").and_then(|x| x.as_str()).map(str::to_string).unwrap_or_else(|| format!("{}/{}", repo.owner, repo.name));
                let on = o.get("on").and_then(|x| x.as_bool()).unwrap_or(true);
                crate::ghproject::link(&hub, arg(&args, 0).as_str().unwrap_or_default(), &to, on).map(|()| serde_json::Value::Bool(true))
            });
            github!("github_project_access", |lua, repo, hub, args| {
                let _ = &repo;
                let people = arg(&args, 1);
                crate::ghproject::access(&hub, arg(&args, 0).as_str().unwrap_or_default(), people.as_array().map(|p| p.as_slice()).unwrap_or_default())
            });
            github!("github_project_workflow_remove", |lua, repo, hub, args| {
                let _ = &repo;
                crate::ghproject::workflow_remove(&hub, arg(&args, 0).as_str().unwrap_or_default()).map(|()| serde_json::Value::Bool(true))
            });
        }
        {
            // Every primitive there is, read off the table itself at the moment
            // it is asked. Not a hand-kept list: one written by hand would
            // answer for the day it was written, and the external API's idea of
            // what exists would drift from what Lua actually has
            // ...and it answers for whoever is asking: a command switched off
            // for an AI is not on the list an AI is handed, so "what can I do
            // here" and "what happens if I try" can never disagree
            let c = Caps::clone(&caps);
            let who = Rc::clone(&subject);
            shikisha
                .set(
                    "list",
                    lua.create_function(move |lua, ()| {
                        let mut names = primitive_names(lua)?;
                        names.retain(|n| c.allows(n, who.get()));
                        names.sort();
                        lua.create_sequence_from(names)
                    })
                    .map_err(lerr)?,
                )
                .map_err(lerr)?;
        }
        lua.globals().set("shikisha", shikisha).map_err(lerr)?;
        lua.load(PRELUDE).exec().map_err(lerr)?;
        // The page verbs the room binds and this table has no version of,
        // reaching any page. After the prelude, whose own `ai_choose` and
        // `ai_text` wait without holding the program still, and so are kept
        {
            let room = room_verbs(&lua, &caps, &subject, None).map_err(lerr)?;
            let outside: Table = lua.globals().get("shikisha").map_err(lerr)?;
            for pair in room.pairs::<String, Value>() {
                let (k, v) = pair.map_err(lerr)?;
                if !outside.contains_key(k.as_str()).map_err(lerr)? {
                    outside.set(k, v).map_err(lerr)?;
                }
            }
        }
        lua.load(SLICED_SETTLE).exec().map_err(lerr)?;
        // Last, so it covers the prelude's commands as well as Rust's
        guard_table(&lua, &caps, &subject).map_err(lerr)?;

        Ok(Self {
            lua,
            commands,
            current_origin,
            states,
            outputs,
            screens,
            logs,
            places,
            desk,
            pending: Vec::new(),
            scripts: Vec::new(),
            attach: Attach::default(),
            caps,
            remote_url,
            replies,
            ai_engine,
            snippets: Vec::new(),
            budget,
            subject,
        })
    }


    /// Run composer-typed Lua (▶ run mode) against one browser, in the very
    /// sandbox the rally runs AI-authored code in: browser functions on that
    /// one tab, nothing else. None on success, the error text on failure
    /// Call one primitive by the name Lua calls it by, with positional
    /// arguments. The door the external API knocks on.
    ///
    /// Dispatch is a lookup in the `shikisha` table, not a list of arms: a
    /// primitive written for Lua is reachable from outside the same minute,
    /// and nothing here has to be told about it. Several return values come
    /// back as an array, since that is what the caller was handed.
    /// The same call, made in the name of the tab whose token opened the
    /// connection.
    ///
    /// What that tab sends then inherits its chain depth, exactly as it would
    /// if it had gone through the screen — the runaway brake counts AI handing
    /// work to AI, and this door must not be the way around it. A caller from
    /// outside every tab counts as a person: the chain starts over.
    pub fn call_primitive_as(
        &self,
        caller: Option<&str>,
        subject: crate::grants::Subject,
        method: &str,
        params: &[serde_json::Value],
    ) -> std::result::Result<serde_json::Value, String> {
        let was = self.subject.replace(subject);
        let out = self.call_primitive_from(caller, method, params);
        self.subject.set(was);
        out
    }

    fn call_primitive_from(
        &self,
        caller: Option<&str>,
        method: &str,
        params: &[serde_json::Value],
    ) -> std::result::Result<serde_json::Value, String> {
        let previously = self.current_origin.get();
        // Which screen is calling. Looked up among the screens (`places`, one
        // row per screen in screen order) and not among the tabs, because the
        // number that comes out of this is `origin`: what every report the call
        // makes -- the conversation it is running, what it was just asked, what
        // state it is in -- is then written down against.
        //
        // The loop carries those out by screen number. Counting the tabs
        // instead gave the right answer only while every screen was a tab: put
        // a page anywhere but last and a tab's report landed on whichever tab
        // stood at that position -- one CLI's conversation id written against
        // another tab, which at the next start resumed one conversation in two
        // places and lost the other
        let origin = caller
            .and_then(|c| {
                let places = self.places.borrow();
                let keys: Vec<TabKey> = places.iter().map(|p| p.key.clone()).collect();
                TabRef::Name(c.to_string()).resolve(&keys)
            })
            .unwrap_or(0);
        self.current_origin.set(origin);
        let out = self.call_primitive(method, params);
        self.current_origin.set(previously);
        out
    }

    pub fn call_primitive(
        &self,
        method: &str,
        params: &[serde_json::Value],
    ) -> std::result::Result<serde_json::Value, String> {
        let _budget = self.budget.arm();
        let sh: Table = self.lua.globals().get("shikisha").map_err(|e| e.to_string())?;
        let Ok(Value::Function(f)) = sh.get::<Value>(method) else {
            return Err(format!("no such primitive: {method}"));
        };
        let mut args = MultiValue::new();
        for p in params {
            args.push_back(json_to_lua(&self.lua, p).map_err(|e| e.to_string())?);
        }
        // Driven as a coroutine rather than simply called, because a command
        // that has to stop and wait -- a transfer, a sleep, a question put to
        // the AI -- can only stop inside one. Called plainly, those failed
        // outright here. The waiting is done where this stands, which is what
        // the caller of a door like this is already doing
        let thread = self.lua.create_thread(f).map_err(|e| e.to_string())?;
        let mut send = args;
        let vals: MultiValue = loop {
            let got: MultiValue = thread.resume(send).map_err(|e| e.to_string())?;
            if thread.status() != ThreadStatus::Resumable {
                break got;
            }
            let wait = self.parse_yield(&got).map_err(|e| e.to_string())?;
            send = self.finish_here(wait)?;
        };
        let mut out: Vec<serde_json::Value> = vals.iter().map(lua_to_json).collect();
        Ok(match out.len() {
            0 => serde_json::Value::Null,
            1 => out.remove(0),
            _ => serde_json::Value::Array(out),
        })
    }

    /// Wait for what a coroutine stopped on, here, rather than handing it to
    /// the main loop.
    ///
    /// Used only by `call_primitive`, whose caller is already waiting for an
    /// answer. Watching a tab's screen is the one thing that cannot be done
    /// this way -- the screen is redrawn by the loop this is standing in, so
    /// waiting for it here would be waiting for something that cannot happen
    fn finish_here(&self, wait: WaitKind) -> std::result::Result<MultiValue, String> {
        let text = |s: &str| {
            self.lua
                .create_string(s)
                .map(Value::String)
                .unwrap_or(Value::Nil)
        };
        match wait {
            WaitKind::Sleep { deadline } => {
                let now = Instant::now();
                if deadline > now {
                    std::thread::sleep(deadline - now);
                }
                Ok(MultiValue::from_vec(vec![Value::Boolean(true)]))
            }
            WaitKind::File { act, rx, deadline } => {
                let left = deadline.saturating_duration_since(Instant::now());
                let said = rx
                    .recv_timeout(left)
                    .unwrap_or_else(|_| Err(crate::i18n::t("err.hooks.file_timeout")));
                Ok(self.file_answer(&act, said))
            }
            WaitKind::Ai { rx, deadline } => {
                let left = deadline.saturating_duration_since(Instant::now());
                Ok(match rx.recv_timeout(left) {
                    Ok(Ok(said)) => MultiValue::from_vec(vec![text(&said)]),
                    Ok(Err(why)) => MultiValue::from_vec(vec![Value::Nil, text(&why)]),
                    Err(_) => MultiValue::from_vec(vec![
                        Value::Nil,
                        text(&crate::i18n::t("err.hooks.ai_timeout")),
                    ]),
                })
            }
            WaitKind::Model { rx, deadline } => {
                let left = deadline.saturating_duration_since(Instant::now());
                let said = rx
                    .recv_timeout(left)
                    .unwrap_or_else(|_| Err(crate::i18n::t("err.hooks.ai_timeout")));
                Ok(self.model_answer(said))
            }
            WaitKind::Screen { .. } => Err(crate::i18n::t("err.hooks.no_screen_wait")),
        }
    }

    /// What `ai_choose` and `ai_text` hand back: the answer, or nothing and
    /// why, which the prelude raises
    fn model_answer(&self, said: Result<serde_json::Value, String>) -> MultiValue {
        let answer = said.and_then(|v| json_to_lua(&self.lua, &v).map_err(|e| e.to_string()));
        match answer {
            Ok(v) => MultiValue::from_vec(vec![v]),
            Err(why) => MultiValue::from_vec(vec![
                Value::Nil,
                self.lua.create_string(&why).map(Value::String).unwrap_or(Value::Nil),
            ]),
        }
    }

    pub fn run_browser_lua(&self, browser: &str, code: &str) -> Option<String> {
        let _budget = self.budget.arm();
        // Typed by the person in front of the window, so it runs in their
        // name -- the same room an AI gets, with their own permissions
        let was = self.subject.replace(crate::grants::Subject::Human);
        let ran = run_scoped(&self.lua, &self.caps, &self.subject, browser, code);
        self.subject.set(was);
        let out = match ran {
            Ok((Value::String(s), _)) => Some(s.to_string_lossy().to_string()),
            Ok(_) => None,
            Err(e) => Some(e.to_string()),
        };
        // The composer shows this error too, but the composer's display is
        // ephemeral — a failed ▶ run that leaves no trace is undebuggable
        // after the fact (only the error, never the code's output/values)
        if let Some(e) = &out {
            crate::append_hook_log(&format!("run lua error: {}", crate::runtime::log_words(e, 400)));
        }
        // Composer-run code is already durable Lua in the user's hands —
        // discard its journal so it never bleeds into a rally's replay.lua
        let _ = self.caps.take_replay();
        out
    }

    /// Reflect every tab's (identifier, state) on each detection tick
    pub fn set_states(&self, states: Vec<(TabKey, String)>) {
        *self.states.borrow_mut() = states;
    }

    /// Reflect every tab's (identifier, latest reply) on each detection tick, so an
    /// operator can read the AI tab it's driving via shikisha.tab_output.
    pub fn set_outputs(&self, outputs: Vec<(TabKey, String)>) {
        *self.outputs.borrow_mut() = outputs;
    }

    pub fn set_screens(&self, screens: Vec<(TabKey, String)>) {
        *self.screens.borrow_mut() = screens;
    }

    pub fn set_logs(&self, logs: Vec<(TabKey, std::path::PathBuf)>) {
        *self.logs.borrow_mut() = logs;
    }

    /// Start a piece of Lua that will answer later.
    ///
    /// The same road a hook takes: it runs in a coroutine, so `ai_ask` and
    /// `sleep` inside it suspend rather than stopping the window. When it
    /// finishes, what it returned turns up in `take_snippets` under this tag.
    ///
    /// It runs in the person's name, because the person pressed the button that
    /// asked for it -- the permission table sees the same subject it would if
    /// they had typed the same line into the composer.
    pub fn start_snippet(&mut self, tag: &str, code: &str) {
        let _budget = self.budget.arm();
        self.subject.set(crate::grants::Subject::Human);
        let started = (|| -> mlua::Result<()> {
            let func = compile_repl(&self.lua, self.lua.globals(), "snippet", code)?;
            let thread = self.lua.create_thread(func)?;
            self.resume_thread(thread, &format!("{SNIPPET}{tag}"), 0, MultiValue::new());
            Ok(())
        })();
        if let Err(e) = started {
            self.snippets.push((tag.to_string(), Err(plain_lua_error(&e.to_string()))));
        }
    }

    /// The snippets that have finished since this was last called
    pub fn take_snippets(&mut self) -> Vec<(String, Result<String, String>)> {
        std::mem::take(&mut self.snippets)
    }

    /// Which assistant AI `ai_ask` should ask. Set from config on load and on
    /// reload, so a change takes effect without a restart
    pub fn set_ai_engine(&self, engine: Option<String>) {
        *self.ai_engine.borrow_mut() = engine;
    }

    /// Where each screen is working, and what its folder guards. Pushed in on
    /// the same tick as the states, so that naming a tab is enough to name the
    /// repository it sits in.
    ///
    /// **One row per screen, in screen order** -- what
    /// [`crate::runtime::places_by_surface`] builds, and nothing else. It is
    /// not only a lookup table: a row's position is the number a call from
    /// that screen is credited with (`call_primitive_from`), and that number
    /// is what the loop carries the call's reports out under
    pub fn set_places(&self, places: Vec<TabPlace>) {
        *self.places.borrow_mut() = places;
    }

    /// Which desk this engine is running for, by the name its settings are
    /// written under. Pushed in with the places, so a rename is picked up on
    /// the next tick like everything else about the desk
    pub fn set_desk_name(&self, name: Option<String>) {
        *self.desk.borrow_mut() = name;
    }

    /// The phone board's URL (token included), or None while remote is off.
    /// Orchestrators put it into "a human is needed" notifications so the
    /// person can act from wherever the notification reached them
    pub fn set_remote_url(&self, url: Option<String>) {
        *self.remote_url.borrow_mut() = url;
    }

    /// Where reply pages live. Set when the remote comes up, cleared when it
    /// goes: a link written while it is off would point at nothing.
    pub fn set_replies(&self, at: Option<(String, std::sync::Arc<crate::reply::Book>)>) {
        *self.replies.borrow_mut() = at;
    }

    /// Drop any loop waiting on that tab (on exit / restart)
    pub fn cancel_tab(&mut self, tab: usize) {
        let dropped: Vec<Pending> = {
            let (keep, drop): (Vec<_>, Vec<_>) =
                std::mem::take(&mut self.pending).into_iter().partition(|p| p.origin != tab);
            self.pending = keep;
            drop
        };
        for p in dropped {
            let _ = self.lua.remove_registry_value(p.key);
        }
    }

    /// Drop every waiting loop (emergency stop)
    pub fn cancel_all(&mut self) {
        self.cancel_where(&|_| true);
    }

    /// Drop what automation is waiting on, and leave what a person started
    /// from a panel or a button: turning automation off is not a stop of
    /// those (see `tick_panel_pending`)
    pub fn cancel_automation(&mut self) {
        self.cancel_where(&|p| p.hook != PANEL_HOOK && !p.hook.starts_with(SNIPPET));
    }

    /// A snippet dropped here is answered that it was stopped: somebody is
    /// waiting on it, and a button left saying "the AI is writing" waits for
    /// good (reported 2026-11-12)
    fn cancel_where(&mut self, dropped: &dyn Fn(&Pending) -> bool) {
        for p in std::mem::take(&mut self.pending) {
            if !dropped(&p) {
                self.pending.push(p);
                continue;
            }
            if let Some(tag) = p.hook.strip_prefix(SNIPPET) {
                self.snippets.push((tag.to_string(), Err(crate::i18n::t("err.hooks.snippet_stopped"))));
            }
            let _ = self.lua.remove_registry_value(p.key);
        }
    }

    /// Load an automation. The same path is reused if seen again.
    /// A directory is treated as the per-event-file layout (`on_done.lua`
    /// etc.); a `.lua` file is treated as the legacy function-definition
    /// layout
    pub fn load_path(&mut self, path: &std::path::Path) -> Result<usize> {
        let key = path.display().to_string();
        if let Some(i) = self.scripts.iter().position(|s| s.path == key) {
            return Ok(i);
        }
        if path.is_dir() {
            self.load_dir(path)
        } else {
            let source = std::fs::read_to_string(path)
                .with_context(|| crate::i18n::tp("err.hooks.cannot_read_script", &[("key", &key)]))?;
            self.load_source(&key, &source)
        }
    }

    /// The per-event-file layout. Each file's contents are "just the
    /// processing body", so wrap it in a function on the Rust side before
    /// registering it as a hook
    fn load_dir(&mut self, dir: &std::path::Path) -> Result<usize> {
        let key = dir.display().to_string();
        // Load shared helper functions first (namespace is shared within the same directory)
        let shared = dir.join("_shared.lua");
        let mut source = String::new();
        if shared.is_file() {
            source.push_str(
                &std::fs::read_to_string(&shared)
                    .with_context(|| crate::i18n::tp("err.hooks.cannot_read", &[("path", &shared.display().to_string())]))?,
            );
            source.push('\n');
        }
        let mut found = false;
        for hook in HOOK_NAMES {
            let f = dir.join(format!("{hook}.lua"));
            if !f.is_file() {
                continue;
            }
            let body = std::fs::read_to_string(&f)
                .with_context(|| crate::i18n::tp("err.hooks.cannot_read", &[("path", &f.display().to_string())]))?;
            // on_question receives the screen text as its second argument
            source.push_str(&format!("function {hook}(tab, screen)\n{body}\nend\n"));
            found = true;
        }
        // Hooks named after a time (`crate::schedule`): any file whose name
        // says one, in the order the folder lists them
        let mut timed: Vec<(String, std::path::PathBuf)> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "lua"))
            .filter_map(|p| {
                let stem = p.file_stem()?.to_string_lossy().into_owned();
                crate::schedule::parse(&stem).map(|_| (stem, p))
            })
            .collect();
        timed.sort();
        for (hook, f) in timed {
            let body = std::fs::read_to_string(&f)
                .with_context(|| crate::i18n::tp("err.hooks.cannot_read", &[("path", &f.display().to_string())]))?;
            source.push_str(&format!("function {hook}(tab)\n{body}\nend\n"));
            found = true;
        }
        // Browser hooks receive a page, not a tab
        for hook in PAGE_HOOK_NAMES {
            let f = dir.join(format!("{hook}.lua"));
            if !f.is_file() {
                continue;
            }
            let body = std::fs::read_to_string(&f)
                .with_context(|| crate::i18n::tp("err.hooks.cannot_read", &[("path", &f.display().to_string())]))?;
            source.push_str(&format!("function {hook}(page)\n{body}\nend\n"));
            found = true;
        }
        if !found && source.is_empty() {
            anyhow::bail!(crate::i18n::tp(
                "err.hooks.no_event_files",
                &[("key", &key)]
            ));
        }
        self.load_source(&key, &source)
    }

    /// Load a script with its own independent environment.
    /// The environment's __index points at the globals (string/math/shikisha
    /// etc.), so standard functions and the API are usable, but hook
    /// functions stay scoped to their own script
    fn load_source(&mut self, path: &str, source: &str) -> Result<usize> {
        // A script's top level is code too — a loop there would hang the app
        // before a single hook had a chance to fire
        let _budget = self.budget.arm();
        let env = full_env(&self.lua).map_err(lerr)?;
        self.lua
            .load(source)
            .set_environment(env.clone())
            .exec()
            .map_err(|e| {
                anyhow::anyhow!(crate::i18n::tp(
                    "err.hooks.script_run_failed",
                    &[("path", path), ("e", &format!("{e}"))]
                ))
            })?;

        let mut defined = HashSet::new();
        // Check both session hooks and browser hooks
        for name in HOOK_NAMES.iter().chain(PAGE_HOOK_NAMES.iter()).chain([&STEP_HOOK]) {
            if env.get::<mlua::Function>(*name).is_ok() {
                defined.insert(name.to_string());
            }
        }
        // ...and every function named after a time, whatever the time
        for (name, value) in env.clone().pairs::<String, mlua::Value>().flatten() {
            if matches!(value, mlua::Value::Function(_)) && crate::schedule::parse(&name).is_some() {
                defined.insert(name);
            }
        }
        self.scripts.push(Script {
            path: path.to_string(),
            env,
            defined,
        });
        Ok(self.scripts.len() - 1)
    }

    /// The parts of driving a page that do not depend on who is deciding:
    /// the judge (the configured stop conditions), the runaway budget, the
    /// transcript, and the brake that holds a risky move for a person.
    ///
    /// Shared rather than copied, because the two modes are one run seen
    /// from two sides -- an AI writing the moves, or a decision picked from
    /// the moves that are possible. A second copy of the judge is a day when
    /// a stop condition works in one mode and not in the other and nobody
    /// can say why. BR, STOPS, CONFIRM and the limits are injected by the
    /// loader, the same way for both
    const SHARED_LUA: &str = r##"
-- Judge: evaluate the configured stop conditions (STOPS) top to bottom and
-- return the one that matched (nil if none did).
-- screen/css/xpath look at the tab (default BR). console looks at this
-- turn's AI output (screen_out)
local function judge(screen_out)
  for _, s in ipairs(STOPS or {}) do
    local hit = false
    local target = s.tab or BR
    if s.when == "screen" then
      local ok, body = pcall(shikisha.browser_text, target, "body")
      hit = ok and body ~= nil and s.pattern ~= nil and body:find(s.pattern, 1, true) ~= nil
    elseif s.when == "css" or s.when == "xpath" then
      local sel = (s.when == "xpath") and { xpath = s.sel } or s.sel
      local ok, st = pcall(shikisha.browser_find, target, sel)
      hit = ok and st == "visible"
    elseif s.when == "console" then
      hit = s.pattern ~= nil and (screen_out or ""):find(s.pattern, 1, true) ~= nil
    elseif s.when == "rounds" then
      hit = (shikisha.get_var("rally_round") or 0) >= (s.max or 0)
    elseif s.when == "time" then
      local t0 = shikisha.get_var("rally_t0") or shikisha.epoch_ms()
      hit = (shikisha.epoch_ms() - t0) >= (s.sec or 0) * 1000
    elseif s.when == "tokens" then
      hit = (shikisha.get_var("rally_tok") or 0) >= (s.max or 0)
    end
    if hit then return s end
  end
  return nil
end

local function reset_budget()
  shikisha.set_var("rally_round", 0)
  shikisha.set_var("rally_t0", shikisha.epoch_ms())
  shikisha.set_var("rally_tok", 0)
end

-- Append one entry to the human-readable record (transcript). Used for downloads
local function tx(entry)
  local p = shikisha.get_var("rally_tx")
  if p then shikisha.exchange_append(p, entry) end
end

-- Cut a string to at most n bytes without splitting a UTF-8 character
-- (a naive sub() would leave a broken half-character at the cut)
local function clip(s, n)
  if #s <= n then return s end
  local cut = n
  while cut > 0 do
    local b = s:byte(cut + 1)
    if not b or b < 0x80 or b >= 0xC0 then break end
    cut = cut - 1
  end
  return s:sub(1, cut) .. "…"
end

-- Does this move submit/click/authenticate (vs. only read)? Used by the brake in
-- CONFIRM="sends" mode to pause before a step that changes the page.
local function touches_send(code)
  code = code or ""
  return code:find("browser_press", 1, true) ~= nil
    or code:find("browser_click", 1, true) ~= nil
    or code:find("browser_auth", 1, true) ~= nil
    or code:find("browser_fill_secret", 1, true) ~= nil
end

-- The brake (CONFIRM). Before a move runs, optionally hold for a person to approve
-- it via a button on the page. Returns true to proceed, false if it wasn't approved.
local function brake_ok(code)
  if CONFIRM ~= "all" and not (CONFIRM == "sends" and touches_send(code)) then return true end
  shikisha.show(BR)
  local r = shikisha.browser_wait(BR, {
    ask = shikisha.tf("agent.brake.ask", { code = code }),
    label = shikisha.t("agent.brake.go"),
  })
  return r == "button"
end
"##;

    /// Load the built-in loop that carries out a goal written in ordinary
    /// words, deciding each move itself rather than asking an AI to write one.
    ///
    /// No AI is shown the page to write a move: the page is turned into a list
    /// of the moves that are *possible* and a model picks one of them.
    /// That is what makes it quick and what makes it safe: nothing the model
    /// says becomes a selector, a coordinate or a line of code -- it answers
    /// with a number that this side minted, or it does not answer at all.
    ///
    /// One call of `on_step` is one move. The loop is not written as a loop,
    /// because a loop here would hold the whole program while a page loads;
    /// whoever started the run asks for the next step when it is ready for one
    pub fn load_browser_words(
        &mut self,
        browser: &str,
        stops_lua: &str,
        models: &crate::config::WordsModels,
    ) -> Result<usize> {
        let op = crate::config::operate();
        let (choose, words) = (models.choose().unwrap_or_default(), models.words().unwrap_or_default());
        let key = format!(
            "<browser-words:{browser}>{stops_lua}|{}|{}|{}|{}|{}|{}|{}|{}",
            op.max_rounds,
            op.max_seconds,
            op.max_tokens,
            op.on_limit,
            op.settle_ms,
            op.confirm,
            choose,
            words,
        );
        if let Some(i) = self.scripts.iter().position(|s| s.path == key) {
            return Ok(i);
        }
        const SRC: &str = r##"

-- Put values into a {name}-shaped text. The same blanks the translations
-- use, on texts that are no longer translations (see `crate::asking`)
local function fill(text, into)
  return (text:gsub("{(%w+)}", function(k) return tostring(into[k] or "") end))
end

-- How big a question is asked, largest first: how much of the page's text
-- goes with it, how many elements the page is summed up by, and how long a
-- label may be. A decision service holds a question as a whole to a size and
-- refuses the whole of it past that; an article on Wikipedia is past it.
-- Refused, the move is asked again one size down.
--
-- Every element that can take the move is offered, at every size. Leaving
-- some out to fit is choosing for the model: when the one the goal wants is
-- among those left out, the move goes to the wrong one. A question with more
-- choices than a decision service takes is asked in heats and a final
-- (bridge.rs, choose_in_rounds); a page with more than any question may hold
-- (MOST_CHOICES) is refused, not cut
local SIZES = {
  { text = 4000, seen = 120, label = 80 },
  { text = 1500, seen = 50, label = 50 },
}

-- What the page offers, as the answers to a question. One entry per element
-- the browser found, keyed by its number, carrying what a decision needs to
-- be made on: what it is, what it says, what it currently holds, and whether
-- it only just appeared
local function offers(rows, verb, size)
  size = size or SIZES[1]
  local can = {}
  for _, e in ipairs(rows or {}) do
    for _, v in ipairs(e.can or {}) do
      if v == verb then can[#can + 1] = e break end
    end
  end
  if #can == 0 then return nil end
  local out = {}
  for _, e in ipairs(can) do
    out[tostring(e.ref)] = {
      element = "[" .. e.ref .. "] " .. (e.role or "") .. " " .. clip(e.name or "", size.label),
      holds = clip(e.value or "", size.label),
      choices = clip(e.choices or "", size.label * 2),
      section = e.section or "",
      is_new = e.new and "yes" or "no",
      on_screen = e.off_screen and "no" or "yes",
    }
  end
  return out
end

-- The operations worth offering on this page, in the words the decision is
-- made in. Only what can actually be carried out here: an operation with
-- nothing to perform it on is a move that cannot be made, and offering it is
-- how a run spends a turn learning that
local function operations(rows)
  local ops = {}
  ops.WAIT = ASK.op_wait
  ops.DONE = ASK.op_done
  ops.STUCK = ASK.op_stuck
  if offers(rows, "click") then ops.CLICK = ASK.op_click end
  if offers(rows, "fill") then ops.TYPE = ASK.op_type end
  if offers(rows, "select") then ops.CHOOSE = ASK.op_choose end
  if offers(rows, "scroll") then ops.SCROLL_IN = ASK.op_scroll_in end
  ops.SCROLL_DOWN = ASK.op_scroll_down
  ops.SCROLL_UP = ASK.op_scroll_up
  ops.ENTER = ASK.op_enter
  return ops
end

-- Which element, for an operation that needs one. Asked at the same time as
-- the operation and answered independently: the two together are one round
-- trip instead of two, and the answer to a question whose operation was not
-- chosen is simply never read
local function target_question(goal, rows, verb, op, history, size)
  local criteria = offers(rows, verb, size)
  if not criteria then return nil end
  return {
    type = "choice",
    criteria = criteria,
    instructions = { goal = goal, operation = op, rules = ASK.rules_target, done = history },
  }
end

-- What has happened so far, short enough to carry every round. A decision
-- that cannot see the last few moves repeats them
local function history()
  local h = shikisha.get_var("words_history") or {}
  local out = {}
  for i = math.max(1, #h - 8), #h do out[#out + 1] = h[i] end
  return out
end

local function remember(line)
  local h = shikisha.get_var("words_history") or {}
  h[#h + 1] = line
  shikisha.set_var("words_history", h)
end

-- Say what is happening, where the person is looking. The run is watched from
-- the page itself, so the page is where it reports
local function say(text, bad)
  shikisha.words_note(BR, text, bad and true or false)
end

local function finish(code, why, good)
  shikisha.set_var("words_running", 0)
  -- Kept for whoever started the run from another tab (browser_do), who is
  -- handed these when it ends
  shikisha.set_var("words_code", code)
  shikisha.set_var("words_why", why)
  tx("\n## " .. shikisha.t("agent.verdict.label") .. ": " .. why .. "\n")
  say(why, not good)
  shikisha.set_result(code, why)
end

local function stopped()
  return (shikisha.get_var("words_running") or 0) == 0
end

-- The answer to "what goes in this field" is a shape, not a sentence: a
-- model left to answer in words sometimes talks about the question first
-- ("Choices list empty; answer ...") and that remark was typed into the
-- field along with the value
local VALUE_SHAPE = {
  type = "object",
  properties = { value = { type = "string" } },
  required = { "value" },
  additionalProperties = false,
}

-- What to put in a field, written by the model that writes words. Nil when
-- the run is over: stopped while it was asked, or ended here because no
-- words came back. An answer that is not the shape is asked for once more
-- before the run gives up on it
local function write(into)
  local ask = { goal = into.goal, field = into.field, choices = "" }
  if into.choices and into.choices ~= "" then
    ask.choices = "\nChoices offered: " .. into.choices
  end
  local said
  for _ = 1, 2 do
    local ok
    ok, said = pcall(shikisha.ai_text, {
      model = WORDS_MODEL ~= "" and WORDS_MODEL or nil,
      system = ASK.value_system,
      prompt = fill(ASK.value_ask, ask),
      shape = VALUE_SHAPE,
    })
    if stopped() then return nil end
    if not ok then
      finish(1, shikisha.tf("words.err.no_text", { why = tostring(said) }), false)
      return nil
    end
    local got = shikisha.json_decode(tostring(said or ""))
    if type(got) == "table" and type(got.value) == "string" then return got.value end
  end
  finish(1, shikisha.tf("words.err.no_text", { why = tostring(said) }), false)
  return nil
end

-- One move: read the page, decide, carry it out, write down what was done.
-- Called again for the next one, by whoever is driving this run
function on_step(tab)
  if stopped() then return end
  local goal = shikisha.get_var("words_goal")
  if not goal or goal == "" then return end

  -- Let the page finish reacting to the last move before reading it. Waiting
  -- on the page itself rather than on the clock: usually a frame or two
  if SETTLE_MS > 0 then
    pcall(shikisha.browser_settle, BR, { ms = SETTLE_MS, expect = shikisha.get_var("words_expect") or "quiet" })
  end
  shikisha.set_var("words_expect", "quiet")

  local okr, rows = pcall(shikisha.browser_elements, BR)
  if not okr or type(rows) ~= "table" then
    finish(1, shikisha.t("words.err.unreadable"), false)
    return
  end

  -- The stop conditions get their say before a move is chosen, so a run that
  -- has already arrived does not take one more step past the finish line
  local verdict = judge(nil)
  if verdict then
    finish(verdict.code or 0, verdict.reason or verdict.outcome,
      verdict.outcome == "success")
    return
  end

  local n = (shikisha.get_var("rally_round") or 0)
  local t0 = shikisha.get_var("rally_t0") or shikisha.epoch_ms()
  local over = (MAX_ROUNDS > 0 and n >= MAX_ROUNDS)
    or (MAX_SEC > 0 and (shikisha.epoch_ms() - t0) >= MAX_SEC * 1000)
  if over then
    if ON_LIMIT == "continue" then
      reset_budget()
    else
      finish(1, shikisha.t("words.err.too_long"), false)
      return
    end
  end

  -- More than any question may hold: said about the page, before anything is
  -- asked, rather than as a refusal naming a question the person never saw
  for _, verb in ipairs({ "click", "fill", "select", "scroll" }) do
    local n = 0
    for _, e in pairs(offers(rows, verb) or {}) do n = n + 1 end
    if n > MOST_CHOICES then
      finish(1, shikisha.tf("words.err.too_many", { n = n, most = MOST_CHOICES }), false)
      return
    end
  end

  local past = history()
  local ops = operations(rows)
  local where = shikisha.browser_text(BR, "body") or ""
  -- One question, at one size. The page is summed up by what is on the
  -- screen first, as one short line per element: the questions below list
  -- the elements themselves, and the page whole a second time is what made
  -- a long article too big to ask about
  -- `picked`, when given, asks the operation alone, told which element each
  -- operation would act on (see below)
  local function ask(size, picked)
    local questions = {
      operation = {
        type = "choice",
        criteria = ops,
        instructions = { goal = goal, rules = ASK.rules_operation, done = past },
      },
    }
    if picked then
      questions.operation.instructions.picked = picked
      questions.operation.instructions.rules = ASK.rules_operation .. " " .. ASK.rules_picked
    else
      questions.click_target = target_question(goal, rows, "click", "CLICK", past, size)
      questions.type_target = target_question(goal, rows, "fill", "TYPE", past, size)
      questions.choose_target = target_question(goal, rows, "select", "CHOOSE", past, size)
      questions.scroll_target = target_question(goal, rows, "scroll", "SCROLL_IN", past, size)
    end
    local seen = {}
    for _, onscreen in ipairs({ true, false }) do
      for _, e in ipairs(rows) do
        if #seen < size.seen and (not e.off_screen) == onscreen then
          seen[#seen + 1] = "[" .. e.ref .. "] " .. (e.role or "") .. " " .. clip(e.name or "", size.label)
        end
      end
    end
    return pcall(shikisha.ai_choose, {
      model = CHOOSE_MODEL ~= "" and CHOOSE_MODEL or nil,
      state = { page = { text = clip(where, size.text) }, elements = seen, done = past },
      questions = questions,
    })
  end
  local okc, answers, used
  for _, size in ipairs(SIZES) do
    used = size
    okc, answers = ask(size)
    -- Asking takes seconds and the program went on meanwhile: a run stopped
    -- while it was asked is not carried on with the answer
    if stopped() then return end
    if okc and type(answers) == "table" and answers.operation then break end
    shikisha.log("words: asked again with a smaller question: " .. tostring(answers))
  end
  if not okc or type(answers) ~= "table" or not answers.operation then
    finish(1, shikisha.tf("words.err.no_decision", { why = tostring(answers) }), false)
    return
  end

  local op = answers.operation.choice
  local function chosen(name)
    local a = answers[name]
    return a and tonumber(a.choice) or nil
  end

  -- Scrolling, while the element the goal wants was already picked from the
  -- whole page. The operation is chosen from a summary of what is on the
  -- screen, so an element further down looks absent to it, and it scrolls
  -- a screen at a time towards what the other questions had found on the
  -- first move. Asked once more, told what was picked and where: only on a
  -- move that would scroll, so an ordinary move costs nothing more
  if op == "SCROLL_DOWN" or op == "SCROLL_UP" then
    local by_ref = {}
    for _, e in ipairs(rows) do by_ref[e.ref] = e end
    local picked, any = {}, false
    for operation, name in pairs({ CLICK = "click_target", TYPE = "type_target", CHOOSE = "choose_target" }) do
      local e = by_ref[chosen(name) or -1]
      if e and ops[operation] then
        picked[operation] = "[" .. e.ref .. "] " .. (e.role or "") .. " " .. clip(e.name or "", used.label)
          .. (e.off_screen and " (not on the screen)" or " (on the screen)")
        any = true
      end
    end
    if any then
      local ok2, again = ask(used, picked)
      if stopped() then return end
      if ok2 and type(again) == "table" and again.operation and again.operation.choice ~= op then
        shikisha.log("words: " .. op .. " became " .. tostring(again.operation.choice)
          .. " once told what was picked")
        op = again.operation.choice
        answers.operation = again.operation
      end
    end
  end

  if op == "DONE" then
    -- Started from another tab (browser_do), the run is asked what the page
    -- now shows about the goal, once: "look up the price" is not answered by
    -- "done". Read from the page only, in the model that writes values
    if (shikisha.get_var("words_report") or 0) ~= 0 then
      local okt, text = pcall(shikisha.browser_text, BR, "body")
      local ok2, said = pcall(shikisha.ai_text, {
        model = WORDS_MODEL ~= "" and WORDS_MODEL or nil,
        system = "You read a web page for someone who asked another program to do something on it. "
          .. "Answer only from the page text you are given.",
        prompt = "Goal: " .. tostring(goal) .. "\n\nPage text:\n"
          .. string.sub(okt and tostring(text or "") or "", 1, 6000)
          .. "\n\nIn a few sentences, say what the page shows that answers or completes the goal "
          .. "(values, names, messages, confirmations). If the page does not show it, say so.",
        shape = { type = "object", properties = { answer = { type = "string" } },
                  required = { "answer" }, additionalProperties = false },
      })
      if stopped() then return end
      local got = ok2 and shikisha.json_decode(tostring(said or "")) or nil
      if type(got) == "table" and type(got.answer) == "string" then
        shikisha.set_var("words_answer", got.answer)
      end
    end
    finish(0, shikisha.t("words.done"), true)
    return
  elseif op == "STUCK" then
    finish(1, shikisha.t("words.stuck"), false)
    return
  end

  -- What is about to happen, in one line: the brake asks about it, the
  -- transcript keeps it, and the person watching reads it
  local plan = shikisha.tf("words.doing", { op = op })
  if not brake_ok(plan) then
    say(shikisha.t("words.held"), false)
    shikisha.set_var("words_running", 0)
    shikisha.set_var("words_code", 1)
    shikisha.set_var("words_why", shikisha.t("words.held"))
    return
  end

  local did, ok = nil, true
  if op == "WAIT" then
    shikisha.set_var("words_expect", "quiet")
    did = shikisha.t("words.did.wait")
  elseif op == "SCROLL_DOWN" then
    ok = pcall(shikisha.browser_scroll, BR, 0.9)
    did = shikisha.t("words.did.scroll_down")
  elseif op == "SCROLL_UP" then
    ok = pcall(shikisha.browser_scroll, BR, -0.9)
    did = shikisha.t("words.did.scroll_up")
  elseif op == "ENTER" then
    ok = pcall(shikisha.browser_press, BR, "enter")
    did = shikisha.t("words.did.enter")
  elseif op == "SCROLL_IN" then
    local r = chosen("scroll_target")
    if not r then finish(1, shikisha.t("words.err.no_target"), false) return end
    ok = pcall(shikisha.browser_scroll, BR, 0.9, { ref = r })
    did = shikisha.t("words.did.scroll_in") .. " [" .. r .. "]"
  elseif op == "CLICK" then
    local r = chosen("click_target")
    if not r then finish(1, shikisha.t("words.err.no_target"), false) return end
    local okc2, _, echo = pcall(shikisha.browser_click, BR, { ref = r })
    ok = okc2
    did = shikisha.t("words.did.click") .. " [" .. r .. "] " .. tostring(echo or "")
  elseif op == "CHOOSE" then
    local r = chosen("choose_target")
    if not r then finish(1, shikisha.t("words.err.no_target"), false) return end
    -- Which of the list's own choices: written by the model that writes
    -- words, from the ones the page actually offers
    local want = write({
      goal = goal, field = tostring(rows[r] and rows[r].name or r),
      choices = tostring(rows[r] and rows[r].choices or ""),
    })
    if not want then return end
    local oks, _, echo = pcall(shikisha.browser_select, BR, { ref = r }, (want or ""):gsub("^%s*(.-)%s*$", "%1"))
    ok = oks
    did = shikisha.t("words.did.choose") .. " [" .. r .. "] " .. tostring(echo or "")
  elseif op == "TYPE" then
    local r = chosen("type_target")
    if not r then finish(1, shikisha.t("words.err.no_target"), false) return end
    local value = write({
      goal = goal, field = tostring(rows[r] and rows[r].name or r), choices = "",
    })
    if not value then return end
    value = value:gsub("^%s*(.-)%s*$", "%1")
    if value == "" then finish(1, shikisha.t("words.err.no_value"), false) return end
    local okf = pcall(shikisha.browser_fill, BR, { ref = r }, value)
    ok = okf
    -- A box that suggests as you type is quiet for a moment before the
    -- suggestions arrive; reading it then means choosing from an empty list
    shikisha.set_var("words_expect", "options")
    did = shikisha.t("words.did.type") .. " [" .. r .. "] " .. value
  else
    finish(1, shikisha.tf("words.err.unknown_op", { op = tostring(op) }), false)
    return
  end

  shikisha.set_var("rally_round", n + 1)
  remember(did)
  tx("\n### " .. shikisha.t("transcript.rally.action") .. " " .. (n + 1) .. "\n    " .. did .. "\n")
  say(did, not ok)
end

function on_start(tab)
  local run = shikisha.exchange_new()
  shikisha.set_var("rally_run", run)
  shikisha.set_var("rally_tx", run .. "/transcript.md")
  shikisha.set_var("words_history", {})
  shikisha.set_var("words_expect", "quiet")
  shikisha.set_var("words_running", 1)
  shikisha.set_var("words_code", -1)
  shikisha.set_var("words_why", "")
  shikisha.set_var("words_answer", "")
  shikisha.set_var("words_report", 0)
  reset_budget()
  shikisha.take_replay()
  tx(shikisha.t("transcript.rally.header") .. "\n")
  say(shikisha.t("words.started"), false)
end
"##;
        // What is said to the model that decides, handed over as a table.
        // In one language, in `crate::asking`, because none of it is a word
        // on a screen -- it is the question itself
        let ask: String = crate::asking::DRIVING
            .iter()
            .map(|(field, text)| format!("  {field} = {},\n", lua_str(text)))
            .collect();
        let src = format!(
            "local BR = {browser:?}\nlocal STOPS = {stops_lua}\n\
             local MAX_ROUNDS, MAX_SEC, MAX_TOK = {}, {}, {}\nlocal ON_LIMIT = {:?}\n\
             local SETTLE_MS = {}\nlocal CONFIRM = {:?}\n\
             local CHOOSE_MODEL = {:?}\nlocal WORDS_MODEL = {:?}\n\
             local MOST_CHOICES = {}\n\
             local ASK = {{\n{ask}}}\n{}\n{SRC}",
            op.max_rounds,
            op.max_seconds,
            op.max_tokens,
            op.on_limit,
            // The settle here is a ceiling on an event-driven wait, not a
            // sleep: the old fixed pause is far too long to spend every move
            op.settle_ms.min(1_500),
            op.confirm,
            choose,
            words,
            crate::bridge::MOST_CHOICES,
            Self::SHARED_LUA
        );
        self.load_source(&key, &src)
    }

    pub fn set_base(&mut self, id: usize) {
        self.attach.base = Some(id);
    }

    pub fn set_desk(&mut self, id: usize) {
        self.attach.desk = Some(id);
    }

    /// Attach a script to a tab index (1-based)
    pub fn set_tab(&mut self, tab_index: usize, id: usize) {
        self.attach.tabs.insert(tab_index, id);
    }

    /// Resolve which script is responsible for that hook on that tab
    /// (tab > desk > base. Never runs more than one)
    fn resolve(&self, hook: &str, tab_index: usize) -> Option<usize> {
        [
            self.attach.tabs.get(&tab_index).copied(),
            self.attach.desk,
            self.attach.base,
        ]
        .into_iter()
        .flatten()
        .find(|&id| self.scripts[id].defined.contains(hook))
    }

    pub fn is_empty(&self) -> bool {
        self.scripts.is_empty()
    }

    /// Fire the hook that speaks for how this turn ended.
    ///
    /// The specific one when a script defines it, `on_done` otherwise, and
    /// never both -- the same rule the scopes already follow (tab beats
    /// desk beats base, one runs). Firing both would hand the same
    /// finished turn over twice, which for a hook that notifies a phone is
    /// two buzzes for one answer.
    pub fn fire_ending(&mut self, state: crate::detect::TabState, ctx: &TabCtx) {
        let specific = ending_hook(state);
        let hook = match self.resolve(specific, ctx.index) {
            Some(_) => specific,
            None => "on_done",
        };
        self.fire(hook, ctx, None);
    }

    /// Every hook named after a time, with the script it is in and the tabs
    /// it runs for: the tabs that script is attached to, or none for a
    /// desk's or the program's script -- which runs it once, for no tab
    pub fn timed(&self) -> Vec<Timed> {
        let mut out = Vec::new();
        for (id, script) in self.scripts.iter().enumerate() {
            let shared = self.attach.desk == Some(id) || self.attach.base == Some(id);
            let mut tabs: Vec<usize> = self.attach.tabs.iter().filter(|(_, s)| **s == id).map(|(t, _)| *t).collect();
            tabs.sort_unstable();
            if !shared && tabs.is_empty() {
                continue;
            }
            for hook in &script.defined {
                if let Some(when) = crate::schedule::parse(hook) {
                    out.push(Timed { script: script.path.clone(), hook: hook.clone(), when, tabs: if shared { Vec::new() } else { tabs.clone() } });
                }
            }
        }
        out.sort_by(|a, b| (&a.script, &a.hook).cmp(&(&b.script, &b.hook)));
        out
    }

    /// Run a hook named after a time, for a tab or (`None`) for no tab:
    /// a desk's script, whose `tab` is then index 0 with nothing in it
    pub fn fire_timed(&mut self, script: &str, hook: &str, ctx: Option<&TabCtx>) {
        let Some(id) = self.scripts.iter().position(|s| s.path == script && s.defined.contains(hook)) else {
            return;
        };
        let nobody = TabCtx {
            index: 0, name: String::new(), id: None, state: "WAIT".into(), profile: String::new(),
            output: String::new(), chain_depth: 0, locked: false, is_model: false, reply: None,
        };
        let ctx = ctx.unwrap_or(&nobody);
        self.current_origin.set(ctx.index);
        self.subject.set(crate::grants::Subject::Human);
        let result = (|| -> mlua::Result<()> {
            let func: mlua::Function = self.scripts[id].env.get(hook)?;
            let thread = self.lua.create_thread(func)?;
            let tbl = self.make_tab_table(ctx)?;
            self.resume_thread(thread, hook, ctx.index, MultiValue::from_vec(vec![Value::Table(tbl)]));
            Ok(())
        })();
        if let Err(e) = result {
            self.push_log(crate::i18n::tp("err.hooks.lua_error", &[("hook", hook), ("e", &format!("{e}"))]));
        }
    }

    /// Fire a hook. extra is e.g. the screen text for on_question
    pub fn fire(&mut self, hook: &str, ctx: &TabCtx, extra: Option<&str>) {
        let Some(id) = self.resolve(hook, ctx.index) else {
            return;
        };
        self.current_origin.set(ctx.index);
        // A hook is code the person wrote, whatever set it off
        self.subject.set(crate::grants::Subject::Human);
        let result = (|| -> mlua::Result<()> {
            let func: mlua::Function = self.scripts[id].env.get(hook)?;
            let thread = self.lua.create_thread(func)?;
            let tbl = self.make_tab_table(ctx)?;
            let args = match extra {
                Some(s) => MultiValue::from_vec(vec![
                    Value::Table(tbl),
                    Value::String(self.lua.create_string(s)?),
                ]),
                None => MultiValue::from_vec(vec![Value::Table(tbl)]),
            };
            self.resume_thread(thread, hook, ctx.index, args);
            Ok(())
        })();
        if let Err(e) = result {
            self.push_log(crate::i18n::tp("err.hooks.lua_error", &[("hook", hook), ("e", &format!("{e}"))]));
        }
    }

    /// Run a quick-action's Lua on demand, in the same environment automations
    /// use (a fresh scope whose __index is the globals, so the shikisha API and
    /// standard library are available), with `tab` bound to the active tab. Its
    /// commands are collected like a hook's and drained by the caller.
    pub fn fire_action(&mut self, code: &str, ctx: &TabCtx) {
        self.fire_with("action", code, ctx, None)
    }

    /// The same door, with the thing this run is about on the table beside the
    /// tab. A template is the arrangement and `job` is what to arrange -- which
    /// is the whole of the difference between a mode written in Rust and one
    /// written as Lua plus data
    pub fn fire_template(&mut self, code: &str, ctx: &TabCtx, job: &serde_json::Value) {
        self.fire_with(PANEL_HOOK, code, ctx, Some(job))
    }

    fn fire_with(
        &mut self,
        hook: &str,
        code: &str,
        ctx: &TabCtx,
        job: Option<&serde_json::Value>,
    ) {
        self.current_origin.set(ctx.index);
        self.subject.set(crate::grants::Subject::Human);
        let result = (|| -> mlua::Result<()> {
            let env = self.lua.create_table()?;
            let mt = self.lua.create_table()?;
            mt.set("__index", self.lua.globals())?;
            env.set_metatable(Some(mt))?;
            env.set("tab", self.make_tab_table(ctx)?)?;
            if let Some(job) = job {
                env.set("job", json_to_lua(&self.lua, job)?)?;
            }
            let func = self
                .lua
                .load(code)
                .set_name("action")
                .set_environment(env)
                .into_function()?;
            let thread = self.lua.create_thread(func)?;
            self.resume_thread(thread, hook, ctx.index, MultiValue::from_vec(vec![]));
            Ok(())
        })();
        if let Err(e) = result {
            self.push_log(crate::i18n::tp(
                "err.hooks.lua_error",
                &[("hook", "action"), ("e", &format!("{e}"))],
            ));
        }
    }

    /// Start driving a page from a goal written in ordinary words.
    ///
    /// The script is attached to the browser's own pane, because that is
    /// where the run belongs: nobody is operating it from another tab, and
    /// the panel the person watches is the one under that page
    pub fn start_words(
        &mut self,
        pane: usize,
        browser: &str,
        stops_lua: &str,
        goal: &str,
        models: &crate::config::WordsModels,
        ctx: &TabCtx,
    ) -> Result<()> {
        let id = self.load_browser_words(browser, stops_lua, models)?;
        self.lend_tab(pane, id);
        crate::append_hook_log(&format!("words: driving {browser:?} from pane{pane}"));
        self.fire("on_start", ctx, None);
        self.set_goal_in_words(goal);
        Ok(())
    }

    /// Give the run its goal, or a correction to it while it is running
    pub fn set_goal_in_words(&self, goal: &str) {
        let _ = self.call_primitive_as(
            None,
            crate::grants::Subject::Human,
            "set_var",
            &[serde_json::json!("words_goal"), serde_json::json!(goal)],
        );
    }

    /// Take one more move. Answers whether the run is still going, so the
    /// caller knows when to stop asking.
    ///
    /// A move waiting on its model is carried on rather than joined by a
    /// second one: a move takes as long as its model does, and this is asked
    /// every pass of the loop. Carried on here and not only by
    /// [`Self::tick_pending`], because a run a person started from the input
    /// bar goes on while automation is stopped, the way a panel's transfer does
    pub fn step_words(&mut self, ctx: &TabCtx) -> bool {
        let pane = ctx.index;
        self.tick_pending_where(&|p| Self::is_words_step(p, pane), &|_| None);
        if !self.pending.iter().any(|p| Self::is_words_step(p, pane)) {
            self.fire(STEP_HOOK, ctx, None);
        }
        self.words_running()
    }

    /// The durable spelling of everything that has run since the last look
    pub fn take_replay_lines(&self) -> Vec<String> {
        self.caps.take_replay()
    }

    /// Where a words-driven run on `pane` stands, to be carried into the
    /// engine that replaces this one: its goal, what it has done, its count
    /// of moves and its transcript -- every variable it keeps (`words_*`,
    /// `rally_*`). `None` when no run is going.
    ///
    /// The engine is built again whenever the settings are read again, and
    /// the settings are written in the middle of a run as a matter of course:
    /// agreeing to send the page is itself a write. A run left behind in the
    /// old engine stopped without a word after its first "reading the page"
    pub fn words_carry(&self, pane: usize) -> Option<serde_json::Value> {
        if !self.words_running() || !self.attach.lent.contains_key(&pane) {
            return None;
        }
        let vars: Value = self
            .lua
            .load(
                r#"local o = {}
for k, v in pairs(shikisha.__vars) do
  if type(k) == "string" and (k:sub(1, 6) == "words_" or k:sub(1, 6) == "rally_") then o[k] = v end
end
return o"#,
            )
            .eval()
            .ok()?;
        Some(lua_to_json(&vars))
    }

    /// Take up a words-driven run carried from the engine this one replaced
    /// ([`Self::words_carry`]): the same loop on the same page, standing where
    /// that one stood. Nothing is started again -- no new transcript, no
    /// "reading the page" -- the next move is simply the next one
    pub fn resume_words(
        &mut self,
        pane: usize,
        browser: &str,
        stops_lua: &str,
        models: &crate::config::WordsModels,
        carried: &serde_json::Value,
    ) -> Result<()> {
        let id = self.load_browser_words(browser, stops_lua, models)?;
        self.lend_tab(pane, id);
        if let Some(vars) = carried.as_object() {
            for (k, v) in vars {
                let _ = self.call_primitive_as(
                    None,
                    crate::grants::Subject::Human,
                    "set_var",
                    &[serde_json::json!(k), v.clone()],
                );
            }
        }
        crate::append_hook_log(&format!("words: carried on driving {browser:?} after the settings were read again"));
        Ok(())
    }

    /// Whether a words-driven run is still going
    /// Mark the run as started from another tab, so it is asked what the page
    /// shows about the goal when it is done (see `browser_do`)
    pub fn report_words(&self) {
        let _ = self.call_primitive_as(
            None,
            crate::grants::Subject::Human,
            "set_var",
            &[serde_json::json!("words_report"), serde_json::json!(1)],
        );
    }

    /// How the last run ended: (code, why, what the page showed). The code is
    /// -1 while nothing has ended it
    pub fn words_outcome(&self) -> (i64, String, String) {
        let var = |k: &str| self.call_primitive("get_var", &[serde_json::json!(k)]).unwrap_or_default();
        (
            var("words_code").as_i64().unwrap_or(-1),
            var("words_why").as_str().unwrap_or_default().to_string(),
            var("words_answer").as_str().unwrap_or_default().to_string(),
        )
    }

    pub fn words_running(&self) -> bool {
        matches!(
            self.call_primitive("get_var", &[serde_json::json!("words_running")]),
            Ok(v) if v.as_i64().unwrap_or(0) != 0
        )
    }

    /// Stop a words-driven run and give the pane its own automation back
    pub fn stop_words(&mut self, pane: usize) {
        let _ = self.call_primitive_as(
            None,
            crate::grants::Subject::Human,
            "set_var",
            &[serde_json::json!("words_running"), serde_json::json!(0)],
        );
        // A move still waiting on its model is dropped with the run. Resumed
        // later, it would act on an answer given to a goal nobody holds now
        let (gone, kept): (Vec<Pending>, Vec<Pending>) = std::mem::take(&mut self.pending)
            .into_iter()
            .partition(|p| Self::is_words_step(p, pane));
        self.pending = kept;
        for p in gone {
            let _ = self.lua.remove_registry_value(p.key);
        }
        self.give_back(pane);
    }

    /// The pane a run borrowed goes back to the automation it had before
    /// (its on_done no longer runs the run's loop)
    fn give_back(&mut self, source_pane: usize) {
        match self.attach.lent.remove(&source_pane) {
            // Give the tab back the automation it came with
            Some(Some(had)) => {
                self.attach.tabs.insert(source_pane, had);
            }
            Some(None) => {
                self.attach.tabs.remove(&source_pane);
            }
            None => {
                self.attach.tabs.remove(&source_pane);
            }
        }
    }

    /// Point a pane at a run's script, remembering what it had. See
    /// `Attach::lent`: a run borrows the turn and gives it back.
    fn lend_tab(&mut self, tab_index: usize, id: usize) {
        let had = self.attach.tabs.get(&tab_index).copied();
        self.attach.lent.entry(tab_index).or_insert(had);
        self.attach.tabs.insert(tab_index, id);
    }

    /// Call a browser hook.
    ///
    /// What's passed is a page, not a tab. A page has no state and no
    /// output. Faking those fields to make it look like a tab would let
    /// the person writing it confuse it with something else.
    /// Whether that page has a resolution target for that hook.
    ///
    /// A control whose press has nowhere to land just looks like a broken
    /// button. This should be knowable before it's shown, or at the
    /// moment it's pressed
    pub fn has_page_hook(&self, hook: &str, index: usize) -> bool {
        self.resolve(hook, index).is_some()
    }

    pub fn fire_page(&mut self, hook: &str, page: &PageCtx) {
        let Some(id) = self.resolve(hook, page.index) else {
            return;
        };
        self.current_origin.set(page.index);
        self.subject.set(crate::grants::Subject::Human);
        let result = (|| -> mlua::Result<()> {
            let func: mlua::Function = self.scripts[id].env.get(hook)?;
            let thread = self.lua.create_thread(func)?;
            let tbl = self.lua.create_table()?;
            tbl.set("index", page.index)?;
            tbl.set("id", page.id.clone())?;
            tbl.set("name", page.name.clone())?;
            tbl.set("url", page.url.clone())?;
            tbl.set("complete", page.complete)?;
            let args = MultiValue::from_vec(vec![Value::Table(tbl)]);
            self.resume_thread(thread, hook, page.index, args);
            Ok(())
        })();
        if let Err(e) = result {
            self.push_log(crate::i18n::tp("err.hooks.lua_error", &[("hook", hook), ("e", &format!("{e}"))]));
        }
    }

    /// Called on every detection tick. Evaluates the condition for coroutines waiting on wait/sleep and resumes them
    pub fn tick_pending(&mut self, screens: &dyn Fn(usize) -> Option<String>) {
        self.tick_pending_where(&|_| true, screens)
    }

    /// Whether this waiting coroutine is a words-run move on `pane`
    fn is_words_step(p: &Pending, pane: usize) -> bool {
        p.hook == STEP_HOOK && p.origin == pane
    }

    /// Move on only what a person started from a panel.
    ///
    /// Stopping automation stops automation -- a hook, a quick command, a
    /// loop somebody needs to halt -- and it is the loop above that decides to
    /// stop ticking those. A folder sent from the file panel is not one of
    /// them: it is a person's own transfer, the same kind of thing as sending a
    /// single file, which runs on a thread and never cared whether automation
    /// was on. Without this it sat at "looking through the folder" for as long
    /// as automation stayed stopped.
    ///
    /// A snippet is the same kind of thing: a button somebody pressed (the
    /// commit message, a draft) waiting on its answer. With automation stopped
    /// the AI answered and nobody read it, and the git panel said "the AI is
    /// writing the message" for good (reported 2026-11-12)
    pub fn tick_panel_pending(&mut self) {
        self.tick_pending_where(&|p| p.hook == PANEL_HOOK || p.hook.starts_with(SNIPPET), &|_| None)
    }

    /// Move on only the snippets, for an engine the settings replaced: what
    /// it still owes is answered from it, and nothing else of it runs again
    pub fn tick_snippets(&mut self) {
        self.tick_pending_where(&|p| p.hook.starts_with(SNIPPET), &|_| None)
    }

    /// Whether a snippet started here has not answered yet. Each one ends --
    /// the AI's wait has a deadline -- so an engine kept for this is let go
    pub fn owes_snippets(&self) -> bool {
        self.pending.iter().any(|p| p.hook.starts_with(SNIPPET))
    }

    fn tick_pending_where(
        &mut self,
        wanted: &dyn Fn(&Pending) -> bool,
        screens: &dyn Fn(usize) -> Option<String>,
    ) {
        let now = Instant::now();
        let pending = std::mem::take(&mut self.pending);
        for p in pending {
            if !wanted(&p) {
                self.pending.push(p);
                continue;
            }
            // The AI answers with words rather than yes/no, so it hands back
            // what to resume with instead of a flag
            if let WaitKind::Ai { rx, deadline } = &p.wait {
                let answer = match rx.try_recv() {
                    Ok(Ok(text)) => Some(Ok(text)),
                    Ok(Err(why)) => Some(Err(why)),
                    Err(std::sync::mpsc::TryRecvError::Empty) if now < *deadline => None,
                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                        Some(Err(crate::i18n::t("err.hooks.ai_timeout")))
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        Some(Err(crate::i18n::t("err.hooks.ai_gone")))
                    }
                };
                match answer {
                    None => {
                        self.pending.push(p);
                        continue;
                    }
                    Some(said) => {
                        self.current_origin.set(p.origin);
                        match self.lua.registry_value::<Thread>(&p.key) {
                            Ok(thread) => {
                                let args = match said {
                                    Ok(text) => MultiValue::from_vec(vec![Value::String(
                                        self.lua.create_string(&text).unwrap_or_else(|_| {
                                            self.lua.create_string("").expect("empty string")
                                        }),
                                    )]),
                                    Err(why) => MultiValue::from_vec(vec![
                                        Value::Nil,
                                        Value::String(
                                            self.lua
                                                .create_string(&why)
                                                .unwrap_or_else(|_| {
                                                    self.lua.create_string("").expect("empty")
                                                }),
                                        ),
                                    ]),
                                };
                                self.resume_thread(thread, &p.hook, p.origin, args);
                            }
                            Err(e) => self.push_log(crate::i18n::tp(
                                "err.hooks.lua_resume",
                                &[("e", &format!("{e}"))],
                            )),
                        }
                        let _ = self.lua.remove_registry_value(p.key);
                        continue;
                    }
                }
            }
            // A model answers with a decision or with words, as JSON
            if let WaitKind::Model { rx, deadline } = &p.wait {
                let said = match rx.try_recv() {
                    Ok(said) => said,
                    Err(std::sync::mpsc::TryRecvError::Empty) if now < *deadline => {
                        self.pending.push(p);
                        continue;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => Err(crate::i18n::t("err.hooks.ai_timeout")),
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => Err(crate::i18n::t("err.hooks.ai_gone")),
                };
                let args = self.model_answer(said);
                self.current_origin.set(p.origin);
                match self.lua.registry_value::<Thread>(&p.key) {
                    Ok(thread) => self.resume_thread(thread, &p.hook, p.origin, args),
                    Err(e) => self.push_log(crate::i18n::tp(
                        "err.hooks.lua_resume",
                        &[("e", &format!("{e}"))],
                    )),
                }
                let _ = self.lua.remove_registry_value(p.key);
                continue;
            }
            // The far end answers with a listing, a file or nothing at all --
            // never with a flag -- so it hands back what to resume with, the
            // same way the AI does
            if let WaitKind::File { act, rx, deadline } = &p.wait {
                let said = match rx.try_recv() {
                    Ok(said) => said,
                    Err(std::sync::mpsc::TryRecvError::Empty) if now < *deadline => {
                        self.pending.push(p);
                        continue;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                        Err(crate::i18n::t("err.hooks.file_timeout"))
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        Err(crate::i18n::t("err.hooks.file_gone"))
                    }
                };
                let args = self.file_answer(act, said);
                self.current_origin.set(p.origin);
                match self.lua.registry_value::<Thread>(&p.key) {
                    Ok(thread) => self.resume_thread(thread, &p.hook, p.origin, args),
                    Err(e) => self.push_log(crate::i18n::tp(
                        "err.hooks.lua_resume",
                        &[("e", &format!("{e}"))],
                    )),
                }
                let _ = self.lua.remove_registry_value(p.key);
                continue;
            }
            let ready: Option<bool> = match &p.wait {
                WaitKind::Sleep { deadline } => (now >= *deadline).then_some(true),
                // Handled above: they answer with what they found, not with a flag
                WaitKind::Ai { .. } | WaitKind::File { .. } | WaitKind::Model { .. } => None,
                WaitKind::Screen { tab, re, deadline } => match screens(*tab) {
                    Some(text) if re.is_match(&text) => Some(true),
                    _ if now >= *deadline => Some(false),
                    _ => None,
                },
            };
            match ready {
                Some(result) => {
                    self.current_origin.set(p.origin);
                    match self.lua.registry_value::<Thread>(&p.key) {
                        Ok(thread) => {
                            let args = MultiValue::from_vec(vec![Value::Boolean(result)]);
                            self.resume_thread(thread, &p.hook, p.origin, args);
                        }
                        Err(e) => self.push_log(crate::i18n::tp(
                            "err.hooks.lua_resume",
                            &[("e", &format!("{e}"))],
                        )),
                    }
                    let _ = self.lua.remove_registry_value(p.key);
                }
                None => self.pending.push(p),
            }
        }
    }

    /// Drain the operation requests hooks have queued (executed by main)
    pub fn drain_commands(&mut self) -> Vec<Command> {
        std::mem::take(&mut *self.commands.borrow_mut())
    }

    /// An external close waits for the loop's result rather than acknowledging
    /// a queued command. Take that close without disturbing earlier commands.
    pub fn take_close(&mut self) -> Option<TabRef> {
        let mut commands = self.commands.borrow_mut();
        let at = commands.iter().rposition(|c| matches!(c, Command::CloseTab { .. }))?;
        match commands.remove(at) {
            Command::CloseTab { target } => Some(target),
            _ => unreachable!(),
        }
    }

    fn resume_thread(&mut self, thread: Thread, hook: &str, origin: usize, args: MultiValue) {
        let _budget = self.budget.arm();
        match thread.resume::<MultiValue>(args) {
            Ok(vals) => {
                if thread.status() == ThreadStatus::Resumable {
                    // yield: a wait/sleep wait request
                    match self.parse_yield(&vals) {
                        Ok(wait) => match self.lua.create_registry_value(thread) {
                            Ok(key) => self.pending.push(Pending {
                                key,
                                hook: hook.to_string(),
                                origin,
                                wait,
                            }),
                            Err(e) => self.push_log(crate::i18n::tp(
                                "err.hooks.lua_register",
                                &[("e", &format!("{e}"))],
                            )),
                        },
                        Err(e) => self.push_log(crate::i18n::tp(
                            "err.hooks.lua_yield_bad",
                            &[("hook", hook), ("e", &format!("{e}"))],
                        )),
                    }
                } else {
                    self.on_complete(hook, origin, vals);
                }
            }
            // A run that decided there was nothing to do left the same way a
            // broken one does, because that is how Lua unwinds. It already said
            // so on the screen and in the log, so saying it again as a fault
            // would be the app calling a deliberate decision an error
            Err(e) if format!("{e}").contains(SKIP_MARKER) => {}
            Err(e) => {
                if let Some(tag) = hook.strip_prefix(SNIPPET) {
                    let why = plain_lua_error(&e.to_string());
                    self.snippets.push((tag.to_string(), Err(why)));
                }
                self.push_log(crate::i18n::tp("err.hooks.lua_error", &[("hook", hook), ("e", &format!("{e}"))]))
            }
        }
    }

    /// Handle a hook's return value on completion: if on_question returns a string, send it as auto-reply keys
    fn on_complete(&mut self, hook: &str, origin: usize, vals: MultiValue) {
        // A snippet is something the app is waiting on an answer from
        if let Some(tag) = hook.strip_prefix(SNIPPET) {
            let said = match vals.into_iter().next() {
                Some(Value::String(s)) => Ok(s.to_string_lossy().to_string()),
                Some(Value::Nil) | None => Err(crate::i18n::t("err.hooks.snippet_empty")),
                Some(other) => Ok(format!("{other:?}")),
            };
            self.snippets.push((tag.to_string(), said));
            return;
        }
        if hook == "on_question"
            && let Some(Value::String(s)) = vals.into_iter().next()
                && let Ok(keys) = s.to_str() {
                    self.commands.borrow_mut().push(Command::SendKeys {
                        target: TabRef::Index(origin),
                        keys: keys.to_string(),
                    });
                }
    }

    fn parse_yield(&self, vals: &MultiValue) -> Result<WaitKind> {
        let Some(Value::Table(t)) = vals.iter().next() else {
            anyhow::bail!(crate::i18n::t("err.hooks.yield_only"));
        };
        let op: String = t.get("op").map_err(lerr)?;
        match op.as_str() {
            "sleep" => {
                let ms: u64 = t.get("ms").map_err(lerr)?;
                Ok(WaitKind::Sleep {
                    deadline: Instant::now() + Duration::from_millis(ms),
                })
            }
            "wait" => {
                let tab: usize = t.get("tab").map_err(lerr)?;
                let pattern: String = t.get("pattern").map_err(lerr)?;
                let timeout_ms: u64 = t.get("timeout_ms").map_err(lerr)?;
                Ok(WaitKind::Screen {
                    tab,
                    re: regex::Regex::new(&pattern)
                        .with_context(|| crate::i18n::tp("err.hooks.wait_regex", &[("pattern", &pattern)]))?,
                    deadline: Instant::now() + Duration::from_millis(timeout_ms),
                })
            }
            "ai" => {
                let prompt: String = t.get("prompt").map_err(lerr)?;
                let ms: Option<u64> = t.get("timeout_ms").ok().flatten();
                let light: bool = t.get::<Option<bool>>("light").ok().flatten().unwrap_or(false);
                let named: Option<String> = t
                    .get::<Option<String>>("ai")
                    .ok()
                    .flatten()
                    .map(|a| a.trim().to_string())
                    .filter(|a| !a.is_empty());
                // A model connection is looked up now, where the desk's are
                // known; the thread only makes the request
                let asked = match named.as_deref() {
                    Some(line) if line.starts_with("model ") || line == "model" => {
                        let argv: Vec<String> = line.split_whitespace().map(str::to_string).collect();
                        match crate::bridge::launch_for(&argv) {
                            Some(conn) => AiAsk::Model(conn),
                            None => anyhow::bail!(crate::bridge::why_not(&argv)
                                .unwrap_or_else(|| crate::i18n::tp("err.model.bad_line", &[("line", line)]))),
                        }
                    }
                    Some(cli) => AiAsk::Cli(Some(cli.to_string())),
                    None => AiAsk::Cli(self.ai_engine.borrow().clone()),
                };
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let said = match asked {
                        AiAsk::Model(conn) => crate::bridge::talk(
                            &conn,
                            &[serde_json::json!({"role": "user", "content": prompt})],
                            None,
                        ),
                        AiAsk::Cli(engine) if light => crate::webui::ask_local_ai_light(&prompt, engine.as_deref()),
                        AiAsk::Cli(engine) => crate::webui::ask_local_ai(&prompt, engine.as_deref()),
                    };
                    let _ = tx.send(said.map_err(|e| e.to_string()));
                });
                Ok(WaitKind::Ai {
                    rx,
                    deadline: Instant::now()
                        + Duration::from_millis(ms.unwrap_or(180_000).clamp(1_000, 900_000)),
                })
            }
            "ai_choose" | "ai_text" => {
                let spec: Table = t.get("spec").map_err(lerr)?;
                let named: Option<String> = spec.get::<Option<String>>("model").ok().flatten();
                // Who answers is settled here, where the desk's models are
                // known; the thread only asks
                let deciding = op == "ai_choose";
                let who = if deciding {
                    self.caps.answerer_to_choose(named.as_deref())?
                } else {
                    self.caps.answerer_to_write(named.as_deref())?
                };
                let text = |k: &str| spec.get::<Option<String>>(k).ok().flatten();
                let (prompt, system) = (text("prompt").unwrap_or_default(), text("system"));
                let json = |k: &str| match spec.get::<Value>(k) {
                    Ok(Value::Nil) | Err(_) => None,
                    Ok(v) => Some(lua_to_json(&v)),
                };
                let ask = serde_json::json!({
                    "state": json("state").unwrap_or(serde_json::Value::Null),
                    "questions": json("questions").unwrap_or(serde_json::Value::Null),
                });
                let shape = json("shape");
                // A breath past what the asking itself waits, so the one that
                // says the model did not answer in time is the asking
                let deadline = Instant::now()
                    + crate::bridge::patience(&who)
                        .map(|d| d + Duration::from_secs(30))
                        .unwrap_or(Duration::from_secs(24 * 3600));
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let said = if deciding {
                        crate::bridge::choose(&who, &ask)
                    } else {
                        crate::bridge::text(&who, &prompt, system.as_deref(), shape.as_ref())
                            .map(serde_json::Value::String)
                    };
                    let _ = tx.send(said.map_err(|e| e.to_string()));
                });
                Ok(WaitKind::Model { rx, deadline })
            }
            "file" => {
                let act: String = t.get("act").map_err(lerr)?;
                let tab: Value = t.get("tab").unwrap_or(Value::Nil);
                let one = |k: &str| -> String {
                    t.get::<Option<String>>(k).ok().flatten().unwrap_or_default()
                };
                let (a, b) = (one("a"), one("b"));
                let over = t.get::<Option<bool>>("overwrite").ok().flatten().unwrap_or(false);
                // This machine's own folder. Read where we stand rather than on
                // a thread, because there is no far end to wait for -- but
                // through the same fence, and answered in the same shape
                if act == "ls_here" {
                    let (_, fences) = reach_of(&self.places, &self.current_origin, &tab)
                        .map_err(|e| anyhow::anyhow!(format!("{e}")))?;
                    let Some(root) = fences.here.clone() else {
                        anyhow::bail!(crate::i18n::t("err.sftp.no_folder"));
                    };
                    let Some(at) = crate::runtime::local_under(&root, &a) else {
                        anyhow::bail!(crate::i18n::t("err.sftp.outside"));
                    };
                    let (tx, rx) = std::sync::mpsc::channel();
                    let _ = tx.send(
                        crate::runtime::local_rows(&at)
                            .map(crate::ssh::FileAnswer::Listing)
                            .map_err(|e| format!("{e:#}")),
                    );
                    return Ok(WaitKind::File {
                        act,
                        rx,
                        deadline: Instant::now() + Duration::from_millis(1_000),
                    });
                }
                let job = match act.as_str() {
                    // Several at once, over one session: each `{act, a, b,
                    // overwrite = ...}` read the way one alone is
                    "each" => {
                        let list: Table = t.get("jobs").map_err(lerr)?;
                        let mut jobs = Vec::new();
                        for one in list.sequence_values::<Table>() {
                            let one = one.map_err(lerr)?;
                            let word = |k: i64| -> String { one.get::<Option<String>>(k).ok().flatten().unwrap_or_default() };
                            let over = one.get::<Option<bool>>("overwrite").ok().flatten().unwrap_or(false);
                            jobs.push(file_job_of(&word(1), word(2), word(3), over)?);
                        }
                        crate::ssh::FileJob::Each { jobs }
                    }
                    other => file_job_of(other, a, b, over)?,
                };
                // Which machine, how far it may reach, and whether whoever is
                // running may ask -- all settled before a thread is started, so
                // a refusal costs nothing and arrives at once
                let (at, fences) = reach_of(&self.places, &self.current_origin, &tab)
                    .map_err(|e| anyhow::anyhow!(format!("{e}")))?;
                let job = crate::transfer::ready(job, &fences, &self.caps, self.subject.get())?;
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let _ = tx.send(
                        crate::elsewhere::files(&at, job, FILE_WAIT_MS)
                            .map_err(|e| format!("{e:#}")),
                    );
                });
                Ok(WaitKind::File {
                    act,
                    rx,
                    // A breath past what the transfer itself waits, so the one
                    // that says "the far end stopped answering" is the transfer
                    // rather than this
                    deadline: Instant::now() + Duration::from_millis(FILE_WAIT_MS + 5_000),
                })
            }
            other => anyhow::bail!(crate::i18n::tp("err.hooks.unknown_yield", &[("other", other)])),
        }
    }

    /// One answer of several sent together ([`crate::ssh::FileJob::Each`]):
    /// `{ok = true, value = ...}`, or `{ok = false, error = why}`
    fn each_answer(&self, said: Vec<Result<crate::ssh::FileAnswer, String>>) -> mlua::Result<Value> {
        let out = self.lua.create_table()?;
        for (i, one) in said.into_iter().enumerate() {
            let row = self.lua.create_table()?;
            match one {
                Ok(answer) => {
                    row.set("ok", true)?;
                    // Read the way one alone is; nothing back is done
                    let mut v = self.file_answer("each", Ok(answer)).into_iter();
                    row.set("value", v.next().unwrap_or(Value::Boolean(true)))?;
                }
                Err(why) => {
                    row.set("ok", false)?;
                    row.set("error", plain_lua_error(&why))?;
                }
            }
            out.set(i + 1, row)?;
        }
        Ok(Value::Table(out))
    }

    /// What a file command hands back, shaped to fit the command that asked.
    ///
    /// Two values, always: what was wanted and why it is not there. The Lua
    /// side raises on the second, so a script reads the first and nothing else
    fn file_answer(
        &self,
        act: &str,
        said: Result<crate::ssh::FileAnswer, String>,
    ) -> MultiValue {
        let fail = |why: String| {
            MultiValue::from_vec(vec![
                Value::Nil,
                self.lua
                    .create_string(&why)
                    .map(Value::String)
                    .unwrap_or(Value::Nil),
            ])
        };
        let row = |e: &crate::ssh::Entry| -> mlua::Result<Value> {
            let one = self.lua.create_table()?;
            one.set("name", e.name.clone())?;
            one.set("dir", e.dir)?;
            one.set("size", e.size)?;
            one.set("modified", e.modified)?;
            Ok(Value::Table(one))
        };
        let built = (|| -> mlua::Result<Value> {
            Ok(match said {
                Err(why) => return Err(mlua::Error::runtime(why)),
                Ok(crate::ssh::FileAnswer::Listing(list)) => {
                    let out = self.lua.create_table()?;
                    for (i, e) in list.iter().enumerate() {
                        out.set(i + 1, row(e)?)?;
                    }
                    Value::Table(out)
                }
                // Nothing there is an answer, not a fault: `sftp_stat` is how a
                // script asks whether something is there at all
                Ok(crate::ssh::FileAnswer::One(e)) => row(&e)?,
                Ok(crate::ssh::FileAnswer::Bytes(b)) => {
                    Value::String(self.lua.create_string(&b)?)
                }
                // Not asked for from a script (no act names a `ReadAll`), but
                // said the way it would be: a string in each place, false where nothing
                // was read (a nil would leave a hole a script cannot count past)
                Ok(crate::ssh::FileAnswer::Several(read)) => {
                    let out = self.lua.create_table()?;
                    for (i, b) in read.iter().enumerate() {
                        match b {
                            Some(b) => out.set(i + 1, self.lua.create_string(b)?)?,
                            None => out.set(i + 1, false)?,
                        }
                    }
                    Value::Table(out)
                }
                Ok(crate::ssh::FileAnswer::Each(said)) => self.each_answer(said)?,
                // A listing asked for by `stat` that came back as nothing
                Ok(crate::ssh::FileAnswer::Nothing) if act == "stat" => Value::Nil,
                Ok(crate::ssh::FileAnswer::Nothing) => Value::Boolean(true),
            })
        })();
        match built {
            Ok(v) => MultiValue::from_vec(vec![v]),
            Err(e) => fail(plain_lua_error(&e.to_string())),
        }
    }

    fn make_tab_table(&self, ctx: &TabCtx) -> mlua::Result<Table> {
        let t = self.lua.create_table()?;
        t.set("index", ctx.index)?;
        t.set("name", ctx.name.as_str())?;
        // Left unset (nil in Lua) rather than "" when the tab has no id: an empty
        // string would quietly equal another id-less tab's
        if let Some(id) = ctx.id.as_deref() {
            t.set("id", id)?;
        }
        t.set("state", ctx.state.as_str())?;
        t.set("profile", ctx.profile.as_str())?;
        t.set("output", ctx.output.as_str())?;
        t.set("chain_depth", ctx.chain_depth)?;
        t.set("locked", ctx.locked)?;
        t.set("is_model", ctx.is_model)?;
        // Only a brain sets this; leave it nil otherwise so `tab.reply or ""`
        // reads cleanly in Lua.
        if let Some(r) = &ctx.reply {
            t.set("reply", r.as_str())?;
        }
        Ok(t)
    }

    fn push_log(&self, msg: String) {
        self.commands.borrow_mut().push(Command::Log(msg));
    }
}

/// Accept a tab spec: an index, a tab name, or a tab table all work
fn tab_ref_of(v: &Value) -> mlua::Result<TabRef> {
    match v {
        Value::Integer(n) => Ok(TabRef::Index(*n as usize)),
        Value::Number(n) => Ok(TabRef::Index(*n as usize)),
        Value::String(s) => Ok(TabRef::Name(s.to_str()?.to_string())),
        Value::Table(t) => Ok(TabRef::Index(t.get("index")?)),
        _ => Err(mlua::Error::runtime(crate::i18n::t("err.hooks.tab_ref"))),
    }
}

#[cfg(test)]
mod stamp_tests {
    /// The date/time must be in a form that sorts chronologically.
    ///
    /// Used in file names, so shifting digit widths would break the
    /// ordering. Lua isn't given os, so this is the only source of it.
    /// It must be returned exactly as the given format specifies
    #[test]
    fn the_shape_is_the_caller_s_to_choose() {
        let ymd = super::local_stamp("%Y-%m-%d");
        assert_eq!(ymd.len(), 10, "{ymd}");
        assert_eq!(&ymd[4..5], "-");
        assert_eq!(&ymd[7..8], "-");
        assert_eq!(super::local_stamp("%y").len(), 2);
        // Anything that isn't a directive passes through unchanged
        assert_eq!(super::local_stamp("報告_%%.html"), "報告_%.html");
        // Unknown directives are kept. Silently dropping them would hide the fact that they disappeared
        assert_eq!(super::local_stamp("%Q"), "%Q");
        assert_eq!(super::local_stamp(""), "");
    }

    #[test]
    fn the_stamp_sorts_by_time() {
        let s = super::local_stamp("%Y%m%d%H%M%S");
        assert_eq!(s.len(), 14, "wrong number of digits: {s}");
        assert!(s.chars().all(|c| c.is_ascii_digit()), "there is something that is not a digit: {s}");
        let year: u32 = s[..4].parse().expect("the year cannot be read");
        assert!((2020..2200).contains(&year), "the year is wrong: {s}");
        let month: u32 = s[4..6].parse().unwrap();
        let day: u32 = s[6..8].parse().unwrap();
        assert!((1..=12).contains(&month) && (1..=31).contains(&day), "{s}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a snippet's `error("...")` says reaches the person as the words
    /// alone, without the code's address in front
    #[test]
    fn a_lua_error_is_said_without_where_it_was_raised() {
        let lua = mlua::Lua::new();
        let e = lua.load("local a = 1\nerror('nothing to describe yet')").set_name("snippet").exec().unwrap_err();
        assert!(e.to_string().contains("[string \"snippet\"]:2:"), "{e}");
        assert_eq!(plain_lua_error(&e.to_string()), "nothing to describe yet");
        // Words that only look like an address are left as they were
        assert_eq!(plain_lua_error("[string \"x\"]: not a line"), "[string \"x\"]: not a line");
    }

    /// Days apart are counted from the dates, across the end of a month, a
    /// leap day and a year: what "tomorrow" in the quit question rests on
    #[test]
    fn days_apart_are_counted_from_the_dates() {
        let d = |y, m, day| day_number((y, m, day, 0, 0));
        assert_eq!(d(2026, 3, 1) - d(2026, 2, 28), 1);
        assert_eq!(d(2028, 3, 1) - d(2028, 2, 28), 2, "2028 has a leap day");
        assert_eq!(d(2027, 1, 1) - d(2026, 12, 31), 1);
        assert_eq!(d(2026, 10, 3) - d(2026, 10, 1), 2);
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        assert!(!local_clock_at(now).contains(' '), "now is today's clock alone: {}", local_clock_at(now));
    }

    /// Tests that record a rally share one file, so they take turns -- and take
    /// a file of their own while they have the turn.
    ///
    /// Serialising alone was not enough. The path came from `config::state_path`,
    /// which is the real folder beside the program: every worktree on a machine
    /// resolves to the same file, and a lock inside one process says nothing to
    /// another one. A second test run would delete the file between this one's
    /// write and read, the `unwrap` on the read would panic, and the panic would
    /// poison the lock -- which is how one failure became nine.
    static RALLY_FILE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    static RALLY_PATH: std::sync::Mutex<Option<std::path::PathBuf>> =
        std::sync::Mutex::new(None);

    pub(super) fn rally_path_override() -> Option<std::path::PathBuf> {
        RALLY_PATH
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Holds the turn, and points the record at a file only this test can see.
    pub(crate) struct OwnRally {
        file: std::path::PathBuf,
        /// Held, not read: what it does is keep the next test waiting
        _held: std::sync::MutexGuard<'static, ()>,
    }

    impl OwnRally {
        pub(crate) fn new() -> Self {
            // Taken past a poisoning: a test that panicked while holding this
            // says nothing about whether the next one can run
            let held = RALLY_FILE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            let file = std::env::temp_dir()
                .join(format!("shikisha-rally-{}.lua", crate::random_hex(8)));
            *RALLY_PATH.lock().unwrap_or_else(|e| e.into_inner()) = Some(file.clone());
            Self { file, _held: held }
        }
    }

    impl Drop for OwnRally {
        fn drop(&mut self) {
            *RALLY_PATH.lock().unwrap_or_else(|e| e.into_inner()) = None;
            let _ = std::fs::remove_file(&self.file);
        }
    }

    /// The tab a hook receives must carry its automation name.
    ///
    /// It is the only handle that survives a rename — the number shifts when tabs
    /// are reordered and the display name is the very thing a person edits — yet
    /// it was the one thing `tab` did not carry, so `if tab.id == "reviewer"` was
    /// silently always false. Unset stays nil rather than "", or two tabs without
    /// one would compare equal.
    #[test]
    fn a_hook_can_tell_which_tab_it_is_on() {
        let eng = super::HookEngine::new().expect("engine");
        let named = eng
            .make_tab_table(&TabCtx { id: Some("reviewer".into()), ..ctx(2, "") })
            .expect("table");
        assert_eq!(named.get::<String>("id").ok().as_deref(), Some("reviewer"));

        let plain = eng
            .make_tab_table(&TabCtx { id: None, ..ctx(3, "") })
            .expect("table");
        assert!(
            plain.get::<mlua::Value>("id").map(|v| v.is_nil()).unwrap_or(false),
            "a tab with no id should be nil (an empty string would make id-less tabs match each other)"
        );
    }

    /// Every command automation can call must be in both manuals.
    ///
    /// The manuals are not just for people: the settings screen hands them to an
    /// AI as the specification when it writes automation. A command missing from
    /// them does not exist as far as that AI is concerned — which is how half of
    /// them, `show` included, ended up unreachable. English is the base and
    /// Japanese is laid over it, so both have to carry the same list.
    #[test]
    fn every_command_is_in_both_manuals() {
        // The list comes from the permission catalog, which another test holds
        // against the live Lua table in both directions. This used to read the
        // names back out of this file's own text, and a `.set("conflict",` in
        // the middle of building a result table was enough to invent a command
        // that never existed. One derivation of "what exists", not two.
        let names: Vec<String> =
            crate::grants::CATALOG.iter().map(|c| c.name.to_string()).collect();
        let src = include_str!("hooks.rs");
        assert!(names.len() > 40, "extracting the commands failed ({} found)", names.len());

        // The `tab` table an event receives, read out of the one function that
        // builds it. Read out of the whole file, every other table built
        // anywhere in it would count as a field of `tab` -- and the way that
        // shows up is a command added elsewhere failing this test with the
        // names of its own answer
        let built = src
            .split("fn make_tab_table(")
            .nth(1)
            .and_then(|r| r.split("\n    }\n").next())
            .expect("make_tab_table is not where the tab table is built any more");
        let mut fields: Vec<&str> = Vec::new();
        for part in built.split("t.set(\"").skip(1) {
            if let Some(f) = part.split('"').next() {
                // __index is the metatable link that lets a hook see the globals,
                // not something anyone reads off `tab`
                if !f.is_empty() && f != "__index" && !fields.contains(&f) {
                    fields.push(f);
                }
            }
        }
        assert!(fields.len() > 5, "extracting the tab fields failed");

        for (doc, text) in [
            ("AUTOMATION.md", include_str!("../../../docs/AUTOMATION.md")),
            ("AUTOMATION.ja.md", include_str!("../../../docs/AUTOMATION.ja.md")),
        ] {
            let missing: Vec<&String> = names
                .iter()
                .filter(|n| !text.contains(&format!("shikisha.{n}")))
                .collect();
            assert!(
                missing.is_empty(),
                "commands missing from {doc}: {missing:?} (this is the spec handed to the AI, so missing means unusable)"
            );
            let no_var: Vec<&&str> = fields
                .iter()
                .filter(|f| !text.contains(&format!("tab.{f}")))
                .collect();
            assert!(no_var.is_empty(), "tab fields missing from {doc}: {no_var:?}");
        }
    }

    /// A folder's name and summary, written end to end by the assistant AI
    /// installed here: requests cut down the way the loop cuts them, the
    /// prompt the loop fills in, the Lua the loop runs, and an answer read back
    /// the way the loop reads it. Costs a call; run by hand with
    /// `cargo test -- --ignored a_folder_is_named_from_what_was_asked`, with
    /// `SHIKISHA_LABEL_AI=codex` (or `gemini`, or `model <connection>/<model>`)
    /// to ask another
    #[test]
    #[ignore]
    fn a_folder_is_named_from_what_was_asked() {
        let caps: crate::hooks::Caps = std::rc::Rc::new(crate::caps::Capabilities::new(
            Default::default(),
            std::path::PathBuf::from("."),
            std::collections::HashMap::new(),
            std::collections::HashMap::new(),
            Default::default(),
        ));
        let mut eng = super::HookEngine::with_caps(caps).expect("engine");
        let asks = [
            "ログイン画面でパスワードを間違えたとき、何も表示されずにフォームが空に戻ります。\n```ts\nif (!ok) { form.reset(); return; }\n```\n理由（パスワード違い・ロック・期限切れ）を表示するようにしてください",
            "ロックされたときは解除までの残り時間も出してほしい",
        ];
        let listed = asks
            .iter()
            .map(|a| crate::labels::trim_ask(a))
            .enumerate()
            .map(|(i, a)| format!("{}. {a}", i + 1))
            .collect::<Vec<_>>()
            .join("\n\n");
        let none = crate::i18n::t("ai.label.none");
        let prompt = crate::i18n::tp(
            "ai.label.prompt",
            &[("name", &none), ("summary", &none), ("asks", &listed), ("language", "Japanese")],
        );
        // Which AI answers: the first installed, or the one named in SHIKISHA_LABEL_AI
        let ai = std::env::var("SHIKISHA_LABEL_AI").unwrap_or_default();
        for (name, value) in [("label_prompt", prompt), ("label_ai", ai)] {
            eng.call_primitive_as(None, crate::grants::Subject::Human, "set_var", &[serde_json::json!(name), serde_json::json!(value)])
                .expect("set_var");
        }
        let t0 = std::time::Instant::now();
        eng.start_snippet("folder_label:1", super::LABEL_LUA);
        let said = loop {
            eng.tick_pending(&|_| None);
            if let Some((_, said)) = eng.take_snippets().into_iter().next() {
                break said;
            }
            assert!(t0.elapsed() < std::time::Duration::from_secs(240), "no answer came back");
            std::thread::sleep(std::time::Duration::from_millis(100));
        };
        eprintln!("{:.1}s -> {said:?}", t0.elapsed().as_secs_f32());
        let v: serde_json::Value = serde_json::from_str(&said.expect("the Lua failed")).expect("not JSON");
        let name = crate::labels::fit(v["name"].as_str().unwrap_or_default(), crate::labels::NAME_ROOM);
        let summary = crate::labels::fit(v["summary"].as_str().unwrap_or_default(), crate::labels::SUMMARY_ROOM);
        eprintln!("name: {name}\nsummary: {summary}");
        assert!(!name.is_empty() && !summary.is_empty());
        assert!(!name.is_ascii(), "the name was not written in the language asked for");
    }

    /// A button's answer comes back with automation stopped, and from an
    /// engine the settings have since replaced: the loop moves only the
    /// person's own waits then, and this is one of them
    #[test]
    fn a_snippet_answers_with_automation_stopped_and_after_its_engine_is_replaced() {
        let mut eng = super::HookEngine::new().expect("engine");
        eng.start_snippet("message", "shikisha.sleep(20)\nreturn 'written'");
        assert!(eng.owes_snippets(), "the snippet should be waiting on its sleep");
        let t0 = std::time::Instant::now();
        // Automation stopped: only what a person started moves
        let said = loop {
            eng.tick_panel_pending();
            if let Some(done) = eng.take_snippets().into_iter().next() {
                break done;
            }
            assert!(t0.elapsed() < std::time::Duration::from_secs(5), "the answer never came");
            std::thread::sleep(std::time::Duration::from_millis(5));
        };
        assert_eq!(said, ("message".to_string(), Ok("written".to_string())));
        assert!(!eng.owes_snippets(), "nothing is owed once it answered");

        // Kept aside after a reload: only its snippets move, and they finish
        let mut old = super::HookEngine::new().expect("engine");
        old.start_snippet("message", "shikisha.sleep(20)\nreturn 'kept'");
        let t0 = std::time::Instant::now();
        while old.owes_snippets() {
            old.tick_snippets();
            assert!(t0.elapsed() < std::time::Duration::from_secs(5), "the kept engine never answered");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(old.take_snippets(), vec![("message".to_string(), Ok("kept".to_string()))]);

        // Turning automation off leaves it waiting; the emergency stop ends
        // it, and says so to whoever pressed the button
        let mut eng = super::HookEngine::new().expect("engine");
        eng.start_snippet("message", "shikisha.sleep(60000)\nreturn 'never'");
        eng.cancel_automation();
        assert!(eng.owes_snippets() && eng.take_snippets().is_empty(), "automation off is not a stop of a button");
        eng.cancel_all();
        assert!(!eng.owes_snippets());
        assert_eq!(
            eng.take_snippets(),
            vec![("message".to_string(), Err(crate::i18n::t("err.hooks.snippet_stopped")))]
        );
    }

    /// Every built-in orchestrator must actually compile.
    ///
    /// The user never writes these — they are the app's own Lua, edited in Rust
    /// string literals where no editor checks them. A typo, or a helper called in
    /// one template but defined only in another, would surface as an orchestrator
    /// that silently does nothing on the first real rally.
    #[test]
    fn the_built_in_orchestrators_compile() {
        let caps: crate::hooks::Caps = std::rc::Rc::new(crate::caps::Capabilities::new(
            Default::default(),
            std::path::PathBuf::from("."),
            std::collections::HashMap::new(),
            std::collections::HashMap::new(),
            Default::default(),
        ));
        let mut eng = super::HookEngine::with_caps(caps).expect("engine");
        eng.load_browser_words("BR", "{}", &Default::default()).expect("driven-from-words template");
        // Loaded the way `fire_template` loads it, but not run: running it
        // wants a server. A typo would otherwise wait until somebody sent a
        // folder for the first time
        for (what, code) in [
            ("commit message", super::COMMIT_MESSAGE_LUA),
            ("draft", super::DRAFT_LUA),
            ("question", super::ASK_LUA),
            ("decision record proposal", super::ADR_PROPOSE_LUA),
            ("folder label", super::LABEL_LUA),
            ("port names", super::PORT_NAME_LUA),
            ("folder move", super::FOLDER_MOVE_LUA),
        ] {
            eng.lua
                .load(code)
                .set_name(what)
                .into_function()
                .unwrap_or_else(|e| panic!("the {what} template does not compile: {e}"));
        }

        // ...and each must define every local helper it calls. Templates are
        // separate Lua worlds, so a helper borrowed from the one above compiles
        // fine and blows up only when that path is actually walked — which, for
        // a branch like "the AI got stuck", can be weeks later
        let file = include_str!("hooks.rs");
        // What every template is loaded with in front of it, so a helper that
        // lives there counts as defined (see `HookEngine::SHARED_LUA`)
        let shared = super::HookEngine::SHARED_LUA;
        let mut checked = 0;
        for chunk in file.split("const SRC: &str = r##\"").skip(1) {
            let body = chunk.split("\"##;").next().unwrap_or("");
            for helper in ["back_to_ai", "next_hint", "fix_hint", "retry_hint", "clip", "judge", "brake_ok"] {
                if !body.contains(&format!("{helper}(")) {
                    continue;
                }
                assert!(
                    body.contains(&format!("local function {helper}("))
                        || shared.contains(&format!("local function {helper}(")),
                    "a template calls {helper} but neither it nor the shared prelude defines it"
                );
                checked += 1;
            }
        }
        assert!(checked > 0, "not a single template was checked (did the marker change?)");
    }

    #[test]
    fn lint_lua_flags_broken_syntax_only() {
        // Sound code parses (nil), including calls to names that won't exist at run
        // time — lint is syntax-only, so undefined-name misuse isn't its job.
        assert!(super::lint_lua("local x = 1 return x + 1").is_none());
        assert!(super::lint_lua("shikisha.draft_to_tab(tab.index, 'hi')").is_none());
        assert!(super::lint_lua("os.date('%Y')").is_none());
        // Broken syntax is reported.
        assert!(super::lint_lua("if true then").is_some());
        assert!(super::lint_lua("local = = 3").is_some());
        assert!(super::lint_lua("send_to_tab(tab,").is_some());
    }

    /// Every built-in template runs in the outside table, so every command
    /// one calls has to be there. The page verbs once lived only in the room
    /// an AI's Lua runs in, and the words run stopped at its first move,
    /// reading the page with a command that was nil
    #[test]
    fn every_command_a_built_in_template_calls_is_there() {
        let e = HookEngine::new().unwrap();
        let sh: Table = e.lua.globals().get("shikisha").unwrap();
        let file = include_str!("hooks.rs");
        let called = regex::Regex::new(r"shikisha\.([a-z_]+)\(").unwrap();
        let mut checked = 0;
        for chunk in file.split("const SRC: &str = r##\"").skip(1) {
            let body = chunk.split("\"##;").next().unwrap_or("");
            for name in called.captures_iter(body).map(|c| c[1].to_string()) {
                assert!(
                    matches!(sh.get::<Value>(name.as_str()), Ok(Value::Function(_))),
                    "a template calls shikisha.{name}, which the table it runs in does not have"
                );
                checked += 1;
            }
        }
        assert!(checked > 20, "only {checked} calls were checked (did the marker change?)");
    }

    /// Asking a model does not hold the program still. The hook stops where
    /// it asked, the loop goes on, and the answer resumes it when it comes --
    /// here from a model that takes a second and a half to say one word
    #[test]
    fn asking_a_model_waits_without_holding_the_program() {
        use std::io::{Read as _, Write as _};
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = server.local_addr().unwrap().port();
        std::thread::spawn(move || {
            if let Ok((mut s, _)) = server.accept() {
                // The whole request, so closing does not reset it unread
                let mut got = Vec::new();
                let mut buf = [0u8; 4096];
                loop {
                    let n = s.read(&mut buf).unwrap_or(0);
                    got.extend_from_slice(&buf[..n]);
                    let text = String::from_utf8_lossy(&got).to_string();
                    let full = text.split_once("\r\n\r\n").is_some_and(|(head, body)| {
                        let len = head
                            .lines()
                            .find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().to_string()))
                            .and_then(|v| v.parse::<usize>().ok())
                            .unwrap_or(0);
                        body.len() >= len
                    });
                    if n == 0 || full {
                        break;
                    }
                }
                std::thread::sleep(Duration::from_millis(1500));
                let body = r#"{"choices":[{"message":{"content":"pear"}}]}"#;
                let _ = write!(
                    s,
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        crate::bridge::use_connections(std::collections::HashMap::from([(
            "slowpoke".to_string(),
            crate::config::ProviderConn {
                url: format!("http://127.0.0.1:{port}/v1"),
                api: crate::config::API_CHAT_COMPLETIONS.to_string(),
                headers: Default::default(),
                timeout: Some(Duration::from_secs(20)),
                speaks: crate::config::SPEAKS_CHAT.to_string(),
                max_choices: crate::config::DEFAULT_MAX_CHOICES,
                secret_headers: Vec::new(),
            },
        )]));
        let mut e = HookEngine::new().unwrap();
        let started = Instant::now();
        e.fire_action(
            "local said = shikisha.ai_text({ model = 'slowpoke/m', prompt = 'a fruit' }) shikisha.log('said ' .. said)",
            &ctx(1, ""),
        );
        assert!(started.elapsed() < Duration::from_millis(500), "the hook held the program for {:?}", started.elapsed());
        assert_eq!(e.pending.len(), 1, "it stopped to wait for the answer");
        let mut said = Vec::new();
        while said.is_empty() && started.elapsed() < Duration::from_secs(15) {
            std::thread::sleep(Duration::from_millis(50));
            e.tick_pending(&|_| None);
            said.extend(e.drain_commands().into_iter().filter_map(|c| match c {
                Command::Log(m) if m.contains("said") || m.contains("error") => Some(m),
                _ => None,
            }));
        }
        assert!(said.iter().any(|l| l.contains("said pear")), "{said:?}");
    }

    fn ctx(index: usize, output: &str) -> TabCtx {
        TabCtx {
            index,
            name: format!("tab{index}"),
            id: Some(format!("id{index}")),
            state: "DONE".into(),
            profile: "test".into(),
            is_model: false,
            output: output.into(),
            chain_depth: 0,
            locked: false,
            reply: None,
        }
    }

    #[test]
    fn on_done_pipeline_branching() {
        let mut e = HookEngine::from_source(
            r#"
            function on_done(tab)
              if tab.output:match("NG") then
                shikisha.send_to_tab(1, "fix: " .. tab.output)
              else
                shikisha.send_to_tab(3, tab.output)
              end
            end
            "#,
        )
        .unwrap();
        e.fire("on_done", &ctx(2, "NG: bad code"), None);
        let cmds = e.drain_commands();
        assert!(matches!(
            &cmds[0],
            Command::SendPrompt { origin: 2, text, .. } if text.starts_with("fix:")
        ));
    }

    #[test]
    fn on_question_returns_keys() {
        let mut e = HookEngine::from_source(
            r#"
            function on_question(tab, screen)
              if screen:match("削除") then return nil end
              return "1\r"
            end
            "#,
        )
        .unwrap();
        e.fire("on_question", &ctx(1, ""), Some("Do you want to proceed? 1. Yes"));
        let cmds = e.drain_commands();
        assert!(matches!(
            &cmds[0],
            Command::SendKeys { keys, .. } if keys == "1\r"
        ));

        e.fire("on_question", &ctx(1, ""), Some("ファイルを削除しますか?"));
        assert!(e.drain_commands().is_empty(), "dangerous ones return nil = to a person");
    }

    #[test]
    fn wait_resumes_when_pattern_appears() {
        let mut e = HookEngine::from_source(
            r#"
            function on_start(tab)
              if shikisha.wait(tab, "\\$ $", 5000) then
                shikisha.send(tab, "cd /work\r")
              end
            end
            "#,
        )
        .unwrap();
        e.fire("on_start", &ctx(1, ""), None);
        assert!(e.drain_commands().is_empty(), "still waiting");

        // Condition not met -> stays pending
        e.tick_pending(&|_| Some("loading...".to_string()));
        assert!(e.drain_commands().is_empty());

        // Prompt appeared -> resumes and executes send
        e.tick_pending(&|_| Some("user@host:~$ ".to_string()));
        let cmds = e.drain_commands();
        assert!(matches!(
            &cmds[0],
            Command::SendKeys { keys, .. } if keys == "cd /work\r"
        ));
    }

    #[test]
    fn vars_are_shared_between_fires() {
        let mut e = HookEngine::from_source(
            r#"
            function on_done(tab)
              local n = (shikisha.get_var("n") or 0) + 1
              shikisha.set_var("n", n)
              shikisha.log("round " .. n)
            end
            "#,
        )
        .unwrap();
        e.fire("on_done", &ctx(1, ""), None);
        e.fire("on_done", &ctx(1, ""), None);
        let cmds = e.drain_commands();
        assert!(matches!(&cmds[1], Command::Log(m) if m == "round 2"));
    }

    #[test]
    fn tabs_can_be_addressed_by_id_so_reordering_is_safe() {
        let mut e = HookEngine::from_source(
            r#"
            function on_done(tab)
              shikisha.send_to_tab("検査", "レビューして: " .. tab.output)
            end
            "#,
        )
        .unwrap();
        e.fire("on_done", &ctx(1, "code"), None);
        let cmds = e.drain_commands();
        let Command::SendPrompt { target, .. } = &cmds[0] else {
            panic!("a send command should have been queued");
        };
        // Even after reordering, the same id still resolves to the correct tab
        let key = |n: &str| TabKey { id: Some(n.to_string()) };
        assert_eq!(target.resolve(&[key("実装"), key("検査")]), Some(2));
        assert_eq!(target.resolve(&[key("検査"), key("実装")]), Some(1));
        // A nonexistent id can't resolve (avoids false hits)
        assert_eq!(target.resolve(&[key("別名")]), None);
        // ...and neither can the name on screen, however tempting it looks
        assert_eq!(target.resolve(&[key("rev")]), None, "a different name does not reach it");
    }

    #[test]
    fn show_switches_the_visible_tab_for_spectating() {
        // Spectator mode: moves the visible screen on each turn. The target can be a browser or the INDEX
        let mut e = HookEngine::from_source(
            r#"
            function on_done(tab)
              shikisha.show("ブラウザ")   -- ブラウザタブへ切替
              shikisha.show(0)            -- 稼働盤(INDEX)へ
            end
            "#,
        )
        .unwrap();
        e.fire("on_done", &ctx(1, ""), None);
        let cmds = e.drain_commands();
        assert_eq!(cmds.len(), 2, "two shows are queued");
        let Command::ShowTab { target } = &cmds[0] else {
            panic!("a ShowTab should have been queued");
        };
        // An id resolves to the screen's index (sessions and browsers are listed together)
        let key = |n: &str| TabKey { id: Some(n.to_string()) };
        assert_eq!(target.resolve(&[key("AI"), key("ブラウザ")]), Some(2));
        // 0 is the dashboard (INDEX). resolve doesn't catch it; main handles it specially
        assert!(
            matches!(&cmds[1], Command::ShowTab { target: TabRef::Index(0) }),
            "show(0) is INDEX"
        );
    }

    #[test]
    fn fetch_result_json_becomes_a_lua_table() {
        // browser_fetch maps its JSON-string result into a Lua table before returning it.
        // status/ok/body/headers/arrays must all be readable directly
        let lua = mlua::Lua::new();
        let v: serde_json::Value = serde_json::from_str(
            r#"{"ok":true,"status":200,"headers":{"content-type":"text/html"},"body":"hi","nums":[1,2,3]}"#,
        )
        .unwrap();
        let val = super::json_to_lua(&lua, &v).unwrap();
        lua.globals().set("r", val).unwrap();
        let out: String = lua
            .load(
                r#"return tostring(r.ok)..","..r.status..","..r.headers["content-type"]..","..r.body..","..r.nums[3]"#,
            )
            .eval()
            .unwrap();
        assert_eq!(out, "true,200,text/html,hi,3");
    }

    #[test]
    fn rally_recording_is_appendable_replayable_lua() {
        let _g = OwnRally::new();
        // When the orchestrator appends executed Lua, what's left behind must be pasteable to replay
        let mut e = HookEngine::from_source(
            r##"
            function on_start(tab)
              shikisha.record_reset()
              shikisha.record('shikisha.browser_click("br", "#login")')
              shikisha.record('shikisha.browser_fill("br", "#body", "hi")')
            end
            "##,
        )
        .unwrap();
        e.fire("on_start", &ctx(1, ""), None);
        let path = super::rally_record_path();
        let content = std::fs::read_to_string(&path).unwrap();
        assert!(content.starts_with("-- SHIKISHA"), "a header is needed");
        assert!(content.contains(r##"shikisha.browser_click("br", "#login")"##));
        assert!(content.contains(r##"shikisha.browser_fill("br", "#body", "hi")"##));
        let _ = std::fs::remove_file(&path);
    }

    /// The run driven from words: starting it says so on the page it is
    /// driving, a step taken after it has stopped does nothing at all, and
    /// stopping it leaves the pane the automation it came with.
    ///
    /// The last of those is the one worth a test: a step that kept running
    /// after the end would keep spending somebody's money on a page nobody
    /// is watching
    #[test]
    fn a_run_driven_from_words_starts_says_so_and_stays_stopped() {
        let _g = OwnRally::new();
        let mut e = HookEngine::new().unwrap();
        let id = e.load_browser_words("br", "{}", &Default::default()).expect("the template cannot be read");
        e.set_tab(1, id);
        e.fire("on_start", &ctx(1, ""), None);

        // It reports on the page, because a browser tab has no screen of text
        let said = e.drain_commands();
        assert!(
            said.iter().any(|c| matches!(c, Command::WordsNote { .. })),
            "starting is said where the person is looking: {said:?}"
        );
        assert!(e.words_running(), "and the run is going");

        // Stopped, a step is not a step. Nothing is asked of any model, and
        // nothing reaches the page -- with no goal and no model configured,
        // a step that did run would fail loudly instead of quietly doing
        // nothing, which is what this is really checking
        e.stop_words(1);
        assert!(!e.words_running());
        assert!(!e.step_words(&ctx(1, "")), "a stopped run stays stopped");
        assert!(
            e.drain_commands().is_empty(),
            "and it says nothing, because nothing happened"
        );
    }

    #[test]
    fn a_tab_can_be_read_three_ways() {
        let mut e = HookEngine::from_source(
            r#"
            function on_done(tab)
              shikisha.set_var("reply", shikisha.tab_output(2))
              shikisha.set_var("glass", shikisha.tab_screen(2))
              local text, at = shikisha.tab_read(2, 0)
              shikisha.set_var("read", text)
              shikisha.set_var("at", at)
              shikisha.send_to_tab(1, shikisha.get_var("reply") .. "|" ..
                shikisha.get_var("glass") .. "|" .. shikisha.get_var("read") ..
                "|" .. tostring(shikisha.get_var("at")))
            end
            "#,
        )
        .unwrap();
        let key = |n: usize| TabKey { id: Some(format!("id{n}")) };

        let dir = std::env::temp_dir().join("shikisha-tabread");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("two.log");
        std::fs::write(&log, "line one
").unwrap();

        e.set_outputs(vec![(key(1), String::new()), (key(2), "the answer".into())]);
        e.set_screens(vec![(key(1), String::new()), (key(2), "> menu
  1. yes".into())]);
        // Tab 1 is not being recorded; tab 2 is. Both are listed, so tab
        // numbers still mean what they say
        e.set_logs(vec![(key(1), std::path::PathBuf::new()), (key(2), log)]);

        e.fire("on_done", &ctx(1, ""), None);
        let cmds = e.drain_commands();
        let sent = cmds
            .iter()
            .find_map(|c| match c {
                Command::SendPrompt { text, .. } => Some(text.clone()),
                _ => None,
            })
            .expect("nothing was sent");
        assert_eq!(sent, "the answer|> menu
  1. yes|line one
|9");

        // A tab with no recording reads as empty and gives the mark back,
        // rather than failing
        let mut e = HookEngine::from_source(
            r#"
            function on_done(tab)
              local text, at = shikisha.tab_read(1, 40)
              shikisha.send_to_tab(1, "[" .. text .. "]" .. tostring(at))
            end
            "#,
        )
        .unwrap();
        e.set_logs(vec![(key(1), std::path::PathBuf::new())]);
        e.fire("on_done", &ctx(1, ""), None);
        let cmds = e.drain_commands();
        assert!(
            cmds.iter().any(|c| matches!(c, Command::SendPrompt { text, .. } if text == "[]40")),
            "reading a tab with no record failed: {cmds:?}"
        );
    }

    #[test]
    fn skipping_ends_that_run_and_says_so() {
        let mut e = HookEngine::from_source(
            r#"
            function on_done(tab)
              if tab.output == "nothing" then
                shikisha.skip("nothing waiting")
                shikisha.send_to_tab(2, "this must never be sent")
              end
              if tab.output == "quiet" then
                shikisha.skip()
              end
              shikisha.send_to_tab(3, "carried on")
            end
            "#,
        )
        .unwrap();

        e.fire("on_done", &ctx(1, "nothing"), None);
        let cmds = e.drain_commands();
        assert!(
            cmds.iter().any(|c| matches!(c,
                Command::Note { target: TabRef::Index(1), text } if text.contains("nothing waiting"))),
            "skipping it is not shown on that tab's screen: {cmds:?}"
        );
        assert!(
            cmds.iter()
                .any(|c| matches!(c, Command::Log(t) if t.contains("nothing waiting"))),
            "skipping it is not recorded: {cmds:?}"
        );
        assert!(
            !cmds.iter().any(|c| matches!(c, Command::Log(t) if t.contains("Lua error"))),
            "skipping is recorded as a failure: {cmds:?}"
        );
        assert!(
            !cmds.iter().any(|c| matches!(c, Command::SendPrompt { .. })),
            "lines below skip were run: {cmds:?}"
        );

        // No reason is still a decision worth recording
        e.fire("on_done", &ctx(1, "quiet"), None);
        let cmds = e.drain_commands();
        assert!(
            cmds.iter().any(|c| matches!(c, Command::Note { .. }))
                && !cmds.iter().any(|c| matches!(c, Command::SendPrompt { .. })),
            "skip without a reason does not work: {cmds:?}"
        );

        // ...and the next run is untouched. Skipping is not a broken script
        e.fire("on_done", &ctx(1, "work"), None);
        let cmds = e.drain_commands();
        assert!(
            cmds.iter().any(|c| matches!(c,
                Command::SendPrompt { text, .. } if text == "carried on")),
            "it stays stopped even for the round after the skip: {cmds:?}"
        );
    }

    /// The four promises exist because of four ways a chain actually stops: a
    /// confirmation prompt nobody can answer, a second "done" that also ends the
    /// next turn, a report with nothing in it, and work nobody asked for. They
    /// are worth nothing unless every opening hands them over, so a
    /// hand-written automation is checked against the same text: it reaches it
    /// through `shikisha.contract()`, which is the proof there is one source and
    /// not copies drifting apart.
    #[test]
    fn every_opening_instruction_carries_the_same_promises() {
        let _g = OwnRally::new();
        // A fragment of each promise, from the English base wording
        let promises = [
            "do not open a confirmation prompt",
            "Say you have finished once",
            "what is left",
            "wait for the next instruction",
            // ...and what they write for a person, in the language of the screen
            "Write everything a person reads",
        ];
        let opening = |e: &mut HookEngine| -> String {
            e.fire("on_start", &ctx(1, ""), None);
            e.drain_commands()
                .iter()
                .filter_map(|c| match c {
                    Command::SendPrompt { text, .. } => Some(text.clone()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("\n")
        };

        // One written by hand, which reaches the text through the function
        // rather than repeating it
        let mut own = HookEngine::from_source(
            r#"
            function on_start(tab)
              shikisha.send_to_tab(1, shikisha.contract())
            end
            "#,
        )
        .unwrap();

        for (who, e) in [("a hand-written one", &mut own)] {
            let text = opening(e);
            for promise in promises {
                assert!(
                    text.contains(promise),
                    "{who}'s first instructions do not contain the promise '{promise}': {text}"
                );
            }
        }
    }

    /// A run that borrowed a pane gives it back the automation it came with.
    ///
    /// A page can have its own Lua AND be driven from words. The run borrows
    /// the pane's script while it lasts; if stopping simply dropped it, the
    /// page's own automation would be gone for the rest of the session -- a
    /// thing nobody asked for, and nothing on screen would say why it stopped.
    #[test]
    fn a_run_gives_the_pane_back_its_own_automation() {
        let _g = OwnRally::new();
        let mut e = HookEngine::new().unwrap();
        let mine = e
            .load_source("<mine>", "function on_done(tab) shikisha.log('mine ran') end")
            .expect("the tab's own automation");
        e.set_tab(1, mine);

        e.start_words(1, "br", "{}", "a goal", &Default::default(), &ctx(1, ""))
            .expect("a words run should start");
        e.drain_commands();
        e.stop_words(1);

        e.fire("on_done", &ctx(1, "DONE"), None);
        assert!(
            e.drain_commands()
                .iter()
                .any(|c| matches!(c, Command::Log(m) if m.contains("mine ran"))),
            "the run stopped, but the pane's own automation did not come back"
        );
    }

    #[test]
    fn set_result_carries_the_exit_code_and_reason() {
        // The exit code and reason the AI judged must be queued as coming from that tab
        let mut e = HookEngine::from_source(
            r#"
            function on_done(tab)
              shikisha.set_result(0, "投稿できた")
            end
            "#,
        )
        .unwrap();
        e.fire("on_done", &ctx(3, ""), None);
        let cmds = e.drain_commands();
        match &cmds[0] {
            Command::SetResult { code, reason, origin } => {
                assert_eq!(*code, 0);
                assert_eq!(reason, "投稿できた");
                assert_eq!(*origin, 3, "it carries the number of the tab it came from");
            }
            other => panic!("a SetResult should have been queued: {other:?}"),
        }
    }

    #[test]
    fn sandbox_blocks_dangerous_access_and_other_tabs() {
        // run_scoped restricts AI-authored Lua to the browser functions plus a single allowed tab.
        // os/io/load/require, shikisha.write_file/http, and other tabs must all be off limits
        let mut e = HookEngine::from_source(
            r##"
            function on_done(t)
              shikisha.log("os=" .. tostring(shikisha.run_scoped("br", "return os.time()")))
              shikisha.log("write=" .. tostring(shikisha.run_scoped("br", "shikisha.write_file('a','b','c')")))
              shikisha.log("load=" .. tostring(shikisha.run_scoped("br", "load('return 1')")))
              shikisha.log("wrong=" .. tostring(shikisha.run_scoped("br", "shikisha.browser_click('evil', '#x')")))
              shikisha.log("hasclick=" .. tostring(shikisha.run_scoped("br", "assert(type(shikisha.browser_click)=='function')")))
              shikisha.log("haspress=" .. tostring(shikisha.run_scoped("br", "assert(type(shikisha.browser_press)=='function')")))
              shikisha.log("badkey=" .. tostring(shikisha.run_scoped("br", "shikisha.browser_press('br', 'notakey')")))
            end
            "##,
        )
        .unwrap();
        e.fire("on_done", &ctx(1, ""), None);
        let logs: Vec<String> = e
            .drain_commands()
            .into_iter()
            .filter_map(|c| match c {
                Command::Log(m) => Some(m),
                _ => None,
            })
            .collect();
        let find = |k: &str| logs.iter().find(|l| l.starts_with(k)).cloned().unwrap_or_default();
        assert!(find("os=").contains("os"), "os is exposed: {:?}", find("os="));
        assert!(find("write=").contains("write_file"), "write_file can be used: {:?}", find("write="));
        assert!(find("load=").contains("load"), "load can be used: {:?}", find("load="));
        assert!(
            find("wrong=").contains("Browser not allowed"),
            "other tabs can be driven: {:?}",
            find("wrong=")
        );
        assert_eq!(find("hasclick="), "hasclick=nil", "browser_click should be usable");
        assert_eq!(find("haspress="), "haspress=nil", "browser_press should be usable");
        assert!(
            find("badkey=").contains("Unknown key"),
            "a bad key name is not rejected: {:?}",
            find("badkey=")
        );
    }

    #[test]
    fn replay_spelling_is_durable_and_quoted() {
        use shikisha_shared::Sel;
        // Values survive quoting untouched (quotes, backslashes, newlines)
        assert_eq!(lua_str("a\"b\\c\nd"), "\"a\\\"b\\\\c\\nd\"");
        // css/xpath pass through as written
        assert_eq!(sel_replay(&Sel::Css("#x".into()), &None).as_deref(), Some("\"#x\""));
        assert_eq!(
            sel_replay(&Sel::Xpath("//a[@href='x']".into()), &None).as_deref(),
            Some("{xpath=\"//a[@href='x']\"}")
        );
        // a ref becomes the anchor derived from the element it touched
        assert_eq!(
            sel_replay(&Sel::Ref(3), &Some(("css".into(), "#go".into()))).as_deref(),
            Some("\"#go\"")
        );
        assert_eq!(
            sel_replay(
                &Sel::Ref(3),
                &Some(("xpath".into(), "//button[normalize-space()=\"押す\"]".into()))
            )
            .as_deref(),
            Some("{xpath=\"//button[normalize-space()=\\\"押す\\\"]\"}")
        );
        // no durable anchor = nothing to record (the journal notes it instead)
        assert_eq!(sel_replay(&Sel::Ref(3), &None), None);
    }

    #[test]
    fn the_screen_divides_from_lua_and_composes_with_show() {
        // The arrangement this exists for — an agent with the browser it is
        // driving beside it — is two primitives in the order you would say
        // them, not one command that only ever makes that one arrangement
        let mut e = HookEngine::from_source(
            r#"
            function on_done(t)
              shikisha.split_pane("right")
              shikisha.show("br")
              shikisha.split_pane("down")
              shikisha.focus_pane("left")
              shikisha.equalize_panes()
              shikisha.close_pane()
            end
            "#,
        )
        .unwrap();
        e.fire("on_done", &ctx(1, ""), None);
        let got: Vec<String> = e
            .drain_commands()
            .into_iter()
            .map(|c| match c {
                Command::Pane(op) => format!("{op:?}"),
                Command::ShowTab { target } => format!("show {target:?}"),
                other => format!("{other:?}"),
            })
            .collect();
        assert_eq!(
            got,
            vec![
                "Split(Row)".to_string(),
                "show Name(\"br\")".to_string(),
                "Split(Col)".to_string(),
                "Focus(Left)".to_string(),
                "Equalize".to_string(),
                "Close".to_string(),
            ]
        );
    }

    /// Options for `open_ai_tab` that arrived as text -- JSON a shell broke on
    /// the way -- are refused with how to write them, never dropped: dropped,
    /// the tab opened in the caller's folder instead of the one it was given
    #[test]
    fn open_ai_tab_refuses_options_that_are_not_a_table() {
        let e = HookEngine::new().unwrap();
        let broken = r#"{"folder":"C:\Users\me\work"}"#;
        let err = e.call_primitive("open_ai_tab", &[serde_json::json!("claude"), serde_json::json!(broken)]).unwrap_err();
        assert!(err.contains(broken) && err.contains("C:/work/x"), "{err}");
    }

    /// Every way `open_tab` can be asked wrongly is said before the settings
    /// are touched: the shape of the line, and where it would go
    #[test]
    fn open_tab_says_what_is_wrong_before_it_writes_anything() {
        let mut e = HookEngine::new().unwrap();
        let said = |spec: serde_json::Value| e.call_primitive("open_tab", &[spec]).unwrap_err();
        assert!(said(serde_json::json!("codex")).contains("table"), "a bare string");
        assert!(said(serde_json::json!({"name": "x"})).contains("command"), "no command");
        assert!(said(serde_json::json!({"command": []})).contains("command"), "an empty command");
        assert!(said(serde_json::json!({"command": "codex", "folder": 3})).contains("folder"), "a folder that is not a path");
        // Nobody's folder to go into, and none named
        let err = said(serde_json::json!({"command": "codex"}));
        assert!(err.contains("which folder"), "{err}");
        // A folder, but no desk to write it into yet
        e.set_places(vec![TabPlace {
            key: TabKey { id: Some("coder".into()) },
            dir: crate::local_path("D:/work/proj").into(),
            ..Default::default()
        }]);
        let err = said(serde_json::json!({"command": "codex"}));
        assert!(err.contains("no desk"), "{err}");
        assert!(e.drain_commands().is_empty(), "a refused call still asked for something");
    }

    #[test]
    fn close_tab_goes_to_the_loop_by_the_name_it_was_given() {
        let mut e = HookEngine::new().unwrap();
        // A name nothing answers to is said to the caller, not left for the
        // loop to find out later where the caller cannot hear it
        let err = e.call_primitive("close_tab", &[serde_json::json!("research")]).unwrap_err();
        assert!(err.contains("research"), "{err}");
        assert!(e.drain_commands().is_empty());
        e.set_places(vec![TabPlace { key: TabKey { id: Some("research".into()) }, ..Default::default() }]);
        e.call_primitive("close_tab", &[serde_json::json!("research")]).unwrap();
        let got: Vec<String> = e.drain_commands().into_iter().map(|c| format!("{c:?}")).collect();
        assert_eq!(got, vec![r#"CloseTab { target: Name("research") }"#.to_string()]);
        e.commands.borrow_mut().push(Command::Log("keep this".into()));
        e.call_primitive("close_tab", &[serde_json::json!("research")]).unwrap();
        assert!(matches!(e.take_close(), Some(TabRef::Name(s)) if s == "research"));
        assert!(e.take_close().is_none());
        assert!(matches!(&e.drain_commands()[..], [Command::Log(s)] if s == "keep this"));
    }

    #[test]
    fn a_direction_nobody_recognises_is_refused_out_loud() {
        let e = HookEngine::new().unwrap();
        let err = e
            .call_primitive("split_pane", &[serde_json::json!("sideways")])
            .unwrap_err();
        assert!(err.contains("sideways"), "{err}");
        // ...while the words a person would actually reach for are all taken
        for word in ["right", "row", "down", "col"] {
            assert!(
                e.call_primitive("split_pane", &[serde_json::json!(word)]).is_ok(),
                "{word} does not get through"
            );
        }
    }

    #[test]
    fn saying_what_you_are_doing_means_your_own_tab_unless_you_name_one() {
        // The agent in a tab says "I am running tests" and means itself. A
        // build script started by hand is nobody's tab, and has to be able to
        // say which one it is talking about
        let mut e = HookEngine::from_source(
            r#"
            function on_done(t)
              shikisha.set_status("build", "running tests")
              shikisha.set_progress(0.5, "tests")
              shikisha.set_status("build", "done", "other")
              shikisha.set_status("build", "")
            end
            "#,
        )
        .unwrap();
        e.fire("on_done", &ctx(3, ""), None);
        let said: Vec<String> = e
            .drain_commands()
            .into_iter()
            .filter_map(|c| match c {
                Command::SetStatus { key, value, target, origin } => {
                    Some(format!("status {key}={value:?} to {target:?}/{origin}"))
                }
                Command::SetProgress { value, target, origin, .. } => {
                    Some(format!("progress {value:?} to {target:?}/{origin}"))
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            said,
            vec![
                "status build=\"running tests\" to None/3".to_string(),
                "progress Some(0.5) to None/3".to_string(),
                "status build=\"done\" to Some(Name(\"other\"))/3".to_string(),
                // An empty value is how something finishes: no second verb
                "status build=\"\" to None/3".to_string(),
            ]
        );
    }

    #[test]
    fn the_outside_calls_primitives_by_the_name_lua_uses() {
        // The external API invents no vocabulary of its own: the method name
        // is what comes after `shikisha.` and nothing translates in between
        let e = HookEngine::new().unwrap();
        assert_eq!(
            e.call_primitive("set_var", &[serde_json::json!("round"), serde_json::json!(3)]),
            Ok(serde_json::Value::Null)
        );
        assert_eq!(
            e.call_primitive("get_var", &[serde_json::json!("round")]),
            Ok(serde_json::json!(3))
        );
        // A name that was made up (an earlier sketch of this API said
        // "tab.send") is refused out loud rather than doing nothing
        let err = e.call_primitive("tab.send", &[]).unwrap_err();
        assert!(err.contains("no such primitive"), "{err}");
    }

    #[test]
    fn the_command_list_is_the_table_itself() {
        // Nobody keeps a second list. Whatever Lua has, the outside can call
        let e = HookEngine::new().unwrap();
        let mut names = primitive_names(&e.lua).unwrap();
        names.sort();
        for expected in [
            "send_to_tab", // registered from Rust
            "get_var",     // defined in the Lua prelude
            "run_scoped",  // the walled evaluator
            "lua",         // the full-powered one
        ] {
            assert!(names.contains(&expected.to_string()), "{expected} is not in the list");
        }
        assert_eq!(
            e.call_primitive("list", &[]).unwrap(),
            serde_json::to_value(&names).unwrap(),
            "the list seen from inside and from outside is the same thing"
        );
    }

    /// Everything callable, gathered the way the doors gather it
    fn everything_callable(e: &HookEngine) -> std::collections::BTreeSet<String> {
        let mut live: std::collections::BTreeSet<String> =
            primitive_names(&e.lua).unwrap().into_iter().collect();
        // The walled evaluator hands out a vocabulary of its own, and it is a
        // door like any other -- so it counts as "callable" too
        let env = build_sandbox_env(&e.lua, &e.caps, &e.subject, "br").unwrap();
        let sandbox: Table = env.get("shikisha").unwrap();
        for pair in sandbox.pairs::<Value, Value>() {
            if let Ok((Value::String(k), Value::Function(_))) = pair {
                live.insert(k.to_string_lossy().to_string());
            }
        }
        live
    }

    /// A tab's report is written down against the tab that made it, whatever
    /// else is on the screen beside it.
    ///
    /// The number a call is credited with is the number the report is then
    /// carried out under, and the loop carries it out by screen. A page takes
    /// a screen of its own, so counting the tabs instead moved every tab
    /// behind that page up by one: the second CLI's conversation id was
    /// written against the first CLI's tab, and at the next start one
    /// conversation came back in two tabs while the other was gone for good.
    #[test]
    fn a_call_is_credited_to_the_screen_it_came_from() {
        let mut e = HookEngine::new().unwrap();
        let page = TabKey { id: Some("swift".into()) };
        let near = TabKey { id: Some("hippo".into()) };
        let far = TabKey { id: Some("raven".into()) };
        // Screen 1 is a page, so the two CLIs are screens 2 and 3 -- while
        // among the tabs alone they are 1 and 2
        e.set_states(vec![(near.clone(), "WAIT".into()), (far.clone(), "WAIT".into())]);
        e.set_places(vec![
            TabPlace { key: page, ..Default::default() },
            TabPlace { key: near, ..Default::default() },
            TabPlace { key: far, ..Default::default() },
        ]);
        e.call_primitive_as(
            Some("raven"),
            crate::grants::Subject::Ai,
            "set_session",
            &[serde_json::json!("3cacb9ce-f140-41ea-bfae-7ab3c3b92ba5")],
        )
        .unwrap();
        let said = e.drain_commands();
        assert!(
            matches!(
                said.as_slice(),
                [Command::SetSession { id, origin: 3, fresh: false, started: false }] if id == "3cacb9ce-f140-41ea-bfae-7ab3c3b92ba5"
            ),
            "the conversation was written down against somebody else: {said:?}"
        );
        // How it began rides along as the hook says it: afresh, and by a
        // program starting up (`agenthook::Report::started`)
        e.call_primitive_as(
            Some("raven"),
            crate::grants::Subject::Ai,
            "set_session",
            &[serde_json::json!("run-1"), serde_json::json!(true), serde_json::json!(true)],
        )
        .unwrap();
        let said = e.drain_commands();
        assert!(
            matches!(said.as_slice(), [Command::SetSession { fresh: true, started: true, .. }]),
            "how the conversation began was lost on the way: {said:?}"
        );
    }

    #[test]
    fn a_repository_is_named_by_the_tab_that_sits_in_it() {
        let e = HookEngine::new().unwrap();
        let key = TabKey { id: Some("work".into()) };
        let nowhere = TabKey { id: Some("floating".into()) };
        e.set_states(vec![(key.clone(), "WAIT".into()), (nowhere.clone(), "WAIT".into())]);
        e.set_places(vec![
            TabPlace { key, dir: std::env::current_dir().unwrap(), ..Default::default() },
            // A tab with no folder of its own. It must not quietly answer
            // about the app's own repository
            TabPlace { key: nowhere, ..Default::default() },
        ]);
        if crate::git::root(std::path::Path::new(".")).is_err() {
            return; // built outside a checkout
        }
        let rows = e.call_primitive("git_status", &[serde_json::json!("work")]).unwrap();
        assert!(rows.is_array(), "the list of changes comes back as an array: {rows:?}");
        let head = e.call_primitive("git_branch", &[serde_json::json!("work")]).unwrap();
        assert!(head.is_object() || head.is_null(), "{head:?}");
        let lost = e.call_primitive("git_status", &[serde_json::json!("floating")]).unwrap_err();
        assert!(
            lost.contains(&crate::i18n::t("err.git.no_tab")),
            "a tab with no folder is told so: {lost}"
        );
    }

    #[test]
    fn a_file_half_in_the_commit_is_in_both_lists() {
        // Staging one hunk of a file leaves the rest of it waiting, and the two
        // halves are not opposites: the screen puts the file above AND below,
        // the way git's own `MM` reads. It was in the staged list alone once,
        // which said the debug line somebody left behind was going in
        let dir = std::env::temp_dir().join(format!("shikisha-hooks-mm-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let git = |args: &[&str]| {
            std::process::Command::new("git").args(args).current_dir(&dir).output()
        };
        if git(&["init", "-b", "main"]).map(|o| !o.status.success()).unwrap_or(true) {
            return; // no git on this machine
        }
        let _ = git(&["config", "user.email", "test@example.invalid"]);
        let _ = git(&["config", "user.name", "test"]);

        let start = (1..=24).map(|n| format!("line {n}")).collect::<Vec<_>>().join("
");
        std::fs::write(dir.join("f.txt"), format!("{start}
")).unwrap();
        crate::git::stage(&dir, &["f.txt".to_string()]).unwrap();
        crate::git::commit(&dir, "start", &[], true, false, &crate::git::As::default()).unwrap();
        std::fs::write(
            dir.join("f.txt"),
            format!("{}
", start.replace("line 1
", "ONE
").replace("line 20", "TWENTY")),
        )
        .unwrap();
        let hunks =
            crate::git::split_hunks(&crate::git::diff(&dir, Some("f.txt"), false).unwrap());
        assert_eq!(hunks.len(), 2, "two places far apart are two hunks");
        crate::git::apply(&dir, &hunks[0].patch, hunks[0].encoding, true, false).unwrap();

        let e = HookEngine::new().unwrap();
        let key = TabKey { id: Some("work".into()) };
        e.set_states(vec![(key.clone(), "WAIT".into())]);
        e.set_places(vec![TabPlace { key, dir: dir.clone(), ..Default::default() }]);
        let rows = e.call_primitive("git_status", &[serde_json::json!("work")]).unwrap();
        let row = rows
            .as_array()
            .and_then(|r| r.iter().find(|r| r["path"] == "f.txt"))
            .expect("the changed file shows in the list");
        assert_eq!(row["index"], "M", "the staged side is modified");
        assert_eq!(row["work"], "M", "the working tree side is modified too");
        assert_eq!(row["staged"], true, "half is in the next commit");
        assert_eq!(row["unstaged"], true, "the other half is not in yet");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Throwing a change away, reached the way the panel reaches it: asked
    /// first for what it would run, then asked to run it. Both answers come
    /// from the one call, so the commands somebody read are the commands that
    /// ran -- and the asking answer leaves the folder exactly as it was
    #[test]
    fn asking_what_a_discard_would_run_runs_none_of_it() {
        let dir = std::env::temp_dir().join(format!("shikisha-hooks-drop-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let git = |args: &[&str]| {
            std::process::Command::new("git").args(args).current_dir(&dir).output()
        };
        if git(&["init", "-b", "main"]).map(|o| !o.status.success()).unwrap_or(true) {
            return; // no git on this machine
        }
        let _ = git(&["config", "user.email", "test@example.invalid"]);
        let _ = git(&["config", "user.name", "test"]);
        std::fs::write(dir.join("f.txt"), "one").unwrap();
        crate::git::stage(&dir, &["f.txt".to_string()]).unwrap();
        crate::git::commit(&dir, "start", &[], true, false, &crate::git::As::default()).unwrap();
        std::fs::write(dir.join("f.txt"), "two").unwrap();

        let e = HookEngine::new().unwrap();
        let key = TabKey { id: Some("work".into()) };
        e.set_states(vec![(key.clone(), "WAIT".into())]);
        e.set_places(vec![TabPlace { key, dir: dir.clone(), ..Default::default() }]);
        let ask = |plan: bool| {
            e.call_primitive(
                "git_discard",
                &[
                    serde_json::json!("work"),
                    serde_json::json!(["f.txt"]),
                    serde_json::json!({ "plan": plan }),
                ],
            )
            .unwrap()
        };
        let plan = ask(true);
        assert_eq!(plan["plan"], true);
        assert_eq!(std::fs::read_to_string(dir.join("f.txt")).unwrap(), "two", "asking changed the file");
        let done = ask(false);
        assert_eq!(done["plan"], false);
        assert_eq!(done["said"], plan["said"], "what was shown is not what ran");
        assert_eq!(std::fs::read_to_string(dir.join("f.txt")).unwrap(), "one");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn git_is_closed_to_an_ai_until_somebody_opens_it() {
        // The whole set, reads included. Opening the reads is a reasonable
        // thing to want and one tick to do; arriving open is not
        let e = HookEngine::new().unwrap();
        for name in ["git_status", "git_diff", "git_log", "git_commit", "git_run"] {
            let err = e
                .call_primitive_as(None, crate::grants::Subject::Ai, name, &[])
                .unwrap_err();
            assert!(err.contains(name), "the reason {name} is refused includes the name: {err}");
        }
    }

    #[test]
    fn an_empty_list_comes_back_as_an_empty_list() {
        // The shape must not change on the quiet day. A panel that draws rows,
        // or a script that loops over them, breaks precisely when there is
        // nothing to draw -- which is the hardest day to reproduce
        let e = HookEngine::new().unwrap();
        let empty = e.call_primitive("lua", &[serde_json::json!("return {}")]).unwrap();
        assert_eq!(empty, serde_json::json!([null, []]), "an empty table is an empty array");
        let filled = e.call_primitive("lua", &[serde_json::json!("return {1, 2}")]).unwrap();
        assert_eq!(filled, serde_json::json!([null, [1, 2]]));
        // A table with names in it is still an object
        let named = e.call_primitive("lua", &[serde_json::json!("return {a = 1}")]).unwrap();
        assert_eq!(named, serde_json::json!([null, {"a": 1}]));
    }

    /// Reached the way a script reaches it, so the table of options is read
    /// as well as the algorithm underneath it
    #[test]
    fn a_script_gets_a_diff_and_the_options_it_asked_for() {
        let e = HookEngine::new().unwrap();
        let out = |src: &str| {
            e.call_primitive("lua", &[serde_json::json!(src)]).unwrap()[1]
                .as_str()
                .unwrap_or_default()
                .to_string()
        };
        assert_eq!(out("return shikisha.diff('one', 'one')"), "");
        let named = out("return shikisha.diff('one', 'two', {name = 'notes.md'})");
        assert!(named.starts_with("diff --git a/notes.md b/notes.md"), "{named}");
        // Nobody said what the two sides are called, and it still says
        // something rather than writing a name that is one letter
        let plain = out("return shikisha.diff('one', 'two')");
        assert!(plain.contains("a/text"), "{plain}");
    }

    /// JSON read into a value and written back, and text that is not JSON
    /// answered with nil and why -- which is how an AI's answer is checked
    #[test]
    fn a_script_reads_and_writes_json() {
        let e = HookEngine::new().unwrap();
        let out = |src: &str| {
            e.call_primitive("lua", &[serde_json::json!(src)]).unwrap()[1]
                .as_str()
                .unwrap_or_default()
                .to_string()
        };
        assert_eq!(
            out(r#"local v = shikisha.json_decode('{"title":"t","labels":["bug","ui"]}') return v.title .. "|" .. v.labels[2]"#),
            "t|ui"
        );
        assert_eq!(out(r#"local v, why = shikisha.json_decode('not json') return tostring(v) .. "|" .. tostring(why ~= nil)"#), "nil|true");
        let back: serde_json::Value = serde_json::from_str(&out(r#"return shikisha.json_encode({ title = "t", labels = { "a", "b" } })"#)).unwrap();
        assert_eq!(back, serde_json::json!({"title": "t", "labels": ["a", "b"]}));
    }

    /// This machine's side of a transfer, walked from a script -- and stopping
    /// at the folder the tab was given, which is what makes it safe to hand a
    /// walk to code somebody else wrote
    #[test]
    fn a_walk_can_start_on_this_machines_side_of_a_tab() {
        let dir = std::env::temp_dir().join(format!("shikisha-here-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("dist")).unwrap();
        std::fs::write(dir.join("dist/a.txt"), "x").unwrap();

        let e = HookEngine::new().unwrap();
        e.set_places(vec![TabPlace {
            key: TabKey { id: Some("deploy".into()) },
            dir: dir.clone(),
            remote: Some(crate::elsewhere::Elsewhere::Ssh(Default::default())),
            remote_dir: String::new(),
            host: None,
            protect: Vec::new(),
            git: Default::default(),
        }]);

        let rows = e
            .call_primitive("sftp_ls_here", &[serde_json::json!("deploy"), serde_json::json!("dist")])
            .unwrap();
        assert_eq!(rows[0]["name"], serde_json::json!("a.txt"), "{rows:?}");
        assert_eq!(rows[0]["dir"], serde_json::json!(false), "{rows:?}");

        let out = e.call_primitive(
            "sftp_ls_here",
            &[serde_json::json!("deploy"), serde_json::json!("../..")],
        );
        assert!(out.is_err(), "it cannot walk out of the tab's folder: {out:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Stopping automation stops a quick command and leaves a person's own
    /// transfer from a panel running. Both are Lua fired from a button, so
    /// what tells them apart is which door they came in by
    #[test]
    fn a_panel_template_moves_on_with_automation_stopped_and_a_quick_command_does_not() {
        let mut e = HookEngine::new().unwrap();
        let ctx = crate::runtime::panel_ctx(1, "deploy");
        e.fire_action("shikisha.sleep(1); shikisha.log('quick went on')", &ctx);
        e.fire_template(
            "shikisha.sleep(1); shikisha.log('panel went on')",
            &ctx,
            &serde_json::json!({}),
        );
        assert_eq!(e.pending.len(), 2, "both stopped to wait");
        std::thread::sleep(Duration::from_millis(20));

        e.tick_panel_pending();
        let logs: Vec<String> = e
            .drain_commands()
            .into_iter()
            .filter_map(|c| match c {
                Command::Log(m) => Some(m),
                _ => None,
            })
            .collect();
        assert!(logs.iter().any(|l| l.contains("panel went on")), "{logs:?}");
        assert!(!logs.iter().any(|l| l.contains("quick went on")), "{logs:?}");
        assert_eq!(e.pending.len(), 1, "the quick command is still held");
    }

    /// A command that has to stop and wait can be asked for from the outside
    /// door now. Called plainly it failed at once -- Lua cannot yield outside a
    /// coroutine -- so `sleep`, `ai_ask` and every file command were on the
    /// list the API hands out and unusable through it
    #[test]
    fn a_command_that_waits_can_be_asked_for_from_outside_a_hook() {
        let e = HookEngine::new().unwrap();
        let began = std::time::Instant::now();
        let said = e.call_primitive("sleep", &[serde_json::json!(60)]).unwrap();
        assert_eq!(said, serde_json::json!(true));
        assert!(
            began.elapsed() >= std::time::Duration::from_millis(50),
            "it waited rather than returning at once: {:?}",
            began.elapsed()
        );
    }

    /// ...and it comes back through the same door a hook's would: the tab is
    /// resolved, the fence is read off it, and a tab that reaches no machine
    /// says so rather than yielding into nowhere
    #[test]
    fn a_file_command_needs_a_tab_that_reaches_another_machine() {
        let e = HookEngine::new().unwrap();
        let said = e.call_primitive(
            "sftp_ls",
            &[serde_json::json!(1), serde_json::json!("public/")],
        );
        assert!(said.is_err(), "a tab on this machine is not a server: {said:?}");
    }

    #[test]
    fn the_permission_screen_cannot_fall_behind_the_commands() {
        // Adding a command and forgetting the screen is not something anyone
        // has to remember: it fails here, in both directions -- a command with
        // no row, and a row for a command that no longer exists
        let e = HookEngine::new().unwrap();
        let live = everything_callable(&e);
        let listed: std::collections::BTreeSet<String> =
            crate::grants::CATALOG.iter().map(|c| c.name.to_string()).collect();
        let missing: Vec<&String> = live.difference(&listed).collect();
        assert!(
            missing.is_empty(),
            "commands with no row in CATALOG in grants.rs: {missing:?} — add them with a group and a default"
        );
        let stale: Vec<&String> = listed.difference(&live).collect();
        assert!(
            stale.is_empty(),
            "commands still in CATALOG that no longer exist: {stale:?} — remove the rows"
        );
    }

    /// The manual's section 9 opens by promising it lists every command. The
    /// promise is kept here rather than by whoever remembers.
    ///
    /// This is the reference: arguments, return values, the notes a signature
    /// cannot carry ("fill does not submit -- press comes next"). The settings
    /// screen deliberately says only what each command is for, because ticking
    /// a box and looking something up are different jobs. What both need is
    /// that neither can quietly stop matching the app.
    #[test]
    fn the_manual_lists_every_command_and_no_others() {
        for (name, text) in [
            ("AUTOMATION.md", include_str!("../../../docs/AUTOMATION.md")),
            ("AUTOMATION.ja.md", include_str!("../../../docs/AUTOMATION.ja.md")),
        ] {
            let section = text
                .split_once("## 9")
                .unwrap_or_else(|| panic!("{name}: the list of commands (chapter 9) was not found"))
                .1;
            let mut listed = std::collections::BTreeSet::new();
            let mut rest = section;
            while let Some(at) = rest.find("shikisha.") {
                rest = &rest[at + "shikisha.".len()..];
                let end = rest
                    .find(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'))
                    .unwrap_or(rest.len());
                if rest[end..].starts_with('(') {
                    listed.insert(rest[..end].to_string());
                }
            }
            let known: std::collections::BTreeSet<String> =
                crate::grants::CATALOG.iter().map(|c| c.name.to_string()).collect();
            let missing: Vec<&String> = known.difference(&listed).collect();
            assert!(
                missing.is_empty(),
                "commands missing from chapter 9 of {name}: {missing:?} — add them with arguments and a description"
            );
            let gone: Vec<&String> = listed.difference(&known).collect();
            assert!(
                gone.is_empty(),
                "chapter 9 of {name} lists commands that no longer exist: {gone:?}"
            );
        }
    }

    #[test]
    fn every_row_has_words_for_the_screen() {
        // A row with no sentence would render as a bare function name, which
        // is exactly the wall this screen exists to avoid
        for c in crate::grants::CATALOG {
            let key = crate::grants::text_key(c.name);
            assert_ne!(crate::i18n::t(&key), key, "add {key} to lang/en.json");
        }
        for g in crate::grants::Group::ORDER {
            let key = crate::grants::group_key(g);
            assert_ne!(crate::i18n::t(&key), key, "add {key} to lang/en.json");
        }
    }

    #[test]
    fn the_walled_evaluator_hands_out_exactly_what_the_catalog_marks() {
        // The scoped column is what the sandbox binds, written down where the
        // screen can read it. Two lists that must agree, checked rather than
        // remembered
        let e = HookEngine::new().unwrap();
        let env = build_sandbox_env(&e.lua, &e.caps, &e.subject, "br").unwrap();
        let sandbox: Table = env.get("shikisha").unwrap();
        let mut bound: Vec<String> = Vec::new();
        for pair in sandbox.pairs::<Value, Value>() {
            if let Ok((Value::String(k), Value::Function(_))) = pair {
                bound.push(k.to_string_lossy().to_string());
            }
        }
        bound.sort();
        let mut marked: Vec<String> = crate::grants::CATALOG
            .iter()
            .filter(|c| c.scoped)
            .map(|c| c.name.to_string())
            .collect();
        marked.sort();
        assert_eq!(bound, marked, "the sandbox vocabulary and the scoped marks in CATALOG disagree");
    }

    #[test]
    fn an_ai_cannot_reach_the_evaluator_that_would_undo_the_table() {
        let e = HookEngine::new().unwrap();
        let ai = e
            .call_primitive_as(None, crate::grants::Subject::Ai, "lua", &[serde_json::json!("return 1")])
            .unwrap_err();
        assert!(ai.contains("lua"), "the reason for refusing includes the command's name: {ai}");
        assert!(
            ai.contains(&crate::i18n::t("grant.who.ai")),
            "it says who it is closed to: {ai}"
        );
        // ...and the person it was written for still has it
        assert_eq!(
            e.call_primitive_as(None, crate::grants::Subject::Human, "lua", &[serde_json::json!("return 1")])
                .unwrap(),
            serde_json::json!([null, 1])
        );
    }

    #[test]
    fn what_the_list_says_is_what_actually_happens() {
        // The manual promises the list cannot disagree with reality. It has to
        // stay true now that reality depends on who is asking
        let e = HookEngine::new().unwrap();
        let seen = |who| -> Vec<String> {
            serde_json::from_value(
                e.call_primitive_as(None, who, "list", &[]).unwrap(),
            )
            .unwrap()
        };
        let ai = seen(crate::grants::Subject::Ai);
        let human = seen(crate::grants::Subject::Human);
        assert!(!ai.contains(&"lua".to_string()), "a closed command is listed for the AI");
        assert!(!ai.contains(&"write_path".to_string()));
        assert!(human.contains(&"lua".to_string()), "it is not gone from the list for people");
        assert!(ai.contains(&"send_to_tab".to_string()), "ordinary commands are open to the AI too");
    }

    #[test]
    fn the_name_goes_back_after_the_call_it_belonged_to() {
        // A door that left the subject behind would hand the next caller
        // somebody else's permissions
        let e = HookEngine::new().unwrap();
        let _ = e.call_primitive_as(None, crate::grants::Subject::Ai, "list", &[]);
        assert_eq!(e.subject.get(), crate::grants::Subject::Human);
        assert!(
            e.call_primitive_as(None, crate::grants::Subject::Human, "lua", &[serde_json::json!("return 1")])
                .is_ok()
        );
    }

    #[test]
    fn the_sandbox_asks_the_same_table_everything_else_asks() {
        // Close one browser verb to AIs only
        let mut spec = crate::grants::GrantSpec::new();
        spec.insert(
            "browser_click".into(),
            crate::grants::Rule { human: None, ai: Some(false) },
        );
        let caps: Caps = std::rc::Rc::new(crate::caps::Capabilities::new(
            Default::default(),
            ".".into(),
            Default::default(),
            Default::default(),
            spec,
        ));
        let e = HookEngine::with_caps(caps).unwrap();
        let refused = crate::i18n::t("grant.who.ai");
        // AI-written Lua is refused by name, inside the sandbox
        let out = e
            .call_primitive(
                "run_scoped",
                &[
                    serde_json::json!("br"),
                    serde_json::json!("shikisha.browser_click('br', '#x')"),
                ],
            )
            .unwrap();
        let said = out[0].as_str().unwrap_or_default().to_string();
        assert!(said.contains(&refused), "the AI's move is stopped: {said}");
        // ...and the person's own run button is untouched by that decision
        let mine = e
            .run_browser_lua("br", "shikisha.browser_click('br', '#x')")
            .unwrap_or_default();
        assert!(!mine.contains(&refused), "it stops a person's move too: {mine}");
    }

    #[test]
    fn a_chunk_from_outside_loops_and_names_its_own_target() {
        // The point of handing over a whole chunk: branches and loops in one
        // round trip. And with nothing bound to "the tab on screen" — every
        // call inside says who it is talking to, because the caller isn't
        // standing in front of the window
        let mut e = HookEngine::new().unwrap();
        let code = "for i = 1, 3 do shikisha.send_to_tab(i, 'ping ' .. i) end                     shikisha.set_var('sent', 3) return shikisha.get_var('sent')";
        assert_eq!(
            e.call_primitive("lua", &[serde_json::json!(code)]).unwrap(),
            serde_json::json!([null, 3]),
            "no error (nil), followed by exactly what the chunk returned"
        );
        let targets: Vec<usize> = e
            .drain_commands()
            .into_iter()
            .filter_map(|c| match c {
                Command::SendPrompt { target: TabRef::Index(i), .. } => Some(i),
                _ => None,
            })
            .collect();
        assert_eq!(targets, vec![1, 2, 3]);

        // A chunk that fails answers with the reason in the first value, in
        // the same shape as a chunk that worked — so one place always says
        // whether it ran, whatever the chunk itself had to say
        let answer = e
            .call_primitive("lua", &[serde_json::json!("error('nope')")])
            .unwrap();
        assert!(answer[0].as_str().unwrap_or_default().contains("nope"), "{answer}");
        assert_eq!(answer[1], serde_json::json!(null));
        // ...and one that ran, but returned nothing, still says so in the same place
        assert_eq!(
            e.call_primitive("lua", &[serde_json::json!("local x = 1")]).unwrap(),
            serde_json::json!([null, null])
        );
    }

    #[test]
    fn a_runaway_loop_is_stopped_instead_of_holding_the_whole_app() {
        // The engine runs on the main loop, so Lua that never returns freezes
        // the window — no keystroke, no redraw, no way out but the task
        // manager. Every door that takes hand-written code (composer ▶, the
        // same ▶ from a phone, the external API) arrives through here
        let e = HookEngine::new().unwrap();
        let err = e
            .run_browser_lua("br", "while true do end")
            .expect("an endless loop has to come back as an error");
        assert!(
            err.contains(&crate::i18n::t("err.hooks.step_limit")),
            "the reason it stopped comes back in words the reader understands: {err}"
        );
        // ...and the ceiling belongs to the entry, not to the process: the
        // very next run starts with a full allowance (None = no error)
        assert_eq!(e.run_browser_lua("br", "for _ = 1, 100000 do end"), None);
    }

    #[test]
    fn a_script_that_loops_at_its_top_level_is_stopped_too() {
        // A loop outside any hook would hang the app at startup, before a
        // single hook had a chance to fire
        let err = match HookEngine::from_source("while true do end") {
            Err(e) => e.to_string(),
            Ok(_) => panic!("a top-level endless loop has to be refused"),
        };
        assert!(err.contains(&crate::i18n::t("err.hooks.step_limit")), "{err}");
    }

    #[test]
    fn run_scoped_hands_back_what_the_code_returned() {
        // The operator relays run_scoped's second value to the AI, so a move
        // that returns something must produce it — and a bare expression
        // (REPL-style) must count as returning
        let mut e = HookEngine::from_source(
            r##"
            function on_done(t)
              local err, out = shikisha.run_scoped("br", "return 1 + 1")
              shikisha.log("ret=" .. tostring(err) .. "/" .. tostring(out))
              local err2, out2 = shikisha.run_scoped("br", "('あ') .. ('い')")
              shikisha.log("expr=" .. tostring(err2) .. "/" .. tostring(out2))
              local err3, out3 = shikisha.run_scoped("br", "local x = 1")
              shikisha.log("stmt=" .. tostring(err3) .. "/" .. tostring(out3))
              local err4, out4 = shikisha.run_scoped("br", "return {1, 'a', k='v'}")
              shikisha.log("tbl=" .. tostring(err4) .. "/" .. tostring(out4))
            end
            "##,
        )
        .unwrap();
        e.fire("on_done", &ctx(1, ""), None);
        let logs: Vec<String> = e
            .drain_commands()
            .into_iter()
            .filter_map(|c| match c {
                Command::Log(m) => Some(m),
                _ => None,
            })
            .collect();
        let find = |k: &str| logs.iter().find(|l| l.starts_with(k)).cloned().unwrap_or_default();
        assert_eq!(find("ret="), "ret=nil/2", "the return value comes back");
        assert_eq!(find("expr="), "expr=nil/あい", "a bare expression becomes a value, REPL-style");
        assert_eq!(find("stmt="), "stmt=nil/nil", "a statement that returns nothing gives out=nil");
        let tbl = find("tbl=");
        assert!(
            tbl.starts_with("tbl=nil/{") && tbl.contains('1') && tbl.contains("k=v"),
            "a table is stringified so its contents can be seen: {tbl}"
        );
    }

    #[test]
    fn rally_example_orchestrator_parses_and_runs() {
        let _g = OwnRally::new();
        // The template (docs/rally-example) must parse, and the essentials of start and judging must work
        let dir = crate::repo_root().join("docs/rally-example");
        let mut e = HookEngine::new().unwrap();
        let id = e.load_path(&dir).expect("the template cannot be read (a syntax error?)");
        e.set_base(id);

        // on_start: sends the file-handoff protocol to the AI (has it write to in.lua rather than the screen)
        e.fire("on_start", &ctx(1, ""), None);
        let cmds = e.drain_commands();
        assert!(
            cmds.iter().any(|c| matches!(c,
                Command::SendPrompt { text, .. }
                    if text.contains("in.lua") && text.contains("browser_go"))),
            "on_start does not send the file hand-off protocol: {cmds:?}"
        );

        // on_done: the judge's safety net must emit an exit code (deterministically, even with no browser).
        // Blow past the estimated cost (tokens) budget with a huge output and confirm it stops with code=125
        let huge = "x".repeat(300_001);
        let mut c = ctx(1, &huge);
        c.chain_depth = 1;
        e.fire("on_done", &c, None);
        let cmds = e.drain_commands();
        assert!(
            cmds.iter().any(|c| matches!(c, Command::SetResult { code: 125, .. })),
            "the judge (token limit) did not give an exit code: {cmds:?}"
        );

        // Must not auto-react to a conversation a human started (chain_depth=0)
        e.fire("on_done", &ctx(1, ""), None);
        assert!(e.drain_commands().is_empty(), "it must not react to a person's input automatically");
    }

    #[test]
    fn explicit_id_survives_renaming_the_tab() {
        let r = TabRef::Name("reviewer".into());
        let with_id = |id: &str, _name: &str| TabKey { id: Some(id.to_string()) };
        let plain = |name: &str| TabKey { id: Some(name.to_string()) };
        // With an ID attached, a tab can still be addressed even after its name changes
        assert_eq!(r.resolve(&[plain("実装"), with_id("reviewer", "検査")]), Some(2));
        assert_eq!(
            r.resolve(&[plain("実装"), with_id("reviewer", "レビュー担当")]),
            Some(2),
            "renaming the tab does not break it"
        );
        // Even with duplicate tab names, the ID still disambiguates
        let dup = [with_id("a", "claude"), with_id("b", "claude")];
        assert_eq!(TabRef::Name("b".into()).resolve(&dup), Some(2));
    }

    #[test]
    fn loop_can_read_live_state_and_exit() {
        // Periodic processing must be expressible as "on start + loop + sleep" instead of an on_tick hook
        let mut e = HookEngine::from_source(
            r#"
            function on_busy(tab)
              while shikisha.state(tab) == "BUSY" do
                shikisha.log("working")
                shikisha.sleep(1000)
              end
              shikisha.log("done")
            end
            "#,
        )
        .unwrap();
        e.set_states(vec![(TabKey { id: Some("tab1".into()) }, "BUSY".into())]);
        e.fire("on_busy", &ctx(1, ""), None);
        // The loop keeps going while the state is BUSY
        std::thread::sleep(std::time::Duration::from_millis(1100));
        e.tick_pending(&|_| None);
        // Once the state changes, the loop exits
        e.set_states(vec![(TabKey { id: Some("tab1".into()) }, "DONE".into())]);
        std::thread::sleep(std::time::Duration::from_millis(1100));
        e.tick_pending(&|_| None);
        let logs: Vec<String> = e
            .drain_commands()
            .into_iter()
            .filter_map(|c| match c {
                Command::Log(m) => Some(m),
                _ => None,
            })
            .collect();
        assert_eq!(logs, vec!["working", "working", "done"]);
    }

    #[test]
    fn pending_loops_are_dropped_when_tab_ends() {
        let mut e = HookEngine::from_source(
            r#"
            function on_start(tab)
              shikisha.sleep(1000)
              shikisha.log("これは実行されないはず")
            end
            "#,
        )
        .unwrap();
        e.fire("on_start", &ctx(1, ""), None);
        e.cancel_tab(1);
        std::thread::sleep(std::time::Duration::from_millis(1100));
        e.tick_pending(&|_| None);
        assert!(e.drain_commands().is_empty(), "it does not resume after being discarded");
    }

    #[test]
    fn event_files_in_directory_are_loaded_as_bodies() {
        let dir = std::env::temp_dir().join("shikisha-auto-dir");
        std::fs::create_dir_all(&dir).unwrap();
        // Only "the processing body" goes in the file; no function...end wrapper is written
        std::fs::write(dir.join("_shared.lua"), "function greet(n) return 'hi ' .. n end").unwrap();
        std::fs::write(dir.join("on_done.lua"), "shikisha.log(greet(tab.name))").unwrap();
        std::fs::write(dir.join("on_question.lua"), "if screen:match('削除') then return nil end\nreturn '1\\r'").unwrap();

        let mut e = HookEngine::new().unwrap();
        let id = e.load_path(&dir).unwrap();
        e.set_base(id);

        e.fire("on_done", &ctx(1, ""), None);
        e.fire("on_question", &ctx(1, ""), Some("Do you want to proceed?"));
        e.fire("on_question", &ctx(1, ""), Some("ファイルを削除しますか"));
        let cmds = e.drain_commands();
        assert!(matches!(&cmds[0], Command::Log(m) if m == "hi tab1"), "the shared function can be used");
        assert!(matches!(&cmds[1], Command::SendKeys { keys, .. } if keys == "1\r"));
        assert_eq!(cmds.len(), 2, "the delete confirmation goes to a person, so nothing is sent");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A file named after a time is a hook like the others, found by its
    /// name; a tab's script runs it for that tab, a desk's for no tab
    #[test]
    fn files_named_after_a_time_are_hooks_the_clock_runs() {
        let dir = std::env::temp_dir().join(format!("shikisha-timed-{}", crate::random_hex(4)));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("at_weekdays_0900.lua"), "shikisha.log('morning for ' .. tab.index)").unwrap();
        std::fs::write(dir.join("every_30m.lua"), "shikisha.log('half hour')").unwrap();
        std::fs::write(dir.join("at_2500.lua"), "shikisha.log('never')").unwrap();

        let mut e = HookEngine::new().unwrap();
        let id = e.load_path(&dir).unwrap();
        e.set_tab(3, id);
        let desk = e.load_source("desk", "function every_2h(tab) shikisha.log('desk ' .. tab.index) end").unwrap();
        e.set_desk(desk);

        let timed = e.timed();
        let names: Vec<(&str, Vec<usize>)> = timed.iter().map(|t| (t.hook.as_str(), t.tabs.clone())).collect();
        assert!(names.contains(&("at_weekdays_0900", vec![3])), "{names:?}");
        assert!(names.contains(&("every_30m", vec![3])), "{names:?}");
        assert!(names.contains(&("every_2h", vec![])), "a desk's timed hook is for no tab: {names:?}");
        assert!(!names.iter().any(|(n, _)| *n == "at_2500"), "a time that is not one was taken for one");

        let morning = timed.iter().find(|t| t.hook == "at_weekdays_0900").unwrap();
        e.fire_timed(&morning.script, "at_weekdays_0900", Some(&ctx(3, "")));
        e.fire_timed("desk", "every_2h", None);
        let said: Vec<String> = e.drain_commands().into_iter().filter_map(|c| match c { Command::Log(m) => Some(m), _ => None }).collect();
        assert_eq!(said, ["morning for 3", "desk 0"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tab_script_wins_over_desk_and_base() {
        let mut e = HookEngine::new().unwrap();
        let base = e
            .load_source("base", r#"function on_done(t) shikisha.log("base") end
                                    function on_exit(t) shikisha.log("base-exit") end"#)
            .unwrap();
        let desk = e
            .load_source("desk", r#"function on_done(t) shikisha.log("desk") end"#)
            .unwrap();
        let tab = e
            .load_source("tab", r#"function on_done(t) shikisha.log("tab") end"#)
            .unwrap();
        e.set_base(base);
        e.set_desk(desk);
        e.set_tab(2, tab);

        // Tab 2 has a tab-specific script, so it wins
        e.fire("on_done", &ctx(2, ""), None);
        // Tab 1 has no tab-specific script, so the desk one is used
        e.fire("on_done", &ctx(1, ""), None);
        // If the tab-specific script has no on_exit, fall back to the base one
        e.fire("on_exit", &ctx(2, ""), None);

        let logs: Vec<String> = e
            .drain_commands()
            .into_iter()
            .filter_map(|c| match c {
                Command::Log(m) => Some(m),
                _ => None,
            })
            .collect();
        assert_eq!(logs, vec!["tab", "desk", "base-exit"]);
    }

    #[test]
    fn simultaneous_page_loads_keep_their_page_across_yields() {
        let mut e = HookEngine::new().unwrap();
        let script = e.load_source("pages", r#"
function on_load(page)
  shikisha.send_to_tab(page.id, "start:" .. page.url)
  shikisha.sleep(0)
  shikisha.send_to_tab(page.id, "awake:" .. page.url)
  local ready = shikisha.wait(page, "ready", 10000)
  assert(ready)
  shikisha.send_to_tab(page.id, "done:" .. page.url)
end
"#).unwrap();
        e.set_base(script);
        let mut mail = crate::mailbox::Mailbox::default();
        let mut surfaces = Vec::new();
        for index in 1..=3 {
            surfaces.push(crate::view::Surface::Browser {
                key: format!("page{index}"), name: format!("Page {index}"), dir: None, on: None,
            });
            // Both the local browser and the connected browser enter this
            // queue. Draining a batch must preserve every page report.
            mail.page_report(shikisha_shared::Ev::Ready {
                from: Some(format!("page{index}")),
                url: format!("https://example.com/{index}"),
                complete: index != 2,
            });
        }
        for (key, url, complete) in mail.take_loads() {
            e.fire_page("on_load", &crate::runtime::page_ctx(&surfaces, &key, url, complete).unwrap());
        }
        assert!(mail.take_loads().is_empty());
        assert_eq!(e.pending.len(), 3);
        e.tick_pending(&|_| None);
        assert_eq!(e.pending.len(), 3);
        // Finish out of order, with an unrelated hook between resumes.
        for index in [2, 1, 3] {
            e.fire_action("shikisha.log('other')", &ctx(9, ""));
            e.tick_pending(&|tab| (tab == index).then(|| "ready".to_string()));
        }
        assert!(e.pending.is_empty());
        let commands = e.drain_commands();
        let sent: Vec<_> = commands.iter().filter_map(|c| match c {
            Command::SendPrompt { target, text, origin } => Some((target, text, *origin)),
            Command::Log(m) if m == "other" => None,
            other => panic!("unexpected command: {other:?}"),
        }).collect();
        assert_eq!(sent.len(), 9, "{commands:?}");
        for (target, text, origin) in sent {
            assert!(matches!(target, TabRef::Name(name) if name == &format!("page{origin}")));
            assert!(text.ends_with(&format!("https://example.com/{origin}")), "{commands:?}");
        }
    }

    #[test]
    fn scripts_share_vars_but_not_hook_names() {
        let mut e = HookEngine::new().unwrap();
        let a = e
            .load_source(
                "a",
                r#"function on_done(t) shikisha.set_var("n", (shikisha.get_var("n") or 0) + 1) end"#,
            )
            .unwrap();
        let b = e
            .load_source(
                "b",
                r#"function on_done(t) shikisha.log("n=" .. tostring(shikisha.get_var("n"))) end"#,
            )
            .unwrap();
        e.set_tab(1, a);
        e.set_tab(2, b);
        e.fire("on_done", &ctx(1, ""), None);
        e.fire("on_done", &ctx(2, ""), None);
        let logs: Vec<String> = e
            .drain_commands()
            .into_iter()
            .filter_map(|c| match c {
                Command::Log(m) => Some(m),
                _ => None,
            })
            .collect();
        assert_eq!(logs, vec!["n=1"], "shared variables are shared across files too");
    }


    /// A file name containing a timestamp must be able to pass through without Lua ever having a clock.
    ///
    /// The sandbox has no os (deliberately left out), so Lua can't
    /// construct a date/time itself. The shell is the one with a clock, so
    /// the shell generates the name and Lua reads it back out of its output.
    ///
    /// The name read this way can be used from other scripts too, via set_var
    #[test]
    fn a_name_made_by_the_shell_can_be_carried_into_the_prompt() {
        let mut e = HookEngine::new().unwrap();
        let fetch = e
            .load_source(
                "fetch",
                r#"
function on_done(t)
  local path = t.output:match("SAVED (%S+%.html)")
  if not path then shikisha.log("保存先が読み取れません") return end
  shikisha.set_var("lp_path", path)
  shikisha.draft_to_tab("ai", path .. " を読んでください。\n\n")
end"#,
            )
            .unwrap();
        // The same name must be referenceable from a different file too
        let other = e
            .load_source(
                "other",
                r#"function on_done(t) shikisha.log("覚えている: " .. tostring(shikisha.get_var("lp_path"))) end"#,
            )
            .unwrap();
        e.set_tab(1, fetch);
        e.set_tab(2, other);

        // The actual shape the shell outputs (the typed line itself isn't part of the extracted text)
        let shell_output = "\r\nSAVED tmp/LP20260806154212.html\r\nD:\\Test>";
        e.fire("on_done", &ctx(1, shell_output), None);
        e.fire("on_done", &ctx(2, ""), None);

        let cmds = e.drain_commands();
        let drafted: Vec<&String> = cmds
            .iter()
            .filter_map(|c| match c {
                Command::DraftPrompt { text, .. } => Some(text),
                _ => None,
            })
            .collect();
        assert_eq!(drafted.len(), 1, "exactly one draft should come out: {cmds:?}");
        assert!(
            drafted[0].starts_with("tmp/LP20260806154212.html を読んでください。"),
            "the name was not passed: {:?}",
            drafted[0]
        );
        assert!(
            drafted[0].ends_with("\n\n"),
            "there is no empty line for a person to add to: {:?}",
            drafted[0]
        );

        let logs: Vec<&String> = cmds
            .iter()
            .filter_map(|c| match c {
                Command::Log(m) => Some(m),
                _ => None,
            })
            .collect();
        assert_eq!(
            logs,
            vec!["覚えている: tmp/LP20260806154212.html"],
            "the name was not passed to the other file"
        );
    }


    /// Lua must be able to actually drive a real page.
    ///
    ///   cargo test lua_drives_a_real_page -- --ignored --nocapture
    ///
    /// Testing just the intermediate layers can't tell you it's actually
    /// "wired up", so this runs the whole path from a Lua string to a real page
    #[test]
    #[ignore]
    fn lua_drives_a_real_page() {
        const PAGE: &str = r#"<!doctype html><meta charset=utf-8><body>
<input id=q value="">
<button id=go onclick="document.getElementById('out').textContent='押された:'+document.getElementById('q').value">送信</button>
<div id=out></div>
<table><tr><td>氏名</td><td id=name>山田</td></tr></table>"#;

        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let port = server.server_addr().to_ip().unwrap().port();
        std::thread::spawn(move || {
            for req in server.incoming_requests() {
                let _ = req.respond(
                    tiny_http::Response::from_string(PAGE).with_header(
                        tiny_http::Header::from_bytes(
                            &b"Content-Type"[..],
                            &b"text/html; charset=utf-8"[..],
                        )
                        .unwrap(),
                    ),
                );
            }
        });

        let mut e = HookEngine::new().unwrap();
        let src = format!(
            r##"
function on_done(t)
  shikisha.browser_open("br", "http://127.0.0.1:{port}/")

  -- 見つかる / 画面外でない / 無い を区別できること
  shikisha.log("find=" .. shikisha.browser_find("br", "#q"))
  shikisha.log("none=" .. shikisha.browser_find("br", "#nope", nil))

  -- XPath: CSSでは書けない探し方
  shikisha.log("xpath=" .. tostring(
    shikisha.browser_text("br", {{ xpath = "//td[text()='氏名']/following-sibling::td" }})))

  -- AIの答えを欄に入れて送る。引用符を含む値でも壊れない
  shikisha.browser_fill("br", "#q", [[それは"良い"案です']])
  shikisha.browser_click("br", "#go")
  shikisha.log("out=" .. tostring(shikisha.browser_text("br", "#out")))

  -- 見つからないときの方針を呼び出しごとに選べること
  local ok, err = pcall(function() shikisha.browser_click("br", "#nope") end)
  shikisha.log("raise=" .. tostring(ok))
  shikisha.log("continue=" .. shikisha.browser_click("br", "#nope", {{ on_missing = "continue" }}))

  shikisha.log("html=" .. tostring(#shikisha.browser_html("br") > 100))
  shikisha.browser_close("br")
end"##
        );
        let a = e.load_source("a", &src).unwrap();
        e.set_tab(1, a);
        e.fire("on_done", &ctx(1, ""), None);

        let logs: Vec<String> = e
            .drain_commands()
            .into_iter()
            .filter_map(|c| match c {
                Command::Log(m) => Some(m),
                _ => None,
            })
            .collect();
        for l in &logs {
            println!("[lua] {l}");
        }
        assert!(logs.contains(&"find=visible".to_string()), "{logs:?}");
        assert!(logs.contains(&"none=not_found".to_string()), "{logs:?}");
        assert!(logs.contains(&"xpath=山田".to_string()), "XPath is not working: {logs:?}");
        assert!(
            logs.contains(&"out=押された:それは\"良い\"案です'".to_string()),
            "the value is garbled, or it could not press: {logs:?}"
        );
        assert!(logs.contains(&"raise=false".to_string()), "it does not stop by default: {logs:?}");
        assert!(
            logs.contains(&"continue=not_found".to_string()),
            "on_missing=continue did not carry on: {logs:?}"
        );
        assert!(logs.contains(&"html=true".to_string()), "{logs:?}");
    }

    #[test]
    fn sandbox_has_no_io_os() {
        let e = HookEngine::from_source("x = 1");
        assert!(e.is_ok());
        let e = e.unwrap();
        let io_val: Value = e.lua.globals().get("io").unwrap();
        let os_val: Value = e.lua.globals().get("os").unwrap();
        assert!(matches!(io_val, Value::Nil), "io should be disabled");
        assert!(matches!(os_val, Value::Nil), "os should be disabled");
    }
}

#[cfg(test)]
mod ending_tests {
    use super::*;
    use crate::detect::TabState;

    fn ctx(state: TabState) -> TabCtx {
        TabCtx {
            index: 1,
            name: "tab1".into(),
            id: Some("id1".into()),
            state: state.label().into(),
            profile: "test".into(),
            is_model: false,
            output: String::new(),
            chain_depth: 0,
            locked: false,
            reply: None,
        }
    }

    /// What the script did, read back the way every other hook test reads it:
    /// through the commands it asked for
    fn said(e: &mut HookEngine) -> Vec<String> {
        e.drain_commands()
            .into_iter()
            .filter_map(|c| match c {
                Command::SendPrompt { text, .. } => Some(text),
                _ => None,
            })
            .collect()
    }

    /// Each ending has its own name, and everything else answers the general
    /// one -- a caller that asks about a turn still running gets `on_done`
    /// rather than nothing, because firing the general hook is a smaller
    /// mistake than firing none
    #[test]
    fn each_ending_names_its_own_hook() {
        assert_eq!(ending_hook(TabState::Done), "on_done");
        assert_eq!(ending_hook(TabState::Failed), "on_failed");
        assert_eq!(ending_hook(TabState::Limit), "on_limit");
        assert_eq!(ending_hook(TabState::Background), "on_background");
        for s in [TabState::Busy, TabState::Wait, TabState::Question, TabState::Exited] {
            assert_eq!(ending_hook(s), "on_done", "where {} is received", s.label());
        }
        // Every name it can answer has to be a hook a script may define, or it
        // would resolve to nothing for the rest of time
        for s in [TabState::Done, TabState::Failed, TabState::Limit, TabState::Background] {
            assert!(HOOK_NAMES.contains(&ending_hook(s)), "nothing is registered to receive {}", s.label());
        }
    }

    /// A script that only knows `on_done` keeps seeing every ending. This is
    /// the promise that lets the three new hooks be added without rewriting
    /// anybody's automation
    #[test]
    fn a_script_with_only_on_done_still_sees_a_failure() {
        let mut e = HookEngine::from_source(
            r#"
            function on_done(tab) shikisha.send_to_tab(1, "done:" .. tab.state) end
            "#,
        )
        .unwrap();
        for s in [TabState::Failed, TabState::Limit, TabState::Background, TabState::Done] {
            e.fire_ending(s, &ctx(s));
        }
        assert_eq!(
            said(&mut e),
            ["done:FAILED", "done:LIMIT", "done:BACKGROUND", "done:DONE"],
            "a script that only defines on_done misses some ways of ending"
        );
    }

    /// And once it does say what a failure should do, the failure goes there
    /// INSTEAD -- never to both, which for a hook that notifies a phone would
    /// be two buzzes for one finished turn
    #[test]
    fn a_named_ending_takes_over_from_on_done_rather_than_joining_it() {
        let mut e = HookEngine::from_source(
            r#"
            function on_done(tab) shikisha.send_to_tab(1, "done") end
            function on_failed(tab) shikisha.send_to_tab(1, "failed") end
            "#,
        )
        .unwrap();
        e.fire_ending(TabState::Failed, &ctx(TabState::Failed));
        e.fire_ending(TabState::Done, &ctx(TabState::Done));
        // The limit has no function of its own, so it falls back
        e.fire_ending(TabState::Limit, &ctx(TabState::Limit));
        assert_eq!(
            said(&mut e),
            ["failed", "done", "done"],
            "a named way of ending fires twice, along with on_done"
        );
    }
}

#[cfg(test)]
mod live_sftp {
    //! The file commands against a real SFTP server, not the in-process probe:
    //! OpenSSH's own sftp-server, which is what a person's server runs.
    //!
    //! Ignored unless asked for, because it needs a server somebody has started
    //! -- `tools/debug/sftp-server.wsl.sh` starts one, with nothing installed.
    //! `SHIKISHA_LIVE_SFTP` names it and the rest say who signs in and where:
    //!
    //! ```text
    //! SHIKISHA_LIVE_SFTP=127.0.0.1:2222
    //! SHIKISHA_LIVE_SFTP_USER=me
    //! SHIKISHA_LIVE_SFTP_KEY=C:/path/to/private_key
    //! SHIKISHA_LIVE_SFTP_ROOT=/home/me/serve
    //! SHIKISHA_LIVE_SFTP_FINGERPRINT=SHA256:...
    //! cargo test -p shikisha-core live_sftp -- --ignored --test-threads=1
    //! ```
    //!
    //! The root is expected to hold `site/notes.txt` (the three lines "one",
    //! "two", "three"), `site/assets/img/hero.png` holding `hero-on-the-server`,
    //! and `outside/secret.txt`. Known servers are written to a folder of this
    //! run's own, as every test build does, so nothing here is remembered by the
    //! app a person uses -- and so each run meets the server as new, and trusts
    //! it the way a person does: by answering the question with the
    //! fingerprint it was given.
    use super::*;
    use crate::ssh::{FileAnswer, FileJob, Spec};
    use crate::transfer::Fences;
    use serde_json::json;
    use std::collections::HashMap;
    use std::path::PathBuf;

    struct Live {
        spec: Spec,
        root: String,
    }

    fn live() -> Option<Live> {
        let at = std::env::var("SHIKISHA_LIVE_SFTP").ok()?;
        let (host, port) = at.rsplit_once(':')?;
        Some(Live {
            spec: Spec {
                host: host.into(),
                port: port.parse().ok()?,
                user: std::env::var("SHIKISHA_LIVE_SFTP_USER").ok()?,
                key: std::env::var("SHIKISHA_LIVE_SFTP_KEY").ok(),
                ..Default::default()
            },
            root: std::env::var("SHIKISHA_LIVE_SFTP_ROOT").ok()?,
        })
        .inspect(|l| {
            // Met once, to be asked about; then trusted by the fingerprint
            // the server's own key file gave, and nothing that answered since
            let Ok(fingerprint) = std::env::var("SHIKISHA_LIVE_SFTP_FINGERPRINT") else { return };
            let _ = crate::ssh::files(&l.spec, FileJob::Stat { path: ".".into() }, 10_000);
            let _ = crate::ssh::answer_key_change(&l.spec.machine(), fingerprint.trim(), true);
        })
    }

    /// The folder on the server a tab is given
    fn site(l: &Live) -> String {
        format!("{}/site", l.root.trim_end_matches('/'))
    }

    fn caps() -> Caps {
        std::rc::Rc::new(crate::caps::Capabilities::new(
            Default::default(),
            PathBuf::from("."),
            HashMap::new(),
            HashMap::new(),
            Default::default(),
        ))
    }

    /// A folder on this machine of this run's own
    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("shikisha-live-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn slashed(p: &std::path::Path) -> String {
        p.display().to_string().replace('\\', "/")
    }

    /// `transfer`'s own door, with nothing in between: what a job means against
    /// a server that will do whatever it is asked
    #[test]
    #[ignore = "needs an SFTP server (SHIKISHA_LIVE_SFTP)"]
    fn a_real_server_is_listed_read_written_and_fenced() {
        let Some(l) = live() else { return };
        let at = crate::elsewhere::Elsewhere::Ssh(l.spec.clone());
        let here = scratch("door");
        let fences = Fences { here: Some(here.clone()), there: site(&l) };
        let caps = caps();
        let run = |job| {
            crate::transfer::run(&at, job, &fences, &caps, crate::grants::Subject::Human, 30_000)
        };

        match run(FileJob::List { path: String::new() }).expect("the site folder lists") {
            FileAnswer::Listing(rows) => {
                assert!(rows.iter().any(|e| e.name == "notes.txt" && !e.dir), "{rows:?}");
                assert!(rows.iter().any(|e| e.name == "assets" && e.dir), "{rows:?}");
            }
            other => panic!("a listing came back as {other:?}"),
        }
        match run(FileJob::Read { path: "notes.txt".into() }).expect("a file reads") {
            FileAnswer::Bytes(b) => assert_eq!(b, b"one\ntwo\nthree\n"),
            other => panic!("a read came back as {other:?}"),
        }
        // Several over one session, each in its place: a file, one not there,
        // a folder, and one over the size asked for
        let asked: Vec<String> = ["notes.txt", "not-there.txt", "assets", "notes.txt"].map(String::from).to_vec();
        match run(FileJob::ReadAll { paths: asked.clone(), most: 64 }).expect("several read") {
            FileAnswer::Several(read) => {
                assert_eq!(read.len(), 4);
                assert_eq!(read[0].as_deref(), Some(&b"one\ntwo\nthree\n"[..]));
                assert_eq!(read[1], None, "not there is nothing, not a fault");
                assert_eq!(read[2], None, "a folder is not read");
            }
            other => panic!("several came back as {other:?}"),
        }
        match run(FileJob::ReadAll { paths: asked, most: 4 }).expect("several read") {
            FileAnswer::Several(read) => assert!(read.iter().all(Option::is_none), "over the size is left unread: {read:?}"),
            other => panic!("{other:?}"),
        }
        // Thirty at once, the same file each time: all of them answer, in order
        let many: Vec<String> = (0..30).map(|_| "notes.txt".to_string()).collect();
        match run(FileJob::ReadAll { paths: many, most: 1 << 20 }).expect("many read") {
            FileAnswer::Several(read) => {
                assert_eq!(read.len(), 30);
                assert!(read.iter().all(|b| b.as_deref() == Some(&b"one\ntwo\nthree\n"[..])));
            }
            other => panic!("{other:?}"),
        }
        assert!(
            run(FileJob::ReadAll { paths: vec!["notes.txt".into(), "../outside/secret.txt".into()], most: 64 }).is_err(),
            "one outside the folder refuses the lot"
        );

        // Out and back again, byte for byte
        std::fs::write(here.join("round.txt"), "there and back").unwrap();
        run(FileJob::Put { from: here.join("round.txt"), to: "round.txt".into(), overwrite: true })
            .expect("a file goes out");
        match run(FileJob::Read { path: "round.txt".into() }).expect("and reads back") {
            FileAnswer::Bytes(b) => assert_eq!(b, b"there and back"),
            other => panic!("{other:?}"),
        }
        // A shorter file sent over a longer one is the shorter file -- not the
        // shorter file with the longer one's tail still hanging off the end
        std::fs::write(here.join("round.txt"), "short").unwrap();
        run(FileJob::Put { from: here.join("round.txt"), to: "round.txt".into(), overwrite: true })
            .expect("a shorter file goes over it");
        match run(FileJob::Read { path: "round.txt".into() }).expect("and reads back") {
            FileAnswer::Bytes(b) => assert_eq!(
                String::from_utf8_lossy(&b),
                "short",
                "the old file's tail was left behind"
            ),
            other => panic!("{other:?}"),
        }

        // Brought back over a file that is already here: refused unless asked
        std::fs::write(here.join("notes.txt"), "mine").unwrap();
        let refused = run(FileJob::Get {
            from: "notes.txt".into(),
            to: here.join("notes.txt"),
            overwrite: false,
        });
        assert!(refused.is_err(), "a file here was replaced without being asked");
        assert_eq!(std::fs::read_to_string(here.join("notes.txt")).unwrap(), "mine");
        run(FileJob::Get { from: "notes.txt".into(), to: here.join("notes.txt"), overwrite: true })
            .expect("asked, it is replaced");
        assert_eq!(std::fs::read_to_string(here.join("notes.txt")).unwrap(), "one\ntwo\nthree\n");

        // The fence, in front of a server that would hand the file straight over
        for path in [
            "../outside/secret.txt".to_string(),
            format!("{}/outside/secret.txt", l.root.trim_end_matches('/')),
        ] {
            let out = run(FileJob::Read { path: path.clone() });
            assert!(out.is_err(), "{path} was read from outside the tab's folder");
        }
        let _ = run(FileJob::Remove { path: "round.txt".into() });
    }

    fn engine_at(l: &Live, here: &std::path::Path) -> HookEngine {
        let e = HookEngine::new().unwrap();
        e.set_places(vec![TabPlace {
            key: TabKey { id: Some("deploy".into()) },
            dir: here.to_path_buf(),
            remote: Some(crate::elsewhere::Elsewhere::Ssh(l.spec.clone())),
            remote_dir: site(l),
            host: None,
            protect: Vec::new(),
            git: Default::default(),
        }]);
        e
    }

    /// Through Lua, told a tab by name: the tab resolves to the server and the
    /// fence, and what comes back is what the file holds
    #[test]
    #[ignore = "needs an SFTP server (SHIKISHA_LIVE_SFTP)"]
    fn a_script_reads_lists_and_is_fenced_on_a_real_server() {
        let Some(l) = live() else { return };
        let e = engine_at(&l, &scratch("lua"));
        let read = e
            .call_primitive("sftp_read", &[json!("deploy"), json!("notes.txt")])
            .expect("sftp_read");
        assert_eq!(read, json!("one\ntwo\nthree\n"));
        let rows = e
            .call_primitive("sftp_ls", &[json!("deploy"), json!("")])
            .expect("sftp_ls");
        assert!(
            rows.as_array().unwrap().iter().any(|r| r["name"] == "notes.txt"),
            "{rows}"
        );
        let out = e.call_primitive("sftp_read", &[json!("deploy"), json!("../outside/secret.txt")]);
        assert!(out.is_err(), "a script read outside its tab's folder: {out:?}");
    }

    /// The panel's folder button: the template, fired the way the panel fires
    /// it and driven the way the main loop drives it
    fn run_template(e: &mut HookEngine, job: serde_json::Value) -> Vec<Command> {
        let began = Instant::now();
        e.fire_template(FOLDER_MOVE_LUA, &crate::runtime::panel_ctx(1, "deploy"), &job);
        // Handed over rather than done: the loop is back before the far end has
        // said anything, which is the whole point of the command stopping
        assert!(
            !e.pending.is_empty(),
            "the template ran to its end without stopping for the network"
        );
        assert!(
            began.elapsed() < Duration::from_millis(500),
            "firing it waited for the transfer: {:?}",
            began.elapsed()
        );
        let mut said = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(90);
        while !e.pending.is_empty() && Instant::now() < deadline {
            e.tick_pending(&|_| None);
            said.extend(e.drain_commands());
            std::thread::sleep(Duration::from_millis(10));
        }
        said.extend(e.drain_commands());
        assert!(e.pending.is_empty(), "the template did not finish in time");
        said
    }

    /// Finished cleanly, by the template's own account: the last report has no
    /// amount and no word, and nothing was logged as a fault on the way
    fn finished(said: &[Command]) -> std::result::Result<(), String> {
        let faults: Vec<&String> = said
            .iter()
            .filter_map(|c| match c {
                Command::Log(m) => Some(m),
                _ => None,
            })
            .collect();
        if !faults.is_empty() {
            return Err(format!("{faults:?}"));
        }
        match said.iter().rev().find_map(|c| match c {
            Command::SetProgress { value: None, label, .. } => Some(label.clone()),
            _ => None,
        }) {
            Some(label) if label.is_empty() => Ok(()),
            Some(why) => Err(why),
            None => Err("it never said it had finished".into()),
        }
    }

    #[test]
    #[ignore = "needs an SFTP server (SHIKISHA_LIVE_SFTP)"]
    fn a_folder_goes_out_and_comes_back_through_the_panels_template() {
        let Some(l) = live() else { return };
        let here = scratch("folder");
        std::fs::create_dir_all(here.join("dist/a/b")).unwrap();
        std::fs::write(here.join("dist/top.txt"), "top").unwrap();
        std::fs::write(here.join("dist/a/b/deep.txt"), "deep").unwrap();
        // More than a batch of them, over two levels: they go a batch to a
        // connection, and every one arrives
        for i in 0..150 {
            let sub = if i % 2 == 0 { "dist/many" } else { "dist/many/inner" };
            std::fs::create_dir_all(here.join(sub)).unwrap();
            std::fs::write(here.join(format!("{sub}/f{i}.txt")), format!("file {i}")).unwrap();
        }
        let mut e = engine_at(&l, &here);
        let out = json!({
            "tab": "deploy", "send": true,
            "here": slashed(&here), "there": site(&l),
            "names": ["dist"], "overwrite": true,
        });

        // Out: a tree the server has never seen, folders and all
        let said = run_template(&mut e, out.clone());
        finished(&said).expect("sending the folder");
        assert!(
            said.iter().any(|c| matches!(c, Command::SetProgress { value: Some(_), .. })),
            "nothing was reported on the way"
        );
        for (path, holds) in [("dist/top.txt", "top"), ("dist/a/b/deep.txt", "deep")] {
            let got = e.call_primitive("sftp_read", &[json!("deploy"), json!(path)]).unwrap();
            assert_eq!(got, json!(holds), "{path} did not arrive as it left");
        }
        for i in [0, 63, 64, 65, 127, 128, 149] {
            let sub = if i % 2 == 0 { "dist/many" } else { "dist/many/inner" };
            let path = format!("{sub}/f{i}.txt");
            let got = e.call_primitive("sftp_read", &[json!("deploy"), json!(path)]).unwrap();
            assert_eq!(got, json!(format!("file {i}")), "{path} did not arrive as it left");
        }

        // The same folder a second time. Its folders are already there, which is
        // the ordinary case rather than a fault
        finished(&run_template(&mut e, out)).expect("sending the same folder again");

        // A name ticked that is gone by the time it is sent is said, not
        // passed over while the rest go
        let gone = run_template(&mut e, json!({
            "tab": "deploy", "send": true,
            "here": slashed(&here), "there": site(&l),
            "names": ["dist", "no-such-thing.txt"], "overwrite": true,
        }));
        let why = finished(&gone).expect_err("a missing name was passed over");
        assert!(why.contains("no-such-thing.txt"), "{why}");

        // Ticked as files, and one is a folder by the time it is sent: not
        // walked into without the question a folder gets
        let became = run_template(&mut e, json!({
            "tab": "deploy", "send": true,
            "here": slashed(&here), "there": site(&l),
            "names": ["dist"], "overwrite": true, "files_only": true,
        }));
        let why = finished(&became).expect_err("a folder ticked as a file was walked into");
        assert!(why.starts_with("dist: "), "{why}");

        // Back: a folder from the server, landing in folders made on the way in
        let said = run_template(&mut e, json!({
            "tab": "deploy", "send": false,
            "here": slashed(&here), "there": site(&l),
            "names": ["assets"], "overwrite": true,
        }));
        finished(&said).expect("bringing the folder back");
        assert_eq!(
            std::fs::read_to_string(here.join("assets/img/hero.png")).unwrap(),
            "hero-on-the-server"
        );
    }

    /// The panel's Compare: both copies read where they are, and the answer is
    /// the difference between them, the server's lines marked `-`
    #[test]
    #[ignore = "needs an SFTP server (SHIKISHA_LIVE_SFTP)"]
    fn the_panel_compares_a_file_here_with_the_one_on_a_real_server() {
        let Some(l) = live() else { return };
        let here = scratch("diff");
        std::fs::write(here.join("notes.txt"), "one\nTWO\nthree\n").unwrap();
        let surfaces = vec![crate::view::Surface::Sftp {
            key: "deploy".into(),
            name: "deploy".into(),
            dir: Some(here.clone()),
            at: Some(crate::elsewhere::Elsewhere::Ssh(l.spec.clone())),
            on: None,
            remote_dir: site(&l),
        }];
        let (tx, rx) = std::sync::mpsc::channel();
        let now = crate::runtime::sftp_answer(
            "deploy",
            "diff",
            &json!({
                "name": "notes.txt",
                "here": slashed(&here.join("notes.txt")),
                "there": format!("{}/notes.txt", site(&l)),
            }),
            &surfaces,
            &caps(),
            &tx,
        );
        assert!(now.is_none(), "it answered before the server had been read: {now:?}");
        let said: serde_json::Value = serde_json::from_str(
            &rx.recv_timeout(Duration::from_secs(30)).expect("an answer from the server"),
        )
        .unwrap();
        assert_eq!(said["ok"], json!(true), "{said}");
        let text = said["text"].as_str().unwrap_or_default();
        assert!(text.contains("-two"), "the server's line is not there: {text}");
        assert!(text.contains("+TWO"), "this machine's line is not there: {text}");
    }
}
