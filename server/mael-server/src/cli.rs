//! Command-line subcommands (hand-parsed; the surface is tiny).

use std::path::PathBuf;

/// What the binary was asked to do.
#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    /// Run the HTTP server (default).
    Serve,
    /// Print the version.
    Version,
    /// Create the owner account.
    UserCreate {
        /// Login email.
        email: String,
    },
    /// Rebuild the search index from the database.
    Reindex,
    /// Write a consistent backup of the database and blobs.
    Backup {
        /// Destination directory.
        to: PathBuf,
    },
    /// Restore a backup into an empty data directory.
    Restore {
        /// Backup directory.
        from: PathBuf,
    },
    /// Probe `/api/v1/health` on the local listener; exits non-zero when unhealthy (Docker HEALTHCHECK).
    Healthcheck,
    /// Print usage.
    Help,
}

/// Usage text.
pub const USAGE: &str = "\
mael-server [COMMAND]

Commands:
  serve                          Run the server (default)
  user create --email <address>  Create the owner account (prompts for a password)
  reindex                        Rebuild the search index
  backup --to <dir>              Write a consistent backup (database + blobs)
  restore --from <dir>           Restore a backup into an empty data directory
  healthcheck                    Exit 0 if the local server answers /api/v1/health
  --version                      Print the version

Configuration is read from environment variables; see deploy/.env.example.";

/// Parses `args` (without the program name).
pub fn parse(args: &[String]) -> Result<Command, String> {
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    let flag = |name: &str, rest: &[&str]| -> Result<String, String> {
        match rest {
            [n, v] if *n == name => Ok((*v).to_owned()),
            _ => Err(format!("expected `{name} <value>`")),
        }
    };
    match a.as_slice() {
        [] | ["serve"] => Ok(Command::Serve),
        ["healthcheck"] => Ok(Command::Healthcheck),
        ["reindex"] => Ok(Command::Reindex),
        ["--version"] | ["-V"] => Ok(Command::Version),
        ["--help"] | ["-h"] | ["help"] => Ok(Command::Help),
        ["user", "create", rest @ ..] => Ok(Command::UserCreate {
            email: flag("--email", rest)?,
        }),
        ["backup", rest @ ..] => Ok(Command::Backup {
            to: flag("--to", rest)?.into(),
        }),
        ["restore", rest @ ..] => Ok(Command::Restore {
            from: flag("--from", rest)?.into(),
        }),
        other => Err(format!("unknown command `{}`", other.join(" "))),
    }
}

/// Runs a non-serve command against the configured data directory.
pub async fn run(command: Command, config: &crate::config::Config) -> anyhow::Result<()> {
    match command {
        Command::UserCreate { email } => user_create(&email, config).await,
        Command::Backup { to } => {
            let m = crate::backup::backup(&config.data_dir, &to).await?;
            println!(
                "Backup written to {} ({} blob files, state {}).",
                to.display(),
                m.blob_files,
                m.modseq
            );
            println!("The master key is NOT included. Keep MAEL_MASTER_KEY stored separately.");
            Ok(())
        }
        Command::Restore { from } => {
            let (m, key_ok) =
                crate::backup::restore(&from, &config.data_dir, &config.master_key).await?;
            println!(
                "Restored backup from {} (server {}, state {}).",
                from.display(),
                m.version,
                m.modseq
            );
            match key_ok {
                Some(false) => anyhow::bail!(
                    "restored, but MAEL_MASTER_KEY cannot open the stored account secrets: use the key the backup was made with"
                ),
                Some(true) => println!("Master key verified against stored secrets."),
                None => println!("No account secrets stored yet."),
            }
            Ok(())
        }
        Command::Reindex => {
            let state = crate::build_state(config).await?;
            let n = state.indexer.rebuild().await?;
            println!("Indexed {n} messages.");
            Ok(())
        }
        Command::Healthcheck => healthcheck(config.bind).await,
        Command::Serve | Command::Version | Command::Help => Ok(()),
    }
}

