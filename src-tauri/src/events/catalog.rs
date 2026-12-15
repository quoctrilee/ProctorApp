use super::model::Severity;

pub const EXAM_STARTED: &str = "EXAM_STARTED";
pub const SESSION_STARTED: &str = "SESSION_STARTED";
pub const SESSION_ENDED: &str = "SESSION_ENDED";
pub const SESSION_RESUMED: &str = "SESSION_RESUMED";

/// Returns the default severity for an event type
pub fn default_severity(event_type: &str) -> Severity {
    match event_type {
        // App/Session - info
        "SESSION_STARTED"
        | "EXAM_STARTED"
        | "SESSION_ENDED"
        | "POLICY_UPDATED"
        | "CONNECTIVITY_LOST"
        | "CONNECTIVITY_RESTORED" => Severity::Info,

        // App/Session - warning
        "SESSION_RESUMED"
        | "APP_CLOSE_ATTEMPT"
        | "MONITOR_FAILED"
        | "SYSTEM_TIME_CHANGED" => Severity::Warning,

        // App/Session - critical
        "DEBUGGER_ATTACHED" => Severity::Critical,

        // WebView - info
        "EXAM_PAGE_LOADED"
        | "PAGE_NAVIGATED"
        | "KEY_BLOCKED"
        | "CONTEXT_MENU_BLOCKED"
        | "PERMISSION_DENIED"
        | "MOUSE_LEFT_WINDOW" => Severity::Info,

        // WebView - warning
        "NAVIGATION_BLOCKED"
        | "WINDOW_OPEN_BLOCKED"
        | "PAGE_VISIBILITY_CHANGED"
        | "CLIPBOARD_BLOCKED"
        | "DRAG_START_BLOCKED"
        | "DROP_BLOCKED"
        | "FILE_DROP_BLOCKED"
        | "DOWNLOAD_BLOCKED"
        | "PRINT_ATTEMPT"
        | "INPUT_ANOMALY"
        | "BRIDGE_MISSING" => Severity::Warning,

        // OS - info
        "SHORTCUT_BLOCKED"
        | "FOCUS_REGAINED"
        | "PROCESS_BLACKLISTED_EXITED"
        | "PROCESS_TERMINATED"
        | "USB_DEVICE_DETACHED"
        | "SESSION_UNLOCKED"
        | "SYSTEM_RESUMED"
        | "session.unlocked"
        | "power.resume"
        | "monitor.count" => Severity::Info,

        // OS - warning
        "FOCUS_LOST"
        | "DISPLAY_CHANGED"
        | "USB_DEVICE_ATTACHED"
        | "CLIPBOARD_CHANGED"
        | "SESSION_LOCKED"
        | "SYSTEM_SUSPENDED"
        | "app.focus.lost"
        | "monitor.added"
        | "clipboard.change"
        | "session.locked"
        | "power.suspend" => Severity::Warning,

        // OS - critical
        "PROCESS_BLACKLISTED_DETECTED"
        | "VIRTUAL_DEVICE_DETECTED"
        | "VM_DETECTED"
        | "REMOTE_SESSION_DETECTED"
        | "process.blacklisted" => Severity::Critical,

        // Preflight
        "PREFLIGHT_RESULT" => Severity::Info,

        _ => Severity::Info,
    }
}
