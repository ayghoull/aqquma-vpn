//! Optional public metadata. Failure leaves metrics unknown, never fabricated.
use crate::{model::Server, subscription};
use serde::Deserialize;
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Status {
    schema_version: u32,
    nodes: Vec<Node>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Node {
    host: String,
    port: u16,
    load_percent: Option<u8>,
    country: Option<String>,
    city: Option<String>,
    latitude: Option<f64>,
    longitude: Option<f64>,
}
pub async fn update(servers: &mut [Server]) {
    for server in servers.iter_mut() {
        server.load = None;
    }
    let Ok(client) = subscription::http_client() else {
        return;
    };
    let response = client
        .get("https://aqquma.online/desktop/status-v1.json")
        .timeout(std::time::Duration::from_secs(3))
        .send()
        .await;
    let Ok(response) = response else { return };
    if !response.status().is_success() {
        return;
    }
    let Ok(body) = subscription::bounded_body(response).await else {
        return;
    };
    let Ok(status) = serde_json::from_slice::<Status>(&body) else {
        return;
    };
    if status.schema_version != 1 || status.nodes.len() > 1024 {
        return;
    }
    for server in servers {
        let host = server.outbound["server"].as_str().unwrap_or("");
        let port = server.outbound["server_port"].as_u64().unwrap_or(0);
        if let Some(n) = status
            .nodes
            .iter()
            .find(|n| n.host.eq_ignore_ascii_case(host) && n.port as u64 == port)
        {
            server.load = n.load_percent.filter(|p| *p <= 100);
            if let (Some(lat), Some(lng)) = (n.latitude, n.longitude) {
                if lat.is_finite()
                    && lng.is_finite()
                    && (-90.0..=90.0).contains(&lat)
                    && (-180.0..=180.0).contains(&lng)
                {
                    server.lat = lat;
                    server.lng = lng;
                }
            }
            if let Some(c) = &n.country {
                if c.len() == 2 && c.bytes().all(|b| b.is_ascii_uppercase()) {
                    server.country = c.clone();
                }
            }
            if let Some(c) = &n.city {
                server.city = c.chars().filter(|c| !c.is_control()).take(80).collect();
            }
        }
    }
}
