use crate::{model::Server, platform::ProcessJob, probe_network::ProbeNetwork};
use serde_json::{json, Value};
use std::{
    net::IpAddr,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::process::{Child, Command};
pub fn binary() -> PathBuf {
    crate::updates::active_binary(
        "xray",
        if cfg!(debug_assertions) {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("binaries/xray-x86_64-pc-windows-msvc.exe")
        } else {
            std::env::current_exe()
                .unwrap_or_default()
                .with_file_name("xray.exe")
        },
    )
}
pub fn convert(o: &Value) -> Value {
    let protocol = o["type"].as_str().unwrap_or("vless");
    let tls = &o["tls"];
    let transport = &o["transport"];
    let mut stream = json!({"network":"tcp","security":"none","sockopt":{"domainStrategy":"UseIP","tcpKeepAliveIdle":60,"tcpKeepAliveInterval":15}});
    if protocol == "hysteria2" {
        stream["network"] = json!("hysteria");
        stream["hysteriaSettings"] = json!({"version":2,"auth":o["password"]});
    } else if transport["type"] == "xhttp" {
        stream["network"] = json!("xhttp");
        stream["xhttpSettings"] =
            json!({"host":transport["host"],"path":transport["path"],"mode":transport["mode"]});
        if let Some(extra) = transport.get("extra") {
            stream["xhttpSettings"]["extra"] = extra.clone();
        }
    }
    if tls["reality"]["enabled"] == true {
        stream["security"] = json!("reality");
        stream["realitySettings"] = json!({"serverName":tls["server_name"],"fingerprint":tls["utls"]["fingerprint"].as_str().unwrap_or("chrome"),"password":tls["reality"]["public_key"],"shortId":tls["reality"]["short_id"]});
    } else if tls["enabled"] == true {
        stream["security"] = json!("tls");
        let mut settings = json!({"serverName":tls["server_name"]});
        if let Some(fp) = tls["utls"]["fingerprint"].as_str() {
            settings["fingerprint"] = json!(fp);
        } else if transport["type"] == "xhttp" {
            settings["fingerprint"] = json!("chrome");
        }
        if let Some(alpn) = tls.get("alpn") {
            settings["alpn"] = alpn.clone();
        }
        stream["tlsSettings"] = settings;
    }
    let settings = if protocol == "hysteria2" {
        json!({"version":2,"address":o["server"],"port":o["server_port"]})
    } else if protocol == "trojan" {
        json!({"servers":[{"address":o["server"],"port":o["server_port"],"password":o["password"]}]})
    } else {
        let mut user = json!({"id":o["uuid"]});
        if protocol == "vless" {
            user["encryption"] = json!("none");
            if let Some(flow) = o.get("flow") {
                user["flow"] = flow.clone();
            }
        } else {
            user["security"] = o["security"].clone();
        }
        json!({"vnext":[{"address":o["server"],"port":o["server_port"],"users":[user]}]})
    };
    let xray_protocol = if protocol == "hysteria2" {
        "hysteria"
    } else {
        protocol
    };
    json!({"protocol":xray_protocol,"settings":settings,"streamSettings":stream})
}

pub(crate) fn tcp_reality_uses_xray(outbound: &Value) -> bool {
    outbound["type"] == "vless"
        && outbound["tls"]["reality"]["enabled"] == true
        && outbound["transport"].is_null()
}

struct ConfigFile(PathBuf);
impl Drop for ConfigFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}
pub struct Session {
    child: Child,
    _job: ProcessJob,
    _config: ConfigFile,
}
impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.child.start_kill();
    }
}
pub fn config(
    servers: &mut [Server],
    only: Option<&str>,
) -> Result<Option<(Value, Vec<u16>)>, String> {
    let mut inbounds = Vec::new();
    let mut outbounds = Vec::new();
    let mut rules = Vec::new();
    let mut balancers = Vec::new();
    let mut observer = None;
    let mut ports = Vec::new();
    for server in servers.iter_mut().filter(|s| {
        only.is_none_or(|id| s.id == id)
            && (s.xray.is_object() || s.is_auto || tcp_reality_uses_xray(&s.outbound))
    }) {
        let listener =
            std::net::TcpListener::bind("127.0.0.1:0").map_err(|_| "Нет свободного порта Xray")?;
        let port = listener.local_addr().map_err(|_| "Нет адреса Xray")?.port();
        let user = uuid::Uuid::new_v4().to_string();
        let password = uuid::Uuid::new_v4().to_string();
        let inbound = format!("local-{}", server.id);
        inbounds.push(json!({"tag":inbound,"listen":"127.0.0.1","port":port,"protocol":"socks","settings":{"auth":"password","accounts":[{"user":user,"pass":password}],"udp":true,"ip":"127.0.0.1"}}));
        if server.is_auto {
            if observer.is_some() {
                return Err("Одновременно поддерживается одна группа Авто".into());
            }
            let group = &server.xray_group;
            let members = group["members"]
                .as_array()
                .filter(|v| !v.is_empty() && v.len() <= 32)
                .ok_or("Пустая группа Авто")?;
            let mut tags = Vec::new();
            for (index, member) in members.iter().enumerate() {
                // Xray selectors match prefixes. The delimiter keeps node 1 distinct from 10.
                let tag = format!("{}-member-{index}-", server.id);
                let mut outbound = convert(member);
                outbound["tag"] = json!(tag);
                tags.push(tag);
                outbounds.push(outbound);
            }
            let fallback = group["fallback"]
                .as_u64()
                .and_then(|i| tags.get(i as usize))
                .unwrap_or(&tags[0]);
            balancers.push(json!({"tag":server.id,"selector":tags,"fallbackTag":fallback,"strategy":{"type":"leastLoad","settings":group["strategy"]}}));
            observer = Some(json!({"subjectSelector":tags,"pingConfig":group["ping"]}));
            rules.push(json!({"type":"field","inboundTag":[inbound],"balancerTag":server.id}));
        } else {
            // Convert the runtime copy so cached profiles and TCP ping retain the real peer.
            let mut outbound = if server.xray.is_object() {
                server.xray.clone()
            } else {
                convert(&server.outbound)
            };
            outbound["tag"] = json!(server.id);
            outbounds.push(outbound);
            rules.push(json!({"type":"field","inboundTag":[inbound],"outboundTag":server.id}));
        }
        ports.push(port);
        server.outbound = json!({"type":"socks","tag":server.id,"server":"127.0.0.1","server_port":port,"version":"5","username":user,"password":password});
    }
    if inbounds.is_empty() {
        return Ok(None);
    }
    let mut conf = json!({"log":{"loglevel":"warning"},"dns":{"servers":["1.1.1.1","8.8.8.8"],"queryStrategy":"UseIP"},"inbounds":inbounds,"outbounds":outbounds,"routing":{"domainStrategy":"AsIs","rules":rules}});
    if let Some(observer) = observer {
        conf["burstObservatory"] = observer;
        conf["routing"]["balancers"] = json!(balancers);
    }
    Ok(Some((conf, ports)))
}

