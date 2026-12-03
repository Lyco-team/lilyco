fn main() {
    let directory = std::env::var("CARGO_MANIFEST_DIR").expect("Cargo manifest directory");
    println!("cargo:rerun-if-changed=memory.x");
    println!("cargo:rustc-link-arg=-T{directory}/memory.x");
}
