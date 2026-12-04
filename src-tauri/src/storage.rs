use crate::{
    model::{ExitCheck, Preferences, Subscription},
    platform,
    routing::Catalog,
};
use serde_json::{json, Value};
use std::path::Path;

pub struct Secrets {
    pub url: String,
    pub device: String,
    pub subscription: Option<Subscription>,
    pub last_connected_id: Option<String>,
}
impl Default for Secrets {
    fn default() -> Self {
        Self {
            url: String::new(),
            device: uuid::Uuid::new_v4().to_string(),
            subscription: None,
            last_connected_id: None,
        }
    }
}
impl Secrets {
    pub fn with_subscription(&self, url: String, sub: Subscription) -> Self {
        let last_connected_id = if url == self.url {
            crate::core::refreshed_selection(
                self.subscription.as_ref(),
                self.last_connected_id.as_deref(),
                &sub,
                true,
            )
            .or_else(|| self.last_connected_id.clone())
        } else {
            None
        };
        Self {
            url,
            device: self.device.clone(),
            subscription: Some(sub),
            last_connected_id,
        }
    }
}
pub fn save(dir: &Path, s: &Secrets) -> Result<(), String> {
    let subscription = s.subscription.as_ref().map(|sub| {
        let mut v = serde_json::to_value(sub).unwrap();
        for (i, server) in sub.servers.iter().enumerate() {
            v["servers"][i]["outbound"] = server.outbound.clone();
            v["servers"][i]["xray"] = server.xray.clone();
            v["servers"][i]["xrayGroup"] = server.xray_group.clone();
            v["servers"][i]["providerJson"] = json!(server.provider_json);
        }
        v
    });
    let mut bytes = serde_json::to_vec(&json!({
        "url": s.url,
        "device": s.device,
        "subscription": subscription,
        "lastConnectedId": s.last_connected_id,
    }))
    .map_err(|_| "Ошибка сохранения подписки")?;
    let encrypted = platform::protect(&bytes, false)?;
    bytes.fill(0);
    let temp = dir.join("subscription.tmp");
    std::fs::write(&temp, encrypted).map_err(|_| "Не удалось сохранить подписку")?;
    std::fs::rename(temp, dir.join("subscription.encrypted"))
        .map_err(|_| "Не удалось обновить подписку")?;
    Ok(())
}
pub fn load(dir: &Path) -> Result<Secrets, String> {
    let p = dir.join("subscription.encrypted");
    if !p.exists() {
        return Ok(Secrets::default());
    }
    let bytes = std::fs::read(p).map_err(|_| "Не удалось прочитать подписку")?;
    let mut bytes = platform::protect(&bytes, true)?;
    let parsed: Result<Value, _> = serde_json::from_slice(&bytes);
    bytes.fill(0);
    let v = parsed.map_err(|_| "Повреждено хранилище подписки")?;
    let subscription = if v["subscription"].is_null() {
        None
    } else {
        let mut subscription: Subscription = serde_json::from_value(v["subscription"].clone())
            .map_err(|_| "Повреждён кэш серверов")?;
        for server in &mut subscription.servers {
            if server.latency_kind == "tcp" {
                continue;
            }
            if let Some(checked_at) = server.ping_updated_at.take() {
                server.exit_check.get_or_insert(ExitCheck {
                    checked_at,
                    delay_ms: server.ping,
                });
            }
            server.ping = None;
            server.ping_jitter = None;
            server.ping_failures = 0;
            server.ping_quality.clear();
            server.latency_kind = "tcp".into();
        }
        Some(subscription)
    };
    Ok(Secrets {
        url: v["url"].as_str().unwrap_or("").into(),
        device: v["device"]
            .as_str()
            .filter(|s| s.len() <= 100)
            .unwrap_or("")
            .into(),
        last_connected_id: v["lastConnectedId"].as_str().map(str::to_owned),
        subscription,
    })
}
pub fn load_preferences(dir: &Path) -> Preferences {
    std::fs::read(dir.join("preferences.json"))
        .ok()
        .and_then(|s| serde_json::from_slice(&s).ok())
        .unwrap_or_default()
}
pub fn save_preferences(dir: &Path, p: &Preferences) -> Result<(), String> {
    let temp = dir.join("preferences.tmp");
    std::fs::write(&temp, serde_json::to_vec(p).unwrap())
        .and_then(|_| std::fs::rename(temp, dir.join("preferences.json")))
        .map_err(|_| "Не удалось сохранить настройки".into())
}
pub fn load_catalog(dir: &Path) -> Catalog {
    std::fs::read(dir.join("routing.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<Catalog>(&b).ok())
        .filter(|c| crate::routing::validate_catalog(c).is_ok())
        .unwrap_or_default()
}

pub fn save_catalog(dir: &Path, catalog: &Catalog) -> Result<(), String> {
    let temp = dir.join("routing.tmp");
    std::fs::write(&temp, serde_json::to_vec(catalog).unwrap())
        .and_then(|_| std::fs::rename(temp, dir.join("routing.json")))
        .map_err(|_| "Не удалось сохранить маршрутизацию".into())
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn legacy_storage_and_refresh_preserve_only_the_last_successful_profile() {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        std::fs::create_dir(&dir).unwrap();
        let legacy = json!({"url":"fixture-subscription","device":"fixture-device"});
        let bytes = platform::protect(&serde_json::to_vec(&legacy).unwrap(), false).unwrap();
        std::fs::write(dir.join("subscription.encrypted"), bytes).unwrap();

        let mut stored = load(&dir).unwrap();
        assert_eq!(stored.url, "fixture-subscription");
        assert!(stored.last_connected_id.is_none());
        stored.last_connected_id = Some("s-manually-connected".into());
        save(&dir, &stored).unwrap();
        let stored = load(&dir).unwrap();
        assert_eq!(
            stored.last_connected_id.as_deref(),
            Some("s-manually-connected")
        );
        let refreshed = stored.with_subscription(stored.url.clone(), Subscription::default());
        assert_eq!(refreshed.last_connected_id, stored.last_connected_id);
        assert!(stored
            .with_subscription("new-fixture-subscription".into(), Subscription::default())
            .last_connected_id
            .is_none());
        std::fs::remove_file(dir.join("subscription.encrypted")).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn cached_https_delay_is_not_presented_as_tcp() {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        std::fs::create_dir(&dir).unwrap();
        let mut profile =
            crate::subscription::parse_link("hy2://fixture@vpn.example.com:443#Fixture").unwrap();
        profile.latency_kind = "quic".into();
        profile.ping = Some(247);
        profile.ping_updated_at = Some(1);
        let data = Secrets::default().with_subscription(
            "fixture".into(),
            Subscription {
                servers: vec![profile],
                ..Default::default()
            },
        );
        save(&dir, &data).unwrap();
        let stored = load(&dir).unwrap().subscription.unwrap();
        assert_eq!(stored.servers[0].ping, None);
        assert_eq!(stored.servers[0].latency_kind, "tcp");
        let exit = stored.servers[0].exit_check.as_ref().unwrap();
        assert_eq!(exit.delay_ms, Some(247));
        assert_eq!(exit.checked_at, 1);
        std::fs::remove_file(dir.join("subscription.encrypted")).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}
