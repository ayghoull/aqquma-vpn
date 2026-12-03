//! Import a narrow subset of Xray's client schema into private, normalized nodes.
//! A provider configuration is never used as a process configuration.
use super::{make_server, validate_host, Server};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::net::IpAddr;

const INVALID: &str = "Некорректный или неподдерживаемый JSON-профиль";
const MAX_MEMBERS: usize = 32;
const AUTO_KEY: &str = "aqquma:provider:leastLoad";
type Checked<T> = Result<T, &'static str>;

pub(super) fn profiles(body: &str) -> Result<(Vec<Server>, Vec<String>), String> {
    let value: Value = serde_json::from_str(body).map_err(|_| INVALID)?;
    let profiles = value
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_else(|| std::slice::from_ref(&value));
    if profiles.len() > 128 {
        return Err("В подписке больше 128 серверов".into());
    }
    let mut servers = Vec::new();
    let mut seen = HashSet::new();
    let mut warnings = Vec::new();
    for (index, profile) in profiles.iter().enumerate() {
        let mut skipped = 0;
        match profile_server(profile, &mut skipped) {
            Ok(server) if seen.insert(server.id.clone()) => servers.push(server),
            Ok(_) => (),
            Err(_) => warnings.push(format!("Профиль {}: {}", index + 1, INVALID)),
        }
        if skipped > 0 {
            warnings.push(format!(
                "Профиль {}: пропущено узлов Авто: {skipped}",
                index + 1
            ));
        }
    }
    servers.sort_by_key(|server| !server.is_auto);
    Ok((servers, warnings))
}

fn profile_server(profile: &Value, skipped: &mut usize) -> Checked<Server> {
    let name = string(&profile["remarks"], 100)?;
    let outbounds = profile["outbounds"]
        .as_array()
        .filter(|v| !v.is_empty() && v.len() <= MAX_MEMBERS + 2)
        .ok_or(INVALID)?;
    // Some provider templates also emit a selector with a null strategy
    // for each standalone node. It does not define an automatic group.
    let has_strategy = profile["routing"]["balancers"]
        .as_array()
        .is_some_and(|balancers| {
            balancers
                .iter()
                .any(|balancer| !balancer["strategy"].is_null())
        });
    if has_strategy || !profile["burstObservatory"].is_null() {
        return auto(profile, outbounds, name, skipped);
    }
    // A standalone profile must have exactly one proxy. Provider-supplied utility
    // outbounds and routing rules have no role in the application's routing.
    let mut candidates = outbounds.iter().filter(|o| {
        !matches!(
            o["protocol"].as_str(),
            Some("freedom" | "blackhole" | "dns")
        )
    });
    let o = node(candidates.next().ok_or(INVALID)?)?;
    if candidates.next().is_some() {
        return Err(INVALID);
    }
    let key = json!([name, o]).to_string();
    Ok(make_server(&key, name, o))
}

fn string(value: &Value, max: usize) -> Checked<&str> {
    value
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= max && !s.chars().any(char::is_control))
        .ok_or(INVALID)
}
fn keys(value: &Value, allowed: &[&str]) -> Checked<()> {
    if value
        .as_object()
        .is_some_and(|o| o.keys().all(|k| allowed.contains(&k.as_str())))
    {
        Ok(())
    } else {
        Err(INVALID)
    }
}
fn one(value: &Value) -> Checked<&Value> {
    value
        .as_array()
        .filter(|a| a.len() == 1)
        .map(|a| &a[0])
        .ok_or(INVALID)
}
fn host(value: &Value) -> Checked<String> {
    let text = string(value, 253)?;
    let text = text.trim_end_matches('.');
    let host = match text.parse::<IpAddr>() {
        Ok(IpAddr::V4(v)) => url::Host::Ipv4(v),
        Ok(IpAddr::V6(v)) => url::Host::Ipv6(v),
        Err(_) => url::Host::parse(text).map_err(|_| INVALID)?,
    };
    let address = match host {
        url::Host::Ipv6(v) => v
            .to_ipv4_mapped()
            .map_or_else(|| v.to_string(), |v| v.to_string()),
        url::Host::Ipv4(v) => v.to_string(),
        url::Host::Domain(d) => {
            if !d.contains('.')
                || d.ends_with(".localhost")
                || d.ends_with(".local")
                || d.ends_with(".internal")
                || !d.split('.').all(|label| {
                    !label.is_empty()
                        && label.len() <= 63
                        && !label.starts_with('-')
                        && !label.ends_with('-')
                        && label
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
                })
            {
                return Err(INVALID);
            }
            d
        }
    };
    validate_host(&address).map_err(|_| INVALID)?;
    Ok(address)
}
fn port(v: &Value) -> Checked<u64> {
    v.as_u64()
        .filter(|n| (1..=65535).contains(n))
        .ok_or(INVALID)
}

