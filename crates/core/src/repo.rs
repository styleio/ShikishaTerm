//! Where a tab is: the branch it sits on, and the ports it opened.
//!
//! Both are things you would otherwise have to go and look at. Someone with
//! six agents running has six answers to "which branch is that one on" and
//! "which of these is serving on 3000", and every one of them costs a tab
//! switch and a command. They are cheap to know and expensive to ask for,
//! which is exactly the sort of thing a window should just say.
//!
//! Nothing here runs `git`. The branch is a line in a file, and reading it
//! directly means a tab in a huge repository costs the same as a tab in a
//! small one -- and that a repository mid-rebase, with a lock held, answers
//! anyway.
//!
//! The ports come from the machine's own table of listeners, matched against
//! the tab's process and everything it started. That last part matters: what
//! opens the port is almost never the shell we launched, it is the dev server
//! three processes further down.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// What a tab can say about where it is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Place {
    pub branch: Option<String>,
    /// Ports this tab's processes are listening on, low to high
    pub ports: Vec<u16>,
    /// The program holding each of those ports, by port: what a person would
    /// recognise it by (`node.exe`, `python`), for the ports panel. A port
    /// whose holder could not be named is simply not in here
    pub programs: std::collections::BTreeMap<u16, String>,
    /// The host to open a port at, for a port not opened at `localhost`
    /// (`open_host`). A port not in here opens at `localhost`
    pub hosts: std::collections::BTreeMap<u16, String>,
    /// The ports among `ports` that were found by this tab's folder rather
    /// than below the tab (`Held::loose`)
    pub loose: std::collections::BTreeSet<u16>,
    /// By port, what the panel says the port is and where it opens it
    /// (`crate::portinfo`). A port missing here is said by number and program
    pub about: std::collections::BTreeMap<u16, crate::portinfo::About>,
    /// `owner/name` on GitHub, when that is where this folder pushes to
    pub repo: Option<String>,
    /// The folder shared by this checkout and every branch cut from it. Two
    /// tabs holding the same one are working on the same project, which is
    /// what the list draws as one family
    pub family: Option<PathBuf>,
    /// Whether this folder is one of those cut branches rather than the
    /// original checkout
    pub linked: bool,
    /// The pull request this branch is on, already written out. Filled in from
    /// elsewhere: it is the one thing here that has to be asked over a network
    pub pr: Option<String>,
    /// What that pull request's review and checks are doing, when it is
    /// open and there is something to say ([`crate::pr::News`])
    pub pr_news: Option<crate::pr::News>,
}

impl Place {
    /// Whether there is anything to say at all.
    pub fn known(&self) -> bool {
        self.branch.is_some() || self.pr.is_some() || !self.ports.is_empty()
    }
}

/// The branch a folder is on, or the commit if it is not on one.
///
/// Reads the same file git would read. A detached head has no branch to name,
/// so it says the commit instead -- shortened, because that is how people say
/// it to each other, and because the row is narrow
pub fn branch_of(cwd: &Path) -> Option<String> {
    let head = std::fs::read_to_string(git_dir(cwd)?.join("HEAD")).ok()?;
    let head = head.trim();
    match head.strip_prefix("ref: refs/heads/") {
        Some(name) if !name.is_empty() => Some(name.to_string()),
        _ => {
            let sha = head.trim();
            let looks_like_a_commit =
                sha.len() >= 7 && sha.chars().all(|c| c.is_ascii_hexdigit());
            looks_like_a_commit.then(|| sha[..7].to_string())
        }
    }
}

/// Where this folder pushes to, as `owner/name`, when that is GitHub.
///
/// Only GitHub, because the only thing this is for is asking GitHub about a
/// pull request. A repository that lives somewhere else is not a failure and
/// gets no line, which is the same answer as a folder that is not a
/// repository at all
pub fn origin_of(cwd: &Path) -> Option<String> {
    github_path(&remote_url_of(cwd)?)
}

/// Where this folder's repository pushes to, exactly as git has it written.
///
/// The whole URL rather than a GitHub name, because this is also what says
/// whether two folders on two machines are the same project — and plenty of
/// projects are not on GitHub. Whoever shows or stores it takes the
/// credentials off first (see `folders::scrub`): git keeps them in the URL when
/// it is told to, and this file is read by things that write elsewhere.
pub fn remote_url_of(cwd: &Path) -> Option<String> {
    // The shared folder, not this checkout's own: a worktree's git folder holds
    // its HEAD and little else, and `config` is one of the things it does not
    // have. Reading it there found nothing, so every worktree tab was missing
    // the one line that says which repository it belongs to
    let text = std::fs::read_to_string(family_of(cwd)?.join("config")).ok()?;
    // The url under [remote "origin"], and nothing under any other section
    let mut inside = false;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            inside = t.replace(char::is_whitespace, "") == "[remote\"origin\"]";
            continue;
        }
        if !inside {
            continue;
        }
        if let Some(url) = t.strip_prefix("url")
            && let Some(v) = url.split_once('=') {
                return Some(v.1.trim().to_string());
            }
    }
    None
}

/// `owner/name` out of any of the ways a GitHub remote is written.
///
/// Read as an address, not matched against a list of beginnings: who signs
/// in (`https://name@github.com/…`, which is what this program's own clone on
/// a server writes; `org-123@github.com:…`), the port, the case of the host
/// and GitHub's second SSH door (`ssh.github.com`, port 443) are all ways of
/// writing the same repository. The host itself has to be GitHub's: a name
/// that merely starts or ends like it is somebody else
pub fn github_path(url: &str) -> Option<String> {
    let url = url.trim();
    let is_github = |host: &str| {
        let host = host.rsplit_once('@').map_or(host, |(_, h)| h);
        let host = host.split_once(':').map_or(host, |(h, _)| h);
        host.eq_ignore_ascii_case("github.com") || host.eq_ignore_ascii_case("ssh.github.com")
    };
    let rest = match url.split_once("://") {
        // scheme://[who@]host[:port]/owner/name
        Some((scheme, after)) => {
            if !["https", "http", "ssh", "git"].iter().any(|s| scheme.eq_ignore_ascii_case(s)) {
                return None;
            }
            let (host, path) = after.split_once('/')?;
            is_github(host).then_some(path)?
        }
        None => match (url.find(':'), url.find('/')) {
            // [who@]host:owner/name, the way ssh writes it
            (Some(colon), slash) if slash.is_none_or(|s| colon < s) => {
                let (host, path) = url.split_at(colon);
                (!host.contains(':') && is_github(host)).then(|| path[1..].trim_start_matches('/'))?
            }
            // host/owner/name, with nothing in front
            (_, Some(slash)) => {
                let (host, path) = url.split_at(slash);
                (!host.contains('@') && is_github(host)).then(|| &path[1..])?
            }
            _ => return None,
        },
    };
    let rest = rest.trim_end_matches('/').trim_end_matches(".git");
    let (owner, name) = rest.split_once('/')?;
    // A path with more in it is not a repository url; guessing would send a
    // token somewhere on the strength of a bad guess
    let plain = |s: &str| !s.is_empty() && !s.contains('/');
    (plain(owner) && plain(name)).then(|| format!("{owner}/{name}"))
}

/// The folder git keeps its own files in, for this working folder.
///
/// Walks up, because a tab is usually opened somewhere inside a repository
/// rather than at its root. A `.git` that is a *file* rather than a folder is
/// a worktree or a submodule: it names where the real one is, and that one has
/// its own HEAD -- which is the whole point of a worktree, and the case that
/// matters most here, since a worktree per branch is how several agents work
/// in one repository without treading on each other
fn git_dir(cwd: &Path) -> Option<PathBuf> {
    let mut at = Some(cwd);
    // Bounded rather than "until the root": a path that loops, or one mounted
    // somewhere very deep, should not turn a once-a-second check into a walk
    for _ in 0..40 {
        let here = at?;
        let dot = here.join(".git");
        if dot.is_dir() {
            return Some(dot);
        }
        if dot.is_file() {
            let text = std::fs::read_to_string(&dot).ok()?;
            let named = text.trim().strip_prefix("gitdir:")?.trim();
            let p = PathBuf::from(named);
            return Some(match p.is_absolute() {
                true => p,
                false => here.join(p),
            });
        }
        at = here.parent();
    }
    None
}

