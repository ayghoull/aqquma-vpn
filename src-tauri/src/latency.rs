use crate::{
    core::{self, Shared},
    model::Server,
    platform::ProcessJob,
    probe_network::ProbeNetwork,
    routing::{self, Catalog},
    tcp_ping::{self, Measurement},
};
use futures_util::{stream, StreamExt};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    future::Future,
    net::{IpAddr, SocketAddr},
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::process::{Child, Command};
use tokio::time::{self, Instant};

const TCP_CONCURRENCY: usize = 12;
const PROXY_CONCURRENCY: usize = 3;
const BATCH_BUDGET: Duration = Duration::from_secs(45);
const PROXY_START_BUDGET: Duration = Duration::from_secs(10);
const PROXY_SAMPLE_BUDGET: Duration = Duration::from_secs(16);
const GENERATION_POLL: Duration = Duration::from_millis(250);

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
    async fn start(
        binary: &Path,
        dir: &Path,
        servers: &[Server],
        network: &ProbeNetwork,
    ) -> Result<Self, String> {
        let mut servers = servers.to_vec();
        pin_probe_endpoints(&mut servers, network).await?;
        let hybrid = crate::hybrid::Session::start_probe(dir, &mut servers, network).await?;
        bind_sing_box_peers(&mut servers, network)?;
        let port = free_port()?;
        let secret = uuid::Uuid::new_v4().to_string();
        let mut c = config(&servers, port, &secret)?;
        // An auxiliary sing-box only sees the global default interface, which
        // can already be our TUN. Windows probe peers are explicitly bound.
        if cfg!(windows) {
            c["route"]["auto_detect_interface"] = json!(false);
        }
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
        let guard = TemporaryConfig(path);
        std::fs::write(&guard.0, c.to_string())
            .map_err(|_| "Не удалось записать конфигурацию проверки")?;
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

async fn pin_probe_endpoints(servers: &mut [Server], network: &ProbeNetwork) -> Result<(), String> {
    crate::subscription::pin_with(servers, None, |host| async move {
        let mut addresses = lookup_probe_host(&host, 443).await;
        // Validate the entire answer before discarding unsupported IP families.
        if !crate::subscription::public_endpoints(&addresses) {
            return vec![];
        }
        addresses.retain(|address| network.supports(address.ip()));
        addresses
    })
    .await?;
    for server in servers
        .iter_mut()
        .filter(|server| !server.provider_json && !server.is_auto)
    {
        let (host, port) = tcp_ping::endpoint(server).ok_or("Нет адреса проверки")?;
        let addresses = time::timeout(Duration::from_secs(3), lookup_probe_host(&host, port))
            .await
            .unwrap_or_default();
        let address = addresses
            .into_iter()
            .filter(|address| network.supports(address.ip()))
            .min_by_key(|address| address.ip().to_canonical().is_ipv6())
            .ok_or("Нет доступного адреса проверки")?;
        // TLS server_name and XHTTP Host belong to the imported profile and
        // preserve the original hostname when the network destination is IP.
        server.outbound["server"] = json!(address.ip().to_canonical());
    }
    Ok(())
}

async fn lookup_probe_host(host: &str, port: u16) -> Vec<SocketAddr> {
    let host = host.trim_matches(['[', ']']);
    tokio::net::lookup_host((host, port))
        .await
        .map(|addresses| addresses.take(65).collect())
        .unwrap_or_default()
}

fn bind_sing_box_peers(servers: &mut [Server], network: &ProbeNetwork) -> Result<(), String> {
    for server in servers {
        let address = server.outbound["server"]
            .as_str()
            .and_then(|host| host.parse::<IpAddr>().ok())
            .ok_or("Нет закреплённого адреса проверки")?;
        if let Some(name) = network.interface_name(address).map_err(|e| e.to_string())? {
            server.outbound["bind_interface"] = json!(name);
        }
    }
    Ok(())
}

pub async fn measure(shared: Shared) -> Result<(), String> {
    let (servers, dir, generation) = {
        let e = shared.lock().await;
        if e.app.config().identifier.ends_with(".preview") {
            return Err("Preview не проверяет реальные VPN-серверы".into());
        }
        let Some(sub) = &e.secret.subscription else {
            return Ok(());
        };
        (
            sub.servers.clone(),
            e.dir.clone(),
            e.subscription_generation,
        )
    };
    let binary = core::Engine::binary();
    let count = servers.len();
    let mut complete = 0;
    let work = measure_profiles(servers, &dir, &binary, BATCH_BUDGET, |id, measurement| {
        complete += 1;
        let complete = complete;
        let shared = shared.clone();
        async move {
            let mut e = shared.lock().await;
            if e.subscription_generation != generation {
                return false;
            }
            if let Some(server) = e
                .secret
                .subscription
                .as_mut()
                .and_then(|s| s.servers.iter_mut().find(|s| s.id == id))
            {
                measurement.apply(server);
            }
            if complete == 1 || complete % 6 == 0 || complete == count {
                e.emit();
            }
            true
        }
    });
    run_while_current(
        generation,
        || async { shared.lock().await.subscription_generation },
        work,
    )
    .await;
    Ok(())
}

async fn run_while_current<F, G, W>(generation: u64, mut read_generation: F, work: W)
where
    F: FnMut() -> G,
    G: Future<Output = u64>,
    W: Future<Output = ()>,
{
    let changed = async {
        while read_generation().await == generation {
            time::sleep(GENERATION_POLL).await;
        }
    };
    tokio::select! {
        biased;
        _ = changed => {}
        _ = work => {}
    }
}

async fn proxy_samples(
    client: &reqwest::Client,
    port: u16,
    secret: &str,
    id: &str,
    kind: &'static str,
    budget: Duration,
) -> Measurement {
    let deadline = Instant::now() + budget;
    let mut values = Vec::with_capacity(3);
    for _ in 0..3 {
        match time::timeout_at(deadline, core::probe(client, port, secret, id)).await {
            Ok(Ok(value)) => values.push(value),
            Ok(Err(_)) => {}
            Err(_) => break,
        }
    }
    tcp_ping::summarize(values, 3, kind)
}

fn measurement_kind(server: &Server) -> &'static str {
    if server.is_auto {
        "proxy"
    } else if server.outbound["type"] == "hysteria2" {
        "quic"
    } else {
        "tcp"
    }
}

