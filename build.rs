fn main() {
    if std::env::var("CARGO_CFG_WINDOWS").is_ok() {
        let mut res = winresource::WindowsResource::new();
        res.set("ProductName", "MIA Launcher")
            .set("FileDescription", "MIA Launcher — Arquivo Revolucionário")
            .set("CompanyName", "MIA")
            .set_icon("assets/icon.ico");
        if let Err(e) = res.compile() {
            eprintln!("winresource: {}", e);
        }
    }
}
