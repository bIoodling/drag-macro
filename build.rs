fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut resource = winres::WindowsResource::new();
    resource.set_icon("assets/offhours.ico");
    resource.set("ProductName", "offhours");
    resource.set("CompanyName", "offhours");
    resource.set("FileDescription", "offhours - Fortnite Drag Macro");
    resource.set("LegalCopyright", "offhours");
    resource.set("InternalName", "offhours");
    resource.set("OriginalFilename", "offhours.exe");
    resource.compile().expect("Windows executable icon/resource compilation failed");
}
