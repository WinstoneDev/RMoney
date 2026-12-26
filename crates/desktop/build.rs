//! Icône et informations de version de l'exécutable Windows.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(windows)]
    {
        let icon = "../../packaging/windows/icon.ico";
        println!("cargo:rerun-if-changed={icon}");
        winresource::WindowsResource::new()
            .set_icon(icon)
            .set("ProductName", "RMoney")
            .set("FileDescription", "RMoney")
            .set("LegalCopyright", "Licence MIT")
            .compile()
            .expect("ressources Windows");
    }
}
