//! All network authority checks live in Rust, never in the WebView.
use crate::model::{now, Server, Subscription};
use base64::{
    engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD},
    Engine,
};
use futures_util::StreamExt;
use percent_encoding::percent_decode_str;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, time::Duration};
use url::Url;

pub const SUB_HOST: &str = "sub.aqquma.online";
pub const MAX_BODY: usize = 2 * 1024 * 1024;
pub fn validate_url(raw: &str) -> Result<Url, String> {
    if raw.len() > 2048 {
        return Err("Ссылка слишком длинная".into());
    }
    let u = Url::parse(raw.trim()).map_err(|_| "Вставьте HTTPS-ссылку подписки AQQUMA VPN")?;
    if u.scheme() != "https"
        || u.host_str() != Some(SUB_HOST)
        || u.port_or_known_default() != Some(443)
        || !u.username().is_empty()
        || u.password().is_some()
        || u.query().is_some()
        || u.fragment().is_some()
    {
        return Err("Принимаются только подписки https://sub.aqquma.online. Сторонние ссылки и отдельные ключи не поддерживаются.".into());
    }
    let p = u
        .path()
        .strip_prefix("/sub/")
        .unwrap_or(u.path().trim_start_matches('/'));
    if !(16..=256).contains(&p.len())
        || !p
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err("В ссылке нет корректного персонального кода AQQUMA".into());
    }
    Ok(u)
}
pub fn http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .https_only(true)
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(20))
        .connect_timeout(Duration::from_secs(8))
        .build()
        .map_err(|_| "Не удалось создать HTTPS-клиент".into())
}
pub async fn bounded_body(r: reqwest::Response) -> Result<Vec<u8>, String> {
    if r.content_length().is_some_and(|n| n > MAX_BODY as u64) {
        return Err("Ответ сервера слишком большой".into());
    }
    let mut out = Vec::new();
    let mut stream = r.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|_| "Соединение с AQQUMA прервано")?;
        if out.len() + chunk.len() > MAX_BODY {
            return Err("Ответ сервера слишком большой".into());
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}
pub async fn fetch(raw: &str, device: &str) -> Result<Subscription, String> {
    let url = validate_url(raw)?;
    let response = http_client()?
        .get(url)
        .header("User-Agent", "AQQUMA/0.1 (Windows; sing-box)")
        .header("Accept", "text/plain")
        .header("X-Hwid", device)
        .header("X-Device-Id", device)
        .header("X-Device-OS", "Windows")
        .header("X-Device-Name", "AQQUMA Desktop")
        .header("X-Client", "AQQUMA")
        .send()
        .await
        .map_err(|_| "Не удалось загрузить подписку. Проверьте интернет и доступность AQQUMA.")?;
    if response.status().is_redirection() {
        return Err(
            "Сервер перенаправляет запрос. Для безопасности перенаправления запрещены.".into(),
        );
    }
    if !response.status().is_success() {
        return Err(match response.status().as_u16() {
            403 => "Подписка истекла, приостановлена или исчерпана квота",
            404 => "Подписка не найдена",
            _ => "Сервер AQQUMA временно недоступен",
        }
        .into());
    }
    if response.headers().contains_key("x-subscription-error") {
        return Err(
            "Сервер не разрешил доступ этому устройству. Проверьте лимит устройств в кабинете."
                .into(),
        );
    }
    let title = response
        .headers()
        .get("profile-title")
        .and_then(|h| h.to_str().ok())
        .unwrap_or("AQQUMA VPN");
    let title = if let Some(b) = title.strip_prefix("base64:") {
        String::from_utf8(decode64(b)?).map_err(|_| "Некорректное название профиля")?
    } else {
        title.into()
    };
    if !title.to_uppercase().contains("AQQUMA") {
        return Err("Сервер вернул профиль без названия AQQUMA".into());
    }
    let info = response
        .headers()
        .get("subscription-userinfo")
        .and_then(|h| h.to_str().ok())
        .ok_or("Сервер не передал сведения о подписке")?
        .to_owned();
    let body = bounded_body(response).await?;
    parse(
        &String::from_utf8(body).map_err(|_| "Ответ подписки не является UTF-8")?,
        &title,
        &info,
    )
}
fn decode64(s: &str) -> Result<Vec<u8>, String> {
    let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    for e in [&STANDARD, &STANDARD_NO_PAD, &URL_SAFE, &URL_SAFE_NO_PAD] {
        if let Ok(v) = e.decode(&s) {
            return Ok(v);
        }
    }
    Err("Некорректная кодировка подписки".into())
}
fn decode(s: &str) -> String {
    percent_decode_str(s)
        .decode_utf8_lossy()
        .chars()
        .filter(|c| !c.is_control())
        .take(100)
        .collect()
}
fn credential(s: &str) -> Result<String, String> {
    let v = percent_decode_str(s)
        .decode_utf8()
        .map_err(|_| "Некорректная кодировка учётных данных")?;
    if v.is_empty() || v.len() > 4096 || v.chars().any(char::is_control) {
        return Err("Некорректная длина или формат учётных данных".into());
    }
    Ok(v.into_owned())
}
pub fn parse(body: &str, title: &str, info: &str) -> Result<Subscription, String> {
    let fields: HashMap<&str, u64> = info
        .split(';')
        .filter_map(|p| {
            let (k, v) = p.trim().split_once('=')?;
            Some((k.trim(), v.trim().parse().ok()?))
        })
        .collect();
    let upload = *fields
        .get("upload")
        .ok_or("Некорректная статистика трафика")?;
    let download = *fields
        .get("download")
        .ok_or("Некорректная статистика трафика")?;
    let total = *fields.get("total").ok_or("Некорректный лимит трафика")?;
    let expire = fields.get("expire").copied().filter(|t| *t > 0);
    if expire.is_some_and(|t| t <= now()) {
        return Err("Срок подписки истёк".into());
    }
    if total > 0 && upload.saturating_add(download) >= total {
        return Err("Трафик подписки исчерпан".into());
    }
    let raw = if body.contains("://") {
        body.to_owned()
    } else {
        String::from_utf8(decode64(body)?).map_err(|_| "Некорректный список серверов")?
    };
    let mut servers = vec![];
    let mut warnings = vec![];
    let mut seen = std::collections::HashSet::new();
    for (index, line) in raw.lines().filter(|s| !s.trim().is_empty()).enumerate() {
        if index >= 128 {
            return Err("В подписке больше 128 серверов".into());
        }
        match parse_link(line.trim()) {
            Ok(s) => {
                if seen.insert(s.id.clone()) {
                    servers.push(s);
                }
            }
            Err(reason) => warnings.push(format!("Профиль {}: {}", index + 1, reason)),
        }
    }
    if servers.is_empty() {
        return Err("В подписке нет совместимых серверов. Нужны VLESS, VMess, Trojan, Shadowsocks или Hysteria2; XHTTP обрабатывает встроенный Xray.".into());
    }
    Ok(Subscription {
        title: decode(title),
        upload,
        download,
        total,
        expire,
        updated_at: now(),
        warnings,
        servers,
    })
}
fn tls(u: &Url, q: &HashMap<String, String>) -> Result<Value, String> {
    if q.get("allowInsecure")
        .is_some_and(|v| v == "1" || v == "true")
        || q.get("insecure").is_some_and(|v| v == "1" || v == "true")
    {
        return Err("Профили с отключённой проверкой TLS запрещены".into());
    }
    let security = q
        .get("security")
        .map(String::as_str)
        .unwrap_or(if u.scheme() == "vless" { "none" } else { "tls" });
    if !["none", "tls", "reality"].contains(&security) {
        return Err("Неизвестный тип защиты транспорта".into());
    }
    if security == "none" {
        return Ok(Value::Null);
    }
    let mut t = json!({"enabled":true,"server_name":q.get("sni").or_else(||q.get("peer")).map(String::as_str).unwrap_or(u.host_str().unwrap_or(""))});
    if let Some(alpn) = q.get("alpn") {
        t["alpn"] = json!(alpn.split(',').collect::<Vec<_>>())
    }
    if let Some(fp) = q.get("fp") {
        t["utls"] = json!({"enabled":true,"fingerprint":fp})
    }
    if security == "reality" {
        let key = q
            .get("pbk")
            .filter(|v| !v.is_empty())
            .ok_or("У REALITY отсутствует публичный ключ")?;
        t["reality"] = json!({"enabled":true,"public_key":key,"short_id":q.get("sid").map(String::as_str).unwrap_or("")});
    }
    Ok(t)
}
fn transport(q: &HashMap<String, String>) -> Result<Value, String> {
    let kind = q.get("type").map(String::as_str).unwrap_or("tcp");
    let p = q.get("path").map(String::as_str).unwrap_or("/");
    match kind {
        "tcp" | "none" => Ok(Value::Null),
        "ws" => Ok(
            json!({"type":"ws","path":p,"headers":{"Host":q.get("host").map(String::as_str).unwrap_or("")}}),
        ),
        "grpc" => Ok(
            json!({"type":"grpc","service_name":q.get("serviceName").map(String::as_str).unwrap_or("")}),
        ),
        "httpupgrade" => Ok(
            json!({"type":"httpupgrade","path":p,"host":q.get("host").map(String::as_str).unwrap_or("")}),
        ),
        "h2" | "http" => Ok(
            json!({"type":"http","path":p,"host":q.get("host").map(|h|h.split(',').collect::<Vec<_>>()).unwrap_or_default()}),
        ),
        "xhttp" | "splithttp" => {
            let mode = q.get("mode").map(String::as_str).unwrap_or("auto");
            if !["auto", "packet-up", "stream-up", "stream-one"].contains(&mode) {
                return Err("Неизвестный режим XHTTP".into());
            }
            let mut transport = json!({"type":"xhttp","path":p,"host":q.get("host").map(String::as_str).unwrap_or(""),"mode":mode});
            if let Some(extra) = q.get("extra") {
                let extra: Value =
                    serde_json::from_str(extra).map_err(|_| "Некорректный extra XHTTP")?;
                let object = extra
                    .as_object()
                    .ok_or("extra XHTTP должен быть объектом")?;
                let allowed = [
                    "xmux",
                    "headers",
                    "xPaddingBytes",
                    "scMaxEachPostBytes",
                    "scMinPostsIntervalMs",
                    "scMaxBufferedPosts",
                    "scStreamUpServerSecs",
                    "noSSEHeader",
                    "noGRPCHeader",
                ];
                if object.keys().any(|key| !allowed.contains(&key.as_str())) {
                    return Err("Профиль использует неподдерживаемый параметр extra XHTTP".into());
                }
                transport["extra"] = extra;
            }
            Ok(transport)
        }
        _ => Err("Неподдерживаемый транспорт".into()),
    }
}
pub fn parse_link(raw: &str) -> Result<Server, String> {
    if raw.len() > 8192 {
        return Err("Слишком длинный профиль".into());
    }
    if let Some(v) = raw.strip_prefix("vmess://") {
        return parse_vmess(raw, v);
    }
    let hy2 = raw.split_once("://").is_some_and(|(scheme, _)| {
        scheme.eq_ignore_ascii_case("hy2") || scheme.eq_ignore_ascii_case("hysteria2")
    });
    let (normalized, hopping) = if hy2 {
        normalize_hysteria_uri(raw)?
    } else {
        (raw.to_owned(), None)
    };
    let u = Url::parse(&normalized).map_err(|_| "Некорректный профиль")?;
    let host = u
        .host_str()
        .ok_or("Не задан адрес сервера")?
        .trim_matches(['[', ']']);
    validate_host(host)?;
    let port = u
        .port()
        .or(if hy2 { Some(443) } else { None })
        .ok_or("Не задан порт сервера")?;
    if port == 0 {
        return Err("Некорректный порт".into());
    }
    let q: HashMap<String, String> = u.query_pairs().into_owned().collect();
    let mut o = json!({"server":host,"server_port":port});
    match u.scheme() {
        "vless" => {
            uuid::Uuid::parse_str(u.username()).map_err(|_| "Некорректный UUID VLESS")?;
            o["type"] = json!("vless");
            o["uuid"] = json!(u.username());
            if let Some(flow) = q.get("flow") {
                if flow != "xtls-rprx-vision" && !flow.is_empty() {
                    return Err("Неподдерживаемый flow".into());
                }
                o["flow"] = json!(flow)
            }
            o["packet_encoding"] = json!("xudp");
        }
        "trojan" => {
            o["type"] = json!("trojan");
            o["password"] = json!(credential(u.username())?);
        }
        "hy2" | "hysteria2" => {
            o["type"] = json!("hysteria2");
            let mut password = credential(u.username())?;
            if let Some(p) = u.password() {
                password.push(':');
                password.push_str(&credential(p)?);
            }
            o["password"] = json!(password);
            let ports = hopping.or_else(|| q.get("mport").cloned());
            if let Some(ports) = ports {
                o["server_ports"] = json!(hysteria_ports(&ports)?);
                o.as_object_mut().unwrap().remove("server_port");
            }
            if let Some(seconds) = q.get("hop-interval").or_else(|| q.get("hopInterval")) {
                let seconds: u64 = seconds
                    .trim_end_matches('s')
                    .parse()
                    .map_err(|_| "Некорректный интервал Hysteria2")?;
                if !(5..=3600).contains(&seconds) {
                    return Err("Интервал смены порта Hysteria2: 5–3600 секунд".into());
                }
                o["hop_interval"] = json!(format!("{seconds}s"));
            }
            for (key, aliases) in [
                ("up_mbps", ["upmbps", "up_mbps"]),
                ("down_mbps", ["downmbps", "down_mbps"]),
            ] {
                if let Some(value) = aliases.iter().find_map(|k| q.get(*k)) {
                    let value: u32 = value
                        .parse()
                        .map_err(|_| "Некорректная скорость Hysteria2")?;
                    if !(1..=100_000).contains(&value) {
                        return Err("Некорректная скорость Hysteria2".into());
                    }
                    o[key] = json!(value);
                }
            }
            if q.contains_key("pinSHA256") {
                return Err("Hysteria2: pinSHA256 сертификата не поддерживается этим импортом; нужен профиль со стандартной проверкой TLS".into());
            }
            if q.contains_key("ech") {
                return Err("Hysteria2: импорт ECH не поддерживается этой версией клиента".into());
            }
            if q.get("security").is_some_and(|v| v != "tls") {
                return Err("Hysteria2 требует TLS".into());
            }
            if q.contains_key("fp") {
                return Err("Параметр fp/uTLS не применяется к QUIC Hysteria2".into());
            }
            if let Some(obfs) = q.get("obfs") {
                if !["salamander", "gecko"].contains(&obfs.as_str()) {
                    return Err("Неизвестный obfs".into());
                }
                o["obfs"] = json!({"type":obfs,"password":q.get("obfs-password").filter(|p|!p.is_empty()).ok_or("Нет obfs-password")?})
            }
        }
        "ss" => {
            if q.contains_key("plugin") {
                return Err("Плагины Shadowsocks не поддерживаются".into());
            }
            let credentials = if let Some(p) = u.password() {
                format!("{}:{}", credential(u.username())?, credential(p)?)
            } else {
                String::from_utf8(decode64(u.username())?)
                    .map_err(|_| "Некорректный Shadowsocks")?
            };
            let (method, password) = credentials
                .split_once(':')
                .ok_or("Нет метода Shadowsocks")?;
            o["type"] = json!("shadowsocks");
            o["method"] = json!(method);
            o["password"] = json!(password);
        }
        _ => return Err("Неподдерживаемый протокол".into()),
    }
    if u.scheme() != "ss" {
        let t = tls(&u, &q)?;
        if !t.is_null() {
            o["tls"] = t
        }
    }
    if ["vless", "trojan"].contains(&u.scheme()) {
        let t = transport(&q)?;
        if !t.is_null() {
            o["transport"] = t
        }
    }
    let name = decode(u.fragment().unwrap_or("AQQUMA"));
    Ok(make_server(raw, &name, o))
}
fn hysteria_ports(value: &str) -> Result<Vec<String>, String> {
    let mut result = Vec::new();
    for part in value.split(',') {
        if result.len() >= 128 {
            return Err("Слишком много портов Hysteria2".into());
        }
        let part = part.trim();
        if let Some((first, last)) = part.split_once('-').or_else(|| part.split_once(':')) {
            let first: u16 = first
                .parse()
                .map_err(|_| "Некорректный диапазон Hysteria2")?;
            let last: u16 = last
                .parse()
                .map_err(|_| "Некорректный диапазон Hysteria2")?;
            if first == 0 || last < first {
                return Err("Некорректный диапазон Hysteria2".into());
            }
            result.push(format!("{first}:{last}"));
        } else {
            let port: u16 = part.parse().map_err(|_| "Некорректный порт Hysteria2")?;
            if port == 0 {
                return Err("Некорректный порт Hysteria2".into());
            }
            result.push(format!("{port}:{port}"));
        }
    }
    Ok(result)
}
fn normalize_hysteria_uri(raw: &str) -> Result<(String, Option<String>), String> {
    let (scheme, rest) = raw.split_once("://").ok_or("Некорректный Hysteria2")?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..end];
    let host_start = authority.rfind('@').map(|n| n + 1).unwrap_or(0);
    let host = &authority[host_start..];
    let port_start = if host.starts_with('[') {
        host.find(']').and_then(|n| {
            host.get(n + 1..)
                .filter(|s| s.starts_with(':'))
                .map(|_| n + 1)
        })
    } else {
        host.rfind(':')
    };
    if let Some(index) = port_start {
        let ports = &host[index + 1..];
        if ports.contains(',') || ports.contains('-') {
            hysteria_ports(ports)?;
            return Ok((
                format!(
                    "{scheme}://{}{}:443{}",
                    &authority[..host_start],
                    &host[..index],
                    &rest[end..]
                ),
                Some(ports.into()),
            ));
        }
    }
    Ok((raw.into(), None))
}
fn parse_vmess(raw: &str, b: &str) -> Result<Server, String> {
    let v: Value = serde_json::from_slice(&decode64(b)?).map_err(|_| "Некорректный JSON VMess")?;
    let host = v["add"].as_str().ok_or("Нет адреса VMess")?;
    validate_host(host)?;
    let port = v["port"]
        .as_u64()
        .or_else(|| v["port"].as_str()?.parse().ok())
        .filter(|p| *p > 0 && *p <= 65535)
        .ok_or("Некорректный порт")?;
    let id = v["id"].as_str().ok_or("Нет UUID VMess")?;
    uuid::Uuid::parse_str(id).map_err(|_| "Некорректный UUID VMess")?;
    let mut q = HashMap::new();
    q.insert("type".into(), v["net"].as_str().unwrap_or("tcp").into());
    for k in ["path", "host", "sni", "alpn", "fp"] {
        if let Some(s) = v[k].as_str() {
            q.insert(k.into(), s.into());
        }
    }
    q.insert(
        "serviceName".into(),
        v["path"].as_str().unwrap_or("").into(),
    );
    q.insert(
        "security".into(),
        if v["tls"].as_str() == Some("tls") {
            "tls"
        } else {
            "none"
        }
        .into(),
    );
    if v["allowInsecure"] == true || v["allowInsecure"] == "1" {
        return Err("Небезопасный TLS VMess".into());
    }
    let u = Url::parse(&format!("vmess://{}:{}", host, port)).map_err(|_| "Некорректный VMess")?;
    let mut o = json!({"type":"vmess","server":host,"server_port":port,"uuid":id,"security":v["scy"].as_str().unwrap_or("auto"),"alter_id":v["aid"].as_u64().or_else(||v["aid"].as_str()?.parse().ok()).unwrap_or(0)});
    let t = tls(&u, &q)?;
    if !t.is_null() {
        o["tls"] = t
    }
    let t = transport(&q)?;
    if !t.is_null() {
        o["transport"] = t
    }
    Ok(make_server(
        raw,
        v["ps"].as_str().unwrap_or("AQQUMA VMess"),
        o,
    ))
}
fn validate_host(host: &str) -> Result<(), String> {
    if host.is_empty() || host.eq_ignore_ascii_case("localhost") || host.ends_with(".local") {
        return Err("Локальные адреса серверов запрещены".into());
    }
    if let Ok(ip) = host.trim_matches(['[', ']']).parse::<std::net::IpAddr>() {
        let private = [
            "0.0.0.0/8",
            "10.0.0.0/8",
            "100.64.0.0/10",
            "127.0.0.0/8",
            "169.254.0.0/16",
            "172.16.0.0/12",
            "192.168.0.0/16",
            "224.0.0.0/3",
            "::/128",
            "::1/128",
            "fc00::/7",
            "fe80::/10",
            "ff00::/8",
        ];
        if private
            .iter()
            .any(|n| n.parse::<ipnet::IpNet>().unwrap().contains(&ip))
        {
            return Err("Локальный адрес в подписке не допускается".into());
        }
    }
    Ok(())
}
fn make_server(raw: &str, name: &str, mut outbound: Value) -> Server {
    let id = format!("s-{:x}", Sha256::digest(raw.as_bytes()))[..18].to_owned();
    outbound["tag"] = json!(id);
    let lower = name.to_lowercase();
    let locations = [
        (
            "FI",
            "Финляндия",
            "Хельсинки",
            60.17,
            24.94,
            ["фин", "finland", "helsinki", "🇫🇮"],
        ),
        (
            "DE",
            "Германия",
            "Франкфурт",
            50.11,
            8.68,
            ["герм", "germany", "frankfurt", "🇩🇪"],
        ),
        (
            "NL",
            "Нидерланды",
            "Амстердам",
            52.37,
            4.90,
            ["нидер", "nether", "amsterdam", "🇳🇱"],
        ),
        (
            "US",
            "США",
            "Нью-Йорк",
            40.71,
            -74.0,
            ["сша", "united states", "new york", "🇺🇸"],
        ),
        (
            "JP",
            "Япония",
            "Токио",
            35.68,
            139.69,
            ["япон", "japan", "tokyo", "🇯🇵"],
        ),
        (
            "SE",
            "Швеция",
            "Стокгольм",
            59.33,
            18.07,
            ["швец", "sweden", "stockholm", "🇸🇪"],
        ),
        (
            "FR",
            "Франция",
            "Париж",
            48.85,
            2.35,
            ["франц", "france", "paris", "🇫🇷"],
        ),
    ];
    let loc = locations
        .iter()
        .find(|l| l.5.iter().any(|s| lower.contains(s)));
    let (country, city, lat, lng) =
        loc.map(|l| (l.0, l.2, l.3, l.4))
            .unwrap_or(("??", "Локация не указана", 0.0, 0.0));
    let uses_xray = outbound["transport"]["type"] == "xhttp";
    let protocol = if uses_xray {
        format!(
            "{} · XHTTP",
            outbound["type"].as_str().unwrap_or("VLESS").to_uppercase()
        )
    } else if !outbound["tls"]["reality"].is_null() {
        "VLESS · REALITY".into()
    } else {
        outbound["type"].as_str().unwrap_or("").to_uppercase()
    };
    let xray = if uses_xray {
        let xray = crate::hybrid::convert(&outbound);
        outbound =
            json!({"type":"socks","tag":id,"server":"127.0.0.1","server_port":1,"version":"5"});
        xray
    } else {
        Value::Null
    };
    Server {
        id,
        name: decode(name),
        country: country.into(),
        city: city.into(),
        lat,
        lng,
        protocol,
        ping: None,
        latency_kind: "tcp".into(),
        ping_quality: String::new(),
        ping_jitter: None,
        ping_failures: 0,
        ping_updated_at: None,
        load: None,
        outbound,
        xray,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const VLESS:&str="vless://11111111-1111-4111-8111-111111111111@vpn.example.com:443?security=reality&sni=example.com&pbk=AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA&sid=abcd&fp=chrome&type=tcp#Finland";
    #[test]
    fn authority() {
        assert!(validate_url("https://sub.aqquma.online/abcdefghijklmnop").is_ok());
        for bad in [
            "https://sub.aqquma.online.evil.com/abcdefghijklmnop",
            "https://evil.com/abcdefghijklmnop",
            "http://sub.aqquma.online/abcdefghijklmnop",
            "https://sub.aqquma.online@evil.com/abcdefghijklmnop",
            "https://sub.aqquma.online:444/abcdefghijklmnop",
            "https://sub.aqquma.online/abcdefghijklmnop?next=evil",
            "vless://abc",
        ] {
            assert!(validate_url(bad).is_err(), "{bad}");
        }
    }
    #[test]
    fn protocols() {
        let s = parse_link(VLESS).unwrap();
        assert_eq!(s.country, "FI");
        assert_eq!(s.outbound["type"], "vless");
        assert!(s.outbound["tls"]["reality"]["enabled"] == true);
        for s in [
            "trojan://secret@vpn.example.com:443#Germany",
            "hy2://secret@vpn.example.com:443?sni=example.com#Finland",
            "ss://YWVzLTEyOC1nY206cGFzc3dvcmQ@vpn.example.com:8388#Netherlands",
        ] {
            assert!(parse_link(s).is_ok(), "{s}");
        }
    }
    #[test]
    fn hysteria2_handles_default_port_userpass_and_port_hopping() {
        let s = parse_link("hysteria2://user:pa%3Ass@vpn.example.com/?sni=example.com#Finland")
            .unwrap();
        assert_eq!(s.outbound["password"], "user:pa:ss");
        assert_eq!(s.outbound["server_port"], 443);
        assert_eq!(s.outbound["tls"]["enabled"], true);
        let s=parse_link("hy2://secret@vpn.example.com:443,2000-2010/?sni=example.com&obfs=salamander&obfs-password=mask&hop-interval=10&upmbps=50&downmbps=100#Finland").unwrap();
        assert_eq!(s.outbound["server_ports"], json!(["443:443", "2000:2010"]));
        assert!(s.outbound.get("server_port").is_none());
        assert_eq!(s.outbound["hop_interval"], "10s");
        assert_eq!(s.outbound["down_mbps"], 100);
        let s =
            parse_link("hy2://p@[2606:4700::1111]:443,2000-2010?sni=example.com#Finland").unwrap();
        assert_eq!(s.outbound["server"], "2606:4700::1111");
        for bad in [
            "hy2://p@vpn.example.com:0",
            "hy2://p@vpn.example.com:4000-2000",
            "hy2://p@vpn.example.com?security=none",
            "hy2://p@vpn.example.com?pinSHA256=deadbeef",
            "hy2://p@vpn.example.com?insecure=1",
            "hy2://p@vpn.example.com?obfs=salamander",
        ] {
            assert!(parse_link(bad).is_err(), "{bad}");
        }
    }
    #[test]
    fn metadata_and_encoding() {
        let b = STANDARD.encode(VLESS);
        let sub = parse(
            &b,
            "AQQUMA",
            "upload=1; download=2; total=9999; expire=9999999999",
        )
        .unwrap();
        assert_eq!(sub.servers.len(), 1);
        assert_eq!(sub.download, 2);
        assert!(parse(VLESS, "AQQUMA", "upload=5;download=5;total=10").is_err());
        assert!(parse(VLESS, "AQQUMA", "upload=0;download=0;total=0;expire=1").is_err());
    }
    #[test]
    fn reject_unsafe() {
        assert!(parse_link(&VLESS.replace("type=tcp", "type=unknown-transport")).is_err());
        assert!(parse_link("trojan://s@127.0.0.1:443").is_err());
        assert!(parse_link("trojan://s@vpn.example.com:443?allowInsecure=1").is_err());
        assert!(parse_link("vless://bad@vpn.example.com:443").is_err());
    }
    #[test]
    fn secrets_not_in_ui() {
        let s = parse_link(VLESS).unwrap();
        assert!(!serde_json::to_string(&s).unwrap().contains("public_key"));
        assert!(!serde_json::to_string(&s).unwrap().contains("uuid"));
    }
}
