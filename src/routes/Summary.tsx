import { useEffect, useState } from "react";
import { useNavigate, useSearchParams } from "react-router-dom";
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
  const [params] = useSearchParams();
  const navigate = useNavigate();
  const syncStatus = useAppStore((s) => s.syncStatus);
  const setSyncStatus = useAppStore((s) => s.setSyncStatus);
  const warningCount = useAppStore((s) => s.warningCount);
  const resetSession = useAppStore((s) => s.resetSession);
  const sessionId = useAppStore((s) => s.session?.sessionId);
  const [retrying, setRetrying] = useState(false);
  const [retryError, setRetryError] = useState("");
  const syncComplete = syncStatus.connection === "online" && syncStatus.pending === 0;
  const syncing = retrying || syncStatus.connection === "connecting";

  // Poll sync status every 500ms until all events are synced
  useEffect(() => {
    const pollStatus = async () => {
      try {
        const st = await invoke<RawSyncStatus>("sync_get_status");
        setSyncStatus({
          connection: st.connection,
          pending: Number(st.pending ?? 0),
          lastAckAt: st.last_ack_at,
          lastError: st.last_error,
        });

      } catch (err) {
        console.error("Failed to get sync status:", err);
      }
    };

    pollStatus();
    const interval = setInterval(pollStatus, 500);

    return () => clearInterval(interval);
  }, [setSyncStatus]);

  async function retry() {
    if (!sessionId) return;
    setRetrying(true);
    setRetryError("");
    try {
      await invoke("sync_retry_now", { sessionId });
    } catch {
      setRetryError("Chưa thể xác nhận kết thúc với máy chủ. Vui lòng thử lại.");
    } finally {
      setRetrying(false);
    }
  }

  const handleExit = () => {
    if (!syncComplete) {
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

  return (
    <div className="flex-1 flex items-center justify-center p-8">
      <div className="w-full max-w-md space-y-6">
        <h1 className="text-2xl font-bold text-center">
          {params.has("blocked") ? "Giám thị đã chặn máy này trong phòng thi" : vi.summary.title}
        </h1>

        <div className="space-y-3">
          <div className="flex justify-between p-3 bg-gray-50 dark:bg-gray-800 rounded-lg">
            <span className="text-gray-600 dark:text-gray-400">{vi.summary.warnings}</span>
            <span className="font-medium tabular-nums">{warningCount}</span>
          </div>

          <div className="flex justify-between p-3 bg-gray-50 dark:bg-gray-800 rounded-lg">
            <span className="text-gray-600 dark:text-gray-400">{vi.summary.syncStatus}</span>
            <span
              className={`font-medium flex items-center gap-2 ${
                syncComplete ? "text-green-600" : "text-amber-600"
              }`}
            >
              {syncing && syncStatus.pending > 0 && (
                <span className="inline-block w-4 h-4 border-2 border-amber-600 border-t-transparent rounded-full animate-spin" />
              )}
              {syncComplete
                ? vi.summary.synced
                : syncStatus.pending > 0
                  ? vi.summary.pending.replace("{count}", String(syncStatus.pending))
                  : "Chờ máy chủ xác nhận"}
            </span>
          </div>
        </div>

        {syncing && syncStatus.pending > 0 && (
          <div className="p-3 bg-blue-50 dark:bg-blue-900/20 text-blue-700 dark:text-blue-300 rounded-lg text-sm flex items-center gap-2">
            <span className="inline-block w-4 h-4 border-2 border-blue-600 border-t-transparent rounded-full animate-spin" />
            <span>Đang đồng bộ dữ liệu với máy chủ... {syncStatus.pending} sự kiện còn lại</span>
          </div>
        )}

        {syncComplete && syncStatus.pending === 0 && (
          <div className="p-3 bg-green-50 dark:bg-green-900/20 text-green-700 dark:text-green-300 rounded-lg text-sm font-medium animate-pulse">
            ✅ Đã đồng bộ hoàn tất! Tất cả dữ liệu đã được gửi lên máy chủ an toàn.
          </div>
        )}

        {!syncComplete && (retryError || syncStatus.lastError) && (
          <div className="p-3 bg-amber-50 dark:bg-amber-900/20 text-amber-700 dark:text-amber-300 rounded-lg text-sm">
            <p role="status">{retryError || "Chưa thể đồng bộ phiên với máy chủ."}</p>
            {sessionId && <button onClick={() => void retry()} disabled={retrying} className="mt-2 font-medium underline">
              {retrying ? "Đang gửi lại…" : "Gửi lại"}
            </button>}
          </div>
        )}

        <div className="flex gap-3">
          <button
            onClick={handleNewSession}
            className="flex-1 py-2 px-4 border border-gray-300 dark:border-gray-600 rounded-lg hover:bg-gray-50 dark:hover:bg-gray-800 font-medium"
          >
            Vào phòng khác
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
