use std::path::PathBuf;
fn main() {
    resource(
        "setup",
        "ShellWizSetup",
        "ShellWiz setup",
        logo_pixels::pixels(),
    );
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/logo_pixels.rs");
    println!("cargo:rerun-if-changed=assets/shellwiz.rgba");
    resource(
        "shellwiz",
        "ShellWiz",
        "ShellWiz desktop",
        logo_pixels::pixels(),
    );
}
fn resource(binary: &str, product: &str, description: &str, pixels: Vec<u8>) {
    // 32-bit ICO, with a legacy AND mask for Windows' icon resource reader.
    let mut ico = vec![0, 0, 1, 0, 1, 0, 64, 64, 0, 0, 1, 0, 32, 0];
    for n in [
        40u32 + 64 * 64 * 4 + 8 * 64,
        22,
        40,
        64,
        128,
        0x00200001,
        0,
        64 * 64 * 4,
        0,
        0,
        0,
        0,
    ] {
        ico.extend(n.to_le_bytes());
    }
    for row in pixels.as_chunks::<{ 64 * 4 }>().0.iter().rev() {
        for p in row.as_chunks::<4>().0 {
            ico.extend([p[2], p[1], p[0], p[3]]);
        }
    }
    ico.extend([0u8; 8 * 64]);
    let path = PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join(format!("{product}.ico"));
    std::fs::write(&path, ico).unwrap();
    let mut res = winresource::WindowsResource::new();
    // Rust's GNU Windows CRT already embeds an asInvoker manifest.
    if binary == "setup" && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("gnu") {
        res.set_manifest(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security><requestedPrivileges>
      <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
    </requestedPrivileges></security>
  </trustInfo>
</assembly>"#,
        );
    }
    res.set_icon(path.to_str().unwrap())
        .set("ProductName", product)
        .set("FileDescription", description)
        .set("OriginalFilename", &format!("{product}.exe"))
        .set("CompanyName", "BatchRouter")
        .compile_for(binary)
        .expect("Windows resource compiler");
}
#[path = "src/logo_pixels.rs"]
mod logo_pixels;
