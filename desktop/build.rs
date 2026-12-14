fn main() {
    // Keep build script minimal. On Windows this could embed an icon or manifest
    // in the future; no extra resources are required for a portable console-less build.
    println!("cargo:rerun-if-changed=build.rs");
}
