import { useEffect, useState } from "react";
import { useNavigate } from "react-router-dom";
import { invoke } from "@tauri-apps/api/core";
import { useAppStore } from "@/store";
import vi from "@/i18n/vi";

function Running() {
  const navigate = useNavigate();
  const session = useAppStore((s) => s.session);
  const syncStatus = useAppStore((s) => s.syncStatus);
  const recentEvents = useAppStore((s) => s.recentEvents);
  const [finishing, setFinishing] = useState(false);

  const handleFinish = async () => {
    if (!confirm(vi.hud.confirmFinish)) return;
    if (!confirm(vi.hud.confirmFinish2)) return;
    setFinishing(true);
    try {
      await invoke("session_finish");
      navigate("/summary");
    } catch (err) {
      console.error("session_finish failed:", err);
      setFinishing(false);
    }
  };

  // Countdown display
  const [remaining, setRemaining] = useState<string>("");
  useEffect(() => {
    if (!session?.endsAt) return;
    const update = () => {
      const diff = session.endsAt! - Date.now();
      if (diff <= 0) {
        setRemaining("00:00");
        return;
      }
      const h = Math.floor(diff / 3_600_000);
      const m = Math.floor((diff % 3_600_000) / 60_000);
      const s = Math.floor((diff % 60_000) / 1_000);
      setRemaining(h > 0 ? `${h}:${String(m).padStart(2,"0")}:${String(s).padStart(2,"0")}` : `${m}:${String(s).padStart(2,"0")}`);
    };
    update();
    const id = setInterval(update, 1000);
    return () => clearInterval(id);
  }, [session?.endsAt]);

  const syncColor =
    syncStatus.connection === "online" ? "text-green-600"
    : syncStatus.connection === "connecting" ? "text-yellow-600"
    : "text-red-600";

  return (
    <div className="flex flex-col h-full p-4 gap-4">
      <div className="flex items-center justify-between">
        <h1 className="text-lg font-bold">{vi.running.title}</h1>
        <div className="flex items-center gap-4">
          {remaining && (
            <span className="font-mono text-lg font-bold">{remaining}</span>
          )}
          <span className={`text-sm ${syncColor}`}>
            {syncStatus.connection === "online" ? vi.hud.online
             : syncStatus.connection === "connecting" ? vi.hud.sending
             : vi.hud.offline}
            {syncStatus.pending > 0 && ` (${syncStatus.pending})`}
          </span>
          <button
            onClick={handleFinish}
            disabled={finishing}
            className="py-1.5 px-4 bg-red-600 text-white rounded-lg hover:bg-red-700 disabled:opacity-50 text-sm font-medium"
          >
            {finishing ? "..." : vi.hud.finish}
          </button>
        </div>
      </div>

      <div className="flex-1 overflow-y-auto">
        <h2 className="text-sm font-medium text-gray-500 mb-2">{vi.running.eventLog}</h2>
        <div className="space-y-1">
          {[...recentEvents].reverse().slice(0, 50).map((ev) => (
            <div
              key={`${ev.seq}-${ev.ts}`}
              className={`flex items-center gap-2 text-xs p-2 rounded ${
                ev.severity === "critical"
                  ? "bg-red-50 dark:bg-red-900/20 text-red-700"
                  : ev.severity === "warning"
                  ? "bg-amber-50 dark:bg-amber-900/20 text-amber-700"
                  : "bg-gray-50 dark:bg-gray-800 text-gray-600"
              }`}
            >
              <span className="font-mono text-gray-400">#{ev.seq}</span>
              <span className="font-medium">{ev.type}</span>
              <span className="ml-auto text-gray-400">
                {new Date(ev.ts).toLocaleTimeString("vi-VN")}
              </span>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}

export default Running;