/// Requests `/api/v1/health` over plain HTTP from the configured listener address.
pub async fn healthcheck(bind: std::net::SocketAddr) -> anyhow::Result<()> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut addr = bind;
    if addr.ip().is_unspecified() {
        addr.set_ip(if addr.is_ipv4() {
            [127, 0, 0, 1].into()
        } else {
            std::net::Ipv6Addr::LOCALHOST.into()
        });
    }
    let probe = async {
        let mut conn = tokio::net::TcpStream::connect(addr).await?;
        conn.write_all(b"GET /api/v1/health HTTP/1.0\r\nHost: localhost\r\n\r\n")
            .await?;
        let mut buf = Vec::new();
        conn.read_to_end(&mut buf).await?;
        Ok::<_, std::io::Error>(buf)
    };
    let response = tokio::time::timeout(std::time::Duration::from_secs(5), probe)
        .await
        .map_err(|_| anyhow::anyhow!("health check timed out"))??;
    if response.starts_with(b"HTTP/1.0 200") || response.starts_with(b"HTTP/1.1 200") {
        Ok(())
    } else {
        anyhow::bail!(
            "unhealthy: {}",
            String::from_utf8_lossy(&response[..response.len().min(40)])
        )
    }
}

async fn user_create(email: &str, config: &crate::config::Config) -> anyhow::Result<()> {
    let password = rpassword::prompt_password("Password (min 12 characters): ")?;
    let again = rpassword::prompt_password("Repeat password: ")?;
    if password != again {
        anyhow::bail!("passwords do not match");
    }
    let state = crate::build_state(config).await?;
    let (_, uri) = state
        .auth
        .create_user(email, &password)
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    println!("\nOwner account created for {email}.\n");
    println!(
        "Add this to your authenticator app (scan it as a QR code or paste the link):\n\n  {uri}\n"
    );
    println!("Keep the link private: anyone with it can generate your login codes.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> Result<Command, String> {
        parse(&s.split_whitespace().map(str::to_owned).collect::<Vec<_>>())
    }

    #[test]
    fn parses_commands() {
        assert_eq!(p("").unwrap(), Command::Serve);
        assert_eq!(p("serve").unwrap(), Command::Serve);
        assert_eq!(p("--version").unwrap(), Command::Version);
        assert_eq!(p("healthcheck").unwrap(), Command::Healthcheck);
        assert_eq!(
            p("user create --email me@example.com").unwrap(),
            Command::UserCreate {
                email: "me@example.com".into()
            }
        );
        assert_eq!(
            p("backup --to /tmp/b").unwrap(),
            Command::Backup {
                to: "/tmp/b".into()
            }
        );
        assert_eq!(
            p("restore --from /tmp/b").unwrap(),
            Command::Restore {
                from: "/tmp/b".into()
            }
        );
    }

    #[tokio::test]
    async fn healthcheck_accepts_200_and_rejects_others() {
        use tokio::io::AsyncWriteExt;
        for (reply, ok) in [
            (&b"HTTP/1.1 200 OK\r\n\r\n{}"[..], true),
            (&b"HTTP/1.1 503 Service Unavailable\r\n\r\n"[..], false),
        ] {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let reply = reply.to_vec();
            tokio::spawn(async move {
                use tokio::io::AsyncReadExt;
                let (mut s, _) = listener.accept().await.unwrap();
                let mut req = [0u8; 512];
                let _ = s.read(&mut req).await;
                let _ = s.write_all(&reply).await;
            });
            assert_eq!(healthcheck(addr).await.is_ok(), ok);
        }
        // Nothing listening.
        assert!(healthcheck("127.0.0.1:9".parse().unwrap()).await.is_err());
    }

    #[test]
    fn rejects_bad_input() {
        assert!(p("user create").is_err());
        assert!(p("frobnicate").is_err());
        assert!(p("backup").is_err());
    }
}