/// The commit git on this PC last saw `branch` at on `origin`, read from the
/// files git keeps it in: a push from any terminal here moves it, which is
/// how a push is noticed without anybody saying so. Nothing when git has not
/// seen the branch there
pub fn pushed_head(cwd: &Path, branch: &str) -> Option<String> {
    let dir = git_dir(cwd)?;
    // A worktree's refs are its checkout's: the shared folder holds them
    let common = match std::fs::read_to_string(dir.join("commondir")) {
        Ok(t) if !t.trim().is_empty() => {
            let p = PathBuf::from(t.trim());
            if p.is_absolute() { p } else { dir.join(p) }
        }
        _ => dir,
    };
    let sha = |s: &str| s.len() >= 40 && s.chars().all(|c| c.is_ascii_hexdigit());
    let name = format!("refs/remotes/origin/{branch}");
    if let Ok(t) = std::fs::read_to_string(common.join(&name))
        && sha(t.trim())
    {
        return Some(t.trim().to_string());
    }
    packed_ref(&common, &name).filter(|s| sha(s))
}

/// One ref out of a repository's `packed-refs`, the file git packs refs
/// away into: a repository with many branches has megabytes of it. Read and
/// sorted into a table once for each time the file changes, so asking about
/// every tab's branch every two seconds is a lookup each, not a read of the
/// whole file each. `common` is the shared git folder
pub fn packed_ref(common: &Path, name: &str) -> Option<String> {
    type Packed = HashMap<PathBuf, (Option<std::time::SystemTime>, u64, std::sync::Arc<HashMap<String, String>>)>;
    static PACKED: std::sync::Mutex<Option<Packed>> = std::sync::Mutex::new(None);
    let file = common.join("packed-refs");
    let meta = std::fs::metadata(&file).ok()?;
    let mark = (meta.modified().ok(), meta.len());
    let table = {
        let guard = PACKED.lock().unwrap_or_else(|e| e.into_inner());
        guard.as_ref().and_then(|m| m.get(&file)).filter(|(at, len, _)| (*at, *len) == mark).map(|(_, _, t)| std::sync::Arc::clone(t))
    };
    let table = match table {
        Some(t) => t,
        None => {
            let text = std::fs::read_to_string(&file).ok()?;
            let t = std::sync::Arc::new(packed_table(&text));
            let mut guard = PACKED.lock().unwrap_or_else(|e| e.into_inner());
            let map = guard.get_or_insert_with(HashMap::new);
            // A table for each repository there is a tab in, not for every
            // one ever asked about
            if map.len() >= PACKED_KEPT {
                map.clear();
            }
            map.insert(file, (mark.0, mark.1, std::sync::Arc::clone(&t)));
            t
        }
    };
    table.get(name).cloned()
}

/// How many repositories' packed refs are kept at once
const PACKED_KEPT: usize = 64;

/// `packed-refs` as ref -> commit: one line each, `<commit> <ref>`, with the
/// commit a tag points at on a `^` line of its own, which is not a ref
fn packed_table(text: &str) -> HashMap<String, String> {
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.starts_with('^'))
        .filter_map(|l| {
            let (s, r) = l.split_once(' ')?;
            Some((r.trim().to_string(), s.trim().to_string()))
        })
        .collect()
}

/// A folder's own git folder: for a worktree, the one under the repository's
/// `worktrees`, which holds its HEAD, index and reflog
pub fn own_git_dir(cwd: &Path) -> Option<PathBuf> {
    git_dir(cwd)
}

/// What changes whenever what git would say about a worktree's changes and
/// commits could: its HEAD, its index, its reflog, the refs the servers were
/// last heard at, and its top folder. Only the times and sizes of files, so
/// it is cheap to take; equal twice means nothing worth starting git for has
/// happened in between -- except a file changed below the top folder without
/// git being told, which a look on a long timer catches
pub fn quiet_mark(cwd: &Path) -> Option<Vec<(Option<std::time::SystemTime>, u64)>> {
    let own = git_dir(cwd)?;
    let common = family_of(cwd)?;
    let at = |p: PathBuf| std::fs::metadata(p).map(|m| (m.modified().ok(), m.len())).unwrap_or((None, 0));
    Some(vec![
        at(own.join("HEAD")),
        at(own.join("index")),
        at(own.join("logs").join("HEAD")),
        at(common.join("packed-refs")),
        at(common.join("FETCH_HEAD")),
        at(common.join("config")),
        at(common.join("refs").join("remotes")),
        at(cwd.to_path_buf()),
    ])
}

/// What two folders share when they are the same repository.
///
/// A checkout and every worktree cut from it keep separate working folders and
/// separate HEADs, but exactly one store of objects, refs and config. Git
/// writes the way back to it in `commondir`, so this is the same path for all
/// of them and different for anything else -- which is precisely the question
/// the tab list asks when it colours several branches of one project as one
/// family. Nothing here runs `git`: it is two file reads, cheap enough to ask
/// per tab, and a repository mid-rebase answers anyway
pub fn family_of(cwd: &Path) -> Option<PathBuf> {
    let dir = git_dir(cwd)?;
    // A plain clone has no `commondir` and is its own family. Spelled the same
    // way as the branches cut from it, or the checkout reached by a short path
    // would not recognise its own worktrees
    let Ok(text) = std::fs::read_to_string(dir.join("commondir")) else {
        return Some(real(dir));
    };
    let named = text.trim();
    if named.is_empty() {
        return Some(real(dir));
    }
    let p = PathBuf::from(named);
    // Written relative to the worktree's own git folder, and usually `../..`
    Some(real(match p.is_absolute() {
        true => p,
        false => dir.join(p),
    }))
}

/// The one spelling of a path, so that two of them can be compared.
///
/// Windows hands out the same folder under more than one name -- the short
/// `RUNNER~1` form of a long one, a different case, a drive mapped elsewhere --
/// and two tabs in one repository that arrived by different routes would then
/// look like two projects. Asked of the filesystem rather than worked out, and
/// the prefix it answers with is taken off again because this is also shown to
/// people. A folder that is not there cannot be asked about, so it is only
/// tidied
fn real(p: PathBuf) -> PathBuf {
    let Ok(full) = std::fs::canonicalize(&p) else {
        return tidy(p);
    };
    plain(full.to_string_lossy().to_string())
}

/// A path as Windows resolved it, written the way everyone else writes one.
///
/// A folder on another machine comes back as `\\?\UNC\<server>\<share>\...`:
/// the two slashes that start a network path have been swallowed by the
/// prefix, so taking off only `\\?\` leaves `UNC\<server>\...`, a name that
/// points nowhere. git was handed exactly that and said it could not change to
/// it, which left a repository opened across the network unable to have a
/// branch cut from it. The network form is put back together; everything else
/// only loses the prefix
fn plain(said: String) -> PathBuf {
    match said.strip_prefix(VERBATIM_UNC) {
        Some(rest) => PathBuf::from(format!("\\\\{rest}")),
        None => PathBuf::from(said.strip_prefix(VERBATIM).unwrap_or(&said)),
    }
}

/// What Windows puts in front of a path it has resolved in full.
const VERBATIM: &str = "\\\\?\\";

/// The same, for a folder on another machine: what follows it is
/// `<server>\<share>\...`, without the `\\` that says so.
const VERBATIM_UNC: &str = "\\\\?\\UNC\\";

/// The original checkout of whatever repository this folder belongs to.
///
/// Every branch cut from it points back at one shared git folder, and that
/// folder sits inside the original -- so the answer is the same from anywhere
/// in the family, which is what makes it the thing to hang a new branch off
pub fn main_checkout(cwd: &Path) -> Option<PathBuf> {
    let git = family_of(cwd)?;
    // `<checkout>/.git` -> `<checkout>`. A bare repository has no checkout to
    // name, and is not somewhere anyone is working anyway
    (git.file_name()? == ".git").then(|| git.parent().map(Path::to_path_buf))?
}

/// Whether this folder is a branch cut from a checkout, rather than the
/// checkout itself.
///
/// Both are working folders of one repository and both answer with their own
/// branch, so nothing about the branch tells them apart. What does is where
/// their git folder is: the original's *is* the shared one, and a cut branch's
/// sits inside it. Worth telling apart because the list marks a cut branch --
/// closing it is a different thing from closing the project
/// Whether this folder is a worktree's own folder -- the one git made, with
/// the worktree's `.git` file in it -- and not a folder inside one. Only
/// the worktree's own folder is removed as a worktree: a folder inside one
/// is no worktree git can remove, and taken for one it was deleted file by
/// file as if git had let go of it
pub fn is_worktree_top(cwd: &Path) -> bool {
    cwd.join(".git").is_file() && is_linked(cwd)
}

pub fn is_linked(cwd: &Path) -> bool {
    match (git_dir(cwd), family_of(cwd)) {
        // Both through the same spelling, or a checkout reached by a short path
        // would look like a branch of itself
        (Some(d), Some(shared)) => real(d) != shared,
        _ => false,
    }
}

