//! The figures that are the player's to choose (the setting `player_figure`): who sits at the
//! wheel of their own bus and walks about for them, here and in the other players' games.
//!
//! A LAN session names a figure by its `.hum` alone, so another player sees it when they have
//! its folder too; [`figure_file`] finds it wherever this installation keeps it.
//!
//! The game has a word for two of them ([`FIGURES`]); any other folder under `Humans` that holds a
//! `player_figure.txt` with a name for the menu is one as well ([`found`]).

use super::cached_type;
use omsi_cfg::player_figure as setting;
use omsi_sim::human::HumanType;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

/// A figure that comes with a folder of its own under `Humans`.
#[derive(Debug, PartialEq, Eq)]
pub struct OwnFigure {
    /// The setting's word for it, for one the content brings its file.
    pub key: &'static str,
    pub name: &'static str,
    /// Its file, from the content folder: what the other players' games are told.
    pub file: &'static str,
}

pub const FIGURES: [OwnFigure; 3] = [
    OwnFigure { key: "j", name: "J (Murder Drones)", file: "Humans/J_MurderDrones/J_MurderDrones.hum" },
    // (the same J in other clothes: a jacket with a fur collar, glasses, cat's ears and tail)
    OwnFigure { key: "jcat", name: "J (Murder Drones), cat outfit", file: "Humans/J_MurderDrones_Cat/J_MurderDrones_Cat.hum" },
    OwnFigure { key: "v", name: "V (Murder Drones)", file: "Humans/Drone/drone_driver.hum" },
];

/// The setting's words that name no figure: whichever is installed (the one
/// `Humans/player_driver.txt` names first), and the map's own driver.
pub const AUTO: &str = "auto";
pub const MAP: &str = "map";

/// The word of the setting `value` stands for: one of the game's, or the file of a figure.
pub fn word(value: &str) -> &'static str {
    let v = value.trim();
    let own = [MAP].into_iter().chain(FIGURES.iter().map(|f| f.key)).find(|k| k.eq_ignore_ascii_case(v));
    own.or_else(|| setting::file(v).map(kept)).unwrap_or(AUTO)
}

/// `s` for as long as the game runs, each once: the few files a player's setting names.
fn kept(s: String) -> &'static str {
    static KEPT: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let mut all = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(k) = all.iter().find(|k| **k == s) {
        return k;
    }
    let k: &'static str = Box::leak(s.into_boxed_str());
    all.push(k);
    k
}

/// The `Humans` folders: the content's, and the one beside the game.
fn humans_dirs() -> Vec<PathBuf> {
    let mut dirs = omsi_cfg::content_dirs("Humans");
    dirs.extend(std::env::current_exe().ok().and_then(|p| Some(p.parent()?.join("Humans"))));
    dirs
}

/// What a figure's folder says in its `player_figure.txt`: the name, and the `.hum` when it names one.
fn named(dir: &Path) -> Option<(String, Option<String>)> {
    let text = omsi_cfg::vfs::read(&dir.join(setting::NAME_FILE)).ok()?;
    let text = String::from_utf8_lossy(&text);
    let mut lines = text.trim_start_matches('\u{feff}').lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with(['#', ';']));
    let name: String = lines.next()?.chars().filter(|c| !c.is_control()).take(60).collect();
    Some((name, lines.next().map(String::from)))
}

/// The figures the content brings besides [`FIGURES`], by their folders' names: looked for once.
fn found() -> &'static [OwnFigure] {
    static FOUND: OnceLock<Vec<OwnFigure>> = OnceLock::new();
    FOUND.get_or_init(|| found_in(&humans_dirs()))
}

