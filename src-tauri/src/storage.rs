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
}
impl Default for Secrets {
    fn default() -> Self {
        Self {
            url: String::new(),
            device: uuid::Uuid::new_v4().to_string(),
            subscription: None,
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
    let mut bytes =
        serde_json::to_vec(&json!({"url":s.url,"device":s.device,"subscription":subscription}))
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
    std::fs::write(dir.join("preferences.json"), serde_json::to_vec(p).unwrap())
        .map_err(|_| "Не удалось сохранить настройки".into())
}
pub fn load_catalog(dir: &Path) -> Catalog {
    std::fs::read(dir.join("routing.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<Catalog>(&b).ok())
        .filter(|c| crate::routing::validate_catalog(c).is_ok())
        .unwrap_or_default()
}
