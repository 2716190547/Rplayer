use std::path::Path;

pub fn start(package: &Path, release_url: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    return start_windows(package, release_url);
    #[cfg(target_os = "macos")]
    return start_macos(package, release_url);
    #[cfg(target_os = "linux")]
    return start_linux(package, release_url);
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    Err("当前桌面平台暂不支持自动安装更新，请前往 GitHub Releases 手动更新".into())
}

fn write_helper(extension: &str, contents: &str) -> Result<std::path::PathBuf, String> {
    use std::io::Write;

    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|err| format!("无法生成安装任务文件名: {err}"))?
        .as_nanos();
    let path = std::env::temp_dir().join(format!(
        "rplayer-update-helper-{}-{nonce}.{extension}",
        std::process::id()
    ));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|err| format!("无法创建更新安装辅助程序: {err}"))?;
    file.write_all(contents.as_bytes())
        .map_err(|err| format!("无法写入更新安装辅助程序: {err}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700))
            .map_err(|err| format!("无法设置更新安装辅助程序权限: {err}"))?;
    }
    Ok(path)
}

#[cfg(target_os = "windows")]
fn start_windows(package: &Path, release_url: &str) -> Result<(), String> {
    use std::process::{Command, Stdio};

    let executable = std::env::current_exe().map_err(|err| format!("无法定位应用程序: {err}"))?;
    let install_dir = executable
        .parent()
        .and_then(Path::parent)
        .ok_or_else(|| "无法识别当前 Windows 安装目录".to_string())?;
    let script = r#"param([int]$ParentPid, [string]$Installer, [string]$InstallDirectory, [string]$Executable, [string]$ReleaseUrl)
$ErrorActionPreference = 'Stop'
$deadline = [DateTime]::UtcNow.AddMinutes(3)
while (Get-Process -Id $ParentPid -ErrorAction SilentlyContinue) {
  if ([DateTime]::UtcNow -ge $deadline) { exit 1 }
  Start-Sleep -Milliseconds 500
}
try {
  $arguments = '/S /D="' + $InstallDirectory + '"'
  $result = Start-Process -FilePath $Installer -ArgumentList $arguments -Wait -PassThru
  if ($result.ExitCode -ne 0) { throw 'Installer returned an error' }
  Start-Process -FilePath $Executable
  Start-Sleep -Seconds 2
  Remove-Item -LiteralPath $Installer -Force -ErrorAction SilentlyContinue
  Remove-Item -LiteralPath (Split-Path -Parent $Installer) -Force -ErrorAction SilentlyContinue
  Remove-Item -LiteralPath $PSCommandPath -Force -ErrorAction SilentlyContinue
} catch {
  if (Test-Path -LiteralPath $Executable) {
    Start-Process -FilePath $Executable -ErrorAction SilentlyContinue
  }
  Start-Process -FilePath $ReleaseUrl -ErrorAction SilentlyContinue
  exit 1
}
"#;
    let helper = write_helper("ps1", script)?;
    Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ])
        .arg(&helper)
        .arg(std::process::id().to_string())
        .arg(package)
        .arg(install_dir)
        .arg(executable)
        .arg(release_url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|err| format!("无法启动 Windows 更新安装器: {err}"))?;
    Ok(())
}

#[cfg(target_os = "macos")]
fn start_macos(package: &Path, release_url: &str) -> Result<(), String> {
    use std::process::{Command, Stdio};

    let executable = std::env::current_exe().map_err(|err| format!("无法定位应用程序: {err}"))?;
    let app = executable
        .ancestors()
        .find(|path| path.extension().is_some_and(|extension| extension == "app"))
        .ok_or_else(|| "无法识别当前 macOS 应用程序包".to_string())?;
    let replace_script = r#"#!/bin/sh
set -eu
app="$1"
archive="$2"
parent=$(dirname "$app")
work=$(mktemp -d "$parent/.rplayer-update.XXXXXX")
new="$parent/.Rplayer-update-new-$$.app"
backup="$parent/.Rplayer-update-backup-$$.app"
ditto -x -k "$archive" "$work"
candidate="$work/Rplayer.app"
if [ ! -d "$candidate" ]; then
  echo "更新包中未找到 Rplayer.app" >&2
  exit 1
fi
ditto "$candidate" "$new"
if [ -e "$app" ]; then mv "$app" "$backup"; fi
if mv "$new" "$app"; then
  rm -rf "$backup" "$work"
else
  [ ! -e "$backup" ] || mv "$backup" "$app"
  rm -rf "$new" "$work"
  exit 1
fi
"#;
    let wait_script = r#"#!/bin/sh
set -eu
parent_pid="$1"
app="$2"
archive="$3"
replace_script="$4"
release_url="$5"
attempt=0
while kill -0 "$parent_pid" 2>/dev/null; do
  if [ "$attempt" -ge 180 ]; then exit 1; fi
  attempt=$((attempt + 1))
  sleep 1
done
if [ -w "$(dirname "$app")" ]; then
  if ! /bin/sh "$replace_script" "$app" "$archive"; then
    /usr/bin/open -n "$app" 2>/dev/null || true
    /usr/bin/open "$release_url" 2>/dev/null || true
    exit 1
  fi
else
  if ! /usr/bin/osascript - "$replace_script" "$app" "$archive" <<'APPLESCRIPT'
on run argv
  set helperPath to item 1 of argv
  set appPath to item 2 of argv
  set archivePath to item 3 of argv
  do shell script "/bin/sh " & quoted form of helperPath & " " & quoted form of appPath & " " & quoted form of archivePath with administrator privileges
end run
APPLESCRIPT
  then
    /usr/bin/open -n "$app" 2>/dev/null || true
    /usr/bin/open "$release_url" 2>/dev/null || true
    exit 1
  fi
fi
/usr/bin/open -n "$app"
rm -f "$archive" "$replace_script" "$0"
rmdir "$(dirname "$archive")" 2>/dev/null || true
"#;
    let replace_helper = write_helper("sh", replace_script)?;
    let helper = write_helper("sh", wait_script)?;
    Command::new("/bin/sh")
        .arg(&helper)
        .arg(std::process::id().to_string())
        .arg(app)
        .arg(package)
        .arg(replace_helper)
        .arg(release_url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|err| format!("无法启动 macOS 更新安装器: {err}"))?;
    Ok(())
}

