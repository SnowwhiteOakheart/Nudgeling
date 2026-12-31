# Nudgeling on the phone (trial)

Step 1 of the plan in [ROADMAP.md](../ROADMAP.md): does the figure of the desktop run on a phone? It does not talk to the computer yet and
is in no store. The figure, its behaviour and the drawing are Rust (`daemon/crates/nudgeling-mobile`); the app around it is native.

## Android

Needs the Android SDK 37 with the NDK 30.0.16248370, a JDK 21, `cargo install cargo-ndk` and
`rustup target add aarch64-linux-android x86_64-linux-android`. Vulkan and Android 11 or newer on the phone.

```powershell
cd mobile/android
./gradlew :app:assembleDebug                                        # builds the Rust part as well, always optimized
adb install -r app/build/outputs/apk/debug/app-debug.apk
adb logcat -s nudgeling                                             # a line with the measurements every two seconds
```

* **Touch:** hold and pull lifts the figure, letting go drops it.
* **Measure** shows pictures per second, the longest pause between two, late ones (over 25 ms), the work of the processor per picture,
  memory, and how close the phone is to slowing down from heat (1.00 = there). For heat let it run for ten minutes, off the charger.
* **Pod view** shows the figure in the middle, on black and turned over, for the optical test of the Holo-Pod: brightness up, lay the
  phone flat under a clear sheet held at 45°. Which side has to be swapped depends on where the sheet is; both can be chosen before.

Pictures of the same views without a phone:
`cargo run --release -p nudgeling-mobile --example room -- ../avatars/snowwhite_oakheart.vrm <folder>` (from `daemon/`).

## iOS

There is no app yet, only the library with functions for Swift (`ios.rs`). It can be built, but not linked or tried, without a Mac:
`cargo rustc --release --lib --crate-type staticlib --target aarch64-apple-ios -p nudgeling-mobile`.
