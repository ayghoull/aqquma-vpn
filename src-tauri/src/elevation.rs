use crate::platform;
use base64::Engine;
use std::{path::PathBuf, process::Command};

const BACKGROUND: &str = "--background";

fn user_sid() -> Result<String, String> {
    let output = platform::quiet(
        Command::new(platform::system_tool("whoami.exe")).args(["/user", "/fo", "csv", "/nh"]),
    )
    .output()
    .map_err(|_| "Не удалось определить пользователя")?;
    let output = String::from_utf8_lossy(&output.stdout);
    output
        .split('"')
        .find(|value| {
            value.starts_with("S-1-") && value[2..].bytes().all(|c| c.is_ascii_digit() || c == b'-')
        })
        .map(str::to_owned)
        .ok_or_else(|| "Не найден SID пользователя".into())
}

#[cfg(windows)]
fn windows_folder(folder: u32, kind: i32) -> Option<PathBuf> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt, ptr::null_mut};
    use windows_sys::Win32::UI::Shell::SHGetFolderPathW;
    let mut buffer = [0u16; 260];
    let result = unsafe {
        SHGetFolderPathW(
            null_mut(),
            folder as i32,
            null_mut(),
            kind as u32,
            buffer.as_mut_ptr(),
        )
    };
    if result < 0 {
        return None;
    }
    let length = buffer.iter().position(|&character| character == 0)?;
    (length != 0).then(|| PathBuf::from(OsString::from_wide(&buffer[..length])))
}

fn trusted_executable() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use windows_sys::Win32::UI::Shell::{CSIDL_PROGRAM_FILES, SHGFP_TYPE_DEFAULT};
        let directory = windows_folder(CSIDL_PROGRAM_FILES, SHGFP_TYPE_DEFAULT)?.join("AQQUMA VPN");
        let executable = directory.join("aqquma-vpn.exe");
        // A reparse point could redirect an approved path to a user-writable location.
        const REPARSE_POINT: u32 = 0x400;
        for path in [&directory, &executable] {
            if path.symlink_metadata().ok()?.file_attributes() & REPARSE_POINT != 0 {
                return None;
            }
        }
        if std::env::current_exe().ok()?.canonicalize().ok()? == executable.canonicalize().ok()? {
            return Some(executable);
        }
    }
    None
}

fn powershell(script: &str) -> Result<(), String> {
    let encoded = base64::engine::general_purpose::STANDARD.encode(
        format!("$ErrorActionPreference='Stop'\n{script}")
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>(),
    );
    let output = platform::quiet(
        Command::new(platform::system_tool(
            "WindowsPowerShell/v1.0/powershell.exe",
        ))
        .args(["-NoProfile", "-NonInteractive", "-EncodedCommand", &encoded]),
    )
    .output()
    .map_err(|_| "Не удалось настроить запуск Windows")?;
    if output.status.success() {
        Ok(())
    } else {
        Err("Windows не разрешила настроить запуск AQQUMA VPN".into())
    }
}

#[derive(Clone, Copy)]
enum TaskKind {
    Interactive,
    Logon,
}

impl TaskKind {
    fn name(self, sid: &str) -> String {
        match self {
            Self::Interactive => format!("AQQUMA VPN - {sid}"),
            Self::Logon => format!("AQQUMA VPN Logon - {sid}"),
        }
    }