/// The worktrees cut from a repository, wherever they are: each folder and the
/// branch it is on. Read from the notes git keeps in the shared git folder
/// (`worktrees/<name>/gitdir` and `HEAD`), not by starting git, and only the
/// ones whose folder is still there -- git keeps a note for a deleted
/// worktree until it is pruned, and a folder that is gone is nothing to show.
/// `family` is the shared git folder, as [`family_of`] names it
pub fn worktrees_of(family: &Path) -> Vec<(PathBuf, Option<String>)> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(family.join("worktrees")) else {
        return out;
    };
    for entry in entries.flatten() {
        let note = entry.path();
        let Ok(gitdir) = std::fs::read_to_string(note.join("gitdir")) else { continue };
        // It names the `.git` file inside the working folder; the folder is
        // around it. Put back together from its parts, so it is spelled the
        // way the rest of the screen spells a path here
        let file: PathBuf = Path::new(gitdir.trim()).components().collect();
        let Some(folder) = file.parent().map(Path::to_path_buf) else { continue };
        if !folder.is_dir() {
            continue;
        }
        let branch = std::fs::read_to_string(note.join("HEAD"))
            .ok()
            .and_then(|h| h.trim().strip_prefix("ref: refs/heads/").map(str::to_string));
        out.push((folder, branch));
    }
    out.sort_by_key(|(f, _)| f.display().to_string().to_lowercase());
    out
}

/// Where an AI CLI keeps worktrees of its own inside a checkout: Claude Code
/// makes one per helper it runs apart (`agent-<id>`) and removes it after.
/// Only the CLIs this app works with; a folder of that name anywhere else in
/// a path is not one of these
const TOOL_SCRATCH: &[&[&str]] = &[&[".claude", "worktrees"]];

/// Whether `folder` is a worktree an AI CLI made for its own use inside
/// `checkout`, rather than one somebody made to work in.
///
/// Such a folder is the tool's, like its cache: it comes and goes with a
/// helper's run, and offering it to the person as a worktree of theirs is
/// offering them somebody else's scratch paper. Judged against the checkout
/// the worktree belongs to, not by a name found anywhere in the path -- a
/// project of somebody's own called `worktrees` under a `.claude` elsewhere is
/// theirs. `bases` are the places the project's settings say its worktrees go:
/// one of those that points inside the scratch place was chosen by a person,
/// and what is in it is theirs
pub fn tool_scratch(checkout: &Path, folder: &Path, bases: &[PathBuf]) -> bool {
    if scratch_by_name(checkout, folder, bases) {
        return true;
    }
    // The same folder can be written two ways -- `RUNNER~1` for a long name,
    // a path git wrote one way and the settings another -- and a comparison of
    // names takes them for two. Asked of the disk only for a folder whose
    // path has the scratch place's names in it: a question per worktree on
    // every drawing would be paid for by every project
    let named = TOOL_SCRATCH.iter().any(|parts| {
        let segs: Vec<String> = folder.components().map(|c| c.as_os_str().to_string_lossy().to_lowercase()).collect();
        segs.windows(parts.len()).any(|w| w.iter().zip(parts.iter()).all(|(a, b)| a == b))
    });
    if !named {
        return false;
    }
    let bases: Vec<PathBuf> = bases.iter().map(|b| real(b.clone())).collect();
    scratch_by_name(&real(checkout.to_path_buf()), &real(folder.to_path_buf()), &bases)
}

fn scratch_by_name(checkout: &Path, folder: &Path, bases: &[PathBuf]) -> bool {
    TOOL_SCRATCH.iter().any(|parts| {
        let root = parts.iter().fold(checkout.to_path_buf(), |p, s| p.join(s));
        crate::worktree::inside_checkout(&root, folder)
            && !crate::uistate::same_folder(&root, folder)
            && !bases.iter().any(|b| {
                crate::worktree::inside_checkout(&root, b) && crate::worktree::inside_checkout(b, folder)
            })
    })
}

/// The same path written the one way, so that two of them can be compared.
///
/// `..` is resolved by reading the path rather than by asking the disk: the
/// answer is wanted several times a second, and a folder that has just been
/// removed should still be recognisable as the family it belonged to
pub(crate) fn tidy(path: PathBuf) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            // A `..` with nothing above it is kept: dropping it would turn a
            // path that points outside into one that points here
            Component::ParentDir => match out.components().next_back() {
                Some(Component::Normal(_)) => {
                    out.pop();
                }
                _ => out.push(".."),
            },
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Every listening port on this machine, by the process that opened it.
///
/// Asked once and shared out, not once per tab: this is a table of the whole
/// machine either way, and reading it several times a second per tab would be
/// paying for the same answer over and over
pub fn listeners() -> HashMap<u32, std::collections::BTreeMap<u16, Vec<std::net::IpAddr>>> {
    let mut out: HashMap<u32, std::collections::BTreeMap<u16, Vec<std::net::IpAddr>>> = HashMap::new();
    // Both families. A dev server that binds ::1 and one that binds 127.0.0.1
    // are the same thing to the person looking at the row; which addresses a
    // port was bound on is kept, because it decides how the port is reached
    for (pid, port, addr) in listening() {
        let at = out.entry(pid).or_default().entry(port).or_default();
        if !at.contains(&addr) {
            at.push(addr);
        }
    }
    out
}

/// The host to open a port at, when it is not `localhost`.
///
/// A program bound to every address (`0.0.0.0`, `::`), or to the IPv6
/// loopback, answers at `localhost`, which is `None` here. One bound to an
/// IPv4 loopback address alone is opened at that address as it was written:
/// `localhost` would reach it, but a browser takes `localhost` and
/// `127.0.0.1` for two different sites, and a server that checks where a
/// request came from (its cookies, its CSRF token, its CORS list) turns away
/// the one it did not expect. One bound only to a particular address -- the
/// LAN's, say -- answers there alone: asking `localhost` for it finds nothing
/// listening. An IPv4 address is preferred over an IPv6 one when a port is
/// on both, and an IPv6 one comes in the brackets an address in a URL needs
pub fn open_host(bound: &[std::net::IpAddr]) -> Option<String> {
    use std::net::IpAddr;
    if bound.is_empty() || bound.iter().any(|a| a.is_unspecified()) {
        return None;
    }
    if bound.iter().any(|a| a.is_loopback()) {
        let v4: Vec<&IpAddr> = bound.iter().filter(|a| a.is_loopback() && a.is_ipv4()).collect();
        // On both loopbacks, or on the IPv6 one only, `localhost` is the one
        // name that reaches every address it is on
        return match (v4.as_slice(), bound.iter().any(|a| a.is_loopback() && a.is_ipv6())) {
            ([one], false) => Some(one.to_string()),
            _ => None,
        };
    }
    // An IPv6 address that only means something on one network card
    // (fe80::/10) is the last choice: a URL cannot say which card
    let link_local = |a: &IpAddr| matches!(a, IpAddr::V6(v6) if (v6.segments()[0] & 0xffc0) == 0xfe80);
    let pick = bound
        .iter()
        .find(|a| a.is_ipv4())
        .or_else(|| bound.iter().find(|a| !link_local(a)))
        .or_else(|| bound.first())?;
    Some(match pick {
        IpAddr::V4(v4) => v4.to_string(),
        IpAddr::V6(v6) => format!("[{v6}]"),
    })
}

/// The ports below one tab, and the program holding each.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Held {
    /// Low to high
    pub ports: Vec<u16>,
    /// By port, the program that holds it, when it could be named
    pub programs: std::collections::BTreeMap<u16, String>,
    /// By port, the host to open it at, for a port not opened at
    /// `localhost` (see `open_host`). A port missing here opens at `localhost`
    pub hosts: std::collections::BTreeMap<u16, String>,
    /// By port, the addresses it was bound on, which say what a printed
    /// address for it may be (`crate::portinfo::pick`)
    pub bound: std::collections::BTreeMap<u16, Vec<std::net::IpAddr>>,
    /// By port, the process holding it: where it works and what started it
    pub procs: std::collections::BTreeMap<u16, Proc>,
    /// The ports among `ports` found by the folder their program works in
    /// rather than below the tab (see `ports_below`): which tab started them
    /// is no longer known, only that they run in this tab's folder
    pub loose: std::collections::BTreeSet<u16>,
}

impl Held {
    /// A port and what holds it, once: the first to claim a port keeps it
    fn take(&mut self, port: u16, bound: &[std::net::IpAddr], name: Option<&String>, proc: Option<&Proc>, loose: bool) {
        if self.ports.contains(&port) {
            return;
        }
        self.ports.push(port);
        if let Some(n) = name {
            self.programs.insert(port, n.clone());
        }
        if let Some(host) = open_host(bound) {
            self.hosts.insert(port, host);
        }
        self.bound.insert(port, bound.to_vec());
        if let Some(p) = proc {
            self.procs.insert(port, p.clone());
        }
        if loose {
            self.loose.insert(port);
        }
    }
}

