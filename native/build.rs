fn main() {
    println!("cargo:rerun-if-changed=pot.rc");
    println!("cargo:rerun-if-changed=../src-tauri/icons/icon.ico");
    if std::env::var("TARGET").unwrap() == "x86_64-pc-windows-gnu" {
        let out = format!("{}/icon.o", std::env::var("OUT_DIR").unwrap());
        if std::process::Command::new("windres")
            .args(["pot.rc", "-O", "coff", "-o", &out])
            .status()
            .is_ok_and(|s| s.success())
        {
            println!("cargo:rustc-link-arg-bin=pot-native={out}");
        }
    }
}
