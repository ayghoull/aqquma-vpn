#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod applications;
mod connection_log;
mod core;
mod diagnostics;
mod elevation;
mod health;
mod hybrid;
#[cfg(test)]
mod integration_tests;
mod latency;
mod metrics;
mod model;
mod platform;
mod probe_network;
mod routing;
mod sound;
mod storage;
mod subscription;
mod support_reports;
mod tcp_ping;
mod telemetry;
mod tray;
mod updates;
use crate::{
    core::{Engine, Shared},
    model::*,
};
use std::{
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc,
    },
    time::Duration,
};
use tauri::{Manager, State};
use tokio::sync::Mutex;

#[tauri::command]
async fn list_applications(source: String) -> Result<Vec<Application>, String> {
    applications::list(&source).await
}
#[tauri::command]
async fn pick_applications() -> Result<Vec<Application>, String> {
    applications::pick().await
}
pub struct AppState {
    engine: Shared,
    connection_intent: Arc<AtomicU64>,
    operation: Mutex<()>,
    latency_lock: Mutex<()>,
    update_lock: Mutex<()>,
    support_upload: Mutex<support_reports::Upload>,
    quitting: AtomicBool,
    close_to_tray: AtomicBool,
}

#[tauri::command]
async fn get_state(state: State<'_, AppState>) -> Result<Snapshot, String> {
    Ok(state.engine.lock().await.snapshot())
}

#[tauri::command]
async fn local_proxy_access(state: State<'_, AppState>) -> Result<core::LocalProxy, String> {
    let engine = state.engine.lock().await;
    engine
        .local_proxy
        .clone()
        .ok_or_else(|| "Включите подключение в режиме «Только прокси»".into())
}
#[tauri::command]
fn preview_sound(profile: String, connected: bool) -> Result<(), String> {
    if sound::samples(&profile, connected).is_none() {
        return Err("Неизвестный звук".into());
    }
    sound::play(&profile, connected);
    Ok(())
}
async fn connect_impl(state: &AppState, id: &str) -> Result<Snapshot, String> {
    let intent = state
        .connection_intent
        .fetch_add(1, Ordering::AcqRel)
        .wrapping_add(1);
    let _op = state.operation.lock().await;
    let mut e = state.engine.lock().await;
    if state.connection_intent.load(Ordering::Acquire) != intent {
        return Ok(e.snapshot());
    }
    e.session_intent = intent;
    e.cancel_reconnect();
    e.connect(id, state.engine.clone()).await?;
    Ok(e.snapshot())
}

