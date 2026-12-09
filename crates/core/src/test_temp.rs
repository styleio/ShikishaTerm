//! Each test process's temporary files in a folder of its own, taken away
//! when the process ends.
//!
//! The tests make their folders in the temporary folder and clear them
//! before they start, not after: a test that fails leaves what it made, to be
//! looked at. With the process's number in the names, nothing ever cleared
//! them again, and a few hundred were left behind at every run -- tens of
//! thousands of folders on a machine that runs the tests every day.
//!
//! So before the tests start, the process points the temporary folder (`TMP`
//! and `TEMP`, `TMPDIR` on Unix) at a folder of its own, which every
//! `std::env::temp_dir()` in it and every program it starts then use, and
//! takes that folder away as it exits. A process that never got to exit
//! (killed, or a crash) leaves its folder, and the next one to start takes
//! away those not written to for a day.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// The folder, in the real temporary folder, that the processes' own go in
const ROOT: &str = "shikisha-tests";

/// How long a folder left by a process that did not get to exit stays
const LEFT_KEPT: Duration = Duration::from_secs(24 * 60 * 60);

static MINE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// The folders in `root` not written to for [`LEFT_KEPT`] before `now`,
/// taken away. How many
fn tidy(root: &Path, now: SystemTime) -> usize {
    let Ok(entries) = std::fs::read_dir(root) else { return 0 };
    entries
        .flatten()
        .filter(|e| {
            e.metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|at| now.duration_since(at).ok())
                .is_some_and(|age| age > LEFT_KEPT)
        })
        .filter(|e| std::fs::remove_dir_all(e.path()).is_ok())
        .count()
}

extern "C" fn begin() {
    let root = std::env::temp_dir().join(ROOT);
    tidy(&root, SystemTime::now());
    let mine = root.join(std::process::id().to_string());
    if std::fs::create_dir_all(&mine).is_err() {
        return;
    }
    // SAFETY: before `main`, where nothing else runs to read the
    // environment while it is written
    unsafe {
        for name in ["TMP", "TEMP", "TMPDIR"] {
            std::env::set_var(name, &mine);
        }
    }
    let _ = MINE.set(mine);
    // SAFETY: `end` is a plain function that lives as long as the process
    unsafe {
        atexit(end);
    }
}

extern "C" fn end() {
    if let Some(mine) = MINE.get() {
        let _ = std::fs::remove_dir_all(mine);
    }
}

unsafe extern "C" {
    fn atexit(f: extern "C" fn()) -> i32;
}

/// Run by the system before `main`, as the C runtime runs its own setup
#[used]
#[cfg_attr(windows, unsafe(link_section = ".CRT$XCU"))]
#[cfg_attr(any(target_os = "linux", target_os = "android", target_os = "freebsd"), unsafe(link_section = ".init_array"))]
#[cfg_attr(target_os = "macos", unsafe(link_section = "__DATA,__mod_init_func"))]
static BEGIN: extern "C" fn() = begin;

#[test]
fn the_tests_write_their_temporary_files_in_a_folder_of_their_own() {
    let mine = MINE.get().expect("the folder was made before the tests started");
    assert_eq!(std::env::temp_dir(), *mine);
    assert_eq!(mine.file_name().unwrap().to_string_lossy(), std::process::id().to_string());
    assert_eq!(mine.parent().unwrap().file_name().unwrap(), ROOT);
}

#[test]
fn a_folder_left_by_a_process_that_did_not_exit_goes_after_a_day() {
    let root = std::env::temp_dir().join("left");
    for name in ["12", "34"] {
        std::fs::create_dir_all(root.join(name).join("inside")).unwrap();
    }
    assert_eq!(tidy(&root, SystemTime::now()), 0, "a process's folder went while it may still be running");
    assert_eq!(tidy(&root, SystemTime::now() + LEFT_KEPT + Duration::from_secs(60)), 2);
    assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
}
