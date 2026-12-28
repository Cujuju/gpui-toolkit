//! Helpers for real Windows NSIS per-user installer verification in disposable temp directories.
pub mod release;

use cujuju_updates::{
    Host, Launcher, SystemLauncher, UpdateChannel, UpdatePlatform, UpdateStatus, Updater,
    UpdaterOptions,
};
use release::LocalReleaseTransport;
use serde::{Deserialize, Serialize};
use std::{
    env,
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, OnceLock, atomic::Ordering},
    thread::sleep,
    time::{Duration, Instant},
};

pub const APP_NAME: &str = "CujujuNsisTest";
pub const ARCH: &str = "x64";
pub const CONTEXT: &str = "cujuju-nsis-test-v1";
pub const REPO: &str = "test/windows-nsis";
pub const CHILD_CONFIG_ENV: &str = "CUJUJU_NSIS_CHILD_CONFIG";
pub const CHILD_ARGS: [&str; 4] = ["--exact", "fixture_entry", "--ignored", "--test-threads=1"];
pub const TIMEOUT: Duration = Duration::from_secs(30);
pub const POLL: Duration = Duration::from_millis(50);
pub const RUNNING_GRACE: Duration = Duration::from_millis(700);

const PAYLOAD_BYTES: usize = 512 * 1024;
const VERSION_MARKER: &[u8] = b"\nCUJUJU_APP_VERSION:";

/// Disposable per-user NSIS script: zero registry writes, zero shortcuts, temp dir only.
const NSIS_SCRIPT: &str = r#"
Unicode true
Name "CujujuNsisTest ${APP_VERSION}"
OutFile "${OUT_FILE}"
InstallDir "${INSTALL_DIR}"
RequestExecutionLevel user
SilentInstall silent
SetCompressor zlib
CRCCheck on

!include "FileFunc.nsh"

Section "Install"
  SetOutPath "$INSTDIR"
  File "/oname=App.exe" "${APP_EXE}"
  File "/oname=shared.bin" "${SHARED_PAYLOAD}"
  CopyFiles /SILENT "$EXEPATH" "$INSTDIR\update-seed.bin"

  ${GetParameters} $R0
  FileOpen $0 "$INSTDIR\nsis-run.txt" w
  FileWrite $0 "${APP_VERSION}$\r$\n"
  FileWrite $0 "$R0$\r$\n"
  FileClose $0

  ${GetOptions} $R0 "--force-run" $R1
  IfErrors done
    Exec '"$INSTDIR\App.exe" $R0'
  done:
SectionEnd
"#;

/// Tiny disposable Windows executable embedded into each NSIS installer as `App.exe`.
const APP_EXE_SOURCE: &str = r#"
use std::{env, fs};

const MARKER: &[u8] = b"\nCUJUJU_APP_VERSION:";

fn main() {
    let exe = env::current_exe().expect("current_exe");
    let bytes = fs::read(&exe).expect("read self");
    let pos = bytes
        .windows(MARKER.len())
        .rposition(|window| window == MARKER)
        .expect("missing version marker");
    let version = std::str::from_utf8(&bytes[pos + MARKER.len()..])
        .expect("utf8 version")
        .trim();
    let args: Vec<String> = env::args().skip(1).collect();
    let dir = exe.parent().expect("install dir");
    fs::write(
        dir.join("relaunched.txt"),
        format!("{version}\n{}\n", args.join("|")),
    )
    .expect("write relaunch marker");
}
"#;

