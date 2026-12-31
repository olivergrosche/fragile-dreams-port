//! Compiles the translated source and links it into one library, with nothing but the Rust compiler and the linker
//! that comes in it: the player has no other tools. Cargo is not used either: there is nothing to resolve.
//!
//! The library exports one symbol. (The compiler would export every function, and a Windows library has room for 65,535:
//! the game has more.) What is compiled stays until the library is made, so a set-up cut short goes on where it was.

use crate::{EXPORT, Result, Stamp};
use liblzma::read::XzDecoder;
use wii_recomp::codegen::LIBRARY;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The library's half of `wii-runtime`.
const RUNTIME: [(&str, &str); 7] = [
    ("lib.rs", include_str!("../../runtime/src/lib.rs")),
    ("cpu.rs", include_str!("../../runtime/src/cpu.rs")),
    ("mem.rs", include_str!("../../runtime/src/mem.rs")),
    ("module.rs", include_str!("../../runtime/src/module.rs")),
    ("ps.rs", include_str!("../../runtime/src/ps.rs")),
    ("shared.rs", include_str!("../../runtime/src/shared.rs")),
    ("table.rs", include_str!("../../runtime/src/table.rs")),
];

/// A Rust compiler, by the folder it is installed in.
#[derive(Clone)]
pub struct Toolchain {
    pub sysroot: PathBuf,
    /// As it says it: what one version compiled is of no use to another.
    pub version: String,
    /// Run before the compiler with its command line, as cargo's `RUSTC_WRAPPER`: a compile cache.
    pub wrapper: Option<OsString>,
    pub profile: Option<Profile>,
    /// The folder of Android's NDK for this system (`toolchains/llvm/prebuilt/*`), to make the library for arm64
    /// Android with it instead of for this system. The compiler needs Rust's standard library for that too.
    pub android: Option<PathBuf>,
    /// On Android itself, where no Rust compiler is made for the system: what starts one that is made for musl.
    pub loader: Option<Loader>,
}

/// musl's own loader, which starts programs a system without musl does not know how to start.
#[derive(Clone, Debug)]
pub struct Loader {
    pub program: PathBuf,
    /// The folder of the libraries the compiler has not got with it (`libgcc_s.so.1`).
    pub libraries: PathBuf,
}

/// Which functions and branches of the game run, for the compiler to put together what does and keep the rest away.
#[derive(Clone, Debug)]
pub enum Profile {
    /// Makes a library that counts them, and writes the counts every few seconds (`LLVM_PROFILE_FILE` says where). Not on Windows.
    Count,
    /// The counts of some runs, put together by `llvm-profdata merge`.
    Use(PathBuf),
}

impl Profile {
    /// The counts that a port has in its program, as an `.xz` file: left in `folder`, for the compiler to read.
    pub fn unpack(xz: &[u8], folder: &Path) -> Result<Profile> {
        let file = folder.join("game.profdata");
        std::io::copy(&mut XzDecoder::new(xz), &mut std::fs::File::create(&file)?)?;
        Ok(Profile::Use(file))
    }
}