fn found_in(dirs: &[PathBuf]) -> Vec<OwnFigure> {
    let mut out: Vec<OwnFigure> = Vec::new();
    for d in dirs {
        for (folder, _) in omsi_cfg::vfs::list_dir(d).unwrap_or_default().into_iter().filter(|e| e.1) {
            let dir = d.join(&folder);
            let Some((name, hum)) = named(&dir) else { continue };
            let hum = hum.or_else(|| {
                let mut all: Vec<String> = omsi_cfg::vfs::list_dir(&dir)?.into_iter().map(|e| e.0.to_string_lossy().into_owned()).collect();
                all.sort();
                all.into_iter().find(|n| n.to_ascii_lowercase().ends_with(".hum"))
            });
            let file = hum.and_then(|h| setting::file(&format!("Humans/{}/{h}", folder.to_string_lossy())));
            let Some(file) = file else {
                log::warn!("{}: no .hum of the player's figure", dir.display());
                continue;
            };
            if FIGURES.iter().map(|f| f.file).chain(out.iter().map(|f| f.file)).any(|f| f.eq_ignore_ascii_case(&file)) {
                continue;
            }
            let file = kept(file);
            out.push(OwnFigure { key: file, name: Box::leak(name.into_boxed_str()), file });
        }
    }
    out.sort_by_key(|f| f.file.to_ascii_lowercase());
    out
}

/// Every figure the player can choose.
fn all() -> impl Iterator<Item = &'static OwnFigure> {
    FIGURES.iter().chain(found())
}

/// The choices of the menu, as the setting's value and the name. One of [`FIGURES`] whose folder
/// has a `player_figure.txt` goes by the name in it.
pub fn choices() -> Vec<(&'static str, &'static str)> {
    static CHOICES: OnceLock<Vec<(&'static str, &'static str)>> = OnceLock::new();
    let make = || {
        let dirs = humans_dirs();
        let own = |f: &OwnFigure| {
            let folder = f.file.split('/').nth(1)?;
            let (name, _) = dirs.iter().find_map(|d| named(&d.join(folder)))?;
            Some(kept(name))
        };
        [(AUTO, "Automatic")]
            .into_iter()
            .chain(all().map(|f| (f.key, own(f).unwrap_or(f.name))))
            .chain([(MAP, "The map's driver")])
            .collect()
    };
    CHOICES.get_or_init(make).clone()
}

/// What was chosen, and the file that makes (looked for once per choice).
static CHOICE: Mutex<(&'static str, Option<Option<PathBuf>>)> = Mutex::new((AUTO, None));

/// Take the setting's `value`; true when that is another choice than before.
pub fn choose(value: &str) -> bool {
    let mut c = CHOICE.lock().unwrap_or_else(|e| e.into_inner());
    let new = word(value);
    if c.0 == new {
        return false;
    }
    *c = (new, None);
    true
}

/// Whether `path` is the player's to choose, and nobody else's to be: one of [`FIGURES`] by its
/// name wherever it lies, or one the content brings.
pub(super) fn is_own(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    FIGURES.iter().any(|f| file_name(f.file).eq_ignore_ascii_case(&name)) || known(path).is_some()
}

fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// The figure that `path` is the file of: by its folder and its name, in whatever
/// installation it lies.
fn known(path: &Path) -> Option<&'static OwnFigure> {
    let p = path.to_string_lossy().replace('\\', "/").to_ascii_lowercase();
    all().find(|f| {
        let file = f.file.to_ascii_lowercase();
        p == file || p.strip_suffix(&file).is_some_and(|before| before.ends_with('/'))
    })
}

/// The file `rel` (from a content folder) on this computer: in the content folders, under `root`,
/// or beside the game.
pub fn figure_file(root: &Path, rel: &str) -> Option<PathBuf> {
    let beside = || std::env::current_exe().ok()?.parent().map(|d| d.join(rel));
    [Some(omsi_cfg::resolve_path(root, rel)), omsi_cfg::find_in_roots(rel).map(|f| f.1)]
        .into_iter()
        .flatten()
        .chain(known(Path::new(rel)).and_then(|_| beside()))
        .find(|p| omsi_cfg::vfs::is_file(p))
}

