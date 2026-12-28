# Nudgeling Holo-Pod V1 (Raspberry Pi 5 Edition) — Stückliste & Druckanleitung

Standalone-Hologrammzylinder im „AVA-Style“ (rundes Ø 160 mm Acrylrohr, 45°-Pepper’s-Ghost-Optik, Waveshare 5.5" AMOLED, Raspberry Pi 5 im Sockel). Kein Zweitmonitor am PC nötig — nur **ein USB-C-Stromkabel** nach außen (später problemlos per 27W-PD-Powerbank mobil nutzbar).

**Außenmaße CAD-Prototyp V1:** Ø **186 mm** × **304 mm** Höhe (Acrylrohr sichtbar: 200 mm).

---

## 1. Stückliste (BOM)

| Bereich | Komponente | Spezifikation / Worauf achten | Ca.-Preis | Bezug (DE) |
| :--- | :--- | :--- | :--- | :--- |
| **Display** | **Waveshare 5.5inch HDMI AMOLED** | **SKU `16103` (ohne Case!)**, 1080×1920, 140,4 × 74,8 mm, aktive Fläche 68,7 × 121,8 mm *(BerryBase Art.-Nr. 125186)* | ~120 € | BerryBase |
| **Rechner** | **Raspberry Pi 5 (2 GB)** *(opt. 4 GB)* | **2 GB RAM** (~84 €) reicht für `nudgeling-stage` (Vulkan/V3DV); **4 GB** (~118–128 €) nur nötig, wenn direkt auf dem Pi kompiliert wird | ~84 € | BerryBase / Welectron |
| **Kühlung** | **Raspberry Pi 5 Active Cooler** | Offizieller flacher PWM-Kühler (~17 mm Bauhöhe inkl. Pi) | ~6 € | BerryBase |
| **Netzteil** | **Raspberry Pi 27W USB-C (5V/5A)** | **Wichtig:** Schaltet beim Pi 5 automatisch 1,6 A USB-Strombudget frei (statt 600 mA bei 3A-Netzteilen) | ~13 € | BerryBase |
| **Speicher** | **microSD-Karte (32–64 GB, A2)** | z. B. SanDisk Extreme / Samsung PRO Plus | ~8–10 € | Amazon / lokal |
| **Zylinder** | **Acrylglas-Rohr (PMMA XT, klar)** | **Ø 160 mm außen, 3 mm Wandstärke (ID 154 mm), Länge 220 mm** (je 10 mm in Sockel/Deckel versenkt) | ~18–25 € | Plattenzuschnitt24 / Acrylglas-Shop / Hbholzmaus |
| **45°-Folie** | **Glasklare PETG-/Vivak-Folie** | **0,3–0,5 mm stark**, mind. A4-Bogen (Zuschnitt mit `09_foil_template.stl`, 151 × 213,5 mm) | ~3–5 € | Baumarkt / Modellbau / Amazon |
| **Optik-Upgrade** *(empfohlen)* | **Einweg-Spiegelfolie (50/50 oder 70/30, neutral silber)** | Nass auf die **Display-zugewandte Seite** der PETG-Folie aufziehen → deutlich heller bei Raumlicht, kaum Doppelbild | ~10–15 € | Amazon |
| **HDMI intern** | **FPC-Flachbandkabel Micro-HDMI → HDMI (90°)** | **15–20 cm** (z. B. BerryBase DIY-HDMI-System: 20 cm Flachband + 1× Micro-HDMI 90° + 1× Standard-HDMI 90°) | ~10–14 € | BerryBase / Amazon |
| **Strom intern** | **90° USB-A auf Micro-USB-Kabel** | **15–20 cm**, abgewinkelt für den AMOLED-Power-Port *(Touch-Port bleibt frei)* | ~5 € | Amazon |
| **Lautsprecher** | **Mini-USB-Lautsprecher (USB-A)** | Kompakte USB-Kapsel oder Mini-Soundbar (Plug-and-Play unter Linux, kein 5V-Brummen) | ~10–15 € | Amazon |
| **Mikrofon** | **Mini-USB-Mikrofon (USB-A)** | Kompakte Kapsel + dünnes ~35–40 cm USB-Verlängerungskabel (für den Deckel) | ~8–10 € | Amazon |
| **Kamera** | **Mini-USB-UVC-Kameramodul** | **OV2710** (stark bei wenig Licht) oder **OV5640**; bevorzugt schmale **Strip-Platine (~60×9 mm)** oder **32×32 mm**, ≥40 cm Kabel | ~15–22 € | Amazon / AliExpress |
| **WLED-Licht** | **ESP32-C3 SuperMini + WS2812B 5V Streifen** | 1× ESP32-C3 SuperMini + **50 cm WS2812B (60 LED/m, 5V, IP30)** + 330 Ω Widerstand + 2× DuPont-Buchse-Kabel | ~10–12 € | BerryBase / Amazon |
| **Mechanik** | **Schrauben, Einsätze & Füße** | **4× M2.5×4 mm** (AMOLED), **4× M2.5×6 mm** (Pi 5), **6× M2.5×8 mm + Muttern** (45°-Klemmrahmen), **14× M3×8 mm + M3-Schmelzmuttern** (Gehäuse), **4× Silikon-Füße (Ø 11–12 mm)** | ~8 € | Baumarkt / Bestand |

**Gesamtbudget V1 (mit Pi 5 2 GB):** ca. **320–355 €**.

---

## 2. Interne Verkabelung

```text
Außen (Sockel-Rückwand):
  └─ 1× USB-C (5V/5A) direkt in Pi 5 (+ Pi-5-Power-Button durch Neben-Aussparung erreichbar)

Raspberry Pi 5 (untere Sockel-Etage, 85 × 56 mm, Bohrraster 58 × 49 mm):
  ├─ Micro-HDMI 0 ──[90° FPC 20 cm]──▶ Waveshare 5.5" AMOLED (obere Etage, 75,6 × 141,2 mm Tasche)
  ├─ USB-A #1     ──[90° Micro-USB]──▶ Waveshare AMOLED Power (Touch bleibt offen)
  ├─ USB-A #2     ───────────────────▶ Mini-USB-Lautsprecher (vordere Cradle, Schallschlitze -Y)
  ├─ USB-A #3     ──[Kabelkanal 18×10]▶ Mini-USB-Mikrofon (Deckel, 3× Ø 2,6 mm Öffnungen vorn rechts)
  ├─ USB-A #4     ──[Kabelkanal 18×10]▶ Mini-USB-UVC-Kamera (Deckel, Ø 11 mm Öffnung + Privacy-Shutter)
  └─ GPIO Pin 4 (5V) & Pin 6 (GND) ──▶ ESP32-C3 SuperMini + WS2812B-Streifen (Sockel-LED-Nut)
```

> **Hinweis zum WLED-Strom:** Der 50 cm Streifen (30 LEDs) wird direkt über GPIO Pin 4/6 (5V) gespeist. In der WLED-Weboberfläche den **Automatic Brightness Limiter auf 500 mA** setzen — dann bleibt das Netzteil/USB-System kühl und stabil.

---

## 3. CAD-Dateien & Druckeinstellungen (Bambu Lab H2C)

Die Dateien liegen unter [`cad/`](cad/):

* [`cad/pod_v1.sculta`](cad/pod_v1.sculta) — parametrische Quelle (Sculta-Pipe, in mm)
* [`cad/pod_v1_assembly.3mf`](cad/pod_v1_assembly.3mf) — komplettes 10-teiliges Druck-Assembly (Bambu Studio)
* [`cad/pod_v1_assembly.step`](cad/pod_v1_assembly.step) — STEP-Austauschdatei
* [`cad/previews/`](cad/previews/) — Vorschau-Renderings & [`blueprint.svg`](cad/previews/blueprint.svg)

| Datei (`cad/stl/`) | Material (Empfehlung) | Schichthöhe | Infill | Stützen | Hinweise |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `01_base_bottom.stl` | PLA Matte Schwarz/Anthrazit | 0,20 mm | 20 % Gyroid | Nein | Flach mit Senkungen auf dem Bett |
| `02_base_shell.stl` | PLA Matte Schwarz | 0,20 mm | 15 % Gyroid | Ja (nur Überhänge der Port-Aussparung prüfen) | 3 Wandlinien; enthält 6× M3-Bosses unten + 2× M3 oben |
| `03_led_diffuser.stl` | PLA Weiß / Transluzent | 0,16 mm | 100 % | Nein | Dünnwandiger Ring (1,8 mm) für weiches LED-Licht |
| `04_display_mask.stl` | PLA Matte Schwarz | 0,16 mm | 20 % | Nein | Reduziert Streulicht auf den Display-Rändern |
| `05_rear_spine.stl` | PLA Matte Schwarz | 0,20 mm | 20 % | Nein | Stehend drucken (200 mm hoch, passt locker auf H2C), 18×10 mm Kabelkanal fasst USB-A-Stecker |
| `06_mirror_frame_lower.stl` | PLA Matte Schwarz | 0,16 mm | 25 % | Ja (Tree) | Display-seitiger Klemmring **mit 2 Stützfüßen** |
| `07_mirror_frame_upper.stl` | PLA Matte Schwarz | 0,16 mm | 25 % | Ja (Tree) | Rückseitiger Klemmring (ohne Füße) |
| `08_top_cap.stl` | PLA Matte Schwarz | 0,20 mm | 15 % | Ja (minimal für Shutter-Nut) | Enthält Lichtfalle, Kamera- & Mikrofonfach |
| `08b_privacy_shutter.stl` | PLA Akzentfarbe (z. B. Orange/Coral) | 0,16 mm | 100 % | Nein | Schieber vor dem Einsetzen kurz auf Leichtgängigkeit testen |
| `08c_top_lid.stl` | PLA Matte Schwarz/Anthrazit | 0,20 mm | 20 % | Nein | Mit Oberseite nach unten oder normal drucken |
| `09_foil_template.stl` | Rest-PLA (beliebig) | 0,20 mm | 100 % | Nein | 1:1 Schnittschablone (151 × 213,5 mm) inkl. 6× M2.5-Ankörnung |

---

## 4. Kritische Aufbau-Warnungen

1. **Waveshare-Schrauben max. M2.5 × 4 mm!**
   Längere Schrauben drücken von hinten gegen das Panel und **zerstören das AMOLED-Glas**. Das Display liegt im Prototyp V1 spannungsfrei in seiner `75,6 × 141,2 mm` Tasche und wird von oben sanft durch `04_display_mask` eingerahmt.
2. **Reihenfolge der 45°-Folie & Spiegelfolie:**
   * Folie mit `09_foil_template.stl` zuschneiden und die 6× Ø 2,6 mm Löcher markieren/stechen.
   * Falls eine **Einweg-Spiegelfolie** genutzt wird: glatt und blasenfrei (Nassverklebung mit Spüliwasser + Rakel) auf die **untere / Display-zugewandte Seite** aufziehen — so entsteht kein Doppelbild.
   * Zwischen `06_mirror_frame_lower` und `07_mirror_frame_upper` (0,59 mm Klemmschlitz) klemmen und mit M2.5×8 mm + Muttern leicht anziehen.
3. **Kabel zuerst durch `05_rear_spine`:**
   Kamera- und Mikrofon-USB-Stecker **vor** dem Verschrauben von `08_top_cap` durch den 18×10 mm Kanal in der Rückwand ziehen.
4. **Pi 5 Stromversorgung:**
   Nur ein echtes **5V/5A (27W) USB-C-PD-Netzteil** (oder entsprechende Powerbank) garantiert stabilen Betrieb aller 4 USB-Ports plus Display.
5. **Optik-Trockentest vor dem Software-Port:**
   Nach dem Zusammenbau zuerst auf dem Pi ein rein schwarzes (`#000000`) Testbild/Video mit vertikal gespiegeltem Motiv (`flip_y`) anzeigen und Helligkeit, Blickwinkel sowie Reflexion prüfen — danach geht es an den Remote-Stage-Modus in Nudgeling.
