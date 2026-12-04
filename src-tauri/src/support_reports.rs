use crate::{core::Engine, platform, storage, subscription, updates, AppState};
use reqwest::StatusCode;
use serde::Serialize;
use std::{
    collections::VecDeque,
    path::Path,
    time::{Duration, Instant},
};
use tauri::Manager;

const ENDPOINT: &str = "https://aqquma.online/desktop/diagnostics-v1";
const KEY_FILE: &str = "support-upload.encrypted";
const CAPACITY: usize = 48;

#[derive(Clone, Serialize)]
struct Event {
    session: u64,
    time: u64,
    code: &'static str,
    path: &'static str,
}

#[derive(Default)]
pub struct Recorder {
    sequence: u64,
    events: VecDeque<(u64, Event)>,
}

impl Recorder {
    pub fn record(&mut self, time: u64, session: u64, level: &str, message: &str) {
        let Some((code, path)) = classify(level, message) else {
            return;
        };
        self.sequence += 1;
        if self.events.len() == CAPACITY {
            self.events.pop_front();
        }
        self.events.push_back((
            self.sequence,
            Event {
                session,
                time,
                code,
                path,
            },
        ));
    }

    fn needs_upload(&self) -> bool {
        self.events
            .iter()
            .any(|(_, event)| !matches!(event.code, "core_ready" | "exit_verified"))
    }

    fn acknowledge(&mut self, through: u64) {
        self.events.retain(|(sequence, _)| *sequence > through);
    }
}

fn classify(level: &str, message: &str) -> Option<(&'static str, &'static str)> {
    let m = message.to_ascii_lowercase();
    let path = if m.contains("outbound/direct[") {
        "direct"
    } else if m.contains("outbound/vless[") {
        "vless"
    } else if m.contains("outbound/socks[") {
        "xray_bridge"
    } else if m.contains("outbound/hysteria2[") {
        "hysteria2"
    } else if m.contains("dns:") || m.contains(" dns ") || m.contains("dns/") {
        "dns"
    } else {
        "other"
    };
    let code = if message.starts_with("Ядро готово") {
        "core_ready"
    } else if message == "Выход через выбранный сервер проверен" {
        "exit_verified"
    } else if message.starts_with("Ядро работает, контрольные адреса")
    {
        "check_unreachable"
    } else if message == "Выход через выбранный сервер временно недоступен."
    {
        "outage_confirmed"
    } else if message.starts_with("Не удалось подтвердить доступ к сети")
    {
        "network_unavailable"
    } else if message.starts_with("Автовосстановление остановлено") {
        "recovery_exhausted"
    } else if message.starts_with("Ядро неожиданно завершилось") {
        "core_exit"
    } else if message.starts_with("Восстановление: ") {
        "recovery_scheduled"
    } else if level != "error" {
        return None;
    } else if message.starts_with("Ядро отклонило конфигурацию")
        || message.starts_with("Ядро завершилось во время запуска")
        || message.starts_with("Локальный API ядра не запустился")
    {
        "core_start_error"
    } else if m.contains("deadline exceeded") || m.contains("timeout") || m.contains("timed out") {
        if path == "dns" {
            "dns_timeout"
        } else {
            "outbound_timeout"
        }
    } else if m.contains("handshake")
        || m.contains("certificate")
        || m.contains("reality verification failed")
        || m.contains("initialize vision")
    {
        "handshake_error"
    } else if m.contains("reset by peer") || m.contains("forcibly closed") {
        "connection_reset"
    } else if m.contains("connection refused") || m.contains("actively refused") {
        "connection_refused"
    } else {
        "other_error"
    };
    Some((code, path))
}

#[derive(Serialize)]
struct Report {
    schema: u8,
    id: uuid::Uuid,
    app: &'static str,
    sing_box: Option<String>,
    xray: Option<String>,
    mode: &'static str,
    routing: &'static str,
    status: &'static str,
    verified: bool,
    auto_reconnect: bool,
    protocol: Option<&'static str>,
    country: Option<String>,
    events: Vec<Event>,
}

fn version(core: &str) -> Option<String> {
    let version = updates::current_version(core);
    let parsed = semver::Version::parse(&version).ok()?;
    Some(format!(
        "{}.{}.{}",
        parsed.major, parsed.minor, parsed.patch
    ))
}

