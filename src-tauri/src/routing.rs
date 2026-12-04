use crate::model::{Routing, Server};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;

const YOUTUBE_DOMAINS: &[&str] = &[
    "youtube.com",
    "youtu.be",
    "youtube-nocookie.com",
    "youtubeeducation.com",
    "googlevideo.com",
    "ytimg.com",
    "yt3.ggpht.com",
    "youtubei.googleapis.com",
    "youtube.googleapis.com",
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Catalog {
    pub schema_version: u32,
    pub version: String,
    pub description: String,
    pub regional_suffixes: Vec<String>,
    pub blocked_suffixes: Vec<String>,
    pub presets: Vec<Value>,
    pub addons: Vec<Value>,
}
impl Default for Catalog {
    fn default() -> Self {
        serde_json::from_str(include_str!("../routing-presets.json")).unwrap()
    }
}
pub fn validate_catalog(c: &Catalog) -> Result<(), String> {
    if c.schema_version != 1 || c.version.len() > 80 || c.description.len() > 1000 {
        return Err("Неизвестный формат маршрутизации".into());
    }
    for list in [&c.regional_suffixes, &c.blocked_suffixes] {
        if list.len() > 20_000 {
            return Err("Слишком большой набор маршрутов".into());
        }
        for d in list {
            validate_domain(d)?;
        }
    }
    Ok(())
}
fn validate_domain(d: &str) -> Result<(), String> {
    if d.is_empty()
        || d.len() > 253
        || d.starts_with('.')
        || d.ends_with('.')
        || !d
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
        || d.split('.')
            .any(|s| s.is_empty() || s.len() > 63 || s.starts_with('-') || s.ends_with('-'))
    {
        return Err("Введите домен без схемы, порта и пути (например example.com)".into());
    }
    Ok(())
}
pub fn validate(r: &Routing) -> Result<(), String> {
    if !matches!(r.tun_stack.as_str(), "system" | "gvisor") {
        return Err("Неизвестный стек TUN".into());
    }
    if !["off", "include", "exclude", "rules"].contains(&r.app_mode.as_str()) || r.apps.len() > 256
    {
        return Err("Некорректный режим или больше 256 приложений".into());
    }
    let mut paths = std::collections::HashSet::new();
    let mut names = std::collections::HashSet::new();
    for app in &r.apps {
        crate::applications::validate_path(&app.path)?;
        if !["proxy", "direct"].contains(&app.action.as_str())
            || app
                .icon
                .as_ref()
                .is_some_and(|i| i.len() > 32768 || !i.starts_with("data:image/png;base64,"))
        {
            return Err("Некорректное действие или значок приложения".into());
        }
        if app.name.len() > 200 || !paths.insert(app.path.to_lowercase()) {
            return Err("Повтор приложения или слишком длинное название".into());
        }
        if app.match_by_name && !names.insert(executable_name(&app.path).to_lowercase()) {
            return Err("Оставьте одно правило по имени для каждого EXE".into());
        }
    }
    if r.app_mode != "off" && r.apps.is_empty() {
        return Err("Выберите хотя бы одно приложение".into());
    }
    if !["smart", "blocked", "global"].contains(&r.preset.as_str()) {
        return Err("Неизвестный режим маршрутизации".into());
    }
    if r.custom.len() > 128 {
        return Err("Максимум 128 собственных правил".into());
    }
    let mut ids = std::collections::HashSet::new();
    for rule in &r.custom {
        if rule.id.len() > 100 || !ids.insert(&rule.id) {
            return Err("Некорректный идентификатор правила".into());
        }
        if !["direct", "proxy", "block"].contains(&rule.action.as_str()) {
            return Err("Неизвестное действие правила".into());
        }
        match rule.kind.as_str() {
            "domain" | "domain_suffix" => validate_domain(&rule.value)?,
            "ip_cidr" => {
                rule.value
                    .parse::<ipnet::IpNet>()
                    .map_err(|_| "Введите подсеть CIDR, например 192.0.2.0/24")?;
            }
            _ => return Err("Неизвестный тип правила".into()),
        }
    }
    Ok(())
}
fn executable_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}
pub struct ConfigInput<'a> {
    pub servers: &'a [Server],
    pub selected: &'a str,
    pub mode: &'a str,
    pub routing: &'a Routing,
    pub catalog: &'a Catalog,
    pub data: &'a Path,
    pub proxy_port: u16,
    pub api_port: u16,
    pub secret: &'a str,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkReport {
    dns: Vec<DnsReport>,
    default_dns: String,
    bootstrap_dns: String,
    ip_strategy: String,
    default_outbound: String,
    route_rules: usize,
    rule_sets: usize,
    lan_direct: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct DnsReport {
    tag: String,
    kind: String,
    server: String,
    via_proxy: bool,
}

