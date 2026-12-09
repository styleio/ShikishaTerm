//! What the bridge does on another machine when this PC asks, by name.
//!
//! The bridge (`shikisha-bridge`, see `farlink`) runs on a server or a MicroVM
//! a person agreed to put it on. It does two jobs: it carries the `shikisha`
//! command of the tabs there to this app, and it does small things on that
//! machine that would otherwise be one remote command after another -- reading
//! a conversation record, above all.
//!
//! **One table.** Each operation is one line in [`OPS`] and one function. The
//! functions are this crate's own, the same ones this PC uses on its own files,
//! so reading a record there and here is one piece of code and not two. Adding
//! an operation is a line and a function; nothing else has to learn its name.

use std::path::PathBuf;

use serde_json::{Value, json};

type Op = fn(&Value) -> Result<Value, String>;

/// Every operation, by the name this PC sends
pub const OPS: &[(&str, Op)] = &[
    ("ping", ping),
    ("read_page", read_page),
    ("read_after", read_after),
    ("record_standing", record_standing),
    ("turn_end", turn_end),
    ("read_work", read_work),
    ("put_key", put_key),
    ("drop_key", drop_key),
    ("vault_search", crate::vault::bridge_search),
    ("vault_where", crate::vault::bridge_where),
];

/// Carry out one operation
pub fn run(op: &str, params: &Value) -> Result<Value, String> {
    match OPS.iter().find(|(name, _)| *name == op) {
        Some((_, f)) => f(params),
        None => Err(format!("the bridge here has no operation called {op}; it may be an older version")),
    }
}

/// The folder the bridge keeps its things in on its machine. Set once, by the
/// bridge, when it starts
static HOME: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

pub fn set_home(dir: PathBuf) {
    let _ = HOME.set(dir);
}

pub fn home() -> Result<&'static PathBuf, String> {
    HOME.get().ok_or_else(|| "the bridge has no folder".to_string())
}

/// Where a tab's key is kept on the bridge's machine. Only a name this app
/// could have given a tab: nothing that climbs out of the folder
pub fn key_file(dir: &std::path::Path, tab: &str) -> Option<PathBuf> {
    let ok = !tab.is_empty() && tab.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)) && !tab.starts_with('.');
    ok.then(|| dir.join("keys").join(tab))
}

fn text<'a>(p: &'a Value, key: &str) -> Result<&'a str, String> {
    p.get(key).and_then(Value::as_str).ok_or_else(|| format!("missing {key}"))
}

fn ping(_: &Value) -> Result<Value, String> {
    Ok(json!({"version": env!("CARGO_PKG_VERSION"), "rev": crate::build_rev()}))
}

/// A page of a conversation record, found by the profile's pattern and the
/// conversation's id -- read here, with the reader this PC uses on its own
/// records. Null when the CLI has not written the record yet
fn read_page(p: &Value) -> Result<Value, String> {
    let glob = text(p, "glob")?;
    let id = text(p, "id")?;
    let before = p.get("before").and_then(Value::as_u64).unwrap_or(u64::MAX);
    let want = p.get("want").and_then(Value::as_u64).unwrap_or(6) as usize;
    let Some(path) = crate::sessionfind::locate(glob, id) else {
        return Ok(Value::Null);
    };
    let page = crate::reader::read_back(&path, before, want).map_err(|e| e.to_string())?;
    serde_json::to_value(page).map_err(|e| e.to_string())
}

/// Where a conversation record stands: how long it is, and whether the last
/// thing it marks is a turn begun or a turn ended (see `reader::Standing`).
/// Null when the CLI has not written the record yet
fn record_standing(p: &Value) -> Result<Value, String> {
    let glob = text(p, "glob")?;
    let id = text(p, "id")?;
    let Some(path) = crate::sessionfind::locate(glob, id) else {
        return Ok(Value::Null);
    };
    Ok(crate::reader::standing_of(&path).map_or(Value::Null, crate::reader::Standing::to_json))
}

/// How the turn that begins at byte `from` of a conversation record ended
/// (see `reader::turn_end_after`). Null while it has not, and when the CLI has
/// not written the record yet
fn turn_end(p: &Value) -> Result<Value, String> {
    let glob = text(p, "glob")?;
    let id = text(p, "id")?;
    let from = p.get("from").and_then(Value::as_u64).unwrap_or(0);
    let Some(path) = crate::sessionfind::locate(glob, id) else {
        return Ok(Value::Null);
    };
    Ok(crate::reader::turn_end_after(&path, from).map_or(Value::Null, crate::reader::TurnEnd::to_json))
}

/// A stretch of a conversation record read forwards from a place in it (see
/// `reader::read_after`). Null when the CLI has not written the record yet
fn read_after(p: &Value) -> Result<Value, String> {
    let glob = text(p, "glob")?;
    let id = text(p, "id")?;
    let from = p.get("from").and_then(Value::as_u64).unwrap_or(0);
    let want = p.get("want").and_then(Value::as_u64).unwrap_or(6) as usize;
    let Some(path) = crate::sessionfind::locate(glob, id) else {
        return Ok(Value::Null);
    };
    let q = p.get("q").and_then(Value::as_str).unwrap_or_default();
    let later = crate::reader::read_after(&path, from, want, q).map_err(|e| e.to_string())?;
    serde_json::to_value(later).map_err(|e| e.to_string())
}

