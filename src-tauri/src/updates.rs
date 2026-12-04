use crate::{
    model::{Preferences, Server},
    routing::{self, Catalog},
    AppState,
};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    io::{Cursor, Read},
    path::{Path, PathBuf},
    process::Stdio,
    sync::{OnceLock, RwLock},
    time::Duration,
};
use tauri::{Emitter, Manager, State};
use tauri_plugin_updater::UpdaterExt;

const MAX_ARCHIVE: usize = 200 * 1024 * 1024;
const MAX_BINARY: u64 = 256 * 1024 * 1024;
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Installed {
    version: String,
    sha256: String,
}
#[derive(Default)]
struct Registry {
    dir: PathBuf,
    installed: BTreeMap<String, Installed>,
}
static REGISTRY: OnceLock<RwLock<Registry>> = OnceLock::new();
fn registry() -> &'static RwLock<Registry> {
    REGISTRY.get_or_init(Default::default)
}
fn spec(kind: &str) -> Result<(&'static str, &'static str), String> {
    match kind {
        "sing-box" => Ok(("SagerNet/sing-box", "1.14.6")),
        "xray" => Ok(("XTLS/Xray-core", "26.11.9")),
        _ => Err("Неизвестное ядро".into()),
    }
}
fn version(v: &str) -> Result<semver::Version, String> {
    semver::Version::parse(v.trim_start_matches('v'))
        .map_err(|_| "Неизвестный формат версии".into())
}
fn binary_path(dir: &Path, kind: &str, v: &str) -> PathBuf {
    dir.join("cores")
        .join(kind)
        .join(v)
        .join(format!("{kind}.exe"))
}
fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn valid_hash(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit())
}
pub fn init(dir: &Path) {
    let installed: BTreeMap<String, Installed> = std::fs::read(dir.join("cores.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let installed = installed
        .into_iter()
        .filter(|(kind, entry)| {
            let Ok((_, bundled)) = spec(kind) else {
                return false;
            };
            if !valid_hash(&entry.sha256)
                || version(&entry.version).is_err()
                || entry.version.contains(['/', '\\'])
            {
                return false;
            }
            if version(&entry.version).ok() < version(bundled).ok() {
                return false;
            }
            std::fs::read(binary_path(dir, kind, &entry.version))
                .is_ok_and(|b| b.len() <= MAX_BINARY as usize && hash(&b) == entry.sha256)
        })
        .collect();
    *registry().write().unwrap() = Registry {
        dir: dir.into(),
        installed,
    };
}
pub fn active_binary(kind: &str, bundled: PathBuf) -> PathBuf {
    let r = registry().read().unwrap();
    r.installed
        .get(kind)
        .map(|i| binary_path(&r.dir, kind, &i.version))
        .unwrap_or(bundled)
}
pub fn current_version(kind: &str) -> String {
    registry()
        .read()
        .unwrap()
        .installed
        .get(kind)
        .map(|i| i.version.clone())
        .unwrap_or_else(|| spec(kind).map(|s| s.1).unwrap_or("?").into())
}
fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(concat!("AQQUMA-VPN/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(120))
        .redirect(reqwest::redirect::Policy::custom(|a| {
            let u = a.url();
            if a.previous().len() < 5
                && u.scheme() == "https"
                && u.username().is_empty()
                && u.password().is_none()
                && matches!(
                    u.host_str(),
                    Some(
                        "github.com"
                            | "api.github.com"
                            | "release-assets.githubusercontent.com"
                            | "objects.githubusercontent.com"
                    )
                )
            {
                a.follow()
            } else {
                a.stop()
            }
        }))
        .build()
        .map_err(|_| "Не удалось создать клиент обновлений".into())
}
async fn bounded(response: reqwest::Response, max: usize) -> Result<Vec<u8>, String> {
    if !response.status().is_success() {
        return Err(format!(
            "GitHub: HTTP {}. Повторите позже.",
            response.status().as_u16()
        ));
    }
    if response.content_length().is_some_and(|l| l > max as u64) {
        return Err("Файл обновления слишком большой".into());
    }
    let mut body = Vec::new();
    let mut chunks = response.bytes_stream();
    while let Some(chunk) = chunks.next().await {
        let chunk = chunk.map_err(|_| "Загрузка прервалась")?;
        if body.len().saturating_add(chunk.len()) > max {
            return Err("Превышен размер обновления".into());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}
#[derive(Clone, Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    digest: Option<String>,
    size: u64,
}
#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}
fn select_asset(kind: &str, release: Release) -> Result<(String, Asset, String), String> {
    let (repo, _) = spec(kind)?;
    let v = version(&release.tag_name)?;
    if release.draft || release.prerelease || !v.pre.is_empty() || !v.build.is_empty() {
        return Err("Разрешены только стабильные выпуски".into());
    }
    let name = if kind == "sing-box" {
        format!("sing-box-{v}-windows-amd64.zip")
    } else {
        "Xray-windows-64.zip".into()
    };
    let asset = release
        .assets
        .into_iter()
        .find(|a| a.name == name)
        .ok_or("В релизе нет сборки Windows x64")?;
    if asset.size == 0 || asset.size > MAX_ARCHIVE as u64 {
        return Err("Недопустимый размер архива".into());
    }
    let expected = format!(
        "https://github.com/{repo}/releases/download/{}/{}",
        release.tag_name, asset.name
    );
    if asset.browser_download_url != expected {
        return Err("Адрес файла не принадлежит официальному релизу".into());
    }
    let digest = asset
        .digest
        .as_deref()
        .and_then(|d| d.strip_prefix("sha256:"))
        .filter(|d| valid_hash(d))
        .ok_or("GitHub не опубликовал SHA-256: установка отменена")?
        .to_ascii_lowercase();
    Ok((v.to_string(), asset, digest))
}
async fn latest(kind: &str) -> Result<(String, Asset, String), String> {
    let repo = spec(kind)?.0;
    let response = client()?
        .get(format!(
            "https://api.github.com/repos/{repo}/releases/latest"
        ))
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|_| "GitHub недоступен")?;
    let release = serde_json::from_slice(&bounded(response, 2 * 1024 * 1024).await?)
        .map_err(|_| "GitHub вернул неизвестный формат")?;
    select_asset(kind, release)
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CoreInfo {
    kind: String,
    current: String,
    latest: Option<String>,
    available: bool,
    custom: bool,
    error: Option<String>,
}
fn info(kind: &str) -> CoreInfo {
    CoreInfo {
        kind: kind.into(),
        current: current_version(kind),
        latest: None,
        available: false,
        custom: registry().read().unwrap().installed.contains_key(kind),
        error: None,
    }
}
#[tauri::command]
pub fn core_versions() -> Vec<CoreInfo> {
    vec![info("sing-box"), info("xray")]
}
#[tauri::command]
pub async fn check_core_updates(state: State<'_, AppState>) -> Result<Vec<CoreInfo>, String> {
    ensure_native(&state).await?;
    let (a, b) = tokio::join!(latest("sing-box"), latest("xray"));
    Ok([("sing-box", a), ("xray", b)]
        .into_iter()
        .map(|(kind, result)| {
            let mut i = info(kind);
            match result {
                Ok((v, _, _)) => {
                    i.available = version(&v).ok() > version(&i.current).ok();
                    i.latest = Some(v);
                }
                Err(e) => i.error = Some(e),
            }
            i
        })
        .collect())
}
async fn ensure_native(state: &AppState) -> Result<(), String> {
    if state
        .engine
        .lock()
        .await
        .app
        .config()
        .identifier
        .ends_with(".preview")
    {
        return Err("В демонстрации обновления не загружаются".into());
    }
    Ok(())
}
struct Temporary(PathBuf);
impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}
pub fn extract_binary(bytes: &[u8], kind: &str, v: &str) -> Result<Vec<u8>, String> {
    spec(kind)?;
    version(v)?;
    let expected = if kind == "sing-box" {
        format!("sing-box-{v}-windows-amd64/sing-box.exe")
    } else {
        "xray.exe".into()
    };
    let mut archive =
        zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| "Повреждён ZIP обновления")?;
    if archive.len() > 512 {
        return Err("Слишком много файлов в обновлении".into());
    }
    let mut result = None;
    for n in 0..archive.len() {
        let mut file = archive
            .by_index(n)
            .map_err(|_| "Не удалось прочитать ZIP")?;
        if file.enclosed_name().is_none() || file.name().contains('\\') {
            return Err("Небезопасный путь в архиве".into());
        }
        if file.name().eq_ignore_ascii_case(&expected) {
            if result.is_some() || file.is_dir() || file.is_symlink() || file.size() > MAX_BINARY {
                return Err("Недопустимый файл ядра".into());
            }
            let mut bytes = vec![];
            (&mut file)
                .take(MAX_BINARY + 1)
                .read_to_end(&mut bytes)
                .map_err(|_| "Повреждено ядро")?;
            if bytes.len() > MAX_BINARY as usize || !bytes.starts_with(b"MZ") {
                return Err("Файл не является Windows-приложением".into());
            }
            result = Some(bytes);
        }
    }
    result.ok_or("В архиве не найдено ядро".into())
}
async fn run_check(binary: &Path, args: &[&str], config: Option<&Path>) -> Result<String, String> {
    let mut c = tokio::process::Command::new(binary);
    c.args(args)
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stderr(Stdio::null());
    if let Some(p) = config {
        c.arg(p);
    }
    #[cfg(windows)]
    c.creation_flags(0x08000000);
    let out = tokio::time::timeout(Duration::from_secs(12), c.output())
        .await
        .map_err(|_| "Ядро не завершило проверку")?
        .map_err(|_| "Не удалось проверить ядро")?;
    if !out.status.success() {
        return Err(
            "Новая версия ядра несовместима с конфигурацией. Сохранена предыдущая версия.".into(),
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .chars()
        .take(4096)
        .collect())
}
async fn validate_core(
    kind: &str,
    binary: &Path,
    v: &str,
    dir: &Path,
    servers: &[Server],
    prefs: &Preferences,
    catalog: &Catalog,
) -> Result<(), String> {
    let output = run_check(binary, &["version"], None).await?;
    if !output
        .split_whitespace()
        .any(|word| word.trim_start_matches('v') == v)
    {
        return Err("Версия бинарника не соответствует релизу".into());
    }
    let config = if kind == "sing-box" {
        let owned;
        let servers = if servers.is_empty() {
            owned = vec![crate::subscription::parse_link(
                "trojan://test@example.com:443#Compatibility",
            )?];
            &owned
        } else {
            servers
        };
        routing::build(routing::ConfigInput {
            servers,
            selected: &servers[0].id,
            mode: &prefs.mode,
            routing: &prefs.routing,
            catalog,
            data: &dir.join("geodata"),
            proxy_port: 15583,
            api_port: 15584,
            secret: "compatibility-check",
        })?
    } else {
        let mut servers = servers.to_vec();
        crate::hybrid::config(&mut servers,None)?.map(|c|c.0).unwrap_or_else(||serde_json::json!({"log":{"loglevel":"warning"},"inbounds":[],"outbounds":[{"protocol":"freedom","tag":"direct"}]}))
    };
    let path = dir.join(format!("core-check-{}.json", uuid::Uuid::new_v4()));
    let temp = Temporary(path);
    std::fs::write(&temp.0, config.to_string()).map_err(|_| "Не удалось записать проверку")?;
    run_check(
        binary,
        if kind == "sing-box" {
            &["check", "-c"]
        } else {
            &["run", "-test", "-c"]
        },
        Some(&temp.0),
    )
    .await?;
    Ok(())
}
fn save_registry(installed: &BTreeMap<String, Installed>, dir: &Path) -> Result<(), String> {
    let temp = dir.join("cores.json.tmp");
    std::fs::write(
        &temp,
        serde_json::to_vec(installed).map_err(|_| "Ошибка списка ядер")?,
    )
    .map_err(|_| "Не удалось сохранить список ядер")?;
    std::fs::rename(temp, dir.join("cores.json")).map_err(|_| "Не удалось активировать ядро".into())
}
#[tauri::command]
pub async fn install_core_update(
    kind: String,
    state: State<'_, AppState>,
) -> Result<Vec<CoreInfo>, String> {
    ensure_native(&state).await?;
    spec(&kind)?;
    let _update = state.update_lock.lock().await;
    let (v, asset, digest) = latest(&kind).await?;
    if version(&v)? <= version(&current_version(&kind))? {
        return Err("Последняя стабильная версия уже установлена".into());
    }
    let response = client()?
        .get(&asset.browser_download_url)
        .send()
        .await
        .map_err(|_| "Не удалось скачать обновление")?;
    let bytes = bounded(response, MAX_ARCHIVE).await?;
    if bytes.len() as u64 != asset.size || hash(&bytes) != digest {
        return Err("SHA-256 не совпал. Установка отменена.".into());
    }
    let kind_for_zip = kind.clone();
    let v_for_zip = v.clone();
    let binary_bytes = tauri::async_runtime::spawn_blocking(move || {
        extract_binary(&bytes, &kind_for_zip, &v_for_zip)
    })
    .await
    .map_err(|_| "Ошибка распаковки")??;
    // Activate only while idle and never interrupt a user's existing tunnel.
    let _operation = state.operation.lock().await;
    let _latency = state.latency_lock.lock().await;
    let e = state.engine.lock().await;
    if !matches!(e.status.as_str(), "disconnected" | "error") {
        return Err("Отключите VPN перед установкой ядра".into());
    }
    let parent = e.dir.join("cores").join(&kind).join(&v);
    std::fs::create_dir_all(&parent).map_err(|_| "Не удалось создать папку ядра")?;
    let staged = Temporary(parent.join(format!("candidate-{}.exe", uuid::Uuid::new_v4())));
    std::fs::write(&staged.0, &binary_bytes).map_err(|_| "Не удалось сохранить ядро")?;
    let servers = e
        .secret
        .subscription
        .as_ref()
        .map(|s| s.servers.as_slice())
        .unwrap_or_default();
    validate_core(&kind, &staged.0, &v, &e.dir, servers, &e.prefs, &e.catalog).await?;
    let target = parent.join(format!("{kind}.exe"));
    std::fs::rename(&staged.0, &target).map_err(|_| "Не удалось разместить новое ядро")?;
    {
        let mut r = registry().write().unwrap();
        let mut installed = r.installed.clone();
        installed.insert(
            kind,
            Installed {
                version: v,
                sha256: hash(&binary_bytes),
            },
        );
        save_registry(&installed, &e.dir)?;
        r.installed = installed;
    }
    e.emit();
    Ok(core_versions())
}
#[tauri::command]
pub async fn restore_bundled_core(
    kind: String,
    state: State<'_, AppState>,
) -> Result<Vec<CoreInfo>, String> {
    ensure_native(&state).await?;
    spec(&kind)?;
    let _update = state.update_lock.lock().await;
    let _operation = state.operation.lock().await;
    let _latency = state.latency_lock.lock().await;
    let e = state.engine.lock().await;
    if !matches!(e.status.as_str(), "disconnected" | "error") {
        return Err("Отключите VPN перед заменой ядра".into());
    }
    {
        let mut r = registry().write().unwrap();
        let mut installed = r.installed.clone();
        installed.remove(&kind);
        save_registry(&installed, &e.dir)?;
        r.installed = installed;
    }
    e.emit();
    Ok(core_versions())
}

#[derive(Serialize, Deserialize, Default)]
pub struct Channel {
    pub repository: String,
}
pub fn validate_repository(repository: &str) -> Result<(), String> {
    let parts: Vec<_> = repository.split('/').collect();
    if parts.len() != 2
        || parts.iter().any(|p| {
            p.is_empty()
                || p.len() > 100
                || p.starts_with('.')
                || p.contains("..")
                || !p
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        })
    {
        return Err("Укажите GitHub-репозиторий в формате владелец/название".into());
    }
    Ok(())
}
#[tauri::command]
pub async fn update_channel(state: State<'_, AppState>) -> Result<Channel, String> {
    let e = state.engine.lock().await;
    Ok(std::fs::read(e.dir.join("update-channel.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_else(|| {
            serde_json::from_str(include_str!("../../docs/update-channel.json")).unwrap_or_default()
        }))
}
#[tauri::command]
pub async fn set_update_channel(
    repository: String,
    state: State<'_, AppState>,
) -> Result<Channel, String> {
    validate_repository(&repository)?;
    let channel = Channel { repository };
    let e = state.engine.lock().await;
    std::fs::write(
        e.dir.join("update-channel.json"),
        serde_json::to_vec(&channel).unwrap(),
    )
    .map_err(|_| "Не удалось сохранить канал обновлений")?;
    Ok(channel)
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateInfo {
    available: bool,
    current: String,
    latest: Option<String>,
    notes: Option<String>,
}
async fn app_update(state: &AppState) -> Result<Option<tauri_plugin_updater::Update>, String> {
    ensure_native(state).await?;
    let (app, repository) = {
        let e = state.engine.lock().await;
        let channel: Channel = std::fs::read(e.dir.join("update-channel.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_else(|| {
                serde_json::from_str(include_str!("../../docs/update-channel.json"))
                    .unwrap_or_default()
            });
        (e.app.clone(), channel.repository)
    };
    validate_repository(&repository)?;
    let endpoint = format!("https://github.com/{repository}/releases/latest/download/latest.json")
        .parse()
        .map_err(|_| "Неверный канал обновлений")?;
    let update=app.updater_builder().endpoints(vec![endpoint]).map_err(|_|"Ошибка адреса обновлений")?.timeout(Duration::from_secs(30)).build().map_err(|_|"Ошибка конфигурации обновлений")?.check().await.map_err(|_|"Не удалось проверить обновление. Убедитесь, что в GitHub Releases опубликован latest.json.")?;
    if let Some(ref update) = update {
        let prefix = format!("/{repository}/releases/download/");
        if update.download_url.scheme() != "https"
            || update.download_url.host_str() != Some("github.com")
            || !update.download_url.path().starts_with(&prefix)
            || update.signature.len() > 8192
        {
            return Err("Файл обновления не принадлежит выбранному репозиторию".into());
        }
    }
    Ok(update)
}
#[tauri::command]
pub async fn check_app_update(state: State<'_, AppState>) -> Result<AppUpdateInfo, String> {
    let update = app_update(&state).await?;
    Ok(AppUpdateInfo {
        available: update.is_some(),
        current: env!("CARGO_PKG_VERSION").into(),
        latest: update.as_ref().map(|u| u.version.clone()),
        notes: update.and_then(|u| u.body),
    })
}
#[tauri::command]
pub async fn install_app_update(state: State<'_, AppState>) -> Result<(), String> {
    let _update = state.update_lock.lock().await;
    let update = app_update(&state)
        .await?
        .ok_or("Новая версия пока не опубликована")?;
    install_verified_update(&state, update).await
}

async fn install_verified_update(
    state: &AppState,
    update: tauri_plugin_updater::Update,
) -> Result<(), String> {
    let app = state.engine.lock().await.app.clone();
    let mut total = 0u64;
    let bytes = update
        .download(
            |chunk, size| {
                total += chunk as u64;
                let _ = app.emit(
                    "update-progress",
                    serde_json::json!({"downloaded":total,"total":size}),
                );
            },
            || {},
        )
        .await
        .map_err(|_| "Не удалось скачать или проверить подпись обновления")?;
    let _operation = state.operation.lock().await;
    let _latency = state.latency_lock.lock().await;
    let mut e = state.engine.lock().await;
    if !matches!(e.status.as_str(), "disconnected" | "error") {
        return Err("Обновление загружено. Отключите VPN и повторите установку.".into());
    }
    e.stop().await?;
    update
        .install(bytes)
        .map_err(|_| "Не удалось запустить установщик обновления")?;
    // Windows updater normally exits after starting NSIS.
    Ok(())
}

pub fn spawn(app: tauri::AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(15)).await;
        let state = app.state::<AppState>();
        let enabled = {
            let e = state.engine.lock().await;
            e.prefs.auto_check_updates && !e.app.config().identifier.ends_with(".preview")
        };
        if !enabled {
            return;
        }
        let Ok(Some(update)) = app_update(&state).await else {
            return;
        };
        let _ = app.emit(
            "app-update-available",
            serde_json::json!({"version": update.version}),
        );
        let Ok(_lock) = state.update_lock.try_lock() else {
            return;
        };
        let install = {
            let e = state.engine.lock().await;
            e.prefs.auto_update && matches!(e.status.as_str(), "disconnected" | "error")
        };
        if install {
            if let Err(error) = install_verified_update(&state, update).await {
                state.engine.lock().await.log("warn", &error);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn app_version_matches_desktop_and_frontend_manifests() {
        let expected = env!("CARGO_PKG_VERSION");
        for manifest in [
            include_str!("../tauri.conf.json"),
            include_str!("../../package.json"),
        ] {
            let value: serde_json::Value = serde_json::from_str(manifest).unwrap();
            assert_eq!(value["version"], expected);
        }
    }
    #[test]
    fn signed_updates_reject_modified_bytes_and_version_comments() {
        use base64::Engine;
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let decode = |text: &str| {
            String::from_utf8(
                base64::engine::general_purpose::STANDARD
                    .decode(text.trim())
                    .unwrap(),
            )
            .unwrap()
        };
        let key = minisign_verify::PublicKey::decode(&decode(
            config["plugins"]["updater"]["pubkey"].as_str().unwrap(),
        ))
        .unwrap();
        let signature_text = decode(include_str!("../../tests/fixtures/signed-update.txt.sig"));
        let signature = minisign_verify::Signature::decode(&signature_text).unwrap();
        let data = include_bytes!("../../tests/fixtures/signed-update.txt");
        key.verify(data, &signature, false).unwrap();
        assert!(signature.trusted_comment().contains("version:0.6.0"));
        let mut changed = data.to_vec();
        changed[0] ^= 1;
        assert!(key.verify(&changed, &signature, false).is_err());
        let altered = minisign_verify::Signature::decode(
            &signature_text.replace("version:0.6.0", "version:9.9.9"),
        )
        .unwrap();
        assert!(key.verify(data, &altered, false).is_err());
        // Optional acceptance gate for the exact signed installer produced locally/CI.
        if let Ok(path) = std::env::var("AQQUMA_VERIFY_INSTALLER") {
            let bytes = std::fs::read(&path).unwrap();
            let sig = minisign_verify::Signature::decode(&decode(
                &std::fs::read_to_string(format!("{path}.sig")).unwrap(),
            ))
            .unwrap();
            key.verify(&bytes, &sig, false).unwrap();
            assert!(sig
                .trusted_comment()
                .contains(&format!("version:{}", env!("CARGO_PKG_VERSION"))));
        }
    }
    #[test]
    fn repository_and_asset_sources_are_restricted() {
        assert!(validate_repository("aqquma/desktop").is_ok());
        for bad in [
            "https://github.com/a/b",
            "a/../b",
            "a/b/extra",
            "a/..",
            "a/b?url=evil",
        ] {
            assert!(validate_repository(bad).is_err());
        }
        let fixture = |url: &str, digest: &str| Release {
            tag_name: "v26.11.9".into(),
            draft: false,
            prerelease: false,
            assets: vec![Asset {
                name: "Xray-windows-64.zip".into(),
                browser_download_url: url.into(),
                digest: Some(digest.into()),
                size: 1024,
            }],
        };
        let url =
            "https://github.com/XTLS/Xray-core/releases/download/v26.11.9/Xray-windows-64.zip";
        assert!(select_asset("xray", fixture(url, &format!("sha256:{}", "a".repeat(64)))).is_ok());
        assert!(select_asset(
            "xray",
            fixture(
                "https://evil.test/x.zip",
                &format!("sha256:{}", "a".repeat(64))
            )
        )
        .is_err());
        assert!(select_asset("xray", fixture(url, "sha256:bad")).is_err());
    }
    #[test]
    fn zip_paths_duplicates_and_non_executables_are_rejected() {
        fn archive(files: &[(&str, &[u8])]) -> Vec<u8> {
            let mut z = zip::ZipWriter::new(Cursor::new(vec![]));
            for (name, b) in files {
                z.start_file(*name, zip::write::SimpleFileOptions::default())
                    .unwrap();
                std::io::Write::write_all(&mut z, b).unwrap();
            }
            z.finish().unwrap().into_inner()
        }
        assert_eq!(
            extract_binary(&archive(&[("xray.exe", b"MZtest")]), "xray", "26.11.9").unwrap(),
            b"MZtest"
        );
        assert!(
            extract_binary(&archive(&[("../xray.exe", b"MZtest")]), "xray", "26.11.9").is_err()
        );
        assert!(extract_binary(&archive(&[("xray.exe", b"html")]), "xray", "26.11.9").is_err());
        assert!(extract_binary(
            &archive(&[("XRAY.EXE", b"MZa"), ("xray.exe", b"MZb")]),
            "xray",
            "26.11.9"
        )
        .is_err());
    }
    #[tokio::test]
    async fn bundled_binaries_pass_the_update_compatibility_gate_without_tun() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let dir = root
            .parent()
            .unwrap()
            .join(".test-data")
            .join(format!("updater-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("geodata")).unwrap();
        for file in [
            "geoip-ru.srs",
            "geosite-category-ru.srs",
            "geosite-category-ads-all.srs",
        ] {
            std::fs::copy(
                root.join("binaries/geodata").join(file),
                dir.join("geodata").join(file),
            )
            .unwrap();
        }
        let servers=vec![crate::subscription::parse_link("vless://11111111-1111-4111-8111-111111111111@example.com:443?type=xhttp&security=tls&path=%2Fapi#Test").unwrap()];
        for (kind, filename, v) in [
            ("sing-box", "sing-box-x86_64-pc-windows-msvc.exe", "1.14.6"),
            ("xray", "xray-x86_64-pc-windows-msvc.exe", "26.11.9"),
        ] {
            validate_core(
                kind,
                &root.join("binaries").join(filename),
                v,
                &dir,
                &servers,
                &Preferences::default(),
                &Catalog::default(),
            )
            .await
            .unwrap();
            assert!(validate_core(
                kind,
                &root.join("binaries").join(filename),
                "999.0.0",
                &dir,
                &servers,
                &Preferences::default(),
                &Catalog::default()
            )
            .await
            .is_err());
        }
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        let safe = root
            .parent()
            .unwrap()
            .join(".test-data")
            .canonicalize()
            .unwrap();
        let target = dir.canonicalize().unwrap();
        assert!(target.starts_with(safe));
        std::fs::remove_dir_all(target).unwrap();
    }
}
