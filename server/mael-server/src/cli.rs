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
    /// Print usage.
    Help,
}

/// Usage text.
pub const USAGE: &str = "\
mael-server [COMMAND]

Commands:
  serve                          Run the server (default)
  user create --email <address>  Create the owner account (prompts for a password)
  backup --to <dir>              Write a consistent backup (database + blobs)
  restore --from <dir>           Restore a backup into an empty data directory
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
        Command::Backup { .. } | Command::Restore { .. } => {
            anyhow::bail!("backup and restore are provided by the deploy tooling issue")
        }
        Command::Serve | Command::Version | Command::Help => Ok(()),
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

    #[test]
    fn rejects_bad_input() {
        assert!(p("user create").is_err());
        assert!(p("frobnicate").is_err());
        assert!(p("backup").is_err());
    }
}
