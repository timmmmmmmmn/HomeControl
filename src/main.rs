// Desktopversie om snel te testen: `cargo run` (gegevens in ~/Library/Application Support/HomeControl-dev).
fn main() {
    env_logger::init();
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let dir = std::env::var("HOME").map(|h| std::path::PathBuf::from(h).join("Library/Application Support/HomeControl-dev")).unwrap_or_default();
    homecontrol::run(dir);
}
