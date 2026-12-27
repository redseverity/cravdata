use std::env;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-env-changed=PKG_CONFIG_PATH");
    println!("cargo:rerun-if-env-changed=LIBRARY_PATH");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("linux") {
        return;
    }

    let available = Command::new("pkg-config")
        .args(["--exists", "libb2"])
        .status()
        .is_ok_and(|status| status.success());

    if available {
        // libarchive2-sys enables system BLAKE2 but omits its Linux link directive.
        if let Some(paths) = env::var_os("LIBRARY_PATH") {
            for path in env::split_paths(&paths) {
                println!("cargo:rustc-link-search=native={}", path.display());
            }
        }
        println!("cargo:rustc-link-arg=-Wl,--no-as-needed");
        println!("cargo:rustc-link-arg=-lb2");
    }
}
