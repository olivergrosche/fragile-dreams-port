//! `fd-code [SPIELORDNER] [ZIEL]`, mit `FD_NDK=NDK/toolchains/llvm/prebuilt/windows-x86_64` für Android: baut die Bibliothek mit dem Spielcode.
use fd_code::{Result, library, stamp, translate};
use std::path::Path;
use wii_library::compile;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let game = Path::new(args.first().map_or("../game", |s| s));
    let folder = Path::new(args.get(1).map_or("../data/code", |s| s));
    if library(folder).exists() {
        println!("{} ist aktuell", library(folder).display());
        return Ok(());
    }
    let source = folder.join("source");
    println!("{:#?}", translate(game, &source)?);
    let android = std::env::var_os("FD_NDK").map(|ndk| {
        let rustc = std::process::Command::new("rustc").args(["--print", "sysroot"]).output().ok()?;
        let rustc = Path::new(String::from_utf8(rustc.stdout).ok()?.trim()).join("bin/rustc.exe");
        compile::Toolchain::for_android(&rustc, ndk.into())
    });
    let toolchain = match android.map(|made| made.ok_or("kein Rust für Android")).transpose()?.or_else(compile::Toolchain::installed) {
        Some(own) => own,
        None => wii_library::toolchain::get(folder.parent().unwrap_or(folder), &|_| {})?,
    };
    println!("{}", toolchain.version);
    compile::compile(&toolchain, stamp(), &source, folder, compile::jobs(), &|done| eprintln!("{:3.0} %", done * 100.0))?;
    println!("{}", library(folder).display());
    Ok(())
}
