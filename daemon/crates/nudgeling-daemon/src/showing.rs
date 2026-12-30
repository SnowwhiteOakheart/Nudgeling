//! Finds a button or a field in a window by the name the user says.

use nudgeling_desktop::{Control, ControlKind};

use crate::apps::{misfit, plain};

/// Names of the same control: programs speak another language than the user now
/// and then.
#[rustfmt::skip]
const SAME: &[&[&str]] = &[
    &["speichern", "sichern", "save"],
    &["speichern unter", "save as"],
    &["einstellungen", "optionen", "settings", "options", "preferences"],
    &["drucken", "print"],
    &["schließen", "close"],
    &["suchen", "suche", "search", "find"],
    &["löschen", "delete"],
    &["senden", "abschicken", "absenden", "send", "submit"],
    &["abbrechen", "cancel"],
    &["öffnen", "open"],
    &["herunterladen", "download"],
    &["hochladen", "upload"],
    &["anmelden", "einloggen", "login", "log in", "sign in"],
    &["abmelden", "ausloggen", "logout", "log out", "sign out"],
    &["zurück", "back"],
    &["weiter", "next", "continue"],
    &["kopieren", "copy"],
    &["einfügen", "paste", "insert"],
    &["ausschneiden", "cut"],
    &["rückgängig", "undo"],
    &["hilfe", "help"],
    &["teilen", "freigeben", "share"],
    &["bearbeiten", "edit"],
    &["datei", "file"],
    &["ansicht", "view"],
    &["neuer tab", "new tab"],
];

/// So well a name has to fit if the user may have meant something else.
const CLOSE: u8 = 1;

/// What the user calls `wanted`. `is_strict`: they may have meant something
/// that is no control at all, so only the very name counts.
pub(crate) fn find<'a>(
    controls: &'a [Control],
    wanted: &str,
    is_strict: bool,
) -> Option<&'a Control> {
    let wanted = plain(wanted);
    if wanted.is_empty() {
        return None;
    }
    let group = SAME.iter().find(|group| group.contains(&wanted.as_str()));
    let others = || group.into_iter().flat_map(|group| group.iter().copied());
    let ranked = controls.iter().filter_map(|control| {
        let name = plain(&control.name);
        let itself = misfit(&name, &wanted);
        // "Save (Ctrl+S)" is still the same name.
        let same = others()
            .filter_map(|other| misfit(&name, other))
            .filter(|misfit| *misfit <= CLOSE)
            .min();
        let misfit = itself.into_iter().chain(same).min()?;
        let (kind, most) = match control.kind {
            ControlKind::Press => (0, u8::MAX),
            ControlKind::Field => (1, u8::MAX),
            ControlKind::Entry => (2, u8::MAX),
            // A word in the middle of a text is no name.
            ControlKind::Text => (3, CLOSE),
            ControlKind::Progress(_) => return None,
        };
        let most = if is_strict { most.min(CLOSE) } else { most };
        if misfit > most || (is_strict && kind == 3) {
            return None;
        }
        let rank = (misfit, kind, !control.is_enabled, name.chars().count());
        Some((rank, control))
    });
    ranked
        .min_by_key(|(rank, _)| *rank)
        .map(|(_, control)| control)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nudgeling_protocol::ScreenRect;

    fn control(name: &str, kind: ControlKind) -> Control {
        Control {
            name: name.into(),
            kind,
            area: ScreenRect::new(10, 10, 40, 20),
            is_enabled: true,
        }
    }

    #[test]
    fn finds_what_the_user_calls_it() {
        let all = [
            control("Speichern unter", ControlKind::Press),
            control("Save (Ctrl+S)", ControlKind::Press),
            control(
                "Hier lässt sich alles exportieren und löschen",
                ControlKind::Text,
            ),
            control("Exportieren als PDF", ControlKind::Press),
            control("Adresse", ControlKind::Text),
            control("Adresse", ControlKind::Field),
            control("", ControlKind::Progress(None)),
        ];
        let name = |wanted, strict| {
            find(&all, wanted, strict).map(|c| (c.name.as_str(), c.kind == ControlKind::Field))
        };
        // The shortest of those that fit alike.
        assert_eq!(name("Speichern", false), Some(("Save (Ctrl+S)", false)));
        assert_eq!(name("Save", false), Some(("Save (Ctrl+S)", false)));
        assert_eq!(
            name("exportieren", true),
            Some(("Exportieren als PDF", false))
        );
        assert_eq!(name("PDF", false), Some(("Exportieren als PDF", false)));
        assert_eq!(name("PDF", true), None);
        assert_eq!(name("Adresse", false), Some(("Adresse", true)));
        assert_eq!(name("löschen", false), None);
        assert_eq!(name("mein Handy", false), None);
        assert_eq!(name("", false), None);
    }
}