/// One stretch of a conversation's work opened (see `reader::Record::work`).
/// Null when the CLI has not written the record
fn read_work(p: &Value) -> Result<Value, String> {
    let glob = text(p, "glob")?;
    let id = text(p, "id")?;
    let from = p.get("from").and_then(Value::as_u64).unwrap_or(0);
    let to = p.get("to").and_then(Value::as_u64).unwrap_or(from);
    let q = p.get("q").and_then(Value::as_str).unwrap_or_default();
    let Some(record) = crate::reader::Record::named(glob, id, None) else {
        return Ok(Value::Null);
    };
    match record.work(from, to, q) {
        None => Ok(Value::Null),
        Some(work) => serde_json::to_value(work.map_err(|e| e.to_string())?).map_err(|e| e.to_string()),
    }
}

/// A tab's key, for the `shikisha` command in that tab to show this app. In a
/// file only this account can read, and never on a command line
fn put_key(p: &Value) -> Result<Value, String> {
    let tab = text(p, "tab")?;
    let key = text(p, "key")?;
    let file = key_file(home()?, tab).ok_or_else(|| format!("{tab} is not a tab name"))?;
    write_private(&file, key)?;
    Ok(Value::Null)
}

fn drop_key(p: &Value) -> Result<Value, String> {
    let tab = text(p, "tab")?;
    if let Some(file) = key_file(home()?, tab) {
        let _ = std::fs::remove_file(file);
    }
    Ok(Value::Null)
}

/// How long a tab's key is kept after it was last given, when no app has
/// given it to this process since it started. A tab that is still there has
/// its key given again each time its app comes back, so only the keys of
/// tabs closed long ago are left this long
pub const KEY_KEPT: std::time::Duration = std::time::Duration::from_secs(7 * 24 * 60 * 60);

/// Take away the keys in `dir`'s `keys` folder that no app is using: none of
/// `given` (the keys' names given to this process while it ran) and not
/// written for [`KEY_KEPT`]. A key is written once for each tab and the
/// tab's closing tells nobody, so without this a folder holds the key of
/// every tab there ever was.
///
/// The keys of `given` are marked as written now first. A home kept on a
/// file server is one folder for the resident processes of several machines,
/// each knowing only the keys given to it: marked this way every hour by the
/// one that holds it, a key in use is never one another takes away. How many
/// were taken away
pub fn tidy_keys(dir: &std::path::Path, given: &std::collections::HashSet<String>, now: std::time::SystemTime) -> usize {
    for name in given {
        if let Some(file) = key_file(dir, name) {
            let _ = std::fs::File::options().write(true).open(file).and_then(|f| f.set_modified(now));
        }
    }
    let Ok(entries) = std::fs::read_dir(dir.join("keys")) else { return 0 };
    let mut gone = 0;
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if given.contains(&name) || key_file(dir, &name).is_none() {
            continue;
        }
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|at| now.duration_since(at).ok())
            .is_some_and(|age| age > KEY_KEPT);
        if old && e.file_type().is_ok_and(|t| t.is_file()) && std::fs::remove_file(e.path()).is_ok() {
            gone += 1;
        }
    }
    gone
}

