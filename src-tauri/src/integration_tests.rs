//! Offline core tests: no VPN credentials, TUN adapters or system proxy changes.
use crate::{
    model::Routing,
    routing::{self, Catalog},
    subscription,
};
use base64::Engine;
use serde_json::json;
use std::{
    io::{Read, Write},
    path::PathBuf,
    process::{Command, Stdio},
    time::Duration,
};
static CORE_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
#[test]
fn obsolete_autopilot_setting_is_removed_while_recovery_is_preserved() {
    let preferences: crate::model::Preferences =
        serde_json::from_value(json!({"autopilot":true,"autoReconnect":true,"mode":"tun"}))
            .unwrap();
    let saved = serde_json::to_value(&preferences).unwrap();
    assert!(
        saved.get("autopilot").is_none(),
        "Removed feature must not survive settings migration"
    );
    assert_eq!(saved["autoReconnect"], true);
    assert_eq!(saved["mode"], "tun");
}
#[test]
fn fixed_origin_is_always_moscow_without_a_device_or_ip_provider() {
    let point = crate::model::UserLocation::moscow();
    assert_eq!(point.lat, 55.7558);
    assert_eq!(point.lng, 37.6173);
    assert_eq!(point.source, "fixed");
    assert_eq!(point.label, "Москва");
}
#[test]
fn refreshing_a_connected_profile_never_falls_back_to_another_country_or_auto() {
    use crate::model::Subscription;
    let germany = subscription::parse_link("trojan://test@de.example.com:443#Germany").unwrap();
    let finland = subscription::parse_link("trojan://test@fi.example.com:443#Finland").unwrap();
    let mut auto = finland.clone();
    auto.id = "provider-auto".into();
    auto.name = "Авто".into();
    auto.is_auto = true;
    let old = Subscription {
        servers: vec![germany.clone()],
        ..Default::default()
    };
    let next = Subscription {
        servers: vec![auto, finland],
        ..Default::default()
    };
    assert_eq!(
        crate::core::refreshed_selection(Some(&old), Some(&germany.id), &next, true),
        None
    );
    assert_eq!(
        crate::core::refreshed_selection(Some(&old), Some(&germany.id), &next, false),
        Some("provider-auto".into())
    );
    let mut changed = germany.clone();
    changed.id = "new-id".into();
    let next = Subscription {
        servers: vec![changed.clone()],
        ..Default::default()
    };
    assert_eq!(
        crate::core::refreshed_selection(Some(&old), Some(&germany.id), &next, true),
        Some("new-id".into())
    );
    let ambiguous = Subscription {
        servers: vec![germany.clone(), changed],
        ..Default::default()
    };
    let mut missing = germany.clone();
    missing.id = "missing-id".into();
    let old = Subscription {
        servers: vec![missing.clone()],
        ..Default::default()
    };
    assert_eq!(
        crate::core::refreshed_selection(Some(&old), Some(&missing.id), &ambiguous, true),
        None
    );
}
#[test]
fn write_isolated_ci_tun_fixture() {
    if std::env::var("AQQUMA_CI_TUN_FIXTURE").as_deref() != Ok("1") {
        return;
    }
    assert_eq!(
        std::env::var("GITHUB_ACTIONS").as_deref(),
        Ok("true"),
        "TUN fixture is CI-only"
    );
    assert_eq!(std::env::var("RUNNER_OS").as_deref(), Ok("Windows"));
    let dir = root().parent().unwrap().join(".test-data/ci-tun");
    std::fs::create_dir_all(&dir).unwrap();
    let peer = std::env::var("AQQUMA_CI_PEER_PORT")
        .unwrap()
        .parse::<u16>()
        .unwrap();
    let mixed = std::env::var("AQQUMA_CI_MIXED_PORT")
        .unwrap()
        .parse::<u16>()
        .unwrap();
    let api = std::env::var("AQQUMA_CI_API_PORT")
        .unwrap()
        .parse::<u16>()
        .unwrap();
    let target = std::env::var("AQQUMA_CI_TARGET_PORT")
        .unwrap()
        .parse::<u16>()
        .unwrap();
    let cert = root()
        .parent()
        .unwrap()
        .join("tests/fixtures/localhost-cert.pem");
    let key = root()
        .parent()
        .unwrap()
        .join("tests/fixtures/localhost-key.pem");
    for (protocol, stack, suffix) in [("trojan", "system", ""), ("hysteria2", "gvisor", "-hy2")] {
        let mut node = subscription::parse_link(&format!(
            "{protocol}://ci-synthetic-password@example.com:443?sni=localhost#CI-Fixture"
        ))
        .unwrap();
        node.outbound["server"] = json!("127.0.0.1");
        node.outbound["server_port"] = json!(peer);
        node.outbound["tls"]["certificate"] = json!([std::fs::read_to_string(&cert).unwrap()]);
        let mut config = routing::build_with_uplink(
            routing::ConfigInput {
                servers: std::slice::from_ref(&node),
                selected: &node.id,
                mode: "tun",
                routing: &Routing {
                    preset: "smart".into(),
                    tun_stack: stack.into(),
                    custom: vec![crate::model::CustomRule {
                        id: "ci-direct-control".into(),
                        kind: "ip_cidr".into(),
                        value: "1.1.1.1/32".into(),
                        action: "direct".into(),
                    }],
                    ..Default::default()
                },
                catalog: &Catalog::default(),
                data: &root().join("binaries/geodata"),
                proxy_port: mixed,
                api_port: api,
                secret: "ci-local-api",
            },
            stack == "gvisor",
        )
        .unwrap();
        config["inbounds"][1]["interface_name"] = json!("AQQUMA-CI");
        config["log"] = json!({"level":"info","timestamp":false,"disabled":false});
        if stack == "gvisor" {
            // Only the socket's destination lookup uses the local fixture.
            // DNS queries from the test client still use the real direct DoH.
            config["dns"]["servers"]
                .as_array_mut()
                .unwrap()
                .push(json!({
                    "type":"hosts","tag":"ci-yandex","predefined":{"yandex.ru":"127.0.0.1"}
                }));
            config["outbounds"][1]["domain_resolver"]["server"] = json!("ci-yandex");
            let recovery = config["route"]["rules"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|rule| rule["override_address"] == "yandex.ru")
                .unwrap();
            recovery["override_port"] = json!(target);
        }
        let server = json!({"log":{"level":"info","timestamp":false},"inbounds":[{"type":protocol,"tag":"ci-relay","listen":"127.0.0.1","listen_port":peer,"users":[{"password":"ci-synthetic-password"}],"tls":{"enabled":true,"certificate_path":cert,"key_path":key}}],"outbounds":[{"type":"direct","tag":"direct"}],"route":{"rules":[{"ip_cidr":["198.51.100.42/32"],"action":"route","outbound":"direct","override_address":"127.0.0.1","override_port":target}],"final":"direct","auto_detect_interface":true}});
        std::fs::write(dir.join(format!("client{suffix}.json")), config.to_string()).unwrap();
        std::fs::write(dir.join(format!("server{suffix}.json")), server.to_string()).unwrap();
    }
}
fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}
fn binary() -> PathBuf {
    root().join("binaries/sing-box-x86_64-pc-windows-msvc.exe")
}
fn scratch() -> PathBuf {
    let p = root()
        .parent()
        .unwrap()
        .join(".test-data")
        .join(uuid::Uuid::new_v4().to_string());
    std::fs::create_dir_all(&p).unwrap();
    p
}
fn clean(dir: &std::path::Path) {
    let parent = root()
        .parent()
        .unwrap()
        .join(".test-data")
        .canonicalize()
        .unwrap();
    let absolute = dir.canonicalize().unwrap();
    assert!(absolute.starts_with(&parent) && absolute != parent);
    std::fs::remove_dir_all(absolute).unwrap();
}
#[test]
fn all_protocols_and_route_modes_pass_real_core_check() {
    let mut servers = vec![];
    for uri in ["vless://11111111-1111-4111-8111-111111111111@vpn.example.com:443?security=reality&sni=example.com&pbk=AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA&sid=abcd&fp=chrome&type=tcp#Finland","trojan://secret@vpn.example.com:443#Germany","hy2://secret@vpn.example.com:443?sni=example.com#Netherlands","ss://YWVzLTEyOC1nY206cGFzc3dvcmQ@vpn.example.com:8388#Japan"]{servers.push(subscription::parse_link(uri).unwrap());}
    let vmess = json!({"v":"2","ps":"US","add":"vpn.example.com","port":"443","id":"11111111-1111-4111-8111-111111111111","aid":"0","scy":"auto","net":"ws","path":"/ws","host":"example.com","tls":"tls","sni":"example.com"});
    servers.push(
        subscription::parse_link(&format!(
            "vmess://{}",
            base64::engine::general_purpose::STANDARD.encode(vmess.to_string())
        ))
        .unwrap(),
    );
    for uri in ["hysteria2://user:pass@vpn.example.com?sni=example.com#Finland","hy2://secret@vpn.example.com:443,2000-2010?sni=example.com&obfs=salamander&obfs-password=mask&hop-interval=10&upmbps=50&downmbps=100#Finland","hy2://secret@vpn.example.com?sni=example.com&obfs=gecko&obfs-password=mask#Germany"] {servers.push(subscription::parse_link(uri).unwrap());}
    let dir = scratch();
    let config_path = dir.join("config.json");
    for mode in ["proxy", "proxy-only", "tun"] {
        for preset in ["smart", "blocked", "global"] {
            for block_ads in [false, true] {
                let config = routing::build(routing::ConfigInput {
                    servers: &servers,
                    selected: &servers[0].id,
                    mode,
                    routing: &Routing {
                        preset: preset.into(),
                        block_ads,
                        custom: vec![],
                        ..Default::default()
                    },
                    catalog: &Catalog::default(),
                    data: &root().join("binaries/geodata"),
                    proxy_port: 28080,
                    api_port: 29090,
                    secret: "offline-test-secret",
                })
                .unwrap();
                std::fs::write(&config_path, serde_json::to_vec(&config).unwrap()).unwrap();
                let output = crate::platform::quiet(
                    Command::new(binary())
                        .args(["check", "-c"])
                        .arg(&config_path),
                )
                .output()
                .unwrap();
                assert!(
                    output.status.success(),
                    "{mode}/{preset}/ads={block_ads}: {}",
                    String::from_utf8_lossy(&output.stderr)
                );
            }
        }
    }
    clean(&dir);
}
#[test]
fn dpapi_roundtrip() {
    let secret = b"aqquma-test-secret-not-a-real-credential";
    let encrypted = crate::platform::protect(secret, false).unwrap();
    assert!(!encrypted.windows(secret.len()).any(|s| s == secret));
    assert_eq!(crate::platform::protect(&encrypted, true).unwrap(), secret);
}
#[test]
fn real_core_forwards_local_http_and_authenticates_api() {
    let _serial = CORE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async{
        let listener=std::net::TcpListener::bind("127.0.0.1:0").unwrap();let target=listener.local_addr().unwrap().port();listener.set_nonblocking(true).unwrap();
        let done=std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));let stop=done.clone();
        let server=std::thread::spawn(move||{while !stop.load(std::sync::atomic::Ordering::Relaxed){match listener.accept(){Ok((mut s,_))=>{s.set_read_timeout(Some(Duration::from_secs(2))).unwrap();let mut buf=[0u8;2048];let _=s.read(&mut buf);let _=s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 6\r\nConnection: close\r\n\r\naq qum");},Err(_)=>std::thread::sleep(Duration::from_millis(20))}}});
        let dir=scratch();let port=free_port();let api=free_port();
        let config=json!({"log":{"level":"error"},"inbounds":[{"type":"mixed","listen":"127.0.0.1","listen_port":port}],"outbounds":[{"type":"direct","tag":"direct"}],"route":{"final":"direct"},"experimental":{"clash_api":{"external_controller":format!("127.0.0.1:{api}"),"secret":"test-secret"}}});
        let path=dir.join("config.json");std::fs::write(&path,config.to_string()).unwrap();
        let mut child=crate::platform::quiet(Command::new(binary()).args(["run","-c"]).arg(path).stdout(Stdio::null()).stderr(Stdio::null())).spawn().unwrap();
        let result:Result<(),String>=async{
            let client=reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(3)).build().unwrap();let mut ready=false;
            for _ in 0..80{if client.get(format!("http://127.0.0.1:{api}/version")).bearer_auth("test-secret").send().await.is_ok_and(|r|r.status().is_success()){ready=true;break}tokio::time::sleep(Duration::from_millis(50)).await;}if !ready{return Err("Core API did not become ready".into())}
            let unauthorized=client.get(format!("http://127.0.0.1:{api}/version")).send().await.map_err(|e|e.to_string())?;if unauthorized.status()!=401{return Err("Unauthenticated API was not rejected".into())}
            let proxy=reqwest::Proxy::http(format!("http://127.0.0.1:{port}")).unwrap();let response=reqwest::Client::builder().no_proxy().proxy(proxy).timeout(Duration::from_secs(3)).build().unwrap().get(format!("http://127.0.0.1:{target}/" )).send().await.map_err(|e|e.to_string())?.text().await.map_err(|e|e.to_string())?;
            if response!="aq qum"{return Err("Core forwarding returned wrong payload".into())}Ok(())
        }.await;
        let _=child.kill();let _=child.wait();done.store(true,std::sync::atomic::Ordering::Relaxed);server.join().unwrap();clean(&dir);result.unwrap();
    });
}
fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

struct RunningCore(std::process::Child);
impl Drop for RunningCore {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[tokio::test]
async fn local_proxy_mode_requires_the_generated_password() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let dir = scratch();
    let remote = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = remote.local_addr().unwrap();
    let target = tokio::spawn(async move {
        let (mut client, _) = remote.accept().await.unwrap();
        let mut request = [0; 1024];
        assert!(client.read(&mut request).await.unwrap() > 0);
        client
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nOK")
            .await
            .unwrap();
    });

    let profile = subscription::parse_link("trojan://fixture@vpn.example.com:443#Fixture").unwrap();
    let proxy_port = free_port();
    let api_port = free_port();
    let secret = "local-proxy-test";
    let mut config = routing::build(routing::ConfigInput {
        servers: std::slice::from_ref(&profile),
        selected: &profile.id,
        mode: "proxy-only",
        routing: &Routing {
            preset: "global".into(),
            ..Default::default()
        },
        catalog: &Catalog::default(),
        data: &root().join("binaries/geodata"),
        proxy_port,
        api_port,
        secret,
    })
    .unwrap();
    let access = crate::core::LocalProxy::configure(&mut config, proxy_port);
    assert_eq!(config["inbounds"].as_array().unwrap().len(), 1);
    let process =
        crate::latency::ProbeSession::launch(&binary(), &dir, config, api_port, secret.into())
            .await
            .unwrap();
    let proxy = reqwest::Proxy::http(format!("http://{}", access.address)).unwrap();
    let url = format!("http://{address}/");
    let client = |proxy| {
        reqwest::Client::builder()
            .no_proxy()
            .proxy(proxy)
            .timeout(Duration::from_secs(3))
            .build()
            .unwrap()
    };
    let rejected = client(proxy.clone()).get(&url).send().await.unwrap();
    assert_eq!(
        rejected.status(),
        reqwest::StatusCode::PROXY_AUTHENTICATION_REQUIRED
    );
    let response = client(proxy.basic_auth(access.username, &access.password))
        .get(&url)
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert_eq!(response, "OK");
    target.await.unwrap();
    drop(process);
    clean(&dir);
}

#[test]
fn generated_configs_really_start_dns_services() {
    let _serial = CORE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let dir = scratch();
        let server =
            subscription::parse_link("trojan://test-secret@vpn.example.com:443#Finland").unwrap();
        let client = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_millis(300))
            .build()
            .unwrap();
        for preset in ["smart", "blocked", "global"] {
            for block_ads in [false, true] {
                let port = free_port();
                let api = free_port();
                let config = routing::build(routing::ConfigInput {
                    servers: std::slice::from_ref(&server),
                    selected: &server.id,
                    mode: "proxy",
                    routing: &Routing {
                        preset: preset.into(),
                        block_ads,
                        custom: vec![],
                        ..Default::default()
                    },
                    catalog: &Catalog::default(),
                    data: &root().join("binaries/geodata"),
                    proxy_port: port,
                    api_port: api,
                    secret: "start-regression",
                })
                .unwrap();
                let path = dir.join("startup.json");
                let log = dir.join("startup.log");
                std::fs::write(&path, config.to_string()).unwrap();
                let mut cmd = Command::new(binary());
                crate::platform::quiet(&mut cmd)
                    .args(["run", "-c"])
                    .arg(&path)
                    .stdout(Stdio::null())
                    .stderr(std::fs::File::create(&log).unwrap());
                let mut child = RunningCore(cmd.spawn().unwrap());
                let mut ready = false;
                for _ in 0..60 {
                    if child.0.try_wait().unwrap().is_some() {
                        break;
                    }
                    if client
                        .get(format!("http://127.0.0.1:{api}/version"))
                        .bearer_auth("start-regression")
                        .send()
                        .await
                        .is_ok_and(|r| r.status().is_success())
                    {
                        ready = true;
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
                drop(child);
                let output = std::fs::read_to_string(&log).unwrap();
                assert!(ready, "{preset}/ads={block_ads}: {output}");
                assert!(!output.contains("detour to an empty direct outbound"));
                assert!(!output.contains("independent_cache"));
            }
        }
        clean(&dir);
    });
}

