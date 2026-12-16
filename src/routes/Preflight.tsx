import { useEffect, useState } from "react";
import { useNavigate } from "react-router-dom";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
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
  server_reachable: "Kết nối máy chủ",
  webview2_runtime: "Microsoft Edge WebView2",
  microphone_present: vi.preflight.checks.microphone_present,
  webcam_permission: "Quyền truy cập webcam",
  os_version: vi.preflight.checks.os_supported,
  single_monitor: vi.preflight.checks.single_display,
  not_vm: vi.preflight.checks.vm,
  not_remote_desktop: vi.preflight.checks.remote_session,
  blocked_processes: "Ứng dụng bị cấm",
  clock_integrity: vi.preflight.checks.clock_sync,
};

function Preflight() {
  const navigate = useNavigate();
  const [report, setReport] = useState<PreflightReport | null>(null);
  const [loading, setLoading] = useState(true);

  const [cancelling, setCancelling] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const runChecks = async () => {
    setLoading(true);
    setError(null);
    setReport(null);
    try {
      const result = await invoke<PreflightReport>("preflight_run");
      setReport(result);
    } catch (err) {
      const errStr = String(err);
      if (errStr.includes("WEBCAM_CONSENT_REQUIRED")) {
        navigate("/consent", { replace: true });
        return;
      }
      // Parse error để hiển thị tiếng Việt
      if (errStr.includes("INVALID_STATE")) {
        setError("Lỗi trạng thái phiên. Vui lòng thử lại hoặc tạo phiên mới.");
      } else if (errStr.includes("No active session")) {
        setError("Không có phiên thi nào đang hoạt động. Vui lòng tham gia lại.");
      } else {
        setError(errStr);
      }
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    const revoked = listen("webcam-access-revoked", () => {
      navigate("/consent", { replace: true, state: { accessRequired: true } });
    });
    const subscription = listen<Pick<CheckResult, "id" | "message">>("preflight-check-failed", ({ payload }) => {
      setReport((current) => current && ({
        all_passed: false,
        checks: current.checks.map((check) => check.id === payload.id
          ? { ...check, passed: false, message: payload.message }
          : check),
      }));
    });
    void runChecks();
    return () => {
      void revoked.then((unlisten) => unlisten());
      void subscription.then((unlisten) => unlisten());
    };
  }, []);

  const handleCancel = async () => {
    if (!confirm("Bạn có chắc muốn hủy phiên thi này? Bạn sẽ phải tham gia lại.")) {
      return;
    }
    setCancelling(true);
    try {
      await invoke("session_cancel");
      navigate("/");
    } catch (err) {
      console.error("session_cancel error:", err);
      setError("Không thể hủy phiên: " + String(err));
      setCancelling(false);
    }
  };

  return (
    <div className="flex-1 overflow-y-auto p-4">
      <div className="mx-auto w-full max-w-lg space-y-4">
        <h1 className="text-2xl font-bold text-center">{vi.preflight.title}</h1>

        {loading && (
          <div className="text-center text-gray-500">
            <div className="animate-spin inline-block w-6 h-6 border-2 border-blue-500 border-t-transparent rounded-full mb-2" />
            <p>{vi.preflight.status.checking}</p>
          </div>
        )}

        {error && (
          <div className="space-y-3">
            <div className="p-3 bg-red-50 dark:bg-red-900/30 text-red-700 rounded-lg text-sm">
              <p className="font-medium mb-1">❌ Lỗi kiểm tra hệ thống</p>
              <p>{error}</p>
            </div>
            <div className="text-xs text-gray-500 text-center space-y-2">
              <p>Vui lòng thử lại hoặc liên hệ giám thị nếu vấn đề vẫn tiếp diễn.</p>
              <p>Hoặc bạn có thể <button
                onClick={handleCancel}
                disabled={cancelling}
                className="text-blue-600 hover:underline font-medium"
              >
                hủy phiên này
              </button> và tham gia lại.</p>
            </div>
          </div>
        )}

        {report && (
          <div className="space-y-2">
            {report.checks.map((check) => (
              <div
                key={check.id}
                className={`flex items-center justify-between gap-3 px-3 py-2 rounded-lg ${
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
                    className={`shrink-0 text-xs font-bold ${
                      check.passed ? "text-green-600" : "text-red-600"
                    }`}
                  >
                    {check.passed ? vi.preflight.status.pass : vi.preflight.status.fail}
                  </span>
                </div>
              </div>
            ))}

            {report.all_passed && (
              <div className="mt-4 p-3 bg-blue-50 dark:bg-blue-900/20 rounded-lg">
                <p className="text-sm text-blue-700 dark:text-blue-300 text-center">
                  Hệ thống đã sẵn sàng. Vui lòng chờ giáo viên bắt đầu phiên thi.
                </p>
              </div>
            )}

            {!report.all_passed && (
              <div className="mt-4 p-3 bg-amber-50 dark:bg-amber-900/20 rounded-lg">
                <p className="text-sm text-amber-700 dark:text-amber-300 text-center">
                  ⚠️ Một số kiểm tra chưa đạt yêu cầu. Vui lòng khắc phục và kiểm tra lại.
                </p>
              </div>
            )}
          </div>
        )}

        <div className="flex gap-3">
          {!cancelling && (
            <button
              onClick={handleCancel}
              className="flex-1 py-2 px-4 border border-gray-300 dark:border-gray-600 rounded-lg hover:bg-gray-50 dark:hover:bg-gray-800 disabled:opacity-50"
            >
              Rời phòng thi
            </button>
          )}
          <button
            onClick={runChecks}
            disabled={loading || cancelling}
            className="flex-1 py-2 px-4 border border-gray-300 dark:border-gray-600 rounded-lg hover:bg-gray-50 dark:hover:bg-gray-800 disabled:opacity-50"
          >
            {loading ? "..." : vi.preflight.recheck}
          </button>

        </div>
      </div>
    </div>
  );
}

export default Preflight;