async fn connect_at_logon(state: &AppState) -> bool {
    let _op = state.operation.lock().await;
    let mut engine = state.engine.lock().await;
    if engine.app.config().identifier.ends_with(".preview")
        || !engine.prefs.autostart
        || !engine.prefs.connect_on_autostart
        || engine.secret.url.is_empty()
    {
        return false;
    }
    let Some(id) = engine.secret.last_connected_id.clone() else {
        engine.log(
            "info",
            "Автоподключение начнётся после первого успешного подключения.",
        );
        engine.emit();
        return false;
    };
    // Reserve the first intent only. A Connect, Disconnect or Exit received first wins.
    if state
        .connection_intent
        .compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return false;
    }
    engine.session_intent = 1;
    let refresh_cache = engine
        .secret
        .subscription
        .as_ref()
        .is_none_or(|sub| sub.connection_error(now()).is_some());
    let refresh_requested = engine.prefs.auto_refresh_subscription;
    let url = engine.secret.url.clone();
    let device = engine.secret.device.clone();
    engine.status = "connecting".into();
    engine.selected = Some(id.clone());
    engine.emit();
    drop(engine);
    let prepare = async {
        // Network interfaces can take a moment to come up after sign-in.
        // Try the selected server even when the general network checks fail.
        for delay in [3, 8, 0] {
            if health::direct_available().await || delay == 0 {
                break;
            }
            tokio::time::sleep(Duration::from_secs(delay)).await;
        }
        if refresh_cache {
            subscription::fetch(&url, &device).await.map(Some)
        } else if refresh_requested {
            tokio::time::timeout(Duration::from_secs(5), subscription::fetch(&url, &device))
                .await
                .map_err(|_| "Сервер подписки не ответил вовремя".to_string())?
                .map(Some)
        } else {
            Ok(None)
        }
    };
    let prepared = tokio::select! {
        biased;
        _ = health::cancelled(state.connection_intent.clone(), 1) => None,
        result = prepare => Some(result),
    };
    engine = state.engine.lock().await;
    let Some(prepared) = prepared.filter(|_| !engine.command_cancelled()) else {
        engine.status = "disconnected".into();
        engine.emit();
        return true;
    };
    let prepared = prepared.and_then(|sub| {
        if let Some(sub) = sub {
            let replacement = engine.secret.with_subscription(url, sub);
            storage::save(&engine.dir, &replacement)?;
            engine.secret = replacement;
            engine.subscription_generation = engine.subscription_generation.wrapping_add(1);
        }
        Ok(())
    });
    if let Err(error) = prepared {
        if refresh_cache {
            logon_connection_error(&mut engine, &error);
            return true;
        }
        engine.log("warn", &format!("Подписка при запуске: {error}"));
    }
    let id = engine.secret.last_connected_id.clone().unwrap_or(id);
    if let Err(error) = engine.connect(&id, state.engine.clone()).await {
        if engine.status != "error" {
            logon_connection_error(&mut engine, &error);
        }
    }
    true
}

fn logon_connection_error(engine: &mut Engine, error: &str) {
    engine.status = "error".into();
    engine.error = Some(error.into());
    engine.log("warn", error);
    engine.emit();
}

#[tauri::command]
async fn connect_server(id: String, state: State<'_, AppState>) -> Result<Snapshot, String> {
    connect_impl(&state, &id).await
}
#[tauri::command]
async fn disconnect(state: State<'_, AppState>) -> Result<Snapshot, String> {
    state.connection_intent.fetch_add(1, Ordering::AcqRel);
    let _op = state.operation.lock().await;
    let mut e = state.engine.lock().await;
    e.stop().await?;
    Ok(e.snapshot())
}
#[tauri::command]
async fn import_subscription(url: String, state: State<'_, AppState>) -> Result<Snapshot, String> {
    subscription::validate_url(&url)?;
    if state
        .engine
        .lock()
        .await
        .app
        .config()
        .identifier
        .ends_with(".preview")
    {
        return Err("Демонстрационный запуск не импортирует подписки".into());
    }
    let _op = state.operation.lock().await;
    let device = state.engine.lock().await.secret.device.clone();
    let mut sub = subscription::fetch(&url, &device).await?;
    telemetry::update(&mut sub.servers).await;
    replace_subscription(&state, url.trim().into(), sub).await
}
async fn replace_subscription(
    state: &AppState,
    url: String,
    sub: Subscription,
) -> Result<Snapshot, String> {
    let mut e = state.engine.lock().await;
    let was_connected = matches!(e.status.as_str(), "connected" | "connecting");
    let selected = core::refreshed_selection(
        e.secret.subscription.as_ref(),
        e.selected.as_deref(),
        &sub,
        was_connected,
    );
    let keep_connection = was_connected
        && url == e.secret.url
        && sub.connection_error(now()).is_none()
        && selected == e.selected
        && e.secret.subscription.as_ref().is_some_and(|previous| {
            let Some(id) = selected.as_deref() else {
                return false;
            };
            previous
                .servers
                .iter()
                .find(|server| server.id == id)
                .zip(sub.servers.iter().find(|server| server.id == id))
                .is_some_and(|(old, new)| {
                    old.outbound == new.outbound
                        && old.xray == new.xray
                        && old.xray_group == new.xray_group
                })
        });
    let replacement = e.secret.with_subscription(url, sub);
    storage::save(&e.dir, &replacement)?;
    if was_connected && !keep_connection {
        e.stop().await?;
    }
    e.subscription_generation = e.subscription_generation.wrapping_add(1);
    e.secret = replacement;
    e.selected = selected;
    e.error = None;
    e.log("info", "Подписка AQQUMA обновлена");
    if was_connected && !keep_connection {
        if let Some(id) = e.selected.clone() {
            e.connect(&id, state.engine.clone()).await?;
        } else {
            e.selected_removed();
        }
    }
    e.emit();
    Ok(e.snapshot())
}
#[tauri::command]
async fn refresh_subscription(state: State<'_, AppState>) -> Result<Snapshot, String> {
    let _op = state.operation.lock().await;
    let (url, device) = {
        let e = state.engine.lock().await;
        (e.secret.url.clone(), e.secret.device.clone())
    };
    if url.is_empty() {
        return Err("Сначала добавьте подписку".into());
    }
    let mut sub = subscription::fetch(&url, &device).await?;
    telemetry::update(&mut sub.servers).await;
    replace_subscription(&state, url, sub).await
}

