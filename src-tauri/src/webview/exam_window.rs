// Exam Window creation and management
// Architecture (SPEC §2 & §11.1 — unified multiwebview container):
//   - "exam" Window : single unified fullscreen window
//       ├─ child webview "hud"  : 40 logical px bar at (0, 0), has IPC capability
//       ├─ child webview "exam" : isolated remote content below the HUD
//       └─ optional local "webcam-preview" column to the right of "exam"

use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use tauri::{
    window::WindowBuilder, webview::WebviewBuilder, AppHandle, Emitter, LogicalPosition,
    LogicalSize, Manager, Position, Rect, Size, Webview, WebviewUrl, Window, WindowEvent,
};

use crate::error::AppResult;
use crate::monitors::webcam::Feed;
use crate::session::policy::Policy;
use super::bridge::{BridgeConfig, WebviewBridge};
use super::origin::OriginMatcher;

pub const HUD_HEIGHT: f64 = 40.0;

pub struct ExamWindowHandle {
    pub window: Window,
    pub hud_webview: Webview,
    pub exam_webview: Webview,
    pub bridge: Arc<WebviewBridge>,
    pub origin_matcher: OriginMatcher,
}

/// Compute initial logical size of the exam window, falling back to primary monitor if needed.
fn window_logical_size(window: &Window) -> (f64, f64) {
    let scale = window.scale_factor().unwrap_or(1.0).max(1.0);
    if let Ok(inner) = window.inner_size() {
        if inner.width > 0 && inner.height > 0 {
            return (inner.width as f64 / scale, inner.height as f64 / scale);
        }
    }
    if let Ok(Some(monitor)) = window.current_monitor().or_else(|_| window.primary_monitor()) {
        let size = monitor.size();
        let m_scale = monitor.scale_factor().max(1.0);
        return (size.width as f64 / m_scale, size.height as f64 / m_scale);
    }
    (1920.0, 1080.0)
}

fn preview_width(w: f64, h: f64, visible: bool) -> f64 {
    if !visible { return 0.0; }
    // Leave room above the 4:3 image for its two model readouts and margins.
    let image = (w * 0.25).min(448.0).min((h - HUD_HEIGHT - 120.0) * 4.0 / 3.0);
    if image < 4.0 { return 0.0; }
    ((image / 4.0).floor() * 4.0 + 24.0).min(w * 0.5)
}

fn update_child_bounds(app: &AppHandle, logical_w: f64, logical_h: f64, visible: bool) {
    let w = logical_w.max(1.0);
    let hud_h = HUD_HEIGHT.min(logical_h.max(1.0));
    let exam_h = (logical_h - hud_h).max(0.0);
    let side = preview_width(w, logical_h, visible);

    if let Some(hud) = app.get_webview("hud") {
        let _ = hud.set_bounds(Rect {
            position: Position::Logical(LogicalPosition::new(0.0, 0.0)),
            size: Size::Logical(LogicalSize::new(w, hud_h)),
        });
    }
    if let Some(exam) = app.get_webview("exam") {
        let _ = exam.set_bounds(Rect {
            position: Position::Logical(LogicalPosition::new(0.0, hud_h)),
            size: Size::Logical(LogicalSize::new(w - side, exam_h)),
        });
    }
    if let Some(preview) = app.get_webview("webcam-preview") {
        if side == 0.0 {
            let _ = preview.hide();
        } else {
            let _ = preview.set_bounds(Rect {
                position: Position::Logical(LogicalPosition::new(w - side, hud_h)),
                size: Size::Logical(LogicalSize::new(side, exam_h)),
            });
            let _ = preview.show();
        }
    }
}

pub fn set_preview(app: &AppHandle, feed: &Feed, visible: bool) -> Result<(), String> {
    let window = app.get_window("exam").ok_or("Phiên đã kết thúc")?;
    feed.show(visible);
    let (w,h) = window_logical_size(&window);
    update_child_bounds(app, w, h, visible);
    if let Some(view) = app.get_webview("exam") {
        let _ = view.set_focus();
    }
    Ok(())
}

