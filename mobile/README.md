# Nudgeling on the phone (trial)

The plan is in [ROADMAP.md](../ROADMAP.md): the figure of the desktop on a phone, with a small life of its own. Paired with the computer it
moves between the two, and one can talk with it, in writing and aloud. It is in no store. The figure, its behaviour and the drawing are Rust (`daemon/crates/nudgeling-mobile`); the app around it is native.

## Android

Needs the Android SDK 37 with the NDK 30.0.16248370, a JDK 21, `cargo install cargo-ndk` and
`rustup target add aarch64-linux-android x86_64-linux-android`. Vulkan and Android 11 or newer on the phone.

```powershell
cd mobile/android
./gradlew :app:assembleDebug                                        # builds the Rust part as well, always optimized
adb install -r app/build/outputs/apk/debug/app-debug.apk
adb logcat -s nudgeling                                             # a line with the measurements every two seconds
```

* **Touch:** tapping touches it, sliding strokes it, resting on it for a moment and then pulling lifts it; letting go drops it.
* **Buttons:** apple, cake, onigiri, tea (what it likes it takes by itself, the rest is brought to its mouth with the finger), dancing, bed
  or waking up. Above are the bond, its needs, how it feels and what it wishes.
* **By itself** it strolls, reads, drinks tea, watches television, lies on the floor, says something now and then and sleeps from 22 to
  8 o'clock. Its state is in `files/companion.json` of the app and is written every five seconds and on leaving.
* **The computer:** the laptop button pairs. On the computer: `nudgeling-daemon send pair` shows the first code (the menu of the icon beside the clock has the entry Phone only once one is paired); type the code. Both have to be on the
  same Wi-Fi; an address is only needed if the computer is not found. Windows asks once whether Nudgeling may use the private network.
  Then *Come over* and *Go home* move the figure, and the speech bubble opens the talk. What is known of the computer is in
  `files/link.json`, its figure in `files/figures/`.
* **Voice:** while the figure is on the phone, the voice of the computer comes from there; the volume keys set how loud. *Hush* (while it
  speaks) stops it. The microphone button opens and closes the microphone, which works once the speech recognition on the
  computer is ready; it closes by itself when the figure goes or the app is left. What is said is also in the talk.
* The gear opens views and measuring. **Measure** shows pictures per second, the longest pause between two, late ones (over 25 ms), the work of the processor per picture,
  memory, and how close the phone is to slowing down from heat (1.00 = there). For heat let it run for ten minutes, off the charger.
* **Pod view** shows the figure in the middle, on black and turned over, for the optical test of the Holo-Pod: brightness up, lay the
  phone flat under a clear sheet held at 45°. Which side has to be swapped depends on where the sheet is; both can be chosen before.

Pictures of the same views without a phone:
`cargo run --release -p nudgeling-mobile --example room -- ../avatars/snowwhite_oakheart.vrm <folder>` (from `daemon/`).

The connection without a phone, against a daemon without a window (from `daemon/`; `send pair` prints the code):

```powershell
cargo run -p nudgeling-daemon -- --port 47899 run --data-dir <folder 1> --no-voice --headless --devices 127.0.0.1:47811
cargo run -p nudgeling-daemon -- --port 47899 send pair
cargo run -p nudgeling-mobile --example phone -- ../avatars/snowwhite_oakheart.vrm <folder 2> 127.0.0.1:47811 <code>
```

To ask it aloud as well, start the daemon with a `voice.toml` and without `--no-voice`, and append a WAV file with the question; `voice.wav` in
folder 2 is the answer as a loudspeaker would play it. As long as the figure is on the phone the computer itself stays silent.

From the emulator that daemon has the address `10.0.2.2:47811`.

## iOS

There is no app yet, only the library with functions for Swift (`ios.rs`). It can be built, but not linked or tried, without a Mac:
`cargo rustc --release --lib --crate-type staticlib --target aarch64-apple-ios -p nudgeling-mobile`.
