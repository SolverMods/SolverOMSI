//! The program's name in the texts it shows.
//!
//! SolverOMSI is an independent program made from openOMSI. The texts in the code and the
//! translation tables (`crates/omsi-app/locales`, the English text is the key) keep
//! openOMSI's name, so that its new texts and translations can be taken over as they are;
//! [`brand`] puts this program's name in where a text is shown. The launcher's page does the
//! same (`branded` in `launcher/ui/js/i18n.js`).

use std::borrow::Cow;

/// This program's name.
pub const NAME: &str = "SolverOMSI";

const UPSTREAM: &str = "openOMSI";

/// Texts about openOMSI itself - its plugin catalog, its servers, projects made for it -
/// keep its name.
const ABOUT_UPSTREAM: [&str; 6] = [
    "plugin catalog",
    "openOMSI maintainers",
    "Run by openOMSI",
    "made for openOMSI",
    "openOMSI server",
    "Get openOMSI",
];

/// `shown`, the text of the key `key` in the interface's language, with this program's name.
/// File names (`openOMSI.app`, `openOMSI/OMSI 2`) stay.
pub fn brand<'a>(key: &str, shown: Cow<'a, str>) -> Cow<'a, str> {
    if !shown.contains(UPSTREAM) || ABOUT_UPSTREAM.iter().any(|t| key.contains(t)) {
        return shown;
    }
    let mut out = String::with_capacity(shown.len() + 8);
    let mut rest = &*shown;
    while let Some(at) = rest.find(UPSTREAM) {
        let after = &rest[at + UPSTREAM.len()..];
        out.push_str(&rest[..at]);
        out.push_str(if after.starts_with(".app") || after.starts_with('/') {
            UPSTREAM
        } else {
            NAME
        });
        rest = after;
    }
    out.push_str(rest);
    Cow::Owned(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b(key: &str, shown: &str) -> String {
        brand(key, Cow::Borrowed(shown)).into_owned()
    }

    #[test]
    fn a_text_shows_this_programs_name() {
        assert_eq!(b("Welcome to openOMSI", "Witaj w openOMSI"), "Witaj w SolverOMSI");
        assert_eq!(b("openOMSI, openOMSI", "openOMSI, openOMSI"), "SolverOMSI, SolverOMSI");
        assert!(matches!(brand("Map", Cow::Borrowed("Mapa")), Cow::Borrowed("Mapa")));
    }

    #[test]
    fn openomsi_itself_and_file_names_keep_theirs() {
        assert_eq!(b("Run by openOMSI", "Prowadzony przez openOMSI"), "Prowadzony przez openOMSI");
        assert_eq!(
            b("Move openOMSI.app; start openOMSI", "Move openOMSI.app; start openOMSI"),
            "Move openOMSI.app; start SolverOMSI"
        );
        assert_eq!(b("into openOMSI/OMSI 2", "into openOMSI/OMSI 2"), "into openOMSI/OMSI 2");
    }
}
