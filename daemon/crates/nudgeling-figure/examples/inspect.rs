//! Says what a figure file holds and what is missing:
//! `cargo run -p nudgeling-figure --example inspect -- figure.glb`
//!
//! A folder is read as a content folder (docs/PACKS.md).

use std::path::Path;

use nudgeling_figure::inspect;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    for path in std::env::args().skip(1) {
        println!("{path}");
        let path = Path::new(&path);
        if path.is_dir() {
            println!("{:#?}", inspect::pack(path));
        } else {
            print!("{}", inspect::figure(path)?.describe());
        }
    }
    Ok(())
}
