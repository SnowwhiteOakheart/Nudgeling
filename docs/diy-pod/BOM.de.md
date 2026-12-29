# Nudgeling DIY Holo-Pod – Stückliste und Prüfplan

[Konzept, Zeichnung und Druckdateien](README.md) · [Blender-Datei](Nudgeling-Pod.blend) · [Blickwinkel vergleichen](cad/previews/viewing_angles.jpg) · [English](BOM.md)

**Blickwinkel am Schreibtisch.** In der Blender-Szene 01 ist Snowwhite bei 15° von rechts noch ganz zu sehen. Bei 25° verdeckt der Rahmen bereits einen Teil der Figur. Direkt von der Seite ist keine klare Figur erkennbar. Die Kamera steht 79 cm von der Mittelachse entfernt und 11,2 cm über der Tischplatte. Prüfe die Sicht von deinem Sitzplatz mit dem Smartphone. Szene 02 zeigt das Titelbild mit ausgebreiteten Flügeln. Bei dieser Größe wären die Flügel breiter als das Display.

**Vor dem Kauf** zuerst die Spiegelung mit einem Smartphone ausprobieren. Der Pod ist ein ungebauter Entwurf. Für den Betrieb mit Nudgeling fehlt noch die Netzwerkverbindung zum PC. Die [digitalen Passproben](README.md#digital-fit-checks) verwenden vereinfachte Prüfkörper. Vor dem vollständigen Druck die tatsächlichen Teile vermessen.

## Teile und Kosten

Die Beträge sind Planwerte in Euro, keine aktuellen Händlerangebote. Für den ersten Optiktest genügen das Smartphone, eine klare Folie und eine dunkle Rückwand.

| Teil | Auswahl für den Versuch | € |
| --- | --- | ---: |
| AMOLED | Waveshare 5,5 Zoll HDMI, SKU 16103 ohne Gehäuse, 1080 × 1920 im Hochformat | 120 |
| Raspberry Pi 5 | 2 GB als Kalkulationsbasis. RAM-Bedarf und Bildrate sind offen. | 84 |
| Kühlung | Raspberry Pi Active Cooler für Pi 5 | 6 |
| Netzteil | Offizielles Raspberry Pi 27 W USB-C | 13 |
| microSD | 32–64 GB, A2 | 8–10 |
| Acrylrohr | PMMA XT klar, außen Ø 160 mm, innen Ø 154 mm, Länge 220 mm | 18–25 |
| Reflektor | Klares PETG, A4, 0,3–0,5 mm | 3–5 |
| Spiegelfolie | Optional, teilreflektierend und für PETG geeignet | 10–15 |
| HDMI | Micro-HDMI auf HDMI, ca. 15–20 cm, Winkel und Biegeradius prüfen | 10–14 |
| Displaystrom | USB-A auf Micro-USB, ca. 15–20 cm, Anschluss am Modul prüfen | 5 |
| Lautsprecher | USB-Audio, Platz zwischen den Schienen ca. 65 × 36 mm | 10–15 |
| Mikrofon | USB, Kabellänge am Weg bis zur Kappe messen | 8–10 |
| Kamera | USB UVC, flache Platine, Objektiv hinter Ø 11 mm | 15–22 |
| Licht | ESP32-C3 SuperMini und 50 cm WS2812B, 5 V, 60 LEDs/m | 10–12 |
| Mechanik | Richtwert für Schrauben, Muttern und vier Füße Ø 11–12 mm | 8 |

**Summe aller Zeilen 328–364 €**, ohne Spiegelfolie **318–349 €**. Filament, Versand, zusätzliche Stromversorgung, Schutzbeschaltung und Anpassungen kommen je nach Aufbau hinzu.

## Erst auf dem Tisch testen

1. **Bild.** Micro-HDMI 0 mit dem HDMI-Eingang verbinden. Für den ersten Test das Display gemäß [Waveshare](https://www.waveshare.com/wiki/5.5inch_HDMI_AMOLED) über den Power-Eingang mit einem eigenen 5-V-/2-A-Netzteil versorgen. Touch bleibt frei. Die vier mittleren Befestigungen des offenen Moduls dürfen höchstens **M2,5 × 4 mm** aufnehmen. Längere Gewinde können das Panel beschädigen.
2. **Last.** Den Pi über USB-C versorgen und den Kühler an FAN anschließen. Lautsprecher, Mikrofon und Kamera einzeln per USB ergänzen. Bei erkanntem 5-V-/5-A-Netzteil teilen sich laut [Raspberry Pi](https://www.raspberrypi.com/documentation/computers/raspberry-pi.html) alle USB-Ports und der Lüfter **1,6 A**. Bei 5 V und 3 A sind es standardmäßig 600 mA. Waveshare nennt bei 5 V rund 250 mA für Schwarz und 650 mA für Weiß. Am Pi blieben bei Weiß rechnerisch 950 mA für Lüfter und übrige Geräte. Vor einer gemeinsamen Versorgung auch einzelne Portgrenzen, Anlaufströme und Lastspitzen prüfen.
3. **Licht separat erproben.** Für Controller und Streifen eine passend abgesicherte 5-V-Versorgung mit geeigneten Leitungen verwenden. Masse von Controller und Streifen verbinden, das Datensignal über einen geeigneten 3,3-V-auf-5-V-Pegelwandler an DIN führen. Keine 5-V-Rückspeisung zum Pi. Die [WLED-Helligkeitsbegrenzung](https://kno.wled.ge/basics/faq/) von beispielsweise 500 mA ersetzt keine Sicherung. 30 LEDs ergeben 50 cm. Bei 87 mm Radius misst ein Vollkreis etwa 54,7 cm. Die Unterbrechung hinten und die 11 mm hohe Nut beim Zuschnitt berücksichtigen.
4. **Dauerlauf.** Weißbild, Kamera, Audio und Lüfter gemeinsam testen. Strom, Temperatur, Unterspannungswarnungen und USB-Aussetzer prüfen. Nach dem Einbau mit geschlossenem Gehäuse wiederholen. Bei fehlender Reserve das Display separat versorgen.

## Passproben und Montage

1. **Sockel.** Den Pi mit Bauteilen nach oben, USB-A nach links und USB-C nach hinten einsetzen. [Bohrbild](https://pip-assets.raspberrypi.com/categories/892-raspberry-pi-5/documents/RP-008347-DS-1-raspberry-pi-5-mechanical-drawing.pdf) 58 × 49 mm. Das Stromkabel beim Zusammenbau durch die 23 × 18 mm große Öffnung führen. Die Buchse liegt im Sockel, der Taster ist nur innen zugänglich. Stecker am 16 × 11 mm großen Prüfquerschnitt messen.
2. **Display.** Das Deckglas misst laut [Maßzeichnung](https://files.waveshare.com/wiki/5.5inch%20HDMI%20AMOLED/5_5inch-hdmi-amoled.pdf) 140,40 × 74,76 mm. In der 141,2 × 75,6 mm großen Tasche bleiben seitlich je rund 0,4 mm. Platine, Stecker und Blende trocken einpassen. Das Glas darf nicht unter Druck stehen.
3. **Spiegelung.** Nur die Außenellipse der Schablone (151 × 213,5 mm) und sechs Löcher (Ø 2,8 mm) übertragen. Die Mitte bleibt geschlossen. Zuerst klares PETG testen, hohe Kante nach vorn. Optional eine Folienprobe auf der Displayseite nach Herstellerangabe anbringen. Mit Schrift auf Schwarz Ausrichtung und Doppelkonturen prüfen. Der nominelle Spalt von 0,59 mm kann Spiel lassen. Sechs M2,5 × 8 mit flachen Muttern zunächst lose ansetzen. Die geprüfte Hüllform für Kopf und Mutter hat Ø 5,8 mm und je 2,7 mm Höhe. Die Gewindelänge an der realen Folienstärke und Mutter prüfen, bei Bedarf anpassen.
4. **Rückwand und Kappe.** Das Rohr steckt oben und unten je 10 mm tief. Vor der Montage beide Kabel samt Steckern durch den 18 × 10 mm großen Kanal führen. Den Schieber vor dem Aufsetzen des Deckels von oben einschieben. Den gesamten Weg von 16 mm testen, das kleinste modellierte Spiel zur Kappe beträgt 0,2 mm. Mikrofonöffnungen, Kamerabild und vollständige Abdeckung durch den Schieber prüfen. Der Innenraum über dem Kappenboden ist nur 17 mm hoch.
5. **Befestigung.** Die Kernlöcher auf Ø 2,5 mm nacharbeiten und M3 schneiden. Sechs M3 × 8 für den Boden, vier M3 × 14 durch die 8 mm starken Rückwandlaschen und vier M3 × 10 für den Deckel vorsehen. Flache Köpfe für die zylindrischen Senkungen wählen. Die vier Pi-Stützen auf Ø 2,05 mm nacharbeiten, M2,5 schneiden und M2,5 × 6 probieren. An einem Probedruck Gewindehalt und Einschraubtiefe prüfen. Keine Schmelzeinsätze in diese Kernlöcher drücken.

## Druckversuch

Die [3MF](cad/pod_v1_assembly.3mf) enthält zehn Teile in Montageposition. Im Slicer trennen, ausrichten und auf mehrere Platten verteilen. Die [Schablone](cad/stl/09_foil_template.stl) separat bei 100 % drucken. Zuerst kurze Probestücke für Rohrnut, Displaytasche, Schieber und Schraubaufnahmen drucken.

Als Ausgangspunkt für FDM eignen sich drei Wandlinien, 0,20 mm Schichthöhe und 15–20 % Füllung für die Gehäuseteile. Für Blende, Rahmen, Schieber und Diffusor 0,16 mm versuchen. Den Diffusor transluzent, die optischen Flächen mattschwarz drucken. Stützen besonders an Rahmenfüßen, Sockeldecke und Kappe in der Schichtvorschau prüfen. Für die stehende Rückwand 200 mm Bauhöhe einplanen. Das endgültige Material nach dem Wärmetest wählen.
