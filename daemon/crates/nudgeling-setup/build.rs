//! Gives the programs their icon on Windows.

fn main() -> std::io::Result<()> {
    const ICON: &str = "../../assets/nudgeling.ico";
    println!("cargo:rerun-if-changed={ICON}");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows") {
        winresource::WindowsResource::new()
            .set_icon(ICON)
            .set("ProductName", "Nudgeling")
            .set("FileDescription", "Nudgeling Setup")
            .set(
                "LegalCopyright",
                "Copyright (c) 2026 SnowwhiteOakheart, MIT License",
            )
            .compile()?;
    }
    Ok(())
}
