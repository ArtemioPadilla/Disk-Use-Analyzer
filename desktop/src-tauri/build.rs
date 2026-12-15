fn main() {
    // `tauri::generate_context!` needs `frontendDist` to exist at compile time.
    // The real panel is built by `npm --prefix ../web run build:panel`
    // (`beforeBuildCommand`); for `cargo test` and clippy, which never show it,
    // a placeholder page is enough. It is never written over a real build.
    let dist = std::path::Path::new("../../web/dist-panel");
    if !dist.join("panel.html").exists() {
        let _ = std::fs::create_dir_all(dist);
        let _ = std::fs::write(
            dist.join("panel.html"),
            "<!doctype html><meta charset=utf-8><title>Panel</title>\
             <p>El panel no está compilado: ejecuta <code>npm --prefix web run build:panel</code>.</p>\n",
        );
    }
    println!("cargo:rerun-if-changed=../../web/dist-panel/panel.html");
    tauri_build::build()
}
