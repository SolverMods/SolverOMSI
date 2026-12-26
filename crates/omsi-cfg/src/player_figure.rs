//! The setting `player_figure` when it names a figure by its file: one of those the content brings
//! itself (`Humans/<folder>` with a [`NAME_FILE`]), not one the game has a word for.
//!
//! In `settings.cfg` such a choice stands on a line of its own ([`FILE_KEY`]) with
//! `player_figure=auto`: a launcher or a game that knows only the words keeps the line as it is
//! and takes the automatic choice.

/// Says that the figure in its folder is the player's to choose: its name in the menu, and below
/// it, when the folder holds several, the `.hum` meant.
pub const NAME_FILE: &str = "player_figure.txt";

pub const FILE_KEY: &str = "player_figure_file";

/// `v` as such a file, `Humans/<folder>/<name>.hum`; None: it is one of the setting's words.
pub fn file(v: &str) -> Option<String> {
    let p = v.trim().replace('\\', "/");
    let parts: Vec<&str> = p.split('/').collect();
    let fits = parts.len() == 3
        && p.len() <= 200
        && parts[0].eq_ignore_ascii_case("Humans")
        && parts.iter().all(|s| !s.trim_matches(['.', ' ']).is_empty())
        && p.to_ascii_lowercase().ends_with(".hum")
        && !p.contains([':', '|', '='])
        && !p.chars().any(char::is_control);
    fits.then_some(p)
}

/// The setting's lines for `value`, a word or a file.
pub fn lines(value: &str) -> String {
    match file(value) {
        Some(f) => format!("player_figure=auto\n{FILE_KEY}={f}\n"),
        None => format!("player_figure={value}\n{FILE_KEY}=\n"),
    }
}

/// The setting after a line of it (`key`: `player_figure` or [`FILE_KEY`]) when it was `now`:
/// None to leave it. The two lines come in either order.
pub fn after(now: &str, key: &str, value: &str) -> Option<String> {
    match file(value) {
        Some(f) => Some(f),
        None if key == FILE_KEY => None,
        None => (file(now).is_none() || !value.trim().eq_ignore_ascii_case("auto"))
            .then(|| value.trim().to_ascii_lowercase()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_figures_file_is_one() {
        assert_eq!(
            file(" Humans\\J_net\\drone_driver.hum ").as_deref(),
            Some("Humans/J_net/drone_driver.hum")
        );
        for v in [
            "",
            "auto",
            "j",
            "map",
            "N",
            "Humans/x.hum",
            "Humans/../x.hum",
            "Vehicles/a/x.hum",
            "Humans/a/x.bus",
            "C:/Humans/x.hum",
            "Humans/a/b\n.hum",
        ] {
            assert_eq!(file(v), None, "{v}");
        }
    }

    #[test]
    fn the_lines_are_read_back_in_either_order() {
        let read = |lines: &[&str]| {
            lines.iter().fold("auto".to_string(), |now, l| {
                let (k, v) = l.split_once('=').unwrap();
                after(&now, k, v).unwrap_or(now)
            })
        };
        for v in ["auto", "j", "map", "Humans/J_net/drone_driver.hum"] {
            let text = lines(v);
            let mut l: Vec<&str> = text.lines().collect();
            assert_eq!(read(&l), v);
            l.reverse();
            assert_eq!(read(&l), v);
        }
    }
}
