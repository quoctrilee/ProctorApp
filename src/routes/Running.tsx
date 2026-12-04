import { useEffect, useState } from "react";
import { useNavigate } from "react-router-dom";
import { useAppStore } from "@/store";
import vi from "@/i18n/vi";

function Running() {
  const navigate = useNavigate();
  const session = useAppStore((s) => s.session);
  const sessionState = useAppStore((s) => s.sessionState);
  const syncStatus = useAppStore((s) => s.syncStatus);
  const recentEvents = useAppStore((s) => s.recentEvents);

  useEffect(() => {
    if (sessionState === "FINISHING" || sessionState === "FINISHED") {
      navigate("/summary");
    }
  }, [sessionState, navigate]);

  // Countdown display
  const [remaining, setRemaining] = useState<string>("");
  useEffect(() => {
    if (!session?.endsAt) return;
    const update = () => {
      const diff = session.endsAt! - Date.now();
      if (diff <= 0) { setRemaining("00:00"); return; }
      const h = Math.floor(diff / 3_600_000);
      const m = Math.floor((diff % 3_600_000) / 60_000);
      const s = Math.floor((diff % 60_000) / 1_000);
      setRemaining(h > 0
        ? `${h}:${String(m).padStart(2,"0")}:${String(s).padStart(2,"0")}`
        : `${m}:${String(s).padStart(2,"0")}`);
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
    <div className="flex flex-col h-full p-4 gap-4 text-sm">
      {/* Header */}
      <div className="flex items-center justify-between border-b pb-3">
        <div>
          <h1 className="text-base font-bold">{vi.running.title}</h1>
          {session && (
            <p className="text-xs text-gray-500 mt-0.5">
              {session.examTitle} — {session.studentName}
            </p>
          )}
        </div>
        <div className="flex items-center gap-4">
          {remaining && (
            <span className="font-mono text-lg font-bold">{remaining}</span>
          )}
          <span className={`text-xs font-medium ${syncColor}`}>
            {syncStatus.connection === "online" ? vi.hud.online
             : syncStatus.connection === "connecting" ? vi.hud.sending
             : vi.hud.offline}
            {syncStatus.pending > 0 && ` (${syncStatus.pending} chờ)`}
          </span>
        </div>
      </div>

      {/* Info banner */}
      <div className="p-3 bg-blue-50 dark:bg-blue-900/20 rounded-lg text-xs text-blue-700 dark:text-blue-300">
        📋 Phiên thi đang chạy trong cửa sổ riêng. Thanh điều khiển phía trên cửa sổ thi
        cho phép kết thúc phiên.
      </div>

      {/* Event log */}
      <div className="flex-1 overflow-y-auto">
        <h2 className="text-xs font-medium text-gray-500 mb-2 uppercase tracking-wide">
          {vi.running.eventLog}
        </h2>
        <div className="space-y-1">
          {recentEvents.length === 0 && (
            <p className="text-xs text-gray-400 italic">Chưa có sự kiện nào được ghi lại...</p>
          )}
          {[...recentEvents].reverse().slice(0, 100).map((ev) => (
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
              <span className="font-mono text-gray-400 w-6 text-right">#{ev.seq}</span>
              <span className="font-medium flex-1">{ev.type}</span>
              <span className="text-gray-400 shrink-0">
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