async fn refresh_automatically(state: &AppState) {
    let (url, device, generation) = {
        let e = state.engine.lock().await;
        if !e.prefs.auto_refresh_subscription || e.secret.url.is_empty() {
            return;
        }
        (
            e.secret.url.clone(),
            e.secret.device.clone(),
            e.subscription_generation,
        )
    };
    let mut fetched =
        tokio::time::timeout(Duration::from_secs(6), subscription::fetch(&url, &device))
            .await
            .unwrap_or_else(|_| Err("Сервер подписки не ответил вовремя".into()));
    if let Ok(sub) = &mut fetched {
        telemetry::update(&mut sub.servers).await;
    }
    let _op = state.operation.lock().await;
    {
        let e = state.engine.lock().await;
        if !e.prefs.auto_refresh_subscription || e.subscription_generation != generation {
            return;
        }
    }
    let result = match fetched {
        Ok(sub) => replace_subscription(state, url, sub).await.map(|_| ()),
        Err(error) => Err(error),
    };
    if let Err(error) = result {
        let mut e = state.engine.lock().await;
        e.log("warn", &format!("Автообновление подписки: {error}"));
        e.emit();
    }
}

async fn startup_tasks(app: tauri::AppHandle, background: bool) {
    let state = app.state::<AppState>();
    if !background || !connect_at_logon(&state).await {
        refresh_automatically(&state).await;
    }
    let _guard = state.latency_lock.lock().await;
    {
        let e = state.engine.lock().await;
        if !e.prefs.ping_on_startup || e.secret.subscription.is_none() {
            return;
        }
    }
    let _ = latency::measure(state.engine.clone(), None, false).await;
}
#[tauri::command]
async fn forget_subscription(state: State<'_, AppState>) -> Result<Snapshot, String> {
    state.connection_intent.fetch_add(1, Ordering::AcqRel);
    let _op = state.operation.lock().await;
    let mut e = state.engine.lock().await;
    e.stop().await?;
    let cleared = storage::Secrets {
        url: String::new(),
        device: e.secret.device.clone(),
        subscription: None,
        last_connected_id: None,
    };
    storage::save(&e.dir, &cleared)?;
    e.secret = cleared;
    e.subscription_generation = e.subscription_generation.wrapping_add(1);
    e.selected = None;
    e.emit();
    Ok(e.snapshot())
}
#[tauri::command]
async fn save_preferences(
    mut preferences: Preferences,
    state: State<'_, AppState>,
    app: tauri::AppHandle,
) -> Result<Snapshot, String> {
    routing::validate(&preferences.routing)?;
    if !["off", "air", "glass", "digital", "soft"].contains(&preferences.sound_profile.as_str()) {
        return Err("Неизвестный стиль звука".into());
    }
    if !["teal", "blue", "violet", "rose", "amber", "lime"].contains(&preferences.accent.as_str()) {
        return Err("Неизвестный цветовой акцент".into());
    }
    if !["proxy", "tun", "proxy-only"].contains(&preferences.mode.as_str()) {
        return Err("Неизвестный режим".into());
    }
    if !["subscription", "latency", "location"].contains(&preferences.server_sort.as_str())
        || preferences.favorites.len() > 128
        || preferences.favorites.iter().any(|id| {
            id.is_empty()
                || id.len() > 64
                || !id
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
        })
    {
        return Err("Некорректные настройки списка серверов".into());
    }
    let _op = state.operation.lock().await;
    let mut e = state.engine.lock().await;
    // Data sharing can be enabled only through its dedicated consent command.
    preferences.send_diagnostics = e.prefs.send_diagnostics;
    let autostart_changed = preferences.autostart != e.prefs.autostart
        && !app.config().identifier.ends_with(".preview");
    if autostart_changed {
        elevation::configure_autostart(preferences.autostart)?;
    }
    if let Err(error) = storage::save_preferences(&e.dir, &preferences) {
        if autostart_changed {
            let _ = elevation::configure_autostart(e.prefs.autostart);
        }
        return Err(error);
    }
    let restart = e.status == "connected"
        && (preferences.mode != e.prefs.mode
            || preferences.record_connections != e.prefs.record_connections
            || serde_json::to_value(&preferences.routing).unwrap()
                != serde_json::to_value(&e.prefs.routing).unwrap());
    if restart {
        e.stop().await?;
    }
    state
        .close_to_tray
        .store(preferences.close_to_tray, Ordering::Relaxed);
    e.prefs = preferences;
    if restart {
        if let Some(id) = e.selected.clone() {
            e.connect(&id, state.engine.clone()).await?;
        }
    }
    e.emit();
    Ok(e.snapshot())
}
#[tauri::command]
async fn measure_servers(
    server_id: Option<String>,
    check_exit: Option<bool>,
    state: State<'_, AppState>,
) -> Result<Snapshot, String> {
    let _guard = state.latency_lock.lock().await;
    latency::measure(
        state.engine.clone(),
        server_id.as_deref(),
        check_exit.unwrap_or(false),
    )
    .await?;
    Ok(state.engine.lock().await.snapshot())
}
#[tauri::command]
async fn update_routing(state: State<'_, AppState>) -> Result<String, String> {
    let _op = state.operation.lock().await;
    if state
        .engine
        .lock()
        .await
        .app
        .config()
        .identifier
        .ends_with(".preview")
    {
        return Err("В предпросмотре используется встроенный набор правил".into());
    }
    let repository = updates::update_channel()?.repository;
    let r = subscription::http_client()?
        .get(format!(
            "https://raw.githubusercontent.com/{repository}/main/src-tauri/routing-presets.json"
        ))
        .send()
        .await
        .map_err(|_| "Не удалось связаться с сервером маршрутизации")?;
    if !r.status().is_success() {
        return Err("Не удалось загрузить пакет маршрутизации AQQUMA".into());
    }
    let bytes = subscription::bounded_body(r).await?;
    let catalog: routing::Catalog = serde_json::from_slice(&bytes)
        .map_err(|_| "Сервер вернул неизвестный формат маршрутизации")?;
    routing::validate_catalog(&catalog)?;
    let mut e = state.engine.lock().await;
    let version = catalog.version.clone();
    if e.catalog == catalog {
        return Ok(version);
    }
    storage::save_catalog(&e.dir, &catalog)?;
    e.catalog = catalog;
    let connected = e.status == "connected";
    if connected {
        e.stop().await?;
    }
    if connected {
        if let Some(id) = e.selected.clone() {
            e.connect(&id, state.engine.clone()).await?;
        }
    }
    e.log("info", "Набор маршрутизации обновлён с сервера AQQUMA");
    e.emit();
    Ok(version)
}
#[tauri::command]
async fn clear_logs(state: State<'_, AppState>) -> Result<Snapshot, String> {
    let mut e = state.engine.lock().await; // Clear by retaining no sensitive historical export.
    e.clear_log();
    e.emit();
    Ok(e.snapshot())
}
#[tauri::command]
fn environment(app: tauri::AppHandle) -> serde_json::Value {
    serde_json::json!({
        "isAdmin": platform::is_admin(),
        "platform": "windows",
        "version": env!("CARGO_PKG_VERSION"),
        "preview": app.config().identifier.ends_with(".preview"),
        "adminLaunchConfigured": elevation::task_available(),
    })
}
#[tauri::command]
async fn restart_as_admin(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    state.connection_intent.fetch_add(1, Ordering::AcqRel);
    let _op = state.operation.lock().await;
    state.engine.lock().await.stop().await?;
    platform::elevate()?;
    state.quitting.store(true, Ordering::Relaxed);
    app.exit(0);
    Ok(())
}