    fn definition(self, executable: &str) -> String {
        let (arguments, policy, trigger, description) = match self {
            Self::Interactive => (
                "--scheduled",
                "Parallel",
                "",
                "AQQUMA VPN: approved administrator launch on demand.",
            ),
            Self::Logon => (
                BACKGROUND,
                "IgnoreNew",
                "-Trigger $logon",
                "AQQUMA VPN: tray startup when this user signs in.",
            ),
        };
        format!(
            r#"$current=[Security.Principal.WindowsIdentity]::GetCurrent()
$sid=$current.User.Value
$logon=$null
if ('{arguments}' -eq '{BACKGROUND}') {{
  $logon=New-ScheduledTaskTrigger -AtLogOn -User $sid
  $logon.Delay='PT5S'
}}
$action=New-ScheduledTaskAction -Execute '{executable}' -Argument '{arguments}' -WorkingDirectory ([IO.Path]::GetDirectoryName('{executable}'))
$principal=New-ScheduledTaskPrincipal -UserId $sid -LogonType Interactive -RunLevel Highest
$settings=New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero) -MultipleInstances {policy}
$task=New-ScheduledTask -Action $action -Principal $principal -Settings $settings {trigger} -Description '{description}'
"#,
        )
    }

    fn register(self, sid: &str, executable: &str) -> String {
        let definition = self.definition(executable);
        let name = self.name(sid);
        format!(
            "{definition}Register-ScheduledTask -TaskPath '\\' -TaskName '{name}' -InputObject $task -Force | Out-Null\n"
        )
    }

    fn remove(self, sid: &str) -> String {
        let name = self.name(sid);
        format!(
            r#"if (Get-ScheduledTask -TaskPath '\' -TaskName '{name}' -ErrorAction SilentlyContinue) {{
  Unregister-ScheduledTask -TaskPath '\' -TaskName '{name}' -Confirm:$false
}}
"#,
        )
    }
}

fn remove_run_entries(admin: bool) -> String {
    let roots = if admin { "'HKCU:', 'HKLM:'" } else { "'HKCU:'" };
    format!(
        r#"foreach ($root in @({roots})) {{
  $key=Join-Path $root 'Software\Microsoft\Windows\CurrentVersion\Run'
  if (Get-ItemProperty -LiteralPath $key -Name 'AQQUMA VPN' -ErrorAction SilentlyContinue) {{
    Remove-ItemProperty -LiteralPath $key -Name 'AQQUMA VPN'
  }}
}}
"#,
    )
}

fn register() -> Result<(), String> {
    if !platform::is_admin() {
        return Err("Для настройки запуска нужны права администратора".into());
    }
    let executable = trusted_executable()
        .ok_or("Установите AQQUMA VPN в Program Files официальным установщиком")?;
    let exe = executable.to_string_lossy().replace('\'', "''");
    let sid = user_sid()?;
    let interactive = TaskKind::Interactive.register(&sid, &exe);
    #[cfg(windows)]
    let start_at_logon = windows_folder(
        windows_sys::Win32::UI::Shell::CSIDL_LOCAL_APPDATA,
        windows_sys::Win32::UI::Shell::SHGFP_TYPE_CURRENT,
    )
    .map(|dir| crate::storage::load_preferences(&dir.join("com.aqquma.vpn")).autostart)
    .unwrap_or(false);
    #[cfg(not(windows))]
    let start_at_logon = false;
    let logon = if start_at_logon {
        TaskKind::Logon.register(&sid, &exe)
    } else {
        TaskKind::Logon.remove(&sid)
    };
    let cleanup = remove_run_entries(true);
    powershell(&format!(
        r#"{interactive}{logon}{cleanup}
$shell=New-Object -ComObject WScript.Shell
$links=@((Join-Path $env:APPDATA 'Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar'),[Environment]::GetFolderPath('StartMenu'),[Environment]::GetFolderPath('Desktop'))
foreach($root in $links){{
  Get-ChildItem -LiteralPath $root -Filter '*.lnk' -File -Recurse -ErrorAction SilentlyContinue | ForEach-Object {{
    $link=$shell.CreateShortcut($_.FullName)
    if(([IO.Path]::GetFileName($link.TargetPath) -in @('aqquma-vpn.exe','AQQUMA VPN.exe')) -and ($_.BaseName -match '(?i)aqquma')){{
      $link.TargetPath='{exe}';$link.IconLocation='{exe},0';$link.WorkingDirectory=[IO.Path]::GetDirectoryName('{exe}');$link.Save()
    }}
  }}
}}
& (Join-Path ([Environment]::SystemDirectory) 'ie4uinit.exe') -show
"#,
    ))
}

