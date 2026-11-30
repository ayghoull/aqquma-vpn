use crate::model::{now, UserLocation};
use serde_json::Value;
use std::time::Duration;
pub fn validate(location: &UserLocation) -> Result<(), String> {
    if !location.lat.is_finite()
        || !location.lng.is_finite()
        || !(-90.0..=90.0).contains(&location.lat)
        || !(-180.0..=180.0).contains(&location.lng)
        || location.label.chars().count() > 120
        || location
            .accuracy_m
            .is_some_and(|v| !v.is_finite() || v < 0.0)
        || !["device", "ip"].contains(&location.source.as_str())
    {
        return Err("Некорректные координаты".into());
    }
    Ok(())
}
pub fn parse_ip(v: &Value) -> Result<UserLocation, String> {
    if v["success"] != true {
        return Err("Сервис не смог определить местоположение".into());
    }
    let location = UserLocation {
        lat: v["latitude"].as_f64().ok_or("Нет широты")?,
        lng: v["longitude"].as_f64().ok_or("Нет долготы")?,
        label: v["city"]
            .as_str()
            .filter(|s| !s.is_empty())
            .or_else(|| v["country"].as_str())
            .unwrap_or("По IP")
            .chars()
            .take(120)
            .collect(),
        source: "ip".into(),
        accuracy_m: None,
        updated_at: now(),
    };
    validate(&location)?;
    Ok(location)
}
pub async fn by_ip() -> Result<UserLocation, String> {
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(5))
        .build()
        .map_err(|_| "Не удалось создать запрос геолокации")?;
    let response = client
        .get("https://ipwho.is/?fields=success,latitude,longitude,city,country&lang=ru")
        .send()
        .await
        .map_err(|_| "Геолокация недоступна. Разрешите доступ к местоположению Windows.")?;
    if !response.status().is_success() {
        return Err("Сервис геолокации временно недоступен".into());
    }
    if response.content_length().is_some_and(|n| n > 16384) {
        return Err("Некорректный ответ геолокации".into());
    }
    use futures_util::StreamExt;
    let mut body = Vec::new();
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|_| "Не удалось прочитать геолокацию")?;
        if body.len() + chunk.len() > 16384 {
            return Err("Слишком большой ответ геолокации".into());
        }
        body.extend_from_slice(&chunk);
    }
    let value: Value =
        serde_json::from_slice(&body).map_err(|_| "Некорректный ответ геолокации")?;
    parse_ip(&value)
}