#[tauri::command]
async fn window_control(
    action: String,
    window: tauri::WebviewWindow,
    app: tauri::AppHandle,
) -> Result<(), String> {
    match action.as_str() {
        "drag" => window
            .start_dragging()
            .map_err(|_| "Не удалось переместить окно".into()),
        "minimize" => window
            .minimize()
            .map_err(|_| "Не удалось свернуть окно".into()),
        "maximize" => {
            let max = window.is_maximized().unwrap_or(false);
            if max {
                window.unmaximize()
            } else {
                window.maximize()
            }
            .map_err(|_| "Не удалось изменить размер окна".into())
        }
        "close" => window.close().map_err(|_| "Не удалось закрыть окно".into()),
        "show-main" => {
            show(&app);
            if let Some(w) = app.get_webview_window("tray-panel") {
                let _ = w.hide();
            }
            Ok(())
        }
        "hide-tray" if window.label() == "tray-panel" => window
            .hide()
            .map_err(|_| "Не удалось закрыть панель трея".into()),
        "tray" => tray::show_panel(&app, None).map_err(|_| "Не удалось открыть панель трея".into()),
        "quit" => {
            exit_clean(app);
            Ok(())
        }
        _ => Err("Неизвестное действие окна".into()),
    }
}
fn show(app: &tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}
fn exit_clean(app: tauri::AppHandle) {
    app.state::<AppState>()
        .connection_intent
        .fetch_add(1, Ordering::AcqRel);
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let _op = state.operation.lock().await;
        let _ = state.engine.lock().await.stop().await;
        state.quitting.store(true, Ordering::Relaxed);
        app.exit(0);
    });
}

