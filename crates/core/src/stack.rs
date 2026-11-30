//! Where a thread of this program is: the functions it is inside of, from
//! the innermost out.
//!
//! "The work part has not answered for forty seconds" says that something
//! is wrong and not what. What says it is where the thread stands: inside
//! the system's call that reads a folder, or waits for a program to end, or
//! for an answer from the network -- and, above that, which of this
//! program's own functions asked. That is read here, from another thread,
//! the moment the watchdog finds a part stopped (`crate::watchdog`), and
//! written down as names and numbers. None of the thread's memory is kept:
//! not what it was working on, only where.
//!
//! A function of the system's is told by its name, which the system's own
//! files carry. The program itself is shipped without the names of its
//! functions, so a release carries them in a file of its own beside it
//! (`SHIKISHA-TERM.names`, made from the linker's map by `names_from_map`
//! when the release is built), and one of this program's functions is told
//! by the name that file gives it. Without that file -- a build made for
//! trying things out -- or with one of another build, it is told by its
//! place in the program's file.

/// The most functions told, from the innermost out
#[cfg_attr(not(all(windows, target_arch = "x86_64")), allow(dead_code))]
const MOST: usize = 64;

/// The number the system knows the calling thread by; 0 where it has none
/// this module can use
pub fn this_thread() -> u32 {
    #[cfg(windows)]
    // SAFETY: a plain question of the system
    unsafe {
        windows_sys::Win32::System::Threading::GetCurrentThreadId()
    }
    #[cfg(not(windows))]
    0
}

/// Where the thread `thread` is, as text, a function a line. Empty where it
/// cannot be read: another kind of machine, a thread that is gone, or the
/// reading given up on
pub fn of(thread: u32) -> Vec<String> {
    told_all(&places(thread))
}

/// The same as the places themselves, for somebody who asks often and
/// names each place once
pub fn places(thread: u32) -> Vec<u64> {
    #[cfg(all(windows, target_arch = "x86_64"))]
    {
        native::places(thread)
    }
    #[cfg(not(all(windows, target_arch = "x86_64")))]
    {
        let _ = thread;
        Vec::new()
    }
}

/// Places in the program, as text: the program's own by the names beside
/// it, read once for all of them
pub fn told_all(places: &[u64]) -> Vec<String> {
    #[cfg(all(windows, target_arch = "x86_64"))]
    {
        native::told_all(places)
    }
    #[cfg(not(all(windows, target_arch = "x86_64")))]
    {
        places.iter().map(|place| format!("{place:#x}")).collect()
    }
}

/// The first line of a names file
const NAMES_HEAD: &str = "# The functions of SHIKISHA-TERM.exe, each by where it starts: made from the linker's map of the build with the same stamp";

/// How far past where the nearest function starts a place may be and still
/// be in it: further than that is past the last function, or in what the
/// map names no function for
#[cfg_attr(not(all(windows, target_arch = "x86_64")), allow(dead_code))]
const NAMES_REACH: u32 = 0x10_0000;

/// The names file for a build, out of the map its linker wrote (`/MAP`):
/// the build's stamp, then each function's start, in hex from where the
/// program is laid, and its name as the source writes it.
///
/// Every function the map names is kept -- the program's, the libraries',
/// Rust's own -- since any of them can be where a part stopped; what is cut
/// is the type arguments a name is filled in with (`::<..>`), which make a
/// name of a line long and the file many times its size, and say nothing a
/// person reading where a part stopped needs. Where several names share a
/// start (the linker keeps one copy of functions made the same), the first
/// is kept
pub fn names_from_map(map: &str) -> Result<String, String> {
    let header = |what: &str| map.lines().take(40).find_map(|l| l.trim().strip_prefix(what).map(|r| r.trim().to_string()));
    let stamp = header("Timestamp is ").and_then(|r| r.split_whitespace().next().map(str::to_string)).filter(|s| u32::from_str_radix(s, 16).is_ok()).ok_or("the map says no stamp (\"Timestamp is\")")?;
    let base = header("Preferred load address is ").and_then(|h| u64::from_str_radix(&h, 16).ok()).ok_or("the map says no address the program is laid at")?;
    let mut all: Vec<(u32, String)> = Vec::new();
    for line in map.lines() {
        let mut word = line.split_whitespace();
        let (Some(at), Some(symbol), Some(address), Some(kind)) = (word.next(), word.next(), word.next(), word.next()) else {
            continue;
        };
        // `0001:00008600  <name>  0000000140009600 f  <object>`: a function
        if kind != "f" || !at.contains(':') {
            continue;
        }
        let Some(rva) = u64::from_str_radix(address, 16).ok().and_then(|a| a.checked_sub(base)).and_then(|r| u32::try_from(r).ok()) else {
            continue;
        };
        if rva == 0 {
            continue;
        }
        all.push((rva, said_as_written(symbol)));
    }
    if all.is_empty() {
        return Err("the map names no function".into());
    }
    // Stable: of names that share a start, the one the map gives first stays first
    all.sort_by_key(|(rva, _)| *rva);
    all.dedup_by_key(|(rva, _)| *rva);
    let mut out = format!("{NAMES_HEAD}\nstamp {}\n", stamp.to_lowercase());
    for (rva, name) in all {
        out.push_str(&format!("{rva:x} {name}\n"));
    }
    Ok(out)
}

