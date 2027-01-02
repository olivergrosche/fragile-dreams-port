//! Übersetzungen von Fans, im Format von Riivolution: Ordner in `translations` im Datenordner, jeder mit `riivolution/*.xml` und
//! den Dateien dazu. Das Spiel liest sie an Stelle der Dateien der Disc (`wii_hw::mods`); die entpackte Disc bleibt, wie sie ist.

use crate::words::t;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use wii_dol::{Dol, SectionKind};

/// Höchstens so viel kommt aus einem Archiv.
const MOST: u64 = 2 << 30;

struct Place {
    folder: PathBuf,
    disc: PathBuf,
}
static PLACE: OnceLock<Place> = OnceLock::new();
static LIST: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// Die in diesem Spiel läuft: Ihre Dateien bleiben, solange es sie liest.
static RUNS: Mutex<String> = Mutex::new(String::new());
static ADDED: Mutex<Option<String>> = Mutex::new(None);
static SAID: Mutex<Option<&'static str>> = Mutex::new(None);

/// Sieht nach, welche da sind.
pub fn look(data: &Path, disc: &Path) {
    let place = PLACE.get_or_init(|| Place { folder: data.join("translations"), disc: disc.into() });
    let folders = std::fs::read_dir(&place.folder).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok());
    let mut names: Vec<String> = folders.filter(|name| !name.starts_with('.') && name.trim() == name && is_one(&place.folder.join(name))).collect();
    names.sort();
    *LIST.lock().unwrap() = names;
}

pub fn list() -> Vec<String> {
    LIST.lock().unwrap().clone()
}

/// Der Ordner der gewählten, wenn es ihn noch gibt.
pub fn chosen(name: &str) -> Option<PathBuf> {
    if name.is_empty() {
        return None;
    }
    if !list().iter().any(|one| one == name) {
        eprintln!("[mods] the translation {name} is not there any more");
        return None;
    }
    *RUNS.lock().unwrap() = name.into();
    Some(PLACE.get()?.folder.join(name))
}

/// Die eben hinzugefügte, einmal.
pub fn added() -> Option<String> {
    ADDED.lock().unwrap().take()
}

/// Was aus dem letzten Hinzufügen wurde.
pub fn said() -> Option<&'static str> {
    *SAID.lock().unwrap()
}

/// Packt das Archiv aus und nimmt es auf, wenn es zu diesem Spiel passt.
pub fn add(archive: &Path) {
    let done = take(archive);
    let said = match &done {
        // (Am PC kommt das Spiel erst danach.)
        Ok(name) if cfg!(target_os = "android") => format!("{name}: {}", t("hinzugefügt und gewählt. Gilt ab dem nächsten Start.", "added and chosen. From the next start.")),
        Ok(name) => format!("{name}: {}", t("hinzugefügt und gewählt.", "added and chosen.")),
        Err(why) => why.clone(),
    };
    eprintln!("[mods] {said}");
    *SAID.lock().unwrap() = Some(said.leak());
    *ADDED.lock().unwrap() = done.ok();
}

fn take(archive: &Path) -> Result<String, String> {
    let place = PLACE.get().ok_or("?")?;
    let new = place.folder.join(".new");
    let _ = std::fs::remove_dir_all(&new);
    let done = unpack(archive, &new).and_then(|()| settle(place, &new));
    let _ = std::fs::remove_dir_all(&new);
    done
}

