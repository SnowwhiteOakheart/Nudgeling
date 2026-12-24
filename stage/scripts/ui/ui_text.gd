class_name UiText
extends RefCounted
## Texts of the menu and of the buttons in German and English. The German text
## is the key, so the code stays readable; `behaviour_test.gd` finds texts
## without a translation. What the figure says comes from the daemon.

const LANGUAGES := {"de": "Deutsch", "en": "English"}
## Languages of the figure, each by its own name.
const SPOKEN := {
	"de": "Deutsch", "en": "English", "fr": "Français", "es": "Español", "it": "Italiano",
	"pt": "Português", "ru": "Русский", "zh": "中文", "ja": "日本語", "ko": "한국어",
}
const ENGLISH := {
	# Header and pages.
	"Einstellungen": "Settings",
	"Figur": "Figure",
	"Verhalten": "Behavior",
	"Stimme": "Voice",
	"System": "System",
	"Figur wählen": "Choose a figure",
	"Sprache der Figur": "Language of the figure",
	"Erinnerungen": "Memories",
	"Tic-Tac-Toe": "Tic-tac-toe",
	"Keine Verbindung": "No connection",
	"Wird gerade wach …": "Waking up …",
	"Stimme fehlt": "Voice missing",
	"Bereit": "Ready",
	"Hört auf seinen Namen": "Listens for its name",
	"Hört zu": "Listening",
	"Stimme aus": "Voice off",
	"gut gelaunt": "cheerful",
	"verspielt": "playful",
	"aufgeregt": "excited",
	"entspannt": "relaxed",
	"müde": "tired",
	"gelangweilt": "bored",
	"mürrisch": "grumpy",
	# First page.
	"Sag etwas …": "Say something …",
	"♥  %s · %d Tag zusammen": "♥  %s · %d day together",
	"♥  %s · %d Tage zusammen": "♥  %s · %d days together",
	"Apfel": "Apple",
	"Kuchen": "Cake",
	"Onigiri": "Onigiri",
	"Tee": "Tea",
	"Verstecken": "Hide and seek",
	"Tanzen": "Dance",
	"⚙  Einstellungen": "⚙  Settings",
	"Beenden": "Quit",
	"Wirklich beenden?": "Really quit?",
	# Tic-tac-toe.
	"Du hast gewonnen!": "You won!",
	"Ich hab gewonnen!": "I won!",
	"Unentschieden.": "It's a draw.",
	"Neue Runde": "New round",
	"Hm, lass mich überlegen …": "Hm, let me think …",
	"Du bist dran (×)": "Your turn (×)",
	# Figure.
	"Eigene Figuren hinzufügen …": "Add your own figures …",
	"Lege .vrm-Dateien in den Ordner, dann stehen sie hier.": "Put .vrm files into the folder, then they show up here.",
	"Sprache": "Language",
	"So spricht und schreibt die Figur, und so versteht sie dich.": "The figure speaks and writes it, and understands you in it.",
	"Größe": "Size",
	"Stoffpuppe": "Rag doll",
	"Hängt und fällt schlaff, statt sich abzufangen.": "Hangs and falls limply instead of catching itself.",
	"Blüte im Haar": "Blossom in the hair",
	"Dein Freundschaftsgeschenk.": "Your gift of friendship.",
	"Farbe der Blüte": "Color of the blossom",
	"Laden …": "Load …",
	"Mehr Tänze": "More dances",
	"Acht zusätzliche Tänze aus dem Internet. Quelle und Lizenz siehst du vorher.": "Eight more dances from the internet. You see source and license first.",
	# Behavior.
	"Fenster anstupsen": "Nudge windows",
	"Schiebt aus Langeweile mal ein Fenster, höchstens zweimal pro Stunde.": "Pushes a window out of boredom, at most twice an hour.",
	"bis": "to",
	"%d Uhr": "%d:00",
	"Ruhezeit": "Quiet hours",
	"Dann meldet es sich nicht von selbst. Gleiche Zeiten heißen: keine Ruhezeit.": "It does not speak up by itself then. Equal times mean no quiet hours.",
	"Gespräche merken": "Remember conversations",
	"Schreibt auf diesem Computer auf, worüber ihr redet.": "Writes down on this computer what you talk about.",
	"Erinnerungen ansehen": "Look at memories",
	"Noch nichts. Erzähl mir etwas!": "Nothing yet. Tell me something!",
	"Vergessen?": "Forget?",
	# Voice.
	"Die Modelle werden geladen. Das dauert ein paar Augenblicke.": "The models are loading. This takes a few moments.",
	"Die Stimme konnte nicht starten. Pfade und Modelle stehen in voice.toml, der Grund im Ordner logs (System → Datenordner öffnen).": "The voice could not start. Paths and models are in voice.toml, the reason is in the folder logs (System → open the data folder).",
	"Kein Mikrofon gefunden oder in voice.toml ausgeschaltet. Schreiben geht immer.": "No microphone found or switched off in voice.toml. Typing always works.",
	"Die Stimme ist in voice.toml ausgeschaltet.": "The voice is switched off in voice.toml.",
	"Lautstärke": "Volume",
	"Mikrofon": "Microphone",
	"Aus heißt: Das Gerät ist geschlossen.": "Off means: the device is closed.",
	"Nur auf Namen hören": "Only when called by name",
	"Antwortet erst, wenn du es beim Namen rufst.": "Answers only after you call it by its name.",
	"Unterbrechen erlauben": "Allow interrupting",
	"Du kannst dazwischenreden. Ohne Headset besser aus.": "You can cut in. Better off without a headset.",
	# System.
	"Sprache des Menüs": "Language of the menu",
	"Die Figur hat ihre eigene, unter Figur.": "The figure has its own, under Figure.",
	"Sparsame Grafik": "Lean graphics",
	"Braucht weniger Speicher und sieht etwas anders aus. Startet die Figur neu.": "Needs less memory and looks slightly different. Restarts the figure.",
	"Öffnen": "Open",
	"Datenordner": "Data folder",
	"Eigene Figuren, voice.toml, apps.toml und Protokolle.": "Your own figures, voice.toml, apps.toml and logs.",
	# Speech bubble.
	"Ja": "Yes",
	"Nein": "No",
}

## Key of `LANGUAGES`.
static var language: String = "de"


## `german` in the language of the menu.
static func of(german: String) -> String:
	return str(ENGLISH.get(german, german)) if language == "en" else german
