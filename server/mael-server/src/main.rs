//! Mael sync server entry point. Real functionality arrives in M1.

/// Version string reported by `mael-server --version`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Returns the line printed when the binary starts.
pub fn banner() -> String {
    format!("mael-server {VERSION}")
}

fn main() {
    println!("{}", banner());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn banner_contains_version() {
        assert!(banner().ends_with(VERSION));
    }
}