/// Every tab's ports, given each tab's own process and, for a tab on this
/// PC, its folder.
///
/// The tab's process is a shell; what listens is whatever it started, however
/// far down. So this walks the machine's process tree once and gives each tab
/// the ports of everything below it -- and names the program holding each,
/// asked only of the few processes that turned out to hold one.
///
/// A program can also be cut off from the tab that started it. An AI that
/// starts a dev server in the background runs it from a shell of its own,
/// and that shell ends while the server goes on: the server's parent is gone,
/// and walking down from the tab no longer reaches it. Such a program -- one
/// whose line of parents ends in a process that has ended -- is given to the
/// tab whose folder it works in, the deepest folder when tabs are nested. A
/// program whose parents are all still running belongs to whoever runs
/// them, which is not a tab here, and is left alone however its folder reads
pub fn ports_below(roots: &[(usize, u32)], folders: &[(usize, PathBuf)]) -> HashMap<usize, Held> {
    ports_below_in(&Tree::look(), roots, folders)
}

/// The machine's processes as one look found them, and which started which.
///
/// Looked at once and handed to everything that needs the tree at that
/// moment: the ports and what each tab costs both walk it, every couple of
/// seconds, and reading every process on the machine twice for the same
/// moment was paying twice for one answer
pub struct Tree {
    table: sysinfo::System,
    children: HashMap<u32, Vec<u32>>,
}

impl Tree {
    /// A look at every process on the machine now, with nothing but which
    /// started which and when
    pub fn look() -> Tree {
        let table = process_table(None, sysinfo::ProcessRefreshKind::nothing());
        let children = children_in(&table);
        Tree { table, children }
    }

    /// Parent to children, for every process in the look
    pub fn children(&self) -> &HashMap<u32, Vec<u32>> {
        &self.children
    }

    /// The name of a program in the look, as the system gives it
    fn name_of(&self, pid: u32) -> Option<String> {
        let name = self.table.process(sysinfo::Pid::from_u32(pid))?.name().to_string_lossy();
        let name = name.trim();
        (!name.is_empty()).then(|| name.to_string())
    }
}

/// What the tabs hold and what they cost, as a [`Lookout`] last found it,
/// each by the key it was asked with
#[derive(Default)]
pub struct Looked {
    pub ports: HashMap<u64, Held>,
    pub cost: HashMap<u64, crate::usage::Usage>,
}

/// What a [`Lookout`] is asked: each tab by its key, with its own process,
/// and its folder on this PC
type Question = (Vec<(u64, u32)>, Vec<(u64, PathBuf)>);

/// The ports each tab holds and what each costs, looked for on a thread of
/// its own.
///
/// Both come from reading every process and every listening socket on the
/// machine, which takes tens of milliseconds and more on a machine running
/// many programs. Read on the thread that draws, the window stopped for that
/// long every couple of seconds; here it asks, carries on, and takes the
/// answer the next time it looks. One question is out at a time: a machine
/// slow to answer is asked less often, never queued up
pub struct Lookout {
    ask: std::sync::mpsc::Sender<Question>,
    told: std::sync::mpsc::Receiver<Looked>,
    out: bool,
    last: Looked,
}

impl Lookout {
    pub fn start() -> Lookout {
        let (ask, asked) = std::sync::mpsc::channel::<Question>();
        let (tell, told) = std::sync::mpsc::channel();
        // A thread that cannot be started leaves the question unread: the
        // tabs then show no ports and no cost, and nothing else changes
        let _ = std::thread::Builder::new().name("lookout".into()).spawn(move || {
            // Kept here: what a tab costs is the change since the last look
            let mut meter = crate::usage::Meter::default();
            while let Ok((roots, folders)) = asked.recv() {
                let tree = Tree::look();
                let ports = ports_below_in(&tree, &roots, &folders);
                let cost = meter.sample_in(tree.children(), &roots);
                if tell.send(Looked { ports, cost }).is_err() {
                    return;
                }
            }
        });
        Lookout { ask, told, out: false, last: Looked::default() }
    }

    /// Ask about these tabs -- each a key, its own process and its folder on
    /// this PC -- unless the last question is still being answered
    pub fn ask(&mut self, roots: Vec<(u64, u32)>, folders: Vec<(u64, PathBuf)>) {
        if !self.out && self.ask.send((roots, folders)).is_ok() {
            self.out = true;
        }
    }

    /// The latest answer that came back
    pub fn latest(&mut self) -> &Looked {
        while let Ok(l) = self.told.try_recv() {
            self.last = l;
            self.out = false;
        }
        &self.last
    }
}

/// [`ports_below`], over a look at the processes already taken
pub fn ports_below_in<K: Copy + Eq + std::hash::Hash + Ord>(tree: &Tree, roots: &[(K, u32)], folders: &[(K, PathBuf)]) -> HashMap<K, Held> {
    let mut out: HashMap<K, Held> = HashMap::new();
    if roots.is_empty() {
        return out;
    }
    let by_pid = listeners();
    if by_pid.is_empty() {
        return out;
    }
    let children = &tree.children;
    let lines = lines_of(&tree.table);
    // Each tab's listeners first, then the listeners no tab reached and of
    // those the ones cut off from whatever started them
    let mut below: Vec<(K, Vec<u32>)> = Vec::new();
    let mut below_a_tab: HashSet<u32> = HashSet::new();
    for (key, root) in roots {
        let all = descendants(*root, children);
        let held: Vec<u32> = all.iter().copied().filter(|pid| by_pid.contains_key(pid)).collect();
        below_a_tab.extend(all);
        below.push((*key, held));
    }
    let mut cut: Vec<u32> = if folders.is_empty() {
        Vec::new()
    } else {
        by_pid
            .keys()
            .copied()
            .filter(|pid| !below_a_tab.contains(pid) && cut_off(*pid, &lines))
            .collect()
    };
    cut.sort_unstable();
    // Where each of these works and what started it, asked of the system for
    // these few only: reading that is a look inside a process
    let holders: Vec<u32> = below.iter().flat_map(|(_, h)| h.iter().copied()).chain(cut.iter().copied()).collect();
    let procs = procs_of(&holders, &lines);
    // The same process under two roots is named once
    let mut names: HashMap<u32, Option<String>> = HashMap::new();
    for (key, pids) in below {
        let mut held = Held::default();
        for pid in pids {
            let name = names.entry(pid).or_insert_with(|| tree.name_of(pid)).clone();
            for (port, bound) in &by_pid[&pid] {
                held.take(*port, bound, name.as_ref(), procs.get(&pid), false);
            }
        }
        if !held.ports.is_empty() {
            out.insert(key, held);
        }
    }
    for pid in cut {
        let Some(cwd) = procs.get(&pid).and_then(|p| p.cwd.as_deref()) else { continue };
        let Some(key) = folder_holding(cwd, folders) else { continue };
        let name = names.entry(pid).or_insert_with(|| tree.name_of(pid)).clone();
        let held = out.entry(key).or_default();
        for (port, bound) in &by_pid[&pid] {
            held.take(*port, bound, name.as_ref(), procs.get(&pid), true);
        }
    }
    for held in out.values_mut() {
        held.ports.sort_unstable();
    }
    out
}

/// A process holding a port: the folder it works in and the words that
/// started it, as the system gave them. Either can be missing -- a process of
/// another account, or one that ended between two looks, does not say
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Proc {
    pub cwd: Option<PathBuf>,
    pub argv: Vec<String>,
}

/// What was last read of each process holding a port, by its id, with the
/// time it started: an id given to a new process since is a new process
static PROCS: std::sync::Mutex<Option<HashMap<u32, (u64, Proc)>>> = std::sync::Mutex::new(None);

