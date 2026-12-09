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
//!
//! The temporary folder may be the whole machine's (`/tmp`), where anybody
//! can make a folder of any name first. So each process's has a name nobody
//! can guess, is made only if nothing has that name yet (never one that is
//! there already), and on Unix can be opened by its owner alone; and the
//! folders taken away are only this account's, never through a link.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// How each process's folder, in the real temporary folder, begins
const PREFIX: &str = "shikisha-tests-";

/// How long a folder left by a process that did not get to exit stays
const LEFT_KEPT: Duration = Duration::from_secs(24 * 60 * 60);

static MINE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// Whether `meta` is a folder of this account's own, not a link to one
fn ours(meta: &std::fs::Metadata, me: &std::fs::Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        if meta.uid() != me.uid() {
            return false;
        }
    }
    let _ = me;
    meta.file_type().is_dir()
}

/// The processes' folders in `temp` (`PREFIX`...) of this account, not
/// written to for [`LEFT_KEPT`] before `now`, taken away. `me` is a
/// folder this process made, to tell whose a folder is. How many
fn tidy(temp: &Path, me: &std::fs::Metadata, now: SystemTime) -> usize {
    let Ok(entries) = std::fs::read_dir(temp) else { return 0 };
    entries
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(PREFIX))
        .filter(|e| {
            std::fs::symlink_metadata(e.path()).is_ok_and(|m| {
                ours(&m, me) && m.modified().ok().and_then(|at| now.duration_since(at).ok()).is_some_and(|age| age > LEFT_KEPT)
            })
        })
        .filter(|e| std::fs::remove_dir_all(e.path()).is_ok())
        .count()
}

/// A name nobody can guess: what the system's random hashing makes of this
/// process and this moment
fn unguessable() -> String {
    use std::hash::{BuildHasher as _, Hasher as _};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u32(std::process::id());
    h.write_u128(SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
    format!("{:016x}", h.finish())
}

/// Made new, here and now, and nobody else's: never a folder that was there
fn make_own(path: &Path) -> std::io::Result<()> {
    let mut b = std::fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt as _;
        b.mode(0o700);
    }
    b.create(path)
}

extern "C" fn begin() {
    let temp = std::env::temp_dir();
    let Some(mine) = (0..8)
        .map(|_| temp.join(format!("{PREFIX}{}-{}", std::process::id(), unguessable())))
        .find(|p| make_own(p).is_ok())
    else {
        return;
    };
    if let Ok(me) = std::fs::symlink_metadata(&mine) {
        tidy(&temp, &me, SystemTime::now());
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
    let name = mine.file_name().unwrap().to_string_lossy().into_owned();
    let rest = name.strip_prefix(PREFIX).expect("named as the processes' folders are");
    let (pid, random) = rest.split_once('-').unwrap();
    assert_eq!(pid, std::process::id().to_string());
    assert_eq!(random.len(), 16, "a name that can be guessed");
    assert!(make_own(mine).is_err(), "a folder that is there already was taken as one's own");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        assert_eq!(std::fs::metadata(mine).unwrap().permissions().mode() & 0o777, 0o700);
    }
}

#[test]
fn a_folder_left_by_a_process_that_did_not_exit_goes_after_a_day() {
    let root = std::env::temp_dir().join("left");
    for name in ["shikisha-tests-12-a", "shikisha-tests-34-b", "somebody-else"] {
        std::fs::create_dir_all(root.join(name).join("inside")).unwrap();
    }
    std::fs::write(root.join("shikisha-tests-56-c"), "a file, not a folder").unwrap();
    let me = std::fs::symlink_metadata(MINE.get().unwrap()).unwrap();
    assert_eq!(tidy(&root, &me, SystemTime::now()), 0, "a process's folder went while it may still be running");
    assert_eq!(tidy(&root, &me, SystemTime::now() + LEFT_KEPT + Duration::from_secs(60)), 2);
    let mut left: Vec<String> = std::fs::read_dir(&root).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    left.sort();
    assert_eq!(left, ["shikisha-tests-56-c", "somebody-else"]);
}
