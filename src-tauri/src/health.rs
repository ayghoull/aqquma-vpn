use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc,
};
use std::time::Duration;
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
                healthy=direct_available()=>healthy,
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
async fn direct_available() -> bool {
    let Ok(client) = reqwest::Client::builder()
        .no_proxy()
        .connect_timeout(Duration::from_secs(2))
        .timeout(Duration::from_secs(3))
        .redirect(reqwest::redirect::Policy::none())
        .build()
    else {
        return false;
    };
    for url in [
        "https://www.gstatic.com/generate_204",
        "https://cp.cloudflare.com/generate_204",
    ] {
        if client
            .get(url)
            .send()
            .await
            .is_ok_and(|r| r.status().is_success())
        {
            return true;
        }
    }
    false
}
#[cfg(test)]
mod tests {
    use super::*;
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