/// Writes the counts from a thread of its own. LLVM's way is as the program ends, and it ends with `_exit`, which runs nothing.
const COUNTS: &str = r#"#![no_std]
use core::ffi::{c_char, c_void};
unsafe extern "C" {
    fn __llvm_profile_initialize_file();
    fn __llvm_profile_get_filename() -> *const c_char;
    fn __llvm_profile_write_file() -> i32;
    fn pthread_create(thread: *mut usize, how: *const c_void, run: extern "C" fn(*mut c_void) -> *mut c_void, with: *mut c_void) -> i32;
    fn sleep(seconds: u32) -> u32;
    fn unlink(path: *const c_char) -> i32;
}
extern "C" fn write(_: *mut c_void) -> *mut c_void {
    loop {
        unsafe {
            sleep(1);
            // (it writes after what the file has: 800 MB a minute of copies)
            unlink(__llvm_profile_get_filename());
            __llvm_profile_write_file();
            sleep(2);
        }
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn wii_counts() {
    let mut thread = 0;
    unsafe {
        __llvm_profile_initialize_file();
        pthread_create(&mut thread, core::ptr::null(), write, core::ptr::null_mut());
    }
}
#[used]
#[unsafe(link_section = ".init_array")]
static AT_THE_START: extern "C" fn() = wii_counts;
"#;

/// The system the program is for, as the Rust compiler calls it.
pub const TARGET: &str = if cfg!(windows) {
    "x86_64-pc-windows-gnu"
} else if cfg!(target_os = "android") {
    "aarch64-unknown-linux-musl"
} else if cfg!(target_arch = "aarch64") {
    "aarch64-unknown-linux-gnu"
} else {
    "x86_64-unknown-linux-gnu"
};
/// As the program's (`.cargo/config.toml`, which a recomp has too).
const CPU: &str = if cfg!(target_arch = "x86_64") { "x86-64-v3" } else { "generic" };
const EXE: &str = std::env::consts::EXE_SUFFIX;

/// The oldest version taken from the player's machine: the one the program is tried with.
const OLDEST: (u32, u32) = (1, 100);

/// Android's name for what the library is for, its oldest version, and a processor every phone of the last years outdoes.
const ANDROID: &str = "aarch64-linux-android";
const ANDROID_API: &str = "31";
const ANDROID_CPU: &str = "cortex-a78";

impl Toolchain {
    /// The compiler in `rustc`'s installation, making the library for arm64 Android with the NDK's libraries in `ndk`.
    pub fn for_android(rustc: &Path, ndk: PathBuf) -> Option<Toolchain> {
        let ask = |what: &[&str]| {
            let said = quiet(rustc).args(what).stdin(Stdio::null()).output().ok().filter(|said| said.status.success())?;
            Some(String::from_utf8(said.stdout).ok()?.trim().to_string())
        };
        Some(Toolchain { version: ask(&["--version"])?, sysroot: ask(&["--print", "sysroot"])?.into(), wrapper: None, profile: None, android: Some(ndk), loader: None })
    }

    fn target(&self) -> &'static str {
        if self.android.is_some() { ANDROID } else { TARGET }
    }

    /// The compiler already on this machine, if it has all that is needed: in the path, or where Rust's installer puts
    /// it (which is not in the path of a program opened from the desktop).
    pub fn installed() -> Option<Toolchain> {
        let homes = [std::env::var_os("CARGO_HOME").map(PathBuf::from), std::env::home_dir().map(|home| home.join(".cargo"))];
        let places = homes.into_iter().flatten().map(|home| home.join("bin"));
        std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
            .chain(places)
            .map(|folder| folder.join(format!("rustc{EXE}")))
            .filter(|rustc| rustc.is_file())
            .find_map(|rustc| Toolchain::of(&rustc))
    }

    fn of(rustc: &Path) -> Option<Toolchain> {
        let ask = |what: &[&str]| {
            let said = quiet(rustc).args(what).stdin(Stdio::null()).output().ok().filter(|said| said.status.success())?;
            Some(String::from_utf8(said.stdout).ok()?.trim().to_string())
        };
        let version = ask(&["--version"])?;
        if release(&version)? < OLDEST {
            return None;
        }
        let toolchain = Toolchain { sysroot: ask(&["--print", "sysroot"])?.into(), version, wrapper: None, profile: None, android: None, loader: None };
        toolchain.whole().then_some(toolchain)
    }

    /// Whether it has the standard library for this system and the linker (a distribution's may not).
    fn whole(&self) -> bool {
        let libraries = self.libraries().join("lib");
        let std = std::fs::read_dir(&libraries).is_ok_and(|list| list.flatten().any(|f| f.file_name().to_string_lossy().starts_with("libstd-")));
        let windows = !cfg!(windows) || libraries.join("self-contained/libkernel32.a").exists();
        std && windows && self.linker().exists() && self.sysroot.join("bin").join(format!("rustc{EXE}")).exists()
    }

    fn rustc(&self) -> Command {
        let rustc = self.sysroot.join("bin").join(format!("rustc{EXE}"));
        let mut command = self.start(self.wrapper.as_ref().map_or(rustc.as_path(), Path::new));
        if self.loader.is_some() {
            // (It would look for itself where the loader is.)
            command.arg("--sysroot").arg(&self.sysroot);
        }
        if self.wrapper.is_some() {
            command.arg(rustc);
        }
        // (`--edition=2024` in one: sccache takes the 2024 apart for a second source file, and keeps nothing)
        command.args(["--edition=2024", "--emit", "link", "--cap-lints", "allow", "-C", "opt-level=2", "-C", "strip=none"]);
        command.args(["-C", "codegen-units=1"]); // (11-20 % less CPU time: the pieces are small, and run side by side)
        // A panic in it ends the program (`wii_runtime::shared`).
        command.args(["-C", &format!("target-cpu={}", if self.android.is_some() { ANDROID_CPU } else { CPU }), "-C", "panic=abort", "-C", "force-unwind-tables=yes"]);
        match &self.profile {
            Some(Profile::Count) => drop(command.arg("-Cprofile-generate")),
            Some(Profile::Use(file)) => drop(command.arg(joined("-Cprofile-use=", file))),
            None => {}
        }
        command
    }

    fn start(&self, program: &Path) -> Command {
        let Some(loader) = &self.loader else { return quiet(program) };
        let mut command = Command::new(&loader.program);
        let folders = std::env::join_paths([self.sysroot.join("lib"), loader.libraries.clone()]).unwrap_or_default();
        command.env_remove("LD_PRELOAD").env_remove("LD_LIBRARY_PATH").arg("--library-path").arg(folders).arg(program);
        command
    }

    fn libraries(&self) -> PathBuf {
        self.sysroot.join("lib/rustlib").join(TARGET)
    }

    fn linker(&self) -> PathBuf {
        if let Some(ndk) = self.android.as_ref().filter(|_| self.loader.is_none()) {
            return ndk.join("bin").join(format!("ld.lld{EXE}"));
        }
        self.libraries().join("bin").join(format!("rust-lld{EXE}"))
    }
}

/// How many compilers to run at once.
pub fn jobs() -> usize {
    std::thread::available_parallelism().map_or(4, |n| n.get())
}

/// Makes the library of this `stamp` in `folder` from the source in `source`. `progress` is told how much is done, from 0 to 1.
pub fn compile(toolchain: &Toolchain, stamp: Stamp, source: &Path, folder: &Path, jobs: usize, progress: &(dyn Fn(f32) + Sync)) -> Result<PathBuf> {
    let version: String = toolchain.version.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '.').collect();
    let objects = folder.join(format!("{stamp}-{version}"));
    std::fs::create_dir_all(objects.join("runtime"))?;
    for (name, text) in RUNTIME {
        std::fs::write(objects.join("runtime").join(name), text)?;
    }
    let mut parts = Vec::new();
    for entry in std::fs::read_dir(source)? {
        let name = entry?.file_name().to_string_lossy().into_owned();
        if let Some(part) = name.strip_suffix(".rs").filter(|_| name != LIBRARY) {
            parts.push(part.to_string());
        }
    }
    parts.sort();

    let build = Build { toolchain, objects: &objects };
    // Without the folder in it, which has the stamp in its name: with it, each stamp's was another, and the compile cache
    // missed every part, which are compiled against it.
    let nowhere = format!("--remap-path-prefix={}=", objects.display());
    build.one("wii_runtime", &objects.join("runtime/lib.rs"), "rlib", &["--cfg", "game_code", &nowhere])?;
    // The tables and the library's own copies of the runtime and of Rust's: what the parts call besides each other.
    let tables = build.one("game_library", &source.join(LIBRARY), "staticlib", &[])?;
    let (next, done) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let made = Mutex::new(Vec::new());
    let failed = Mutex::new(None);
    std::thread::scope(|scope| {
        for _ in 0..jobs.max(1) {
            scope.spawn(|| {
                while let Some(part) = parts.get(next.fetch_add(1, Ordering::Relaxed)) {
                    match build.one(part, &source.join(part).with_extension("rs"), "rlib", &[]) {
                        Ok(file) => made.lock().unwrap().push(file),
                        Err(e) => {
                            failed.lock().unwrap().get_or_insert(e);
                            next.store(parts.len(), Ordering::Relaxed);
                        }
                    }
                    progress((done.fetch_add(1, Ordering::Relaxed) + 1) as f32 / parts.len() as f32);
                }
            });
        }
    });
    if let Some(e) = failed.into_inner().unwrap() {
        return Err(e);
    }
    let mut made = made.into_inner().unwrap();
    made.sort();
    if matches!(toolchain.profile, Some(Profile::Count)) {
        let source = objects.join("counts.rs");
        std::fs::write(&source, COUNTS)?;
        made.push(build.one("wii_counts", &source, "rlib", &[])?);
        // What counts: Rust's linking adds it, and this one is made without it.
        let mut list = std::fs::read_dir(toolchain.libraries().join("lib"))?.flatten().map(|f| f.path());
        let counter = list.find(|f| {
            f.extension().is_some_and(|kind| kind == "rlib") && f.file_stem().is_some_and(|name| name.to_string_lossy().starts_with("libprofiler_builtins-"))
        });
        made.push(counter.ok_or("this compiler cannot count what runs")?);
    }

    let (partial, library) = (objects.join("library"), stamp.library(folder));
    link(toolchain, &objects, &tables, &made, &partial)?;
    std::fs::rename(&partial, &library)?;
    std::fs::remove_dir_all(&objects)?;
    Ok(library)
}