#[cfg(target_os = "linux")]
fn start_linux(package: &Path, release_url: &str) -> Result<(), String> {
    use std::process::{Command, Stdio};

    let executable = std::env::current_exe().map_err(|err| format!("无法定位应用程序: {err}"))?;
    let is_deb = package.to_string_lossy().ends_with(".deb");
    let script = if is_deb {
        r#"#!/bin/sh
set -u
parent_pid="$1"
archive="$2"
executable="$3"
release_url="$4"
attempt=0
while kill -0 "$parent_pid" 2>/dev/null; do
  if [ "$attempt" -ge 180 ]; then exit 1; fi
  attempt=$((attempt + 1))
  sleep 1
done
if pkexec /usr/bin/dpkg -i "$archive"; then
  nohup "$executable" >/dev/null 2>&1 &
  rm -f "$archive" "$0"
  rmdir "$(dirname "$archive")" 2>/dev/null || true
elif command -v xdg-open >/dev/null 2>&1; then
  xdg-open "$archive" >/dev/null 2>&1 &
  xdg-open "$release_url" >/dev/null 2>&1 &
  nohup "$executable" >/dev/null 2>&1 &
fi
"#
    } else {
        let install_root = executable
            .parent()
            .and_then(Path::parent)
            .ok_or_else(|| "无法识别当前 Linux 安装目录".to_string())?;
        if !install_root.join("Resources").is_dir() {
            return Err("无法识别当前 Linux 安装目录，请前往 GitHub Releases 手动更新".into());
        }
        ensure_directory_writable(install_root.parent().ok_or_else(|| {
            "无法识别当前 Linux 安装目录，请前往 GitHub Releases 手动更新".to_string()
        })?)?;
        r#"#!/bin/sh
set -eu
parent_pid="$1"
archive="$2"
install_root="$3"
release_url="$4"
attempt=0
while kill -0 "$parent_pid" 2>/dev/null; do
  if [ "$attempt" -ge 180 ]; then exit 1; fi
  attempt=$((attempt + 1))
  sleep 1
done
restarted=0
restart_old() {
  if [ "$restarted" -eq 0 ]; then
    xdg-open "$release_url" >/dev/null 2>&1 &
    if [ -x "$install_root/bin/splayer" ]; then
      nohup "$install_root/bin/splayer" >/dev/null 2>&1 &
    fi
  fi
}
trap restart_old EXIT
parent=$(dirname "$install_root")
work=$(mktemp -d "$parent/.rplayer-update.XXXXXX")
backup="$parent/.Rplayer-update-backup-$$"
tar -xzf "$archive" -C "$work"
if [ ! -x "$work/Rplayer/bin/splayer" ]; then
  rm -rf "$work"
  exit 1
fi
mv "$install_root" "$backup"
if mv "$work/Rplayer" "$install_root"; then
  rm -rf "$backup" "$work"
  nohup "$install_root/bin/splayer" >/dev/null 2>&1 &
  restarted=1
  rm -f "$archive" "$0"
  rmdir "$(dirname "$archive")" 2>/dev/null || true
else
  mv "$backup" "$install_root"
  rm -rf "$work"
  exit 1
fi
"#
    };
    let helper = write_helper("sh", script)?;
    let mut command = Command::new("/bin/sh");
    command
        .arg(&helper)
        .arg(std::process::id().to_string())
        .arg(package);
    if is_deb {
        command.arg(executable);
        command.arg(release_url);
    } else {
        let install_root = executable
            .parent()
            .and_then(Path::parent)
            .ok_or_else(|| "无法识别当前 Linux 安装目录".to_string())?;
        command.arg(install_root);
        command.arg(release_url);
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|err| format!("无法启动 Linux 更新安装器: {err}"))?;
    Ok(())
}

#[cfg(target_os = "linux")]
fn ensure_directory_writable(directory: &Path) -> Result<(), String> {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|err| format!("无法检查安装目录权限: {err}"))?
        .as_nanos();
    let probe = directory.join(format!(
        ".rplayer-update-write-test-{}-{nonce}",
        std::process::id()
    ));
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
        .map_err(|_| "当前安装目录不可写，请从 GitHub Releases 手动更新".to_string())?;
    std::fs::remove_file(probe).map_err(|err| format!("无法清理安装目录权限检查文件: {err}"))?;
    Ok(())
}
