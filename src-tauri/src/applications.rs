use crate::model::Application;
use base64::Engine;
use std::{path::Path, time::Duration};

pub fn validate_path(value: &str) -> Result<(), String> {
    let b = value.as_bytes();
    if value.len() > 32760
        || b.len() < 7
        || !b[0].is_ascii_alphabetic()
        || b[1] != b':'
        || !matches!(b[2], b'\\' | b'/')
        || !value.to_ascii_lowercase().ends_with(".exe")
        || value
            .chars()
            .any(|c| c.is_control() || matches!(c, '"' | '<' | '>' | '|' | '*' | '?'))
        || value.split(['\\', '/']).any(|part| part == "..")
    {
        return Err(
            "Укажите полный путь к EXE-файлу, например C:\\Programs\\Browser\\browser.exe".into(),
        );
    }
    Ok(())
}
pub fn normalize(mut apps: Vec<Application>) -> Vec<Application> {
    apps.retain(|a| validate_path(&a.path).is_ok() && a.name.len() <= 200);
    apps.sort_by_key(|a| a.name.to_lowercase());
    let mut seen = std::collections::HashSet::new();
    apps.retain(|a| seen.insert(a.path.to_lowercase()));
    apps.truncate(1024);
    apps
}
pub async fn list(source: &str) -> Result<Vec<Application>, String> {
    let script = match source {
        "running" => include_str!("../scripts/list-running.ps1"),
        "installed" => include_str!("../scripts/list-installed.ps1"),
        _ => return Err("Неизвестный источник приложений".into()),
    };
    let script = script.replace(
        "ConvertTo-Json -InputObject",
        &format!(
            "{}\nConvertTo-Json -InputObject",
            include_str!("../scripts/app-icons.ps1")
        ),
    );
    let payload = base64::engine::general_purpose::STANDARD.encode(
        script
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>(),
    );
    let mut command = tokio::process::Command::new(crate::platform::system_tool(
        "WindowsPowerShell/v1.0/powershell.exe",
    ));
    command
        .args(["-NoProfile", "-NonInteractive", "-EncodedCommand", &payload])
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x08000000);
    let out = tokio::time::timeout(Duration::from_secs(25), command.output())
        .await
        .map_err(|_| "Список приложений не загрузился за 25 секунд")?
        .map_err(|_| "Не удалось получить список приложений")?;
    if !out.status.success() {
        return Err("Windows не разрешила прочитать список приложений".into());
    }
    if out.stdout.len() > 4 * 1024 * 1024 {
        return Err("Список приложений слишком большой".into());
    }
    let apps: Vec<Application> = serde_json::from_slice(&out.stdout)
        .map_err(|_| "Не удалось прочитать ответ списка приложений")?;
    Ok(normalize(apps))
}
pub async fn pick() -> Result<Vec<Application>, String> {
    let files = rfd::AsyncFileDialog::new()
        .set_title("Выберите приложения AQQUMA VPN")
        .add_filter("Приложения Windows", &["exe"])
        .pick_files()
        .await;
    let apps = files
        .unwrap_or_default()
        .into_iter()
        .filter_map(|f| {
            let path = f.path().to_string_lossy().into_owned();
            if validate_path(&path).is_err() {
                return None;
            }
            let name = Path::new(&path).file_stem()?.to_string_lossy().into_owned();
            Some(Application {
                name,
                path,
                source: "path".into(),
                action: "proxy".into(),
                match_by_name: false,
                icon: None,
            })
        })
        .collect();
    Ok(normalize(apps))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn executable_paths_are_data() {
        assert!(validate_path("C:\\Program Files\\Example\\app.exe").is_ok());
        for p in [
            "app.exe",
            "https://example.com/app.exe",
            "C:\\x.exe\" -arg",
            "C:\\x\\..\\app.exe",
            "C:\\x.ps1",
            "C:\\*.exe",
        ] {
            assert!(validate_path(p).is_err(), "{p}")
        }
    }
}
