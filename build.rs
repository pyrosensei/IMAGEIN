//! Build Windows resources from original geometry, without external icon assets.
use std::{env, fs, path::PathBuf, process::Command};

fn icon(sizes: &[u32]) -> Vec<u8> {
    let mut out = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut bodies = Vec::new();
    for &size in sizes {
        let mut bmp = Vec::<u8>::new();
        for value in [
            40u32,
            size,
            size * 2,
            0x00200001,
            0,
            size * size * 4,
            0,
            0,
            0,
            0,
        ] {
            bmp.extend(value.to_le_bytes())
        }
        for y in (0..size).rev() {
            for x in 0..size {
                let mut inside = 0;
                let mut tick = 0;
                for sy in 0..4 {
                    for sx in 0..4 {
                        let px = (x as f32 + (sx as f32 + 0.5) / 4.) / size as f32;
                        let py = (y as f32 + (sy as f32 + 0.5) / 4.) / size as f32;
                        let dx = ((px - 0.5).abs() - 0.225).max(0.);
                        let dy = ((py - 0.5).abs() - 0.225).max(0.);
                        if dx * dx + dy * dy < 0.245 * 0.245 {
                            inside += 1;
                            let segment = |x: f32, y: f32, u: f32, v: f32| {
                                let s =
                                    (((px - x) * u + (py - y) * v) / (u * u + v * v)).clamp(0., 1.);
                                (px - x - u * s).hypot(py - y - v * s) < 0.062
                            };
                            if segment(0.245, 0.52, 0.17, 0.163)
                                || segment(0.415, 0.683, 0.338, -0.366)
                            {
                                tick += 1
                            }
                        }
                    }
                }
                let c = |v: u32| (v + (255 - v) * tick / inside.max(1)) as u8;
                bmp.extend([
                    c(224),
                    c(72 + 25 * y / size),
                    c(55),
                    ((inside * 255 + 8) / 16) as u8,
                ]);
            }
        }
        bmp.resize(bmp.len() + (size * size.div_ceil(32) * 4) as usize, 0);
        out.extend([size as u8, size as u8, 0, 0, 1, 0, 32, 0]);
        out.extend((bmp.len() as u32).to_le_bytes());
        out.extend((6 + 16 * sizes.len() as u32 + bodies.len() as u32).to_le_bytes());
        bodies.extend(bmp)
    }
    out.extend(bodies);
    out
}
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=IMAGEIN_MODERN");
    for (variable, flag, value) in [
        ("IMAGEIN_STORE", "imagein_store", "1"),
        ("IMAGEIN_CHANNEL", "imagein_stable", "stable"),
    ] {
        println!("cargo:rerun-if-env-changed={variable}");
        println!("cargo:rustc-check-cfg=cfg({flag})");
        if env::var(variable).as_deref() == Ok(value) {
            println!("cargo:rustc-cfg={flag}");
        }
    }
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(
        out.join("IMAGEIN.ico"),
        icon(&[
            16, 20, 24, 28, 30, 32, 36, 40, 44, 48, 60, 64, 72, 80, 96, 128, 256,
        ]),
    )
    .unwrap();
    let manifest = if env::var("IMAGEIN_MODERN").as_deref() == Ok("1") {
        assert_eq!(env::var("TARGET").unwrap(), "x86_64-pc-windows-gnu");
        println!("cargo:rerun-if-changed=modern/IMAGEIN.manifest");
        fs::copy("modern/IMAGEIN.manifest", out.join("IMAGEIN.manifest")).unwrap();
        for size in [
            16, 20, 24, 28, 30, 32, 36, 40, 44, 48, 50, 60, 64, 72, 80, 88, 96, 128, 150, 176, 256,
        ] {
            fs::write(out.join(format!("logo-{size}.ico")), icon(&[size])).unwrap();
        }
        "1 24 \"IMAGEIN.manifest\"\n"
    } else {
        ""
    };
    let version = env!("CARGO_PKG_VERSION");
    let tuple = version.replace('.', ",");
    let rc = format!(
        r#"101 ICON "IMAGEIN.ico"
{manifest}1 VERSIONINFO
FILEVERSION {tuple},0
PRODUCTVERSION {tuple},0
FILETYPE 1
FILEOS 0x40004
BEGIN
 BLOCK "StringFileInfo"
 BEGIN
  BLOCK "040904b0"
  BEGIN
    VALUE "FileDescription", "Resize and compress images for upload\0"
    VALUE "FileVersion", "{version}.0\0"
    VALUE "InternalName", "IMAGEIN\0"
    VALUE "OriginalFilename", "IMAGEIN.exe\0"
    VALUE "ProductName", "IMAGEIN\0"
    VALUE "ProductVersion", "{version}\0"
  END
 END
 BLOCK "VarFileInfo"
 BEGIN
    VALUE "Translation", 0x0409, 1200
 END
END
"#
    );
    fs::write(out.join("IMAGEIN.rc"), rc).unwrap();
    let status = Command::new("windres")
        .current_dir(&out)
        .args(["-i", "IMAGEIN.rc", "-O", "coff", "-o", "IMAGEIN-res.o"])
        .status()
        .expect("Install windres (LLVM-MinGW) and put its bin folder on PATH.");
    assert!(status.success(), "Cannot compile the IMAGEIN resources.");
    println!(
        "cargo:rustc-link-arg-bin=IMAGEIN={}",
        out.join("IMAGEIN-res.o").display()
    );
}
