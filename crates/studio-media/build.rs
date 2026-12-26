fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // The Linux library that comes with intel_tex_2 is C++ and does not say so.
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "linux") {
        println!("cargo:rustc-link-lib=stdc++");
    }
}
