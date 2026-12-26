//! Windows handoff guard: waits for the quitting app to exit, rechecks the installed app,
//! `update-seed.bin`, and the staged installer, then starts the installer (with elevated retry).
use crate::{
    Result,
    error::bail,
    hash::base64,
    installed::{FileDigest, SeedState, WindowsInstall},
    launch::join_windows_args,
};
use serde::Serialize;
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

/// Replaced with the base64-encoded UTF-8 JSON payload.
const PAYLOAD_PLACEHOLDER: &str = "__PAYLOAD__";

/// PowerShell 5.1 handoff script. Base64-encoded UTF-16LE avoids shell quoting and ExecutionPolicy.
pub(crate) const WINDOWS_GUARD_SCRIPT: &str = r#"$ErrorActionPreference = 'Stop'
$cfg = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('__PAYLOAD__')) | ConvertFrom-Json
$ELEVATION_REQUIRED = 740
$POLL_MS = 200

if (-not (Get-Command Open-ReadLocked -ErrorAction SilentlyContinue)) {
    function Open-ReadLocked([string]$Path, [bool]$AllowDelete) {
        $item = [IO.FileInfo]::new($Path)
        if (-not $item.Exists) {
            if ([IO.Directory]::Exists($Path)) { return 'other' }
            return $null
        }
        if (($item.Attributes -band [IO.FileAttributes]::Directory) -ne 0) { return 'other' }
        if (($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) { return 'other' }
        $share = if ($AllowDelete) { [IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete } else { [IO.FileShare]::Read }
        return [IO.File]::Open($Path, [IO.FileMode]::Open, [IO.FileAccess]::Read, $share)
    }
}

if (-not (Get-Command Get-StreamDigest -ErrorAction SilentlyContinue)) {
    function Get-StreamDigest([IO.FileStream]$Stream) {
        $sha = [Security.Cryptography.SHA512]::Create()
        try {
            $hash = [Convert]::ToBase64String($sha.ComputeHash($Stream))
            return @{ size = $Stream.Length; sha512 = $hash }
        } finally { $sha.Dispose() }
    }
}

function Test-Unchanged([bool]$WhileRunning) {
    $stagedStream = $null
    $exeStream = $null
    $seedStream = $null
    try {
        # Hold staged, exe and seed read-locked together throughout post-exit verification.
        $stagedStream = Open-ReadLocked $cfg.staged $WhileRunning
        if ($null -eq $stagedStream -or $stagedStream -eq 'other') { return $false }
        $staged = Get-StreamDigest $stagedStream
        if ($staged.size -ne $cfg.staged_size -or $staged.sha512 -ne $cfg.staged_sha512) { return $false }

        $exeStream = Open-ReadLocked $cfg.exe $WhileRunning
        if ($null -eq $exeStream -or $exeStream -eq 'other') { return $false }
        $exe = Get-StreamDigest $exeStream
        if ($exe.size -ne $cfg.exe_size -or $exe.sha512 -ne $cfg.exe_sha512) { return $false }

        $seedStream = Open-ReadLocked $cfg.seed $WhileRunning
        if ($cfg.seed_kind -eq 'missing') {
            if ($null -ne $seedStream) { return $false }
        } elseif ($cfg.seed_kind -eq 'other') {
            if ($seedStream -ne 'other') { return $false }
        } else {
            if ($null -eq $seedStream -or $seedStream -eq 'other') { return $false }
            $seed = Get-StreamDigest $seedStream
            if ($seed.size -ne $cfg.seed_size -or $seed.sha512 -ne $cfg.seed_sha512) { return $false }
        }
        return $true
    } catch {
        return $false
    } finally {
        if ($seedStream -is [IO.FileStream]) { $seedStream.Dispose() }
        if ($exeStream -is [IO.FileStream]) { $exeStream.Dispose() }
        if ($stagedStream -is [IO.FileStream]) { $stagedStream.Dispose() }
    }
}

function Get-Win32Code($ErrorRecord) {
    $ex = $ErrorRecord.Exception
    while ($null -ne $ex) {
        if ($ex -is [ComponentModel.Win32Exception]) { return $ex.NativeErrorCode }
        $ex = $ex.InnerException
    }
    return $null
}

if (-not (Get-Command Start-Installer -ErrorAction SilentlyContinue)) {
    function Start-Installer([bool]$Elevated) {
        $psi = [Diagnostics.ProcessStartInfo]::new()
        $psi.FileName = $cfg.staged
        $psi.Arguments = $cfg.installer_args
        $psi.UseShellExecute = $Elevated
        if ($Elevated) {
            $psi.Verb = 'runas'
            $psi.WindowStyle = [Diagnostics.ProcessWindowStyle]::Normal
        } else {
            $psi.CreateNoWindow = $true
        }
        [void][Diagnostics.Process]::Start($psi)
    }
}

if (-not (Test-Unchanged $true)) { exit 1 }

while ($cfg.pid -gt 0 -and (Get-Process -Id $cfg.pid -ErrorAction SilentlyContinue)) {
    Start-Sleep -Milliseconds $POLL_MS
}

if (-not (Test-Unchanged $false)) { exit 1 }

try {
    Start-Installer $false
} catch {
    $code = Get-Win32Code $_
    if ($code -ne $ELEVATION_REQUIRED) {
        if ($null -ne $code) { exit $code }
        exit 1
    }
    if (-not (Test-Unchanged $false)) { exit 1 }
    try {
        Start-Installer $true
    } catch {
        $elevatedCode = Get-Win32Code $_
        if ($null -ne $elevatedCode) { exit $elevatedCode }
        exit 1
    }
}
"#;

#[derive(Serialize)]
struct GuardPayload<'a> {
    pid: u32,
    exe: &'a str,
    exe_size: u64,
    exe_sha512: &'a str,
    seed: &'a str,
    seed_kind: &'a str,
    seed_size: u64,
    seed_sha512: &'a str,
    staged: &'a str,
    staged_size: u64,
    staged_sha512: &'a str,
    installer_args: String,
}

/// Absolute System32 PowerShell path on Windows, avoiding PATH hijacking in the install directory.
pub(crate) fn powershell_path() -> PathBuf {
    #[cfg(windows)]
    if let Some(root) = std::env::var_os("SystemRoot") {
        let path = PathBuf::from(root)
            .join("System32")
            .join("WindowsPowerShell")
            .join("v1.0")
            .join("powershell.exe");
        if path.is_file() {
            return path;
        }
    }
    PathBuf::from("powershell.exe")
}

fn utf8_path(path: &Path) -> Result<&str> {
    match path.to_str() {
        Some(text) => Ok(text),
        None => bail!("path contains invalid UTF-8: {}", path.display()),
    }
}

fn format_installer_args(args: &[OsString]) -> Result<String> {
    let mut wide = Vec::with_capacity(args.len());
    for arg in args {
        let Some(text) = arg.to_str() else {
            bail!("installer argument contains invalid UTF-8");
        };
        wide.push(text.encode_utf16().collect());
    }
    let joined = join_windows_args(&wide);
    String::from_utf16(&joined).map_err(|_| crate::Error::new("invalid UTF-16 installer arguments"))
}

pub(crate) fn encode_powershell_command(script: &str) -> String {
    let mut bytes = Vec::with_capacity(script.len() * 2);
    for unit in script.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    base64(bytes)
}

pub(crate) fn render_guard_script(
    pid: u32,
    installed: &WindowsInstall,
    staged: &Path,
    staged_digest: &FileDigest,
    installer_args: &[OsString],
) -> Result<String> {
    let (seed_kind, seed_size, seed_sha512) = match installed.seed_state() {
        SeedState::Missing => ("missing", 0, ""),
        SeedState::Other => ("other", 0, ""),
        SeedState::File(digest) => ("file", digest.size, digest.sha512.as_str()),
    };
    let payload = GuardPayload {
        pid,
        exe: utf8_path(&installed.exe)?,
        exe_size: installed.exe_digest().size,
        exe_sha512: &installed.exe_digest().sha512,
        seed: utf8_path(&installed.seed)?,
        seed_kind,
        seed_size,
        seed_sha512,
        staged: utf8_path(staged)?,
        staged_size: staged_digest.size,
        staged_sha512: &staged_digest.sha512,
        installer_args: format_installer_args(installer_args)?,
    };
    let json = serde_json::to_vec(&payload)
        .map_err(|error| crate::Error::new(format!("failed to encode guard payload: {error}")))?;
    let encoded_payload = base64(json);
    Ok(WINDOWS_GUARD_SCRIPT.replace(PAYLOAD_PLACEHOLDER, &encoded_payload))
}

/// Builds the `powershell.exe` arguments for the detached Windows handoff guard.
pub(crate) fn guard_args(
    pid: u32,
    installed: &WindowsInstall,
    staged: &Path,
    staged_digest: &FileDigest,
    installer_args: &[OsString],
) -> Result<Vec<OsString>> {
    let script = render_guard_script(pid, installed, staged, staged_digest, installer_args)?;
    let encoded = encode_powershell_command(&script);
    Ok([
        "-NoProfile",
        "-NonInteractive",
        "-WindowStyle",
        "Hidden",
        "-EncodedCommand",
        &encoded,
    ]
    .into_iter()
    .map(OsString::from)
    .collect())
}

#[cfg(test)]
pub(crate) fn decode_guard_payload(args: &[OsString]) -> serde_json::Value {
    use crate::hash::decode_base64;
    let encoded_index = args
        .iter()
        .position(|arg| arg == "-EncodedCommand")
        .expect("missing -EncodedCommand")
        + 1;
    let encoded = args[encoded_index].to_str().expect("utf8 encoded command");
    let raw = decode_base64(encoded).expect("valid utf16 base64");
    let units: Vec<u16> = raw
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&pair| u16::from_le_bytes(pair))
        .collect();
    let script = String::from_utf16(&units).expect("valid utf16 script");
    let marker = "FromBase64String('";
    let start = script.find(marker).expect("payload marker") + marker.len();
    let end = start + script[start..].find('\'').expect("payload end");
    let json = decode_base64(&script[start..end]).expect("valid payload base64");
    serde_json::from_slice(&json).expect("valid payload json")
}

#[cfg(all(test, windows))]
#[path = "windows_guard_tests.rs"]
mod tests;