/// Locates `makensis.exe` from `MAKENSIS` env var or `PATH`.
pub fn find_makensis() -> PathBuf {
    if let Some(path) = env::var_os("MAKENSIS") {
        let candidate = PathBuf::from(path);
        assert!(
            candidate.is_file(),
            "MAKENSIS does not point to a file: {}",
            candidate.display()
        );
        return candidate;
    }
    if let Some(paths) = env::var_os("PATH") {
        for dir in env::split_paths(&paths) {
            let candidate = dir.join("makensis.exe");
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    panic!("makensis.exe not found; set MAKENSIS or add NSIS to PATH");
}

fn app_stub_bytes() -> &'static [u8] {
    static BYTES: OnceLock<Vec<u8>> = OnceLock::new();
    BYTES.get_or_init(|| {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("app.rs");
        let out = dir.path().join("app.exe");
        fs::write(&src, APP_EXE_SOURCE).unwrap();
        let status = Command::new("rustc")
            .args(["--edition=2024", "-O", "-o"])
            .arg(&out)
            .arg(&src)
            .status()
            .expect("rustc must be available");
        assert!(status.success(), "failed to compile disposable App.exe");
        fs::read(&out).unwrap()
    })
}

/// Deterministic 512 KiB payload so non-solid NSIS installers share chunks across versions.
fn shared_payload_bytes() -> &'static [u8] {
    static PAYLOAD: OnceLock<Vec<u8>> = OnceLock::new();
    PAYLOAD.get_or_init(|| {
        let mut state: u32 = 987_654_321;
        std::iter::repeat_with(|| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state as u8
        })
        .take(PAYLOAD_BYTES)
        .collect()
    })
}

/// Builds a real per-user NSIS `.exe` installer targeting `install_dir` (no registry writes).
pub fn build_nsis_installer(
    makensis: &Path,
    work_dir: &Path,
    version: &str,
    install_dir: &Path,
    out_file: &Path,
) {
    fs::create_dir_all(work_dir).unwrap();
    if let Some(parent) = out_file.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let mut app_bytes = app_stub_bytes().to_vec();
    app_bytes.extend_from_slice(VERSION_MARKER);
    app_bytes.extend_from_slice(version.as_bytes());
    app_bytes.push(b'\n');
    let app_path = work_dir.join(format!("App-{version}.exe"));
    fs::write(&app_path, &app_bytes).unwrap();

    let payload_path = work_dir.join("shared.bin");
    if !payload_path.exists() {
        fs::write(&payload_path, shared_payload_bytes()).unwrap();
    }
    let script_path = work_dir.join(format!("installer-{version}.nsi"));
    fs::write(&script_path, NSIS_SCRIPT).unwrap();

    let output = Command::new(makensis)
        .arg("/V2")
        .arg(format!("/DAPP_VERSION={version}"))
        .arg(format!("/DOUT_FILE={}", out_file.display()))
        .arg(format!("/DINSTALL_DIR={}", install_dir.display()))
        .arg(format!("/DAPP_EXE={}", app_path.display()))
        .arg(format!("/DSHARED_PAYLOAD={}", payload_path.display()))
        .arg(&script_path)
        .output()
        .expect("failed to execute makensis.exe");
    assert!(
        output.status.success(),
        "makensis failed for {version}:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

pub fn run_nsis_silent(installer: &Path) {
    let status = Command::new(installer)
        .arg("/S")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .expect("failed to execute NSIS installer");
    assert!(
        status.success(),
        "NSIS installer {} exited with {status}",
        installer.display()
    );
}

pub fn installed_app_version(exe: &Path) -> String {
    let bytes = fs::read(exe).expect("read installed App.exe");
    let pos = bytes
        .windows(VERSION_MARKER.len())
        .rposition(|window| window == VERSION_MARKER)
        .expect("installed App.exe missing version marker");
    std::str::from_utf8(&bytes[pos + VERSION_MARKER.len()..])
        .expect("utf8 version")
        .trim()
        .to_owned()
}

#[derive(Serialize, Deserialize)]
pub enum ChildAction {
    Normal,
    TamperStaged,
    ManualInstallBeforeQuit(PathBuf),
    RecordGuard {
        pid_file: PathBuf,
        waiting_file: PathBuf,
    },
}

#[derive(Serialize, Deserialize)]
pub struct ChildConfig {
    pub current_version: String,
    pub exe: PathBuf,
    pub updates_dir: PathBuf,
    pub dist_dir: PathBuf,
    pub public_pem: String,
    pub relaunch: bool,
    pub relaunch_args: Vec<String>,
    pub ready_file: PathBuf,
    pub go_quit_file: PathBuf,
    pub report_file: PathBuf,
    pub action: ChildAction,
}

#[derive(Serialize, Deserialize)]
pub struct ChildReport {
    pub status_after_check: String,
    pub status_after_quit: String,
    pub range_bytes_fetched: u64,
}

pub fn spawn_child(config_path: &Path) -> Child {
    Command::new(env::current_exe().unwrap())
        .args(CHILD_ARGS)
        .env(CHILD_CONFIG_ENV, config_path)
        .stdin(Stdio::null())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("failed to spawn fixture child")
}

fn find_staged_exe(updates_dir: &Path) -> PathBuf {
    for slot in ["staged", "replacement"] {
        let dir = updates_dir.join(slot);
        if let Ok(entries) = fs::read_dir(&dir) {
            for entry in entries.filter_map(Result::ok) {
                let path = entry.path();
                if path.extension().is_some_and(|e| e == "exe") {
                    return path;
                }
            }
        }
    }
    panic!("staged .exe not found under {}", updates_dir.display());
}

/// Spawns the real handoff guard, records its PID, and signals when it enters the PID wait loop.
struct RecordingGuardLauncher {
    pid_file: PathBuf,
    waiting_file: PathBuf,
}

fn prepend_wait_loop_probe(args: &[OsString], waiting_file: &Path) -> Vec<OsString> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let mut patched = args.to_vec();
    let idx = patched
        .iter()
        .position(|a| a == "-EncodedCommand")
        .expect("missing -EncodedCommand")
        + 1;
    let raw = STANDARD
        .decode(patched[idx].to_str().expect("utf8 encoded command"))
        .expect("valid base64");
    let units: Vec<u16> = raw
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&pair| u16::from_le_bytes(pair))
        .collect();
    let script = String::from_utf16(&units).expect("valid utf16");
    let escaped = waiting_file.display().to_string().replace('\'', "''");
    let probe = format!(
        "$script:__waitingSignaled = $false\n\
         function Get-Process {{\n\
             if (-not $script:__waitingSignaled) {{\n\
                 $script:__waitingSignaled = $true\n\
                 [IO.File]::WriteAllText('{escaped}', 'waiting')\n\
             }}\n\
             Microsoft.PowerShell.Management\\Get-Process @args\n\
         }}\n\
         {script}"
    );
    let mut encoded = Vec::with_capacity(probe.len() * 2);
    for unit in probe.encode_utf16() {
        encoded.extend_from_slice(&unit.to_le_bytes());
    }
    patched[idx] = OsString::from(STANDARD.encode(encoded));
    patched
}

