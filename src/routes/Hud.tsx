import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useAppStore } from "@/store";
import vi from "@/i18n/vi";

interface RawSnapshot {
  session_id: string;
  warning_count: number;
  state: string;
  exam?: { title?: string; ends_at?: number | null };
  student?: { id?: string; name?: string };
  started_at?: number | null;
  clock_offset_ms?: number;
}

interface RawSyncStatus {
  connection: "offline" | "connecting" | "online" | "http_fallback";
  pending: number;
  last_ack_at: number | null;
  last_error: string | null;
}

type FinishStep = "idle" | "confirm1" | "confirm2" | "submitting";

type WebcamView = { visible: boolean; hint: string | null };
const webcamHints: Record<string, string> = {
  camera: "Mất tín hiệu webcam",
  inference: "Lỗi phân tích webcam",
  runtime: "Không mở được bộ nhận dạng",
  no_face: "Vui lòng đưa khuôn mặt vào khung hình",
  multiple_faces: "Có nhiều khuôn mặt trong khung hình",
  phone: "Có vật thể giống điện thoại",
  calibrating: "Nhìn thẳng vào camera trong 1,5 giây để căn chỉnh",
  head_left: "Bạn đang quay đầu sang trái",
  head_right: "Bạn đang quay đầu sang phải",
  head_up: "Bạn đang ngẩng đầu",
  head_down: "Bạn đang cúi đầu",
  pose_unavailable: "Chưa đo được góc đầu",
};

