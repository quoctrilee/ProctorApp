import { useEffect, useState } from "react";
import { useNavigate } from "react-router-dom";
import { invoke } from "@tauri-apps/api/core";
import { useAppStore } from "@/store";
import vi from "@/i18n/vi";

interface RecoveryInfo {
  session_id: string;
  exam_title: string;
  joined_at: number;
  state: string;
  unsynced_events: number;
}

function Recovery() {
  const navigate = useNavigate();
  const setSession = useAppStore((s) => s.setSession);
  const [info, setInfo] = useState<RecoveryInfo | null>(null);
  const [loading, setLoading] = useState(true);

  const [action, setAction] = useState<"resume" | "finish" | null>(null);
  const [error, setError] = useState("");
  const interrupted = info?.state === "IN_PROGRESS";

  useEffect(() => {
    const load = async () => {
      try {
        const result = await invoke<RecoveryInfo | null>("session_get_recovery");
        setInfo(result);
        if (!result) navigate("/");
      } catch {
        navigate("/");
      } finally {
        setLoading(false);
      }
    };
    load();
  }, [navigate]);

  const handleResume = async () => {
    if (!info) return;
    setAction("resume");
    setError("");
    try {
      const session = await invoke<{
        session_id: string;
        exam_title: string;
        student_name: string;
        ends_at_ms: number;
      }>("session_resume", { sessionId: info.session_id });
      setSession({
        sessionId: session.session_id,
        examTitle: session.exam_title,
        studentName: session.student_name,
        studentId: "",
        state: "JOINED",
        endsAt: session.ends_at_ms || null,
        startedAt: null,
      });
      const devices = await invoke<{ webcam: boolean; microphone: boolean }>("webcam_policy");
      navigate(devices.webcam || devices.microphone ? "/consent" : "/preflight");
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setAction(null);
    }
  };

  const handleDiscard = async () => {
    if (!info || (interrupted && !confirm(vi.recovery.confirmDiscard))) return;
    setAction("finish");
    setError("");
    try {
      await invoke("session_discard", { sessionId: info.session_id });
      navigate("/");
    } catch (err) {
      setError(errorMessage(err));
      await invoke<RecoveryInfo | null>("session_get_recovery").then(setInfo).catch(console.error);
    } finally {
      setAction(null);
    }
  };

  if (loading) {
    return (
      <div className="flex-1 flex items-center justify-center">
        <div className="animate-spin w-8 h-8 border-2 border-blue-500 border-t-transparent rounded-full" />
      </div>
    );
  }

  if (!info) return null;

  return (
    <div className="flex-1 flex items-center justify-center p-8">
      <div className="w-full max-w-md space-y-6">
        <h1 className="text-2xl font-bold text-center">
          {interrupted ? vi.recovery.title : "Phiên đã kết thúc, đang chờ đồng bộ"}
        </h1>

        <div className="space-y-3 p-4 bg-amber-50 dark:bg-amber-900/20 rounded-lg border border-amber-200 dark:border-amber-800">
          <div className="flex justify-between">
            <span className="text-sm text-gray-600 dark:text-gray-400">{vi.recovery.examName}</span>
            <span className="font-medium">{info.exam_title}</span>
          </div>
          <div className="flex justify-between">
            <span className="text-sm text-gray-600 dark:text-gray-400">{vi.recovery.time}</span>
            <span className="font-medium">
              {new Date(info.joined_at).toLocaleString("vi-VN")}
            </span>
          </div>
          <div className="flex justify-between">
            <span className="text-sm text-gray-600 dark:text-gray-400">{vi.recovery.unsyncedEvents}</span>
            <span className={`font-medium ${info.unsynced_events > 0 ? "text-amber-600" : "text-green-600"}`}>
              {info.unsynced_events}
            </span>
          </div>
        </div>

        {error && <p role="alert" className="text-sm text-red-600">{error}</p>}
        <div className="flex gap-3">
          <button
            onClick={handleDiscard}
            disabled={action !== null}
            className="flex-1 py-2 px-4 border border-red-300 text-red-600 rounded-lg hover:bg-red-50 dark:hover:bg-red-900/20"
          >
            {action === "finish" ? "Đang đồng bộ…" : interrupted ? vi.recovery.discard : "Gửi lại dữ liệu"}
          </button>
          {interrupted && <button
            onClick={handleResume}
            disabled={action !== null}
            className="flex-1 py-2 px-4 bg-blue-600 text-white rounded-lg hover:bg-blue-700 font-medium"
          >
            {action === "resume" ? "Đang khôi phục…" : vi.recovery.resume}
          </button>}
        </div>
        <button
          type="button"
          disabled={action !== null}
          onClick={() => navigate("/")}
          className="w-full text-center text-sm text-blue-600 underline disabled:opacity-50"
        >
          Quay lại màn hình tham gia
        </button>
      </div>
    </div>
  );
}

function errorMessage(error: unknown): string {
  if (typeof error === "string") {
    try {
      const parsed = JSON.parse(error) as { code?: string; message?: string };
      if (parsed.code === "NETWORK") return "Chưa kết nối được với máy chủ của phiên. Dữ liệu vẫn được lưu trên máy.";
      if (parsed.message) return parsed.message;
    } catch {
      return error;
    }
  }
  return "Không thể xử lý phiên thi. Vui lòng thử lại.";
}

export default Recovery;