struct Build<'a> {
    toolchain: &'a Toolchain,
    objects: &'a Path,
}

impl Build<'_> {
    /// Compiles one crate, unless an earlier run did.
    fn one(&self, name: &str, source: &Path, kind: &str, more: &[&str]) -> Result<PathBuf> {
        let file = |folder: &Path| match kind {
            "staticlib" if cfg!(windows) && self.toolchain.android.is_none() => folder.join(format!("{name}.lib")),
            "staticlib" => folder.join(format!("lib{name}.a")),
            _ => folder.join(format!("lib{name}.rlib")),
        };
        let done = file(self.objects);
        if done.exists() {
            return Ok(done);
        }
        // Made apart and moved when whole: what a cut leaves half written is not taken for done.
        let partial = self.objects.join(format!("{name}-partial"));
        std::fs::create_dir_all(&partial)?;
        let mut rustc = self.toolchain.rustc();
        rustc.args(["--crate-name", name, "--crate-type", kind, "--target", self.toolchain.target()]).args(more);
        rustc.arg("--out-dir").arg(&partial).arg("-L").arg(self.objects).arg(source);
        if name != "wii_runtime" {
            rustc.arg("--extern").arg(joined("wii_runtime=", &self.objects.join("libwii_runtime.rlib")));
        }
        run(&mut rustc, name)?;
        let made = [file(&partial), partial.join(format!("lib{name}.a"))].into_iter().find(|f| f.exists());
        std::fs::rename(made.ok_or_else(|| format!("the compiler left no {name}"))?, &done)?;
        std::fs::remove_dir_all(&partial)?;
        Ok(done)
    }
}

