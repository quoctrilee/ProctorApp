import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useLocation, useNavigate } from "react-router-dom";
import { useAppStore } from "@/store";
import vi from "@/i18n/vi";

function Consent() {
  const navigate = useNavigate();
  const resetSession = useAppStore((s) => s.resetSession);
  const [action, setAction] = useState<"accept" | "decline" | null>(null);
  const location = useLocation();
  const [accessRequired, setAccessRequired] = useState(location.state?.accessRequired === true);
  const [error, setError] = useState("");
  const session = useAppStore((s) => s.session);

  type Devices = Record<'webcam' | 'microphone' | 'usb' | 'display' | 'processes' | 'keyboard' | 'clipboard' | 'clock' | 'vm' | 'capture', boolean>;
  const [devices, setDevices] = useState<Devices | null>(null);
  const { webcam, microphone } = devices ?? {};
  useEffect(() => {
    void invoke<Devices>("webcam_policy").then(setDevices).catch(() => {
      setError("Không đọc được yêu cầu giám sát của phiên.");
    });
  }, []);

  const handleAccept = async () => {
    if (action || !session || !devices) return;
    setAction("accept");
    setAccessRequired(false);
    setError("");
    try {
      await invoke("webcam_accept", { sessionId: session.sessionId, enabled: webcam, microphone });
      navigate("/preflight");
    } catch (err) {
      if (String(err).includes("WEBCAM_ACCESS_REQUIRED")) {
        setAccessRequired(true);
      } else {
        setDevices(await invoke<Devices>("webcam_policy").catch(() => null));
        setError("Vui lòng kiểm tra lại yêu cầu giám sát trước khi tiếp tục.");
      }
      setAction(null);
    }
  };

  const openCameraSettings = async () => {
    if (!session) return;
    try {
      await invoke("webcam_open_settings", { sessionId: session.sessionId });
    } catch {
      setError("Hãy mở Cài đặt Windows, tìm Quyền riêng tư của camera và bật quyền truy cập.");
    }
  };

  const handleDecline = async () => {
    setAction("decline");
    setError("");
    try {
      await invoke("session_cancel");
      resetSession();
      navigate("/");
    } catch {
      setError("Không thể rời phiên thi. Vui lòng thử lại.");
      setAction(null);
    }
  };

  return (
    <div className="min-h-0 flex-1 overflow-y-auto p-4">
      <div className="mx-auto w-full max-w-2xl space-y-3">
        <h1 className="text-2xl font-bold text-center">{vi.consent.title}</h1>

        {session && (
          <div className="flex flex-wrap items-baseline justify-between gap-x-4 px-3 py-2 bg-blue-50 dark:bg-blue-900/20 rounded-lg">
            <p className="font-medium">{vi.consent.examInfo}: {session.examTitle}</p>
            <p className="text-sm text-gray-600 dark:text-gray-400">{session.studentName}</p>
          </div>
        )}

        <div className="space-y-1">
          <p className="font-medium">{vi.consent.whatWeCollect}:</p>
          <ul className="list-disc list-inside space-y-1 text-sm text-gray-700 dark:text-gray-300">
            {devices?.keyboard && <li>Khóa phím tắt hệ thống</li>}
            {devices?.clipboard && <li>Xóa và giám sát thay đổi bộ nhớ tạm, chặn sao chép và dán</li>}
            {devices?.processes && <li>Kiểm tra tiến trình bị cấm</li>}
            {devices?.display && <li>Kiểm tra số màn hình đang kết nối</li>}
            {devices?.usb && <li>Ghi nhận kết nối USB</li>}
            {devices?.clock && <li>Kiểm tra và ghi nhận thay đổi giờ hệ thống</li>}
            {devices?.vm && <li>Kiểm tra máy ảo</li>}
            {devices?.capture && <li>Hạn chế chụp cửa sổ thi</li>}
            {vi.consent.items.map((item, i) => (
              <li key={i}>{item}</li>
            ))}
          </ul>
        </div>

        {devices && (
          <section className="rounded-lg border border-blue-200 px-3 py-2 text-sm dark:border-blue-800">
            {webcam && <h2 className="mb-1 font-semibold">Webcam trong phiên thi</h2>}
            <p>{webcam ? vi.consent.webcamOn : vi.consent.webcamOff}</p>
            <h2 className="mt-2 font-semibold">Microphone</h2>
            <p>{microphone ? vi.consent.microphoneOn : vi.consent.microphoneOff}</p>
            {webcam && accessRequired && (
              <div role="alert" className="mt-2 text-red-700 dark:text-red-300">
                <p>{vi.consent.webcamDenied}</p>
                <button onClick={openCameraSettings} disabled={action !== null}
                  className="font-medium text-blue-700 underline dark:text-blue-300">
                  {vi.consent.webcamSettings}
                </button>
              </div>
            )}
          </section>
        )}

        <p className="text-sm text-amber-800 dark:text-amber-400 bg-amber-50 dark:bg-amber-900/20 p-2 rounded">
          {vi.consent.limitations}
        </p>

        {error && <p role="alert" className="text-sm text-red-600">{error}</p>}
        <div className="flex gap-3">
          <button
            onClick={handleDecline}
            disabled={action !== null}
            className="min-w-32 py-2 px-4 border border-gray-300 dark:border-gray-600 rounded-lg hover:bg-gray-50 dark:hover:bg-gray-800"
          >
            Quay lại
          </button>
          <button
            onClick={handleAccept}
            disabled={action !== null || !session || !devices}
            className="flex-1 py-2 px-4 bg-blue-600 text-white rounded-lg hover:bg-blue-700 font-medium disabled:opacity-60"
          >
            {action === "accept" && webcam ? vi.consent.webcamPending
              : microphone ? (webcam ? "Đồng ý cho phép webcam và micro" : "Đồng ý cho phép micro")
              : webcam ? vi.consent.webcamAgree : vi.consent.agree}
          </button>
        </div>
      </div>
    </div>
  );
}

export default Consent;
