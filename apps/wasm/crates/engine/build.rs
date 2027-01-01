fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("wasm32") {
        // Match native search's WORKER_STACK_BYTES (8 MiB) for the deep search recursion.
        println!("cargo:rustc-link-arg-cdylib=-zstack-size=8388608");
    }
}
