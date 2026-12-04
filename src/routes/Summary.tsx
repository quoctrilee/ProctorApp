import { useEffect } from "react";
import { useNavigate } from "react-router-dom";
import { invoke } from "@tauri-apps/api/core";
import { useAppStore } from "@/store";
import vi from "@/i18n/vi";

interface RawSyncStatus {
  connection: "offline" | "connecting" | "online" | "http_fallback";
  pending: number;
  last_ack_at: number | null;
  last_error: string | null;
}

function Summary() {
  const navigate = useNavigate();
  const syncStatus = useAppStore((s) => s.syncStatus);
  const setSyncStatus = useAppStore((s) => s.setSyncStatus);
  const recentEvents = useAppStore((s) => s.recentEvents);
  const resetSession = useAppStore((s) => s.resetSession);

  useEffect(() => {
    invoke<RawSyncStatus>("sync_get_status")
      .then((st) => {
        setSyncStatus({
          connection: st.connection,
          pending: Number(st.pending ?? 0),
          lastAckAt: st.last_ack_at,
          lastError: st.last_error,
        });
      })
      .catch(() => {});
  }, [setSyncStatus]);

  const handleExit = () => {
    if (syncStatus.pending > 0) {
      if (!confirm(vi.summary.confirmExit)) return;
    }
    invoke("app_exit").catch(() => {
      window.close();
    });
  };

  const handleNewSession = () => {
    resetSession();
    navigate("/");
  };

  const totalEvents = recentEvents.length;

  return (
    <div className="flex-1 flex items-center justify-center p-8">
      <div className="w-full max-w-md space-y-6">
        <h1 className="text-2xl font-bold text-center">{vi.summary.title}</h1>

        <div className="space-y-3">
          <div className="flex justify-between p-3 bg-gray-50 dark:bg-gray-800 rounded-lg">
            <span className="text-gray-600 dark:text-gray-400">{vi.summary.events}</span>
            <span className="font-medium">{totalEvents}</span>
          </div>

          <div className="flex justify-between p-3 bg-gray-50 dark:bg-gray-800 rounded-lg">
            <span className="text-gray-600 dark:text-gray-400">{vi.summary.syncStatus}</span>
            <span
              className={`font-medium ${
                syncStatus.pending === 0 ? "text-green-600" : "text-amber-600"
              }`}
            >
              {syncStatus.pending === 0
                ? vi.summary.synced
                : vi.summary.pending.replace("{count}", String(syncStatus.pending))}
            </span>
          </div>
        </div>

        {syncStatus.pending > 0 && (
          <div className="p-3 bg-amber-50 dark:bg-amber-900/20 text-amber-700 rounded-lg text-sm animate-pulse">
            {vi.summary.pending.replace("{count}", String(syncStatus.pending))}
          </div>
        )}

        <div className="flex gap-3">
          <button
            onClick={handleNewSession}
            className="flex-1 py-2 px-4 border border-gray-300 dark:border-gray-600 rounded-lg hover:bg-gray-50 dark:hover:bg-gray-800 font-medium"
          >
            Phiên thi mới
          </button>
          <button
            onClick={handleExit}
            className="flex-1 py-2 px-4 bg-gray-700 text-white rounded-lg hover:bg-gray-800 font-medium"
          >
            {vi.summary.exit}
          </button>
        </div>
      </div>
    </div>
  );
}

export default Summary;
