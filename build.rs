fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/shellwiz.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    resource("setup", "ShellWizSetup", "ShellWiz setup");
    resource("shellwiz", "ShellWiz", "ShellWiz desktop");
}

fn resource(binary: &str, product: &str, description: &str) {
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
    res.set_icon("assets/shellwiz.ico")
        .set("ProductName", product)
        .set("FileDescription", description)
        .set("OriginalFilename", &format!("{product}.exe"))
        .set("CompanyName", "BatchRouter")
        .compile_for(binary)
        .expect("Windows resource compiler");
}
