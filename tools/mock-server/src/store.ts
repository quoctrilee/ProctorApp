import { randomUUID, randomBytes } from "crypto";
import type { EventDto } from "./schemas.js";

export interface ExamInfo {
  title: string;
  url: string;
  starts_at: number | null;
  ends_at: number | null;
}

export interface SessionRecord {
  session_id: string;
  code: string;
  token: string;
  ws_url: string;
  chain_seed: string;
  student_name: string;
  student_id: string;
  machine_id: string;
  dev_mode: boolean;
  exam: ExamInfo;
  policy: Record<string, unknown>;
  state: "active" | "finished";
  last_seq_received: number;
  events: (EventDto & { hash_mismatch?: boolean })[];
  heartbeat_interval_ms: number;
  created_at: number;
  ended_at?: number;
  finish_reason?: string;
}

/** Seed data: pre-defined session codes */
const DEFAULT_POLICY: Record<string, unknown> = {
  version: 1,
  enforcement: {
    kiosk: true,
    exclude_from_capture: true,
    block_shortcuts: true,
    blocked_shortcuts: "default",
    force_foreground: true,
    block_clipboard_in_exam: true,
    clipboard_action: "clear",
    block_context_menu: true,
    block_devtools: true,
    block_print: true,
    block_downloads: true,
    block_file_drop: true,
    new_window: "same_view_if_allowed",
    allow_student_finish: true,
    emergency_exit_code_sha256: null,
  },
  navigation: {
    allowed_origins: ["http://127.0.0.1:8787"],
    start_url_always_allowed: true,
    log_full_url: false,
  },
  webview: { allowed_permissions: [], clear_data_on_end: true },
  monitoring: {
    heartbeat_interval_ms: 5000,
    process: { enabled: true, interval_ms: 2000, default_action: "report", rules: "default" },
    display: { enabled: true },
    devices: { usb: true, virtual_devices: "default" },
    clipboard: { enabled: true, log_text_hash: true },
    focus: { enabled: true, log_window_titles: true },
    vm: { enabled: true },
    remote_session: true,
    time_integrity: true,
    input_anomaly: { enabled: true, window_keys: 20, max_avg_interval_ms: 10 },
  },
  preflight: {
    require_single_display: false,
    refuse_on_blacklisted_process: true,
    refuse_on_vm: false,
    refuse_on_remote_session: true,
    check_camera: false,
    check_microphone: false,
  },
};

type SeedCode = "DEMO-1234" | "STRICT-0001" | "SHORT-0001" | "SURVEY-0001";

const SEED_CONFIGS: Record<SeedCode, { exam: Partial<ExamInfo>; policy?: Record<string, unknown> }> = {
  "DEMO-1234": {
    exam: {
      title: "Giữa kỳ CTDL",
      url: "http://127.0.0.1:8787/demo-exam",
      starts_at: null,
      ends_at: null,
    },
  },
  "STRICT-0001": {
    exam: {
      title: "Kiểm tra STRICT",
      url: "http://127.0.0.1:8787/demo-exam",
      starts_at: null,
      ends_at: null,
    },
    policy: {
      ...DEFAULT_POLICY,
      preflight: {
        ...(DEFAULT_POLICY.preflight as Record<string, unknown>),
        require_single_display: true,
        refuse_on_vm: true,
      },
      enforcement: {
        ...(DEFAULT_POLICY.enforcement as Record<string, unknown>),
        new_window: "block",
      },
    },
  },
  "SHORT-0001": {
    exam: {
      title: "Kiểm tra ngắn (3 phút)",
      url: "http://127.0.0.1:8787/demo-exam",
      starts_at: null,
      ends_at: Date.now() + 3 * 60 * 1000,
    },
  },
  "SURVEY-0001": {
    exam: {
      title: "Khảo sát Trải nghiệm Người dùng (UI/UX) – Sàn TMĐT Nông Sản SmartFarm",
      url: "https://docs.google.com/forms/d/e/1FAIpQLSeedfQ_dl8qX8Edlyoh_UizVb6vIy9jCpAJzMInuUV4mPxaEg/viewform",
      starts_at: null,
      ends_at: null,
    },
    policy: {
      ...DEFAULT_POLICY,
      navigation: {
        ...(DEFAULT_POLICY.navigation as Record<string, unknown>),
        // Allow Google Form + Google login flow
        allowed_origins: [
          "https://docs.google.com",
          "https://accounts.google.com",
          "https://accounts.google.com.vn",
          "https://www.google.com",
          "https://ssl.gstatic.com",
          "https://apis.google.com",
        ],
      },
    },
  },
};

/** In-memory session store */
export class SessionStore {
  private sessions = new Map<string, SessionRecord>();
  /** Map from student_id -> session_id for active sessions */
  private studentIndex = new Map<string, string>();
  /** Map from code -> session_id (for idempotent join by same machine_id) */
  private codeIndex = new Map<string, string>();

  join(params: {
    code: string;
    student_name: string;
    student_id: string;
    machine_id: string;
    dev_mode: boolean;
    base_url: string;
  }): SessionRecord {
    const { code, student_name, student_id, machine_id, dev_mode, base_url } = params;

    const existingStudentId = this.studentIndex.get(student_id);
    if (existingStudentId) {
      const existing = this.sessions.get(existingStudentId);
      if (
        existing &&
        existing.code === code &&
        existing.state === "active" &&
        existing.machine_id !== machine_id
      ) {
        throw new Error("ACTIVE_ON_OTHER_DEVICE");
      }
    }

    // Idempotent: same code + machine_id -> return existing session with new token
    const existingId = this.codeIndex.get(`${code}:${machine_id}`);
    if (existingId) {
      const existing = this.sessions.get(existingId);
      if (existing && existing.state === "active") {
        existing.token = randomBytes(32).toString("hex");
        return existing;
      }
    }

    const seedKey = code as SeedCode;
    if (!(seedKey in SEED_CONFIGS)) {
      throw new Error("INVALID_CODE");
    }

    const cfg = SEED_CONFIGS[seedKey];
    const session_id = randomUUID();
    const token = randomBytes(32).toString("hex");
    const chain_seed = randomBytes(32).toString("hex");

    const session: SessionRecord = {
      session_id,
      code,
      token,
      ws_url: `${base_url.replace("http", "ws")}/ws/v1`,
      chain_seed,
      student_name,
      student_id,
      machine_id,
      dev_mode,
      exam: {
        title: cfg.exam.title ?? "Kỳ thi",
        url: cfg.exam.url ?? base_url + "/demo-exam",
        starts_at: cfg.exam.starts_at ?? null,
        ends_at: cfg.exam.ends_at ?? null,
      },
      policy: cfg.policy ?? DEFAULT_POLICY,
      state: "active",
      last_seq_received: 0,
      events: [],
      heartbeat_interval_ms: 5000,
      created_at: Date.now(),
    };

    this.sessions.set(session_id, session);
    this.studentIndex.set(student_id, session_id);
    this.codeIndex.set(`${code}:${machine_id}`, session_id);
    return session;
  }

  getById(id: string): SessionRecord | undefined {
    return this.sessions.get(id);
  }

  getByToken(token: string): SessionRecord | undefined {
    for (const s of this.sessions.values()) {
      if (s.token === token) return s;
    }
    return undefined;
  }

  all(): SessionRecord[] {
    return [...this.sessions.values()];
  }

  finish(id: string, reason: string): void {
    const s = this.sessions.get(id);
    if (s) {
      s.state = "finished";
      s.ended_at = Date.now();
      s.finish_reason = reason;
    }
  }
}

export const store = new SessionStore();
