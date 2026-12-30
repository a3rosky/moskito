//! Sous Windows, l'icône doit être dans `Moskito.exe` : une fois le programme
//! épinglé, la barre des tâches lit celle du fichier et non celle de la fenêtre.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let icone = "../../src/Moskito/Assets/moskito.ico";
    println!("cargo:rerun-if-changed={icone}");
    let mut ressources = winresource::WindowsResource::new();
    ressources
        .set_icon(icone)
        .set("ProductName", "Moskito")
        .set("FileDescription", "Moskito");
    // Construction croisée depuis Linux : outils de mingw.
    if !cfg!(target_os = "windows") {
        ressources.set_windres_path("x86_64-w64-mingw32-windres");
        ressources.set_ar_path("x86_64-w64-mingw32-ar");
    }
    ressources.compile().expect("icône de Moskito.exe");
}
