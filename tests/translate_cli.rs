//! The `translate` command refuses anything but the US game, and writes nothing.
#![cfg(feature = "translate")]

use std::path::Path;
use std::process::Command;

#[test]
fn another_file_is_refused_and_nothing_is_written() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("cli");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("other.exe"), b"MZ not the game").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_translate")).arg(dir.join("other.exe")).arg(dir.join("out")).output().unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("not the US FCopLAPD.exe"), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(!dir.join("out/game.wasm").exists());
}