impl Report {
    fn from_engine(engine: &Engine) -> Self {
        let server = engine.secret.subscription.as_ref().and_then(|sub| {
            sub.servers
                .iter()
                .find(|s| Some(s.id.as_str()) == engine.selected.as_deref())
        });
        let protocol = server.and_then(|s| {
            if s.is_auto {
                return Some("auto");
            }
            match s.protocol.to_ascii_lowercase().split_whitespace().next()? {
                "vless" if s.protocol.contains("REALITY") => Some("vless_reality"),
                "vless" => Some("vless"),
                "hysteria2" => Some("hysteria2"),
                "vmess" => Some("vmess"),
                "trojan" => Some("trojan"),
                "shadowsocks" => Some("shadowsocks"),
                _ => None,
            }
        });
        let country = server
            .map(|s| s.country.clone())
            .filter(|s| s.len() == 2 && s.bytes().all(|b| b.is_ascii_uppercase()));
        Self {
            schema: 1,
            id: uuid::Uuid::new_v4(),
            app: env!("CARGO_PKG_VERSION"),
            sing_box: version("sing-box"),
            xray: version("xray"),
            mode: if engine.prefs.mode == "tun" {
                "tun"
            } else {
                "proxy"
            },
            routing: match engine.prefs.routing.preset.as_str() {
                "global" => "global",
                "blocked" => "blocked",
                _ => "smart",
            },
            status: match engine.status.as_str() {
                "connected" => "connected",
                "connecting" => "connecting",
                "disconnecting" => "disconnecting",
                "error" => "error",
                _ => "disconnected",
            },
            verified: engine.exit_verified(),
            auto_reconnect: engine.prefs.auto_reconnect,
            protocol,
            country,
            events: engine
                .support_reports
                .events
                .iter()
                .map(|(_, event)| event.clone())
                .collect(),
        }
    }
}

#[derive(Default)]
pub struct Upload {
    pending: Option<(Report, u64)>,
    access: Option<String>,
    after: Option<Instant>,
}

fn upload_key(dir: &Path) -> Result<String, String> {
    let encrypted = std::fs::read(dir.join(KEY_FILE))
        .map_err(|_| "Добавьте подписку AQQUMA VPN для отправки отчётов")?;
    let mut bytes = platform::protect(&encrypted, true)?;
    let key = std::str::from_utf8(&bytes)
        .ok()
        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .map(str::to_owned);
    bytes.fill(0);
    key.ok_or_else(|| "Не удалось прочитать ключ загрузки диагностики".into())
}

async fn send(state: &AppState, manual: bool) -> Result<(), String> {
    let mut upload = state.support_upload.lock().await;
    let engine = state.engine.lock().await;
    if engine.app.config().identifier.ends_with(".preview") || !engine.prefs.send_diagnostics {
        return if manual {
            Err("Сначала включите диагностику".into())
        } else {
            Ok(())
        };
    }
    if !manual && upload.after.is_some_and(|at| Instant::now() < at) {
        return Ok(());
    }
    if upload.pending.is_none() {
        if !manual && !engine.support_reports.needs_upload() {
            return Ok(());
        }
        upload.pending = Some((
            Report::from_engine(&engine),
            engine.support_reports.sequence,
        ));
    }
    let (dir, url, device) = (
        engine.dir.clone(),
        engine.secret.url.clone(),
        engine.secret.device.clone(),
    );
    drop(engine);
    let client = upload_client()?;
    let result = send_pending(&mut upload, &client, &dir, &url, &device).await;
    if result.is_err() {
        upload.after = Some(Instant::now() + Duration::from_secs(120));
        return result;
    }
    if let Some((_, sequence)) = upload.pending.take() {
        state
            .engine
            .lock()
            .await
            .support_reports
            .acknowledge(sequence);
    }
    upload.access = None;
    upload.after = Some(Instant::now() + Duration::from_secs(120));
    Ok(())
}

async fn send_pending(
    upload: &mut Upload,
    client: &reqwest::Client,
    dir: &Path,
    url: &str,
    device: &str,
) -> Result<(), String> {
    let Some((report, _)) = upload.pending.as_ref() else {
        return Err("Нет отчёта для отправки".into());
    };
    let mut access = upload.access.take();
    for _ in 0..2 {
        let key = if let Some(key) = access.take() {
            key
        } else if url.is_empty() {
            upload_key(dir)?
        } else {
            subscription::diagnostics_access(client, url, device, report.id).await?
        };
        let result = deliver(client, report, &key).await;
        match result {
            Ok(StatusCode::NO_CONTENT) => return Ok(()),
            Ok(StatusCode::UNAUTHORIZED) if !url.is_empty() => continue,
            Ok(
                StatusCode::BAD_REQUEST
                | StatusCode::PAYLOAD_TOO_LARGE
                | StatusCode::UNSUPPORTED_MEDIA_TYPE,
            ) => {
                return Err("Сервер отклонил формат отчёта".into());
            }
            _ => {
                upload.access = Some(key);
                return Err("Отчёт пока не принят. Приложение повторит отправку.".into());
            }
        }
    }
    Err("Сервер не подтвердил разрешение на отправку отчёта".into())
}