/// Bringt das Ausgepackte an seinen Platz.
fn settle(place: &Place, new: &Path) -> Result<String, String> {
    let nothing = || t("Darin ist keine Übersetzung für Riivolution.", "There is no translation for Riivolution in it.").to_string();
    let root = root(new, 3).ok_or_else(nothing)?;
    match wii_hw::mods::would_do(&place.disc, &root)? {
        (0, _) => return Err(t("Diese Übersetzung ist nicht für die europäische Fassung des Spiels.", "This translation is not for the European version of the game.").into()),
        // (Der Port sichert und speichert nur die Spielstände des Spielers.)
        (_, true) => return Err(t("Das bringt einen eigenen Spielstand mit. So etwas geht hier nicht.", "This brings a save of its own, which does not work here.").into()),
        _ => {}
    }
    let name = name(&root).unwrap_or_else(|| t("Übersetzung", "Translation").into());
    let free = |name: &str| *RUNS.lock().unwrap() != name;
    let name = if free(&name) { name } else { (2..).map(|n| format!("{name} {n}")).find(|name| free(name)).unwrap_or_default() };
    let to = place.folder.join(&name);
    if to.exists() {
        std::fs::remove_dir_all(&to).map_err(|e| e.to_string())?;
    }
    std::fs::rename(&root, &to).map_err(|e| e.to_string())?;
    let mut list = LIST.lock().unwrap();
    if !list.contains(&name) {
        list.push(name.clone());
        list.sort();
    }
    Ok(name)
}

fn riivolution(folder: &Path) -> Option<PathBuf> {
    std::fs::read_dir(folder).ok()?.flatten().find(|e| e.file_name().eq_ignore_ascii_case("riivolution")).map(|e| e.path())
}

fn xml(folder: &Path) -> Option<PathBuf> {
    std::fs::read_dir(riivolution(folder)?).ok()?.flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("xml")))
}

fn is_one(folder: &Path) -> bool {
    xml(folder).is_some()
}

/// Manche Archive haben noch einen Ordner darum.
fn root(folder: &Path, depth: u32) -> Option<PathBuf> {
    if is_one(folder) {
        return Some(folder.into());
    }
    let inside = std::fs::read_dir(folder).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_dir());
    inside.filter(|_| depth > 0).find_map(|p| root(&p, depth - 1))
}

/// Wie sie in Riivolution heißt, als Ordnername.
fn name(root: &Path) -> Option<String> {
    let text = String::from_utf8_lossy(&std::fs::read(xml(root)?).ok()?).into_owned();
    let section = text.split_once("<section")?.1.split_once('>')?.0;
    let name = section.split_once("name=")?.1;
    let quote = name.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    let name: String = name[1..].split(quote).next()?.chars().map(|c| if c.is_alphanumeric() || " -_()".contains(c) { c } else { ' ' }).take(24).collect();
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    (!name.is_empty()).then_some(name)
}

const SEVEN: &[u8] = b"7z\xbc\xaf\x27\x1c";
const ZIP: &[u8] = b"PK\x03\x04";

fn starts_with(file: &Path, magic: &[u8]) -> bool {
    let mut first = vec![0; magic.len()];
    File::open(file).and_then(|mut f| f.read_exact(&mut first)).is_ok() && first == magic
}

#[cfg(any(windows, test))]
pub fn is_archive(file: &Path) -> bool {
    starts_with(file, SEVEN) || starts_with(file, ZIP)
}

/// Der Platz eines Eintrags unter `to`; nichts kommt daneben.
fn inside(to: &Path, name: &str) -> Option<PathBuf> {
    let parts: Vec<&str> = name.split(['/', '\\']).filter(|p| !p.is_empty() && *p != ".").collect();
    (!parts.is_empty() && parts.iter().all(|p| *p != ".." && !p.contains([':', '\0']))).then(|| parts.iter().fold(to.to_path_buf(), |at, part| at.join(part)))
}