function formatClock(ms: number): string {
  const totalSec = Math.max(0, Math.floor(ms / 1000));
  const h = Math.floor(totalSec / 3600);
  const m = Math.floor((totalSec % 3600) / 60);
  const s = totalSec % 60;
  return h > 0
    ? `${h}:${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`
    : `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
}

function Hud() {
  const devMode = useAppStore((s) => s.devMode);
  const syncStatus = useAppStore((s) => s.syncStatus);
  const setSyncStatus = useAppStore((s) => s.setSyncStatus);
  const session = useAppStore((s) => s.session);
  const setSession = useAppStore((s) => s.setSession);
  const notices = useAppStore((s) => s.notices);
  const addNotice = useAppStore((s) => s.addNotice);
  const removeNotice = useAppStore((s) => s.removeNotice);
  const warningCount = useAppStore((s) => s.warningCount);

  const [finishStep, setFinishStep] = useState<FinishStep>("idle");
  const [showExitInput, setShowExitInput] = useState(false);
  const [exitCode, setExitCode] = useState("");
  const [exitError, setExitError] = useState("");
  const [clockText, setClockText] = useState("");
  const [preview, setPreview] = useState<WebcamView | null>(null);

  const updatePreview = (visible: boolean | null) => {
    void invoke<WebcamView | null>("webcam_view", { visible }).then(setPreview).catch(() => {
      addNotice({ id: "webcam-view", level: "warning", text: "Không thể cập nhật ô webcam." });
    });
  };

  // Hints stay local to the HUD even when the camera panel is hidden.
  const hasWebcam = preview !== null;
  useEffect(() => {
    if (!hasWebcam) return;
    let active = true;
    const timer = window.setInterval(() => {
      void invoke<WebcamView | null>("webcam_view", { visible: null }).then((view) => {
        if (active) setPreview(view);
      }).catch(() => {});
    }, 750);
    return () => { active = false; window.clearInterval(timer); };
  }, [hasWebcam]);

  // Hydrate session snapshot + sync status in this child webview on mount
  useEffect(() => {
    updatePreview(null);
    invoke<RawSnapshot | null>("session_get_snapshot")
      .then((snap) => {
        if (snap) {
          setSession({
            sessionId: snap.session_id,
            examTitle: snap.exam?.title ?? "ProctorApp",
            studentName: snap.student?.name ?? "",
            studentId: snap.student?.id ?? "",
            state: (snap.state as "IN_PROGRESS") ?? "IN_PROGRESS",
            endsAt: snap.exam?.ends_at ? snap.exam.ends_at - (snap.clock_offset_ms ?? 0) : null,
            startedAt: snap.started_at ?? Date.now(),
          }, snap.warning_count);
        }
      })
      .catch(() => {});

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
  }, [setSession, setSyncStatus]);

  // Live countdown / elapsed timer
  useEffect(() => {
    const deadline = session?.endsAt
      ? performance.now() + session.endsAt - Date.now()
      : null;
    const update = () => {
      if (deadline !== null) {
        const remaining = deadline - performance.now();
        setClockText(formatClock(remaining));
      } else if (session?.startedAt) {
        setClockText(formatClock(Date.now() - session.startedAt));
      } else {
        setClockText("");
      }
    };
    update();
    const id = setInterval(update, 1000);
    return () => clearInterval(id);
  }, [session?.endsAt, session?.startedAt]);

  const syncColor =
    syncStatus.connection === "online" || syncStatus.connection === "http_fallback"
      ? "text-green-400"
      : syncStatus.connection === "connecting"
      ? "text-yellow-400"
      : "text-red-400";

  const handleReload = async () => {
    try {
      await invoke("session_reload_exam");
    } catch (err) {
      console.error("session_reload_exam:", err);
    }
  };

  const handleFinishSubmit = async () => {
    setFinishStep("submitting");
    try {
      await invoke("session_finish");
    } catch (err) {
      console.error("[HUD] session_finish error:", err);
      setFinishStep("idle");
      addNotice({
        id: "finish-err",
        level: "critical",
        text: "Không thể kết thúc phiên: " + String(err),
      });
    }
  };

  const handleEmergencyExit = async () => {
    try {
      await invoke("emergency_exit", { code: exitCode });
      setShowExitInput(false);
    } catch {
      setExitError("Mã sai");
    }
  };

  return (
    <div className="fixed inset-0 h-10 flex items-center justify-between px-4 bg-gray-900 text-white text-xs select-none overflow-hidden">
      {/* Left: session info */}
      <div className="flex items-center gap-3 shrink-0">
        {devMode && (
          <span className="px-1.5 py-0.5 rounded bg-orange-600 text-[10px] font-bold tracking-wider">
            DEV
          </span>
        )}
        <span className="font-semibold truncate max-w-48">{session?.examTitle ?? "ProctorApp"}</span>
        {session?.studentName && (
          <span className="text-gray-400 truncate max-w-32">{session.studentName}</span>
        )}
        {clockText && (
          <span className="font-mono font-bold text-emerald-400">{clockText}</span>
        )}
        {warningCount > 0 && (
          <span className="text-amber-400 font-medium">⚠ {warningCount} {vi.hud.warnings}</span>
        )}
      </div>

      {/* Center: notices */}
      <div className="flex items-center gap-2 flex-1 justify-center px-3 min-w-0">
        {preview?.hint && (
          <span className="truncate text-amber-300" title={webcamHints[preview.hint]}>
            {webcamHints[preview.hint]}
          </span>
        )}
        {notices.slice(-2).map((n) => (
          <div
            key={n.id}
            className={`flex items-center gap-1 px-2.5 py-0.5 rounded text-xs font-medium truncate ${
              n.level === "critical"
                ? "bg-red-700 text-white animate-pulse"
                : n.level === "warning"
                ? "bg-amber-600 text-white"
                : "bg-blue-700 text-white"
            }`}
          >
            <span className="truncate">{n.text}</span>
            {!n.sticky && (
              <button onClick={() => removeNotice(n.id)} className="ml-1 opacity-70 hover:opacity-100">×</button>
            )}
          </div>
        ))}
      </div>

      {/* Right: sync status + controls (inline confirmation so nothing clips in 40px HUD) */}
      <div className="flex items-center gap-2 shrink-0">
        <span className={`font-medium ${syncColor}`}>
          {syncStatus.connection === "online" || syncStatus.connection === "http_fallback"
            ? vi.hud.online
            : syncStatus.connection === "connecting"
            ? vi.hud.sending
            : vi.hud.offline}
          {syncStatus.pending > 0 && ` (${syncStatus.pending})`}
        </span>

        {showExitInput ? (
          <div className="flex items-center gap-1.5 bg-gray-800 px-2 py-0.5 rounded border border-gray-700">
            <input
              type="password"
              value={exitCode}
              onChange={(e) => { setExitCode(e.target.value); setExitError(""); }}
              placeholder={vi.hud.emergencyCode}
              className="w-28 px-1.5 py-0.5 rounded bg-gray-900 text-white text-xs border border-gray-600 focus:outline-none"
              autoFocus
              onKeyDown={(e) => { if (e.key === "Enter") handleEmergencyExit(); if (e.key === "Escape") setShowExitInput(false); }}
            />
            {exitError && <span className="text-red-400">{exitError}</span>}
            <button
              onClick={handleEmergencyExit}
              className="px-2 py-0.5 bg-red-600 hover:bg-red-500 rounded font-medium"
            >
              OK
            </button>
            <button
              onClick={() => setShowExitInput(false)}
              className="px-1.5 py-0.5 bg-gray-700 hover:bg-gray-600 rounded"
            >
              Hủy
            </button>
          </div>
        ) : finishStep !== "idle" ? (
          <div className="flex items-center gap-1.5 bg-red-950/90 border border-red-600 px-2 py-0.5 rounded">
            <span className="text-red-200 font-medium">
              {finishStep === "confirm1"
                ? "Nộp bài & kết thúc?"
                : finishStep === "confirm2"
                ? "Không thể hoàn tác!"
                : "Đang kết thúc..."}
            </span>
            {finishStep === "confirm1" && (
              <button
                onClick={() => setFinishStep("confirm2")}
                className="px-2 py-0.5 bg-amber-600 hover:bg-amber-500 rounded font-semibold"
              >
                Tiếp tục
              </button>
            )}
            {finishStep === "confirm2" && (
              <button
                onClick={handleFinishSubmit}
                className="px-2 py-0.5 bg-red-600 hover:bg-red-500 rounded font-semibold"
              >
                Xác nhận kết thúc
              </button>
            )}
            {finishStep !== "submitting" && (
              <button
                onClick={() => setFinishStep("idle")}
                className="px-1.5 py-0.5 bg-gray-700 hover:bg-gray-600 rounded"
              >
                Hủy
              </button>
            )}
          </div>
        ) : (
          <>
            {preview !== null && (
              <button
                type="button"
                onClick={() => updatePreview(!preview.visible)}
                aria-pressed={preview.visible}
                title="Ẩn hoặc hiện hình ảnh. Webcam vẫn tiếp tục phân tích."
                className="inline-flex items-center gap-1.5 px-2 py-1 rounded bg-gray-700 hover:bg-gray-600 whitespace-nowrap"
              >
                <svg aria-hidden="true" width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2">
                  <rect x="2" y="6" width="14" height="12" rx="3" />
                  <path d="M16 10l6-3v10l-6-3" />
                </svg>
                {preview.visible ? "Ẩn xem trước" : "Hiện xem trước"}
              </button>
            )}
            <button
              onClick={handleReload}
              title={vi.hud.reload}
              className="px-2.5 py-1 bg-gray-700 hover:bg-gray-600 rounded text-xs font-medium transition"
            >
              {vi.hud.reload}
            </button>

            <button
              onClick={() => setFinishStep("confirm1")}
              className="px-2.5 py-1 bg-red-700 hover:bg-red-600 rounded text-xs font-medium transition"
            >
              {vi.hud.finish}
            </button>

            <button
              onClick={() => { setShowExitInput(true); setExitError(""); setExitCode(""); }}
              title={vi.hud.emergencyExit}
              className="px-1.5 py-1 text-gray-400 hover:text-white rounded text-xs"
            >
              ⋮
            </button>
          </>
        )}
      </div>
    </div>
  );
}

export default Hud;