async fn proxy_measurement(
    server: &Server,
    kind: &'static str,
    dir: &Path,
    binary: &Path,
    client: Option<&reqwest::Client>,
    network: &ProbeNetwork,
) -> Measurement {
    let Some(client) = client else {
        return tcp_ping::summarize(vec![], 3, kind);
    };
    let Ok(Ok(session)) = time::timeout(
        PROXY_START_BUDGET,
        ProbeSession::start(binary, dir, std::slice::from_ref(server), network),
    )
    .await
    else {
        return tcp_ping::summarize(vec![], 3, kind);
    };
    proxy_samples(
        client,
        session.port,
        &session.secret,
        &server.id,
        kind,
        PROXY_SAMPLE_BUDGET,
    )
    .await
}

async fn measure_profiles<F, G>(
    servers: Vec<Server>,
    dir: &Path,
    binary: &Path,
    budget: Duration,
    mut publish: F,
) where
    F: FnMut(String, Measurement) -> G,
    G: Future<Output = bool>,
{
    let mut unfinished: HashMap<_, _> = servers
        .iter()
        .map(|server| (server.id.clone(), measurement_kind(server)))
        .collect();
    let (tcp, proxied): (Vec<_>, Vec<_>) = servers
        .into_iter()
        .partition(|server| measurement_kind(server) == "tcp");
    let client = core::api_client().ok();
    let network = &ProbeNetwork::discover();
    {
        let tcp = stream::iter(tcp)
            .map(|server| async move {
                let result = tcp_ping::measure_on(&server, network).await;
                (server.id, result)
            })
            .buffer_unordered(TCP_CONCURRENCY);
        let proxy = stream::iter(proxied)
            .map(|server| {
                let client = client.as_ref();
                async move {
                    let kind = measurement_kind(&server);
                    let result =
                        proxy_measurement(&server, kind, dir, binary, client, network).await;
                    (server.id, result)
                }
            })
            .buffer_unordered(PROXY_CONCURRENCY);
        let mut pending = stream::select(tcp, proxy);
        let deadline = time::sleep(budget);
        tokio::pin!(deadline);
        loop {
            let result = tokio::select! {
                biased;
                _ = &mut deadline => break,
                result = pending.next() => result,
            };
            let Some((id, measurement)) = result else {
                break;
            };
            unfinished.remove(&id);
            if !publish(id, measurement).await {
                return;
            }
        }
    }
    for (id, kind) in unfinished {
        if !publish(id, tcp_ping::summarize(vec![], 3, kind)).await {
            return;
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        collections::HashMap,
        future,
        sync::atomic::{AtomicU64, Ordering},
    };
    use tokio::net::TcpListener;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!("aqquma-probe-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[tokio::test]
    async fn broken_quic_launcher_leaves_tcp_available() {
        let dir = Scratch::new();
        let tcp_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let quic_tcp_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let tcp = loopback_profile("trojan", &tcp_listener);
        let mut quic = loopback_profile("hy2", &quic_tcp_listener);
        quic.ping = Some(25);
        let mut results = HashMap::new();

        measure_profiles(
            vec![quic.clone(), tcp.clone()],
            &dir.0,
            &dir.0.join("missing-core"),
            Duration::from_secs(3),
            |id, measurement| {
                results.insert(id, measurement);
                future::ready(true)
            },
        )
        .await;

        assert!(results[&tcp.id].ping.is_some());
        assert_eq!(results[&tcp.id].kind, "tcp");
        assert_eq!(results[&tcp.id].failures, 0);
        results[&quic.id].apply(&mut quic);
        assert_eq!(quic.ping, None);
        assert_eq!(quic.ping_failures, 3);
        assert_eq!(quic.latency_kind, "quic");
        assert!(
            tokio::time::timeout(Duration::from_millis(30), quic_tcp_listener.accept())
                .await
                .is_err(),
            "A UDP profile must not open TCP connections to its endpoint"
        );
        assert!(!std::fs::read_dir(&dir.0).unwrap().any(|entry| {
            entry
                .unwrap()
                .file_name()
                .to_string_lossy()
                .ends_with(".json")
        }));
    }

    #[tokio::test]
    async fn unavailable_auto_group_reports_proxy_latency_failure() {
        let dir = Scratch::new();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut auto = loopback_profile("trojan", &listener);
        auto.is_auto = true;
        let mut results = HashMap::new();

        measure_profiles(
            vec![auto.clone()],
            &dir.0,
            &dir.0.join("missing-core"),
            Duration::from_secs(3),
            |id, measurement| {
                results.insert(id, measurement);
                future::ready(true)
            },
        )
        .await;

        assert_eq!(results[&auto.id].ping, None);
        assert_eq!(results[&auto.id].kind, "proxy");
        assert!(
            tokio::time::timeout(Duration::from_millis(30), listener.accept())
                .await
                .is_err(),
            "An Auto profile must go through its validated group"
        );
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn quic_peer_binding_preserves_tls_name_and_skips_loopback() {
        let network = ProbeNetwork::fixture(Some("Internet IPv4"), None);
        let server =
            crate::subscription::parse_link("hy2://fixture@1.1.1.1:443?sni=example.com#QUIC")
                .unwrap();
        let mut peers = [server];
        pin_probe_endpoints(&mut peers, &network).await.unwrap();
        bind_sing_box_peers(&mut peers, &network).unwrap();
        assert_eq!(peers[0].outbound["server"], "1.1.1.1");
        assert_eq!(peers[0].outbound["bind_interface"], "Internet IPv4");
        assert_eq!(peers[0].outbound["tls"]["server_name"], "example.com");

        peers[0].outbound = json!({"type":"socks","server":"127.0.0.1","server_port":1234});
        bind_sing_box_peers(&mut peers, &ProbeNetwork::default()).unwrap();
        assert!(peers[0].outbound.get("bind_interface").is_none());
    }

    #[tokio::test]
    async fn stalled_proxy_api_produces_a_failed_result_within_the_profile_budget() {
        let api = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = api.local_addr().unwrap().port();
        let measurement = tokio::time::timeout(
            Duration::from_millis(500),
            proxy_samples(
                &core::api_client().unwrap(),
                port,
                "local-fixture",
                "profile-id",
                "quic",
                Duration::from_millis(60),
            ),
        )
        .await
        .expect("A stalled API request exceeded the profile budget");

        assert_eq!(measurement.ping, None);
        assert_eq!(measurement.failures, 3);
        assert_eq!(measurement.kind, "quic");
    }

    #[tokio::test]
    async fn subscription_replacement_cancels_an_inflight_batch() {
        let generation = AtomicU64::new(1);
        let work = async {
            generation.store(2, Ordering::SeqCst);
            future::pending::<()>().await;
        };
        tokio::time::timeout(
            Duration::from_secs(1),
            run_while_current(1, || future::ready(generation.load(Ordering::SeqCst)), work),
        )
        .await
        .expect("The batch kept running after the subscription changed");
    }

    #[tokio::test]
    async fn expired_batch_publishes_unavailable_results_for_unfinished_profiles() {
        let dir = Scratch::new();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let profile = loopback_profile("trojan", &listener);
        let mut results = HashMap::new();
        measure_profiles(
            vec![profile.clone()],
            &dir.0,
            &dir.0.join("missing-core"),
            Duration::from_millis(5),
            |id, measurement| {
                results.insert(id, measurement);
                future::ready(true)
            },
        )
        .await;

        assert_eq!(results[&profile.id].ping, None);
        assert_eq!(results[&profile.id].failures, 3);
    }

    fn loopback_profile(protocol: &str, listener: &TcpListener) -> Server {
        let mut profile = crate::subscription::parse_link(&format!(
            "{protocol}://fixture@example.com:443#Fixture"
        ))
        .unwrap();
        profile.outbound["server"] = json!("127.0.0.1");
        profile.outbound["server_port"] = json!(listener.local_addr().unwrap().port());
        profile
    }
}
