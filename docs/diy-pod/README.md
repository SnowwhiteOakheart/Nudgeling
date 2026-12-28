# Nudgeling DIY Holo-Pod V1 (Raspberry Pi 5 Edition)

A standalone, 3D-printable desktop hologram cylinder (Pepper's Ghost, "AVA-style") designed to host your **Nudgeling** companion off your main monitor.

> [!NOTE]
> **Project status — Hardware Prototype V1 (CAD verified, not yet physically built):**
> All 11 STL parts, the Bambu Studio `.3mf`, and the `.step` assembly have been checked watertight (`WT=ok`, `NM=0`) with verified clearances and zero unintended intersections. Physical test-printing, bench assembly, and the matching remote-stage software mode in Nudgeling will follow in the next phase.

![Concept mockup of the Nudgeling DIY Holo-Pod V1 displaying Snowwhite Oakheart](cad/previews/mockup_snowwhite.jpg)
*Concept mockup illustrating the intended finished look with **Snowwhite Oakheart** projected inside the V1 enclosure (generated mockup, not a photograph of a built unit).*

---

## Why Standalone Raspberry Pi 5?

Earlier concepts treated the pod as a USB-C secondary monitor tethered to the PC. Running **`nudgeling-stage`** directly on a **Raspberry Pi 5** tucked inside the base is much cleaner:

* **No second monitor on your PC:** No stray mouse cursors entering the hologram, no display-arrangement headaches, and no DisplayPort Alt Mode requirement.
* **Single USB-C power cable:** Everything (AMOLED, speaker, microphone, camera, WLED ring) runs off the Pi 5's built-in ports.
* **Portable & multi-room ready:** Connect the pod to your desktop daemon over your local network today — and swap the wall adapter for a 27W USB-C PD power bank whenever you want a cordless version later.
* **Same renderer, no GPU workaround:** `nudgeling-render` uses `wgpu` on Vulkan under Linux, which the Raspberry Pi 5 supports natively via Mesa V3DV.

*(A Pi Zero 2 W does not have enough RAM or Vulkan support for 1080×1920 VRM rendering; a **Pi 5 with 2 GB RAM** is the sweet spot when cross-compiling from a PC, or **4 GB** if building on-device.)*

---

## Key Specifications

| Spec | Value |
| :--- | :--- |
| **Outer dimensions** | Ø **186 mm** × **304 mm** tall (`200 mm` visible acrylic window) |
| **Cylinder** | Clear PMMA XT acrylic tube, Ø 160 mm OD / 3 mm wall / 154 mm ID × 220 mm |
| **Display** | Waveshare 5.5" HDMI AMOLED (SKU `16103`, bare, 1080×1920 portrait, 121.8 × 68.7 mm active area) |
| **Compute** | Raspberry Pi 5 (2 GB or 4 GB) + official Active Cooler |
| **Optics** | 45° elliptical 0.3–0.5 mm clear PETG sheet (+ recommended 50/50 or 70/30 neutral silver film on display side) |
| **Audio & Vision** | Mini USB-A speaker (base), mini USB-A mic + mini USB UVC camera with mechanical privacy shutter (top cap) |
| **Lighting** | 30× 5V WS2812B LEDs + ESP32-C3 SuperMini (WLED) behind a baffled frosted diffuser ring |
| **Power input** | Single USB-C port (5V / 5A, 27W official Pi 5 PSU or PD power bank) |
| **Estimated BOM** | ~**€320–355** (with Pi 5 2 GB) |

---

## Optical Principle (Pepper's Ghost)

1. The **AMOLED panel** lies flat in the base pocket, facing straight up, with the background set to pure black (`#000000`). Because OLED pixels emit zero light when black, only the character glows.
2. A thin **0.3–0.5 mm clear PETG sheet** sits at **45°** inside the acrylic tube, clamped between two 3D-printed elliptical rings (`06_mirror_frame_lower` and `07_mirror_frame_upper`).
   * Thick 2 mm acrylic produces double reflections (ghosting) on crisp anime outlines. Thin PETG — especially with a **one-way silver mirror film** wet-applied to the **display-facing side** — keeps the image sharp and noticeably brighter in normal room light.
3. The rendered image is flipped vertically (`flip_y`) in a post-processing pass so the reflection stands upright inside the cylinder.
4. A **120° matte-black rear contrast shield** (`05_rear_spine`) hugs the outside back of the acrylic tube to block room light behind the projection and hide the `18 × 10 mm` cable channel leading up to the top cap microphone and camera.

---

## CAD Previews & Engineering Drawing

| 4-View Assembly | 3/4 Isometric View |
| :---: | :---: |
| ![4-view assembly preview](cad/previews/assembly_quad.png) | ![Isometric assembly preview](cad/previews/assembly_iso.png) |

| Rear View (Ports & Cable Spine) | Base Interior (Pi 5 & AMOLED Cradle) |
| :---: | :---: |
| ![Rear view showing Pi 5 USB-C bay and vents](cad/previews/assembly_back.png) | ![Base interior closeup](cad/previews/base_interior_quad.png) |

* Dimensioned drawing: [`cad/previews/blueprint.svg`](cad/previews/blueprint.svg)

### Verified Fit & Clearances

* `mirror_frame_lower` ↔ `mirror_frame_upper`: **0.59 mm** clamp gap (sized for 0.3–0.5 mm PETG foil)
* `mirror_frame_lower` ↔ acrylic tube inner wall (ID 154 mm): **0.80 mm** slip fit
* `rear_spine` ↔ acrylic tube outer wall (OD 160 mm): **0.50 mm** clearance
* `privacy_shutter` ↔ `top_cap` track: **0.60 mm** sliding clearance
* `top_cap` ↔ `top_lid`: **0.00 mm** flush contact

---

## 3D Files & Printing

Designed for **Bambu Lab H2C** or any FDM printer with at least a **220 × 220 mm** build plate (the `rear_spine` stands 200 mm tall).

* **Parametric source (Sculta-Pipe, mm, Z-up):** [`cad/pod_v1.sculta`](cad/pod_v1.sculta)
* **Complete print plate (10 parts, Bambu Studio):** [`cad/pod_v1_assembly.3mf`](cad/pod_v1_assembly.3mf)
* **CAD exchange (STEP):** [`cad/pod_v1_assembly.step`](cad/pod_v1_assembly.step)

### Individual STLs (`cad/stl/`)

| File | Description |
| :--- | :--- |
| [`01_base_bottom.stl`](cad/stl/01_base_bottom.stl) | Bottom plate with Pi 5 (`58 × 49 mm`) standoffs, speaker & ESP32-C3 cradles, cooling vents, and foot recesses |
| [`02_base_shell.stl`](cad/stl/02_base_shell.stl) | Outer base shell (Ø 186 × 64 mm), baffled LED channel, rear USB-C bay, speaker grille, and `75.6 × 141.2 mm` AMOLED pocket |
| [`03_led_diffuser.stl`](cad/stl/03_led_diffuser.stl) | Frosted LED diffuser ring with rear port clearance cutout |
| [`04_display_mask.stl`](cad/stl/04_display_mask.stl) | Matte-black bezel framing the `69 × 122 mm` active area with locating sockets for the mirror frame |
| [`05_rear_spine.stl`](cad/stl/05_rear_spine.stl) | 120° matte-black contrast shield (200 mm tall) with integrated `18 × 10 mm` cable channel (passes full USB-A plugs) |
| [`06_mirror_frame_lower.stl`](cad/stl/06_mirror_frame_lower.stl) | Display-side 45° elliptical clamp ring with two rear support feet |
| [`07_mirror_frame_upper.stl`](cad/stl/07_mirror_frame_upper.stl) | Rear-side 45° elliptical clamp ring (6× M2.5 alignment holes) |
| [`08_top_cap.stl`](cad/stl/08_top_cap.stl) | Top cap with tube groove, light trap, camera & mic bay, and shutter slot |
| [`08b_privacy_shutter.stl`](cad/stl/08b_privacy_shutter.stl) | Mechanical sliding camera privacy shutter (accent color) |
| [`08c_top_lid.stl`](cad/stl/08c_top_lid.stl) | Serviceable top lid with locating lip and 4× countersunk M3 holes |
| [`09_foil_template.stl`](cad/stl/09_foil_template.stl) | 1:1 flat cutting stencil (`151 × 213.5 mm`) with 6× M2.5 hole marks for the PETG foil |

> **Customization note:** The internal speaker, microphone, and camera bays are intentionally universal in V1 so you can match them to the exact modules you purchase by editing [`cad/pod_v1.sculta`](cad/pod_v1.sculta) before printing your final set.

---

## Bill of Materials, Wiring & Assembly Guide

* **English:** [`BOM.md`](BOM.md)
* **Deutsch:** [`BOM.de.md`](BOM.de.md)

### Safety Reminders

1. **Waveshare 5.5" AMOLED screws: max M2.5 × 4 mm!** Longer screws press against the back of the glass and shatter the panel.
2. **Power:** Use the official **Raspberry Pi 27W (5V / 5A) USB-C supply** so all four USB ports and the AMOLED stay stable.
3. **WLED limit:** Cap the WS2812B strip brightness limiter in WLED to **500 mA**.
4. **Mirror film orientation:** Apply semi-reflective film to the **display-facing side** of the PETG sheet to minimize double reflections.

---

## Tier-1 Zero-Budget Test (Before Buying Parts)

Want to try the optical effect before ordering the AMOLED and Pi 5? Place an older **OLED smartphone** flat under a quick cardboard or printed stand holding a piece of clear thin PETG sheet at 45° in a dim room, play a vertically mirrored clip on a pure `#000000` background, and judge brightness and viewing angle directly.

---

## Planned Software Integration (After Hardware Bench Test)

Nudgeling already separates its AI daemon from its `wgpu` rendering stage (`nudgeling-stage`), so the software changes stay clean and focused:

1. **Remote paired stage mode:** Optional authenticated LAN WebSocket listener in `nudgeling-daemon` (loopback remains the default) so the Pi 5 connects securely without exposing local control.
2. **Pod display mode (`--pod`):** Borderless opaque fullscreen output with `#000000` clear, post-process `flip_y` / `flip_x` (so both figure and speech bubbles mirror properly), portrait auto-framing, and a subtle rim light so dark hair/clothing stands out against pure black.
3. **Audio & camera relay:** Stream microphone input, TTS output, and on-demand camera snapshots between the Pi 5 and the daemon.
4. **Daemon-side WLED sync:** Optional async UDP/HTTP JSON updates reflecting mood, voice state (listening / thinking / speaking), and music beat.
