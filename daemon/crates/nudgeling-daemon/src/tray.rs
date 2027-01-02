//! The menu of the icon beside the clock: what is there also while the figure
//! is hidden.

use nudgeling_desktop::{KeyChord, TrayEntry};
use nudgeling_link::PublicKey;
use nudgeling_protocol::UiLanguage;

use crate::backup::Backup;
use crate::devices::Shown;

/// What the menu depends on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    /// Language of the menu.
    pub language: UiLanguage,
    /// The figure is hidden.
    pub hidden: bool,
    /// It only writes.
    pub muted: bool,
    /// The user wants the microphone open.
    pub microphone: bool,
    /// There is one that could listen.
    pub can_listen: bool,
    /// The key that hides it is on.
    pub shortcut: bool,
    /// Which one that is.
    pub hide_key: Option<KeyChord>,
    /// The figure is behind the windows; `None` where it cannot be.
    pub behind: Option<bool>,
    /// Puts it there and back.
    pub layer_key: Option<KeyChord>,
    /// Others watch: it keeps private things to itself.
    pub public: bool,
    /// A meeting keeps it silent.
    pub meeting: bool,
    /// Copies of the memory, newest first.
    pub backups: Vec<Backup>,
    /// The user's phone and the like.
    pub devices: Vec<Shown>,
    /// A new one is waited for: this has to be typed in there.
    pub pairing: Option<String>,
}

/// What the user chose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wish {
    /// Hide the figure or let it come back.
    Hide,
    /// Put it behind the windows or back in front.
    Behind,
    /// Make it silent or let it speak again.
    Mute,
    /// Open or close the microphone.
    Microphone,
    /// Others watch, or not any more.
    Public,
    /// The meeting is over.
    EndMeeting,
    /// Copy the memory now.
    BackUp,
    /// Go back to this copy.
    PutBack(Backup),
    /// Wait for a new device, or not any more.
    Pair,
    /// The figure goes to this device.
    MoveTo(PublicKey),
    /// This device may not come in any more.
    Separate(PublicKey),
    /// Open the folder of the logs.
    Logs,
    /// Switch the key combination on or off.
    Shortcut,
    /// End everything.
    Quit,
}

const HIDE: u16 = 1;
const MUTE: u16 = 2;
const MICROPHONE: u16 = 3;
const BACK_UP: u16 = 4;
const LOGS: u16 = 5;
const SHORTCUT: u16 = 6;
const QUIT: u16 = 7;
const BEHIND: u16 = 8;
const PUBLIC: u16 = 9;
const END_MEETING: u16 = 10;
const PAIR: u16 = 11;
/// The first device; the others follow.
const MOVE_TO: u16 = 200;
const SEPARATE: u16 = 300;
/// The first copy; the others follow.
const PUT_BACK: u16 = 100;