impl Launcher for RecordingGuardLauncher {
    fn start(&self, program: &Path, args: &[OsString], stdin: Option<fs::File>) -> io::Result<()> {
        use std::os::windows::process::CommandExt;
        use windows::Win32::System::Threading::{CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW};
        let patched = prepend_wait_loop_probe(args, &self.waiting_file);
        let mut command = Command::new(program);
        command
            .args(&patched)
            .stdin(stdin.map_or_else(Stdio::null, Stdio::from))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags((CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP).0);
        let child = command.spawn()?;
        fs::write(&self.pid_file, child.id().to_string())?;
        Ok(())
    }

    fn start_elevated(&self, program: &Path, args: &[OsString]) -> io::Result<()> {
        SystemLauncher.start_elevated(program, args)
    }
}

/// Holds a Windows process handle opened before the process exits so its exit code can be awaited.
pub struct ProcessWaiter(windows::Win32::Foundation::HANDLE);

impl ProcessWaiter {
    pub fn open(pid: u32) -> Self {
        use windows::Win32::System::Threading::{
            OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
        };
        // SAFETY: `OpenProcess` returns an owned handle or an error; checked immediately.
        let handle = unsafe {
            OpenProcess(
                PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION,
                false,
                pid,
            )
        }
        .expect("failed to open guard process handle");
        Self(handle)
    }

    pub fn assert_running(&self) {
        use windows::Win32::{Foundation::WAIT_TIMEOUT, System::Threading::WaitForSingleObject};
        // SAFETY: `self.0` is a valid process handle owned by `self` until `Drop`.
        let status = unsafe { WaitForSingleObject(self.0, 0) };
        assert_eq!(
            status, WAIT_TIMEOUT,
            "handoff guard exited before manual install ran"
        );
    }

