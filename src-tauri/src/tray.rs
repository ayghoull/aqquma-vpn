use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder};

pub fn setup(app: &AppHandle) -> tauri::Result<()> {
    TrayIconBuilder::with_id("aqquma")
        .icon(app.default_window_icon().unwrap().clone())
        .tooltip("AQQUMA VPN")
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
                    MouseButton::Left => crate::show(tray.app_handle()),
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
    let panel = if let Some(w) = app.get_webview_window("tray-panel") {
        w
    } else {
        WebviewWindowBuilder::new(app, "tray-panel", WebviewUrl::App("index.html".into()))
            .title("AQQUMA VPN")
            .inner_size(320.0, 450.0)
            .decorations(false)
            .resizable(false)
            .skip_taskbar(true)
            .always_on_top(true)
            .visible(false)
            .shadow(true)
            .build()?
    };
    let monitors = panel.available_monitors()?;
    let monitor = position
        .and_then(|p| {
            monitors.iter().find(|m| {
                let a = m.work_area();
                p.x >= a.position.x as f64
                    && p.y >= a.position.y as f64
                    && p.x < (a.position.x as f64 + a.size.width as f64)
                    && p.y < (a.position.y as f64 + a.size.height as f64)
            })
        })
        .or_else(|| monitors.first());
    if let Some(m) = monitor {
        let a = m.work_area();
        let scale = m.scale_factor();
        let width = (320.0 * scale) as i32;
        let height = (450.0 * scale) as i32;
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
    #[cfg(windows)]
    if let Ok(h) = panel.hwnd() {
        crate::platform::style_window(h.0 as isize);
    }
    panel.show()?;
    panel.set_focus()?;
    Ok(())
}
