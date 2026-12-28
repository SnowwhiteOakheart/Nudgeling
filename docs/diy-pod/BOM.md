# Nudgeling DIY Holo-Pod V1 (Raspberry Pi 5 Edition) — Bill of Materials & Printing Guide

Standalone hologram cylinder ("AVA-style", Ø 160 mm clear acrylic tube, 45° Pepper's Ghost optics, Waveshare 5.5" AMOLED, Raspberry Pi 5 in the base). No secondary monitor on your PC required — just a **single USB-C power cable** (swap to a 27W PD power bank later for cordless operation).

**Outer dimensions (CAD Prototype V1):** Ø **186 mm** × **304 mm** tall (`200 mm` visible acrylic window).

> Deutsche Version: [`BOM.de.md`](BOM.de.md) · Overview: [`README.md`](README.md)

---

## 1. Bill of Materials (BOM)

| Category | Component | Exact Specification / Notes | Est. Price | Typical Source (EU/DE) |
| :--- | :--- | :--- | :--- | :--- |
| **Display** | **Waveshare 5.5inch HDMI AMOLED** | **SKU `16103` (bare, without case)**, 1080×1920, 140.4 × 74.8 mm, active area 68.7 × 121.8 mm *(BerryBase #125186)* | ~€120 | BerryBase / Waveshare |
| **Compute** | **Raspberry Pi 5 (2 GB)** *(opt. 4 GB)* | **2 GB RAM** (~€84) is sufficient to run `nudgeling-stage` (Vulkan/V3DV); **4 GB** (~€118–128) only needed if compiling Rust on-device | ~€84 | BerryBase / Welectron |
| **Cooling** | **Raspberry Pi 5 Active Cooler** | Official low-profile PWM cooler (~17 mm total height incl. Pi) | ~€6 | BerryBase |
| **Power Supply** | **Raspberry Pi 27W USB-C (5V / 5A)** | **Important:** Unlocks 1.6 A USB peripheral budget on Pi 5 (vs. 600 mA with standard 3A supplies) | ~€13 | BerryBase |
| **Storage** | **microSD card (32–64 GB, A2)** | e.g., SanDisk Extreme / Samsung PRO Plus | ~€8–10 | Amazon / local |
| **Cylinder** | **Clear Acrylic Tube (PMMA XT)** | **Ø 160 mm OD, 3 mm wall (154 mm ID), 220 mm long** (10 mm seated in base + 10 mm in top cap) | ~€18–25 | Plattenzuschnitt24 / Acrylglas-Shop / Hbholzmaus |
| **45° Optics Sheet** | **Clear PETG / Vivak Sheet** | **0.3–0.5 mm thick**, at least A4 size (cut using `09_foil_template.stl`, 151 × 213.5 mm) | ~€3–5 | Hardware store / Amazon |
| **Optics Upgrade** *(recommended)* | **One-Way Mirror Film (50/50 or 70/30, neutral silver)** | Wet-apply to the **display-facing side** of the PETG sheet → brighter in room light, virtually eliminates double-image ghosting | ~€10–15 | Amazon |
| **Internal HDMI** | **90° Micro-HDMI → HDMI FPC Ribbon** | **15–20 cm** (e.g., BerryBase modular DIY HDMI FPC system: 20 cm ribbon + 1× 90° Micro-HDMI + 1× 90° standard HDMI) | ~€10–14 | BerryBase / Amazon |
| **Internal Power** | **90° USB-A to Micro-USB Cable** | **15–20 cm**, angled for AMOLED power port *(touch port remains unused)* | ~€5 | Amazon |
| **Speaker** | **Mini USB Speaker (USB-A)** | Compact USB capsule or mini soundbar (plug-and-play on Linux, avoids 5V ground-loop hum) | ~€10–15 | Amazon |
| **Microphone** | **Mini USB Microphone (USB-A)** | Compact USB capsule + thin ~35–40 cm USB extension cable (routed to top cap) | ~€8–10 | Amazon |
| **Camera** | **Mini USB UVC Camera Module** | **OV2710** (good low-light) or **OV5640**; slim **laptop-style strip (~60×9 mm)** or **32×32 mm** board, ≥40 cm cable | ~€15–22 | Amazon / AliExpress |
| **WLED Lighting** | **ESP32-C3 SuperMini + 5V WS2812B Strip** | 1× ESP32-C3 SuperMini + **50 cm WS2812B (60 LED/m, 5V, IP30)** + 330 Ω resistor + 2× DuPont female jumpers | ~€10–12 | BerryBase / Amazon |
| **Fasteners** | **Screws, Inserts & Feet** | **4× M2.5×4 mm** (AMOLED), **4× M2.5×6 mm** (Pi 5), **6× M2.5×8 mm + nuts** (45° clamp rings), **14× M3×8 mm + M3 heat-set inserts** (enclosure), **4× silicone feet (Ø 11–12 mm)** | ~€8 | Hardware store / spares |

**Estimated V1 total (with Pi 5 2 GB):** ~**€320–355**.

---

## 2. Internal Wiring

```text
External (rear base cutout):
  └─ 1× USB-C (5V / 5A) directly into Pi 5 (+ Pi 5 power button reachable via adjacent notch)

Raspberry Pi 5 (lower base bay, 85 × 56 mm, 58 × 49 mm mounting grid):
  ├─ Micro-HDMI 0 ──[90° FPC 20 cm]────────▶ Waveshare 5.5" AMOLED (upper pocket, 75.6 × 141.2 mm)
  ├─ USB-A #1     ──[90° Micro-USB]────────▶ Waveshare AMOLED Power (touch port unused)
  ├─ USB-A #2     ─────────────────────────▶ Mini USB Speaker (front cradle, vertical grille slots at -Y)
  ├─ USB-A #3     ──[18×10 spine channel]──▶ Mini USB Microphone (top cap, 3× Ø 2.6 mm front-right holes)
  ├─ USB-A #4     ──[18×10 spine channel]──▶ Mini USB UVC Camera (top cap, Ø 11 mm lens hole + shutter)
  └─ GPIO Pin 4 (5V) & Pin 6 (GND) ────────▶ ESP32-C3 SuperMini + WS2812B strip (baffled base LED channel)
```

> **WLED current cap:** Power the 50 cm (30-LED) strip from GPIO Pins 4 & 6 (5V) and set the **Automatic Brightness Limiter in WLED to 500 mA** so the Pi 5 stays cool and stable.

---

## 3. CAD Files & Print Settings (Bambu Lab H2C / FDM)

All CAD files live under [`cad/`](cad/):

* [`cad/pod_v1.sculta`](cad/pod_v1.sculta) — parametric source (Sculta-Pipe, mm, Z-up)
* [`cad/pod_v1_assembly.3mf`](cad/pod_v1_assembly.3mf) — complete 10-part printable plate (Bambu Studio ready)
* [`cad/pod_v1_assembly.step`](cad/pod_v1_assembly.step) — STEP CAD exchange file
* [`cad/previews/`](cad/previews/) — studio renders & [`blueprint.svg`](cad/previews/blueprint.svg)

| File (`cad/stl/`) | Recommended Material | Layer Height | Infill | Supports | Notes |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `01_base_bottom.stl` | Matte Black / Charcoal PLA | 0.20 mm | 20% Gyroid | No | Print flat with counterbores down |
| `02_base_shell.stl` | Matte Black PLA | 0.20 mm | 15% Gyroid | Yes (port cutout overhangs) | 3 walls; 6× M3 bosses bottom + 2× M3 top |
| `03_led_diffuser.stl` | White / Translucent PLA | 0.16 mm | 100% | No | Thin 1.8 mm ring for smooth diffused glow |
| `04_display_mask.stl` | Matte Black PLA | 0.16 mm | 20% | No | Blocks stray light around AMOLED bezel |
| `05_rear_spine.stl` | Matte Black PLA | 0.20 mm | 20% | No | Print standing upright (200 mm tall); `18×10 mm` channel fits USB-A plugs |
| `06_mirror_frame_lower.stl` | Matte Black PLA | 0.16 mm | 25% | Yes (Tree) | Display-side clamp ring **with 2 support feet** |
| `07_mirror_frame_upper.stl` | Matte Black PLA | 0.16 mm | 25% | Yes (Tree) | Rear-side clamp ring (no feet) |
| `08_top_cap.stl` | Matte Black PLA | 0.20 mm | 15% | Yes (minimal for shutter slot) | Includes light trap, camera & mic bay |
| `08b_privacy_shutter.stl` | Accent Color PLA (e.g., Coral/Orange) | 0.16 mm | 100% | No | Test slide fit inside track before closing |
| `08c_top_lid.stl` | Matte Black / Charcoal PLA | 0.20 mm | 20% | No | Print flat |
| `09_foil_template.stl` | Scrap PLA (any color) | 0.20 mm | 100% | No | 1:1 cutting stencil (`151 × 213.5 mm`) incl. 6× M2.5 hole marks |

---

## 4. Critical Assembly & Safety Warnings

1. **Waveshare screws: MAX M2.5 × 4 mm!**
   Longer screws press against the back of the glass panel and **permanently shatter the AMOLED**. In V1 the display rests tension-free inside the `75.6 × 141.2 mm` base pocket, gently retained from above by `04_display_mask`.
2. **45° PETG sheet & mirror film orientation:**
   * Trace and cut the sheet with `09_foil_template.stl` and punch/drill the 6× Ø 2.6 mm holes.
   * If applying **one-way silver mirror film**, wet-apply it smoothly (soapy water + squeegee) to the **bottom / display-facing side** to eliminate double reflections.
   * Clamp evenly between `06_mirror_frame_lower` and `07_mirror_frame_upper` (`0.59 mm` gap) using M2.5 × 8 mm screws and nuts.
3. **Route top-cap cables first:**
   Pass the camera and microphone USB-A connectors through `05_rear_spine` (`18 × 10 mm` channel) **before** fastening `08_top_cap`.
4. **Pi 5 power supply:**
   Only a true **5V / 5A (27W) USB-C PD supply** (or compatible power bank) guarantees stable operation of the AMOLED plus all four USB ports.
5. **Optical bench test before coding:**
   Display a vertically flipped (`flip_y`) image/video on a pure black (`#000000`) background directly from the Pi 5 to verify brightness, viewing angle, and foil quality before building the Nudgeling remote-stage mode.
