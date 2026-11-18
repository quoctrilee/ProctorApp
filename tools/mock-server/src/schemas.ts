import { z } from "zod";

// ─── Shared schemas ───────────────────────────────────────────────────────────

export const SeveritySchema = z.enum(["info", "warning", "critical"]);
export const EventSourceSchema = z.enum(["app", "webview", "os"]);

export const EventSchema = z.object({
  id: z.string().uuid(),
  session_id: z.string().uuid(),
  seq: z.number().int().positive(),
  type: z.string().min(1),
  source: EventSourceSchema,
  severity: SeveritySchema,
  ts: z.number().int().positive(),
  mono_ms: z.number().int().nonnegative(),
  payload: z.record(z.unknown()),
  prev_hash: z.string().length(64),
  hash: z.string().length(64),
});
export type EventDto = z.infer<typeof EventSchema>;

// ─── REST schemas ─────────────────────────────────────────────────────────────

export const JoinRequestSchema = z.object({
  code: z.string().min(1).max(32),
  student_name: z.string().min(1).max(64),
  student_id: z.string().min(1).max(64),
  device: z.object({
    machine_id: z.string().min(1),
    os: z.string(),
    os_build: z.string(),
    app_version: z.string(),
    dev_mode: z.boolean(),
    locale: z.string(),
  }),
});
export type JoinRequest = z.infer<typeof JoinRequestSchema>;

export const PostEventsBodySchema = z.object({
  events: z.array(EventSchema).min(1).max(100),
});

export const FinishBodySchema = z.object({
  reason: z.string(),
  last_seq: z.number().int().nonnegative(),
  ended_at_ms: z.number().int().positive(),
});

// ─── WebSocket message schemas ────────────────────────────────────────────────

export const WsHelloSchema = z.object({
  type: z.literal("hello"),
  id: z.string().uuid(),
  ts: z.number(),
  payload: z.object({
    app_version: z.string(),
    last_seq_sent: z.number().int().nonnegative(),
  }),
});

export const WsEventsSchema = z.object({
  type: z.literal("events"),
  id: z.string().uuid(),
  ts: z.number(),
  payload: z.object({
    events: z.array(EventSchema).min(1).max(50),
  }),
});

export const WsHeartbeatSchema = z.object({
  type: z.literal("heartbeat"),
  id: z.string().uuid(),
  ts: z.number(),
  payload: z.object({
    last_seq: z.number().int().nonnegative(),
    state: z.string(),
    pending: z.number().int().nonnegative(),
    foreground_ok: z.boolean(),
    uptime_ms: z.number().int().nonnegative(),
  }),
});

export const WsByeSchema = z.object({
  type: z.literal("bye"),
  id: z.string().uuid(),
  ts: z.number(),
  payload: z.object({ reason: z.string() }),
});

export const WsClientMessageSchema = z.discriminatedUnion("type", [
  WsHelloSchema,
  WsEventsSchema,
  WsHeartbeatSchema,
  WsByeSchema,
]);
export type WsClientMessage = z.infer<typeof WsClientMessageSchema>;

// ─── Mock control schemas ─────────────────────────────────────────────────────

export const FaultSchema = z.object({
  ws_down: z.boolean().optional(),
  http_500: z.boolean().optional(),
  latency_ms: z.number().int().nonnegative().optional(),
  drop_ack_rate: z.number().min(0).max(1).optional(),
  reject_hash: z.boolean().optional(),
});
export type Fault = z.infer<typeof FaultSchema>;

export const CommandBodySchema = z.object({
  action: z.enum(["start_exam", "end_session", "message", "warn"]),
  text: z.string().optional(),
});
