//! Refreshes committed screenshots through a pull request while a release is promoted.
use crate::Result;
use cujuju_core::process::{CommandError, CommandRunner};
use std::path::PathBuf;

const USAGE: &str = "usage: promote <version> [--dry-run]";
const PROMOTE: &str = "promote";
const DRY_RUN: &str = "--dry-run";

pub struct PromoteOptions<'a> {
    /// `owner/name` of the source repo.
    pub repo: &'a str,
    /// Program and arguments that build the app, run before capture.
    pub build: (&'a str, &'a [&'a str]),
    /// Must run in the repo's root.
    pub commands: &'a dyn CommandRunner,
}

enum Request<'a> {
    /// Another release command, or a dry run.
    Skip,
    Promote(&'a str),
}

/// The form release versions take, such as `1.2.3`.
fn is_version(text: &str) -> bool {
    text.split('.')
        .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
}

fn parse(args: &[String]) -> Result<Request<'_>> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    // Anything unexpected is an error: a mistyped --dry-run or version must not push.
    let (version, dry_run) = match args[..] {
        [PROMOTE, DRY_RUN, version] | [PROMOTE, version, DRY_RUN] => (version, true),
        [PROMOTE, version] => (version, false),
        [PROMOTE, ..] => return Err(USAGE.into()),
        _ => return Ok(Request::Skip),
    };
    let version = version.strip_prefix('v').unwrap_or(version);
    match (is_version(version), dry_run) {
        (false, _) => Err(USAGE.into()),
        (true, true) => Ok(Request::Skip),
        (true, false) => Ok(Request::Promote(version)),
    }
}

/// Call before the release CLI with the same arguments. It acts only on a real
/// `promote <version>`. A pull request that can't merge is a warning. Other failures stop.
pub fn promote_screenshots(
    options: &PromoteOptions<'_>,
    args: &[String],
    capture: impl FnOnce() -> Result<Vec<PathBuf>>,
) -> Result<()> {
    let Request::Promote(version) = parse(args)? else {
        return Ok(());
    };
    let run = |program: &str, args: &[&str]| options.commands.run(program, args);
    let git = |args: &[&str]| run("git", args);
    git(&["fetch", "origin", "main"])?;
    let on_main = git(&["branch", "--show-current"])? == "main"
        && git(&["rev-parse", "HEAD"])? == git(&["rev-parse", "origin/main"])?;
    if !on_main {
        return Err("Promote from main at origin/main. The screenshot PR is based on it.".into());
    }
    run(options.build.0, options.build.1)?;
    let files = capture()?;
    let files = files
        .iter()
        .map(|file| {
            file.to_str()
                .ok_or_else(|| format!("{} is not UTF-8", file.display()))
        })
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let on_files = |args: &[&str]| git(&[args, &["--"], &files].concat());
    if files.is_empty() || on_files(&["status", "--porcelain"])?.is_empty() {
        return Ok(());
    }

    let branch = format!("release/screenshots-v{version}");
    let title = format!("docs: refresh screenshots for v{version}");
    git(&["switch", "-C", &branch])?;
    let pushed = on_files(&["add"])
        .and_then(|_| on_files(&["commit", "-m", &title]))
        // Reruns replace this generated branch.
        .and_then(|_| git(&["push", "--force", "-u", "origin", &branch]));
    let restored = git(&["switch", "main"]);
    pushed?;
    restored?;
    let url = pull_request(options, &branch, &title, version)?;
    println!("Screenshot PR: {url}");
    let merge = |extra: &[&str]| run("gh", &[&["pr", "merge", &url], extra].concat());
    if merge(&["--auto", "--squash"])
        .or_else(|_| merge(&["--squash"]))
        .is_err()
    {
        eprintln!("Couldn't merge {url}. Merge it by hand.");
    }
    Ok(())
}

/// The branch's open pull request, created when there is none.
fn pull_request(
    options: &PromoteOptions<'_>,
    branch: &str,
    title: &str,
    version: &str,
) -> std::result::Result<String, CommandError> {
    let pr = |command: &str, rest: &[&str]| {
        let common = [
            "pr",
            command,
            "--repo",
            options.repo,
            "--base",
            "main",
            "--head",
            branch,
        ];
        options.commands.run("gh", &[&common, rest].concat())
    };
    let open = pr(
        "list",
        &["--state", "open", "--json", "url", "--jq", ".[0].url"],
    )?;
    if !open.is_empty() {
        return Ok(open);
    }
    let body = format!(
        "Demo screenshots refreshed while promoting {version}. The release doesn't depend on it."
    );
    pr("create", &["--title", title, "--body", &body])
}

#[cfg(test)]
#[path = "promote_tests.rs"]
mod tests;
