use serde::Serialize;
use std::{
    collections::{HashMap, VecDeque},
    net::{IpAddr, SocketAddr},
};

const CAPACITY: usize = 256;
type Key = (u64, u64);

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub session: u64,
    pub id: u64,
    pub time: u64,
    pub domain: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub destination: Option<SocketAddr>,
    pub port: Option<u16>,
    pub path: Option<&'static str>,
    pub transport: Option<&'static str>,
    pub rule: Option<u16>,
    pub error: Option<&'static str>,
    pub http_status: Option<u16>,
}

#[derive(Default)]
pub struct Journal {
    entries: HashMap<Key, Entry>,
    order: VecDeque<Key>,
}

impl Journal {
    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.order
            .iter()
            .rev()
            .filter_map(|key| self.entries.get(key))
    }

    pub fn report(&self) -> Vec<Entry> {
        self.entries()
            .cloned()
            .map(|mut entry| {
                entry.destination = None;
                entry
            })
            .collect()
    }

    pub fn record(&mut self, time: u64, session: u64, line: &str) {
        let Some((id, message)) = log_message(line) else {
            return;
        };
        let key = (session, id);
        let mut entry = self.entries.get(&key).cloned().unwrap_or_else(|| Entry {
            time,
            session,
            id,
            ..Entry::default()
        });

        if let Some((transport, target)) = endpoint(message) {
            let (domain, address, port) = destination(target);
            if entry.domain.is_none() {
                entry.domain = domain;
            }
            if entry.port.is_none() {
                entry.port = port;
                entry.destination = address;
            }
            if let Some(transport) = transport {
                entry.transport = Some(transport);
                entry.path.get_or_insert(if transport == "direct" {
                    "direct"
                } else {
                    "proxy"
                });
            }
        } else if let Some((_, rest)) = message.split_once(", domain: ") {
            if message.starts_with("router: sniffed ") {
                entry.domain = public_domain(rest.split(',').next().unwrap_or_default());
            }
        } else if let Some((rule, action)) = route_action(message) {
            entry.rule = Some(rule);
            if action.starts_with("reject") {
                entry.path = Some("block");
                entry.error = Some("rule_rejected");
            } else if action.starts_with("route(") {
                entry.path = Some(if action == "route(direct)" {
                    "direct"
                } else {
                    "proxy"
                });
            }
        } else if let Some(rest) = message.strip_prefix("dns: exchange failed for ") {
            entry.domain = rest.split_whitespace().find_map(public_domain);
            entry.path = Some("dns");
            entry.error = Some(classify_error(message));
        } else if line.contains("ERROR") || line.contains("FATAL") {
            entry.error = Some(classify_error(message));
        } else {
            return;
        }
        if entry.domain.is_none()
            && entry.destination.is_none()
            && entry.error.is_none()
            && !self.entries.contains_key(&key)
        {
            return;
        }
        if self.entries.insert(key, entry).is_none() {
            if self.order.len() == CAPACITY {
                if let Some(old) = self.order.pop_front() {
                    self.entries.remove(&old);
                }
            }
            self.order.push_back(key);
        }
    }
}

#[tauri::command]
pub async fn get_connection_log(
    state: tauri::State<'_, crate::AppState>,
) -> Result<Vec<Entry>, String> {
    Ok(state
        .engine
        .lock()
        .await
        .connection_log
        .entries()
        .cloned()
        .collect())
}

#[tauri::command]
pub async fn clear_connection_log(state: tauri::State<'_, crate::AppState>) -> Result<(), String> {
    state.engine.lock().await.connection_log = Journal::default();
    Ok(())
}

fn log_message(line: &str) -> Option<(u64, &str)> {
    line.match_indices("] ").find_map(|(end, _)| {
        let (_, prefix) = line[..end].rsplit_once('[')?;
        let (id, _) = prefix.split_once(' ')?;
        Some((id.parse().ok()?, line[end + 2..].trim_end()))
    })
}

