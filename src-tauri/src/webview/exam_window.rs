// Exam Window creation and management (M5)

use std::sync::Arc;
use tauri::{AppHandle, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::error::AppResult;
use crate::session::policy::Policy;
use super::bridge::{BridgeConfig, WebviewBridge};
use super::origin::OriginMatcher;

pub struct ExamWindowHandle {
    pub window: WebviewWindow,
    pub bridge: Arc<WebviewBridge>,
    pub origin_matcher: OriginMatcher,
}

pub fn create_exam_window(
    app: &AppHandle,
    exam_url: &str,
    policy: &Policy,
    dev_mode: bool,
) -> AppResult<ExamWindowHandle> {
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
    let origin_matcher = OriginMatcher::new(policy.allowed_origins.clone(), dev_mode);

    let mut builder = WebviewWindowBuilder::new(
        app,
        "exam",
        WebviewUrl::External(url::Url::parse(exam_url).map_err(|e| crate::error::AppError::Validation(e.to_string()))?),
    )
    .title("VKU Proctor - Exam")
    .initialization_script(&init_script);

    if dev_mode {
        builder = builder
            .inner_size(1280.0, 800.0)
            .resizable(true)
            .decorations(true)
            .always_on_top(false);
    } else {
        builder = builder
            .fullscreen(true)
            .resizable(false)
            .decorations(false)
            .always_on_top(true)
            .skip_taskbar(true);
    }

    let window = builder
        .build()
        .map_err(|e| crate::error::AppError::Internal(format!("Failed to build exam window: {}", e)))?;

    Ok(ExamWindowHandle {
        window,
        bridge,
        origin_matcher,
    })
}
