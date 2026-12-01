//! Übersetzt die Slint-Oberfläche. Der Stil richtet sich nach dem Zielsystem:
//! Cupertino auf macOS, Fluent auf Windows und Linux (GNOME; Slint hat keinen GNOME-Stil).
//! Mit der Umgebungsvariable SLINT_STYLE lässt sich der Stil beim Bauen überschreiben.

fn main() {
    println!("cargo:rerun-if-env-changed=SLINT_STYLE");
    let style = std::env::var("SLINT_STYLE")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            match std::env::var("CARGO_CFG_TARGET_OS").as_deref() {
                Ok("macos") => "cupertino",
                _ => "fluent",
            }
            .to_string()
        });
    let config = slint_build::CompilerConfiguration::new().with_style(style);
    slint_build::compile_with_config("ui/app.slint", config)
        .expect("Slint-Oberfläche konnte nicht übersetzt werden");
}
