fn main() {
    for path in [
        "templates",
        "web/src",
        "web/check.mjs",
        "web/site.toml",
        "web/vite.site.ts",
        "web/vite.rapid.ts",
        "web/index.html",
        "web/package.json",
        "ops",
    ] {
        println!("cargo:rerun-if-changed={path}");
    }
}
