use embed_manifest::{embed_manifest, new_manifest};

fn main() {
    // The default manifest asks for per-monitor DPI awareness and modern-looking controls.
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        embed_manifest(new_manifest("NbaWidget")).expect("cannot embed the manifest");
    }
    println!("cargo:rerun-if-changed=build.rs");
}
