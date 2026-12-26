use super::{ReleaseConfig, keygen, nightly, promote};
use crate::{Error, Result, UpdatePlatform};
use cujuju_core::process::CommandRunner;
use std::process::ExitCode;

const USAGE: &str = "usage: keygen | nightly [--dry-run] | promote <version> [--dry-run]";

fn run(config: &ReleaseConfig, args: &[String], commands: &dyn CommandRunner) -> Result<()> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let (flags, words): (Vec<&str>, Vec<&str>) =
        args.into_iter().partition(|arg| arg.starts_with("--"));
    // A mistyped --dry-run must not publish.
    let dry_run = match flags[..] {
        [] => false,
        ["--dry-run"] => true,
        _ => return Err(Error::new(USAGE)),
    };
    match words[..] {
        ["keygen"] if !dry_run => {
            keygen(config)?;
            println!(
                "Private key: {} (back it up somewhere safe, outside the repo)",
                config.key_file.display()
            );
            println!(
                "Public key:  {} (commit it; builds embed it)",
                config.public_key_file.display()
            );
            Ok(())
        }
        ["nightly"] => {
            let platform = UpdatePlatform::current().ok_or_else(|| {
                Error::new(format!("no update path for {}", std::env::consts::OS))
            })?;
            nightly(config, platform, commands, dry_run)
        }
        ["promote", version] => promote(config, version, commands, dry_run),
        _ => Err(Error::new(USAGE)),
    }
}

/// Runs one command from `args`, which exclude the program name.
pub fn run_release_cli(
    config: &ReleaseConfig,
    args: &[String],
    commands: &dyn CommandRunner,
) -> ExitCode {
    match run(config, args, commands) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("✗ {error}");
            ExitCode::FAILURE
        }
    }
}
