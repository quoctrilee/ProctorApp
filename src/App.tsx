import { useEffect } from "react";
import { listen } from "@tauri-apps/api/event";
import { Routes, Route, useLocation, useNavigate } from "react-router-dom";
import { useAppStore } from "./store";
import Join from "./routes/Join";
import Consent from "./routes/Consent";
import Preflight from "./routes/Preflight";
import Running from "./routes/Running";
import Summary from "./routes/Summary";
import Recovery from "./routes/Recovery";
import Hud from "./routes/Hud";
import WebcamPreview from "./routes/WebcamPreview";

function App() {
  const location = useLocation();
  const notices = useAppStore((state) => state.notices);
  const removeNotice = useAppStore((state) => state.removeNotice);
  const inWaitingRoom = ["/consent", "/preflight"].includes(location.pathname);
  const navigate = useNavigate();
  useEffect(() => {
    if (!inWaitingRoom) return;
    const subscription = listen("webcam-policy-changed", () => {
      navigate("/consent", { replace: true });
    });
    return () => { void subscription.then((unlisten) => unlisten()); };
  }, [inWaitingRoom, navigate]);
  return (
    <>
    {inWaitingRoom && notices.length > 0 && (
      <aside aria-label="Thông báo của giáo viên" className="fixed right-4 top-4 z-10 max-w-sm space-y-2">
        {notices.slice(-3).map((notice) => (
          <div key={notice.id} role="status" className="flex gap-3 rounded-md border bg-white p-3 text-sm shadow dark:bg-slate-900">
            <span>{notice.text}</span>
            <button className="self-start" aria-label="Đóng thông báo" onClick={() => removeNotice(notice.id)}>×</button>
          </div>
        ))}
      </aside>
    )}
    <Routes>
      <Route path="/" element={<Join />} />
      <Route path="/consent" element={<Consent key={location.key} />} />
      <Route path="/preflight" element={<Preflight />} />
      <Route path="/running" element={<Running />} />
      <Route path="/summary" element={<Summary />} />
      <Route path="/recovery" element={<Recovery />} />
      <Route path="/hud" element={<Hud />} />
      <Route path="/webcam-preview" element={<WebcamPreview />} />
    </Routes>
    </>
  );
}

export default App;
