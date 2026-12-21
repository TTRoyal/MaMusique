fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    for v in ["PC_BUILD", "SB_CLIENT_ID", "UPDATE_TOKEN"] {
        println!("cargo:rerun-if-env-changed={v}");
    }
    // Icône et infos de l'exe Windows.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("ProductName", "MaMusique");
        res.set("FileDescription", "MaMusique");
        res.compile().expect("ressources Windows");
    }
}
