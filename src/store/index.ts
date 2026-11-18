import { create } from "zustand";
import { listen } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";

export interface SessionInfo {
  sessionId: string;
  examTitle: string;
  studentName: string;
  studentId: string;
  state: "IDLE" | "JOINED" | "READY" | "IN_PROGRESS" | "FINISHING" | "FINISHED";
  endsAt: number | null;
  startedAt: number | null;
}

export interface SyncStatus {
  connection: "offline" | "connecting" | "online" | "http_fallback";
  pending: number;
  lastAckAt: number | null;
  lastError: string | null;
}

export interface EventSummary {
  seq: number;
  type: string;
  severity: "info" | "warning" | "critical";
  ts: number;
}

export interface HudNotice {
  id: string;
  level: "info" | "warning" | "critical";
  text: string;
  sticky?: boolean;
}

interface AppState {
  appVersion: string;
  devMode: boolean;
  serverBaseUrl: string;
  session: SessionInfo | null;
  setSession: (session: SessionInfo | null) => void;
  syncStatus: SyncStatus;
  setSyncStatus: (status: SyncStatus) => void;
  recentEvents: EventSummary[];
  addEvent: (event: EventSummary) => void;
  notices: HudNotice[];
  addNotice: (notice: HudNotice) => void;
  removeNotice: (id: string) => void;
  warningCount: number;
  criticalCount: number;
  setAppInfo: (info: { appVersion: string; devMode: boolean; serverBaseUrl: string }) => void;
}

export const useAppStore = create<AppState>((set) => ({
  appVersion: "0.1.0",
  devMode: true,
  serverBaseUrl: "http://127.0.0.1:8787",
  session: null,
  setSession: (session) => set({ session }),
  syncStatus: { connection: "offline", pending: 0, lastAckAt: null, lastError: null },
  setSyncStatus: (syncStatus) => set({ syncStatus }),
  recentEvents: [],
  addEvent: (event) =>
    set((state) => ({
      recentEvents: [...state.recentEvents.slice(-99), event],
      warningCount: state.warningCount + (event.severity === "warning" ? 1 : 0),
      criticalCount: state.criticalCount + (event.severity === "critical" ? 1 : 0),
    })),
  notices: [],
  addNotice: (notice) =>
    set((state) => ({ notices: [...state.notices.filter((n) => n.id !== notice.id), notice] })),
  removeNotice: (id) =>
    set((state) => ({ notices: state.notices.filter((n) => n.id !== id) })),
  warningCount: 0,
  criticalCount: 0,
  setAppInfo: (info) =>
    set({ appVersion: info.appVersion, devMode: info.devMode, serverBaseUrl: info.serverBaseUrl }),
}));

/** Initialize store: load app info and wire Tauri event listeners */
export async function initStore(): Promise<() => void> {
  // Load app info from backend
  try {
    const info = await invoke<{ app_version: string; dev_mode: boolean; server_base_url: string }>(
      "app_get_info"
    );
    useAppStore.getState().setAppInfo({
      appVersion: info.app_version,
      devMode: info.dev_mode,
      serverBaseUrl: info.server_base_url,
    });
  } catch {
    // ignore — use defaults
  }

  const unlisteners: Array<() => void> = [];

  // Listen to session state changes
  try {
    const u = await listen<{ state: string }>("session-state", (ev) => {
      const state = ev.payload.state as SessionInfo["state"];
      const session = useAppStore.getState().session;
      if (session) {
        useAppStore.getState().setSession({ ...session, state });
      }
    });
    unlisteners.push(u);
  } catch { /* ignore */ }

  // Listen to sync status updates
  try {
    const u = await listen<{
      connection: string;
      pending: number;
      last_ack_at: number | null;
      last_error: string | null;
    }>("sync-status", (ev) => {
      const p = ev.payload;
      useAppStore.getState().setSyncStatus({
        connection: p.connection as SyncStatus["connection"],
        pending: p.pending,
        lastAckAt: p.last_ack_at,
        lastError: p.last_error,
      });
    });
    unlisteners.push(u);
  } catch { /* ignore */ }

  // Listen to event-recorded (event pipeline output)
  try {
    const u = await listen<{
      seq: number;
      event_type: string;
      severity: string;
      ts: number;
    }>("event-recorded", (ev) => {
      const p = ev.payload;
      useAppStore.getState().addEvent({
        seq: p.seq,
        type: p.event_type,
        severity: p.severity as EventSummary["severity"],
        ts: p.ts,
      });
    });
    unlisteners.push(u);
  } catch { /* ignore */ }

  // Listen to HUD notices
  try {
    const u = await listen<{ text: string; level: string; sticky?: boolean }>("hud-notice", (ev) => {
      const p = ev.payload;
      useAppStore.getState().addNotice({
        id: String(Date.now()),
        text: p.text,
        level: p.level as HudNotice["level"],
        sticky: p.sticky,
      });
    });
    unlisteners.push(u);
  } catch { /* ignore */ }

  return () => unlisteners.forEach((u) => u());
}
