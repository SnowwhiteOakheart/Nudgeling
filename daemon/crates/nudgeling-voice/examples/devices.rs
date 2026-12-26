//! Prints the speakers and microphones it could use. Opens none of them.
//!
//! ```text
//! cargo run -p nudgeling-voice --example devices
//! ```

use nudgeling_protocol::AudioUse;

fn main() {
    for what in [AudioUse::Output, AudioUse::Input] {
        println!("{what:?}");
        for device in nudgeling_voice::devices::list(what) {
            println!("  {}  ({})", device.name, device.id);
        }
    }
}