impl View {
    /// The lines of the menu.
    #[must_use]
    pub fn entries(&self) -> Vec<TrayEntry> {
        let t = |de, en, zh| self.language.pick(de, en, zh).to_owned();
        let choice = |id, text, checked, enabled| TrayEntry::Choice {
            id,
            text,
            checked,
            enabled,
        };
        let name = |key: KeyChord| key.name(self.language);
        let mut hide = if self.devices.iter().any(|device| device.has_figure) {
            t("Nach Hause holen", "Call home", "叫回家")
        } else if self.hidden {
            t("Zeigen", "Show", "显示")
        } else {
            t("Verstecken", "Hide", "隐藏")
        };
        if let Some(key) = self.hide_key.filter(|_| self.shortcut) {
            // Stands at the right edge of the menu.
            hide = format!("{hide}\t{}", name(key));
        }
        let mut behind = t("Hinter den Fenstern", "Behind the windows", "放到窗口后面");
        if let Some(key) = self.layer_key {
            behind = format!("{behind}\t{}", name(key));
        }
        let mut shortcut = t("Tastenkürzel", "Shortcut", "快捷键");
        if let Some(key) = self.hide_key {
            shortcut = format!("{shortcut} {}", name(key));
        }
        let copies = (PUT_BACK..).zip(&self.backups);
        let public = if self.public {
            t(
                "Stream und Präsentation: nichts Privates",
                "Stream and presentation: nothing private",
                "直播和演示：不提隐私",
            )
        } else {
            t(
                "Stream und Präsentation",
                "Stream and presentation",
                "直播和演示",
            )
        };
        let pair = match &self.pairing {
            Some(code) => format!("{} {code}", t("Code:", "Code:", "配对码：")),
            None => t("Handy koppeln …", "Pair a phone …", "配对手机……"),
        };
        let mut devices = vec![choice(PAIR, pair, self.pairing.is_some(), true)];
        for (at, device) in (0..100).zip(&self.devices) {
            let name = &device.name;
            let go = match self.language {
                UiLanguage::De => format!("Auf „{name}“ schicken"),
                UiLanguage::En => format!("Send to “{name}”"),
                UiLanguage::Zh => format!("去“{name}”"),
            };
            let separate = match self.language {
                UiLanguage::De => format!("„{name}“ trennen"),
                UiLanguage::En => format!("Unpair “{name}”"),
                UiLanguage::Zh => format!("取消配对“{name}”"),
            };
            devices.push(TrayEntry::Line);
            let can_go = device.is_connected && !device.has_figure;
            devices.push(choice(MOVE_TO + at, go, device.has_figure, can_go));
            devices.push(choice(SEPARATE + at, separate, false, true));
        }
        // The app for it is a trial, which nobody can load yet: without a phone
        // that is paired (`send pair` shows the first code) it is not offered.
        let is_phone_shown = !self.devices.is_empty() || self.pairing.is_some();
        let phone = is_phone_shown.then(|| TrayEntry::More {
            text: t("Handy", "Phone", "手机"),
            entries: devices,
        });
        let mut entries = vec![
            choice(HIDE, hide, false, true),
            choice(
                BEHIND,
                behind,
                self.behind == Some(true),
                self.behind.is_some(),
            ),
            choice(MUTE, t("Stumm", "Mute", "静音"), self.muted, true),
            choice(
                MICROPHONE,
                t("Mikrofon", "Microphone", "麦克风"),
                self.microphone && self.can_listen,
                self.can_listen,
            ),
            choice(PUBLIC, public, self.public, true),
            choice(
                END_MEETING,
                t("Besprechung beenden", "End the meeting", "结束会议"),
                false,
                self.meeting,
            ),
        ];
        entries.extend(phone);
        entries.extend([
            TrayEntry::Line,
            choice(
                BACK_UP,
                t(
                    "Erinnerungen jetzt sichern",
                    "Back up memories now",
                    "立即备份记忆",
                ),
                false,
                true,
            ),
            TrayEntry::More {
                text: t("Sicherung zurückholen", "Restore a backup", "恢复备份"),
                entries: copies
                    .map(|(id, backup)| choice(id, backup.label(self.language), false, true))
                    .collect(),
            },
            TrayEntry::Line,
            choice(
                LOGS,
                t("Protokolle öffnen", "Open logs", "打开日志"),
                false,
                true,
            ),
            choice(
                SHORTCUT,
                shortcut,
                self.shortcut && self.hide_key.is_some(),
                self.hide_key.is_some(),
            ),
            TrayEntry::Line,
            choice(QUIT, t("Beenden", "Quit", "退出"), false, true),
        ]);
        entries
    }