fn link(toolchain: &Toolchain, objects: &Path, tables: &Path, parts: &[PathBuf], out: &Path) -> Result<()> {
    // In a file: a Windows command line has no room for them.
    let mut arguments: Vec<OsString> = ["-shared", "--gc-sections", "-u", EXPORT, "-o"].map(Into::into).into();
    arguments.push(out.into());
    if matches!(toolchain.profile, Some(Profile::Count)) {
        arguments.extend(["-u", "wii_counts"].map(Into::into));
    }
    let windows = cfg!(windows) && toolchain.android.is_none();
    if windows {
        let exports = objects.join("exports.def");
        std::fs::write(&exports, format!("EXPORTS\n{EXPORT}\n"))?;
        let own = toolchain.libraries().join("lib/self-contained");
        arguments.extend(["-m", "i386pep", "--dynamicbase", "--high-entropy-va", "--nxcompat", "-e", "DllMainCRTStartup"].map(Into::into));
        arguments.extend([own.join("dllcrt2.o").into(), exports.into(), joined("-L", &own)]);
    } else {
        let exports = objects.join("exports.txt");
        std::fs::write(&exports, format!("{{ global: {EXPORT}; local: *; }};\n"))?;
        arguments.extend(["--eh-frame-hdr", "-z", "relro", "-z", "now"].map(Into::into));
        // What a profile says that runs most, together.
        arguments.extend(["-z", "keep-text-section-prefix"].map(Into::into));
        arguments.push(joined("--version-script=", &exports));
    }
    if let Some(ndk) = &toolchain.android {
        let system = ndk.join("sysroot/usr/lib").join(ANDROID).join(ANDROID_API);
        arguments.extend(["-m", "aarch64linux", "-z", "noexecstack", "-z", "max-page-size=16384", "--hash-style=both", "-soname", "libgamecode.so"].map(Into::into));
        arguments.extend([joined("-L", &system), system.join("crtbegin_so.o").into()]);
    }
    arguments.push("--start-group".into());
    arguments.push(tables.into());
    arguments.extend(parts.iter().map(Into::into));
    if windows {
        let system = ["mingwex", "mingw32", "msvcrt", "gcc", "gcc_eh", "kernel32", "ntdll", "user32", "userenv", "ws2_32", "dbghelp", "synchronization"];
        arguments.extend(system.map(|name| format!("-l{name}").into()));
    }
    if let Some(ndk) = &toolchain.android {
        // The compiler's own functions and the unwinder that Rust's standard library asks for.
        let clang = std::fs::read_dir(ndk.join("lib/clang"))?.flatten().map(|f| f.path().join("lib/linux")).find(|f| f.exists()).ok_or("the NDK has no clang libraries")?;
        arguments.extend([clang.join("libclang_rt.builtins-aarch64-android.a").into(), clang.join("aarch64/libunwind.a").into()]);
    }
    arguments.push("--end-group".into());
    if let Some(ndk) = &toolchain.android {
        arguments.extend(["-lc", "-lm", "-ldl", "-llog"].map(Into::into));
        arguments.push(ndk.join("sysroot/usr/lib").join(ANDROID).join(ANDROID_API).join("crtend_so.o").into());
    }
    let list = objects.join("link.txt");
    let quoted = |a: &OsString| format!("\"{}\"\n", a.to_string_lossy().replace('\\', "\\\\").replace('"', "\\\""));
    std::fs::write(&list, arguments.iter().map(quoted).collect::<String>())?;
    let mut linker = toolchain.start(&toolchain.linker());
    if toolchain.android.is_none() || toolchain.loader.is_some() {
        linker.args(["-flavor", "gnu"]);
    }
    run(linker.arg(joined("@", &list)), "the linker")
}