fn main() {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if elevation::entry(&args) {
        return;
    }
    let preview = args.iter().any(|a| a == "--preview");
    let background = elevation::is_background(&args);
    elevation::set_process_identity(preview);
    if diagnostics::requested() {
        return;
    }
    if platform::watchdog_if_requested() {
        return;
    }
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            if elevation::is_background(args.get(1..).unwrap_or_default()) {
                if !app.config().identifier.ends_with(".preview") {
                    let app = app.clone();
                    tauri::async_runtime::spawn(async move {
                        connect_at_logon(&app.state::<AppState>()).await;
                    });
                }
            } else {
                show(app);
            }
        }))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            get_state,
            local_proxy_access,
            preview_sound,
            connect_server,
            disconnect,
            import_subscription,
            refresh_subscription,
            forget_subscription,
            save_preferences,
            measure_servers,
            update_routing,
            clear_logs,
            support_reports::set_diagnostics_enabled,
            support_reports::send_diagnostics,
            support_reports::send_connection_report,
            connection_log::get_connection_log,
            connection_log::clear_connection_log,
            environment,
            restart_as_admin,
            window_control,
            list_applications,
            pick_applications,
            updates::core_versions,
            updates::check_core_updates,
            updates::install_core_update,
            updates::restore_bundled_core,
            updates::update_channel,
            updates::check_app_update,
            updates::install_app_update
        ])
        .setup(move |app| {
            let dir = app.path().app_local_data_dir()?;
            let engine =
                Engine::new(app.handle().clone(), dir.clone()).map_err(std::io::Error::other)?;
            let startup_to_tray = engine.prefs.startup_to_tray;
            let data = dir.join("geodata");
            std::fs::create_dir_all(&data)?;
            let source = if cfg!(debug_assertions) {
                std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("binaries/geodata")
            } else {
                app.path().resource_dir()?.join("geodata")
            };
            for name in [
                "geoip-ru.srs",
                "geosite-category-ru.srs",
                "geosite-category-ads-all.srs",
            ] {
                std::fs::copy(source.join(name), data.join(name))?;
            }
            let shared = Arc::new(Mutex::new(engine));
            let close = shared
                .try_lock()
                .map(|e| e.prefs.close_to_tray)
                .unwrap_or(true);
            app.manage(AppState {
                connection_intent: shared
                    .try_lock()
                    .expect("New engine is unlocked")
                    .connection_intent
                    .clone(),
                engine: shared.clone(),
                operation: Mutex::new(()),
                latency_lock: Mutex::new(()),
                update_lock: Mutex::new(()),
                support_upload: Mutex::new(support_reports::Upload::default()),
                quitting: AtomicBool::new(false),
                close_to_tray: AtomicBool::new(close),
            });
            tray::setup(app.handle())?;
            health::spawn(app.handle().clone());
            updates::spawn(app.handle().clone());
            support_reports::spawn(app.handle().clone());
            #[cfg(windows)]
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.set_icon(tauri::image::Image::from_bytes(include_bytes!(
                    "../icons/128x128.png"
                ))?);
                if let Ok(h) = w.hwnd() {
                    platform::style_window(h.0 as isize);
                }
            }
            if background && !startup_to_tray {
                show(app.handle());
            }
            if !preview {
                let app = app.handle().clone();
                tauri::async_runtime::spawn(startup_tasks(app.clone(), background));
                if !background {
                    tauri::async_runtime::spawn(async move {
                        let state = app.state::<AppState>();
                        let _op = state.operation.lock().await;
                        if !state.engine.lock().await.prefs.autostart {
                            return;
                        }
                        if let Err(error) = tokio::task::spawn_blocking(elevation::repair_autostart)
                            .await
                            .map_err(|_| "Не удалось проверить автозапуск Windows".to_string())
                            .and_then(|result| result)
                        {
                            let mut e = state.engine.lock().await;
                            e.log("warn", &error);
                            e.emit();
                        }
                    });
                }
            }
            let tick = shared.clone();
            let recovery_app = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let mut timer = tokio::time::interval(Duration::from_secs(1));
                timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                loop {
                    timer.tick().await;
                    tick.lock().await.tick(tick.clone()).await;
                    health::retry_if_due(&recovery_app).await;
                }
            });
            if !preview {
                let refresh = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    loop {
                        tokio::time::sleep(Duration::from_secs(3600)).await;
                        refresh_automatically(&refresh.state::<AppState>()).await;
                    }
                });
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "tray-panel" {
                return;
            }
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let state = window.state::<AppState>();
                if state.close_to_tray.load(Ordering::Relaxed) {
                    let _ = window.hide();
                } else {
                    exit_clean(window.app_handle().clone());
                }
            }
        });
    let mut context = tauri::generate_context!();
    if preview {
        context.config_mut().identifier = "com.aqquma.vpn.preview".into();
    }
    if background {
        if let Some(window) = context
            .config_mut()
            .app
            .windows
            .iter_mut()
            .find(|w| w.label == "main")
        {
            window.visible = false;
        }
    }
    builder
        .build(context)
        .expect("Не удалось запустить AQQUMA VPN")
        .run(|app, event| {
            if let tauri::RunEvent::ExitRequested { api, .. } = event {
                let s = app.state::<AppState>();
                if !s.quitting.load(Ordering::Relaxed) {
                    api.prevent_exit();
                    exit_clean(app.clone());
                }
            }
        });
}
