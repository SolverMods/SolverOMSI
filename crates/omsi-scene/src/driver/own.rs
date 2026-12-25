//! The figures that are the player's to choose (the setting `player_figure`): who sits at the
//! wheel of their own bus and walks about for them, here and in the other players' games.
//!
//! A LAN session names a figure by its `.hum` alone, so another player sees it when they have
//! its folder too; [`figure_file`] finds it wherever this installation keeps it.

use super::cached_type;
use omsi_sim::human::HumanType;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// A figure that comes with a folder of its own under `Humans`.
#[derive(Debug, PartialEq, Eq)]
pub struct OwnFigure {
    /// The setting's word for it.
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

/// The word of the setting `value` stands for.
pub fn word(value: &str) -> &'static str {
    let v = value.trim();
    [MAP].into_iter().chain(FIGURES.iter().map(|f| f.key)).find(|k| k.eq_ignore_ascii_case(v)).unwrap_or(AUTO)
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

/// Whether `name` (a file's, in small letters) is that of one of [`FIGURES`].
pub(super) fn is_own(name: &str) -> bool {
    FIGURES.iter().any(|f| file_name(f.file).eq_ignore_ascii_case(name))
}

fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// The figure of [`FIGURES`] that `path` is the file of: by its folder and its name, in whatever
/// installation it lies.
fn known(path: &Path) -> Option<&'static OwnFigure> {
    let p = path.to_string_lossy().replace('\\', "/").to_ascii_lowercase();
    FIGURES.iter().find(|f| {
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

/// The name the other players' games are told for the figure in `path`: that of [`FIGURES`]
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
    FIGURES.iter().find(|f| f.key == word(value)).is_none_or(|f| figure_file(root, f.file).is_some())
}

/// Those of [`FIGURES`] that are here.
pub fn installed(root: &Path) -> Vec<&'static OwnFigure> {
    FIGURES.iter().filter(|f| figure_file(root, f.file).is_some()).collect()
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
    if let Some(f) = FIGURES.iter().find(|f| f.key == word) {
        if let Some(p) = figure_file(root, f.file) {
            return Some(p);
        }
        log::warn!("the player's figure {}: {} is not here", f.name, f.file);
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
        assert!(is_own("drone_driver.hum") && is_own("j_murderdrones.hum") && !is_own("dbc_man04_driver.hum"));
    }
}
