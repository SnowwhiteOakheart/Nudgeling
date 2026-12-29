# Nudgeling DIY Holo-Pod

A desktop home for your Nudgeling companion. A Raspberry Pi 5 in the base will draw the character on an upward-facing AMOLED. A transparent sheet reflects the image towards you, making the character appear to float inside the cylinder.

![Holo-Pod concept with Snowwhite Oakheart standing with wings spread, the Nudgeling logo and a turquoise light ring](cad/previews/mockup_snowwhite.jpg)

*Concept mockup with [Snowwhite Oakheart](../../avatars/README.md) by Snowwhite Oakheart. At this scale the open wings extend beyond the width of the proposed display. The viewing angle study below uses the actual display dimensions.*

[Download the Blender scene](Nudgeling-Pod.blend) · [Compare viewing angles](#viewing-angles)

> [!IMPORTANT]
> **Design in progress.** The enclosure has not been printed or assembled. CAD checks are complete for the modelled parts. Test the mounts, screw threads and connector clearances with your hardware first. The network connection to Nudgeling is planned. Start with the optical test below before ordering parts.

[Stückliste und Prüfplan auf Deutsch](BOM.de.md) · [English parts list and test plan](BOM.md) · [Dimensioned drawing](cad/previews/blueprint.svg)

## Try the reflection with a phone

Lay a phone flat on a table in a dim room. Display a white arrow and a word on black. Support a thin sheet of clear plastic at 45° above the screen, with its **high edge towards you**. Place a dark background behind it. Look straight into the sheet from the front.

The edge of the screen nearest you maps to the top of the reflection. Try rotating or mirroring the image until the arrow points up and the word reads correctly. A vertical flip works when the original picture has its top at the far edge and left and right already match. Repeat with a character and check the view from your usual seated position.

## Viewing angles

![A front view and eleven oblique views of the same reflected pose, including views from both sides of the centre line](cad/previews/viewing_angles.jpg)

The camera moves around the pod at a constant radius of 79 cm, 11.2 cm above the desk. At 15° to the right the whole figure is visible. At 25° the frame cuts into the image. At 30° only part of Snowwhite remains. At 45° and from the side there is no clear view of the figure. The reflector shows a single flat image, so walking around the pod does not reveal the avatar’s profile.

These are Blender results for one pose and camera height. The model simplifies the acrylic and mirror film. Try the phone test at your desk to check the viewing position.

### Explore the model in Blender

Open [Nudgeling-Pod.blend](Nudgeling-Pod.blend) in Blender 5.3.1 with Cycles. Both scenes use the ten enclosure parts and packed textures, including the two rendered avatar poses. The editable avatar rig is separate.

* **01 · Pod** reflects a portrait image from the 68.7 × 121.76 mm display. Choose a camera named `View R` or `View L` under Scene Properties → Camera, then press F12 to render that angle.
* **02 · Concept** places the open-wing image on a virtual plane for the cover mockup. Use scene 01 to judge visibility.

## Inside the pod

| Part | Design dimensions and function |
| --- | --- |
| Housing | Ø 186 mm body, 304 mm tall. Overall depth including the shutter is 187.4 mm in the drawing. |
| Window | Clear PMMA tube, 160 mm outside diameter, 3 mm wall, 220 mm long. Each end seats 10 mm into the housing, leaving 200 mm visible. |
| Display | [Waveshare 5.5-inch HDMI AMOLED](https://www.waveshare.com/product/5.5inch-hdmi-amoled.htm), bare module 16103, 1080 × 1920 portrait. The visible area is about 69 × 122 mm, which limits the size of the reflection. |
| Reflector | Clear PETG, 0.3–0.5 mm, held between two elliptical frames. The curved black rear shield improves contrast. |
| Base | Raspberry Pi 5 with Active Cooler, USB speaker and optional diffuse LED ring. |
| Cap | Optional USB microphone and UVC camera with a manual lens cover. |

## What needs checking before printing

* **Pi orientation.** Viewed from above, USB-A faces left and USB-C faces the rear (+Y). The 58 × 49 mm mounting pattern places USB-C at X = +31.3 mm, centred in a 23 × 18 mm opening. See the [Pi 5 drawing](https://pip-assets.raspberrypi.com/categories/892-raspberry-pi-5/documents/RP-008347-DS-1-raspberry-pi-5-mechanical-drawing.pdf). The port is recessed. Feed the cable through the shell during assembly. The power button is inside.
* **Display.** The 75.6 × 141.2 mm pocket leaves about 0.4 mm on each side of the centred cover glass. Check the PCB, connector heights, cable bends and mask against the [module drawing](https://files.waveshare.com/wiki/5.5inch%20HDMI%20AMOLED/5_5inch-hdmi-amoled.pdf). The mask must not press on the glass.
* **Reflector.** The oval frame appears circular from the front because of its 45° tilt. The frame reaches a radius of 76.2 mm inside a nominal 77 mm tube radius. The two faces are about 0.59 mm apart in the assembly. A thinner sheet can move. Test the whole stack, including any film, and check clearance for screw heads and nuts.
* **Fasteners and cables.** Tap the Ø 2.5 mm pilots for M3. Four M3 × 14 screws pass through the 8 mm spine tabs into the base and cap. Test the plugs through the 18 × 10 mm channel and the bends at both ends. Drop the shutter into its track from above before fitting the lid.
* **Power and cooling.** A single external power lead is a design goal. Check the shared USB and fan load, LED supply and ventilation using the [bench plan](BOM.md) before closing the base.

## CAD and print files

| Assembly | Perspective |
| :---: | :---: |
| ![Four views](cad/previews/assembly_quad.png) | ![Reflector and tube](cad/previews/assembly_iso.png) |
| ![Rear openings and spine](cad/previews/assembly_back.png) | ![Base interior](cad/previews/base_interior_quad.png) |

The [Sculta source](cad/pod_v1.sculta) uses millimetres, Z up and −Y forward. The [3MF](cad/pod_v1_assembly.3mf) contains ten objects in assembly positions. Separate, orient and arrange them across print beds in your slicer. The [STEP file](cad/pod_v1_assembly.step) lists ten solid bodies. The cutting template is separate.

### Digital fit checks

Sculta 0.5.1 read back eleven closed STL meshes and the ten-part 3MF with no boundary or non-manifold edges. The STEP file has ten solid bodies, resolved references and 2,121 paired edges. A separate STEP importer has yet to be tested.

The [source](cad/pod_v1.sculta) includes commented reference shapes for the tube, sheet, electronics, screws and shutter travel. Of 273 pair checks, 258 showed clearance and 15 showed contact at mating surfaces. No intersections were reported. The three comparisons between alternative representations of the same shutter are excluded.

| Modelled pair | Minimum gap |
| --- | ---: |
| 16 × 11 mm USB-C plug path to shell / bottom | 2.20 / 0.50 mm |
| 16 × 8 mm cable bundle to channel walls | 1.00 mm |
| 8.7 mm display envelope to mask | 1.30 mm |
| Lower frame / fastener envelope to tube | 0.80 / 0.69 mm |
| Shutter travel to cap / lid | 0.20 / 0.50 mm |

The base preview uses simplified volumes for the Pi, cooler and connectors. Check actual plugs, cable bends, component heights, print tolerances and temperature on the bench. The microphone, camera and speaker need module-specific mounting.

### Print files

| Individual STLs | Purpose |
| --- | --- |
| [Bottom](cad/stl/01_base_bottom.stl) · [Shell](cad/stl/02_base_shell.stl) | Board mounts, ventilation, speaker grille and display pocket |
| [Diffuser](cad/stl/03_led_diffuser.stl) · [Mask](cad/stl/04_display_mask.stl) | Light ring and display aperture |
| [Spine](cad/stl/05_rear_spine.stl) | Rear shade and cable channel |
| [Lower frame](cad/stl/06_mirror_frame_lower.stl) · [Upper frame](cad/stl/07_mirror_frame_upper.stl) | Reflector clamp with two support feet on the lower half |
| [Cap](cad/stl/08_top_cap.stl) · [Shutter](cad/stl/08b_privacy_shutter.stl) · [Lid](cad/stl/08c_top_lid.stl) | Camera and microphone compartment |
| [Template](cad/stl/09_foil_template.stl) | Trace the outer ellipse and six holes. Keep the sheet centre intact. |

## Planned Nudgeling integration

The PC will run the Nudgeling daemon, including AI and memory. The Pi will render the character locally. The [current daemon](../../daemon/crates/nudgeling-daemon/src/ipc.rs) accepts only local connections. The design calls for authenticated pairing over the home network, a black fullscreen portrait view with adjustable mirroring, and optional audio, camera and lighting support. Rendering speed and memory use on the Pi still need measuring.
