use crate::platform;
use base64::Engine;
use std::{path::PathBuf, process::Command};

fn task_name() -> Result<String, String> {
    let out = platform::quiet(
        Command::new(platform::system_tool("whoami.exe")).args(["/user", "/fo", "csv", "/nh"]),
    )
    .output()
    .map_err(|_| "Не удалось определить пользователя")?;
    let out = String::from_utf8_lossy(&out.stdout);
    let sid = out
        .split('"')
        .find(|v| v.starts_with("S-1-"))
        .ok_or("Не найден SID пользователя")?;
    Ok(format!("AQQUMA VPN - {sid}"))
}
fn secured_install() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let Some(dir) = exe.parent() else {
        return false;
    };
    ["ProgramW6432", "ProgramFiles"]
        .iter()
        .filter_map(std::env::var_os)
        .map(PathBuf::from)
        .any(|p| dir == p.join("AQQUMA VPN"))
}
fn powershell(script: &str) -> Result<(), String> {
    let encoded = base64::engine::general_purpose::STANDARD.encode(
        script
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>(),
    );
    let out = platform::quiet(
        Command::new(platform::system_tool(
            "WindowsPowerShell/v1.0/powershell.exe",
        ))
        .args(["-NoProfile", "-NonInteractive", "-EncodedCommand", &encoded]),
    )
    .output()
    .map_err(|_| "Не удалось вызвать планировщик Windows")?;
    if out.status.success() {
        Ok(())
    } else {
        Err("Windows не разрешила настроить запуск с повышенными правами".into())
    }
}
pub fn register() -> Result<(), String> {
    if !platform::is_admin() {
        return Err("Для настройки запуска нужен один запрос администратора".into());
    }
    if !secured_install() {
        return Err("Для запуска без повторных UAC установите AQQUMA VPN в Program Files официальным установщиком".into());
    }
    let exe = std::env::current_exe()
        .map_err(|_| "Не найден EXE")?
        .to_string_lossy()
        .replace('\'', "''");
    let name = task_name()?;
    powershell(&format!(
        r#"$ErrorActionPreference='Stop'
$current=[Security.Principal.WindowsIdentity]::GetCurrent()
$action=New-ScheduledTaskAction -Execute '{exe}' -Argument '--scheduled'
$principal=New-ScheduledTaskPrincipal -UserId $current.Name -LogonType Interactive -RunLevel Highest
$settings=New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero) -MultipleInstances Parallel
$task=New-ScheduledTask -Action $action -Principal $principal -Settings $settings -Description 'AQQUMA VPN: approved administrator launch for this Windows user.'
Register-ScheduledTask -TaskName '{name}' -InputObject $task -Force | Out-Null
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
"#
    ))?;
    let prefs_dir = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_default()
        .join("com.aqquma.vpn");
    if crate::storage::load_preferences(&prefs_dir).autostart {
        configure_autostart(true)?;
    }
    Ok(())
}
pub fn unregister() -> Result<(), String> {
    let name = task_name()?;
    powershell(&format!("$ErrorActionPreference='Stop';Unregister-ScheduledTask -TaskName '{name}' -Confirm:$false -ErrorAction SilentlyContinue"))
}
pub fn configure_autostart(enabled: bool) -> Result<(), String> {
    let name = task_name()?;
    let enabled = if enabled { "$true" } else { "$false" };
    powershell(&format!(
        r#"$ErrorActionPreference='Stop'
$task=Get-ScheduledTask -TaskName '{name}'
$user=[Security.Principal.WindowsIdentity]::GetCurrent().Name
if({enabled}){{$trigger=New-ScheduledTaskTrigger -AtLogOn -User $user;Set-ScheduledTask -TaskName '{name}' -Trigger $trigger | Out-Null}}
else{{$task.Triggers=@();$task | Set-ScheduledTask | Out-Null}}
"#
    ))
}
pub fn task_available() -> bool {
    let Ok(name) = task_name() else { return false };
    platform::quiet(
        Command::new(platform::system_tool("schtasks.exe")).args(["/Query", "/TN", &name]),
    )
    .output()
    .is_ok_and(|o| o.status.success())
}
pub fn entry() -> bool {
    let args = std::env::args().collect::<Vec<_>>();
    if args.iter().any(|a| a == "--register-admin-task") {
        let result = register();
        if let Err(e) = result {
            eprintln!("{e}");
            std::process::exit(2)
        }
        return true;
    }
    if args.iter().any(|a| a == "--remove-admin-task") {
        let _ = unregister();
        return true;
    }
    if cfg!(debug_assertions)
        || args
            .iter()
            .any(|a| a == "--preview" || a == "--watchdog" || a == "--diagnose-core")
        || platform::is_admin()
    {
        return false;
    }
    if secured_install() {
        if let Ok(name) = task_name() {
            if platform::quiet(
                Command::new(platform::system_tool("schtasks.exe")).args(["/Run", "/TN", &name]),
            )
            .output()
            .is_ok_and(|o| o.status.success())
            {
                return true;
            }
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
