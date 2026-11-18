import { useEffect, useState } from "react";
import { useNavigate } from "react-router-dom";
import { invoke } from "@tauri-apps/api/core";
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
  const [info, setInfo] = useState<RecoveryInfo | null>(null);
  const [loading, setLoading] = useState(true);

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
    try {
      await invoke("session_resume");
      navigate("/preflight");
    } catch (err) {
      console.error("session_resume failed:", err);
    }
  };

  const handleDiscard = async () => {
    if (!confirm(vi.recovery.confirmDiscard)) return;
    try {
      await invoke("session_discard");
      navigate("/");
    } catch (err) {
      console.error("session_discard failed:", err);
      navigate("/");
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
        <h1 className="text-2xl font-bold text-center">{vi.recovery.title}</h1>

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

        <div className="flex gap-3">
          <button
            onClick={handleDiscard}
            className="flex-1 py-2 px-4 border border-red-300 text-red-600 rounded-lg hover:bg-red-50 dark:hover:bg-red-900/20"
          >
            {vi.recovery.discard}
          </button>
          <button
            onClick={handleResume}
            className="flex-1 py-2 px-4 bg-blue-600 text-white rounded-lg hover:bg-blue-700 font-medium"
          >
            {vi.recovery.resume}
          </button>
        </div>
      </div>
    </div>
  );
}

export default Recovery;
