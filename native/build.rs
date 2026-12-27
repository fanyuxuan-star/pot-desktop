use image::{
    codecs::ico::{IcoEncoder, IcoFrame},
    imageops::FilterType,
    ExtendedColorType,
};
use std::{env, fs::File, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=pot.rc");
    println!("cargo:rerun-if-changed=../Klang.jpeg");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    // Resource compilation only: use the hero tile from the supplied sheet.
    // No JPEG decoding or scaling at application startup.
    let sheet = image::open("../Klang.jpeg").expect("Klang icon sheet");
    assert_eq!((sheet.width(), sheet.height()), (2048, 2048));
    let mut icon = sheet.crop_imm(631, 335, 786, 786).to_rgba8();
    for (x, y, p) in icon.enumerate_pixels_mut() {
        let dx = (176.0 - x.min(785 - x) as f32).max(0.);
        let dy = (176.0 - y.min(785 - y) as f32).max(0.);
        p[3] = ((176.5 - dx.hypot(dy)).clamp(0., 1.) * 255.) as u8;
    }
    let mut frames = vec![];
    for n in [16, 20, 24, 32, 40, 48, 64, 96, 128, 256] {
        let tile = image::imageops::resize(&icon, n, n, FilterType::Lanczos3);
        if n == 128 {
            tile.save(out.join("klang.png")).unwrap();
        }
        frames.push(IcoFrame::as_png(&tile, n, n, ExtendedColorType::Rgba8).unwrap());
    }
    IcoEncoder::new(File::create(out.join("klang.ico")).unwrap())
        .encode_images(&frames)
        .unwrap();
    if env::var("TARGET").unwrap() == "x86_64-pc-windows-gnu" {
        let object = out.join("icon.o");
        let rc = std::fs::canonicalize("pot.rc").unwrap();
        // Avoid verbatim Windows prefixes in the GNU preprocessor.
        let rc = rc.to_str().unwrap().trim_start_matches(r"\\?\");
        assert!(Command::new("windres")
            .current_dir(&out)
            .args([rc, "-O", "coff", "-o", "icon.o"])
            .status()
            .expect("windres")
            .success());
        println!("cargo:rustc-link-arg-bin=klang={}", object.display());
    }
}
