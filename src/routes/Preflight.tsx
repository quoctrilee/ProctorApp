import { useEffect, useRef, useState } from "react";
import { useNavigate } from "react-router-dom";
import { invoke } from "@tauri-apps/api/core";
import vi from "@/i18n/vi";

interface CheckResult {
  id: string;
  passed: boolean;
  message: string | null;
}

interface PreflightReport {
  checks: CheckResult[];
  all_passed: boolean;
}

const checkLabels: Record<string, string> = {
  os_version: vi.preflight.checks.os_supported,
  single_monitor: vi.preflight.checks.single_display,
  not_vm: vi.preflight.checks.vm,
  not_remote_desktop: vi.preflight.checks.remote_session,
  clock_integrity: vi.preflight.checks.clock_sync,
};

function Preflight() {
  const navigate = useNavigate();
  const [report, setReport] = useState<PreflightReport | null>(null);
  const [loading, setLoading] = useState(true);
  const [starting, setStarting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const startingRef = useRef(false);
  const autoStartTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  const startExamOnce = async () => {
    if (startingRef.current) return;
    startingRef.current = true;
    setStarting(true);
    if (autoStartTimerRef.current) {
      clearTimeout(autoStartTimerRef.current);
      autoStartTimerRef.current = null;
    }
    try {
      await invoke("session_start");
      navigate("/running");
    } catch (e) {
      console.error("session_start error:", e);
      setError(String(e));
      startingRef.current = false;
      setStarting(false);
    }
  };

  const runChecks = async () => {
    if (autoStartTimerRef.current) {
      clearTimeout(autoStartTimerRef.current);
      autoStartTimerRef.current = null;
    }
    setLoading(true);
    setError(null);
    setReport(null);
    try {
      const result = await invoke<PreflightReport>("preflight_run");
      setReport(result);
      if (result.all_passed) {
        autoStartTimerRef.current = setTimeout(() => {
          void startExamOnce();
        }, 1500);
      }
    } catch (err) {
      setError(String(err));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void runChecks();
    return () => {
      if (autoStartTimerRef.current) {
        clearTimeout(autoStartTimerRef.current);
      }
    };
  }, []);

  const handleStart = () => {
    void startExamOnce();
  };

  return (
    <div className="flex-1 flex items-center justify-center p-8">
      <div className="w-full max-w-md space-y-6">
        <h1 className="text-2xl font-bold text-center">{vi.preflight.title}</h1>

        {loading && (
          <div className="text-center text-gray-500">
            <div className="animate-spin inline-block w-6 h-6 border-2 border-blue-500 border-t-transparent rounded-full mb-2" />
            <p>{vi.preflight.status.checking}</p>
          </div>
        )}

        {error && (
          <div className="p-3 bg-red-50 dark:bg-red-900/30 text-red-700 rounded-lg text-sm">{error}</div>
        )}

        {report && (
          <div className="space-y-2">
            {report.checks.map((check) => (
              <div
                key={check.id}
                className={`flex items-center justify-between p-3 rounded-lg ${
                  check.passed
                    ? "bg-green-50 dark:bg-green-900/20"
                    : "bg-red-50 dark:bg-red-900/20"
                }`}
              >
                <span className="text-sm font-medium">
                  {checkLabels[check.id] ?? check.id}
                </span>
                <div className="flex items-center gap-2">
                  {check.message && (
                    <span className="text-xs text-gray-500">{check.message}</span>
                  )}
                  <span
                    className={`text-xs font-bold ${
                      check.passed ? "text-green-600" : "text-red-600"
                    }`}
                  >
                    {check.passed ? vi.preflight.status.pass : vi.preflight.status.fail}
                  </span>
                </div>
              </div>
            ))}
          </div>
        )}

        <div className="flex gap-3">
          <button
            onClick={runChecks}
            disabled={loading || starting}
            className="flex-1 py-2 px-4 border border-gray-300 dark:border-gray-600 rounded-lg hover:bg-gray-50 dark:hover:bg-gray-800 disabled:opacity-50"
          >
            {vi.preflight.recheck}
          </button>
          {report?.all_passed && (
            <button
              onClick={handleStart}
              disabled={starting}
              className="flex-1 py-2 px-4 bg-green-600 text-white rounded-lg hover:bg-green-700 disabled:opacity-50 font-medium"
            >
              {starting ? "..." : vi.preflight.start}
            </button>
          )}
        </div>
      </div>
    </div>
  );
}

export default Preflight;
