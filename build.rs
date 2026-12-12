fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_WINDOWS").is_ok() {
        let versao = std::env::var("CARGO_PKG_VERSION").unwrap_or_default();
        let mut res = winresource::WindowsResource::new();
        res.set("ProductName", "MIA Launcher")
            .set("FileDescription", "MIA Launcher — Arquivo Revolucionário")
            .set("CompanyName", "MIA")
            .set("FileVersion", &versao)
            .set("ProductVersion", &versao)
            .set_icon("assets/icon.ico");
        if let Err(e) = res.compile() {
            eprintln!("winresource: {}", e);
        }
    }
}
