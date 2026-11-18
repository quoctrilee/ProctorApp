import { invoke } from "@tauri-apps/api/core";
import { useAppStore } from "@/store";
import vi from "@/i18n/vi";

function Summary() {
  const syncStatus = useAppStore((s) => s.syncStatus);
  const recentEvents = useAppStore((s) => s.recentEvents);

  const handleExit = () => {
    if (syncStatus.pending > 0) {
      if (!confirm(vi.summary.confirmExit)) return;
    }
    invoke("emergency_exit", { code: "" }).catch(() => {});
    window.close();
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

        <button
          onClick={handleExit}
          className="w-full py-2 px-4 bg-gray-700 text-white rounded-lg hover:bg-gray-800 font-medium"
        >
          {vi.summary.exit}
        </button>
      </div>
    </div>
  );
}

export default Summary;