/// The name the other players' games are told for the figure in `path`: that of the player's own
/// however this installation spells it and wherever it lies, else None (it goes by its content
/// folder like any other).
pub fn shared_name(path: &Path) -> Option<&'static str> {
    known(path).map(|f| f.file)
}

/// The figure the other players' games are told to draw for this player: their own, or the one
/// the map gives them at the wheel (`driver`).
pub fn told(driver: Option<&super::DriverFigure>, root: &Path) -> Option<PathBuf> {
    let ty = own_figure(root).or_else(|| Some(driver?.human_type()))?;
    let path = &ty.def.path;
    Some(shared_name(path).map_or_else(|| path.clone(), Into::into))
}

/// How another player's figure `rel` is drawn here, for the log.
pub fn said(root: &Path, rel: &str) -> String {
    match (rel, figure_file(root, rel)) {
        ("", _) => "one of the map's drivers (their game names no figure)".into(),
        (_, Some(_)) => rel.into(),
        (_, None) => format!("one of the map's drivers: {rel} is not in this game's folders"),
    }
}

/// Whether what the setting's `value` stands for can be had here.
pub fn here(root: &Path, value: &str) -> bool {
    let word = word(value);
    let file = FIGURES.iter().find(|f| f.key == word).map(|f| f.file).or((word.contains('/')).then_some(word));
    file.is_none_or(|f| figure_file(root, f).is_some())
}

/// Those that are here.
pub fn installed(root: &Path) -> Vec<&'static OwnFigure> {
    all().filter(|f| figure_file(root, f.file).is_some()).collect()
}

/// The first line of `Humans/player_driver.txt` that is not a remark.
fn listed(root: &Path) -> Option<String> {
    let mut dirs = omsi_cfg::content_dirs("Humans");
    dirs.push(root.join("Humans"));
    dirs.iter().find_map(|d| omsi_map::ailists::load_list(&d.join("player_driver.txt")).into_iter().find(|l| !l.starts_with(['#', ';', '/'])))
}

/// The file of the player's own figure under the choice `word`; None: the map's driver.
fn file_of(word: &str, root: &Path) -> Option<PathBuf> {
    // (for tests and one run: a full path, or one from a content folder)
    for flag in [std::env::var("J_PLAYER_HUM").ok(), omsi_cfg::flags::OMSI_PLAYER_FIGURE.live_var().ok()] {
        let Some(v) = flag.map(|v| v.trim().to_string()).filter(|v| !v.is_empty()) else { continue };
        if v == "-" || v.eq_ignore_ascii_case("none") {
            return None;
        }
        let by_key = FIGURES.iter().find(|f| f.key.eq_ignore_ascii_case(&v)).map_or(v.as_str(), |f| f.file);
        let found = Some(PathBuf::from(by_key)).filter(|p| p.is_absolute() && omsi_cfg::vfs::exists(p)).or_else(|| figure_file(root, by_key));
        if found.is_none() {
            log::warn!("the player's figure {v}: not found");
        }
        return found;
    }
    if word == MAP {
        return None;
    }
    if let Some(file) = FIGURES.iter().find(|f| f.key == word).map(|f| f.file).or(word.contains('/').then_some(word)) {
        if let Some(p) = figure_file(root, file) {
            return Some(p);
        }
        log::warn!("the player's figure {file} is not here");
    }
    let named = listed(root).and_then(|l| {
        let p = figure_file(root, &l.replace('\\', "/"));
        if p.is_none() {
            log::warn!("the player's figure {l} (player_driver.txt): not found");
        }
        p
    });
    named.or_else(|| FIGURES.iter().find_map(|f| figure_file(root, f.file)))
}

