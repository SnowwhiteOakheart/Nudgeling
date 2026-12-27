# Figur-Editor

Werkzeug für Nudgeling unter Windows: ändert Charakter und Werte der Figuren und zeigt
die Datenbank. Es gehört nicht zum ausgelieferten Programm.

Start: Doppelklick auf `Figur-Editor.exe` (vorher bauen, siehe unten).

* **Charakter**: Name, Eigenschaften, Temperament, Vorlieben je Figur.
* **Bindung & Werte**: Punkte, Bedürfnisse, Fertigkeiten.
* **Sprechweise**: der Grundtext für das Sprachmodell (in `voice.toml`).
* **Datenbank**: alle Tabellen ansehen und durchsuchen, ohne sie zu ändern.

Nudgeling schreibt seinen Stand beim Beenden selbst. Der Editor wartet deshalb mit
dem Speichern, bis es beendet ist, und startet es danach wieder.

Vor jedem Speichern legt er den alten Stand nach
`%LOCALAPPDATA%\Nudgeling\editor-backups` (die letzten 20). Darin steht auch, was die
Figur über dich weiß; was du in Nudgeling löschst, bleibt dort, bis du den Ordner löschst.

Bauen, auch nach größeren Änderungen an Nudgeling, in diesem Ordner:

    cargo build --release
    copy target\release\figur-editor.exe Figur-Editor.exe
