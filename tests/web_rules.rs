//! What the browser does not have must be asked of `host`: an upstream change that uses `std`
//! for it on the browser's path would fail only when played.

use std::path::{Path, PathBuf};

/// Built for the desktop or Android only, or never reached in a browser.
const NATIVE_ONLY: [&str; 4] = ["window.rs", "sample.rs", "dualsense.rs", "android_pad.rs"];

fn files() -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out)
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p)
            }
        }
    }
    let mut out = vec![PathBuf::from("src/rt.rs")];
    walk(Path::new("src/platform"), &mut out);
    out.retain(|p| !NATIVE_ONLY.iter().any(|n| p.ends_with(n)));
    out
}

fn forbid(what: &str, uses: impl Fn(&str) -> bool) {
    let mut found = Vec::new();
    for f in files() {
        let text = std::fs::read_to_string(&f).unwrap();
        for (n, line) in text.lines().take_while(|l| !l.contains("#[cfg(test)]")).enumerate() {
            if !line.trim_start().starts_with("//") && uses(line) {
                found.push(format!("{}:{}: {}", f.display(), n + 1, line.trim()));
            }
        }
    }
    assert!(found.is_empty(), "{what} must come from host:\n{}", found.join("\n"));
}

#[test]
fn the_clock_comes_from_host() {
    forbid("the clock", |l| l.contains("std::time") && (l.contains("Instant") || l.contains("SystemTime")));
}

#[test]
fn threads_come_from_host() {
    forbid("threads", |l| ["std::thread::spawn", "std::thread::sleep", "std::thread::Builder", "std::thread::yield_now"].iter().any(|s| l.contains(s)));
}

#[test]
fn files_come_from_host() {
    // (a path's `exists` and the like find nothing in a browser)
    forbid("files", |l| ["std::fs", ".exists()", ".is_dir()", ".is_file()"].iter().any(|s| l.contains(s)));
}