/// Where each of `pids` works and what started it. Read from the system only
/// for a process not read before -- a server that keeps running says the same
/// thing every time it is asked -- and only the processes asked about this
/// time are kept, so one that stopped is forgotten with it
fn procs_of(pids: &[u32], lines: &HashMap<u32, (Option<u32>, u64)>) -> HashMap<u32, Proc> {
    let mut kept = PROCS.lock().unwrap_or_else(|e| e.into_inner());
    let before = kept.take().unwrap_or_default();
    let born = |pid: &u32| lines.get(pid).map(|l| l.1).unwrap_or(0);
    let mut now: HashMap<u32, (u64, Proc)> = HashMap::new();
    let mut ask: Vec<u32> = Vec::new();
    for pid in pids {
        match before.get(pid) {
            Some((b, p)) if *b == born(pid) => {
                now.insert(*pid, (*b, p.clone()));
            }
            _ => ask.push(*pid),
        }
    }
    ask.sort_unstable();
    ask.dedup();
    if !ask.is_empty() {
        let kind = sysinfo::ProcessRefreshKind::nothing()
            .with_cwd(sysinfo::UpdateKind::Always)
            .with_cmd(sysinfo::UpdateKind::Always);
        let table = process_table(Some(&ask), kind);
        for pid in ask {
            let Some(p) = table.process(sysinfo::Pid::from_u32(pid)) else { continue };
            let proc = Proc {
                cwd: p.cwd().filter(|c| !c.as_os_str().is_empty()).map(Path::to_path_buf),
                argv: p.cmd().iter().map(|a| a.to_string_lossy().into_owned()).collect(),
            };
            now.insert(pid, (born(&pid), proc));
        }
    }
    let out = now.iter().map(|(pid, (_, p))| (*pid, p.clone())).collect();
    *kept = Some(now);
    out
}

/// The tab whose folder holds `cwd`: the deepest such folder, and of tabs in
/// the same folder the first
fn folder_holding<K: Copy + Ord>(cwd: &Path, folders: &[(K, PathBuf)]) -> Option<K> {
    folders
        .iter()
        .filter(|(_, f)| crate::worktree::inside_checkout(f, cwd))
        .min_by_key(|(key, f)| (std::cmp::Reverse(tidy(f.clone()).components().count()), *key))
        .map(|(key, _)| *key)
}

/// Each process's parent and when it started (seconds; 0 when the system
/// would not say), for `cut_off`
fn lines_of(table: &sysinfo::System) -> HashMap<u32, (Option<u32>, u64)> {
    table
        .processes()
        .iter()
        .map(|(pid, p)| (pid.as_u32(), (p.parent().map(|q| q.as_u32()), p.start_time())))
        .collect()
}

/// Whether a running process has lost what started it: going up its parents,
/// one of them has ended.
///
/// An ended parent shows in one of three ways. Its id is in no process at
/// all; or the id has since been given to a process younger than its child,
/// which cannot be the one that started it; or, on a system that hands an
/// orphan to the first process (`init`, `launchd`), the parent is that one.
/// A process the table does not have is not known to be anything
fn cut_off(pid: u32, lines: &HashMap<u32, (Option<u32>, u64)>) -> bool {
    let mut seen = HashSet::new();
    let mut at = pid;
    loop {
        // An id that points back down: nothing to say about it
        if !seen.insert(at) {
            return false;
        }
        let Some(&(parent, born)) = lines.get(&at) else { return false };
        let Some(parent) = parent else { return false };
        if cfg!(unix) && parent == 1 {
            return true;
        }
        match lines.get(&parent) {
            None => return true,
            Some(&(_, parent_born)) if born != 0 && parent_born > born => return true,
            Some(_) => at = parent,
        }
    }
}

/// The name of the program a process runs: the file name of its executable
/// (`node.exe` on Windows), which is what a person would look for in a task
/// manager. A process that ended or cannot be asked about has none
pub fn program_of(pid: u32) -> Option<String> {
    let table = process_table(Some(&[pid]), sysinfo::ProcessRefreshKind::nothing());
    let name = table.process(sysinfo::Pid::from_u32(pid))?.name().to_string_lossy();
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// A process and everything it started, however deep.
pub(crate) fn descendants(root: u32, children: &HashMap<u32, Vec<u32>>) -> Vec<u32> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    let mut todo = vec![root];
    while let Some(pid) = todo.pop() {
        // A parent id can point back up if an id has been reused since. Without
        // this the walk never ends
        if !seen.insert(pid) {
            continue;
        }
        out.push(pid);
        if let Some(kids) = children.get(&pid) {
            todo.extend(kids.iter().copied());
        }
    }
    out
}

// ── The two things only the operating system knows ────────────────

// The process tree and the listening sockets are read through two libraries
// rather than by hand, on every system. Windows answers through its process
// snapshot and its TCP table, Linux keeps both in /proc (a port is tied to its
// process by the inode of the socket), and macOS keeps them behind its own
// process calls and each process's file descriptors. Written by hand, each was
// a different program to keep right; reading /proc directly answered only
// Linux, and on a Mac every one of these came back empty without a word.

/// A look at the machine's processes, with only what `kind` asks for filled
/// in -- all of them, or just `only`.
///
/// Threads are left out. Linux lists each thread as a process of its own, and
/// a thread is not something a tab started: counted, it would put the same
/// program into the tree many times over
pub(crate) fn process_table(only: Option<&[u32]>, kind: sysinfo::ProcessRefreshKind) -> sysinfo::System {
    use sysinfo::{Pid, ProcessesToUpdate, System};
    let mut table = System::new();
    let picked: Vec<Pid> = only.unwrap_or_default().iter().map(|p| Pid::from_u32(*p)).collect();
    let which = match only {
        Some(_) => ProcessesToUpdate::Some(&picked),
        None => ProcessesToUpdate::All,
    };
    table.refresh_processes_specifics(which, true, kind.without_tasks());
    table
}

/// Parent to children, for every process on the machine.
pub(crate) fn child_map() -> HashMap<u32, Vec<u32>> {
    children_in(&process_table(None, sysinfo::ProcessRefreshKind::nothing()))
}

/// Parent to children, for every process in `table`
fn children_in(table: &sysinfo::System) -> HashMap<u32, Vec<u32>> {
    let mut out: HashMap<u32, Vec<u32>> = HashMap::new();
    for (pid, p) in table.processes() {
        if let Some(parent) = p.parent() {
            out.entry(parent.as_u32()).or_default().push(pid.as_u32());
        }
    }
    out
}

