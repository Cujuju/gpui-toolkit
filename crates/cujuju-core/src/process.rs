//! Runs command line tools behind a trait, so release flows can be tested without them.
use std::{
    fmt, io,
    path::PathBuf,
    process::{Command, Stdio},
};

#[derive(Debug)]
pub struct CommandError {
    pub command: String,
    /// The tool's error output, or why it could not start.
    pub message: String,
}

impl fmt::Display for CommandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.command, self.message)
    }
}
impl std::error::Error for CommandError {}
impl From<CommandError> for io::Error {
    fn from(error: CommandError) -> Self {
        io::Error::other(error)
    }
}

pub trait CommandRunner {
    /// Returns trimmed standard output.
    fn run(&self, program: &str, args: &[&str]) -> Result<String, CommandError>;
}

/// Runs real processes in `directory`.
pub struct SystemCommands {
    pub directory: PathBuf,
}

/// One printable line. Quoting is for reading, not for a shell.
pub fn display_command(program: &str, args: &[&str]) -> String {
    let mut line = program.to_owned();
    for arg in args {
        line.push(' ');
        if arg.is_empty() || arg.contains(char::is_whitespace) {
            line.push_str(&format!("{arg:?}"));
        } else {
            line.push_str(arg);
        }
    }
    line
}

impl CommandRunner for SystemCommands {
    fn run(&self, program: &str, args: &[&str]) -> Result<String, CommandError> {
        let error = |message| CommandError {
            command: display_command(program, args),
            message,
        };
        let output = Command::new(program)
            .args(args)
            .current_dir(&self.directory)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| error(e.to_string()))?;
        if output.status.success() {
            return Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned());
        }
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        Err(error(if stderr.is_empty() {
            output.status.to_string()
        } else {
            stderr
        }))
    }
}

#[test]
fn system_commands_report_output_failures_and_missing_tools() {
    let commands = SystemCommands {
        directory: std::env::temp_dir(),
    };
    assert!(
        commands
            .run("cargo", &["--version"])
            .unwrap()
            .starts_with("cargo")
    );
    let failed = commands.run("cargo", &["no-such-command"]).unwrap_err();
    assert_eq!(failed.command, "cargo no-such-command");
    assert!(failed.message.contains("no-such-command"));
    assert!(commands.run("no-such-tool", &["two words"]).is_err());
    assert_eq!(display_command("gh", &["a b", ""]), "gh \"a b\" \"\"");
}