    /// What the entry `id` means.
    #[must_use]
    pub fn wish(&self, id: u16) -> Option<Wish> {
        Some(match id {
            HIDE => Wish::Hide,
            BEHIND => Wish::Behind,
            MUTE => Wish::Mute,
            MICROPHONE => Wish::Microphone,
            PUBLIC => Wish::Public,
            END_MEETING => Wish::EndMeeting,
            BACK_UP => Wish::BackUp,
            LOGS => Wish::Logs,
            SHORTCUT => Wish::Shortcut,
            QUIT => Wish::Quit,
            PAIR => Wish::Pair,
            MOVE_TO..SEPARATE => Wish::MoveTo(self.devices.get(usize::from(id - MOVE_TO))?.key),
            SEPARATE.. => Wish::Separate(self.devices.get(usize::from(id - SEPARATE))?.key),
            _ => {
                let index = usize::from(id.checked_sub(PUT_BACK)?);
                Wish::PutBack(self.backups.get(index)?.clone())
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choices(entries: &[TrayEntry]) -> Vec<(u16, &str)> {
        entries
            .iter()
            .flat_map(|entry| match entry {
                TrayEntry::Choice { id, text, .. } => vec![(*id, text.as_str())],
                TrayEntry::More { entries, .. } => choices(entries),
                TrayEntry::Line => vec![],
            })
            .collect()
    }

    #[test]
    fn every_entry_means_something() {
        let backup = |day| Backup {
            name: format!("{day}"),
            made: nudgeling_brain::dates::date(2026, 12, day)
                .expect("day")
                .at(9, 5, 0, 0),
        };
        let phone = nudgeling_link::Keys::generate().expect("keys").public();
        let mut view = View {
            language: UiLanguage::De,
            hidden: false,
            muted: false,
            microphone: true,
            can_listen: false,
            shortcut: true,
            hide_key: Some(KeyChord {
                ctrl: true,
                alt: true,
                ..KeyChord::only(0x4E)
            }),
            behind: Some(false),
            layer_key: Some(KeyChord::only(5)),
            public: false,
            meeting: false,
            backups: vec![backup(24), backup(23)],
            devices: vec![Shown {
                key: phone,
                name: "Pixel".into(),
                is_connected: true,
                has_figure: false,
            }],
            pairing: None,
        };
        let entries = view.entries();
        let all = choices(&entries);
        let wishes: Vec<Wish> = all.iter().filter_map(|(id, _)| view.wish(*id)).collect();
        assert_eq!(wishes.len(), all.len());
        assert_eq!(wishes.last(), Some(&Wish::Quit));
        assert!(wishes.contains(&Wish::PutBack(backup(23))));
        assert!(wishes.contains(&Wish::MoveTo(phone)) && wishes.contains(&Wish::Separate(phone)));
        assert_eq!(all[0].1, "Verstecken\tStrg+Alt+N");
        assert_eq!(all[1].1, "Hinter den Fenstern\tMaustaste 4");
        assert!(
            all.iter()
                .any(|(_, text)| *text == "Tastenkürzel Strg+Alt+N")
        );
        assert!(all.iter().any(|(_, text)| *text == "23.12.2026, 09:05 Uhr"));
        let is_checked = |view: &View| {
            view.entries().iter().any(
                |e| matches!(e, TrayEntry::Choice { id: PUBLIC, checked: true, text, .. } if text.contains("Privates")),
            )
        };
        assert!(!is_checked(&view));
        view.public = true;
        assert!(is_checked(&view), "one sees that it is on");
        assert_eq!((view.wish(0), view.wish(102)), (None, None));
        (view.hidden, view.shortcut, view.language) = (true, false, UiLanguage::En);
        assert_eq!(choices(&view.entries())[0].1, "Show");
        view.devices[0].has_figure = true;
        view.pairing = Some("ABCD".into());
        let entries = view.entries();
        let all = choices(&entries);
        assert_eq!(all[0].1, "Call home");
        assert!(all.contains(&(PAIR, "Code: ABCD")));
        (view.devices, view.pairing) = (Vec::new(), None);
        let entries = view.entries();
        let is_offered = choices(&entries).iter().any(|(id, _)| *id == PAIR);
        assert!(!is_offered, "there is no app to be had yet");
    }
}