pub fn create_exam_window(
    app: &AppHandle,
    exam_url: &str,
    policy: &Policy,
    dev_mode: bool,
    events: crate::monitors::EventSender,
    webcam: Option<Arc<Feed>>,
) -> AppResult<ExamWindowHandle> {
    // ── 1. Build bridge + init script + origin matcher ───────────────────────
    let bridge = Arc::new(WebviewBridge::new());
    let bridge_cfg = BridgeConfig {
        block_clipboard: policy.clear_clipboard,
        block_context_menu: true,
        block_print: true,
        block_file_drop: true,
        blocked_keys: vec![
            "F12".into(),
            "Ctrl+Shift+I".into(),
            "Ctrl+U".into(),
            "Ctrl+P".into(),
            "Ctrl+S".into(),
            "F5".into(),
            "Ctrl+R".into(),
        ],
        anomaly_enabled: true,
        anomaly_window_keys: 10,
        anomaly_max_avg_interval_ms: 30.0,
    };
    let init_script = bridge.build_init_script(&bridge_cfg);

    let exam_parsed = url::Url::parse(exam_url)
        .map_err(|e| crate::error::AppError::Validation(format!("Invalid exam URL: {}", e)))?;

    if !matches!(exam_parsed.scheme(), "https" | "http") || exam_parsed.host().is_none() {
        return Err(crate::error::AppError::Validation("Địa chỉ trang thi không hợp lệ".into()));
    }

    // Ensure the exam start URL's origin is always permitted (spec §5 start_url_always_allowed)
    let mut allowed_origins = policy.allowed_origins.clone();
    let start_origin = exam_parsed.origin().ascii_serialization();
    if start_origin != "null" && !allowed_origins.iter().any(|o| o == &start_origin) {
        allowed_origins.push(start_origin);
    }
    let origin_matcher = OriginMatcher::new(allowed_origins, dev_mode);

    // ── 2. Clean up any stale exam / hud window before creating ──────────────
    if let Some(old) = app.get_window("exam") {
        #[cfg(target_os = "windows")]
        remove_topmost(&old);
        let _ = old.set_fullscreen(false);
        let _ = old.hide();
        let _ = old.destroy();
    }
    if let Some(old) = app.get_window("hud") {
        #[cfg(target_os = "windows")]
        remove_topmost(&old);
        let _ = old.hide();
        let _ = old.destroy();
    }

    // ── 3. Create unified fullscreen container Window ("exam") ───────────────
    // Both dev_mode and production use borderless fullscreen so the taskbar is
    // consistently hidden while the exam is focused. In dev_mode, lockdown flags
    // (always_on_top, skip_taskbar, closable, content_protected, keyboard hook,
    // foreground guard) remain OFF so the developer can Alt+Tab/Win/close freely.
    let mut win_builder = WindowBuilder::new(app, "exam")
        .title("VKU Proctor - Exam")
        .fullscreen(true)
        .decorations(false)
        .resizable(false)
        .minimizable(dev_mode)
        .closable(dev_mode)
        .always_on_top(!dev_mode)
        .skip_taskbar(!dev_mode);

    if !dev_mode && policy.exclude_from_capture {
        win_builder = win_builder.content_protected(true);
    }

    let window = win_builder
        .build()
        .map_err(|e| crate::error::AppError::Internal(format!("Failed to build exam window: {}", e)))?;

    let (logical_w, logical_h) = window_logical_size(&window);
    let hud_h = HUD_HEIGHT.min(logical_h.max(1.0));
    let exam_h = (logical_h - hud_h).max(0.0);
    let side = preview_width(logical_w, logical_h, webcam.is_some());

    // ── 4. Add child webview "hud" (top 40 logical px) ───────────────────────
    // Using WebviewUrl::App works uniformly in both `tauri dev` (devUrl) and release builds.
    let hud_builder = WebviewBuilder::new("hud", WebviewUrl::App("index.html#/hud".into()))
        .devtools(dev_mode);

    let hud_webview = window
        .add_child(
            hud_builder,
            LogicalPosition::new(0.0, 0.0),
            LogicalSize::new(logical_w, hud_h),
        )
        .map_err(|e| crate::error::AppError::Internal(format!("Failed to add HUD webview: {}", e)))?;

    // ── 5. Add child webview "exam" (remaining area, isolated: NO capabilities) ─
    let nav_matcher = origin_matcher.clone();
    let app_for_nav = app.clone();
    let nav_events = events.clone();
    let popup_events = events.clone();
    let download_events = events.clone();
    let exam_builder = WebviewBuilder::new("exam", WebviewUrl::External(exam_parsed))
        .initialization_script(&init_script)
        .devtools(dev_mode)
        .incognito(!dev_mode)
        .on_new_window(move |_url, _features| {
            record_block(&popup_events, "WINDOW_OPEN_BLOCKED");
            tauri::webview::NewWindowResponse::Deny
        })
        .on_download(move |_, event| {
            if matches!(event, tauri::webview::DownloadEvent::Requested { .. }) {
                record_block(&download_events, "DOWNLOAD_BLOCKED");
                return false;
            }
            true
        })
        .on_navigation(move |url| {
            let s = url.as_str();
            if s == "about:blank" || nav_matcher.is_allowed(s) {
                true
            } else {
                record_block(&nav_events, "NAVIGATION_BLOCKED");
                let _ = app_for_nav.emit(
                    "hud-notice",
                    serde_json::json!({
                        "level": "warning",
                        "text": "Điều hướng bị chặn",
                        "sticky": false,
                    }),
                );
                false
            }
        });

    let exam_webview = window
        .add_child(
            exam_builder,
            LogicalPosition::new(0.0, hud_h),
            LogicalSize::new(logical_w - side, exam_h),
        )
        .map_err(|e| crate::error::AppError::Internal(format!("Failed to add exam webview: {}", e)))?;

    if webcam.is_some() {
        let preview = WebviewBuilder::new(
            "webcam-preview", WebviewUrl::App("index.html#/webcam-preview".into()),
        ).focused(false).devtools(dev_mode);
        window.add_child(preview, LogicalPosition::new(logical_w - side, hud_h),
            LogicalSize::new(side.max(1.0), exam_h))
            .map_err(|e| crate::error::AppError::Internal(format!("Webcam preview: {e}")))?;
    }

    for view in [&hud_webview, &exam_webview] {
        let drop_events = events.clone();
        view.on_webview_event(move |event| {
            if let tauri::WebviewEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. }) = event {
                use crate::events::model::{EventSource, RawEvent, Severity};
                let _ = drop_events.try_send(RawEvent::new(
                    "FILE_DROP_BLOCKED", EventSource::Webview, Severity::Warning,
                    serde_json::json!({ "count": paths.len() }), None,
                ));
            }
        });
    }

    #[cfg(windows)]
    attach_bridge(&exam_webview, bridge.clone(), origin_matcher.clone(), events)
        .map_err(|error| crate::error::AppError::Internal(error.to_string()))?;

    // ── 6. Sync child bounds on resize/DPI change & handle CloseRequested ────
    let app_for_ev = app.clone();
    let win_for_ev = window.clone();
    let preview = webcam.clone();
    let close_in_progress = Arc::new(AtomicBool::new(false));
    window.on_window_event(move |event| match event {
        WindowEvent::Resized(physical_size) => {
            let scale = win_for_ev.scale_factor().unwrap_or(1.0).max(1.0);
            update_child_bounds(
                &app_for_ev,
                physical_size.width as f64 / scale,
                physical_size.height as f64 / scale,
                preview.as_ref().is_some_and(|feed| feed.visible()),
            );
        }
        WindowEvent::ScaleFactorChanged {
            scale_factor,
            new_inner_size,
            ..
        } => {
            let scale = (*scale_factor).max(1.0);
            update_child_bounds(
                &app_for_ev,
                new_inner_size.width as f64 / scale,
                new_inner_size.height as f64 / scale,
                preview.as_ref().is_some_and(|feed| feed.visible()),
            );
        }
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            if dev_mode {
                if !close_in_progress.swap(true, Ordering::AcqRel) {
                    let app_clone = app_for_ev.clone();
                    tauri::async_runtime::spawn(async move {
                        let _ = crate::commands::session::perform_finish(&app_clone, "student_finish").await;
                    });
                }
            } else {
                tracing::warn!("Blocked CloseRequested on exam window in lockdown mode");
                let _ = app_for_ev.emit(
                    "hud-notice",
                    serde_json::json!({
                        "level": "warning",
                        "text": "Không thể đóng cửa sổ trong khi thi",
                        "sticky": false,
                    }),
                );
            }
        }
        _ => {}
    });

    // ── 7. Apply kiosk Z-order/monitor bounds in non-dev mode, sync & focus ──
    #[cfg(target_os = "windows")]
    if !dev_mode {
        if let Ok(raw) = window.hwnd() {
            crate::lockdown::kiosk::apply_kiosk(windows::Win32::Foundation::HWND(raw.0));
        }
    }

    let (final_w, final_h) = window_logical_size(&window);
    update_child_bounds(app, final_w, final_h, webcam.is_some());
    let _ = window.show();
    let _ = window.set_focus();

    // ── 8. Hide main launcher window AFTER exam window is visible ────────────
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.hide();
    }

    tracing::info!(
        exam_url = exam_url,
        dev_mode = dev_mode,
        logical_w = final_w,
        logical_h = final_h,
        webcam = webcam.is_some(),
        "Unified fullscreen exam window created"
    );

    Ok(ExamWindowHandle {
        window,
        hud_webview,
        exam_webview,
        bridge,
        origin_matcher,
    })
}