fn unregister() -> Result<(), String> {
    if !platform::is_admin() {
        return Err("Для удаления задач запуска нужны права администратора".into());
    }
    let exe = trusted_executable().ok_or("Не найден установленный AQQUMA VPN")?;
    let exe = exe.to_string_lossy().replace('\'', "''");
    let cleanup = remove_run_entries(true);
    powershell(&format!(
        r#"Get-ScheduledTask -TaskPath '\' | Where-Object {{
  $_.TaskName -match '^AQQUMA VPN( Logon)? - S-1-[0-9-]+$' -and $_.Actions.Execute -eq '{exe}'
}} | Unregister-ScheduledTask -Confirm:$false
{cleanup}"#,
    ))
}

pub fn configure_autostart(enabled: bool) -> Result<(), String> {
    let admin = platform::is_admin();
    let cleanup = remove_run_entries(admin);
    if let Some(executable) = trusted_executable() {
        if admin {
            let sid = user_sid()?;
            let exe = executable.to_string_lossy().replace('\'', "''");
            let task = if enabled {
                TaskKind::Logon.register(&sid, &exe)
            } else {
                TaskKind::Logon.remove(&sid)
            };
            return powershell(&format!("{task}{cleanup}"));
        }
    }
    if !enabled {
        return powershell(&cleanup);
    }
    // Portable builds can start as the signed-in user, without a highest-privilege task.
    let exe = std::env::current_exe().map_err(|_| "Не найден исполняемый файл")?;
    let exe = exe.to_string_lossy().replace('\'', "''");
    powershell(&format!(
        r#"$key='HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
if (-not (Test-Path -LiteralPath $key)) {{ New-Item -Path $key -Force | Out-Null }}
Set-ItemProperty -LiteralPath $key -Name 'AQQUMA VPN' -Value '"{exe}" {BACKGROUND}'
$approved='HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run'
if (Test-Path -LiteralPath $approved) {{
  Set-ItemProperty -LiteralPath $approved -Name 'AQQUMA VPN' -Type Binary -Value ([byte[]](2,0,0,0,0,0,0,0,0,0,0,0))
}}
"#,
    ))
}

pub fn repair_autostart() -> Result<(), String> {
    let Some(executable) = trusted_executable().filter(|_| platform::is_admin()) else {
        return Ok(());
    };
    let sid = user_sid()?;
    let exe = executable.to_string_lossy().replace('\'', "''");
    let kind = TaskKind::Logon;
    let name = kind.name(&sid);
    let register = kind.register(&sid, &exe);
    powershell(&format!(
        r#"$entry=Get-ScheduledTask -TaskPath '\' -TaskName '{name}' -ErrorAction SilentlyContinue
if (!$entry -or !$entry.Settings.Enabled -or $entry.Actions.Count -ne 1 -or
    $entry.Actions[0].Execute -ne '{exe}' -or $entry.Actions[0].Arguments -ne '{BACKGROUND}' -or
    $entry.Triggers.Count -ne 1 -or !$entry.Triggers[0].Enabled -or
    $entry.Triggers[0].CimClass.CimClassName -ne 'MSFT_TaskLogonTrigger' -or
    $entry.Triggers[0].Delay -ne 'PT5S' -or $entry.Triggers[0].UserId -ne '{sid}' -or
    $entry.Principal.RunLevel -ne 1 -or $entry.Principal.LogonType -ne 3) {{
  {register}
}}
"#,
    ))
}

pub fn task_available() -> bool {
    if trusted_executable().is_none() {
        return false;
    }
    let Ok(sid) = user_sid() else { return false };
    manage_interactive_task("/Query", &sid)
}

fn manage_interactive_task(action: &str, sid: &str) -> bool {
    let name = format!("\\{}", TaskKind::Interactive.name(sid));
    platform::quiet(
        Command::new(platform::system_tool("schtasks.exe")).args([action, "/TN", &name]),
    )
    .output()
    .is_ok_and(|output| output.status.success())
}

pub fn is_background(args: &[String]) -> bool {
    args.iter().any(|arg| arg == BACKGROUND)
}

