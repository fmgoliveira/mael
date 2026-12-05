//! Mael sync server entry point.

use mael_server::config::Config;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    if std::env::args().nth(1).as_deref() == Some("--version") {
        println!("mael-server {}", mael_server::VERSION);
        return Ok(());
    }
    let config = match Config::from_env() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("mael-server: configuration error: {e}");
            std::process::exit(2);
        }
    };
    mael_server::init_logging(&config)?;
    mael_server::serve(&config, mael_server::shutdown_signal()).await
}