fn node(raw: &Value) -> Checked<Value> {
    keys(
        raw,
        &["tag", "protocol", "settings", "streamSettings", "mux"],
    )?;
    if let Some(mux) = raw.get("mux") {
        if mux["enabled"] != false {
            return Err(INVALID);
        }
    }
    let settings = &raw["settings"];
    let stream = &raw["streamSettings"];
    keys(
        stream,
        &[
            "network",
            "security",
            "realitySettings",
            "tlsSettings",
            "hysteriaSettings",
            "xhttpSettings",
        ],
    )?;
    let network = stream["network"].as_str().ok_or(INVALID)?;
    let mut o = match (raw["protocol"].as_str(), network) {
        (Some("vless"), "tcp" | "raw" | "xhttp") => {
            keys(settings, &["vnext"])?;
            let peer = one(&settings["vnext"])?;
            keys(peer, &["address", "port", "users"])?;
            let user = one(&peer["users"])?;
            keys(user, &["id", "encryption", "flow", "level", "email"])?;
            let uuid = uuid::Uuid::parse_str(string(&user["id"], 36)?).map_err(|_| INVALID)?;
            if user.get("encryption").is_some_and(|v| v != "none") {
                return Err(INVALID);
            }
            let mut outbound = json!({"type":"vless","server":host(&peer["address"])?,"server_port":port(&peer["port"])?,"uuid":uuid.to_string(),"packet_encoding":"xudp"});
            if let Some(flow) = user.get("flow") {
                if flow == "xtls-rprx-vision" {
                    outbound["flow"] = flow.clone();
                } else if flow != "" {
                    return Err(INVALID);
                }
            }
            if network == "xhttp" {
                let x = &stream["xhttpSettings"];
                keys(x, &["host", "path", "mode"])?;
                let path = x
                    .get("path")
                    .map(|v| string(v, 2048))
                    .transpose()?
                    .unwrap_or("/");
                if !path.starts_with('/') {
                    return Err(INVALID);
                }
                let mode = x["mode"].as_str().unwrap_or("auto");
                if !matches!(mode, "auto" | "stream-up" | "packet-up" | "stream-one") {
                    return Err(INVALID);
                }
                let h = match x.get("host") {
                    None => String::new(),
                    Some(v) if v == "" => String::new(),
                    Some(v) => host(v)?,
                };
                outbound["transport"] = json!({"type":"xhttp","path":path,"host":h,"mode":mode});
            }
            outbound
        }
        (Some("hysteria"), "hysteria") => {
            keys(settings, &["address", "port", "version"])?;
            let hy = &stream["hysteriaSettings"];
            keys(hy, &["version", "auth"])?;
            if settings["version"] != 2 || hy["version"] != 2 || stream["security"] != "tls" {
                return Err(INVALID);
            }
            json!({"type":"hysteria2","server":host(&settings["address"])?,"server_port":port(&settings["port"])?,"password":string(&hy["auth"],4096)?})
        }
        _ => return Err(INVALID),
    };
    o["tls"] = security(stream, &o["server"], network)?;
    Ok(o)
}
fn security(stream: &Value, address: &Value, network: &str) -> Checked<Value> {
    let (settings, reality) = match stream["security"].as_str() {
        Some("tls") => (&stream["tlsSettings"], false),
        Some("reality") if network != "hysteria" => (&stream["realitySettings"], true),
        _ => return Err(INVALID),
    };
    if reality {
        keys(
            settings,
            &[
                "serverName",
                "fingerprint",
                "publicKey",
                "password",
                "shortId",
                "show",
                "spiderX",
            ],
        )?;
        if settings.get("spiderX").is_some_and(|v| v != "/" && v != "") {
            return Err(INVALID);
        }
    } else {
        keys(
            settings,
            &["serverName", "alpn", "fingerprint", "allowInsecure"],
        )?;
        if settings.get("allowInsecure").is_some_and(|v| v != false) {
            return Err(INVALID);
        }
    }
    let mut tls =
        json!({"enabled":true,"server_name":host(settings.get("serverName").unwrap_or(address))?});
    if let Some(fp) = settings.get("fingerprint") {
        let fp = string(fp, 32)?;
        if network == "hysteria"
            || !matches!(
                fp,
                "chrome"
                    | "firefox"
                    | "safari"
                    | "ios"
                    | "android"
                    | "edge"
                    | "360"
                    | "qq"
                    | "random"
                    | "randomized"
            )
        {
            return Err(INVALID);
        }
        tls["utls"] = json!({"enabled":true,"fingerprint":fp});
    }
    if let Some(value) = settings.get("alpn") {
        let list = value
            .as_array()
            .filter(|v| !v.is_empty() && v.len() <= 8)
            .ok_or(INVALID)?;
        if !list
            .iter()
            .all(|v| matches!(v.as_str(), Some("h3" | "h2" | "http/1.1")))
        {
            return Err(INVALID);
        }
        tls["alpn"] = value.clone();
    }
    if reality {
        let key = string(
            settings.get("password").unwrap_or(&settings["publicKey"]),
            44,
        )?;
        if URL_SAFE_NO_PAD
            .decode(key)
            .ok()
            .is_none_or(|k| k.len() != 32)
        {
            return Err(INVALID);
        }
        let sid = settings["shortId"].as_str().unwrap_or("");
        if sid.len() > 16 || sid.len() % 2 != 0 || !sid.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(INVALID);
        }
        tls["reality"] = json!({"enabled":true,"public_key":key,"short_id":sid});
    }
    Ok(tls)
}
fn selectors(v: &Value) -> Checked<Vec<&str>> {
    v.as_array()
        .filter(|a| !a.is_empty() && a.len() <= MAX_MEMBERS)
        .ok_or(INVALID)?
        .iter()
        .map(|p| string(p, 100))
        .collect()
}
fn seconds(v: Option<&Value>, default: u64, max: u64, min: u64) -> Checked<String> {
    let n = match v {
        None => default,
        Some(v) => string(v, 8)?
            .strip_suffix('s')
            .and_then(|v| v.parse().ok())
            .ok_or(INVALID)?,
    };
    if !(min..=max).contains(&n) {
        return Err(INVALID);
    }
    Ok(format!("{n}s"))
}
fn auto(profile: &Value, outbounds: &[Value], name: &str, skipped: &mut usize) -> Checked<Server> {
    let balancer = one(&profile["routing"]["balancers"])?;
    if balancer["strategy"]["type"] != "leastLoad" {
        return Err(INVALID);
    }
    let strategy = &balancer["strategy"]["settings"];
    if !strategy.is_null() {
        keys(strategy, &["maxRTT", "expected", "tolerance"])?;
    }
    let prefixes = selectors(&balancer["selector"])?;
    let observer = &profile["burstObservatory"];
    let observed = selectors(&observer["subjectSelector"])?;
    let mut tags = HashSet::new();
    let mut members = Vec::new();
    let mut fallback = 0;
    for o in outbounds {
        let Some(tag) = o["tag"]
            .as_str()
            .filter(|t| !t.is_empty() && t.len() <= 100)
        else {
            continue;
        };
        if !prefixes.iter().any(|prefix| tag.starts_with(prefix))
            || !observed.iter().any(|prefix| tag.starts_with(prefix))
        {
            continue;
        }
        if !tags.insert(tag) {
            return Err(INVALID);
        }
        match node(o) {
            Ok(member) => {
                if balancer["fallbackTag"] == tag {
                    fallback = members.len();
                }
                members.push(member);
            }
            Err(_) => *skipped += 1,
        }
    }
    if members.is_empty() || members.len() > MAX_MEMBERS {
        return Err(INVALID);
    }
    let ping = observer["pingConfig"].as_object().ok_or(INVALID)?;
    let sampling = ping
        .get("sampling")
        .map(|v| v.as_u64().filter(|n| (1..=10).contains(n)).ok_or(INVALID))
        .transpose()?
        .unwrap_or(3);
    let ping = json!({"destination":"https://connectivitycheck.gstatic.com/generate_204","httpMethod":"GET","interval":seconds(ping.get("interval"),10,600,5)?,"timeout":seconds(ping.get("timeout"),5,30,1)?,"sampling":sampling});
    let expected = strategy
        .get("expected")
        .map(|v| {
            v.as_u64()
                .filter(|n| (1..=MAX_MEMBERS as u64).contains(n))
                .ok_or(INVALID)
        })
        .transpose()?
        .unwrap_or(1);
    let tolerance = strategy
        .get("tolerance")
        .map(|v| {
            v.as_f64()
                .filter(|n| (0.0..=1.0).contains(n))
                .ok_or(INVALID)
        })
        .transpose()?
        .unwrap_or(0.0);
    let settings = json!({"maxRTT":seconds(strategy.get("maxRTT"),5,60,1)?,"expected":expected.min(members.len() as u64),"tolerance":tolerance});
    let mut server = make_server(
        AUTO_KEY,
        name,
        json!({"type":"socks","server":"127.0.0.1","server_port":1,"version":"5"}),
    );
    server.is_auto = true;
    server.country = "??".into();
    server.city = String::new();
    server.lat = 0.0;
    server.lng = 0.0;
    server.protocol = "Авто".into();
    server.latency_kind = "proxy".into();
    server.xray_group =
        json!({"members":members,"fallback":fallback,"strategy":settings,"ping":ping});
    Ok(server)
}