    pub fn wait_exit_code(self) -> u32 {
        use windows::Win32::{
            Foundation::WAIT_OBJECT_0,
            System::Threading::{GetExitCodeProcess, WaitForSingleObject},
        };
        let timeout_ms = u32::try_from(TIMEOUT.as_millis()).unwrap();
        // SAFETY: `self.0` is a valid process handle owned by `self` until `Drop`.
        let waited = unsafe { WaitForSingleObject(self.0, timeout_ms) };
        assert_eq!(waited, WAIT_OBJECT_0, "timed out waiting for guard process");
        let mut code = 0u32;
        // SAFETY: `self.0` is valid and `code` is a valid out-pointer.
        unsafe { GetExitCodeProcess(self.0, &mut code) }.expect("GetExitCodeProcess failed");
        code
    }
}

impl Drop for ProcessWaiter {
    fn drop(&mut self) {
        // SAFETY: `self.0` is an owned handle from `OpenProcess`.
        let _ = unsafe { windows::Win32::Foundation::CloseHandle(self.0) };
    }
}

pub fn run_child(config_path: &Path) {
    let cfg: ChildConfig = serde_json::from_slice(&fs::read(config_path).unwrap()).unwrap();
    let transport = Arc::new(LocalReleaseTransport::from_dist(&cfg.dist_dir));
    let relaunch = cfg.relaunch;
    let launcher: Arc<dyn Launcher> = match &cfg.action {
        ChildAction::RecordGuard {
            pid_file,
            waiting_file,
        } => Arc::new(RecordingGuardLauncher {
            pid_file: pid_file.clone(),
            waiting_file: waiting_file.clone(),
        }),
        _ => Arc::new(SystemLauncher),
    };
    let updater = Updater::new(UpdaterOptions {
        app_name: APP_NAME.into(),
        version: cfg.current_version.clone(),
        packaged: true,
        repo: REPO.into(),
        public_key: cfg.public_pem.clone(),
        signature_context: CONTEXT.into(),
        dir: cfg.updates_dir.clone(),
        channel: Box::new(|| UpdateChannel::Stable),
        auto_download: Box::new(|| true),
        install_on_quit: Box::new(move || !relaunch),
        relaunch_args: cfg.relaunch_args.iter().map(OsString::from).collect(),
        quit: Box::new(|| {}),
        transport: transport.clone(),
        launcher,
        host: Host {
            platform: Some(UpdatePlatform::Win32),
            arch: ARCH.into(),
            exe: cfg.exe.clone(),
            appimage: None,
        },
    });
    updater.check();
    let status_after_check = format!("{:?}", updater.status());
    assert!(
        matches!(updater.status(), UpdateStatus::Ready { .. }),
        "expected Ready, got {status_after_check}"
    );
    match &cfg.action {
        ChildAction::Normal | ChildAction::RecordGuard { .. } => {}
        ChildAction::TamperStaged => {
            fs::write(
                find_staged_exe(&cfg.updates_dir),
                b"tampered-nsis-installer",
            )
            .unwrap();
        }
        ChildAction::ManualInstallBeforeQuit(installer) => {
            run_nsis_silent(installer);
        }
    }
    if cfg.relaunch {
        updater.install_on_quit(true);
    }
    updater.handle_quit();
    let status_after_quit = format!("{:?}", updater.status());
    let report = ChildReport {
        status_after_check,
        status_after_quit,
        range_bytes_fetched: transport.range_bytes_fetched.load(Ordering::Relaxed),
    };
    fs::write(&cfg.report_file, serde_json::to_vec(&report).unwrap()).unwrap();
    fs::write(&cfg.ready_file, "ready").unwrap();
    let deadline = Instant::now() + TIMEOUT;
    while !cfg.go_quit_file.exists() {
        assert!(Instant::now() < deadline, "timed out waiting for go_quit");
        sleep(POLL);
    }
}

pub fn wait_for_ready(child: &mut Child, ready_file: &Path) {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        if fs::read_to_string(ready_file).is_ok_and(|s| !s.is_empty()) {
            return;
        }
        if let Some(status) = child.try_wait().unwrap() {
            panic!("fixture child exited early before ready ({status})");
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for {ready_file:?}"
        );
        sleep(POLL);
    }
}

pub fn wait_for_file(path: &Path) -> String {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        if let Ok(text) = fs::read_to_string(path)
            && !text.is_empty()
        {
            return text;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {path:?}");
        sleep(POLL);
    }
}
