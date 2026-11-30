//! Writes the names of the program's functions, by where each starts, out of
//! the map the linker wrote for a release build.
//!
//! The program is shipped without the names of its functions. When a part of
//! it stops, it writes down where it was (`shikisha_core::stack`), and a
//! place in the program's own file is told by the name this file gives it --
//! so a person's saved diagnostics say which function, not only a number.
//! Run in CI after the build, over the map the build left beside the exe;
//! what it writes goes beside the exe in every download (tools/stage.ps1).
//!
//!     names <map> <names>    read the linker's map, write the names file

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [map, out] = args.as_slice() else {
        eprintln!("usage: names <map> <names>");
        std::process::exit(2);
    };
    let text = match std::fs::read(map) {
        // The map is the linker's, in the machine's own code page: names are ASCII all the same
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(e) => {
            eprintln!("could not read the map {map}: {e}");
            std::process::exit(1);
        }
    };
    let names = match shikisha_core::stack::names_from_map(&text) {
        Ok(names) => names,
        Err(e) => {
            eprintln!("{map}: {e}");
            std::process::exit(1);
        }
    };
    if let Err(e) = std::fs::write(out, &names) {
        eprintln!("could not write {out}: {e}");
        std::process::exit(1);
    }
    println!("{out}: {} functions, {} bytes", names.lines().count().saturating_sub(2), names.len());
}
