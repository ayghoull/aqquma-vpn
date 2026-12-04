use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Server {
    pub id: String,
    pub name: String,
    pub country: String,
    pub city: String,
    pub lat: f64,
    pub lng: f64,
    pub protocol: String,
    pub ping: Option<u64>,
    pub latency_kind: String,
    #[serde(default)]
    pub ping_updated_at: Option<u64>,
    #[serde(default)]
    pub ping_quality: String,
    #[serde(default)]
    pub ping_jitter: Option<u64>,
    #[serde(default)]
    pub ping_failures: u8,
    #[serde(default)]
    pub exit_check: Option<ExitCheck>,
    pub load: Option<u8>,
    #[serde(default)]
    pub is_auto: bool,
    #[serde(skip_serializing, default)]
    pub provider_json: bool,
    #[serde(skip_serializing, default)]
    pub xray_group: Value,
    #[serde(skip_serializing, default)]
    pub outbound: Value,
    #[serde(skip_serializing, default)]
    pub xray: Value,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExitCheck {
    pub checked_at: u64,
    pub delay_ms: Option<u64>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Subscription {
    pub title: String,
    pub upload: u64,
    pub download: u64,
    pub total: u64,
    pub expire: Option<u64>,
    pub updated_at: u64,
    pub warnings: Vec<String>,
    pub servers: Vec<Server>,
}

impl Subscription {
    pub fn connection_error(&self, current_time: u64) -> Option<&'static str> {
        if self.expire.is_some_and(|time| time <= current_time)
            || self.total > 0 && self.download.saturating_add(self.upload) >= self.total
        {
            return Some("Подписка истекла или трафик исчерпан. Обновите подписку.");
        }
        if current_time.saturating_sub(self.updated_at) > 86400 {
            return Some("Кэш подписки старше суток. Обновите подписку перед подключением.");
        }
        None
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CustomRule {
    pub id: String,
    pub kind: String,
    pub value: String,
    pub action: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Routing {
    pub preset: String,
    pub block_ads: bool,
    pub torrent_direct: bool,
    pub allow_lan: bool,
    pub tun_stack: String,
    pub custom: Vec<CustomRule>,
    pub app_mode: String,
    pub apps: Vec<Application>,
}
impl Default for Routing {
    fn default() -> Self {
        Self {
            preset: "smart".into(),
            block_ads: false,
            torrent_direct: true,
            allow_lan: true,
            tun_stack: "system".into(),
            custom: vec![],
            app_mode: "off".into(),
            apps: vec![],
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Application {
    pub name: String,
    pub path: String,
    pub source: String,
    #[serde(default = "default_app_action")]
    pub action: String,
    #[serde(default)]
    pub match_by_name: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}
fn default_app_action() -> String {
    "proxy".into()
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Preferences {
    pub mode: String,
    pub autostart: bool,
    pub startup_to_tray: bool,
    pub connect_on_autostart: bool,
    pub ping_on_startup: bool,
    pub auto_refresh_subscription: bool,
    pub close_to_tray: bool,
    pub reduce_motion: bool,
    pub auto_reconnect: bool,
    pub auto_check_updates: bool,
    pub auto_update: bool,
    pub send_diagnostics: bool,
    pub record_connections: bool,
    pub favorites: Vec<String>,
    pub server_sort: String,
    pub sound_profile: String,
    pub accent: String,
    pub routing: Routing,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            mode: "tun".into(),
            autostart: true,
            startup_to_tray: true,
            connect_on_autostart: true,
            ping_on_startup: true,
            auto_refresh_subscription: true,
            close_to_tray: true,
            reduce_motion: false,
            auto_reconnect: true,
            auto_check_updates: true,
            auto_update: false,
            send_diagnostics: false,
            record_connections: false,
            favorites: vec![],
            server_sort: "subscription".into(),
            sound_profile: "air".into(),
            accent: "teal".into(),
            routing: Routing::default(),
        }
    }
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogEntry {
    pub time: u64,
    pub level: String,
    pub message: String,
    pub connection_generation: u64,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub status: String,
    pub selected_id: Option<String>,
    pub connected_at: Option<u64>,
    pub subscription: Option<Subscription>,
    pub preferences: Preferences,
    pub download_speed: u64,
    pub upload_speed: u64,
    pub download_total: u64,
    pub upload_total: u64,
    pub core_version: String,
    pub error: Option<String>,
    pub verified: bool,
    pub connection_warning: Option<String>,
    pub user_location: Option<UserLocation>,
    pub connection_generation: u64,
    pub logs: Vec<LogEntry>,
    pub network: Option<crate::routing::NetworkReport>,
    pub routing_catalog_version: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserLocation {
    pub lat: f64,
    pub lng: f64,
    pub label: String,
    pub source: String,
    pub accuracy_m: Option<f64>,
    pub updated_at: u64,
}
pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

impl UserLocation {
    pub fn moscow() -> Self {
        Self {
            lat: 55.7558,
            lng: 37.6173,
            label: "Москва".into(),
            source: "fixed".into(),
            accuracy_m: None,
            updated_at: 0,
        }
    }
}
