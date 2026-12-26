fn main() {
    println!("cargo:rerun-if-changed=../../assets/icon/sixide.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../assets/icon/sixide.ico");
        res.set("ProductName", "Sixide");
        res.set("FileDescription", "Sixide, a six-voice analogue synthesizer");
        res.compile().expect("the Windows icon could not be added");
    }
}
