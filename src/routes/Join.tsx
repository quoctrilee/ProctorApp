import { useState, useEffect } from "react";
import { useNavigate } from "react-router-dom";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useAppStore } from "@/store";
import vi from "@/i18n/vi";

interface SessionInfo {
  session_id: string;
  exam_title: string;
  student_name: string;
  exam_url: string;
  starts_at_ms: number;
  ends_at_ms: number;
  server_time_ms: number;
  clock_offset_ms: number;
  heartbeat_interval_ms: number;
}

function Join() {
  const navigate = useNavigate();
  const setSession = useAppStore((s) => s.setSession);
  const appVersion = useAppStore((s) => s.appVersion);
  const devMode = useAppStore((s) => s.devMode);
  const [code, setCode] = useState("");
  const [studentName, setStudentName] = useState("");
  const [studentId, setStudentId] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [canRecover, setCanRecover] = useState(false);
  const [loading, setLoading] = useState(false);

  useEffect(() => {
    let mounted = true;
    void invoke<unknown>("session_get_recovery").then((session) => {
      if (mounted) setCanRecover(Boolean(session));
    }).catch(console.error);
    return () => { mounted = false; };
  }, []);

  // Listen for deep link events
  useEffect(() => {
    const unlisten = listen<string>("deep-link", (event) => {
      const examCode = event.payload;
      if (examCode && examCode.length > 0) {
        setCode(examCode);
        setError(null);
      }
    });

    void invoke<string | null>("startup_exam_code").then((examCode) => {
      if (examCode) setCode((current) => current || examCode);
    }).catch(console.error);

    return () => {
      unlisten.then((fn) => fn());
    };
  }, []);

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    setLoading(true);
    try {
      const info = await invoke<SessionInfo>("session_join", {
        examCode: code.trim(),
        studentName: studentName.trim(),
        studentId: studentId.trim(),
      });
      // Store partial session info, navigate to consent
      setSession({
        sessionId: info.session_id,
        examTitle: info.exam_title,
        studentName: info.student_name || studentName.trim(),
        studentId: studentId.trim(),
        state: "JOINED",
        endsAt: info.ends_at_ms,
        startedAt: null,
      });
      navigate("/consent");
    } catch (err) {
      let errObj: { code?: string; message?: string } = {};
      if (typeof err === "string") {
        try {
          errObj = JSON.parse(err);
        } catch {
          errObj = { message: err };
        }
      } else if (err && typeof err === "object") {
        errObj = err as { code?: string; message?: string };
      }
      const code_key = errObj.code ?? "NETWORK";
      const msg =
        vi.join.errors[code_key as keyof typeof vi.join.errors] ??
        errObj?.message ??
        String(err);
      setError(msg);
    } finally {
      setLoading(false);
    }
  };

  return (
    <div className="flex-1 flex items-center justify-center p-8">
      <div className="w-full max-w-md space-y-6">
        <h1 className="text-2xl font-bold text-center">{vi.join.title}</h1>
        <form onSubmit={handleSubmit} className="space-y-4">
          <div>
            <label className="block text-sm font-medium mb-1">{vi.join.code}</label>
            <input
              type="text"
              value={code}
              onChange={(e) => setCode(e.target.value)}
              placeholder={vi.join.codePlaceholder}
              maxLength={64}
              required
              className="w-full px-3 py-2 border rounded-lg dark:bg-gray-800 dark:border-gray-700 focus:ring-2 focus:ring-blue-500 focus:border-transparent"
            />
          </div>
          <div>
            <label className="block text-sm font-medium mb-1">{vi.join.studentName}</label>
            <input
              type="text"
              value={studentName}
              onChange={(e) => setStudentName(e.target.value)}
              placeholder={vi.join.studentNamePlaceholder}
              maxLength={64}
              required
              className="w-full px-4 py-2 border rounded-lg"
            />
          </div>
          <div>
            <label className="block text-sm font-medium mb-1">{vi.join.studentId}</label>
            <input
              type="text"
              value={studentId}
              onChange={(e) => setStudentId(e.target.value)}
              placeholder={vi.join.studentIdPlaceholder}
              maxLength={64}
              required
              className="w-full px-3 py-2 border rounded-lg dark:bg-gray-800 dark:border-gray-700 focus:ring-2 focus:ring-blue-500 focus:border-transparent"
            />
          </div>
          {error && (
            <div className="p-3 bg-red-50 dark:bg-red-900/30 text-red-700 dark:text-red-300 rounded-lg text-sm">
              {error}
            </div>
          )}
          <button
            type="submit"
            disabled={loading}
            className="w-full py-2 px-4 bg-blue-600 text-white rounded-lg hover:bg-blue-700 disabled:opacity-50 disabled:cursor-not-allowed font-medium"
          >
            {loading ? "..." : vi.join.submit}
          </button>
        </form>
        {canRecover && (
          <button
            type="button"
            disabled={loading}
            onClick={() => navigate("/recovery")}
            className="w-full text-center text-sm text-blue-600 underline disabled:opacity-50"
          >
            Xem phiên thi trước
          </button>
        )}
        <div className="text-center text-xs text-gray-400">
          {vi.app.version} {appVersion}
        </div>
        {devMode && (
          <div className="text-center text-xs font-bold text-orange-500 bg-orange-50 dark:bg-orange-900/20 px-2 py-1 rounded">
            ⚠ {vi.app.devMode}
          </div>
        )}
      </div>
    </div>
  );
}

export default Join;