fn endpoint(message: &str) -> Option<(Option<&'static str>, &str)> {
    if message.starts_with("inbound/") {
        let (_, target) = message
            .split_once(" connection to ")
            .or_else(|| message.split_once(" packet connection to "))?;
        return Some((None, target));
    }
    let (source, target) = message
        .split_once("]: outbound connection to ")
        .or_else(|| message.split_once("]: outbound packet connection to "))?;
    let kind = source.strip_prefix("outbound/")?.split('[').next()?;
    let transport = match kind {
        "direct" => "direct",
        "socks" => "socks",
        "vless" => "vless",
        "vmess" => "vmess",
        "trojan" => "trojan",
        "hysteria2" => "hysteria2",
        "shadowsocks" => "shadowsocks",
        _ => "other",
    };
    Some((Some(transport), target))
}

fn destination(target: &str) -> (Option<String>, Option<SocketAddr>, Option<u16>) {
    if let Ok(address) = target.parse::<SocketAddr>() {
        return (None, Some(address), Some(address.port()));
    }
    if let Some((host, port)) = target.rsplit_once(':') {
        return (public_domain(host), None, port.parse().ok());
    }
    (public_domain(target), None, None)
}

fn public_domain(value: &str) -> Option<String> {
    let value = value.trim_end_matches(['.', ':']);
    if value.len() > 253
        || !value.contains('.')
        || !value.bytes().any(|b| b.is_ascii_alphabetic())
        || value.parse::<IpAddr>().is_ok()
    {
        return None;
    }
    if value.split('.').all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    }) {
        return Some(value.to_ascii_lowercase());
    }
    None
}

fn route_action(message: &str) -> Option<(u16, &str)> {
    let rest = message
        .strip_prefix("router: match[")
        .or_else(|| message.strip_prefix("router: pre-match["))?;
    let (rule, _) = rest.split_once(']')?;
    let (_, action) = rest.rsplit_once(" => ")?;
    Some((rule.parse().ok()?, action))
}

pub fn classify_error(message: &str) -> &'static str {
    let line = message.to_ascii_lowercase();
    if line.contains("reset") || line.contains("forcibly closed") || line.contains("10054") {
        "connection_reset"
    } else if line.contains("timeout")
        || line.contains("deadline exceeded")
        || line.contains("timed out")
    {
        if line.starts_with("dns:") {
            "dns_timeout"
        } else {
            "timeout"
        }
    } else if line.contains("refused") || line.contains("10061") {
        "connection_refused"
    } else if line.contains("certificate") {
        "certificate_error"
    } else if line.contains("handshake") || line.contains("initialize vision") {
        "handshake_error"
    } else if line.contains("network is unreachable")
        || line.contains("no route")
        || line.contains("10051")
    {
        "network_unreachable"
    } else if line.contains("reject") {
        "rule_rejected"
    } else if line.starts_with("dns:") || line.contains("no such host") {
        "dns_error"
    } else if line.contains("unexpected eof") || line.ends_with(": eof") {
        "closed"
    } else {
        "other_error"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_a_tun_attempt_by_session_and_hides_addresses_on_export() {
        let mut journal = Journal::default();
        for line in [
            "INFO[0001] [9 0ms] inbound/tun[tun-in]: inbound connection to 192.0.2.3:443",
            "DEBUG [9 2ms] router: sniffed protocol: tls, domain: www.youtube.com",
            "DEBUG [9 2ms] router: match[7] domain_suffix=youtube.com => route(proxy)",
            "INFO [9 2ms] outbound/hysteria2[private-id]: outbound connection to www.youtube.com:443",
            "ERROR [9 5ms] connection: read failed: an existing connection was forcibly closed",
        ] {
            journal.record(1, 2, line);
        }
        journal.record(
            4,
            3,
            "ERROR [9 1ms] dns: exchange failed for A yandex.ru. IN A: i/o timeout",
        );
        let rows: Vec<_> = journal.entries().collect();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].error, Some("dns_timeout"));
        assert_eq!(rows[0].domain.as_deref(), Some("yandex.ru"));
        assert_eq!(rows[1].transport, Some("hysteria2"));
        assert_eq!(rows[1].domain.as_deref(), Some("www.youtube.com"));
        assert_eq!(rows[1].rule, Some(7));
        assert_eq!(rows[1].error, Some("connection_reset"));
        let exported = serde_json::to_string(&journal.report()).unwrap();
        assert!(!exported.contains("192.0.2.3"));
        assert!(!exported.contains("private-id"));
    }
}