/// Written so that only this account can read it, from the moment it exists
fn write_private(file: &std::path::Path, text: &str) -> Result<(), String> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
        }
    }
    #[cfg(unix)]
    {
        use std::io::Write as _;
        use std::os::unix::fs::OpenOptionsExt as _;
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(file)
            .map_err(|e| e.to_string())?;
        f.write_all(text.as_bytes()).map_err(|e| e.to_string())
    }
    #[cfg(not(unix))]
    {
        std::fs::write(file, text).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_file_stays_in_its_folder() {
        let d = std::path::Path::new("/home/u/.local/share/shikisha/bridge");
        assert_eq!(key_file(d, "coder"), Some(d.join("keys").join("coder")));
        for bad in ["", "../x", "a/b", ".hidden", "x y"] {
            assert_eq!(key_file(d, bad), None, "{bad}");
        }
    }

    #[test]
    fn the_keys_of_tabs_closed_long_ago_go_and_the_others_stay() {
        let dir = std::env::temp_dir().join("keys-tidy");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("keys")).unwrap();
        for name in ["closed-1", "open-2", "fresh-3"] {
            std::fs::write(dir.join("keys").join(name), "k").unwrap();
        }
        std::fs::write(dir.join("held.json"), "{}").unwrap();
        let given: std::collections::HashSet<String> = ["open-2".to_string()].into();
        let now = std::time::SystemTime::now();
        assert_eq!(tidy_keys(&dir, &given, now), 0, "a key written just now went");
        let later = now + KEY_KEPT + std::time::Duration::from_secs(60);
        assert_eq!(tidy_keys(&dir, &given, later), 2);
        let left: Vec<String> = std::fs::read_dir(dir.join("keys")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(left, ["open-2"], "the key of a tab its app gave went, or another stayed");
        assert!(dir.join("held.json").exists(), "something beside the keys went");
        assert_eq!(tidy_keys(&dir.join("nowhere"), &given, later), 0);
        // Another machine's resident process, sharing the folder, does not
        // know open-2: the hour's mark left by the one that does keeps it
        assert_eq!(tidy_keys(&dir, &std::collections::HashSet::new(), later), 0, "a key in use on another machine went");
        assert!(dir.join("keys").join("open-2").exists());
    }

    #[test]
    fn an_unknown_operation_says_the_bridge_may_be_old() {
        let e = run("teleport", &Value::Null).unwrap_err();
        assert!(e.contains("older version"));
        assert!(run("ping", &Value::Null).unwrap()["version"].is_string());
    }

    #[test]
    fn a_record_is_read_there_with_the_reader_used_here() {
        let dir = std::env::temp_dir().join(format!("farops-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("abc.jsonl");
        std::fs::write(
            &file,
            "{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":[{\"type\":\"text\",\"text\":\"hi\"}]}}\n\
             {\"type\":\"assistant\",\"message\":{\"role\":\"assistant\",\"content\":[{\"type\":\"text\",\"text\":\"hello\"}]}}\n",
        )
        .unwrap();
        let glob = format!("{}/{{id}}.jsonl", dir.display()).replace('\\', "/");
        let page = run("read_page", &json!({"glob": glob, "id": "abc", "want": 2})).unwrap();
        let here = serde_json::to_value(crate::reader::read_back(&file, u64::MAX, 2).unwrap()).unwrap();
        assert_eq!(page, here);
        assert_eq!(run("read_page", &json!({"glob": glob, "id": "nope"})).unwrap(), Value::Null);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Where a record stands, said there and understood here: the same length
    /// and the same last mark as reading it on this machine
    #[test]
    fn where_a_record_stands_is_said_there_as_it_is_read_here() {
        let dir = std::env::temp_dir().join(format!("farops-standing-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("abc.jsonl");
        std::fs::write(
            &file,
            "{\"timestamp\":\"2026-09-30T02:46:48.000Z\",\"type\":\"event_msg\",\"payload\":{\"type\":\"task_started\"}}\n\
             {\"timestamp\":\"2026-09-30T02:46:49.000Z\",\"type\":\"response_item\",\"payload\":{\"type\":\"message\",\"role\":\"user\",\"content\":[]}}\n",
        )
        .unwrap();
        let glob = format!("{}/{{id}}.jsonl", dir.display()).replace('\\', "/");
        let said = run("record_standing", &json!({"glob": glob, "id": "abc"})).unwrap();
        let there = crate::reader::Standing::from_json(&said).expect("a standing");
        let here = crate::reader::standing_of(&file).unwrap();
        assert_eq!(there, here);
        assert_eq!(there.mark.map(|m| m.0), Some(crate::reader::TurnMark::Working));
        assert_eq!(there.len, std::fs::metadata(&file).unwrap().len());
        assert_eq!(run("record_standing", &json!({"glob": glob, "id": "nope"})).unwrap(), Value::Null);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// How a turn ended is said there as it is read here, failure and all --
    /// that turn's own end, not the record's last
    #[test]
    fn how_a_turn_ended_is_said_there_as_it_is_read_here() {
        let dir = std::env::temp_dir().join(format!("farops-turn-end-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("abc.jsonl");
        let started = "{\"type\":\"event_msg\",\"payload\":{\"type\":\"task_started\"}}\n";
        let failed = "{\"type\":\"event_msg\",\"payload\":{\"type\":\"task_complete\",\"error\":{\"message\":\"at capacity\",\"codex_error_info\":\"server_overloaded\"}}}\n";
        let answered = "{\"type\":\"event_msg\",\"payload\":{\"type\":\"task_complete\",\"error\":null}}\n";
        std::fs::write(&file, format!("{started}{failed}{started}{answered}")).unwrap();
        let glob = format!("{}/{{id}}.jsonl", dir.display()).replace('\\', "/");
        let said = run("turn_end", &json!({"glob": glob, "id": "abc", "from": 0})).unwrap();
        let there = crate::reader::TurnEnd::from_json(&said).expect("an end");
        assert_eq!(Some(there.clone()), crate::reader::turn_end_after(&file, 0));
        assert_eq!((there.mark, there.at, there.error.as_deref()), (crate::reader::TurnMark::Failed, started.len() as u64, Some("at capacity")));
        let later = (started.len() + failed.len()) as u64;
        let said = run("turn_end", &json!({"glob": glob, "id": "abc", "from": later})).unwrap();
        assert_eq!(crate::reader::TurnEnd::from_json(&said).map(|e| e.mark), Some(crate::reader::TurnMark::Over));
        let len = std::fs::metadata(&file).unwrap().len();
        assert_eq!(run("turn_end", &json!({"glob": glob, "id": "abc", "from": len})).unwrap(), Value::Null, "not ended yet");
        assert_eq!(run("turn_end", &json!({"glob": glob, "id": "nope"})).unwrap(), Value::Null);
        let _ = std::fs::remove_dir_all(dir);
    }
}