fn record_block(events: &crate::monitors::EventSender, kind: &str) {
    use crate::events::model::{EventSource, RawEvent, Severity};
    let _ = events.try_send(RawEvent::new(
        kind, EventSource::Webview, Severity::Warning, serde_json::json!({}), Some(kind.into()),
    ));
}

#[cfg(windows)]
fn attach_bridge(
    view: &Webview,
    bridge: Arc<WebviewBridge>,
    origins: OriginMatcher,
    events: crate::monitors::EventSender,
) -> tauri::Result<()> {
    use webview2_com::{take_pwstr, PermissionRequestedEventHandler, WebMessageReceivedEventHandler};
    use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_PERMISSION_STATE_DENY;

    view.with_webview(move |platform| {
        let install = || unsafe {
            let webview = platform.controller().CoreWebView2()?;
            let mut token = 0;
            let permission_events = events.clone();
            webview.add_PermissionRequested(
                &PermissionRequestedEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?;
                        record_block(&permission_events, "PERMISSION_DENIED");
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            webview.add_WebMessageReceived(
                &WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
                    let Some(args) = args else { return Ok(()) };
                    let mut source = Default::default();
                    args.Source(&mut source)?;
                    if !origins.is_allowed(&take_pwstr(source)) {
                        return Ok(());
                    }
                    let mut message = Default::default();
                    if args.TryGetWebMessageAsString(&mut message).is_ok() {
                        if let Some(event) = bridge.handle_message(&take_pwstr(message)) {
                            let _ = events.try_send(event);
                        }
                    }
                    Ok(())
                })),
                &mut token,
            )
        };
        if let Err(error) = install() {
            tracing::error!(%error, "Cannot attach exam WebView2 event bridge");
        }
    })
}