/// A function's name as the compiler wrote it, as the source writes it:
/// without the compiler's own marks, and without the type arguments it was
/// filled in with. A name that is not Rust's (the C runtime's, Windows' own
/// libraries') is kept as it is
fn said_as_written(symbol: &str) -> String {
    // A piece Microsoft's compiler cuts out of a function -- what runs as it
    // is left by a panic (`?dtor$3@?0?<the function>@4HA`) -- by the function
    if let Some(rest) = symbol.strip_prefix('?')
        && let Some((piece, inner)) = rest.split_once("@?0?")
    {
        let piece = piece.split('$').next().unwrap_or(piece);
        let inner = inner.rsplit_once('@').map_or(inner, |(inner, _)| inner);
        return format!("{} ({piece})", said_as_written(inner));
    }
    let out =without_type_arguments(&format!("{:#}", rustc_demangle::demangle(symbol)));
    // One line each, and none of a length nobody reads
    let out: String = out.split_whitespace().collect::<Vec<_>>().join(" ");
    match out.char_indices().nth(300) {
        Some((cut, _)) => format!("{}..", &out[..cut]),
        None => out,
    }
}

/// A name without the type arguments it was filled in with (`::<..>`)
fn without_type_arguments(whole: &str) -> String {
    let mut out = String::with_capacity(whole.len());
    let mut rest = whole;
    while let Some(i) = rest.find("::<") {
        out.push_str(&rest[..i]);
        // To the `>` that closes it: one of an arrow (`fn() -> T`) closes nothing
        let (mut depth, mut end, mut last) = (0i32, rest.len(), ' ');
        for (k, c) in rest[i + 2..].char_indices() {
            match c {
                '<' => depth += 1,
                '>' if last != '-' => {
                    depth -= 1;
                    if depth == 0 {
                        end = i + 2 + k + 1;
                        break;
                    }
                }
                _ => {}
            }
            last = c;
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// The name and how far into it, for each place given as where it is from
/// the start of the program, out of a names file -- only if the file is of
/// the build with `stamp`. Read line by line: the file is a few megabytes,
/// and none of it is kept past this
#[cfg_attr(not(all(windows, target_arch = "x86_64")), allow(dead_code))]
fn named_in(file: impl std::io::BufRead, stamp: u32, places: &[u32]) -> Result<Vec<Option<(String, u32)>>, String> {
    let mut lines = file.lines();
    if lines.next().and_then(Result::ok).as_deref() != Some(NAMES_HEAD) {
        return Err("not a names file".into());
    }
    let theirs = lines.next().and_then(Result::ok).and_then(|l| l.strip_prefix("stamp ").and_then(|s| u32::from_str_radix(s.trim(), 16).ok()));
    if theirs != Some(stamp) {
        return Err("of another build".into());
    }
    // The places in order, each given the last function that starts at or before it
    let mut order: Vec<usize> = (0..places.len()).collect();
    order.sort_by_key(|&i| places[i]);
    let mut found: Vec<Option<(String, u32)>> = vec![None; places.len()];
    let (mut next, mut before): (usize, Option<(u32, String)>) = (0, None);
    let give = |upto: usize, before: &Option<(u32, String)>, found: &mut Vec<Option<(String, u32)>>| {
        if let Some((starts, name)) = before {
            let into = places[order[upto]] - starts;
            if into < NAMES_REACH {
                found[order[upto]] = Some((name.clone(), into));
            }
        }
    };
    for line in lines {
        let Ok(line) = line else { break };
        let Some((at, name)) = line.split_once(' ') else { continue };
        let Ok(starts) = u32::from_str_radix(at, 16) else { continue };
        while next < order.len() && places[order[next]] < starts {
            give(next, &before, &mut found);
            next += 1;
        }
        if next == order.len() {
            break;
        }
        before = Some((starts, name.to_string()));
    }
    while next < order.len() {
        give(next, &before, &mut found);
        next += 1;
    }
    Ok(found)
}

#[cfg(all(windows, target_arch = "x86_64"))]
mod native {
    use super::MOST;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU8, Ordering};
    use windows_sys::Win32::Foundation::{CloseHandle, FreeLibrary, HANDLE, HMODULE};
    use windows_sys::Win32::System::Diagnostics::Debug::{CONTEXT, GetThreadContext, ReadProcessMemory, RtlLookupFunctionEntry, RtlVirtualUnwind, UNW_FLAG_NHANDLER};
    use windows_sys::Win32::System::LibraryLoader::{GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GetModuleFileNameW, GetModuleHandleExW};
    use windows_sys::Win32::System::Memory::{MEMORY_BASIC_INFORMATION, VirtualQuery};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenThread, ResumeThread, SuspendThread, THREAD_GET_CONTEXT, THREAD_QUERY_INFORMATION, THREAD_SUSPEND_RESUME};

    /// The registers that say where a thread is and how to step out of it
    const WHERE: u32 = 0x0010_0003;
    /// How long the reading may take before the thread is let go on without it
    const GIVEN: std::time::Duration = std::time::Duration::from_millis(1500);

    // Where the reading stands. The thread is held still exactly once, by
    // the reader, and let go exactly once: by the reader when it is done, or
    // by whoever asked when the reader is held up -- and which of the two is
    // settled by who moves this on from HELD. Nobody lets go of a thread
    // that is not held, and nobody holds one after the asker has given up
    const NOT_BEGUN: u8 = 0;
    const HOLDING: u8 = 1;
    const HELD: u8 = 2;
    const LETTING_GO: u8 = 3;
    const DONE: u8 = 4;
    const GIVEN_UP: u8 = 5;

    /// The thread is held still while it is read, and a thread held still
    /// keeps whatever it holds -- the lock on the memory everybody
    /// allocates from, for one. So nothing is allocated while it is held:
    /// what is needed is made before. And the reading is done by a thread
    /// of its own, which whoever asked waits for only so long: if the held
    /// thread has the one lock the reading itself needs, the reader would
    /// wait for it for ever, with the thread it is waiting for held still
    /// by itself. Then whoever asked lets the thread go on, and does without
    pub fn places(thread: u32) -> Vec<u64> {
        if thread == 0 || thread == super::this_thread() {
            return Vec::new();
        }
        // SAFETY: a thread of this process, opened to be held and read; the handle is closed below
        let handle = unsafe { OpenThread(THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_INFORMATION, 0, thread) };
        if handle.is_null() {
            return Vec::new();
        }
        let handle = handle as usize;
        let state = Arc::new(AtomicU8::new(NOT_BEGUN));
        let (tx, rx) = std::sync::mpsc::channel::<Vec<u64>>();
        let reader = {
            let state = state.clone();
            std::thread::Builder::new().name("shikisha-stack".into()).spawn(move || {
                let mut found = Vec::with_capacity(MOST);
                // SAFETY: zeroes are a context to be filled in, and the box keeps it lined up as the system wants
                let mut context: Box<CONTEXT> = Box::new(unsafe { std::mem::zeroed() });
                context.ContextFlags = WHERE;
                let handle = handle as HANDLE;
                // Begun too late, after whoever asked stopped waiting: the thread is not touched
                if state.compare_exchange(NOT_BEGUN, HOLDING, Ordering::SeqCst, Ordering::SeqCst).is_err() {
                    return;
                }
                // SAFETY: the handle is open for as long as the state says the reader may use it;
                // from the hold to the letting go nothing is allocated
                unsafe {
                    if SuspendThread(handle) == u32::MAX {
                        state.store(DONE, Ordering::SeqCst);
                        let _ = tx.send(found);
                        return;
                    }
                    state.store(HELD, Ordering::SeqCst);
                    let held = || state.load(Ordering::SeqCst) == HELD;
                    if GetThreadContext(handle, &mut *context) != 0 {
                        // Its stack, from where it stands to the top: a step
                        // that leads outside it is not taken
                        let mut region: MEMORY_BASIC_INFORMATION = std::mem::zeroed();
                        let top = match VirtualQuery(context.Rsp as *const _, &mut region, std::mem::size_of::<MEMORY_BASIC_INFORMATION>()) {
                            0 => 0,
                            _ => region.BaseAddress as u64 + region.RegionSize as u64,
                        };
                        while found.len() < MOST && held() {
                            let (at, stack) = (context.Rip, context.Rsp);
                            if at == 0 || stack < 8 || stack + 8 > top {
                                break;
                            }
                            found.push(at);
                            let mut base = 0u64;
                            let entry = RtlLookupFunctionEntry(at, &mut base, std::ptr::null_mut());
                            // The looking up is where a reader can be held up: whoever asked
                            // may have let the thread go on meanwhile, and what was read of it is stale
                            if !held() {
                                break;
                            }
                            if entry.is_null() {
                                // A function that keeps nothing on the stack: where it goes back to is on top
                                let (mut back, mut got) = (0u64, 0usize);
                                if ReadProcessMemory(GetCurrentProcess(), stack as *const _, &mut back as *mut u64 as *mut _, 8, &mut got) == 0 || got != 8 {
                                    break;
                                }
                                context.Rip = back;
                                context.Rsp = stack + 8;
                            } else {
                                let (mut data, mut frame) = (std::ptr::null_mut(), 0u64);
                                RtlVirtualUnwind(UNW_FLAG_NHANDLER, base, at, entry, &mut *context, &mut data, &mut frame, std::ptr::null_mut());
                            }
                            // Out of a function, the stack is further up, never back down
                            if context.Rsp <= stack {
                                break;
                            }
                        }
                    }
                    match state.compare_exchange(HELD, LETTING_GO, Ordering::SeqCst, Ordering::SeqCst) {
                        Ok(_) => {
                            ResumeThread(handle);
                            state.store(DONE, Ordering::SeqCst);
                        }
                        // Whoever asked let it go on, part of the way through: nothing of what was read is told
                        Err(_) => return,
                    }
                }
                let _ = tx.send(found);
            })
        };
        // SAFETY (for every close below): the handle was opened above, and is closed only once the
        // state says the reader will not use it again
        let close = || unsafe { CloseHandle(handle as HANDLE) };
        if reader.is_err() {
            close();
            return Vec::new();
        }
        if let Ok(found) = rx.recv_timeout(GIVEN) {
            close();
            return found;
        }
        loop {
            match state.load(Ordering::SeqCst) {
                // Not begun: it never will be
                NOT_BEGUN => {
                    if state.compare_exchange(NOT_BEGUN, GIVEN_UP, Ordering::SeqCst, Ordering::SeqCst).is_ok() {
                        close();
                        return Vec::new();
                    }
                }
                // Held, and the reader held up: the thread goes on, and the reader stops at its next step
                HELD => {
                    if state.compare_exchange(HELD, GIVEN_UP, Ordering::SeqCst, Ordering::SeqCst).is_ok() {
                        // SAFETY: held by the reader, once, and let go here, once
                        unsafe { ResumeThread(handle as HANDLE) };
                        close();
                        return Vec::new();
                    }
                }
                // Done in the moment the waiting ended: what it read is on its way
                DONE => {
                    let found = rx.recv_timeout(std::time::Duration::from_millis(200)).unwrap_or_default();
                    close();
                    return found;
                }
                // Being held, or being let go, this instant
                _ => std::thread::sleep(std::time::Duration::from_millis(1)),
            }
        }
    }

    /// A value out of a file of the program as it is laid out in memory
    ///
    /// SAFETY: `base + at` has to be inside a file the system has laid out and is keeping there
    unsafe fn read<T: Copy>(base: u64, at: u64) -> T {
        unsafe { std::ptr::read_unaligned((base + at) as *const T) }
    }

    /// The function of a system's file that `place` is in, by the names the
    /// file itself gives out, and how far into it
    fn named(base: u64, place: u64) -> Option<(String, u64)> {
        // SAFETY: `base` is where the system laid a file out, kept there by whoever calls;
        // every place read is checked against the file's own size
        unsafe {
            if read::<u16>(base, 0) != 0x5a4d {
                return None;
            }
            let head = read::<u32>(base, 0x3c) as u64;
            if head > 0x1000 {
                return None;
            }
            // Only the kind of file a 64-bit program is made of
            if read::<u32>(base, head) != 0x4550 || read::<u16>(base, head + 24) != 0x20b {
                return None;
            }
            let size = read::<u32>(base, head + 24 + 56) as u64;
            let (names_at, names_len) = (read::<u32>(base, head + 24 + 112) as u64, read::<u32>(base, head + 24 + 116) as u64);
            if names_at == 0 || names_at + 40 > size {
                return None;
            }
            let count = read::<u32>(base, names_at + 0x18) as u64;
            let (functions, names, numbers) = (read::<u32>(base, names_at + 0x1c) as u64, read::<u32>(base, names_at + 0x20) as u64, read::<u32>(base, names_at + 0x24) as u64);
            let all = read::<u32>(base, names_at + 0x14) as u64;
            if count > 100_000 || all > 200_000 || names + count * 4 > size || numbers + count * 2 > size || functions + all * 4 > size {
                return None;
            }
            let mut best: Option<(u64, u64)> = None;
            for i in 0..count {
                let number = read::<u16>(base, numbers + i * 2) as u64;
                if number >= all {
                    continue;
                }
                let starts = read::<u32>(base, functions + number * 4) as u64;
                // One that only points at another file's is not a function here
                let pointer = starts >= names_at && starts < names_at + names_len;
                if !pointer && starts <= place && best.is_none_or(|(b, _)| starts > b) {
                    best = Some((starts, read::<u32>(base, names + i * 4) as u64));
                }
            }
            let (starts, name) = best?;
            // Far into a function the file gives no name for
            if place - starts > 0x4000 || name >= size {
                return None;
            }
            let mut said = String::new();
            for k in 0..200u64 {
                if name + k >= size {
                    break;
                }
                match read::<u8>(base, name + k) {
                    0 => break,
                    c => said.push(c as char),
                }
            }
            Some((said, place - starts))
        }
    }

    pub fn told(place: u64) -> String {
        let mut module: HMODULE = std::ptr::null_mut();
        // The file is kept where it is until it has been read: asked for
        // this way, the system counts one more user of it, given back below
        // SAFETY: asked by a place inside it
        let found = unsafe { GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, place as *const u16, &mut module) };
        if found == 0 || module.is_null() {
            return format!("{place:#x}");
        }
        let mut name = [0u16; 512];
        // SAFETY: the room given is the room there is
        let len = unsafe { GetModuleFileNameW(module, name.as_mut_ptr(), name.len() as u32) } as usize;
        let whole = String::from_utf16_lossy(&name[..len.min(name.len())]);
        // The file's own name: where it is kept says who the person is
        let file = whole.rsplit(['\\', '/']).next().unwrap_or(&whole).to_string();
        let base = module as u64;
        let at = place.saturating_sub(base);
        let said = match named(base, at) {
            Some((function, into)) => format!("{file}!{function}+{into:#x}"),
            None => format!("{file}+{at:#x}"),
        };
        // SAFETY: the one use counted above
        unsafe { FreeLibrary(module) };
        said
    }

    pub fn told_all(places: &[u64]) -> Vec<String> {
        let mut said: Vec<String> = places.iter().map(|&place| told(place)).collect();
        // SAFETY: the program's own file, laid out for as long as it runs
        let base = unsafe { windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null()) } as u64;
        if base == 0 {
            return said;
        }
        // Its stamp and its size, out of its own header
        // SAFETY: the header of the program's own file, which the system laid out
        let (stamp, size) = unsafe {
            let head = read::<u32>(base, 0x3c) as u64;
            (read::<u32>(base, head + 8), read::<u32>(base, head + 24 + 56) as u64)
        };
        let own: Vec<(usize, u32)> = places
            .iter()
            .enumerate()
            .filter(|(_, p)| **p > base && **p < base + size)
            .map(|(i, p)| (i, (p - base) as u32))
            .collect();
        if own.is_empty() {
            return said;
        }
        let Some(file) = std::env::current_exe().ok().map(|exe| exe.with_extension("names")) else {
            return said;
        };
        let exe = std::env::current_exe().ok().and_then(|e| e.file_name().map(|n| n.to_string_lossy().into_owned())).unwrap_or_default();
        // No file: a build made for trying things out, told by place as it is
        let Ok(open) = std::fs::File::open(&file) else {
            return said;
        };
        let rvas: Vec<u32> = own.iter().map(|(_, rva)| *rva).collect();
        match super::named_in(std::io::BufReader::new(open), stamp, &rvas) {
            Ok(names) => {
                for ((i, _), name) in own.iter().zip(names) {
                    if let Some((name, into)) = name {
                        said[*i] = format!("{exe}!{name}+{into:#x}");
                    }
                }
            }
            // Said where it is read, so a place without its name is not taken for one the file lacks
            Err(why) => {
                for (i, _) in &own {
                    said[*i] = format!("{} (the names beside the program: {why})", said[*i]);
                }
            }
        }
        said
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A thread that is waiting is found waiting: inside the system, with
    /// this program's own functions above it. And the thread goes on after
    #[test]
    fn a_waiting_thread_is_found_where_it_waits() {
        let (tx, rx) = std::sync::mpsc::channel::<u32>();
        let (go, wait) = std::sync::mpsc::channel::<()>();
        let waiting = std::thread::spawn(move || {
            let _ = tx.send(this_thread());
            // Held up here until told to go on
            let _ = wait.recv();
            7
        });
        let thread = rx.recv().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(200));
        let found = of(thread);
        let _ = go.send(());
        assert_eq!(waiting.join().unwrap(), 7, "the thread did not go on after it was read");
        #[cfg(all(windows, target_arch = "x86_64"))]
        {
            assert!(found.len() >= 3, "{found:?}");
            // Innermost, the system's own waiting, told by its name
            assert!(found[0].to_lowercase().starts_with("ntdll.dll!"), "{found:?}");
            // ...and further out, this program
            let me = std::env::current_exe().unwrap().file_name().unwrap().to_string_lossy().into_owned();
            assert!(found.iter().any(|f| f.starts_with(&me)), "this program is not in it: {found:?}");
            // No folder of anybody's is in a place's name
            assert!(!found.iter().any(|f| f.split('!').next().is_some_and(|file| file.contains('\\') || file.contains('/'))), "{found:?}");
        }
        #[cfg(not(all(windows, target_arch = "x86_64")))]
        assert!(found.is_empty());
        // A thread cannot hold itself still to be read
        assert!(of(this_thread()).is_empty());
    }

    /// A map the linker wrote becomes the names of the functions by where
    /// each starts, and a place is told by the function it is in
    #[test]
    fn a_place_is_named_by_the_map_of_its_build() {
        let map = " SHIKISHA_TERM

 Timestamp is 6afd3bd0 (Wed Nov 18 14:46:56 2026)

 Preferred load address is 0000000140000000

 Start         Length     Name                   Class
 0001:00000000 03d2ff50H .text                   CODE

  Address         Publics by Value              Rva+Base               Lib:Object

 0000:00000000       __guard_fids_table         0000000000000000     <absolute>
 0001:00008740       _RNvNtCs3x9PcXf7iGO_13SHIKISHA_TERM4snip10drop_frame 0000000140009740 f   SHIKISHA_TERM.0rwpsvgvl4npwafku7nw9nxbt.0tl3s32.rcgu.o
 0001:00008600       _RNvNtCs3x9PcXf7iGO_13SHIKISHA_TERM4snip10copy_image 0000000140009600 f   SHIKISHA_TERM.0rwpsvgvl4npwafku7nw9nxbt.0tl3s32.rcgu.o
 0001:00008600       _ZN4core3ptr13drop_in_place17h0123456789abcdefE 0000000140009600 f   SHIKISHA_TERM.0rwpsvgvl4npwafku7nw9nxbt.0tl3s32.rcgu.o
 0001:040203e0       memcpy                     00000001440213e0 f   libvcruntime:memcpy.obj
 0002:00000010       a_table_of_data            0000000144100010     SHIKISHA_TERM.0rwpsvgvl4npwafku7nw9nxbt.0tl3s32.rcgu.o
 0001:00285be9       _tlgEnableCallback         0000000140286be9 f i libwebview2_com_sys-0:loader_impl.obj
";
        let names = names_from_map(map).unwrap();
        let lines: Vec<&str> = names.lines().collect();
        assert_eq!(lines[0], NAMES_HEAD);
        assert_eq!(lines[1], "stamp 6afd3bd0");
        // In order of where they start; of two at one start the first the map gives; no data
        assert_eq!(&lines[2..], ["9600 SHIKISHA_TERM::snip::copy_image", "9740 SHIKISHA_TERM::snip::drop_frame", "286be9 _tlgEnableCallback", "40213e0 memcpy"], "{names}");
        let read = |stamp: u32, places: &[u32]| named_in(std::io::Cursor::new(names.clone()), stamp, places);
        let found = read(0x6afd3bd0, &[0x40213e0 + 0x20, 0x9600, 0x97a0, 0x100, 0x40213e0 + NAMES_REACH]).unwrap();
        assert_eq!(found[0], Some(("memcpy".to_string(), 0x20)));
        assert_eq!(found[1], Some(("SHIKISHA_TERM::snip::copy_image".to_string(), 0)));
        assert_eq!(found[2], Some(("SHIKISHA_TERM::snip::drop_frame".to_string(), 0x60)));
        // Before the first function, and far past the last: no name
        assert_eq!((found[3].clone(), found[4].clone()), (None, None));
        // The names of another build are not given out
        assert!(read(0x6afd3bd1, &[0x9600]).is_err());
        assert!(named_in(std::io::Cursor::new("9600 a\n"), 0x6afd3bd0, &[0x9600]).is_err());
        // A map without a stamp, or without any function, makes no file
        assert!(names_from_map(&map.replace("Timestamp is", "Time")).is_err());
        assert!(names_from_map(" Timestamp is 6afd3bd0 (x)\n Preferred load address is 0000000140000000\n").is_err());
    }

    /// The type arguments a name is filled in with are cut, and only they
    #[test]
    fn a_name_is_said_without_what_it_was_filled_in_with() {
        assert_eq!(said_as_written("_ZN4core3ptr13drop_in_place17h0123456789abcdefE"), "core::ptr::drop_in_place");
        // A piece cut out of a function, by the function
        assert_eq!(said_as_written("?dtor$3@?0?_ZN4core3ptr13drop_in_place17h0123456789abcdefE@4HA"), "core::ptr::drop_in_place (dtor)");
        // A C++ name is kept as it is
        assert_eq!(said_as_written("?Get@internal@@YAXH@Z"), "?Get@internal@@YAXH@Z");
        assert_eq!(without_type_arguments("std::thread::spawn::<A, B>::{closure#0}"), "std::thread::spawn::{closure#0}");
        assert_eq!(without_type_arguments("a::b::<fn() -> u8>::c"), "a::b::c");
        assert_eq!(without_type_arguments("a::<b::<C>>"), "a");
        assert_eq!(without_type_arguments("<alloc::vec::Vec<u8> as core::ops::Drop>::drop"), "<alloc::vec::Vec<u8> as core::ops::Drop>::drop");
        // Not closed: the rest is dropped, not taken for the name
        assert_eq!(without_type_arguments("a::<b"), "a");
        assert!(said_as_written(&"a".repeat(400)).ends_with(".."));
    }

    /// A thread that is busy is read over and over and goes on every time:
    /// held once and let go once, however the reading and the waiting for
    /// it fall together
    #[test]
    fn a_busy_thread_goes_on_after_every_reading() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
        let (stop, turns) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicU64::new(0)));
        let (tx, rx) = std::sync::mpsc::channel::<u32>();
        let busy = {
            let (stop, turns) = (stop.clone(), turns.clone());
            std::thread::spawn(move || {
                let _ = tx.send(this_thread());
                let mut kept = Vec::new();
                while !stop.load(Ordering::Relaxed) {
                    // Allocating all the while, so it is often found holding the lock on the memory
                    kept.push(vec![0u8; 64]);
                    if kept.len() > 256 {
                        kept.clear();
                    }
                    turns.fetch_add(1, Ordering::Relaxed);
                }
            })
        };
        let thread = rx.recv().unwrap();
        for _ in 0..300 {
            let _ = places(thread);
        }
        let before = turns.load(Ordering::Relaxed);
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert!(turns.load(Ordering::Relaxed) > before, "the thread was left held still");
        stop.store(true, Ordering::Relaxed);
        busy.join().unwrap();
        // A thread that is gone is not read, and nothing is the worse for asking
        assert!(places(thread).is_empty() || cfg!(all(windows, target_arch = "x86_64")));
    }
}
