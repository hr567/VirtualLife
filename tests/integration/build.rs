// Only integration test targets attach private regressions. No source generation.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rustc-check-cfg=cfg(framework_regression)");
    println!("cargo:rustc-cfg=framework_regression");
}