fn bind_probe_outbounds(config: &mut Value, network: &ProbeNetwork) -> Result<(), String> {
    let outbounds = config["outbounds"]
        .as_array_mut()
        .ok_or("Нет профилей проверки Xray")?;
    for outbound in outbounds {
        let address = [
            "/settings/address",
            "/settings/vnext/0/address",
            "/settings/servers/0/address",
        ]
        .into_iter()
        .find_map(|path| outbound.pointer(path).and_then(Value::as_str))
        .and_then(|host| host.parse::<IpAddr>().ok())
        .ok_or("Нет закреплённого адреса проверки Xray")?;
        if let Some(name) = network.interface_name(address).map_err(|e| e.to_string())? {
            outbound["streamSettings"]["sockopt"]["interface"] = json!(name);
        }
    }
    Ok(())
}

#[cfg(all(test, windows))]
#[test]
fn xray_probe_group_binds_each_numeric_peer_to_its_family_interface() {
    let network = ProbeNetwork::fixture(Some("Internet IPv4"), Some("Internet IPv6"));
    let mut group = json!({"outbounds":[
        {"protocol":"hysteria", "settings":{"address":"1.1.1.1"}, "streamSettings":{"sockopt":{"domainStrategy":"UseIP"}}},
        {"protocol":"vless", "settings":{"vnext":[{"address":"2606:4700:4700::1111"}]}, "streamSettings":{"security":"reality"}}
    ]});
    bind_probe_outbounds(&mut group, &network).unwrap();
    assert_eq!(
        group["outbounds"][0]["streamSettings"]["sockopt"]["interface"],
        "Internet IPv4"
    );
    assert_eq!(
        group["outbounds"][1]["streamSettings"]["sockopt"]["interface"],
        "Internet IPv6"
    );
    group["outbounds"][1]["settings"]["vnext"][0]["address"] = json!("example.com");
    assert!(bind_probe_outbounds(&mut group, &network).is_err());
}

