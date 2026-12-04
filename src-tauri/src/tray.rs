use std::sync::atomic::{AtomicBool, Ordering};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{
    window::Color, AppHandle, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder,
    WindowEvent,
};

const LABEL: &str = "tray-panel";
const WIDTH: f64 = 330.0;
const HEIGHT: f64 = 398.0;

pub fn setup(app: &AppHandle) -> tauri::Result<()> {
    // Create the WebView in setup, before Explorer can send the first click.
    // Creating it inside a synchronous tray event can block WebView2 on Windows.
    let panel = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("index.html".into()))
        .title("AQQUMA VPN")
        .inner_size(WIDTH, HEIGHT)
        .decorations(false)
        .resizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .focused(false)
        .visible(false)
        .shadow(true)
        .background_color(Color(16, 22, 29, 255))
        .build()?;
    #[cfg(windows)]
    if let Ok(h) = panel.hwnd() {
        crate::platform::style_window(h.0 as isize);
    }

    let app_handle = app.clone();
    let acquired_focus = AtomicBool::new(false);
    panel.on_window_event(move |event| match event {
        WindowEvent::Focused(true) => acquired_focus.store(true, Ordering::Relaxed),
        WindowEvent::Focused(false) if acquired_focus.swap(false, Ordering::Relaxed) => {
            if let Some(window) = app_handle.get_webview_window(LABEL) {
                let _ = window.hide();
            }
        }
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            if let Some(window) = app_handle.get_webview_window(LABEL) {
                let _ = window.hide();
            }
        }
        _ => {}
    });

    TrayIconBuilder::with_id("aqquma")
        .icon(app.default_window_icon().unwrap().clone())
        .tooltip(if app.config().identifier.ends_with(".preview") {
            "AQQUMA VPN · Предпросмотр"
        } else {
            "AQQUMA VPN"
        })
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button,
                button_state: MouseButtonState::Up,
                position,
                ..
            } = event
            {
                match button {
                    MouseButton::Left => {
                        if let Some(panel) = tray.app_handle().get_webview_window(LABEL) {
                            let _ = panel.hide();
                        }
                        crate::show(tray.app_handle());
                    }
                    MouseButton::Right => {
                        let _ = show_panel(tray.app_handle(), Some(position));
                    }
                    _ => {}
                }
            }
        })
        .build(app)?;
    Ok(())
}
pub fn show_panel(app: &AppHandle, position: Option<PhysicalPosition<f64>>) -> tauri::Result<()> {
    let Some(panel) = app.get_webview_window(LABEL) else {
        return Ok(());
    };
    let monitors = panel.available_monitors()?;
    let monitor = position
        .and_then(|p| {
            monitors.iter().find(|m| {
                // The icon itself is outside the work area on docked taskbars.
                let origin = m.position();
                let size = m.size();
                p.x >= f64::from(origin.x)
                    && p.y >= f64::from(origin.y)
                    && p.x < f64::from(origin.x) + f64::from(size.width)
                    && p.y < f64::from(origin.y) + f64::from(size.height)
            })
        })
        .or_else(|| monitors.first());
    if let Some(m) = monitor {
        let a = m.work_area();
        let scale = m.scale_factor();
        let width = (WIDTH * scale).round() as i32;
        let height = (HEIGHT * scale).round() as i32;
        let p = position.unwrap_or(PhysicalPosition::new(
            (a.position.x + a.size.width as i32 - 12) as f64,
            (a.position.y + a.size.height as i32 - 12) as f64,
        ));
        let left = a.position.x + 8;
        let top = a.position.y + 8;
        let x = (p.x as i32 - width).clamp(
            left,
            (a.position.x + a.size.width as i32 - width - 8).max(left),
        );
        let y = (p.y as i32 - height - 8).clamp(
            top,
            (a.position.y + a.size.height as i32 - height - 8).max(top),
        );
        panel.set_position(PhysicalPosition::new(x, y))?;
    }
    panel.show()?;
    panel.set_focus()?;
    Ok(())
}
