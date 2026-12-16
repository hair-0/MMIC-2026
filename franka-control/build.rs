fn main() {
    println!("cargo:rerun-if-changed=native/pad.c");
    println!("cargo:rerun-if-changed=native/pad.h");
    println!("cargo:rerun-if-env-changed=SDL2_DIR");
    let mut build = cc::Build::new();
    if let Some(dir) = std::env::var_os("SDL2_DIR") {
        let root = std::path::PathBuf::from(dir);
        build.include(root.join("include"));
        println!("cargo:rustc-link-search=native={}", root.join("lib").display());
    }
    build.file("native/pad.c").compile("mmic_pad");
    println!("cargo:rustc-link-lib=SDL2");
}
