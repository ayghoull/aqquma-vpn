use crate::{
    model::*,
    platform::{self, ProcessJob},
    routing::{self, Catalog},
    storage::{self, Secrets},
};
use serde_json::Value;
use std::{
    collections::VecDeque,
    path::PathBuf,
    process::Stdio,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter};
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    process::{Child, Command},
    sync::Mutex,
};
pub type Shared = Arc<Mutex<Engine>>;
pub struct Engine {
    pub app: AppHandle,
    pub dir: PathBuf,
    pub secret: Secrets,
    pub prefs: Preferences,
    pub catalog: Catalog,
    pub status: String,
    pub selected: Option<String>,
    pub connected_at: Option<u64>,
    pub error: Option<String>,
    pub user_location: Option<UserLocation>,
    pub subscription_generation: u64,
    pub connection_generation: u64,
    pub connection_intent: Arc<AtomicU64>,
    pub session_intent: u64,
    child: Option<Child>,
    job: Option<ProcessJob>,
    api_port: u16,
    api_secret: String,
    logs: VecDeque<LogEntry>,
    pub support_reports: crate::support_reports::Recorder,
    pub connection_log: crate::connection_log::Journal,
    pub support_proxy_port: Option<u16>,
    down: u64,
    up: u64,
    down_speed: u64,
    up_speed: u64,
    last: Instant,
    watchdog_started: bool,
    verified: bool,
    connection_warning: Option<String>,
    retry_at: Option<Instant>,
    reconnect_attempts: u8,
    last_tick: Instant,
    healthy_since: Instant,
    traffic_task: Option<tokio::task::JoinHandle<()>>,
    traffic: Arc<crate::metrics::Counters>,
    hybrid: Option<crate::hybrid::Session>,
    network: Option<routing::NetworkReport>,
    pub local_proxy: Option<LocalProxy>,
}

#[derive(Clone, serde::Serialize)]
pub struct LocalProxy {
    pub address: String,
    pub username: &'static str,
    pub password: String,
}

