use crate::{
    core,
    model::{now, Server},
    AppState,
};
use std::time::Duration;
use tauri::Manager;
pub fn fastest<'a>(servers: &'a [Server], exclude: Option<&str>, time: u64) -> Option<&'a Server> {
    servers
        .iter()
        .filter(|s| {
            Some(s.id.as_str()) != exclude
                && s.ping.is_some()
                && s.ping_quality != "bad"
                && s.ping_updated_at
                    .is_some_and(|t| time.saturating_sub(t) <= 180)
        })
        .min_by_key(|s| (s.ping.unwrap_or(u64::MAX), s.id.as_str()))
}
#[derive(Default)]
pub struct Health {
    selected: String,
    session: String,
    failures: u8,
}
impl Health {
    pub fn record(&mut self, id: &str, session: &str, healthy: bool) -> bool {
        if self.selected != id || self.session != session {
            self.selected = id.into();
            self.session = session.into();
            self.failures = 0;
        }
        if healthy {
            self.failures = 0;
        } else {
            self.failures = self.failures.saturating_add(1);
        }
        self.failures >= 3
    }
    pub fn reset(&mut self) {
        self.failures = 0;
        self.selected.clear();
        self.session.clear();
    }
}
pub fn spawn(app: tauri::AppHandle) {
    let scanner = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut last = 0;
        loop {
            tokio::time::sleep(Duration::from_secs(3)).await;
            let state = scanner.state::<AppState>();
            let enabled = {
                let e = state.engine.lock().await;
                e.prefs.autopilot
                    && !e.app.config().identifier.ends_with(".preview")
                    && e.secret.subscription.is_some()
            };
            if !enabled {
                last = 0;
                continue;
            }
            if last != 0 && now().saturating_sub(last) < 60 {
                continue;
            }
            let Ok(_guard) = state.latency_lock.try_lock() else {
                continue;
            };
            last = now();
            if let Err(error) = crate::latency::measure(state.engine.clone(), true).await {
                let mut e = state.engine.lock().await;
                e.log("warn", &error);
            }
        }
    });
    tauri::async_runtime::spawn(async move {
        let mut health = Health::default();
        loop {
            tokio::time::sleep(Duration::from_secs(12)).await;
            let state = app.state::<AppState>();
            let current = {
                let e = state.engine.lock().await;
                if !e.prefs.autopilot
                    || e.status != "connected"
                    || e.app.config().identifier.ends_with(".preview")
                {
                    None
                } else {
                    e.selected.clone().zip(e.api_info())
                }
            };
            let Some((id, (port, secret))) = current else {
                health.reset();
                continue;
            };
            let Ok(client) = core::api_client() else {
                continue;
            };
            let delay = core::probe(&client, port, &secret, &id).await;
            let mut e = state.engine.lock().await;
            if !e.prefs.autopilot
                || !e.same_session(port, &secret)
                || e.selected.as_deref() != Some(&id)
            {
                health.reset();
                continue;
            }
            let confirmed_failure = health.record(&id, &secret, delay.is_ok());
            e.health_result(&id, delay.ok(), confirmed_failure);
            drop(e);
            if !confirmed_failure {
                continue;
            }
            let mut candidates = {
                let e = state.engine.lock().await;
                let mut candidates = e
                    .secret
                    .subscription
                    .as_ref()
                    .map(|s| {
                        s.servers
                            .iter()
                            .filter(|s| s.id != id)
                            .cloned()
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                candidates.sort_by_key(|s| (s.ping.is_none(), s.ping.unwrap_or(u64::MAX)));
                candidates
            };
            // Verify an alternative before changing the user's current connection.
            let mut next = None;
            for candidate in candidates.drain(..).take(6) {
                {
                    let e = state.engine.lock().await;
                    if !e.prefs.autopilot
                        || e.status != "connected"
                        || e.selected.as_deref() != Some(&id)
                        || !e.same_session(port, &secret)
                    {
                        break;
                    }
                }
                if let Ok(delay) = crate::latency::candidate(state.engine.clone(), &candidate).await
                {
                    next = Some((candidate.id, delay));
                    break;
                }
            }
            let Some((target, delay)) = next else {
                continue;
            };
            let _operation = state.operation.lock().await;
            let mut e = state.engine.lock().await;
            if !e.prefs.autopilot
                || !e.same_session(port, &secret)
                || e.selected.as_deref() != Some(&id)
            {
                continue;
            }
            let _ = delay;
            if e.stop().await.is_err() {
                continue;
            }
            e.log(
                "warn",
                "Автопилот: сервер не отвечает, переключаемся на доступный быстрый сервер",
            );
            if let Err(error) = e.connect(&target, state.engine.clone()).await {
                e.log("error", &error);
            }
            health.reset();
        }
    });
}
