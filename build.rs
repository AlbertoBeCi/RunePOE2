fn main() {
    if cfg!(target_os = "windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("ProductName", "RunePolle");
        res.set("FileDescription", "PoE 2 Expedition Price Overlay");
        res.compile().expect("Failed to compile Windows icon resource");
    }
}