/// Every listening TCP socket, as (process, port, address bound).
///
/// Both families: a dev server that binds ::1 and one that binds 127.0.0.1
/// are the same thing to the person looking at the row. A socket owned by
/// another account is not listed: nothing is known of it
fn listening() -> Vec<(u32, u16, std::net::IpAddr)> {
    use ::listeners::{Protocol, SocketState};
    let Ok(all) = ::listeners::get_all() else { return Vec::new() };
    all.into_iter()
        .filter(|l| l.protocol == Protocol::TCP && l.state == SocketState::Listen && l.socket.port() != 0)
        .map(|l| (l.process.pid, l.socket.port(), l.socket.ip()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Packed refs are read into a table: a tag's peeled line is not a ref,
    /// and the table is read again when the file changes
    #[test]
    fn packed_refs_are_read_once_and_again_when_they_change() {
        let t = packed_table("# pack-refs with: peeled fully-peeled sorted\naaaa refs/remotes/origin/main\nbbbb refs/tags/v1\n^cccc\n");
        assert_eq!(t.get("refs/remotes/origin/main").map(String::as_str), Some("aaaa"));
        assert_eq!(t.get("refs/tags/v1").map(String::as_str), Some("bbbb"));
        assert_eq!(t.len(), 2, "the peeled line was taken as a ref");
        let d = tmp("packed");
        std::fs::write(d.join("packed-refs"), "1111 refs/remotes/origin/a\n").unwrap();
        assert_eq!(packed_ref(&d, "refs/remotes/origin/a").as_deref(), Some("1111"));
        assert_eq!(packed_ref(&d, "refs/remotes/origin/b"), None);
        // Longer, so changed even where the clock does not move between writes
        std::fs::write(d.join("packed-refs"), "2222 refs/remotes/origin/a\n3333 refs/remotes/origin/b\n").unwrap();
        assert_eq!(packed_ref(&d, "refs/remotes/origin/a").as_deref(), Some("2222"));
        assert_eq!(packed_ref(&d, "refs/remotes/origin/b").as_deref(), Some("3333"));
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("shikisha-repo-{name}"));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// A repository's worktrees are read from the notes in its git folder:
    /// each folder and its branch, and not a folder that has been deleted
    #[test]
    fn a_repositorys_worktrees_are_read_from_its_notes_and_a_deleted_one_is_left_out() {
        let root = tmp("worktrees");
        let git = root.join("repo").join(".git");
        let here = root.join("wt-here");
        std::fs::create_dir_all(&here).unwrap();
        for (name, folder, head) in [
            ("here", here.clone(), "ref: refs/heads/feature/login\n"),
            ("gone", root.join("wt-gone"), "ref: refs/heads/old\n"),
            ("detached", here.clone(), "0123456789abcdef\n"),
        ] {
            let note = git.join("worktrees").join(name);
            std::fs::create_dir_all(&note).unwrap();
            // git writes forward slashes on every system
            std::fs::write(note.join("gitdir"), format!("{}\n", folder.join(".git").display().to_string().replace('\\', "/"))).unwrap();
            std::fs::write(note.join("HEAD"), head).unwrap();
        }
        let found = worktrees_of(&git);
        assert_eq!(found.len(), 2, "a deleted worktree was listed: {found:?}");
        assert!(found.iter().any(|(f, b)| f == &here && b.as_deref() == Some("feature/login")), "the branch was not read: {found:?}");
        assert!(found.iter().any(|(f, b)| f == &here && b.is_none()), "a detached worktree was dropped: {found:?}");
        assert!(worktrees_of(&root.join("nowhere")).is_empty());
    }

    /// Where a branch was last seen on the server is read the way git keeps
    /// it: loose, or packed away, and from a worktree out of its checkout
    #[test]
    fn where_a_branch_was_pushed_is_read_from_gits_own_files() {
        let root = std::env::temp_dir().join(format!("shikisha-pushed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let checkout = root.join("app");
        let git = checkout.join(".git");
        std::fs::create_dir_all(git.join("refs/remotes/origin/feature")).unwrap();
        let a = "a".repeat(40);
        let b = "b".repeat(40);
        std::fs::write(git.join("refs/remotes/origin/feature/login"), format!("{a}
")).unwrap();
        std::fs::write(git.join("packed-refs"), format!("# pack-refs with: peeled
{b} refs/remotes/origin/main
")).unwrap();
        assert_eq!(pushed_head(&checkout, "feature/login").as_deref(), Some(a.as_str()));
        assert_eq!(pushed_head(&checkout, "main").as_deref(), Some(b.as_str()));
        assert_eq!(pushed_head(&checkout, "never-pushed"), None);
        // A worktree: its own git folder, pointing back at the shared one
        let wt = root.join("app-login");
        let own = git.join("worktrees").join("app-login");
        std::fs::create_dir_all(&own).unwrap();
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::write(wt.join(".git"), format!("gitdir: {}
", own.display())).unwrap();
        std::fs::write(own.join("commondir"), "../..
").unwrap();
        assert_eq!(pushed_head(&wt, "feature/login").as_deref(), Some(a.as_str()));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A helper's worktree inside the checkout is the tool's; the same names
    /// anywhere else, and a place the project itself chose, are the person's
    #[test]
    fn a_worktree_an_ai_tool_made_for_itself_is_told_apart() {
        let p = |s: &str| PathBuf::from(crate::local_path(s));
        let checkout = p("D:/work/app");
        let helper = checkout.join(".claude").join("worktrees").join("agent-a1b2c3");
        assert!(tool_scratch(&checkout, &helper, &[]));
        // Written with the other slash, and on Windows in other letters, the same folder
        let spelled = if cfg!(windows) { "d:/WORK/app/.claude/worktrees/agent-a1b2c3" } else { "D:/work/app/.claude/worktrees/agent-a1b2c3" };
        assert!(tool_scratch(&checkout, &p(spelled), &[]));
        // The scratch place itself, a sibling of it, and another checkout's are not
        assert!(!tool_scratch(&checkout, &checkout.join(".claude").join("worktrees"), &[]));
        assert!(!tool_scratch(&checkout, &checkout.join(".claude").join("skills").join("x"), &[]));
        assert!(!tool_scratch(&checkout, &p("D:/elsewhere/.claude/worktrees/agent-a1b2c3"), &[]));
        // An ordinary worktree beside the checkout
        assert!(!tool_scratch(&checkout, &p("D:/work/app-login"), &[]));
        // The project said its worktrees go in there: then they are the person's
        let chosen = checkout.join(".claude").join("worktrees");
        assert!(!tool_scratch(&checkout, &helper, std::slice::from_ref(&chosen)));
        // A base somewhere else does not change what is inside the scratch place
        assert!(tool_scratch(&checkout, &helper, &[p("D:/trees")]));
    }

    /// The checkout reached by the short form of its folder's name, and the
    /// helper's worktree by the long one (the way CI's runner folder comes
    /// out), are still one checkout and its scratch place. Skipped where the
    /// disk keeps no short names
    #[cfg(windows)]
    #[test]
    fn a_helpers_worktree_is_known_under_either_spelling_of_the_checkout() {
        let root = std::env::temp_dir().join(format!("shikisha-scratch-long-folder-name-{}", std::process::id()));
        let helper = root.join(".claude").join("worktrees").join("agent-a1b2c3");
        std::fs::create_dir_all(&helper).unwrap();
        // Handed to cmd as it is written: quoted again by the usual rules, the
        // path would reach it inside `\"`, which it does not read as quotes
        use std::os::windows::process::CommandExt as _;
        let out = std::process::Command::new("cmd")
            .raw_arg(format!("/c for %I in (\"{}\") do @echo %~sI", root.display()))
            .output()
            .unwrap();
        let short = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
        if short.as_os_str().is_empty() || !short.to_string_lossy().contains('~') {
            let _ = std::fs::remove_dir_all(&root);
            return;
        }
        assert!(tool_scratch(&short, &helper, &[]), "{} and {} were taken for two folders", short.display(), helper.display());
        assert!(!tool_scratch(&short, &root.join("elsewhere"), &[]));
        // A place the project chose, written the long way, still exempts it
        assert!(!tool_scratch(&short, &helper, &[root.join(".claude").join("worktrees")]));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// This process listens nowhere, but it is running: its own name comes
    /// back, and it is the file's name alone -- the row has room for
    /// `node.exe`, and that is what a task manager calls it too
    #[test]
    fn this_programs_own_name_can_be_read() {
        let name = program_of(std::process::id()).expect("no name for the running test");
        assert!(!name.is_empty() && !name.contains(['/', '\\']), "{name:?}");
    }

    #[test]
    fn the_branch_is_read_from_the_file_git_keeps_it_in() {
        let root = tmp("branch");
        let git = root.join(".git");
        std::fs::create_dir_all(&git).unwrap();
        std::fs::write(git.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        assert_eq!(branch_of(&root).as_deref(), Some("main"));
        // A tab is usually opened somewhere inside the repository, not at its root
        let deep = root.join("src").join("inner");
        std::fs::create_dir_all(&deep).unwrap();
        assert_eq!(branch_of(&deep).as_deref(), Some("main"));
        // Slashes in a branch name are part of the name
        std::fs::write(git.join("HEAD"), "ref: refs/heads/feature/keys\n").unwrap();
        assert_eq!(branch_of(&root).as_deref(), Some("feature/keys"));
    }

    #[test]
    fn a_detached_head_says_the_commit_rather_than_nothing() {
        let root = tmp("detached");
        let git = root.join(".git");
        std::fs::create_dir_all(&git).unwrap();
        std::fs::write(git.join("HEAD"), "9f2c1ab7d4e5f60718293a4b5c6d7e8f90a1b2c3\n").unwrap();
        assert_eq!(branch_of(&root).as_deref(), Some("9f2c1ab"));
    }

    #[test]
    fn a_worktree_is_on_its_own_branch_not_the_main_one() {
        // The case that matters most: a worktree per branch is how several
        // agents work in one repository without treading on each other, and
        // reading the main repository's HEAD would show them all the same name
        let root = tmp("worktree");
        let main_git = root.join("main").join(".git");
        std::fs::create_dir_all(main_git.join("worktrees").join("side")).unwrap();
        std::fs::write(main_git.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        std::fs::write(
            main_git.join("worktrees").join("side").join("HEAD"),
            "ref: refs/heads/side-quest\n",
        )
        .unwrap();
        let side = root.join("side");
        std::fs::create_dir_all(&side).unwrap();
        std::fs::write(
            side.join(".git"),
            format!("gitdir: {}\n", main_git.join("worktrees").join("side").display()),
        )
        .unwrap();
        assert_eq!(branch_of(&side).as_deref(), Some("side-quest"));
        assert_eq!(branch_of(&root.join("main")).as_deref(), Some("main"));
    }

    /// Lays out a checkout with one worktree cut from it, the way git does.
    /// Returns the two working folders and the shared git folder
    fn a_repository_with_a_worktree(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let root = tmp(name);
        let main = root.join("main");
        let git = main.join(".git");
        let linked = git.join("worktrees").join("side");
        std::fs::create_dir_all(&linked).unwrap();
        std::fs::write(git.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        std::fs::write(linked.join("HEAD"), "ref: refs/heads/side-quest\n").unwrap();
        // Git writes this relative, pointing back up at the shared folder
        std::fs::write(linked.join("commondir"), "../..\n").unwrap();
        let side = root.join("side");
        std::fs::create_dir_all(&side).unwrap();
        std::fs::write(side.join(".git"), format!("gitdir: {}\n", linked.display())).unwrap();
        (main, side, git)
    }

    #[test]
    fn a_worktree_and_the_checkout_it_came_from_are_one_family() {
        // What the tab list colours as one project. The two folders are not
        // nested in each other and have different branches, so the only thing
        // that can answer is the folder git keeps in common
        let (main, side, _git) = a_repository_with_a_worktree("family");
        assert_eq!(family_of(&side), family_of(&main));
        // The shared folder itself, however this machine spells the way there
        assert!(family_of(&main).is_some_and(|f| f.ends_with(".git")));
        // Deeper inside counts as the same family, as it is the same checkout
        let deep = side.join("src");
        std::fs::create_dir_all(&deep).unwrap();
        assert_eq!(family_of(&deep), family_of(&main));

        // A different repository is a different family, and no repository at
        // all has none
        let elsewhere = tmp("family-elsewhere");
        std::fs::create_dir_all(elsewhere.join(".git")).unwrap();
        assert_ne!(family_of(&elsewhere), family_of(&main));
        assert_eq!(family_of(&tmp("family-plain")), None);
    }

    /// The same folder, spelled two ways, is one project.
    ///
    /// Windows hands the same place out under more than one name: a different
    /// case, and the short `RUNNER~1` form of a long one -- which is what the
    /// build machine's temporary folder is called, and where this was found.
    /// Two tabs that arrived by different spellings looked like two projects,
    /// so they were drawn as strangers and a branch could not find the checkout
    /// it was cut from.
    #[test]
    #[cfg(windows)]
    fn one_folder_spelled_two_ways_is_one_project() {
        let (main, side, _) = a_repository_with_a_worktree("family-spelling");
        let shouted = PathBuf::from(main.display().to_string().to_uppercase());
        assert!(shouted.exists(), "upper case points at the same place");
        assert_ne!(shouted, main, "as spelling, they are different");

        assert_eq!(family_of(&shouted), family_of(&main), "they are not seen as the same family");
        assert_eq!(family_of(&shouted), family_of(&side));
        // And the checkout still knows it is not one of its own branches
        assert!(!is_linked(&shouted), "the main checkout looks like a branch");
        assert!(is_linked(&side));
    }

    /// The same promise where case is not what hands out a second name for one
    /// folder. A link is: someone keeps their projects under a short name that
    /// points at the long one, opens a tab through it, and the branches cut
    /// from that repository have to still be its branches.
    #[test]
    #[cfg(unix)]
    fn one_folder_reached_two_ways_is_one_project() {
        let (main, side, _) = a_repository_with_a_worktree("family-spelling");
        let other = main.with_file_name("by-another-name");
        let _ = std::fs::remove_file(&other);
        std::os::unix::fs::symlink(&main, &other).expect("the link cannot be made");
        assert!(other.exists(), "what the link points to does not exist");
        assert_ne!(other, main, "as spelling, they are different");

        assert_eq!(family_of(&other), family_of(&main), "they are not seen as the same family");
        assert_eq!(family_of(&other), family_of(&side));
        assert!(!is_linked(&other), "the main checkout looks like a branch");
        assert!(is_linked(&side));
    }

    #[test]
    fn a_cut_branch_knows_it_is_not_the_checkout_it_came_from() {
        // What the list marks with a sign of its own: closing a branch that was
        // cut for a piece of work is a different act from closing the project
        let (main, side, _) = a_repository_with_a_worktree("family-linked");
        assert!(is_linked(&side), "it is a branch");
        assert!(!is_linked(&main), "the main checkout is not a branch");
        assert!(!is_linked(&tmp("family-linked-plain")), "not a repository, so not a branch either");
    }

    #[test]
    fn a_worktree_says_which_repository_it_pushes_to() {
        // The linked folder holds a HEAD and not much else -- `config` lives
        // only in the shared one -- so asking the checkout's own folder left
        // every worktree tab without a repository and therefore without a PR
        let (main, side, git) = a_repository_with_a_worktree("family-origin");
        std::fs::write(
            git.join("config"),
            "[remote \"origin\"]\n\turl = https://github.com/styleio/ShikishaTerm.git\n",
        )
        .unwrap();
        assert_eq!(origin_of(&side).as_deref(), Some("styleio/ShikishaTerm"));
        assert_eq!(origin_of(&side), origin_of(&main));
    }

    /// A repository kept on another machine is opened through its network name,
    /// and Windows answers about it in a spelling nothing else accepts: taking
    /// off only `\\?\` left `UNC\nas\...`, and cutting a branch from
    /// that project died with "cannot change to" (2026-09-18, a user's share).
    #[test]
    fn a_repository_on_another_machine_keeps_the_slashes_that_name_it() {
        assert_eq!(
            plain("\\\\?\\UNC\\nas\\projects\\web\\shop".to_string()),
            PathBuf::from("\\\\nas\\projects\\web\\shop"),
        );
        // A folder on a drive of this machine loses the prefix and nothing else
        assert_eq!(plain("\\\\?\\D:\\ShikishaTerm".to_string()), PathBuf::from("D:\\ShikishaTerm"));
        // And a path that was never answered about is left as it is
        assert_eq!(plain("D:\\ShikishaTerm".to_string()), PathBuf::from("D:\\ShikishaTerm"));
        assert_eq!(
            plain("\\\\nas\\projects".to_string()),
            PathBuf::from("\\\\nas\\projects"),
        );
    }

    #[test]
    fn a_path_that_walks_back_up_is_still_the_same_path() {
        let base = PathBuf::from("a").join("b").join("c");
        assert_eq!(tidy(base.join("..").join("..")), PathBuf::from("a"));
        assert_eq!(tidy(base.join(".").join("d")), base.join("d"));
        // Nothing to climb out of, so the climb is part of the answer
        assert_eq!(tidy(PathBuf::from("..").join("x")), PathBuf::from("..").join("x"));
    }

    #[test]
    fn a_folder_that_is_not_in_a_repository_says_nothing() {
        let root = tmp("plain");
        assert_eq!(branch_of(&root), None);
        assert!(!Place::default().known());
    }

    #[test]
    fn a_place_knows_whether_it_has_anything_to_say() {
        assert!(!Place::default().known());
        assert!(Place { branch: Some("main".into()), ..Default::default() }.known());
        assert!(Place { ports: vec![8080], ..Default::default() }.known());
        assert!(Place { pr: Some("#12".into()), ..Default::default() }.known());
    }

    #[test]
    fn a_remote_is_read_however_it_was_written() {
        for url in [
            "https://github.com/styleio/ShikishaTerm.git",
            "https://github.com/styleio/ShikishaTerm",
            "git@github.com:styleio/ShikishaTerm.git",
            "ssh://git@github.com/styleio/ShikishaTerm.git",
        ] {
            assert_eq!(github_path(url).as_deref(), Some("styleio/ShikishaTerm"), "{url}");
        }
        // Somewhere else is not a failure, it is simply not GitHub
        assert_eq!(github_path("https://gitlab.com/group/thing.git"), None);
        assert_eq!(github_path("https://github.com/onlyowner"), None);
        // The same repository, however the address is written
        for same in [
            "https://someone@github.com/owner/thing.git",
            "https://x-access-token:secret@github.com/owner/thing",
            "HTTPS://GitHub.com/owner/thing.git",
            "ssh://git@ssh.github.com:443/owner/thing.git",
            "ssh://git@github.com:22/owner/thing",
            "org-123456@github.com:owner/thing.git",
            "git@github.com:/owner/thing.git",
            "github.com/owner/thing",
        ] {
            assert_eq!(github_path(same).as_deref(), Some("owner/thing"), "{same}");
        }
        // A host that only looks like it is somebody else
        for other in [
            "https://github.com.example.net/owner/thing",
            "https://notgithub.com/owner/thing",
            "git@github.com.example.net:owner/thing",
            "https://example.net/github.com/owner/thing",
            "ftp://github.com/owner/thing",
            "https://github.com@example.net/owner/thing",
        ] {
            assert_eq!(github_path(other), None, "{other}");
        }
        assert_eq!(github_path(""), None);
    }

    #[test]
    fn the_origin_is_taken_from_the_origin_section_and_no_other() {
        let root = tmp("origin");
        let git = root.join(".git");
        std::fs::create_dir_all(&git).unwrap();
        std::fs::write(
            git.join("config"),
            "[remote \"upstream\"]
	url = https://github.com/someone/else.git
             [remote \"origin\"]
	url = git@github.com:styleio/ShikishaTerm.git
",
        )
        .unwrap();
        assert_eq!(origin_of(&root).as_deref(), Some("styleio/ShikishaTerm"));
    }

    #[test]
    fn a_process_tree_that_points_back_at_itself_still_ends() {
        // Process ids get reused, so a parent id can point at something that
        // is now below it. Walking that without a guard never returns
        let children = HashMap::from([(1u32, vec![2u32]), (2, vec![1, 3])]);
        let mut seen = descendants(1, &children);
        seen.sort_unstable();
        assert_eq!(seen, vec![1, 2, 3]);
    }

    /// A dev server whose starting shell has ended is cut off; one whose
    /// parents all still run is not, and neither is one under an id that
    /// came back round to a younger process only by reuse of the number
    #[test]
    fn a_program_whose_starter_ended_is_told_from_one_still_held() {
        // 10 is the top of the tree; 20 and 30 run under it; 40's parent 99
        // has ended; 50's parent id is now a process younger than 50 itself
        let lines = HashMap::from([
            (10u32, (None, 100u64)),
            (20, (Some(10), 200)),
            (30, (Some(20), 300)),
            (40, (Some(99), 400)),
            (41, (Some(40), 410)),
            (60, (Some(10), 900)),
            (50, (Some(60), 500)),
        ]);
        assert!(!cut_off(30, &lines), "a program whose parents all run was taken for cut off");
        assert!(cut_off(41, &lines), "a program whose starter ended was not found");
        assert!(cut_off(50, &lines), "a parent id given to a younger process was taken for the parent");
        // Not in the table at all: nothing is known of it
        assert!(!cut_off(77, &lines));
        // A start the system would not say proves nothing about reuse
        let unknown = HashMap::from([(10u32, (None, 100u64)), (60, (Some(10), 900)), (50, (Some(60), 0))]);
        assert!(!cut_off(50, &unknown));
        // Parents that point back round still end. Not through 1, which on
        // a Unix system is the first process an orphan is handed to
        let ring = HashMap::from([(7u32, (Some(8u32), 5u64)), (8, (Some(7), 5))]);
        assert!(!cut_off(7, &ring));
    }

    /// A cut-off program goes to the tab whose folder it works in: the
    /// deepest folder when tabs are nested, the first tab of a shared one,
    /// and no tab at all when it works somewhere none of them is
    #[test]
    fn a_cut_off_program_goes_to_the_tab_whose_folder_it_works_in() {
        let p = |s: &str| PathBuf::from(crate::local_path(s));
        let folders = vec![(0, p("D:/work/app")), (1, p("D:/work/app/web")), (2, p("D:/work/app/web")), (3, p("D:/other"))];
        assert_eq!(folder_holding(&p("D:/work/app/web/src"), &folders), Some(1));
        assert_eq!(folder_holding(&p("D:/work/app/api"), &folders), Some(0));
        assert_eq!(folder_holding(&p("D:/work/app"), &folders), Some(0));
        assert_eq!(folder_holding(&p("D:/work/application"), &folders), None, "a folder whose name only starts the same was taken for it");
        assert_eq!(folder_holding(&p("D:/elsewhere"), &folders), None);
        assert_eq!(folder_holding::<usize>(&p("D:/other"), &[]), None);
    }

    /// The lookout answers off the thread that asked: nothing on the first
    /// look, then what the process it was asked about costs, by the key it
    /// was asked with. A second question while one is out is not queued
    #[test]
    fn the_lookout_answers_later_by_the_key_it_was_asked_with() {
        let mut lookout = Lookout::start();
        let me = std::process::id();
        lookout.ask(vec![(42, me)], Vec::new());
        lookout.ask(vec![(7, me)], Vec::new());
        let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while lookout.latest().cost.is_empty() {
            assert!(std::time::Instant::now() < until, "no answer came back");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let looked = lookout.latest();
        assert!(looked.cost.get(&42).is_some_and(|u| u.mem > 0), "the process asked about costs nothing");
        assert!(!looked.cost.contains_key(&7), "a question asked while one was out was answered too");
    }

    /// The case itself, on the real machine: a shell starts a listener in the
    /// background and ends. Walking down from any tab no longer reaches the
    /// listener, and it is found by its folder, marked as found that way
    #[cfg(windows)]
    #[test]
    fn a_server_left_running_by_a_shell_that_ended_is_found_by_its_folder() {
        let folder = std::env::temp_dir().join(format!("shikisha-loose-port-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        // `start /b` leaves the listener running when cmd ends
        let listen = "$l=[Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback,0);$l.Start();Start-Sleep 20";
        let status = std::process::Command::new("cmd")
            .args(["/c", "start", "", "/b", "powershell", "-NoProfile", "-Command", listen])
            .current_dir(&folder)
            .status()
            .unwrap();
        assert!(status.success());
        let roots = [(0usize, std::process::id())];
        let folders = [(7usize, folder.clone())];
        let mut found = None;
        for _ in 0..100 {
            if let Some(h) = ports_below(&roots, &folders).remove(&7) {
                found = Some(h);
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        let held = found.expect("a listener whose shell ended was not found by its folder");
        assert!(!held.ports.is_empty());
        assert!(held.ports.iter().all(|p| held.loose.contains(p)), "it was not marked as found by its folder: {held:?}");
        // Ended here rather than left for its sleep to run out
        for (pid, _) in listeners().iter().filter(|(_, ports)| ports.keys().any(|p| held.ports.contains(p))) {
            let _ = std::process::Command::new("taskkill").args(["/F", "/PID", &pid.to_string()]).output();
        }
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn this_machine_is_listening_on_something_and_we_can_see_it() {
        // A listener of our own, so the test does not depend on what else the
        // machine happens to be running -- and so it means the same thing on a
        // system where other accounts' sockets are none of our business
        let held = std::net::TcpListener::bind("127.0.0.1:0").expect("listen");
        let ours = held.local_addr().expect("addr").port();

        let all = listeners();
        assert!(!all.is_empty(), "not a single listening port was read");
        let mine = std::process::id();
        let bound = all.get(&mine).and_then(|ports| ports.get(&ours));
        assert!(bound.is_some(), "the port {ours} opened here does not show in the table");
        // And with the address it was bound on, which is what says it opens
        // there and not at localhost
        assert_eq!(bound.unwrap(), &vec![std::net::IpAddr::from([127, 0, 0, 1])]);
        assert_eq!(open_host(bound.unwrap()).as_deref(), Some("127.0.0.1"));
        for (pid, ports) in &all {
            assert!(*pid > 0 || !ports.is_empty());
            for p in ports.keys() {
                assert!(*p > 0, "port 0 is mixed in");
            }
        }
    }

    #[test]
    fn a_port_bound_to_one_address_is_opened_there_and_not_at_localhost() {
        use std::net::IpAddr;
        let lan: IpAddr = "192.168.1.20".parse().unwrap();
        let v6: IpAddr = "2001:db8::5".parse().unwrap();
        let link: IpAddr = "fe80::1".parse().unwrap();
        // Everywhere, or the IPv6 loopback, or both loopbacks: localhost
        // reaches it
        assert_eq!(open_host(&["0.0.0.0".parse().unwrap()]), None);
        assert_eq!(open_host(&["::".parse().unwrap()]), None);
        assert_eq!(open_host(&["::1".parse().unwrap()]), None);
        assert_eq!(open_host(&["127.0.0.1".parse().unwrap(), "::1".parse().unwrap()]), None);
        assert_eq!(open_host(&[lan, "0.0.0.0".parse().unwrap()]), None);
        // The IPv4 loopback alone: at that address as written, the site the
        // server expects requests from
        assert_eq!(open_host(&["127.0.0.1".parse().unwrap()]).as_deref(), Some("127.0.0.1"));
        assert_eq!(open_host(&[lan, "127.0.0.1".parse().unwrap()]).as_deref(), Some("127.0.0.1"));
        // Only somewhere particular: there
        assert_eq!(open_host(&[lan]).as_deref(), Some("192.168.1.20"));
        assert_eq!(open_host(&[v6, lan]).as_deref(), Some("192.168.1.20"));
        assert_eq!(open_host(&[v6]).as_deref(), Some("[2001:db8::5]"));
        assert_eq!(open_host(&[link, v6]).as_deref(), Some("[2001:db8::5]"));
        assert_eq!(open_host(&[]), None);
    }

    #[test]
    fn our_own_process_is_somewhere_in_the_machine_tree() {
        let children = child_map();
        assert!(!children.is_empty(), "the process list was not read");
        let me = std::process::id();
        assert!(
            children.values().any(|kids| kids.contains(&me)),
            "this process does not show in the parent-child table"
        );
    }
}
