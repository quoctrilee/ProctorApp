// Process Monitor: polls the running process list using CreateToolhelp32Snapshot every 2 seconds.
// Matches against a blacklist (Vec<String>, lowercase).
// Emits `process.blacklisted` on first detection per process name.
// Clears detections when a blacklisted process exits.
// In dev mode: logs only, does not emit event.

use std::collections::{HashMap, HashSet};
use tokio::task::JoinHandle;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};

use crate::events::model::{EventSource, RawEvent, Severity};
use crate::events::pipeline::now_ms;
use crate::monitors::{Monitor, MonitorCtx, MonitorError};
use crate::session::policy::Policy;

/// Default list of blacklisted process names (lowercase)
pub const DEFAULT_BLACKLIST: &[&str] = &[
    "anydesk.exe",
    "teamviewer.exe",
    "teamviewer_service.exe",
    "rustdesk.exe",
    "ultraviewer_desktop.exe",
    "parsecd.exe",
    "remoting_host.exe",
    "mstsc.exe",
    "vmware-vmx.exe",
    "vmware.exe",
    "virtualboxvm.exe",
    "qemu-system-x86_64.exe",
    "obs64.exe",
    "manycam.exe",
    "xsplitvcam.exe",
    "bdcam.exe",
    "sharex.exe",
    "discord.exe",
    "telegram.exe",
    "cheatengine-x86_64.exe",
    "processhacker.exe",
];

pub(crate) fn active_blacklist(policy: &Policy) -> HashSet<String> {
    if policy.process_blacklist.is_empty() {
        DEFAULT_BLACKLIST.iter().map(|name| name.to_string()).collect()
    } else {
        policy.process_blacklist.iter().map(|name| name.to_lowercase()).collect()
    }
}

/// Collect a snapshot keyed by lowercase executable name.
pub fn snapshot_processes() -> windows::core::Result<HashMap<String, u32>> {
    use windows::Win32::Foundation::ERROR_NO_MORE_FILES;

    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)? };
    let read = || -> windows::core::Result<_> {
        let mut processes = HashMap::new();
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        unsafe { Process32FirstW(snapshot, &mut entry)? };
        loop {
            let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
            let exe_name = String::from_utf16_lossy(&entry.szExeFile[..len]).to_lowercase();
            processes.insert(exe_name, entry.th32ProcessID);

            match unsafe { Process32NextW(snapshot, &mut entry) } {
                Ok(()) => {}
                Err(error) if error.code() == ERROR_NO_MORE_FILES.to_hresult() => break,
                Err(error) => return Err(error),
            }
        }
        Ok(processes)
    };
    let processes = read();
    unsafe { let _ = CloseHandle(snapshot); }
    processes
}

pub struct ProcessMonitor {
    task: Option<JoinHandle<()>>,
}

impl ProcessMonitor {
    pub fn new() -> Self {
        Self { task: None }
    }
}

impl Default for ProcessMonitor {
    fn default() -> Self {
        Self::new()
    }
}

impl Monitor for ProcessMonitor {
    fn name(&self) -> &'static str {
        "process"
    }

    fn start(&mut self, ctx: MonitorCtx) -> Result<(), MonitorError> {
        if self.task.is_some() {
            return Ok(()); // Idempotent
        }

        let shutdown = ctx.shutdown.clone();
        let bus = ctx.bus.clone();
        let dev_mode = ctx.dev_mode;

        let blacklist = active_blacklist(&ctx.policy);

        let task = tokio::spawn(async move {
            let mut interval = tokio::time::interval(std::time::Duration::from_secs(2));
            // Missed tick behavior: skip to avoid burst polling
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

            let mut poll = 0;
            // Currently detected blacklisted processes: { exe_name -> pid }
            let mut active_detections: HashMap<String, u32> = HashMap::new();

            loop {
                tokio::select! {
                    _ = shutdown.cancelled() => {
                        tracing::debug!("ProcessMonitor: shutdown signal received");
                        break;
                    }
                    _ = interval.tick() => {
                        // Run process snapshot in blocking thread pool
                        let current_processes = match tokio::task::spawn_blocking(snapshot_processes).await {
                            Ok(Ok(processes)) => processes,
                            error => {
                                tracing::warn!(?error, "Cannot scan running processes");
                                continue;
                            }
                        };

                        poll = (poll + 1) % 3;
                        // 1. Detect newly matching blacklisted processes
                        for (proc_name, pid) in &current_processes {
                            if !dev_mode && poll == 0 && active_detections.contains_key(proc_name) {
                                let _ = bus.try_send(RawEvent::new(
                                    "process.active", EventSource::Os, Severity::Info,
                                    serde_json::json!({"process":proc_name,"pid":pid}), None,
                                ));
                            }
                            if blacklist.contains(proc_name) && !active_detections.contains_key(proc_name) {
                                active_detections.insert(proc_name.clone(), *pid);

                                if dev_mode {
                                    tracing::info!(
                                        process = proc_name.as_str(),
                                        pid = *pid,
                                        "Dev mode: process.blacklisted detected (logging only, not emitting)"
                                    );
                                } else {
                                    tracing::warn!(
                                        process = proc_name.as_str(),
                                        pid = *pid,
                                        "Blacklisted process detected: process.blacklisted"
                                    );

                                    let now = now_ms();
                                    let event = RawEvent {
                                        event_type: "process.blacklisted".to_string(),
                                        source: EventSource::Os,
                                        severity: Severity::Critical,
                                        ts: now,
                                        mono_ms: now,
                                        payload: serde_json::json!({
                                            "process": proc_name,
                                            "pid": pid,
                                        }),
                                        throttle_key: Some(format!("proc:{}", proc_name)),
                                    };
                                    let _ = bus.try_send(event);
                                }
                            }
                        }

                        // 2. Clear detections when a detected process exits
                        let mut exited = Vec::new();
                        for proc_name in active_detections.keys() {
                            if !current_processes.contains_key(proc_name) {
                                exited.push(proc_name.clone());
                            }
                        }

                        for proc_name in exited {
                            if let Some(pid) = active_detections.remove(&proc_name) {
                                if !dev_mode {
                                    let _ = bus.try_send(RawEvent::new(
                                        "process.exited", EventSource::Os, Severity::Info,
                                        serde_json::json!({"process":proc_name,"pid":pid}), None,
                                    ));
                                }
                                tracing::info!(
                                    process = proc_name.as_str(),
                                    pid = pid,
                                    "Blacklisted process exited, clearing detection"
                                );
                            }
                        }
                    }
                }
            }
            tracing::info!("ProcessMonitor task stopped");
        });

        self.task = Some(task);
        Ok(())
    }

    fn stop(&mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
        }
    }
}

impl Drop for ProcessMonitor {
    fn drop(&mut self) {
        self.stop();
    }
}