/// Close the exam container window (along with its `hud` and `exam` child webviews)
/// and restore the `main` launcher window.
pub fn close_exam_windows(app: &AppHandle) {
    // 1. Ensure `main` is visible FIRST so the app never hits 0 visible windows
    //    (which could trigger RunEvent::ExitRequested on Windows).
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.show();
        let _ = main.unminimize();
    }

    // 2. Immediately strip TOPMOST, exit fullscreen, hide, and destroy the exam window
    //    (which atomically destroys all child webviews).
    if let Some(win) = app.get_window("exam") {
        #[cfg(target_os = "windows")]
        remove_topmost(&win);
        let _ = win.set_fullscreen(false);
        let _ = win.hide();
        let _ = win.destroy();
    }

    // Defensive cleanup in case a standalone "hud" window ever existed.
    if let Some(win) = app.get_window("hud") {
        #[cfg(target_os = "windows")]
        remove_topmost(&win);
        let _ = win.hide();
        let _ = win.destroy();
    }

    // 3. Focus `main` now that the exam window is gone.
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.show();
        let _ = main.unminimize();
        let _ = main.set_focus();
    }
}

/// Remove `HWND_TOPMOST` from a window so it no longer sits above the main window or taskbar.
#[cfg(target_os = "windows")]
fn remove_topmost(window: &Window) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, HWND_NOTOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    };

    if let Ok(raw) = window.hwnd() {
        let hwnd = HWND(raw.0);
        // SAFETY: HWND is valid — obtained directly from the living Tauri window.
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                HWND_NOTOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn webcam_column_leaves_room_for_the_exam() {
        for (w,h,expected) in [(1280.,720.,320.),(1366.,768.,340.),(1536.,864.,384.),(1920.,1080.,448.)] {
            assert_eq!(super::preview_width(w,h,true),expected+24.);
            assert_eq!(super::preview_width(w,h,false),0.);
            for scale in [1.,1.25,1.5] {
                let col = super::preview_width(w/scale,h/scale,true);
                assert!(col > 24. && col <= w/scale*0.5);
                assert!((col-24.)*0.75+120. <= h/scale-super::HUD_HEIGHT);
            }
        }
    }

    #[test]
    fn test_capabilities_exclude_exam_and_remote() {
        let cap_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("capabilities");
        let entries = std::fs::read_dir(&cap_dir).expect("capabilities dir exists");
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("json") {
                let raw = std::fs::read_to_string(&path).expect("readable capability json");
                let parsed: serde_json::Value =
                    serde_json::from_str(&raw).expect("valid capability json");
                if let Some(arr) = parsed.get("windows").and_then(|v| v.as_array()) {
                    assert!(
                        !arr.iter().any(|w| w.as_str() == Some("exam")),
                        "{:?} must not grant capabilities to 'exam' window",
                        path
                    );
                }
                if let Some(arr) = parsed.get("webviews").and_then(|v| v.as_array()) {
                    assert!(
                        !arr.iter().any(|w| w.as_str() == Some("exam")),
                        "{:?} must not grant capabilities to 'exam' webview",
                        path
                    );
                }
                assert!(
                    parsed.get("remote").is_none(),
                    "{:?} must not grant remote URL capabilities",
                    path
                );
            }
        }
    }
}

