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
        if let Err(e) = res.compile() {
            // Sans windres (vérification croisée depuis Linux), l'exe n'aura simplement pas d'icône.
            if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
                panic!("ressources Windows : {e}");
            }
            println!("cargo:warning=ressources Windows ignorées : {e}");
        }
    }
}
