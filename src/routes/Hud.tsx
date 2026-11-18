import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
import { useAppStore } from "@/store";
import vi from "@/i18n/vi";

function Hud() {
  const syncStatus = useAppStore((s) => s.syncStatus);
  const setSyncStatus = useAppStore((s) => s.setSyncStatus);
  const session = useAppStore((s) => s.session);
  const notices = useAppStore((s) => s.notices);
  const removeNotice = useAppStore((s) => s.removeNotice);
  const warningCount = useAppStore((s) => s.warningCount);

  const [showExitModal, setShowExitModal] = useState(false);
  const [exitCode, setExitCode] = useState("");
  const [exitError, setExitError] = useState("");

  useEffect(() => {
    // Listen to Tauri events
    const unlisten: Array<() => void> = [];

    listen<{ connection: string; pending: number; last_ack_at: number | null; last_error: string | null }>(
      "sync-status",
      (ev) => {
        const p = ev.payload;
        setSyncStatus({
          connection: p.connection as "offline" | "connecting" | "online" | "http_fallback",
          pending: p.pending,
          lastAckAt: p.last_ack_at,
          lastError: p.last_error,
        });
      }
    ).then((u) => unlisten.push(u)).catch(() => {});

    listen<{ text: string; level: string; sticky: boolean }>("hud-notice", (ev) => {
      useAppStore.getState().addNotice({
        id: String(Date.now()),
        text: ev.payload.text,
        level: ev.payload.level as "info" | "warning" | "critical",
        sticky: ev.payload.sticky,
      });
    }).then((u) => unlisten.push(u)).catch(() => {});

    return () => unlisten.forEach((u) => u());
  }, [setSyncStatus]);

  const syncColor =
    syncStatus.connection === "online" ? "text-green-400"
    : syncStatus.connection === "connecting" ? "text-yellow-400"
    : "text-red-400";

  const handleReload = async () => {
    try {
      await invoke("session_reload_exam");
    } catch (err) {
      console.error("session_reload_exam:", err);
    }
  };

  const handleFinish = async () => {
    if (!confirm(vi.hud.confirmFinish)) return;
    if (!confirm(vi.hud.confirmFinish2)) return;
    try {
      await invoke("session_finish");
    } catch (err) {
      console.error("session_finish:", err);
    }
  };

  const handleEmergencyExit = async () => {
    try {
      await invoke("emergency_exit", { code: exitCode });
      setShowExitModal(false);
    } catch {
      setExitError("Mã thoát khẩn cấp không đúng");
    }
  };

  return (
    <>
      <div className="fixed inset-x-0 top-0 h-10 flex items-center justify-between px-4 bg-gray-900 text-white text-xs z-50 select-none">
        {/* Left: session info */}
        <div className="flex items-center gap-3">
          <span className="font-semibold truncate max-w-48">{session?.examTitle ?? "ProctorApp"}</span>
          <span className="text-gray-400 truncate max-w-32">{session?.studentName}</span>
          {warningCount > 0 && (
            <span className="text-amber-400 font-medium">⚠ {warningCount} {vi.hud.warnings}</span>
          )}
        </div>

        {/* Center: notices */}
        <div className="flex items-center gap-2 flex-1 justify-center px-4">
          {notices.slice(-2).map((n) => (
            <div
              key={n.id}
              className={`flex items-center gap-1 px-2.5 py-1 rounded text-xs font-medium ${
                n.level === "critical" ? "bg-red-700 text-white animate-pulse" : n.level === "warning" ? "bg-amber-600 text-white" : "bg-blue-700 text-white"
              }`}
            >
              <span>{n.text}</span>
              {!n.sticky && (
                <button onClick={() => removeNotice(n.id)} className="ml-1 opacity-70 hover:opacity-100">×</button>
              )}
            </div>
          ))}
        </div>

        {/* Right: sync status + reload + finish + emergency menu */}
        <div className="flex items-center gap-3">
          <span className={`font-medium ${syncColor}`}>
            {syncStatus.connection === "online" ? vi.hud.online
             : syncStatus.connection === "connecting" ? vi.hud.sending
             : vi.hud.offline}
            {syncStatus.pending > 0 && ` (${syncStatus.pending})`}
          </span>

          <button
            onClick={handleReload}
            title={vi.hud.reload}
            className="px-2.5 py-1 bg-gray-700 hover:bg-gray-600 rounded text-xs font-medium transition"
          >
            {vi.hud.reload}
          </button>

          <button
            onClick={handleFinish}
            className="px-2.5 py-1 bg-red-700 hover:bg-red-600 rounded text-xs font-medium transition"
          >
            {vi.hud.finish}
          </button>

          <button
            onClick={() => { setShowExitModal(true); setExitError(""); setExitCode(""); }}
            title={vi.hud.emergencyExit}
            className="px-1.5 py-1 text-gray-400 hover:text-white rounded text-xs"
          >
            ⋮
          </button>
        </div>
      </div>

      {/* Emergency exit dialog */}
      {showExitModal && (
        <div className="fixed inset-0 bg-black/60 z-50 flex items-center justify-center p-4">
          <div className="bg-white dark:bg-gray-800 rounded-xl p-5 max-w-sm w-full shadow-2xl text-gray-900 dark:text-gray-100 space-y-4">
            <h3 className="font-bold text-base text-red-600 dark:text-red-400">{vi.hud.emergencyExit}</h3>
            <p className="text-xs text-gray-600 dark:text-gray-300">{vi.hud.emergencyCode}</p>
            <input
              type="password"
              value={exitCode}
              onChange={(e) => setExitCode(e.target.value)}
              placeholder="••••••"
              className="w-full px-3 py-2 border rounded-lg text-sm bg-gray-50 dark:bg-gray-700 dark:border-gray-600"
              autoFocus
            />
            {exitError && <p className="text-xs text-red-600">{exitError}</p>}
            <div className="flex justify-end gap-2">
              <button
                onClick={() => setShowExitModal(false)}
                className="px-3 py-1.5 text-xs text-gray-600 dark:text-gray-300 hover:bg-gray-100 dark:hover:bg-gray-700 rounded-lg"
              >
                Hủy
              </button>
              <button
                onClick={handleEmergencyExit}
                className="px-3 py-1.5 text-xs bg-red-600 hover:bg-red-700 text-white font-medium rounded-lg"
              >
                Xác nhận
              </button>
            </div>
          </div>
        </div>
      )}
    </>
  );
}

export default Hud;