#[cfg(test)]
#[tokio::test]
async fn cached_tcp_reality_uses_xray_with_pinned_server_and_original_identity() {
    let node = "vless://11111111-1111-4111-8111-111111111111@node.example.com:443?security=reality&sni=front.example.com&pbk=AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA&sid=abcd&fp=chrome&flow=xtls-rprx-vision&type=tcp#Sweden";
    let cached = crate::subscription::parse_link(node).unwrap();
    let mut servers = [cached.clone()];
    crate::subscription::pin_with(&mut servers, Some(&cached.id), |host| {
        assert_eq!(host, "node.example.com");
        std::future::ready(vec!["1.1.1.1:443".parse().unwrap()])
    })
    .await
    .unwrap();
    let (config, _) = config(&mut servers, Some(&cached.id))
        .unwrap()
        .expect("cached TCP REALITY is bridged");
    let outbound = &config["outbounds"][0];
    assert_eq!(outbound["settings"]["vnext"][0]["address"], "1.1.1.1");
    assert_eq!(
        outbound["settings"]["vnext"][0]["users"][0]["flow"],
        "xtls-rprx-vision"
    );
    assert_eq!(
        outbound["streamSettings"]["realitySettings"]["serverName"],
        "front.example.com"
    );
    assert_eq!(
        outbound["streamSettings"]["realitySettings"]["shortId"],
        "abcd"
    );
    assert_eq!(servers[0].id, cached.id);
    assert_eq!(servers[0].outbound["type"], "socks");
    assert_eq!(cached.outbound["server"], "node.example.com");

    let mut unavailable = [cached];
    assert!(crate::subscription::pin_with(&mut unavailable, None, |_| {
        std::future::ready(vec!["127.0.0.1:443".parse().unwrap()])
    })
    .await
    .is_err());
}

impl Session {
    pub async fn start(
        dir: &Path,
        servers: &mut [Server],
        only: Option<&str>,
    ) -> Result<Option<Self>, String> {
        // Native sing-box profiles also pass here, even when Xray isn't needed.
        crate::subscription::pin_endpoints(servers, only).await?;
        Self::start_config(dir, config(servers, only)?).await
    }

    pub(crate) async fn start_probe(
        dir: &Path,
        servers: &mut [Server],
        network: &ProbeNetwork,
    ) -> Result<Option<Self>, String> {
        let mut prepared = config(servers, None)?;
        if let Some((config, _)) = &mut prepared {
            bind_probe_outbounds(config, network)?;
        }
        Self::start_config(dir, prepared).await
    }

    async fn start_config(
        dir: &Path,
        prepared: Option<(Value, Vec<u16>)>,
    ) -> Result<Option<Self>, String> {
        let Some((config, ports)) = prepared else {
            return Ok(None);
        };
        #[cfg(test)]
        let config = {
            let mut config = config;
            config["log"]["loglevel"] = json!("debug");
            config
        };
        let path = dir.join(format!(
            "xray-{}-{}.json",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        std::fs::write(&path, config.to_string())
            .map_err(|_| "Не удалось сохранить конфигурацию Xray")?;
        let file = ConfigFile(path);
        let bin = binary();
        let mut check = Command::new(&bin);
        check
            .args(["run", "-test", "-c"])
            .arg(&file.0)
            .kill_on_drop(true);
        #[cfg(windows)]
        check.creation_flags(0x08000000);
        let output = tokio::time::timeout(Duration::from_secs(6), check.output())
            .await
            .map_err(|_| "Xray не завершил проверку")?
            .map_err(|_| "Не найден Xray. Переустановите клиент.")?;
        if !output.status.success() {
            return Err("Xray отклонил профиль. Обновите подписку.".into());
        }
        let job = ProcessJob::new()?;
        let mut command = Command::new(&bin);
        command
            .args(["run", "-c"])
            .arg(&file.0)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        #[cfg(windows)]
        command.creation_flags(0x08000000);
        #[cfg(test)]
        {
            let log = std::fs::File::create(dir.join("hybrid-test.log")).map_err(|_| "Test log")?;
            command
                .stdout(log.try_clone().map_err(|_| "Test log")?)
                .stderr(log);
        }
        let child = command.spawn().map_err(|_| "Не удалось запустить Xray")?;
        job.assign(child.id().ok_or("Не найден процесс Xray")?)?;
        let mut session = Self {
            child,
            _job: job,
            _config: file,
        };
        for port in ports {
            tokio::time::timeout(Duration::from_secs(3), async {
                loop {
                    if session
                        .child
                        .try_wait()
                        .map_err(|_| "Ошибка состояния Xray")?
                        .is_some()
                    {
                        return Err("Xray завершился при запуске".to_string());
                    }
                    if tokio::net::TcpStream::connect(("127.0.0.1", port))
                        .await
                        .is_ok()
                    {
                        return Ok(());
                    }
                    tokio::time::sleep(Duration::from_millis(25)).await;
                }
            })
            .await
            .map_err(|_| "Локальный вход Xray не запустился")??;
        }
        Ok(Some(session))
    }
    pub fn exited(&mut self) -> bool {
        self.child.try_wait().map_or(true, |s| s.is_some())
    }
}