/// A command that opens no console window on Windows.
fn quiet(program: &Path) -> Command {
    #[allow(unused_mut)]
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// The first two numbers of `rustc 1.100.1 (20ddd0171 2026-11-25)`.
fn release(version: &str) -> Option<(u32, u32)> {
    let mut numbers = version.split(' ').nth(1)?.split('.');
    Some((numbers.next()?.parse().ok()?, numbers.next()?.parse().ok()?))
}

fn joined(option: &str, path: &Path) -> OsString {
    let mut joined = OsString::from(option);
    joined.push(path);
    joined
}

fn run(command: &mut Command, what: &str) -> Result<()> {
    let done = command.stdin(Stdio::null()).output().map_err(|e| format!("{:?}: {e}", command.get_program()))?;
    if !done.status.success() {
        let said = String::from_utf8_lossy(&done.stderr);
        return Err(format!("{what}: {}\n{}", done.status, said.chars().take(4000).collect::<String>()).into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_is_read_from_what_the_compiler_says() {
        assert_eq!(release("rustc 1.100.1 (20ddd0171 2026-11-25)"), Some((1, 100)));
        assert_eq!(release("rustc 1.102.0-nightly (abc 2026-12-20)"), Some((1, 102)));
        assert_eq!(release("something else"), None);
    }
}