#[test]
fn removes_ansi_log_sequences() {
    assert_eq!(
        crate::core::clean_terminal_line("\u{1b}[31mFATAL\u{1b}[0m dns\n"),
        "FATAL dns"
    );
}
#[test]
fn migrates_old_preferences_without_losing_settings() {
    let old = serde_json::json!({"mode":"tun","autostart":true,"closeToTray":false,"reduceMotion":true,"routing":{"preset":"global","blockAds":true,"custom":[]}});
    let p: crate::model::Preferences = serde_json::from_value(old).unwrap();
    assert_eq!(p.accent, "teal");
    assert!(p.autostart);
    assert!(p.startup_to_tray);
    assert!(p.connect_on_autostart);
    assert!(p.ping_on_startup && p.auto_refresh_subscription);
    assert!(p.routing.torrent_direct);
    assert_eq!(p.mode, "tun");
    assert!(!p.close_to_tray);
    assert_eq!(p.routing.app_mode, "off");
    assert!(p.routing.apps.is_empty());
    assert!(p.auto_reconnect);
}

#[test]
fn recovery_is_bounded_and_backs_off() {
    let attempts = (0..10)
        .filter_map(crate::core::reconnect_delay)
        .collect::<Vec<_>>();
    assert_eq!(attempts.len(), 3);
    assert!(attempts.windows(2).all(|w| w[1] > w[0]));
    assert!(attempts.iter().all(|d| *d <= Duration::from_secs(30)));
}
#[test]
fn streaming_metrics_are_bounded_and_do_not_need_connection_lists() {
    use std::sync::atomic::Ordering;
    let metrics = crate::metrics::Counters::default();
    assert!(crate::metrics::apply(&metrics, br#"{"up":5,"down":20}"#));
    assert!(crate::metrics::apply(&metrics, br#"{"up":7,"down":50}"#));
    assert!(!crate::metrics::apply(&metrics, b"not json"));
    assert_eq!(metrics.up.load(Ordering::Relaxed), 12);
    assert_eq!(metrics.down.load(Ordering::Relaxed), 70);
    assert_eq!(metrics.down_speed.load(Ordering::Relaxed), 50);
}
#[test]
fn xhttp_profiles_use_xray_and_hide_private_configuration() {
    let _serial = CORE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = scratch();
    let uri="vless://11111111-1111-4111-8111-111111111111@vpn.example.com:443?security=reality&sni=example.com&pbk=AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA&sid=abcd&fp=chrome&type=xhttp&path=%2Ftunnel&mode=auto#Finland";
    let server = subscription::parse_link(uri).unwrap();
    assert!(server.xray.is_object());
    let public = serde_json::to_string(&server).unwrap();
    assert!(!public.contains("11111111-1111"));
    assert!(!public.contains("realitySettings"));
    for mode in ["auto", "packet-up", "stream-up", "stream-one"] {
        let mut servers = vec![server.clone()];
        servers[0].xray["streamSettings"]["xhttpSettings"]["mode"] = json!(mode);
        let (config, ports) = crate::hybrid::config(&mut servers, None).unwrap().unwrap();
        assert_eq!(ports.len(), 1);
        assert_eq!(servers[0].outbound["type"], "socks");
        let path = dir.join("xray-check.json");
        std::fs::write(&path, config.to_string()).unwrap();
        let out = crate::platform::quiet(
            Command::new(crate::hybrid::binary())
                .args(["run", "-test", "-c"])
                .arg(&path),
        )
        .output()
        .unwrap();
        assert!(
            out.status.success(),
            "{} {}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let mut normal =
        vec![subscription::parse_link("hy2://fixture@vpn.example.com#Finland").unwrap()];
    assert!(crate::hybrid::config(&mut normal, None).unwrap().is_none());
    clean(&dir);
}
#[test]
fn combined_xray_and_singbox_forward_local_http_without_tun() {
    let _serial = CORE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async{
        use tokio::io::{AsyncReadExt,AsyncWriteExt};
        let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();let target=listener.local_addr().unwrap().port();let received=std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));let flag=received.clone();
        let http=tokio::spawn(async move{let(mut s,_)=listener.accept().await.unwrap();let mut bytes=[0u8;2048];let _=s.read(&mut bytes).await;flag.store(true,std::sync::atomic::Ordering::Relaxed);s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 6\r\nConnection: close\r\n\r\nxhttp!").await.unwrap();});
        let dir=scratch();let server_port=free_port();let uuid="11111111-1111-4111-8111-111111111111";
        let server_config=json!({"log":{"loglevel":"warning"},"inbounds":[{"listen":"127.0.0.1","port":server_port,"protocol":"vless","settings":{"clients":[{"id":uuid}],"decryption":"none"},"streamSettings":{"network":"xhttp","security":"none","xhttpSettings":{"path":"/fixture"}}}],"outbounds":[{"protocol":"freedom","tag":"direct","settings":{"finalRules":[{"action":"allow","ip":["127.0.0.1/32"]}]}}]});
        let path=dir.join("xhttp-server.json");std::fs::write(&path,server_config.to_string()).unwrap();let server=RunningCore(crate::platform::quiet(Command::new(crate::hybrid::binary()).args(["run","-c"]).arg(&path).stdout(std::fs::File::create(dir.join("xray-server.log")).unwrap()).stderr(Stdio::null())).spawn().unwrap());
        let mut s=subscription::parse_link(&format!("vless://{uuid}@vpn.example.com:443?security=none&type=xhttp&path=%2Ffixture&mode=packet-up#Finland")).unwrap();s.xray["settings"]["vnext"][0]["address"]=json!("127.0.0.1");s.xray["settings"]["vnext"][0]["port"]=json!(server_port);
        let mut servers=vec![s];let hybrid=crate::hybrid::Session::start(&dir,&mut servers,None).await.unwrap();let port=free_port();let api=free_port();let mut config=crate::latency::config(&servers,api,"fixture-secret").unwrap();config["inbounds"]=json!([{"type":"mixed","listen":"127.0.0.1","listen_port":port}]);config["route"]["rules"]=json!([]);config["route"]["final"]=json!(servers[0].id);
        let session=crate::latency::ProbeSession::launch(&binary(),&dir,config,api,"fixture-secret".into()).await.unwrap();let proxy=reqwest::Proxy::all(format!("http://127.0.0.1:{port}")).unwrap();let result=reqwest::Client::builder().no_proxy().proxy(proxy).timeout(Duration::from_secs(4)).build().unwrap().get(format!("http://127.0.0.1:{target}/")).send().await;let body=match result{Ok(r)=>r.text().await.unwrap_or_default(),Err(e)=>format!("{e:?}")};drop(session);drop(hybrid);drop(server);http.abort();let logs=std::fs::read_to_string(dir.join("hybrid-test.log")).unwrap_or_default()+&std::fs::read_to_string(dir.join("xray-server.log")).unwrap_or_default();clean(&dir);assert!(received.load(std::sync::atomic::Ordering::Relaxed),"No request: {body}; {logs}");assert_eq!(body,"xhttp!");
    });
}

#[test]
fn four_sound_pairs_are_valid_distinct_pcm() {
    let mut hashes = std::collections::HashSet::new();
    for profile in ["air", "glass", "digital", "soft"] {
        for connected in [false, true] {
            let bytes = crate::sound::samples(profile, connected).unwrap();
            assert_eq!(&bytes[..4], b"RIFF");
            assert_eq!(&bytes[8..12], b"WAVE");
            assert_eq!(u16::from_le_bytes(bytes[22..24].try_into().unwrap()), 1);
            assert!(bytes.len() > 16000 && bytes.len() < 64000);
            use sha2::Digest;
            hashes.insert(sha2::Sha256::digest(bytes));
        }
    }
    assert_eq!(hashes.len(), 8);
    assert!(crate::sound::samples("off", true).is_none());
}
#[test]
fn disconnected_hysteria2_latency_uses_real_quic_without_tun() {
    let _serial = CORE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async{
        let dir=scratch();let udp=std::net::UdpSocket::bind("127.0.0.1:0").unwrap();let server_port=udp.local_addr().unwrap().port();drop(udp);
        let cert=root().parent().unwrap().join("tests/fixtures/localhost-cert.pem");let key=root().parent().unwrap().join("tests/fixtures/localhost-key.pem");
        let server_config=json!({"log":{"level":"debug"},"inbounds":[{"type":"hysteria2","listen":"127.0.0.1","listen_port":server_port,"users":[{"password":"local-fixture-only"}],"tls":{"enabled":true,"certificate_path":cert,"key_path":key}}],"outbounds":[{"type":"direct","tag":"direct"}],"route":{"final":"direct"}});
        let server_path=dir.join("server.json");std::fs::write(&server_path,server_config.to_string()).unwrap();
        let server=RunningCore(crate::platform::quiet(Command::new(binary()).args(["run","-c"]).arg(&server_path).stdout(Stdio::null()).stderr(std::fs::File::create(dir.join("server-test.log")).unwrap())).spawn().unwrap());
        let mut s=subscription::parse_link("hy2://local-fixture-only@vpn.example.com?sni=localhost#Finland").unwrap();s.outbound["server"]=json!("127.0.0.1");s.outbound["server_port"]=json!(server_port);s.outbound["tls"]["certificate"]=json!([std::fs::read_to_string(&cert).unwrap()]);
        let received=dir.join("received.txt");
        let mut https=RunningCore(crate::platform::quiet(Command::new("node").arg(root().parent().unwrap().join("tests/https-fixture.mjs")).arg(&cert).arg(&key).arg(&received).stdout(Stdio::piped()).stderr(Stdio::null())).spawn().unwrap());
        use std::io::BufRead;let mut ready=String::new();std::io::BufReader::new(https.0.stdout.take().unwrap()).read_line(&mut ready).unwrap();let target=serde_json::from_str::<serde_json::Value>(&ready).unwrap()["port"].as_u64().unwrap();
        let port=free_port();let secret="local-probe-secret".to_string();let mut config=crate::latency::config(std::slice::from_ref(&s),port,&secret).unwrap();config["certificate"]=json!({"store":"none","certificate_path":[cert]});config["log"]=json!({"level":"debug"});assert!(config["inbounds"].as_array().unwrap().is_empty());
        let proxy_port=free_port();config["inbounds"]=json!([{"type":"mixed","listen":"127.0.0.1","listen_port":proxy_port}]);config["route"]["rules"]=json!([]);config["route"]["final"]=json!(s.id);
        let session=crate::latency::ProbeSession::launch(&binary(),&dir,config,port,secret).await.unwrap();
        let proxy=reqwest::Proxy::all(format!("http://127.0.0.1:{proxy_port}")).unwrap();
        let root_cert=reqwest::Certificate::from_pem(&std::fs::read(root().parent().unwrap().join("tests/fixtures/localhost-cert.pem")).unwrap()).unwrap();
        let result=reqwest::Client::builder().no_proxy().proxy(proxy).add_root_certificate(root_cert).timeout(Duration::from_secs(4)).build().unwrap().head(format!("https://127.0.0.1:{target}/health")).send().await.map(|r|r.status().as_u16());
        let was_received=received.exists();drop(session);drop(server);drop(https);
        assert!(was_received,"No HTTPS request reached the local target: {result:?}; probe: {}; server: {}",std::fs::read_to_string(dir.join("probe-test.log")).unwrap_or_default(),std::fs::read_to_string(dir.join("server-test.log")).unwrap_or_default()+&std::fs::read_to_string(dir.join("received.txt.tls-error")).unwrap_or_default());
        assert!(!std::fs::read_dir(&dir).unwrap().any(|p|{let p=p.unwrap().path();p.extension().is_some_and(|e|e=="json")&&p.file_name().unwrap().to_string_lossy().starts_with("probe-")}));clean(&dir);assert!(result.is_ok(),"{result:?}");
    });
}

#[test]
fn per_application_choices_override_domains_only_on_tun() {
    let s = subscription::parse_link("trojan://test@vpn.example.com:443#Finland").unwrap();
    let r:Routing=serde_json::from_value(json!({"preset":"global","torrentDirect":false,"appMode":"rules","apps":[{"name":"Chat","path":"C:/Programs/Chat/chat.exe","source":"path","action":"direct"},{"name":"Browser","path":"C:\\Browser\\browser.exe","source":"path","action":"proxy"}],"custom":[{"id":"1","kind":"domain_suffix","value":"example.com","action":"block"}]})).unwrap();
    for mode in ["tun", "proxy"] {
        let c = routing::build(routing::ConfigInput {
            servers: std::slice::from_ref(&s),
            selected: &s.id,
            mode,
            routing: &r,
            catalog: &Catalog::default(),
            data: &root().join("binaries/geodata"),
            proxy_port: 28080,
            api_port: 29090,
            secret: "test",
        })
        .unwrap();
        let rules = c["route"]["rules"].as_array().unwrap();
        let indices = rules
            .iter()
            .enumerate()
            .filter(|(_, r)| r.get("process_path_regex").is_some())
            .collect::<Vec<_>>();
        if mode == "tun" {
            assert_eq!(indices.len(), 2);
            let domain = rules
                .iter()
                .position(|r| r.get("domain_suffix").is_some())
                .unwrap();
            assert!(indices.iter().all(|(i, _)| *i < domain));
            assert!(indices
                .iter()
                .all(|(_, r)| r["inbound"] == json!(["tun-in"])));
        } else {
            assert!(indices.is_empty());
        }
    }
}

#[test]
fn application_routing_reaches_the_core_config() {
    let s = subscription::parse_link("trojan://test@vpn.example.com:443#Finland").unwrap();
    let dir = scratch();
    for mode in ["include", "exclude", "rules"] {
        let r = Routing {
            app_mode: mode.into(),
            torrent_direct: false,
            apps: vec![
                crate::model::Application {
                    name: "Browser".into(),
                    path: "C:\\Program Files\\Browser (Stable)\\browser.exe".into(),
                    source: "path".into(),
                    action: "proxy".into(),
                    match_by_name: false,
                    icon: None,
                },
                crate::model::Application {
                    name: "Any Browser".into(),
                    path: "C:\\Temp\\browser.exe".into(),
                    source: "path".into(),
                    action: "direct".into(),
                    match_by_name: true,
                    icon: None,
                },
            ],
            ..Default::default()
        };
        let c = routing::build(routing::ConfigInput {
            servers: std::slice::from_ref(&s),
            selected: &s.id,
            mode: "tun",
            routing: &r,
            catalog: &Catalog::default(),
            data: &root().join("binaries/geodata"),
            proxy_port: free_port(),
            api_port: free_port(),
            secret: "test",
        })
        .unwrap();
        let rules = c["route"]["rules"].as_array().unwrap();
        let app_rule = rules
            .iter()
            .find(|r| r.get("process_path_regex").is_some())
            .unwrap();
        assert_eq!(
            app_rule["outbound"],
            if mode == "exclude" { "direct" } else { "proxy" }
        );
        let regex = app_rule["process_path_regex"][0].as_str().unwrap();
        assert!(regex.starts_with("(?i)^C:"));
        assert!(regex.contains("\\(Stable\\)"));
        assert!(regex.ends_with("\\.exe$"));
        let app_rules: Vec<_> = rules
            .iter()
            .filter(|rule| rule.get("process_path_regex").is_some())
            .collect();
        let basename_rule = app_rules.last().unwrap();
        assert_eq!(
            basename_rule["process_path_regex"][0],
            r"(?i)[/\\]browser\.exe$"
        );
        assert_eq!(
            basename_rule["outbound"],
            if mode == "include" { "proxy" } else { "direct" }
        );
        let self_rule = rules
            .iter()
            .find(|r| {
                r["process_name"]
                    .as_array()
                    .is_some_and(|p| p.contains(&json!("aqquma-vpn.exe")))
            })
            .unwrap();
        assert_eq!(self_rule["inbound"], json!(["tun-in"]));
        let path = dir.join("apps.json");
        std::fs::write(&path, c.to_string()).unwrap();
        let out = crate::platform::quiet(Command::new(binary()).args(["check", "-c"]).arg(path))
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let r = Routing {
        app_mode: "include".into(),
        ..Default::default()
    };
    assert!(routing::validate(&r).is_err());
    clean(&dir);
}

#[test]
fn torrent_bypass_respects_mode_and_explicit_rules() {
    let server = subscription::parse_link("trojan://test@example.com:443#Finland").unwrap();
    for (mode, enabled) in [("tun", true), ("proxy", true), ("tun", false)] {
        let routing = Routing {
            preset: "global".into(),
            torrent_direct: enabled,
            custom: vec![crate::model::CustomRule {
                id: "block-tracker".into(),
                kind: "domain_suffix".into(),
                value: "tracker.example".into(),
                action: "block".into(),
            }],
            ..Default::default()
        };
        let config = routing::build(routing::ConfigInput {
            servers: std::slice::from_ref(&server),
            selected: &server.id,
            mode,
            routing: &routing,
            catalog: &Catalog::default(),
            data: &root().join("binaries/geodata"),
            proxy_port: 18080,
            api_port: 19090,
            secret: "test",
        })
        .unwrap();
        let rules = config["route"]["rules"].as_array().unwrap();
        let tracker = rules
            .iter()
            .position(|rule| rule["domain_suffix"][0] == "tracker.example")
            .unwrap();
        for rule in [
            rules.iter().position(|r| r["protocol"] == "bittorrent"),
            rules.iter().position(|r| {
                r["process_path_regex"][0]
                    .as_str()
                    .is_some_and(|pattern| pattern.contains("qbittorrent"))
            }),
        ]
        .into_iter()
        .flatten()
        {
            assert!(rule > tracker);
            assert_eq!(rules[rule]["outbound"], "direct");
        }
        assert_eq!(rules.iter().any(|r| r["protocol"] == "bittorrent"), enabled);
        assert_eq!(
            rules.iter().any(|r| r.get("process_path_regex").is_some()),
            enabled && mode == "tun"
        );
        assert_eq!(config["route"]["final"], "proxy");
    }
}

#[test]
fn connection_probe_uses_fallback_when_one_site_fails() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async{
        use tokio::io::{AsyncReadExt,AsyncWriteExt};
        let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();let port=listener.local_addr().unwrap().port();
        let server=tokio::spawn(async move{for index in 0..2{let (mut stream,_)=listener.accept().await.unwrap();let mut buffer=[0u8;4096];let count=stream.read(&mut buffer).await.unwrap();let request=String::from_utf8_lossy(&buffer[..count]);assert!(request.to_lowercase().contains("authorization: bearer probe-secret"));let body=if index==0{"{\"error\":\"blocked test host\"}"}else{"{\"delay\":42}"};let status=if index==0{"504 Gateway Timeout"}else{"200 OK"};let response=format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{body}",body.len());stream.write_all(response.as_bytes()).await.unwrap();}});
        assert_eq!(crate::core::probe(&crate::core::api_client().unwrap(),port,"probe-secret","test").await.unwrap(),42);server.await.unwrap();
    });
}
