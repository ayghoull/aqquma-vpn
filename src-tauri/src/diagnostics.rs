//! Explicit command-line diagnostic; credentials never enter reports or stdout.
//! --diagnose-core uses an explicit local proxy without touching Windows proxy.
//! This diagnostic never creates a TUN adapter.
use crate::{core, model::now, platform, routing, storage};
use serde_json::json;
use std::{
    path::PathBuf,
    process::{Command, Stdio},
    time::Duration,
};

struct Session {
    child: std::process::Child,
    path: PathBuf,
    _job: platform::ProcessJob,
}
impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_file(&self.path);
    }
}
fn port() -> Result<u16, String> {
    std::net::TcpListener::bind("127.0.0.1:0")
        .and_then(|s| s.local_addr())
        .map(|a| a.port())
        .map_err(|_| "Нет свободного порта".into())
}
pub fn requested() -> bool {
    let args = std::env::args().collect::<Vec<_>>();
    let subscription_only = args.iter().any(|a| a == "--diagnose-subscription");
    if !subscription_only && !args.iter().any(|a| a == "--diagnose-core") {
        return false;
    }
    let dir = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_default()
        .join("com.aqquma.vpn");
    let result = tokio::runtime::Runtime::new()
        .map_err(|_| "Не удалось создать среду диагностики".to_string())
        .and_then(|rt| {
            rt.block_on(async {
                if subscription_only {
                    inspect_subscription(&dir).await
                } else {
                    run(&dir).await
                }
            })
        });
    let report = match result {
        Ok(v) => v,
        Err(error) => {
            json!({"ok":false,"mode":"proxy","time":now(),"error":error})
        }
    };
    let name = if subscription_only {
        "diagnostic-subscription.json"
    } else if args.iter().any(|a| a == "--hysteria2") {
        "diagnostic-hysteria2.json"
    } else {
        "diagnostic-proxy.json"
    };
    let _ = std::fs::write(dir.join(name), serde_json::to_vec_pretty(&report).unwrap());
    println!("{report}");
    true
}
async fn inspect_subscription(dir: &std::path::Path) -> Result<serde_json::Value, String> {
    let secrets = storage::load(dir)?;
    if secrets.url.is_empty() {
        return Err("Нет сохранённой подписки".into());
    }
    let sub = crate::subscription::fetch(&secrets.url, &secrets.device).await?;
    Ok(
        json!({"ok":true,"mode":"subscription-only","time":now(),"profiles":sub.servers.len(),"autoProfiles":sub.servers.iter().filter(|s|s.is_auto).count(),"ordinaryProfiles":sub.servers.iter().filter(|s|!s.is_auto).count(),"hysteria2Profiles":sub.servers.iter().filter(|s|s.outbound["type"]=="hysteria2").count(),"warnings":sub.warnings.len(),"coreStarted":false,"networkSettingsChanged":false,"cacheChanged":false}),
    )
}
async fn run(dir: &std::path::Path) -> Result<serde_json::Value, String> {
    if dir.join("proxy-recovery.json").exists() {
        return Err("Сначала отключите текущее подключение AQQUMA".into());
    }
    let secrets = storage::load(dir)?;
    let sub = secrets
        .subscription
        .as_ref()
        .ok_or("Не найдена сохранённая подписка")?;
    if sub.expire.is_some_and(|t| t <= now()) {
        return Err("Подписка истекла".into());
    }
    let selected = if std::env::args().any(|a| a == "--hysteria2") {
        sub.servers
            .iter()
            .find(|s| s.outbound["type"] == "hysteria2")
            .ok_or("Нет совместимого Hysteria2-профиля")?
    } else {
        sub.servers.first().ok_or("Нет серверов")?
    };
    let catalog = storage::load_catalog(dir);
    let proxy_port = port()?;
    let api_port = port()?;
    let token = uuid::Uuid::new_v4().to_string();
    let mut servers = vec![selected.clone()];
    let _hybrid = crate::hybrid::Session::start(dir, &mut servers, Some(&selected.id)).await?;
    let config = routing::build(routing::ConfigInput {
        servers: &servers,
        selected: &selected.id,
        mode: "proxy",
        routing: &crate::model::Routing {
            preset: "global".into(),
            ..Default::default()
        },
        catalog: &catalog,
        data: &dir.join("geodata"),
        proxy_port,
        api_port,
        secret: &token,
    })?;
    let path = dir.join(format!("diagnostic-{}.json", std::process::id()));
    std::fs::write(&path, config.to_string())
        .map_err(|_| "Не удалось записать тестовую конфигурацию")?;
    let binary = if cfg!(debug_assertions) {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("binaries/sing-box-x86_64-pc-windows-msvc.exe")
    } else {
        std::env::current_exe()
            .map_err(|_| "Не найден клиент")?
            .with_file_name("sing-box.exe")
    };
    let job = platform::ProcessJob::new()?;
    let log_path = dir.join("diagnostic-core.log");
    let mut cmd = Command::new(binary);
    platform::quiet(&mut cmd)
        .args(["run", "-c"])
        .arg(&path)
        .stdout(Stdio::null())
        .stderr(
            std::fs::File::create(&log_path)
                .map_err(|_| "Не удалось открыть журнал диагностики")?,
        );
    let child = match cmd.spawn() {
        Ok(c) => c,
        Err(_) => {
            let _ = std::fs::remove_file(&path);
            return Err("Не удалось запустить ядро".into());
        }
    };
    let mut session = Session {
        child,
        path,
        _job: job,
    };
    session._job.assign(session.child.id())?;
    let api = core::api_client()?;
    let mut ready = false;
    for _ in 0..60 {
        if session
            .child
            .try_wait()
            .map_err(|_| "Не удалось проверить ядро")?
            .is_some()
        {
            break;
        }
        if api
            .get(format!("http://127.0.0.1:{api_port}/version"))
            .timeout(Duration::from_millis(300))
            .bearer_auth(&token)
            .send()
            .await
            .is_ok_and(|r| r.status().is_success())
        {
            ready = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    if !ready {
        return Err("Ядро не запустилось. Подробности в локальном diagnostic-core.log".into());
    }
    let delay = core::probe(&api, api_port, &token, &selected.id).await?;
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(15));
    let client = client.proxy(
        reqwest::Proxy::http(format!("http://127.0.0.1:{proxy_port}"))
            .map_err(|_| "Не удалось создать тестовый прокси")?,
    );
    let client = client
        .build()
        .map_err(|_| "Не удалось создать HTTP-клиент")?;
    let mut http_status = 0u16;
    for url in [
        "https://www.gstatic.com/generate_204",
        "https://cp.cloudflare.com/generate_204",
        "https://www.microsoft.com/favicon.ico",
    ] {
        if let Ok(response) = client.get(url).timeout(Duration::from_secs(6)).send().await {
            if response.status().is_success() {
                http_status = response.status().as_u16();
                break;
            }
        }
    }
    if http_status == 0 {
        return Err("Контрольные HTTPS-сайты через локальный прокси не ответили".into());
    }
    let totals = api
        .get(format!("http://127.0.0.1:{api_port}/connections"))
        .bearer_auth(&token)
        .send()
        .await
        .ok();
    let totals = if let Some(r) = totals {
        r.json::<serde_json::Value>().await.ok()
    } else {
        None
    };
    let bytes = totals
        .as_ref()
        .and_then(|v| v["downloadTotal"].as_u64())
        .unwrap_or(0);
    drop(client);
    drop(session);
    let _ = std::fs::remove_file(log_path);
    Ok(
        json!({"ok":true,"time":now(),"mode":"proxy","coreStarted":true,"outboundHttpsVerified":true,"httpStatus":http_status,"latencyMs":delay,"downloadBytes":bytes,"country":selected.country,"protocol":selected.protocol,"systemProxyChanged":false,"coreStopped":true,"temporaryConfigRemoved":true}),
    )
}
