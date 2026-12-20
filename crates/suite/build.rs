fn main() {
    println!("cargo:rerun-if-changed=assets/suite.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut resource = winresource::WindowsResource::new();
        // Icon resource ordinal 1 is also loaded at runtime for the tray icon.
        resource.set_icon_with_id("assets/suite.ico", "1");
        resource.set("ProductName", "SiR System Suite");
        resource.set("FileDescription", "SiR System Suite");
        resource.set("CompanyName", "SiR_KaMiKaZeE");
        resource.set("LegalCopyright", "SiR_KaMiKaZeE. Licensed under GPL-3.0.");
        resource.set("OriginalFilename", "sir-system-suite.exe");
        if let Err(error) = resource.compile() {
            println!("cargo:warning=Unable to embed Windows resources: {error}");
        }
    }
}