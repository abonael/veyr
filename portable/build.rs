fn main() {
    println!("cargo:rustc-link-arg=/DEPENDENTLOADFLAG:0x800");
    println!("cargo:rerun-if-changed=veyr.res");
    println!(
        "cargo:rustc-link-arg-bin=veyr={}/veyr.res",
        std::env::var("CARGO_MANIFEST_DIR").unwrap()
    );
}
