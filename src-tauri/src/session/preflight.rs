// Preflight checks run before session starts
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Individual preflight check result
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../src/bindings/")]
pub struct CheckResult {
    pub id: String,
    pub passed: bool,
    pub message: Option<String>,
}

/// Full preflight report
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../src/bindings/")]
pub struct PreflightReport {
    pub checks: Vec<CheckResult>,
    pub all_passed: bool,
}

impl PreflightReport {
    pub fn new(checks: Vec<CheckResult>) -> Self {
        let all_passed = checks.iter().all(|c| c.passed);
        Self { checks, all_passed }
    }
}

/// Run all preflight checks. Emits progress via `on_progress` callback.
pub async fn run_preflight(
    _dev_mode: bool,
    on_progress: impl Fn(&str, bool, Option<&str>),
) -> PreflightReport {
    let mut checks = Vec::new();

    // Check 1: OS version (Windows 10+ required)
    let (os_ok, os_msg) = check_os_version();
    on_progress("os_version", os_ok, os_msg.as_deref());
    checks.push(CheckResult {
        id: "os_version".into(),
        passed: os_ok,
        message: os_msg,
    });

    // Check 2: Single monitor (unless policy allows more)
    let (monitor_ok, monitor_msg) = check_single_monitor();
    on_progress("single_monitor", monitor_ok, monitor_msg.as_deref());
    checks.push(CheckResult {
        id: "single_monitor".into(),
        passed: monitor_ok,
        message: monitor_msg,
    });

    // Check 3: VM detection
    let (vm_ok, vm_msg) = check_not_vm();
    on_progress("not_vm", vm_ok, vm_msg.as_deref());
    checks.push(CheckResult {
        id: "not_vm".into(),
        passed: vm_ok,
        message: vm_msg,
    });

    // Check 4: Remote desktop session
    let (rdp_ok, rdp_msg) = check_not_remote_desktop();
    on_progress("not_remote_desktop", rdp_ok, rdp_msg.as_deref());
    checks.push(CheckResult {
        id: "not_remote_desktop".into(),
        passed: rdp_ok,
        message: rdp_msg,
    });

    // Check 5: Clock integrity (not too far from NTP)
    let (clock_ok, clock_msg) = check_clock_integrity();
    on_progress("clock_integrity", clock_ok, clock_msg.as_deref());
    checks.push(CheckResult {
        id: "clock_integrity".into(),
        passed: clock_ok,
        message: clock_msg,
    });

    PreflightReport::new(checks)
}

fn check_os_version() -> (bool, Option<String>) {
    // On Windows: require Windows 10 (build 10240+)
    #[cfg(target_os = "windows")]
    {
        // We use the kernel32 version API via the windows crate
        // For now, return true (stub)
        (true, None)
    }
    #[cfg(not(target_os = "windows"))]
    {
        (false, Some("Windows required".into()))
    }
}

fn check_single_monitor() -> (bool, Option<String>) {
    // Check monitor count via EnumDisplayMonitors
    // Stub: always pass in this iteration
    (true, None)
}

fn check_not_vm() -> (bool, Option<String>) {
    // Check CPUID hypervisor bit and WMI
    // Stub: always pass
    (true, None)
}

fn check_not_remote_desktop() -> (bool, Option<String>) {
    // Check GetSystemMetrics(SM_REMOTESESSION)
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_REMOTESESSION};
        // SAFETY: GetSystemMetrics is safe to call with a valid metric index
        let is_remote = unsafe { GetSystemMetrics(SM_REMOTESESSION) } != 0;
        if is_remote {
            (false, Some("Phiên Remote Desktop bị cấm".into()))
        } else {
            (true, None)
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        (true, None)
    }
}

fn check_clock_integrity() -> (bool, Option<String>) {
    // Compare wall clock vs monotonic for drift
    // Stub: always pass
    (true, None)
}
