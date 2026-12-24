use embed_manifest::{embed_manifest, new_manifest};

fn main() {
    // The default manifest asks for per-monitor DPI awareness and modern-looking controls.
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        let name = if std::env::var_os("CARGO_FEATURE_PUBLIC").is_some() { "BallTaskbar" } else { "NbaWidget" };
        embed_manifest(new_manifest(name)).expect("cannot embed the manifest");
    }
    println!("cargo:rerun-if-changed=build.rs");
}
