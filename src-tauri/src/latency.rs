use crate::{
    core::{self, Shared},
    model::Server,
    platform::ProcessJob,
    routing::{self, Catalog},
};
use futures_util::{stream, StreamExt};
use serde_json::{json, Value};
use std::{
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::process::{Child, Command};

struct TemporaryConfig(PathBuf);
impl Drop for TemporaryConfig {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}
pub struct ProbeSession {
    child: Child,
    _job: ProcessJob,
    _config: TemporaryConfig,
    _hybrid: Option<crate::hybrid::Session>,
    pub port: u16,
    pub secret: String,
}
impl Drop for ProbeSession {
    fn drop(&mut self) {
        let _ = self.child.start_kill();
    }
}
fn free_port() -> Result<u16, String> {
    std::net::TcpListener::bind("127.0.0.1:0")
        .and_then(|s| s.local_addr())
        .map(|a| a.port())
        .map_err(|_| "Нет свободного порта проверки".into())
}
pub fn config(servers: &[Server], port: u16, secret: &str) -> Result<Value, String> {
    let first = servers.first().ok_or("Нет серверов для проверки")?;
    let mut c = routing::build(routing::ConfigInput {
        servers,
        selected: &first.id,
        mode: "proxy",
        routing: &crate::model::Routing {
            preset: "global".into(),
            ..Default::default()
        },
        catalog: &Catalog::default(),
        data: Path::new("unused"),
        proxy_port: 1,
        api_port: port,
        secret,
    })?;
    c["inbounds"] = json!([]);
    c["log"] = json!({"disabled":true});
    Ok(c)
}
impl ProbeSession {
    pub async fn start(binary: &Path, dir: &Path, servers: &[Server]) -> Result<Self, String> {
        let mut servers = servers.to_vec();
        let hybrid = crate::hybrid::Session::start(dir, &mut servers, None).await?;
        let port = free_port()?;
        let secret = uuid::Uuid::new_v4().to_string();
        let c = config(&servers, port, &secret)?;
        let mut session = Self::launch(binary, dir, c, port, secret).await?;
        session._hybrid = hybrid;
        Ok(session)
    }
    pub(crate) async fn launch(
        binary: &Path,
        dir: &Path,
        c: Value,
        port: u16,
        secret: String,
    ) -> Result<Self, String> {
        let job = ProcessJob::new()?;
        let path = dir.join(format!(
            "probe-{}-{}.json",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        std::fs::write(&path, c.to_string())
            .map_err(|_| "Не удалось записать конфигурацию проверки")?;
        let guard = TemporaryConfig(path);
        let mut command = Command::new(binary);
        command
            .args(["run", "-c"])
            .arg(&guard.0)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        #[cfg(windows)]
        command.creation_flags(0x08000000);
        #[cfg(test)]
        command.stderr(std::fs::File::create(dir.join("probe-test.log")).map_err(|_| "Test log")?);
        let child = command
            .spawn()
            .map_err(|_| "Не удалось запустить ядро измерения задержки")?;
        let mut session = Self {
            child,
            _job: job,
            _config: guard,
            _hybrid: None,
            port,
            secret,
        };
        session
            ._job
            .assign(session.child.id().ok_or("Не найден процесс проверки")?)?;
        let client = core::api_client()?;
        tokio::time::timeout(Duration::from_secs(6), async {
            loop {
                if session
                    .child
                    .try_wait()
                    .map_err(|_| "Ошибка процесса проверки")?
                    .is_some()
                {
                    return Err("Ядро измерения завершилось при запуске".to_string());
                }
                if client
                    .get(format!("http://127.0.0.1:{port}/version"))
                    .timeout(Duration::from_millis(350))
                    .bearer_auth(&session.secret)
                    .send()
                    .await
                    .is_ok_and(|r| r.status().is_success())
                {
                    return Ok(());
                }
                tokio::time::sleep(Duration::from_millis(80)).await;
            }
        })
        .await
        .map_err(|_| "API измерения не запустился")??;
        Ok(session)
    }
}
pub async fn measure(shared: Shared, automatic: bool) -> Result<(), String> {
    let (servers, dir, binary) = {
        let e = shared.lock().await;
        if e.app.config().identifier.ends_with(".preview") {
            return Err("Preview не проверяет реальные VPN-серверы".into());
        }
        (
            e.secret
                .subscription
                .as_ref()
                .map(|s| s.servers.clone())
                .filter(|s| !s.is_empty())
                .ok_or("Нет серверов для измерения")?,
            e.dir.clone(),
            core::Engine::binary(),
        )
    };
    // Hysteria2 is QUIC/UDP. Keep its authenticated proxy check separate from
    // TCP handshakes so a closed TCP listener never marks working QUIC as dead.
    let quic: Vec<_> = servers
        .iter()
        .filter(|s| s.outbound["type"] == "hysteria2")
        .cloned()
        .collect();
    let session = if quic.is_empty() {
        None
    } else {
        Some(ProbeSession::start(&binary, &dir, &quic).await?)
    };
    let quic_api = session.as_ref().map(|s| (s.port, s.secret.clone()));
    let count = servers.len();
    let client = core::api_client()?;
    let mut pending = stream::iter(servers)
        .map(|s| {
            let client = client.clone();
            let quic_api = quic_api.clone();
            async move {
                let mut result = crate::tcp_ping::measure(&s).await;
                if s.outbound["type"] == "hysteria2" {
                    let mut values = vec![];
                    if let Some((port, secret)) = quic_api {
                        for _ in 0..3 {
                            if let Ok(value) = core::probe(&client, port, &secret, &s.id).await {
                                values.push(value);
                            }
                        }
                    }
                    // Prefer the requested TCP latency where a TCP listener exists,
                    // but never confuse it with Hysteria2 authentication/availability.
                    if result.ping.is_none() || values.is_empty() {
                        result = crate::tcp_ping::summarize(values, 3, "quic");
                    } else {
                        result.failures =
                            result.failures.max(3u8.saturating_sub(values.len() as u8));
                    }
                }
                (s.id, result)
            }
        })
        .buffer_unordered(12);
    let mut complete = 0;
    while let Some((id, measurement)) = pending.next().await {
        let mut e = shared.lock().await;
        if automatic && !e.prefs.autopilot {
            break;
        }
        if let Some(server) = e
            .secret
            .subscription
            .as_mut()
            .and_then(|s| s.servers.iter_mut().find(|s| s.id == id))
        {
            measurement.apply(server);
        }
        complete += 1;
        if complete % 6 == 0 || complete == count {
            e.emit();
        }
    }
    Ok(())
}
pub async fn candidate(shared: Shared, server: &Server) -> Result<u64, String> {
    let (dir, binary) = {
        let e = shared.lock().await;
        if e.app.config().identifier.ends_with(".preview") {
            return Err("Preview не проверяет серверы".into());
        }
        (e.dir.clone(), core::Engine::binary())
    };
    let session = ProbeSession::start(&binary, &dir, std::slice::from_ref(server)).await?;
    core::probe(
        &core::api_client()?,
        session.port,
        &session.secret,
        &server.id,
    )
    .await
}