pub fn report(config: &Value) -> NetworkReport {
    let string = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    let dns = &config["dns"];
    let route = &config["route"];
    let rules = route["rules"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    NetworkReport {
        dns: dns["servers"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|server| DnsReport {
                tag: string(&server["tag"]),
                kind: string(&server["type"]),
                server: string(&server["server"]),
                via_proxy: server["detour"] == "proxy",
            })
            .collect(),
        default_dns: string(&dns["final"]),
        bootstrap_dns: string(&route["default_domain_resolver"]["server"]),
        ip_strategy: string(&dns["strategy"]),
        default_outbound: string(&route["final"]),
        route_rules: rules.len(),
        rule_sets: route["rule_set"].as_array().map_or(0, Vec::len),
        lan_direct: rules
            .iter()
            .any(|rule| rule["ip_is_private"] == true && rule["outbound"] == "direct"),
    }
}
pub fn build(input: ConfigInput<'_>) -> Result<Value, String> {
    build_with_uplink(input, false)
}

pub fn build_with_uplink(input: ConfigInput<'_>, ipv4_only_uplink: bool) -> Result<Value, String> {
    let ConfigInput {
        servers,
        selected,
        mode,
        routing: r,
        catalog: c,
        data,
        proxy_port: port,
        api_port,
        secret,
    } = input;
    let direct_ipv4 = mode == "tun" && ipv4_only_uplink;
    validate(r)?;
    validate_catalog(c)?;
    if !servers.iter().any(|s| s.id == selected) {
        return Err("Выбранный сервер не найден".into());
    }
    let mut rules = vec![
        json!({"inbound":["tun-in"],"process_name":["aqquma-vpn.exe","AQQUMA VPN.exe","sing-box.exe","sing-box-x86_64-pc-windows-msvc.exe","xray.exe","xray-x86_64-pc-windows-msvc.exe"],"action":"route","outbound":"direct"}),
        json!({"action":"sniff"}),
        json!({"protocol":"dns","action":"hijack-dns"}),
    ];
    let mut dns_rules = vec![];
    rules.push(if r.allow_lan {
        json!({"ip_is_private":true,"action":"route","outbound":"direct"})
    } else {
        json!({"ip_is_private":true,"action":"reject"})
    });
    // Explicit application choices override domain scenarios; DNS and LAN stay system-wide.
    if mode == "tun" && r.app_mode != "off" {
        // An exact path can override the default for executables with the same name.
        for by_name in [false, true] {
            for action in ["proxy", "direct"] {
                let patterns = r
                    .apps
                    .iter()
                    .filter(|a| {
                        a.match_by_name == by_name
                            && action
                                == match r.app_mode.as_str() {
                                    "include" => "proxy",
                                    "exclude" => "direct",
                                    _ => a.action.as_str(),
                                }
                    })
                    .map(|a| {
                        if by_name {
                            format!(
                                r"(?i)[/\\]{}$",
                                escape_process_path(executable_name(&a.path))
                            )
                        } else {
                            format!("(?i)^{}$", escape_process_path(&a.path.replace('/', "\\")))
                        }
                    })
                    .collect::<Vec<_>>();
                if !patterns.is_empty() {
                    rules.push(json!({"inbound":["tun-in"],"process_path_regex":patterns,"action":"route","outbound":action}));
                }
            }
        }
        if r.app_mode == "include" {
            rules.push(json!({"inbound":["tun-in"],"action":"route","outbound":"direct"}));
        }
    }
    // User rules preserve their visible order and take precedence over presets.
    for rule in &r.custom {
        let mut v = json!({});
        v[&rule.kind] = json!([rule.value]);
        if rule.action == "block" {
            v["action"] = json!("reject")
        } else {
            v["action"] = json!("route");
            v["outbound"] = json!(rule.action)
        }
        rules.push(v.clone());
        if rule.kind != "ip_cidr" {
            let mut d = json!({});
            d[&rule.kind] = json!([rule.value]);
            if rule.action == "block" {
                d["action"] = json!("reject")
            } else {
                d["action"] = json!("route");
                d["server"] = json!(if rule.action == "direct" {
                    "bootstrap"
                } else {
                    "secure"
                })
            }
            dns_rules.push(d);
        }
    }
    if r.torrent_direct {
        rules.push(json!({"protocol":"bittorrent","action":"route","outbound":"direct"}));
        if mode == "tun" {
            rules.push(json!({
                "inbound":["tun-in"],
                "process_path_regex":[r"(?i)[/\\](?:qbittorrent|transmission-qt|transmission-daemon|deluge|deluged|utorrent|bittorrent|tixati|bitcomet|biglybt)(?:64)?\.exe$"],
                "action":"route",
                "outbound":"direct"
            }));
        }
    }
    let mut sets = vec![];
    if r.block_ads {
        sets.push(json!({"type":"local","tag":"ads","format":"binary","path":data.join("geosite-category-ads-all.srs")}));
        rules.push(json!({"rule_set":["ads"],"action":"reject"}));
        dns_rules.push(json!({"rule_set":["ads"],"action":"reject"}));
    }
    // Keep YouTube's frontend, API and media on the same exit. HTTP/3 over
    // a UDP relay can stall, so in TUN let the browser fall back to HTTPS/TCP.
    if mode == "tun" {
        rules.push(json!({"inbound":["tun-in"],"network":"udp","port":443,"domain_suffix":YOUTUBE_DOMAINS,"action":"reject","no_drop":true}));
    }
    rules.push(json!({"domain_suffix":YOUTUBE_DOMAINS,"action":"route","outbound":"proxy"}));
    dns_rules.push(json!({"domain_suffix":YOUTUBE_DOMAINS,"action":"route","server":"secure"}));
    if r.preset == "smart" {
        // A browser can still dial a cached AAAA record after reconnecting.
        // Re-resolve the exact HTTPS host without changing the TLS stream.
        if direct_ipv4 {
            for host in [
                "yandex.ru",
                "ya.ru",
                "sso.passport.yandex.ru",
                "passport.yandex.ru",
                "dzen.ru",
            ] {
                rules.push(json!({
                    "type": "logical", "mode": "and", "rules": [
                        {"inbound": ["tun-in"], "network": "tcp", "port": 443, "domain": [host]},
                        {"ip_cidr": ["2000::/3"]}
                    ],
                    "action": "route", "outbound": "direct", "override_address": host
                }));
            }
        }
        for (tag, file) in [
            ("regional-domains", "geosite-category-ru.srs"),
            ("regional-geoip", "geoip-ru.srs"),
        ] {
            sets.push(json!({"type":"local","tag":tag,"format":"binary","path":data.join(file)}));
        }
        rules.push(
            json!({"domain_suffix":c.regional_suffixes,"action":"route","outbound":"direct"}),
        );
        rules.push(json!({"rule_set":["regional-domains","regional-geoip"],"action":"route","outbound":"direct"}));
        dns_rules.push(
            json!({"domain_suffix":c.regional_suffixes,"action":"route","server":"bootstrap"}),
        );
        dns_rules
            .push(json!({"rule_set":["regional-domains"],"action":"route","server":"bootstrap"}));
    } else if r.preset == "blocked" {
        rules.push(json!({"domain_suffix":c.blocked_suffixes,"action":"route","outbound":"proxy"}));
        dns_rules
            .push(json!({"domain_suffix":c.blocked_suffixes,"action":"route","server":"secure"}));
    }
    if direct_ipv4 {
        // Preserve the order of DNS overrides. Only domains assigned to a
        // direct resolver lose AAAA, while VPN exits can still reach IPv6.
        dns_rules = dns_rules
            .into_iter()
            .flat_map(|rule| {
                let ipv4 = if rule["server"] == "bootstrap" {
                    let mut nodata = rule.clone();
                    nodata.as_object_mut().unwrap().remove("server");
                    nodata["query_type"] = json!(["AAAA"]);
                    nodata["action"] = json!("predefined");
                    nodata["rcode"] = json!("NOERROR");
                    Some(nodata)
                } else {
                    None
                };
                [ipv4, Some(rule)].into_iter().flatten()
            })
            .collect();
        if r.preset == "blocked" {
            dns_rules.push(json!({"query_type":["AAAA"],"action":"predefined","rcode":"NOERROR"}));
        }
    }
    let mut direct = json!({"type":"direct","tag":"direct"});
    if direct_ipv4 {
        direct["domain_resolver"] = json!({"server":"bootstrap","strategy":"ipv4_only"});
    }
    let mut outbounds = vec![
        json!({"type":"selector","tag":"proxy","outbounds":servers.iter().map(|s|&s.id).collect::<Vec<_>>(),"default":selected,"interrupt_exist_connections":true}),
        direct,
    ];
    outbounds.extend(servers.iter().map(|s| s.outbound.clone()));
    let mut inbounds =
        vec![json!({"type":"mixed","tag":"mixed-in","listen":"127.0.0.1","listen_port":port})];
    match mode {
        "proxy" | "proxy-only" => {}
        "tun" => {
            inbounds.push(json!({"type":"tun","tag":"tun-in","interface_name":"AQQUMA","address":["172.19.0.1/30","fdfe:dcba:9876::1/126"],"mtu":1500,"auto_route":true,"strict_route":true,"stack":r.tun_stack}));
        }
        _ => return Err("Неизвестный системный режим".into()),
    };
    Ok(json!({
        "log":{"level":"info","timestamp":true},
        // Windows strict TUN blocks plaintext DNS on the physical NIC.
        // The numeric DoH peer bootstraps itself without any DNS lookup.
        "dns":{"servers":[{"type":"https","tag":"bootstrap","server":"1.1.1.1","server_port":443,"path":"/dns-query","tls":{"enabled":true,"server_name":"cloudflare-dns.com"}},{"type":"https","tag":"secure","server":"1.1.1.1","server_port":443,"path":"/dns-query","detour":"proxy"}],"rules":dns_rules,"final":if r.preset=="blocked"{"bootstrap"}else{"secure"},"strategy":"prefer_ipv4"},
        "inbounds":inbounds,"outbounds":outbounds,
        "route":{"rules":rules,"rule_set":sets,"final":if r.preset=="blocked"{"direct"}else{"proxy"},"auto_detect_interface":true,"default_domain_resolver":{"server":"bootstrap","strategy":"prefer_ipv4"}},
        "experimental":{"clash_api":{"external_controller":format!("127.0.0.1:{api_port}"),"secret":secret,"default_mode":"rule"}}
    }))
}
fn escape_process_path(path: &str) -> String {
    let mut out = String::new();
    for c in path.chars() {
        if "\\.^$|?*+()[]{}".contains(c) {
            out.push('\\')
        }
        out.push(c)
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_rule_injection() {
        for value in [
            "https://example.com",
            "example.com/x",
            "*.example.com",
            "a..com",
            "",
        ] {
            assert!(validate_domain(value).is_err())
        }
        assert!(validate_domain("xn--p1ai").is_ok());
    }
    #[test]
    fn preset_order() {
        let s =
            crate::subscription::parse_link("trojan://secret@vpn.example.com:443#Finland").unwrap();
        let mut r = Routing {
            block_ads: true,
            ..Default::default()
        };
        r.custom.push(crate::model::CustomRule {
            id: "1".into(),
            kind: "domain_suffix".into(),
            value: "example.com".into(),
            action: "direct".into(),
        });
        let c = build(ConfigInput {
            servers: std::slice::from_ref(&s),
            selected: &s.id,
            mode: "tun",
            routing: &r,
            catalog: &Catalog::default(),
            data: Path::new("data"),
            proxy_port: 18080,
            api_port: 19090,
            secret: "secret",
        })
        .unwrap();
        assert!(c["route"]["rules"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["domain_suffix"][0] == "example.com"));
        assert_eq!(c["inbounds"][1]["strict_route"], true);
        assert_eq!(c["route"]["final"], "proxy");
        let dns = c["dns"]["servers"].as_array().unwrap();
        let bootstrap = dns.iter().find(|dns| dns["tag"] == "bootstrap").unwrap();
        assert_eq!(bootstrap["type"], "https");
        assert_eq!(bootstrap["server_port"], 443);
        assert!(bootstrap.get("detour").is_none());
        assert!(c["dns"]["rules"].as_array().unwrap().iter().any(|rule| {
            rule["server"] == "bootstrap"
                && rule["domain_suffix"]
                    .as_array()
                    .is_some_and(|domains| domains.contains(&json!("ru")))
        }));
        r.preset = "blocked".into();
        let c = build(ConfigInput {
            servers: std::slice::from_ref(&s),
            selected: &s.id,
            mode: "proxy",
            routing: &r,
            catalog: &Catalog::default(),
            data: Path::new("data"),
            proxy_port: 18080,
            api_port: 19090,
            secret: "secret",
        })
        .unwrap();
        assert_eq!(c["route"]["final"], "direct");
    }

    #[test]
    fn youtube_uses_one_exit_and_dns_before_regional_rules() {
        let mut old = Catalog::default();
        old.blocked_suffixes.retain(|d| d == "youtube.com");
        let s = crate::subscription::parse_link("trojan://fixture@vpn.example.com:443#Fixture")
            .unwrap();
        for mode in ["tun", "proxy"] {
            for preset in ["smart", "blocked", "global"] {
                let config = build(ConfigInput {
                    servers: std::slice::from_ref(&s),
                    selected: &s.id,
                    mode,
                    routing: &Routing {
                        preset: preset.into(),
                        ..Default::default()
                    },
                    catalog: &old,
                    data: Path::new("unused"),
                    proxy_port: 18080,
                    api_port: 19090,
                    secret: "fixture",
                })
                .unwrap();
                let routing = config["route"]["rules"].as_array().unwrap();
                let domains = json!(YOUTUBE_DOMAINS);
                let proxy = routing
                    .iter()
                    .position(|rule| {
                        rule["domain_suffix"] == domains && rule["outbound"] == "proxy"
                    })
                    .unwrap();
                let udp = routing
                    .iter()
                    .position(|rule| rule["domain_suffix"] == domains && rule["network"] == "udp");
                assert_eq!(udp.is_some(), mode == "tun");
                if let Some(udp) = udp {
                    assert!(udp < proxy);
                    assert_eq!(routing[udp]["port"], 443);
                    assert_eq!(routing[udp]["inbound"], json!(["tun-in"]));
                }
                assert_eq!(config["dns"]["rules"][0]["domain_suffix"], domains);
                assert_eq!(config["dns"]["rules"][0]["server"], "secure");
                if preset == "smart" {
                    assert!(routing
                        .iter()
                        .skip(proxy)
                        .any(|rule| rule["rule_set"][0] == "regional-domains"));
                }
            }
        }
    }
}
