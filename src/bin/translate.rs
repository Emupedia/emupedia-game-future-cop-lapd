//! `translate <FCopLAPD.exe> <out dir>`: the US game's code as a WebAssembly module, with what
//! the runtime needs to use it. Only the US version; nothing is written on any failure. The
//! output is made from the EXE: never commit or publish it apart from the built site.

use fcop::discover::{Code, Program};
use fcop::image::{Image, load_functions};
use fcop::smc::Smc;
use fcop::translate::{Options, Translated, slot_table, translate};
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let [exe, out] = &args[..] else {
        eprintln!("usage: translate <FCopLAPD.exe> <out dir>");
        return ExitCode::from(2);
    };
    match run(exe, out) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("translate: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(exe: &Path, out: &Path) -> Result<(), String> {
    let data = std::fs::read(exe).map_err(|e| format!("{}: {e}", exe.display()))?;
    if fcop::ver::of_exe(&data).is_none_or(|v| v.name != "US") {
        return Err(format!("{}: not the US FCopLAPD.exe (SHA-256 {})", exe.display(), fcop::ver::VERSIONS[0].sha256));
    }
    let img = Image::load(exe).map_err(|e| format!("{}: {e}", exe.display()))?;
    let ranges = load_functions();
    let mut code = Code::new(&img);
    let prog = Program::build(&mut code, &ranges);
    let smc = Smc::find(&prog, &mut code);
    let hooks: Vec<u32> = fcop::platform::HOOKS.iter().map(|&(a, _)| a.at()).collect();
    let t = translate(&prog, &smc, &mut code, &hooks, &Options::default()).map_err(|e| e.to_string())?;
    if !t.report.missing.is_empty() {
        return Err(format!("instructions not supported: {:?}", t.report.missing));
    }
    std::fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let locals: String = t.report.locals.iter().map(|(a, n)| format!("{a:#x} {n}\n")).collect();
    for (name, bytes) in [("game.wasm", t.wasm.clone()), ("game.json", description(&t)), ("slots.bin", slot_table(&t)), ("report.txt", report(&t).into_bytes()), ("locals.txt", locals.into_bytes())] {
        std::fs::write(out.join(name), bytes).map_err(|e| format!("{name}: {e}"))?;
    }
    print!("{}", report(&t));
    Ok(())
}

/// `{"slots": {"<address>": slot}, "foreign": slot, "hooked": [[address, slot]]}`
fn description(t: &Translated) -> Vec<u8> {
    let slots: serde_json::Map<String, serde_json::Value> = t.slots.iter().map(|(a, s)| (a.to_string(), (*s).into())).collect();
    serde_json::to_vec(&serde_json::json!({ "slots": slots, "foreign": t.foreign_slot, "hooked": t.hooked })).expect("json")
}

fn report(t: &Translated) -> String {
    let r = &t.report;
    let mut s = String::new();
    let _ = writeln!(s, "{} functions, {} instructions, {} hooked", r.functions, r.instructions, t.hooked.len());
    let _ = writeln!(s, "module {:.1} MB, most locals in a function {}", t.wasm.len() as f64 / 1e6, r.max_locals);
    let _ = writeln!(s, "jump tables {}, proven complete {}", r.tables, r.proven);
    let _ = writeln!(s, "functions whose blocks cannot nest (run as a loop over their blocks): {}", r.tangled.len());
    for a in &r.tangled {
        let _ = writeln!(s, "  {a:#x}");
    }
    s
}