impl LocalProxy {
    pub(crate) fn configure(config: &mut serde_json::Value, port: u16) -> Self {
        let proxy = Self {
            address: format!("127.0.0.1:{port}"),
            username: "aqquma",
            password: uuid::Uuid::new_v4().simple().to_string(),
        };
        config["inbounds"][0]["users"] =
            serde_json::json!([{"username":proxy.username,"password":proxy.password}]);
        proxy
    }
}
impl Engine {
    pub fn new(app: AppHandle, dir: PathBuf) -> Result<Self, String> {
        platform::lock_directory(&dir)?;
        crate::updates::init(&dir);
        platform::recover_proxy(&dir, None)?;
        let secret = storage::load(&dir)?;
        let prefs = storage::load_preferences(&dir);
        routing::validate(&prefs.routing)?;
        let selected = secret
            .subscription
            .as_ref()
            .and_then(|s| {
                s.servers
                    .iter()
                    .find(|server| Some(server.id.as_str()) == secret.last_connected_id.as_deref())
                    .or_else(|| s.servers.first())
            })
            .map(|s| s.id.clone());
        Ok(Self {
            app,
            dir: dir.clone(),
            secret,
            prefs,
            catalog: storage::load_catalog(&dir),
            status: "disconnected".into(),
            selected,
            connected_at: None,
            error: None,
            user_location: Some(UserLocation::moscow()),
            subscription_generation: 0,
            connection_generation: 0,
            connection_intent: Arc::new(AtomicU64::new(0)),
            session_intent: 0,
            child: None,
            job: None,
            api_port: 0,
            api_secret: String::new(),
            logs: VecDeque::new(),
            support_reports: crate::support_reports::Recorder::default(),
            connection_log: crate::connection_log::Journal::default(),
            support_proxy_port: None,
            down: 0,
            up: 0,
            down_speed: 0,
            up_speed: 0,
            last: Instant::now(),
            watchdog_started: false,
            verified: false,
            connection_warning: None,
            retry_at: None,
            reconnect_attempts: 0,
            last_tick: Instant::now(),
            healthy_since: Instant::now(),
            traffic_task: None,
            traffic: Arc::new(crate::metrics::Counters::default()),
            hybrid: None,
            network: None,
            local_proxy: None,
        })
    }
    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            status: self.status.clone(),
            selected_id: self.selected.clone(),
            connected_at: self.connected_at,
            subscription: self.secret.subscription.clone(),
            preferences: self.prefs.clone(),
            download_speed: self.down_speed,
            upload_speed: self.up_speed,
            download_total: self.down,
            upload_total: self.up,
            core_version: if self.hybrid.is_some() {
                format!(
                    "sing-box {} + Xray {}",
                    crate::updates::current_version("sing-box"),
                    crate::updates::current_version("xray")
                )
            } else {
                format!("sing-box {}", crate::updates::current_version("sing-box"))
            },
            error: self.error.clone(),
            verified: self.verified,
            connection_warning: self.connection_warning.clone(),
            user_location: self.user_location.clone(),
            connection_generation: self.connection_generation,
            logs: self.logs.iter().cloned().collect(),
            network: self.network.clone(),
            routing_catalog_version: self.catalog.version.clone(),
        }
    }
    pub fn emit(&self) {
        let _ = self.app.emit("vpn-state", self.snapshot());
    }
    pub fn clear_log(&mut self) {
        self.logs.clear();
    }
    pub fn log(&mut self, level: &str, message: &str) {
        self.log_for_connection(level, message, self.connection_generation);
    }
    fn log_for_connection(&mut self, level: &str, message: &str, connection_generation: u64) {
        // Never retain profile URIs, subscription tokens or credential fields.
        let lower = message.to_ascii_lowercase();
        let hidden = [
            "vless://",
            "vmess://",
            "trojan://",
            "ss://",
            "hysteria2://",
            "hy2://",
            "sub.aqquma.online/",
            "password",
            "private_key",
            "public_key",
            "uuid",
        ];
        let clean = if hidden.iter().any(|s| lower.contains(s)) {
            "[Чувствительные данные скрыты]".into()
        } else {
            clean_terminal_line(message)
        };
        if self.logs.len() >= 256 {
            self.logs.pop_front();
        }
        let time = now();
        if self.prefs.send_diagnostics {
            self.support_reports
                .record(time, connection_generation, level, &clean);
        }
        let entry = LogEntry {
            time,
            level: level.into(),
            message: clean,
            connection_generation,
        };
        let _ = self.app.emit("vpn-log", &entry);
        self.logs.push_back(entry);
    }
    fn runtime_path(&self) -> PathBuf {
        self.dir
            .join(format!("runtime-{}.json", std::process::id()))
    }
    pub fn binary() -> PathBuf {
        crate::updates::active_binary(
            "sing-box",
            if cfg!(debug_assertions) {
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("binaries/sing-box-x86_64-pc-windows-msvc.exe")
            } else {
                std::env::current_exe()
                    .unwrap_or_default()
                    .with_file_name("sing-box.exe")
            },
        )
    }
    pub async fn stop(&mut self) -> Result<(), String> {
        let was_connected = self.status == "connected";
        if let Some(task) = self.traffic_task.take() {
            task.abort();
        }
        self.cancel_reconnect();
        self.status = "disconnecting".into();
        self.emit();
        if let Some(mut child) = self.child.take() {
            let _ = child.kill().await;
            let _ = child.wait().await;
        }
        self.job.take();
        self.hybrid.take();
        self.network = None;
        self.local_proxy = None;
        self.support_proxy_port = None;
        let result = platform::recover_proxy(&self.dir, Some(std::process::id()));
        let _ = std::fs::remove_file(self.runtime_path());
        self.connected_at = None;
        self.verified = false;
        self.connection_warning = None;
        self.down_speed = 0;
        self.up_speed = 0;
        self.status = "disconnected".into();
        self.error = None;
        if let Err(e) = &result {
            self.status = "error".into();
            self.error = Some(e.clone());
            self.log("error", e)
        } else {
            self.log("info", "VPN отключён; системные настройки восстановлены");
        }
        self.emit();
        if was_connected && result.is_ok() {
            crate::sound::play(&self.prefs.sound_profile, false);
        }
        result
    }
    pub async fn connect(&mut self, id: &str, shared: Shared) -> Result<(), String> {
        if self.app.config().identifier.ends_with(".preview") {
            return Err("Демонстрационный запуск не создаёт VPN-подключения".into());
        }
        if self.status == "connected" && self.selected.as_deref() == Some(id) {
            return Ok(());
        }
        if self.child.is_some() {
            self.stop().await?;
        }
        if self.command_cancelled() {
            return Ok(());
        }
        self.error = None;
        self.retry_at = None;
        if self.prefs.mode == "tun" && !platform::is_admin() {
            return Err("Для TUN нужны права администратора. Откройте настройки и перезапустите приложение с повышением прав.".into());
        }
        let sub = self
            .secret
            .subscription
            .as_ref()
            .ok_or("Добавьте подписку AQQUMA VPN")?;
        if let Some(error) = sub.connection_error(now()) {
            return Err(error.into());
        }
        let server = sub
            .servers
            .iter()
            .find(|s| s.id == id)
            .ok_or("Сервер не найден")?;
        self.selected = Some(server.id.clone());
        self.status = "connecting".into();
        self.connection_generation = self.connection_generation.wrapping_add(1);
        self.emit();
        let intent = self.connection_intent.clone();
        let expected = self.session_intent;
        let result = tokio::select! {biased;
            _=crate::health::cancelled(intent,expected)=>Err("Подключение отменено".to_string()),
            result=self.start_inner(shared)=>result,
        };
        if self.command_cancelled() {
            let _ = self.stop().await;
            return Ok(());
        }
        if let Err(e) = &result {
            let _ = self.stop().await;
            self.error = Some(e.clone());
            self.status = "error".into();
            self.log("error", e);
            self.emit();
        }
        result
    }
    async fn start_inner(&mut self, shared: Shared) -> Result<(), String> {
        let port = free_port()?;
        self.api_port = free_port()?;
        while self.api_port == port {
            self.api_port = free_port()?;
        }
        self.api_secret = uuid::Uuid::new_v4().to_string();
        let data = self.dir.join("geodata");
        let mut servers = self
            .secret
            .subscription
            .as_ref()
            .unwrap()
            .servers
            .iter()
            .filter(|server| Some(&server.id) == self.selected.as_ref())
            .cloned()
            .collect::<Vec<_>>();
        self.hybrid =
            crate::hybrid::Session::start(&self.dir, &mut servers, self.selected.as_deref())
                .await?;
        let direct_ipv4 = self.prefs.mode == "tun"
            && crate::probe_network::ProbeNetwork::discover().has_ipv4_without_ipv6();
        let mut config = routing::build_with_uplink(
            routing::ConfigInput {
                servers: &servers,
                selected: self.selected.as_deref().unwrap(),
                mode: &self.prefs.mode,
                routing: &self.prefs.routing,
                catalog: &self.catalog,
                data: &data,
                proxy_port: port,
                api_port: self.api_port,
                secret: &self.api_secret,
            },
            direct_ipv4,
        )?;
        let local_proxy =
            (self.prefs.mode == "proxy-only").then(|| LocalProxy::configure(&mut config, port));
        let network = routing::report(&config);
        config["log"]["level"] = serde_json::json!(if self.prefs.record_connections {
            "debug"
        } else {
            "warn"
        });
        let path = self.runtime_path();
        std::fs::write(
            &path,
            serde_json::to_vec(&config).map_err(|_| "Ошибка конфигурации")?,
        )
        .map_err(|_| "Не удалось записать конфигурацию ядра")?;
        let bin = Self::binary();
        if !bin.is_file() {
            return Err("Ядро sing-box не найдено. Переустановите приложение или выполните npm run core:download.".into());
        }
        let check = tokio::time::timeout(
            Duration::from_secs(10),
            hidden(&mut Command::new(&bin))
                .kill_on_drop(true)
                .args(["check", "-c"])
                .arg(&path)
                .output(),
        )
        .await
        .map_err(|_| "Ядро не завершило проверку конфигурации")?
        .map_err(|_| "Не удалось запустить ядро")?;
        if !check.status.success() {
            self.log("error", &String::from_utf8_lossy(&check.stderr));
            return Err("Ядро отклонило конфигурацию. Подробности в журнале.".into());
        }
        if !self.watchdog_started {
            platform::spawn_watchdog(&self.dir)?;
            self.watchdog_started = true;
        }
        let job = ProcessJob::new()?;
        let mut cmd = Command::new(&bin);
        hidden(&mut cmd)
            .args(["--disable-color", "run", "-c"])
            .arg(path)
            .current_dir(&self.dir)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .stdin(Stdio::null())
            .kill_on_drop(true);
        let mut child = cmd.spawn().map_err(|_| "Не удалось запустить sing-box")?;
        if let Err(e) = job.assign(child.id().ok_or("Не найден процесс ядра")?) {
            let _ = child.kill().await;
            return Err(e);
        }
        if let Some(out) = child.stdout.take() {
            read_log(out, shared.clone(), self.connection_generation);
        }
        if let Some(err) = child.stderr.take() {
            read_log(err, shared.clone(), self.connection_generation);
        }
        self.job = Some(job);
        self.child = Some(child);
        let client = api_client()?;
        let mut ready = false;
        let readiness_deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < readiness_deadline {
            if self
                .child
                .as_mut()
                .unwrap()
                .try_wait()
                .map_err(|_| "Ошибка состояния ядра")?
                .is_some()
            {
                return Err("Ядро завершилось во время запуска. Откройте журнал.".into());
            }
            if client
                .get(format!("http://127.0.0.1:{}/version", self.api_port))
                .timeout(Duration::from_millis(200))
                .bearer_auth(&self.api_secret)
                .send()
                .await
                .is_ok_and(|r| r.status().is_success())
            {
                ready = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        if !ready {
            return Err("Локальный API ядра не запустился".into());
        }
        if self.prefs.mode == "proxy" {
            platform::enable_proxy(&self.dir, port)?;
        }
        self.network = Some(network);
        self.local_proxy = local_proxy;
        self.support_proxy_port = (self.prefs.mode == "tun").then_some(port);
        self.verified = false;
        self.connection_warning = None;
        self.traffic = Arc::new(crate::metrics::Counters::default());
        self.traffic_task = Some(crate::metrics::spawn(
            self.api_port,
            self.api_secret.clone(),
            self.traffic.clone(),
        ));
        let probe_shared = shared.clone();
        let probe_port = self.api_port;
        let probe_secret = self.api_secret.clone();
        let probe_id = self.selected.clone().unwrap();
        tauri::async_runtime::spawn(async move {
            let result = probe(&client, probe_port, &probe_secret, &probe_id).await;
            let mut engine = probe_shared.lock().await;
            if engine.status != "connected"
                || engine.api_secret != probe_secret
                || engine.selected.as_deref() != Some(&probe_id)
                || engine.command_cancelled()
            {
                return;
            }
            engine.verified = result.is_ok();
            match result {
                Ok(_) => {
                    engine.connection_warning = None;
                    engine.remember_connected_server(&probe_id);
                    engine.log("info", "Выход через выбранный сервер проверен");
                }
                Err(_) => {
                    let warning =
                        "Ядро работает, контрольные адреса пока недоступны. Соединение сохранено.";
                    engine.connection_warning = Some(warning.into());
                    engine.log("warn", warning);
                }
            }
            engine.emit();
        });
        self.down = 0;
        self.up = 0;
        self.last = Instant::now();
        self.connected_at = Some(now());
        self.status = "connected".into();
        crate::sound::play(&self.prefs.sound_profile, true);
        self.last_tick = Instant::now();
        self.healthy_since = Instant::now();
        self.log("info", "Ядро готово; доступ проверяется в фоне");
        self.emit();
        Ok(())
    }
    pub fn cancel_reconnect(&mut self) {
        self.retry_at = None;
        self.reconnect_attempts = 0;
    }
    fn queue_reconnect(&mut self, reason: &str) {
        if !self.prefs.auto_reconnect {
            return;
        }
        if let Some(delay) = reconnect_delay(self.reconnect_attempts) {
            self.retry_at = Some(Instant::now() + delay);
            self.status = "connecting".into();
            self.connection_warning = Some(format!(
                "Восстановление соединения через {} с",
                delay.as_secs()
            ));
            self.log("warn", &format!("Восстановление: {reason}"));
            self.emit();
        } else {
            self.status = "error".into();
            self.error = Some("Не удалось восстановить соединение после трёх попыток".into());
            self.connection_warning = None;
            self.log("error", "Автовосстановление остановлено после трёх попыток");
            self.emit();
        }
    }
    pub async fn tick(&mut self, shared: Shared) {
        let gap = self.last_tick.elapsed();
        self.last_tick = Instant::now();
        if self.command_cancelled() {
            if self.retry_at.is_some() {
                self.cancel_reconnect();
                self.status = "disconnected".into();
                self.connection_warning = None;
                self.emit();
            }
            return;
        }
        if let Some(retry_at) = self.retry_at {
            if !self.prefs.auto_reconnect {
                self.cancel_reconnect();
                self.status = "disconnected".into();
                self.connection_warning = None;
                self.emit();
                return;
            }
            let _ = retry_at;
            let _ = shared;
            return;
        }
        if self.status != "connected" {
            return;
        }
        if self.verified && self.healthy_since.elapsed() > Duration::from_secs(60) {
            self.reconnect_attempts = 0;
        }
        if gap > Duration::from_secs(30) && self.prefs.auto_reconnect {
            let attempts = self.reconnect_attempts;
            let stopped = self.stop().await.is_ok();
            self.reconnect_attempts = attempts;
            if stopped {
                self.queue_reconnect("Возобновление после паузы: обновляем интерфейс и маршруты");
            }
            return;
        }
        let expired = self
            .secret
            .subscription
            .as_ref()
            .is_some_and(|s| s.expire.is_some_and(|t| t <= now()));
        let exited = self.hybrid.as_mut().is_some_and(|h| h.exited())
            || self
                .child
                .as_mut()
                .map(|c| c.try_wait().map_or(true, |s| s.is_some()))
                .unwrap_or(true);
        if expired || exited {
            let attempts = self.reconnect_attempts;
            let stopped = self.stop().await.is_ok();
            self.reconnect_attempts = attempts;
            self.status = "error".into();
            self.error = Some(
                if expired {
                    "Срок подписки истёк"
                } else {
                    "Ядро неожиданно завершилось"
                }
                .into(),
            );
            if exited {
                self.log("error", "Ядро неожиданно завершилось");
            }
            self.emit();
            if exited && !expired && stopped {
                self.queue_reconnect("Ядро завершилось: запланирован повторный запуск");
            }
            return;
        }
        use std::sync::atomic::Ordering;
        self.down = self.traffic.down.load(Ordering::Relaxed);
        self.up = self.traffic.up.load(Ordering::Relaxed);
        self.down_speed = self.traffic.down_speed.load(Ordering::Relaxed);
        self.up_speed = self.traffic.up_speed.load(Ordering::Relaxed);
        let _=self.app.emit("vpn-metrics",serde_json::json!({"downloadSpeed":self.down_speed,"uploadSpeed":self.up_speed,"downloadTotal":self.down,"uploadTotal":self.up}));
    }
    pub fn command_cancelled(&self) -> bool {
        self.connection_intent.load(Ordering::Acquire) != self.session_intent
    }
    pub fn retry_due(&self) -> bool {
        self.prefs.auto_reconnect
            && !self.command_cancelled()
            && self.retry_at.is_some_and(|at| Instant::now() >= at)
    }
    pub fn defer_retry(&mut self) {
        if self.retry_due() {
            self.retry_at = Some(Instant::now() + Duration::from_secs(5));
            self.waiting_for_network();
        }
    }
    pub async fn retry_selected(&mut self, shared: Shared) {
        if !self.retry_due() {
            return;
        }
        self.retry_at = None;
        if let Some(id) = self.selected.clone() {
            let attempt = self.reconnect_attempts.saturating_add(1);
            let result = self.connect(&id, shared).await;
            if self.command_cancelled() {
                return;
            }
            self.reconnect_attempts = attempt;
            if let Err(error) = result {
                self.status = "error".into();
                self.error = Some(error);
                self.emit();
                self.queue_reconnect("Повторная попытка подключения");
            }
        }
    }
    pub fn waiting_for_network(&mut self) {
        let message = "Не удалось подтвердить доступ к сети. Проверим снова.";
        if self.connection_warning.as_deref() != Some(message) {
            self.log("warn", message);
            self.connection_warning = Some(message.into());
        }
        self.emit();
    }
    pub fn selected_removed(&mut self) {
        self.connection_warning =
            Some("Выбранный сервер исчез из подписки. Выберите другую локацию.".into());
        self.emit();
    }
    pub async fn restart_selected(&mut self) {
        let attempts = self.reconnect_attempts;
        if self.stop().await.is_ok() {
            self.reconnect_attempts = attempts;
            self.queue_reconnect("Выход не восстановился: повторяем выбранное подключение");
        }
    }
    pub fn api_info(&self) -> Option<(u16, String)> {
        if self.status == "connected" {
            Some((self.api_port, self.api_secret.clone()))
        } else {
            None
        }
    }
    pub fn same_session(&self, port: u16, secret: &str) -> bool {
        self.status == "connected" && self.api_port == port && self.api_secret == secret
    }
    pub fn health_result(&mut self, id: &str, delay: Option<u64>, confirmed_failure: bool) {
        if self.status == "connected" && self.selected.as_deref() == Some(id) {
            if delay.is_some() {
                self.verified = true;
                self.connection_warning = None;
                self.remember_connected_server(id);
            } else if confirmed_failure {
                if self.verified {
                    self.log("warn", "Выход через выбранный сервер временно недоступен.");
                }
                self.verified = false;
                self.connection_warning =
                    Some("Выход через выбранный сервер временно недоступен.".into());
            }
        }
        self.emit();
    }

    pub fn exit_verified(&self) -> bool {
        self.verified
    }

    fn remember_connected_server(&mut self, id: &str) {
        if self.secret.last_connected_id.as_deref() == Some(id) || self.command_cancelled() {
            return;
        }
        let previous = self.secret.last_connected_id.replace(id.to_owned());
        if let Err(error) = storage::save(&self.dir, &self.secret) {
            self.secret.last_connected_id = previous;
            self.log("warn", &format!("Последний сервер не сохранён. {error}"));
        }
    }
}
pub fn clean_terminal_line(message: &str) -> String {
    let mut chars = message.chars().peekable();
    let mut out = String::new();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for v in chars.by_ref() {
                    if ('@'..='~').contains(&v) {
                        break;
                    }
                }
            }
            continue;
        }
        if !c.is_control() {
            out.push(c)
        }
    }
    out.chars().take(500).collect()
}
pub fn reconnect_delay(attempts: u8) -> Option<Duration> {
    [3, 8, 20]
        .get(attempts as usize)
        .map(|s| Duration::from_secs(*s))
}
pub fn refreshed_selection(
    old: Option<&Subscription>,
    selected: Option<&str>,
    next: &Subscription,
    connected: bool,
) -> Option<String> {
    selected
        .and_then(|id| next.servers.iter().find(|s| s.id == id))
        .map(|s| s.id.clone())
        .or_else(|| {
            let previous = old?
                .servers
                .iter()
                .find(|s| Some(s.id.as_str()) == selected)?;
            let mut found = next.servers.iter().filter(|s| {
                s.name == previous.name
                    && s.protocol == previous.protocol
                    && s.country == previous.country
                    && s.city == previous.city
            });
            let first = found.next()?;
            found.next().is_none().then(|| first.id.clone())
        })
        .or_else(|| {
            if connected {
                None
            } else {
                next.servers.first().map(|s| s.id.clone())
            }
        })
}
fn free_port() -> Result<u16, String> {
    std::net::TcpListener::bind(("127.0.0.1", 0))
        .and_then(|s| s.local_addr())
        .map(|a| a.port())
        .map_err(|_| "Нет свободного локального порта".into())
}
pub fn api_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|_| "Не удалось создать локальный API-клиент".into())
}
pub async fn probe(
    client: &reqwest::Client,
    port: u16,
    secret: &str,
    id: &str,
) -> Result<u64, String> {
    use futures_util::{stream::FuturesUnordered, StreamExt};
    let mut checks: FuturesUnordered<_> = [
        (0, "https://www.gstatic.com/generate_204"),
        (350, "https://cp.cloudflare.com/generate_204"),
        (800, "https://www.microsoft.com/favicon.ico"),
    ]
    .into_iter()
    .map(|(wait, url)| async move {
        if wait > 0 {
            tokio::time::sleep(Duration::from_millis(wait)).await;
        }
        probe_url(client, port, secret, id, url).await
    })
    .collect();
    while let Some(result) = checks.next().await {
        if let Ok(delay) = result {
            return Ok(delay);
        }
    }
    Err("Контрольные HTTPS-сайты не ответили через выбранный сервер".into())
}
pub async fn probe_url(
    client: &reqwest::Client,
    port: u16,
    secret: &str,
    id: &str,
    url: &str,
) -> Result<u64, String> {
    let response = client
        .get(format!("http://127.0.0.1:{port}/proxies/{id}/delay"))
        .timeout(Duration::from_millis(4800))
        .bearer_auth(secret)
        .query(&[("url", url), ("timeout", "4000")])
        .send()
        .await;
    if let Ok(response) = response {
        if response.status().is_success() {
            if let Ok(v) = response.json::<Value>().await {
                if let Some(delay) = v["delay"].as_u64() {
                    return Ok(delay);
                }
            }
        }
    }
    Err("Контрольный адрес не ответил через сервер".into())
}
fn hidden(c: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        c.creation_flags(0x08000000);
    }
    c
}
fn read_log<R: tokio::io::AsyncRead + Unpin + Send + 'static>(
    pipe: R,
    shared: Shared,
    connection_generation: u64,
) {
    // Drain pipes even while a connection command owns the engine lock.
    // A full log queue drops messages instead of blocking the VPN process.
    let (tx, mut rx) = tokio::sync::mpsc::channel::<String>(128);
    tauri::async_runtime::spawn(async move {
        let mut reader = BufReader::with_capacity(4096, pipe);
        let mut buf = Vec::new();
        loop {
            buf.clear();
            match reader.read_until(b'\n', &mut buf).await {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    let line = String::from_utf8_lossy(&buf).chars().take(1000).collect();
                    let _ = tx.try_send(line);
                }
            }
        }
    });
    tauri::async_runtime::spawn(async move {
        while let Some(line) = rx.recv().await {
            let mut e = shared.lock().await;
            if e.prefs.record_connections && e.connection_generation == connection_generation {
                e.connection_log.record(now(), connection_generation, &line);
            }
            let level = if line.contains("ERROR") || line.contains("FATAL") {
                "error"
            } else if line.contains("WARN") {
                "warn"
            } else {
                continue;
            };
            e.log_for_connection(level, &line, connection_generation);
        }
    });
}