/// The player's own figure, at the wheel and on foot: the one chosen ([`choose`]), so that one can
/// have a character of one's own without every driver of the traffic looking like it. `None` for
/// the map's driver, or when nothing of the kind is installed.
pub fn own_figure(root: &Path) -> Option<Arc<HumanType>> {
    let path = {
        let mut c = CHOICE.lock().unwrap_or_else(|e| e.into_inner());
        let word = c.0;
        c.1.get_or_insert_with(|| {
            let p = file_of(word, root);
            match &p {
                Some(p) => log::info!("the player's figure ({word}): {}", p.display()),
                None => log::info!("the player's figure ({word}): the map's driver"),
            }
            p
        })
        .clone()
    };
    cached_type(&path?)
}

/// Read the figures that are here on a thread of their own: another player may come with one that
/// nobody has had here yet, and reading it on the frame they appear holds that frame up.
pub fn read_ahead(root: &Path) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    let root = root.to_path_buf();
    ONCE.call_once(|| {
        let read = move || {
            for f in installed(&root) {
                if let Some(p) = figure_file(&root, f.file) {
                    cached_type(&p);
                }
            }
        };
        if let Err(e) = std::thread::Builder::new().name("player figures".into()).spawn(read) {
            log::warn!("no thread to read the players' figures ahead: {e}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_setting_names_a_figure_the_map_or_neither() {
        assert_eq!(["j", " V ", "JCat", "MAP", "auto", "", "n"].map(word), ["j", "v", "jcat", MAP, AUTO, AUTO, AUTO]);
        assert_eq!(word("Humans\\J_net\\j.hum"), "Humans/J_net/j.hum");
    }

    #[test]
    fn a_figure_has_one_name_in_every_installation() {
        for p in ["D:\\openOMSI\\Humans\\J_MurderDrones\\J_MurderDrones.hum", "/games/x/humans/j_murderdrones/J_MURDERDRONES.HUM", "Humans/J_MurderDrones/J_MurderDrones.hum"] {
            assert_eq!(shared_name(Path::new(p)), Some("Humans/J_MurderDrones/J_MurderDrones.hum"), "{p}");
        }
        let cat = "Humans/J_MurderDrones_Cat/J_MurderDrones_Cat.hum";
        assert_eq!(shared_name(Path::new(&format!("C:/g/{cat}"))), Some(cat));
        assert_eq!(shared_name(Path::new("C:/g/Humans/Drone/drone_driver.hum")), Some("Humans/Drone/drone_driver.hum"));
        for p in ["C:/g/NoHumans/Drone/drone_driver.hum", "Humans/People/man01.hum", "drone_driver.hum"] {
            assert_eq!(shared_name(Path::new(p)), None, "{p}");
        }
        let own = |n: &str| is_own(Path::new(n));
        assert!(own("a/drone_driver.hum") && own("b/J_MurderDrones.hum") && !own("People/dbc_man04_driver.hum"));
    }

    #[test]
    fn a_folder_that_names_its_figure_is_a_choice() {
        let d = std::env::temp_dir().join(format!("own-figures-{}", std::process::id()));
        let file = |rel: &str, text: &str| {
            let p = d.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        };
        file("J_net/player_figure.txt", "\u{feff}# a remark\r\nJ: żółta kurtka\r\n");
        file("J_net/drone_driver.hum", "");
        file("Coat/player_figure.txt", "J in a raincoat\nb.hum\n");
        file("Coat/a.hum", "");
        file("Coat/b.hum", "");
        file("Empty/player_figure.txt", "nobody\n");
        file("People/man01.hum", "");
        // (that of a word of the game: its name only)
        file("Drone/player_figure.txt", "J\n");
        file("Drone/drone_driver.hum", "");
        let found = found_in(std::slice::from_ref(&d));
        let _ = std::fs::remove_dir_all(&d);
        let got: Vec<_> = found.iter().map(|f| (f.key, f.name)).collect();
        assert_eq!(got, [("Humans/Coat/b.hum", "J in a raincoat"), ("Humans/J_net/drone_driver.hum", "J: żółta kurtka")]);
    }
}
