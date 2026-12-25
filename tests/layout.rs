//! `Cpu` is laid out alike for the machine code (64-bit) and the translated code (wasm32): its
//! own file compiles for wasm32, where its layout assertions run. Needs the wasm32 target, so only
//! with the `translate` feature: the release builds' plain `cargo test` has no such target.
#![cfg(feature = "translate")]

#[test]
fn cpu_layout_holds_on_wasm32() {
    let out = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("libcpu.rlib");
    let status = std::process::Command::new("rustc")
        .args(["--edition", "2024", "--crate-type", "lib", "--crate-name", "cpu", "--target", "wasm32-unknown-unknown", "-o"])
        .arg(&out)
        .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/src/rt/cpu.rs"))
        .status()
        .unwrap();
    assert!(status.success());
}