pub fn entry(args: &[String]) -> bool {
    if args.iter().any(|arg| arg == "--preview") {
        return false;
    }
    let management = match args.first().map(String::as_str) {
        Some("--register-admin-task") => Some(register()),
        Some("--remove-admin-task") => Some(unregister()),
        _ => None,
    };
    if let Some(result) = management {
        if let Err(error) = result {
            eprintln!("{error}");
            std::process::exit(2);
        }
        return true;
    }
    if cfg!(debug_assertions)
        || is_background(args)
        || args
            .iter()
            .any(|a| a == "--watchdog" || a == "--diagnose-core")
        || platform::is_admin()
    {
        return false;
    }
    if trusted_executable().is_none() {
        return false;
    }
    if let Ok(sid) = user_sid() {
        if manage_interactive_task("/Run", &sid) {
            return true;
        }
    }
    if let Err(error) = platform::elevate() {
        eprintln!("{error}")
    }
    true
}

pub fn set_process_identity(preview: bool) {
    #[cfg(windows)]
    {
        #[link(name = "shell32")]
        extern "system" {
            fn SetCurrentProcessExplicitAppUserModelID(id: *const u16) -> i32;
        }
        let id = if preview {
            "com.aqquma.vpn.preview"
        } else {
            "com.aqquma.vpn"
        };
        let id = id.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
        unsafe {
            SetCurrentProcessExplicitAppUserModelID(id.as_ptr());
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn windows_task_definitions_match_their_distinct_launch_modes() {
        let exe = r"C:\Program Files\AQQUMA VPN\aqquma-vpn.exe";
        assert_ne!(
            TaskKind::Interactive.name("S-1-5-21-1"),
            TaskKind::Logon.name("S-1-5-21-1"),
        );
        for (kind, args, is_logon) in [
            (TaskKind::Interactive, "--scheduled", false),
            (TaskKind::Logon, "--background", true),
        ] {
            assert_eq!(is_background(&[args.to_string()]), is_logon);
            let definition = kind.definition(exe);
            let logon_flag = if is_logon { "$true" } else { "$false" };
            // Build real Task Scheduler objects in memory without registering either task.
            let script = format!(
                r#"{definition}
if ($task.Principal.RunLevel -ne 1 -or $task.Principal.LogonType -ne 3) {{ throw 'principal' }}
if ($task.Actions[0].Execute -ne '{exe}' -or $task.Actions[0].Arguments -ne '{args}') {{ throw 'action' }}
if ([bool]$task.Triggers.Count -ne {logon_flag}) {{ throw 'trigger count' }}
if ({logon_flag} -and ($task.Triggers[0].CimClass.CimClassName -ne 'MSFT_TaskLogonTrigger' -or
    $task.Triggers[0].UserId -ne $sid -or $task.Triggers[0].Delay -ne 'PT5S')) {{ throw 'logon trigger' }}
"#,
            );
            assert!(
                powershell(&script).is_ok(),
                "Task definition failed for {args}"
            );
        }
    }

    #[test]
    fn windows_runner_accepts_the_logon_task() {
        if std::env::var("GITHUB_ACTIONS").as_deref() != Ok("true")
            || std::env::var("AQQUMA_TEST_LOGON_TASK").as_deref() != Ok("1")
        {
            return;
        }
        let exe = crate::platform::system_tool("cmd.exe");
        let exe = exe.to_string_lossy().replace('\'', "''");
        let definition = TaskKind::Logon.definition(&exe);
        let name = format!("AQQUMA-Logon-Test-{}", uuid::Uuid::new_v4());
        let script = format!(
            r#"{definition}
try {{
  Register-ScheduledTask -TaskPath '\' -TaskName '{name}' -InputObject $task | Out-Null
  $saved=Get-ScheduledTask -TaskPath '\' -TaskName '{name}'
  if (!$saved.Settings.Enabled -or $saved.Triggers.Count -ne 1 -or
      !$saved.Triggers[0].Enabled -or $saved.Triggers[0].Delay -ne 'PT5S' -or
      $saved.Actions[0].Arguments -ne '{BACKGROUND}') {{ throw 'registered logon task' }}
}} finally {{
  Unregister-ScheduledTask -TaskPath '\' -TaskName '{name}' -Confirm:$false -ErrorAction SilentlyContinue
}}
"#,
        );
        assert!(powershell(&script).is_ok(), "Cannot register logon task");
    }
}
