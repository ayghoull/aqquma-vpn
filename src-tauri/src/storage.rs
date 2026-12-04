use crate::{
    model::{Preferences, Subscription},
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
            self.last_connected_id.clone()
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
    Ok(Secrets {
        url: v["url"].as_str().unwrap_or("").into(),
        device: v["device"]
            .as_str()
            .filter(|s| s.len() <= 100)
            .unwrap_or("")
            .into(),
        last_connected_id: v["lastConnectedId"].as_str().map(str::to_owned),
        subscription: if v["subscription"].is_null() {
            None
        } else {
            Some(
                serde_json::from_value(v["subscription"].clone())
                    .map_err(|_| "Повреждён кэш серверов")?,
            )
        },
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
}
