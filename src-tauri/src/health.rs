use futures_util::{stream::FuturesUnordered, StreamExt};
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc,
};
use std::time::Duration;

const IP_NETWORK_CHECK: &str = "https://1.1.1.1/cdn-cgi/trace";
const DIRECT_NETWORK_CHECKS: [&str; 3] = [
    "https://www.gstatic.com/generate_204",
    "https://cp.cloudflare.com/generate_204",
    IP_NETWORK_CHECK,
];
#[derive(Default)]
pub struct Health {
    session: String,
    failures: u8,
}
impl Health {
    pub fn record(&mut self, session: &str, healthy: bool) -> bool {
        if self.session != session {
            self.session = session.into();
            self.failures = 0;
        }
        self.failures = if healthy {
            0
        } else {
            self.failures.saturating_add(1)
        };
        self.failures >= 3
    }
    pub fn reset(&mut self) {
        self.session.clear();
        self.failures = 0;
    }
}
pub async fn cancelled(intent: Arc<AtomicU64>, expected: u64) {
    loop {
        if intent.load(Ordering::Acquire) != expected {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}
pub fn spawn(app: tauri::AppHandle) {
    use tauri::Manager;
    tauri::async_runtime::spawn(async move {
        let mut health = Health::default();
        loop {
            tokio::time::sleep(Duration::from_secs(12)).await;
            let state = app.state::<crate::AppState>();
            let current = {
                let e = state.engine.lock().await;
                if e.app.config().identifier.ends_with(".preview") {
                    None
                } else {
                    e.selected
                        .clone()
                        .zip(e.api_info())
                        .map(|(id, api)| (id, api, e.connection_intent.clone(), e.session_intent))
                }
            };
            let Some((id, (port, secret), intent, expected)) = current else {
                health.reset();
                continue;
            };
            let Ok(client) = crate::core::api_client() else {
                continue;
            };
            let delay = tokio::select! { biased;
                _=cancelled(intent.clone(),expected)=>{health.reset();continue;}
                result=crate::core::probe(&client,port,&secret,&id)=>result,
            };
            let failed = health.record(&secret, delay.is_ok());
            let recover = {
                let mut e = state.engine.lock().await;
                if !e.same_session(port, &secret) || e.command_cancelled() {
                    health.reset();
                    continue;
                }
                e.health_result(&id, delay.ok(), failed);
                failed && e.prefs.auto_reconnect
            };
            if !recover {
                continue;
            }
            // A whole-network outage should not churn a healthy TUN adapter.
            let direct = tokio::select! {biased;
                _=cancelled(intent.clone(),expected)=>{health.reset();continue;}
                healthy=live_direct_available(&client,port,&secret)=>healthy,
            };
            if !direct {
                let mut e = state.engine.lock().await;
                if e.same_session(port, &secret) && !e.command_cancelled() {
                    e.waiting_for_network();
                }
                continue;
            }
            let _op = state.operation.lock().await;
            let mut e = state.engine.lock().await;
            if !e.same_session(port, &secret) || e.command_cancelled() || !e.prefs.auto_reconnect {
                health.reset();
                continue;
            }
            e.restart_selected().await;
            health.reset();
        }
    });
}
pub async fn retry_if_due(app: &tauri::AppHandle) {
    use tauri::Manager;
    let state = app.state::<crate::AppState>();
    let current = {
        let e = state.engine.lock().await;
        if !e.retry_due() {
            return;
        }
        (e.connection_intent.clone(), e.session_intent)
    };
    let available = tokio::select! {biased;
        _=cancelled(current.0,current.1)=>return,
        available=direct_available()=>available,
    };
    let _op = state.operation.lock().await;
    let mut e = state.engine.lock().await;
    if e.session_intent != current.1 || e.command_cancelled() || !e.retry_due() {
        return;
    }
    if available {
        e.retry_selected(state.engine.clone()).await;
    } else {
        e.defer_retry();
    }
}
async fn live_direct_available(client: &reqwest::Client, port: u16, secret: &str) -> bool {
    // The local API dials via the core's bound direct outbound. A normal HTTP
    // request from the app can still be caught by Windows' active TUN routes.
    let core_check = async {
        crate::core::probe_url(client, port, secret, "direct", IP_NETWORK_CHECK)
            .await
            .is_ok()
    };
    let app_check = direct_available();
    tokio::pin!(core_check, app_check);
    tokio::select! {
        core_online = &mut core_check => core_online || app_check.await,
        app_online = &mut app_check => app_online || core_check.await,
    }
}

pub(crate) async fn direct_available() -> bool {
    let Ok(client) = reqwest::Client::builder()
        .no_proxy()
        .connect_timeout(Duration::from_secs(2))
        .timeout(Duration::from_secs(3))
        .redirect(reqwest::redirect::Policy::none())
        .build()
    else {
        return false;
    };
    let client = &client;
    first_success(DIRECT_NETWORK_CHECKS.map(|url| async move {
        client
            .get(url)
            .send()
            .await
            .is_ok_and(|response| response.status().is_success())
    }))
    .await
}

async fn first_success(
    checks: impl IntoIterator<Item = impl std::future::Future<Output = bool>>,
) -> bool {
    let mut pending = checks.into_iter().collect::<FuturesUnordered<_>>();
    while let Some(available) = pending.next().await {
        if available {
            return true;
        }
    }
    false
}
#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn reachable_ip_unblocks_recovery_while_domain_checks_are_stalled() {
        let probes = DIRECT_NETWORK_CHECKS.map(|url| async move {
            if url == "https://1.1.1.1/cdn-cgi/trace" {
                return true;
            }
            std::future::pending::<bool>().await
        });
        assert!(
            tokio::time::timeout(Duration::from_secs(1), first_success(probes))
                .await
                .expect("reachable IP should win without waiting for DNS")
        );
        assert!(!first_success([std::future::ready(false), std::future::ready(false)]).await);
    }
    #[test]
    fn failures_are_consecutive_and_scoped_to_the_current_session() {
        let mut h = Health::default();
        assert!(!h.record("first", false));
        assert!(!h.record("first", false));
        assert!(!h.record("second", false));
        assert!(!h.record("second", false));
        assert!(h.record("second", false));
        assert!(!h.record("second", true));
        assert!(!h.record("second", false));
        h.reset();
        assert!(!h.record("second", false));
    }
    #[tokio::test]
    async fn cancellation_is_independent_of_the_engine_mutex() {
        let intent = Arc::new(AtomicU64::new(7));
        let next = intent.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(40)).await;
            next.fetch_add(1, Ordering::AcqRel);
        });
        tokio::time::timeout(Duration::from_millis(200), cancelled(intent, 7))
            .await
            .unwrap();
    }
}
