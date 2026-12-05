//! Mael sync server entry point.

use mael_server::cli::{self, Command};
use mael_server::config::Config;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let command = match cli::parse(&args) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("mael-server: {e}\n\n{}", cli::USAGE);
            std::process::exit(2);
        }
    };
    match command {
        Command::Version => {
            println!("mael-server {}", mael_server::VERSION);
            return Ok(());
        }
        Command::Help => {
            println!("{}", cli::USAGE);
            return Ok(());
        }
        _ => {}
    }
    let config = match Config::from_env() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("mael-server: configuration error: {e}");
            std::process::exit(2);
        }
    };
    match command {
        Command::Serve => {
            mael_server::init_logging(&config)?;
            mael_server::serve(&config, mael_server::shutdown_signal()).await
        }
        other => mael_server::cli::run(other, &config).await,
    }
}
