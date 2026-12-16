import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

type Reading =
  | { state: "starting" | "unavailable" }
  | { state: "live"; dbfs: number; probability: number; speech: boolean };

export default function AudioMeter() {
  const [reading, setReading] = useState<Reading | null>(null);

  useEffect(() => {
    let active = true;
    let timer = 0;
    async function refresh() {
      if (!active || document.hidden) return;
      let next: Reading | null;
      try {
        next = await invoke<Reading | null>("audio_status");
      } catch {
        next = { state: "unavailable" };
      }
      if (!active) return;
      setReading(next);
      // A null reading means this exam does not monitor audio.
      if (next) timer = window.setTimeout(refresh, next.state === "live" ? 100 : 500);
    }
    const onVisibility = () => {
      window.clearTimeout(timer);
      if (!document.hidden) void refresh();
    };
    document.addEventListener("visibilitychange", onVisibility);
    void refresh();
    return () => {
      active = false;
      window.clearTimeout(timer);
      document.removeEventListener("visibilitychange", onVisibility);
    };
  }, []);

  if (!reading) return null;
  const live = reading.state === "live" ? reading : null;
  const status = reading.state === "starting" ? "Đang mở micro…"
    : !live ? "Mất tín hiệu" : live.speech ? "Có tiếng nói" : "Đang nghe";
  const color = !live ? "text-amber-300" : live.speech ? "text-sky-300" : "text-emerald-300";
  const level = live ? Math.max(0, (live.dbfs + 60) / 60) : 0;
  const volume = live ? (live.dbfs <= -90 ? "≤ −90" : live.dbfs) + " dBFS" : "—";
  const bar = (
    <div role="meter" aria-label="Mức âm thanh micro" aria-valuemin={-60} aria-valuemax={0}
      aria-valuenow={Math.max(-60, live?.dbfs ?? -60)} aria-valuetext={live ? volume : status}
      className="h-2 overflow-hidden rounded-sm bg-slate-700"
      style={{ maskImage: "repeating-linear-gradient(90deg, black 0 5px, transparent 5px 7px)" }}>
      <div className="h-full origin-left transition-transform duration-100 ease-out"
        style={{ transform: `scaleX(${level})`, backgroundColor: live?.speech ? "#7dd3fc" : "#6ee7b7" }} />
    </div>
  );

  return (
    <section aria-label="Giám sát âm thanh" className="mb-3 space-y-2 border-b border-slate-700 pb-3 text-xs tabular-nums">
      <header className="flex items-center justify-between gap-1">
        <h2 className="text-sm font-semibold">Micro</h2>
        <span className={`flex items-center gap-1.5 ${color}`}>
          <span className="size-2 rounded-full bg-current" />{status}
        </span>
      </header>
      {bar}
      <div className="flex justify-between gap-1 text-slate-300">
        <span title="Mức âm thanh so với mức tối đa của tín hiệu số">{volume}</span>
        <span title="Xác suất có tiếng nói do Silero VAD ước tính">
          Tiếng nói {live ? `${Math.round(live.probability * 100)}%` : "—"}
        </span>
      </div>
    </section>
  );
}