fn upload_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .https_only(true)
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(3))
        .timeout(Duration::from_secs(7))
        .build()
        .map_err(|_| "Не удалось подготовить отправку отчёта".into())
}

async fn deliver(
    client: &reqwest::Client,
    report: &Report,
    key: &str,
) -> Result<StatusCode, reqwest::Error> {
    client
        .post(ENDPOINT)
        .bearer_auth(key)
        .json(report)
        .send()
        .await
        .map(|response| response.status())
}

pub fn spawn(app: tauri::AppHandle) {
    if app.config().identifier.ends_with(".preview") {
        return;
    }
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(20)).await;
            let _ = send(&app.state::<AppState>(), false).await;
        }
    });
}

#[tauri::command]
pub async fn set_diagnostics_enabled(
    enabled: bool,
    state: tauri::State<'_, AppState>,
) -> Result<crate::model::Snapshot, String> {
    let mut upload = state.support_upload.lock().await;
    let mut engine = state.engine.lock().await;
    if engine.app.config().identifier.ends_with(".preview") {
        return Err("Отправка недоступна в предпросмотре".into());
    }
    let mut preferences = engine.prefs.clone();
    preferences.send_diagnostics = enabled;
    storage::save_preferences(&engine.dir, &preferences)?;
    if !enabled {
        *upload = Upload::default();
        engine.support_reports = Recorder::default();
    }
    engine.prefs = preferences;
    engine.emit();
    Ok(engine.snapshot())
}

#[tauri::command]
pub async fn send_diagnostics(state: tauri::State<'_, AppState>) -> Result<(), String> {
    send(&state, true).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::now;

    #[tokio::test]
    async fn private_endpoint_accepts_explicit_synthetic_probe() {
        let Some(dir) = std::env::var_os("AQQUMA_SUPPORT_SYNTHETIC_PROBE") else {
            return;
        };
        let mut report = Report {
            schema: 1,
            id: uuid::Uuid::new_v4(),
            app: env!("CARGO_PKG_VERSION"),
            sing_box: Some("1.14.6".into()),
            xray: Some("26.11.9".into()),
            mode: "proxy",
            routing: "smart",
            status: "error",
            verified: false,
            auto_reconnect: true,
            protocol: None,
            country: None,
            events: vec![Event {
                session: 1,
                time: now(),
                code: "outbound_timeout",
                path: "other",
            }],
        };
        let secrets = storage::load(Path::new(&dir)).unwrap();
        let client = upload_client().unwrap();
        let report_id = report.id;
        let key =
            subscription::diagnostics_access(&client, &secrets.url, &secrets.device, report_id)
                .await
                .unwrap();
        report.id = uuid::Uuid::new_v4();
        assert_eq!(
            deliver(&client, &report, &key).await.unwrap(),
            StatusCode::UNAUTHORIZED
        );
        report.id = report_id;
        assert_eq!(
            deliver(&client, &report, &key).await.unwrap(),
            StatusCode::NO_CONTENT
        );
        println!("Accepted synthetic diagnostics report {report_id}");
    }

    #[test]
    fn reports_store_codes_and_routes_without_raw_endpoints_or_tokens() {
        let mut r = Recorder::default();
        r.record(now(), 7, "info", "Ядро готово; доступ проверяется в фоне");
        assert!(!r.needs_upload());
        r.record(now(), 7, "error", "connection to private.example:443 using outbound/vless[private-id]: context deadline exceeded");
        assert!(r.needs_upload());
        let value = serde_json::to_value(&r.events[1].1).unwrap();
        assert_eq!(value["code"], "outbound_timeout");
        assert_eq!(value["path"], "vless");
        assert_eq!(value["session"], 7);
        assert!(!value.to_string().contains("private"));
        let sent = r.sequence;
        r.record(now(), 8, "error", "dns: 198.51.100.1:53: i/o timeout");
        r.acknowledge(sent);
        assert_eq!(r.events.len(), 1);
        assert_eq!(r.events[0].1.code, "dns_timeout");
        assert_eq!(
            classify("error", "outbound/vless[peer]: reality verification failed"),
            Some(("handshake_error", "vless"))
        );
        assert_eq!(
            classify(
                "error",
                "outbound/vless[peer]: initialize vision: unsupported TLS connection"
            ),
            Some(("handshake_error", "vless"))
        );
    }
}
