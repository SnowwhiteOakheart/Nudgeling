# Nudgeling DIY Holo-Pod — parts list and test plan

[Concept, drawing and print files](README.md) · [Blender file](Nudgeling-Pod.blend) · [Compare viewing angles](README.md#viewing-angles) · [Deutsch](BOM.de.md)

**Before buying parts**, try the reflection with a phone. The pod has yet to be built. Connecting to Nudgeling on a PC requires software still in development. The [digital fit checks](README.md#digital-fit-checks) use simplified envelopes. Measure your actual parts before the full print.

## Parts and cost

These are planning estimates in euros. For the first optical test you only need a phone, a clear sheet and a dark backing.

| Part | Bench configuration | € |
| --- | --- | ---: |
| AMOLED | Waveshare 5.5-inch HDMI, SKU 16103 without case, 1080 × 1920 portrait | 120 |
| Raspberry Pi 5 | 2 GB for budgeting. Memory use and frame rate remain untested. | 84 |
| Cooling | Raspberry Pi Active Cooler for Pi 5 | 6 |
| Supply | Official Raspberry Pi 27 W USB-C | 13 |
| microSD | 32–64 GB, A2 | 8–10 |
| Acrylic tube | Clear PMMA XT, 160 mm OD, 154 mm ID, 220 mm long | 18–25 |
| Reflector | Clear PETG, A4, 0.3–0.5 mm | 3–5 |
| Mirror film | Optional, partially reflective and compatible with PETG | 10–15 |
| HDMI | Micro-HDMI to HDMI, about 15–20 cm, check bend radius and plug direction | 10–14 |
| Display power | USB-A to Micro-USB, about 15–20 cm, check module connector | 5 |
| Speaker | USB audio, about 65 × 36 mm between rails | 10–15 |
| Microphone | USB, measure the cable route to the cap | 8–10 |
| Camera | USB UVC, low-profile board, lens behind 11 mm opening | 15–22 |
| Lighting | ESP32-C3 SuperMini and 50 cm WS2812B, 5 V, 60 LEDs/m | 10–12 |
| Hardware | Allowance for screws, nuts and four 11–12 mm feet | 8 |

**All rows total €328–364**, or **€318–349** without mirror film. Allow extra for filament, shipping, additional supplies, protection circuitry and modifications.

## Bench tests

1. **Picture.** Connect micro-HDMI 0 to HDMI in. For the first test use a separate 5 V / 2 A adapter on the display power input as described by [Waveshare](https://www.waveshare.com/wiki/5.5inch_HDMI_AMOLED). Leave touch disconnected. Use **M2.5 × 4 mm maximum** at the four central mounts on the bare module. Longer threads can damage the panel.
2. **Load.** Power the Pi via USB-C and connect the cooler to FAN. Add the USB speaker, microphone and camera one at a time. With a detected 5 V / 5 A supply, [Raspberry Pi](https://www.raspberrypi.com/documentation/computers/raspberry-pi.html) specifies **1.6 A shared** by all USB ports and the fan. The default at 5 V / 3 A is 600 mA. Waveshare quotes about 250 mA for black and 650 mA for white at 5 V. A white screen powered by the Pi would leave about 950 mA for the fan and other devices. Check individual port limits, startup current and peak loads before combining supplies.
3. **Test lighting separately.** Use an appropriately fused 5 V supply and rated wiring for the controller and strip. Connect their grounds and drive DIN through a suitable 3.3 V to 5 V level shifter. Prevent 5 V backfeed to the Pi. A [WLED brightness limit](https://kno.wled.ge/basics/faq/) such as 500 mA cannot replace a fuse. Thirty LEDs span 50 cm. A full circle at 87 mm radius measures about 54.7 cm. Allow for the rear cutout and the 11 mm channel height.
4. **Sustained load.** Run a white screen, camera, audio and fan together. Monitor current, temperature, undervoltage warnings and USB dropouts. Repeat with the enclosure closed. Keep the display on separate power if margin is insufficient.

## Fit checks and assembly

1. **Base.** Fit the Pi component side up, USB-A left and USB-C rearward. See the [58 × 49 mm pattern](https://pip-assets.raspberrypi.com/categories/892-raspberry-pi-5/documents/RP-008347-DS-1-raspberry-pi-5-mechanical-drawing.pdf). Feed the power lead through the 23 × 18 mm opening during assembly. The port is recessed and the button is internal. Compare the plug with the 16 × 11 mm test section.
2. **Display.** The [drawing](https://files.waveshare.com/wiki/5.5inch%20HDMI%20AMOLED/5_5inch-hdmi-amoled.pdf) gives a 140.40 × 74.76 mm cover glass. The 141.2 × 75.6 mm pocket allows about 0.4 mm per side. Dry-fit board, plugs and mask without loading the glass.
3. **Reflection.** Trace only the outer ellipse (151 × 213.5 mm) and six Ø 2.8 mm holes. Leave the centre intact. Try clear PETG first, high edge forward. Optionally test a film sample on the display side following its instructions. Check orientation and ghosting with text on black. The nominal 0.59 mm gap can leave play. Start with six M2.5 × 8 screws and thin nuts. The head and nut envelopes each measure Ø 5.8 × 2.7 mm. Check thread engagement with the actual sheet and nuts and adjust length as needed.
4. **Spine and cap.** Each end of the tube seats 10 mm deep. Try both cables with plugs through the 18 × 10 mm channel before assembly. Insert the shutter from above before fitting the lid. Test the full 16 mm travel. The minimum modelled clearance to the cap is 0.2 mm. Check microphone openings, camera view and full shutter coverage. The cap cavity is only 17 mm high.
5. **Fasteners.** Finish the pilot holes to Ø 2.5 mm and tap M3. Plan six M3 × 8 for the bottom, four M3 × 14 through the 8 mm spine tabs and four M3 × 10 for the lid. Use low heads in the counterbores. Finish the four Pi pilots to Ø 2.05 mm, tap M2.5 and try M2.5 × 6. Test thread retention and depth on a sample print. These pilots are too small for heat-set inserts.

## Trial prints

The [3MF](cad/pod_v1_assembly.3mf) contains ten parts in assembly position. Separate, orient and arrange across beds in the slicer. Print the [template](cad/stl/09_foil_template.stl) separately at 100%. Start with short test sections for the tube seat, display pocket, shutter and fasteners.

For an initial FDM trial use three walls, 0.20 mm layers and 15–20% infill for the housing. Try 0.16 mm for mask, frames, shutter and diffuser. Use translucent filament for the diffuser and matte black around the optics. Inspect supports under the frame feet, base roof and cap in the layer preview. Allow 200 mm of build height for the upright spine. Choose the final material after thermal testing.
