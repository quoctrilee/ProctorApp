fn main() {
    let manifest = tauri_build::AppManifest::new().commands(&[
        "app_get_info",
        "app_exit",
        "startup_exam_code",
        "session_join",
        "session_cancel",
        "preflight_run",
        "session_get_recovery",
        "session_resume",
        "session_discard",
        "sync_retry_now",
        "sync_get_status",
        "session_get_snapshot",
        "session_finish",
        "emergency_exit",
        "session_reload_exam",
        "debug_list_events",
        "session_get_state",
    ]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest))
        .expect("Failed to prepare Tauri application");
}
