fn main() {
    println!("cargo:rustc-link-arg-cdylib=/DELAYLOAD:vi-probe-delayed.dll");
    println!("cargo:rustc-link-lib=delayimp");
}