fn unpack(archive: &Path, to: &Path) -> Result<(), String> {
    let broken = |e: String| format!("{} ({e})", t("Das Archiv lässt sich nicht auspacken.", "The archive cannot be unpacked."));
    let mut left = MOST;
    let mut write = |name: &str, from: &mut dyn Read| -> std::io::Result<()> {
        let at = inside(to, name).ok_or_else(|| std::io::Error::other(format!("name {name}")))?;
        std::fs::create_dir_all(at.parent().unwrap_or(to))?;
        let mut file = File::create(at)?;
        left -= std::io::copy(&mut from.take(left), &mut file)?;
        if left == 0 { Err(std::io::Error::other("> 2 GB")) } else { file.flush() }
    };
    if starts_with(archive, SEVEN) {
        let mut reader = sevenz_rust2::ArchiveReader::open(archive, sevenz_rust2::Password::empty()).map_err(|e| broken(e.to_string()))?;
        let mut failed = None;
        reader
            .for_each_entries(|entry, from| {
                if !entry.is_directory && let Err(e) = write(&entry.name, from) {
                    failed = Some(e.to_string());
                    return Ok(false);
                }
                Ok(true)
            })
            .map_err(|e| broken(e.to_string()))?;
        return failed.map_or(Ok(()), |e| Err(broken(e)));
    }
    if starts_with(archive, ZIP) {
        let mut all = File::open(archive).map_err(|e| e.to_string()).and_then(|f| zip::ZipArchive::new(f).map_err(|e| e.to_string())).map_err(broken)?;
        for i in 0..all.len() {
            let mut entry = all.by_index(i).map_err(|e| broken(e.to_string()))?;
            let name = entry.name().map_err(|e| broken(e.to_string()))?.into_owned();
            if !entry.is_dir() {
                write(&name, &mut entry).map_err(|e| broken(e.to_string()))?;
            }
        }
        return Ok(());
    }
    Err(t("Das ist kein Archiv (.7z oder .zip).", "This is not an archive (.7z or .zip).").into())
}

/// Ihr `main.dol`, wenn darin nur Daten anders sind: Der Code ist der, aus dem der Port gemacht ist, und ein anderer liefe nicht mit.
pub fn program(folder: &Path, own: &Dol) -> Option<Dol> {
    let theirs = Dol::parse(std::fs::read(find_program(folder, 3)?).ok()?).ok()?;
    let same = theirs.entry == own.entry
        && theirs.sections.len() == own.sections.len()
        && theirs.sections.iter().zip(&own.sections).all(|(a, b)| a.address == b.address && a.size == b.size && (a.kind == SectionKind::Data || theirs.section_bytes(a) == own.section_bytes(b)));
    eprintln!("[mods] main.dol: {}", if same { "only data differs, used" } else { "its code differs, not used" });
    same.then_some(theirs)
}

fn find_program(folder: &Path, depth: u32) -> Option<PathBuf> {
    let own = folder.join("main.dol");
    if own.is_file() {
        return Some(own);
    }
    let inside = std::fs::read_dir(folder).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_dir());
    inside.filter(|_| depth > 0).find_map(|p| find_program(&p, depth - 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_of_an_archive_lands_beside_its_folder() {
        let to = Path::new("t");
        assert_eq!(inside(to, "a/./b\\c"), Some(to.join("a").join("b").join("c")));
        assert!(["../a", "a/../../b", "C:/a", "..\\a", "", "/"].iter().all(|name| inside(to, name).is_none()));
        assert_eq!(inside(to, "/etc/x"), Some(to.join("etc").join("x")));
    }

    #[test]
    fn a_zip_is_unpacked_and_named_as_riivolution_names_it() {
        let home = std::env::temp_dir().join(format!("fd-mods-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        let archive = home.join("a.zip");
        let mut zip = zip::ZipWriter::new(File::create(&archive).unwrap());
        zip.start_file("Um/riivolution/x.XML", zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(b"<wiidisc version=\"1\"><options><section name=\"Meine: Fassung/2\"><option/></section></options></wiidisc>").unwrap();
        zip.finish().unwrap();
        assert!(is_archive(&archive));
        unpack(&archive, &home.join("neu")).unwrap();
        let root = root(&home.join("neu"), 3).unwrap();
        assert_eq!((root.file_name().unwrap().to_str(), name(&root).as_deref()), (Some("Um"), Some("Meine Fassung 2")));
        std::fs::write(&archive, b"Rar!").unwrap();
        assert!(!is_archive(&archive) && unpack(&archive, &home.join("neu")).is_err());
        std::fs::remove_dir_all(&home).unwrap();
    }
}
