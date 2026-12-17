import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import AudioMeter from "./AudioMeter";

type Point = [number, number];
type Detection = { rect: [number, number, number, number]; score: number };
interface FrameResult {
  frame_id: number;
  width: number;
  height: number;
  face_count: number;
  faces: (Detection & { kpts: Point[] })[];
  yaw: number | null;
  pitch: number | null;
  objects_scanned: boolean;
  objects: (Detection & { class_id: number; name: string })[];
}
type Packet = { jpeg: string; result: FrameResult; head: Pick<FrameResult, "yaw" | "pitch"> & { hint: string | null } };
const labels: Record<number, string> = { 0: "Người", 63: "Laptop", 67: "Điện thoại", 73: "Sách" };
const faceColor = "#50f5ce";
const objectColor = "#ffac48";

function draw(canvas: HTMLCanvasElement, image: HTMLImageElement, result: FrameResult) {
  const ctx = canvas.getContext("2d");
  const { width, height } = canvas.getBoundingClientRect();
  if (!ctx || !width || !height) return;
  const dpr = window.devicePixelRatio || 1;
  canvas.width = Math.round(width * dpr);
  canvas.height = Math.round(height * dpr);
  ctx.scale(dpr, dpr);
  const scale = Math.min(width / result.width, height / result.height);
  const w = result.width * scale;
  const h = result.height * scale;
  // Use the same contained rectangle for pixels, normalized boxes and landmarks.
  ctx.translate((width - w) / 2, (height - h) / 2);
  ctx.drawImage(image, 0, 0, w, h);
  ctx.lineWidth = 1.8;
  ctx.font = '600 12px "Segoe UI", sans-serif';
  const box = (detection: Detection, color: string) => {
    const [x, y, right, bottom] = detection.rect;
    ctx.strokeStyle = color;
    ctx.strokeRect(x*w, y*h, (right-x)*w, (bottom-y)*h);
  };
  const landmarks = result.faces.flatMap((face) => face.kpts);
  for (const object of result.objects) {
    box(object, objectColor);
    const [x, y, , bottom] = object.rect;
    const label = `${labels[object.class_id] ?? object.name} ${Math.round(object.score * 100)}%`;
    const labelWidth = Math.min(w, ctx.measureText(label).width + 12);
    const left = Math.min(x*w, w-labelWidth);
    const possible = [y*h-20, y*h, bottom*h-20, bottom*h]
      .filter((top) => top >= 0 && top + 20 <= h);
    const top = possible.find((t) => !landmarks.some(([px,py]) =>
      px*w >= left-4 && px*w <= left+labelWidth+4 && py*h >= t-4 && py*h <= t+24
    )) ?? possible[0] ?? 0;
    ctx.fillStyle = "rgba(12,17,28,.91)";
    ctx.fillRect(left, top, labelWidth, 20);
    ctx.fillStyle = objectColor;
    ctx.fillText(label, left+6, top+14, labelWidth-12);
  }
  for (const face of result.faces) {
    box(face, faceColor);
    ctx.fillStyle = faceColor;
    ctx.strokeStyle = "#062a29";
    for (const [x,y] of face.kpts) {
      ctx.beginPath();
      ctx.arc(x*w, y*h, 3.1, 0, Math.PI * 2);
      ctx.stroke();
      ctx.fill();
    }
  }
}

function angle(value: number | null | undefined) {
  if (value == null) return "—";
  const rounded = Math.round(value);
  return `${rounded > 0 ? "+" : ""}${rounded}°`;
}

const messages: Record<string, string> = {
  camera: "Mất tín hiệu webcam. Đang kết nối lại…",
  inference: "Không thể phân tích khung hình.",
  runtime: "Không thể khởi tạo bộ nhận dạng.",
  stopped: "Đang chờ hình ảnh…",
  hidden: "Đã ẩn ô xem trước.",
};

export default function WebcamPreview() {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [result, setResult] = useState<FrameResult | null>(null);
  const [message, setMessage] = useState(messages.stopped);

  useEffect(() => {
    if (!canvas.current) return;
    const target = canvas.current;
    let active = true;
    let timer = 0;
    let lastFrame = performance.now();
    let current: { image: HTMLImageElement; result: FrameResult } | null = null;
    const resize = new ResizeObserver(() => {
      if (current) draw(target, current.image, current.result);
    });
    resize.observe(target);

    function clear(reason: string) {
      current = null;
      target.getContext("2d")?.reset();
      setResult(null);
      setMessage(messages[reason] ?? "Không nhận được hình ảnh webcam.");
    }

    // Only one IPC request or JPEG decode is in flight. The image never crosses the exam bridge.
    async function next() {
      let delay = 70;
      try {
        const packet = await invoke<Packet | null>("webcam_next");
        if (!active) return;
        if (packet) {
          const image = new Image();
          image.src = "data:image/jpeg;base64," + packet.jpeg;
          await image.decode();
          if (!active) return;
          current = { image, result: packet.result };
          draw(target, image, packet.result);
          lastFrame = performance.now();
          setResult({ ...packet.result, yaw: packet.head.yaw, pitch: packet.head.pitch });
        } else if (current && performance.now()-lastFrame > 3000) {
          clear("camera");
        }
      } catch (error) {
        if (!active) return;
        clear(String(error));
        delay = 400;
      }
      if (active) timer = window.setTimeout(next, delay);
    }
    const onVisibility = () => {
      if (document.hidden) clear("stopped");
    };
    document.addEventListener("visibilitychange", onVisibility);
    void next();
    return () => {
      active = false;
      document.removeEventListener("visibilitychange", onVisibility);
      window.clearTimeout(timer);
      resize.disconnect();
    };
  }, []);

  return (
    <aside className="fixed inset-0 flex flex-col overflow-y-auto bg-slate-900 p-3 text-slate-100 select-none">
      <div className="mt-auto shrink-0">
        <AudioMeter />
      </div>
      <section className="space-y-2 text-xs tabular-nums" aria-label="Webcam và kết quả phân tích">
        <header className="flex items-center justify-between">
          <h1 className="font-semibold text-sm">Webcam</h1>
          <span className="flex items-center gap-1.5 text-slate-300">
            <span className={`size-2 rounded-full ${result ? "bg-emerald-400" : "bg-amber-400"}`} />
            {result ? "Trực tiếp" : "Đang chờ"}
          </span>
        </header>
        <div className="grid grid-cols-[auto_1fr] items-center gap-x-2 gap-y-1.5">
          <span className="text-teal-300 font-semibold">Pose6</span>
          <span className="text-right">
            {result?.face_count ?? "—"} mặt · Yaw {angle(result?.yaw)} · Pitch {angle(result?.pitch)}
          </span>
          <span className="text-orange-300 font-semibold">Objects</span>
          <span className="text-right">
            {!result ? "—" : result.objects_scanned ? `${result.objects.length} vật thể` : "Chưa quét"}
          </span>
        </div>
        <div className="relative aspect-[4/3] max-h-[max(100px,calc(100vh_-_202px))] overflow-hidden rounded-lg bg-slate-950 ring-1 ring-white/15">
          <canvas ref={canvas} className="absolute inset-0 h-full w-full" aria-label="Khung hình webcam có đánh dấu mặt và vật thể" />
          {!result && <p role="status" className="absolute inset-0 grid place-items-center p-4 text-center text-slate-300">{message}</p>}
        </div>
      </section>
    </aside>
  );
}
