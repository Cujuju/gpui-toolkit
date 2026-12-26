//! Starts installers and swap helpers so they outlive this process.
use std::{
    ffi::OsString,
    fs::File,
    io,
    path::Path,
    process::{Command, Stdio},
};

pub trait Launcher: Send + Sync {
    /// `stdin` holds the running app open, so the new process must inherit it.
    fn start(&self, program: &Path, args: &[OsString], stdin: Option<File>) -> io::Result<()>;
    /// Asks the user for administrator rights first.
    fn start_elevated(&self, program: &Path, args: &[OsString]) -> io::Result<()>;
}

pub struct SystemLauncher;

impl Launcher for SystemLauncher {
    fn start(&self, program: &Path, args: &[OsString], stdin: Option<File>) -> io::Result<()> {
        let mut command = Command::new(program);
        command
            .args(args)
            .stdin(stdin.map_or_else(Stdio::null, Stdio::from))
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        detach(&mut command);
        command.spawn().map(drop)
    }

    #[cfg(windows)]
    fn start_elevated(&self, program: &Path, args: &[OsString]) -> io::Result<()> {
        use ::windows::{Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL, core::w};
        elevation::shell_execute(w!("runas"), program, args, SW_SHOWNORMAL)
    }
    #[cfg(not(windows))]
    fn start_elevated(&self, _: &Path, _: &[OsString]) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

#[cfg(windows)]
fn detach(command: &mut Command) {
    use ::windows::Win32::System::Threading::{CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW};
    use std::os::windows::process::CommandExt;
    // CREATE_NO_WINDOW gives console helpers (like powershell.exe) a hidden console without
    // flashing a window, while detaching them from the quitting app's process group.
    command.creation_flags((CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP).0);
}
#[cfg(unix)]
fn detach(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    const OWN_GROUP: i32 = 0;
    command.process_group(OWN_GROUP);
}

/// Joins UTF-16 arguments by the rules CommandLineToArgvW and the C runtime use to split them.
pub(crate) fn join_windows_args(args: &[Vec<u16>]) -> Vec<u16> {
    const QUOTE: u16 = b'"' as u16;
    const BACKSLASH: u16 = b'\\' as u16;
    const SPACE: u16 = b' ' as u16;
    const TAB: u16 = b'\t' as u16;

    let mut line = Vec::new();
    for units in args {
        if !line.is_empty() {
            line.push(SPACE);
        }
        let special = |unit: &u16| matches!(*unit, SPACE | TAB | QUOTE);
        if !units.is_empty() && !units.iter().any(special) {
            line.extend(units);
            continue;
        }
        line.push(QUOTE);
        let mut backslashes = 0;
        for &unit in units {
            if unit == QUOTE {
                // Double the run before a quote, then escape the quote.
                line.extend(std::iter::repeat_n(BACKSLASH, backslashes + 1));
            }
            backslashes = if unit == BACKSLASH {
                backslashes + 1
            } else {
                0
            };
            line.push(unit);
        }
        line.extend(std::iter::repeat_n(BACKSLASH, backslashes));
        line.push(QUOTE);
    }
    line
}

#[cfg(windows)]
mod elevation {
    use super::join_windows_args;
    use std::{ffi::OsString, io, os::windows::ffi::OsStrExt, path::Path};
    use windows::{
        Win32::{
            System::Com::{
                COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
            },
            UI::{
                Shell::{
                    SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW,
                },
                WindowsAndMessaging::SHOW_WINDOW_CMD,
            },
        },
        core::PCWSTR,
    };

    /// Joins arguments by the rules CommandLineToArgvW and the C runtime use to split them.
    pub(super) fn command_line(args: &[OsString]) -> Vec<u16> {
        let wide: Vec<Vec<u16>> = args.iter().map(|a| a.encode_wide().collect()).collect();
        join_windows_args(&wide)
    }

    fn io_error(error: windows::core::Error) -> io::Error {
        // Keep the Win32 code, such as 1223 when the user declines.
        const WIN32_CODE_MASK: i32 = 0xffff;
        io::Error::from_raw_os_error(error.code().0 & WIN32_CODE_MASK)
    }

    pub(super) fn shell_execute(
        verb: PCWSTR,
        program: &Path,
        args: &[OsString],
        show: SHOW_WINDOW_CMD,
    ) -> io::Result<()> {
        let terminated = |units: Vec<u16>| [units, vec![0]].concat();
        let file = terminated(program.as_os_str().encode_wide().collect());
        let parameters = terminated(command_line(args));
        let mut info = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            // This process is quitting, so finish the launch before returning.
            fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
            lpVerb: verb,
            lpFile: PCWSTR(file.as_ptr()),
            lpParameters: PCWSTR(parameters.as_ptr()),
            nShow: show.0,
            ..Default::default()
        };
        // SAFETY: every pointer in `info` outlives the call, and COM is balanced on this thread.
        unsafe {
            let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
            let result = ShellExecuteExW(&mut info);
            if com.is_ok() {
                CoUninitialize();
            }
            result.map_err(io_error)
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use ::windows::{
        Win32::{
            Foundation::{HLOCAL, LocalFree},
            UI::{Shell::CommandLineToArgvW, WindowsAndMessaging::SW_HIDE},
        },
        core::{PCWSTR, w},
    };
    use std::time::{Duration, Instant};

    #[test]
    fn elevated_arguments_split_back_into_the_originals() {
        let args = [
            "/S",
            "",
            "--user-data-dir=C:\\User profile\\",
            "a\\\\\"b\"",
            "tab\there",
            "C:\\plain\\",
            "ünï",
        ]
        .map(OsString::from);
        let mut line: Vec<u16> = "app.exe ".encode_utf16().collect();
        line.extend(elevation::command_line(&args));
        line.push(0);
        let mut count = 0;
        // SAFETY: `line` is terminated, and the result holds `count` strings until LocalFree.
        let split: Vec<OsString> = unsafe {
            let argv = CommandLineToArgvW(PCWSTR(line.as_ptr()), &mut count);
            let split = std::slice::from_raw_parts(argv, count as usize)
                .iter()
                .map(|arg| arg.to_string().unwrap().into())
                .collect();
            LocalFree(Some(HLOCAL(argv.cast())));
            split
        };
        assert_eq!(split[1..], args);
    }

    /// Covers everything except the `runas` verb, which would prompt the user.
    #[test]
    fn shell_launch_passes_arguments_and_reports_missing_programs() {
        const TIMEOUT: Duration = Duration::from_secs(20);
        const POLL: Duration = Duration::from_millis(20);
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("install er.cmd");
        let marker = dir.path().join("marker");
        std::fs::write(&script, "@echo %~1 %~2> \"%~dp0marker\"\r\n").unwrap();
        let args = ["--updated", "two words"].map(OsString::from);
        elevation::shell_execute(w!("open"), &script, &args, SW_HIDE).unwrap();
        let deadline = Instant::now() + TIMEOUT;
        let expected = "--updated two words";
        let written = || std::fs::read_to_string(&marker).unwrap_or_default();
        while written().trim() != expected {
            assert!(Instant::now() < deadline, "marker holds {:?}", written());
            std::thread::sleep(POLL);
        }
        let missing = dir.path().join("missing.exe");
        let error = elevation::shell_execute(w!("open"), &missing, &[], SW_HIDE).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
    }
}
