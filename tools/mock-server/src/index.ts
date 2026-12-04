import Fastify from "fastify";
import { WebSocketServer } from "ws";
import { store } from "./store.js";
import {
  JoinRequestSchema,
  PostEventsBodySchema,
  FinishBodySchema,
  FaultSchema,
  CommandBodySchema,
} from "./schemas.js";
import {
  handleUpgrade,
  broadcastCommand,
  broadcastPolicyUpdate,
  setFault,
  clearFault,
} from "./ws.js";
import { verifyHash } from "./hash.js";
import { DEMO_EXAM_HTML, DEMO_EXAM_PAGE2_HTML } from "./demo-exam.js";
import { LIVE_PAGE_HTML } from "./live-page.js";

const PORT = parseInt(process.env.PORT ?? "8787", 10);
const BASE_URL = `http://127.0.0.1:${PORT}`;

/** SSE subscribers for /mock/live */
const sseClients = new Set<import("http").ServerResponse>();

function broadcastSse(event: string, data: unknown) {
  const payload = `event: ${event}\ndata: ${JSON.stringify(data)}\n\n`;
  for (const res of sseClients) {
    try {
      res.write(payload);
    } catch {
      sseClients.delete(res);
    }
  }
}

// Periodically broadcast session list to SSE clients
setInterval(() => {
  if (sseClients.size > 0) {
    broadcastSse(
      "session",
      store.all().map((s) => ({
        session_id: s.session_id,
        code: s.code,
        student_name: s.student_name,
        state: s.state,
      }))
    );
  }
}, 2000);

function getAuthSession(req: { headers: { authorization?: string } }) {
  const auth = req.headers.authorization ?? "";
  const token = auth.startsWith("Bearer ") ? auth.slice(7) : "";
  return store.getByToken(token);
}

const app = Fastify({ logger: false });
const httpServer = app.server;
const wss = new WebSocketServer({ noServer: true });

// ─── Health ───────────────────────────────────────────────────────────────────
app.get("/health", async () => ({
  status: "ok",
  server_time_ms: Date.now(),
}));

// ─── Join ─────────────────────────────────────────────────────────────────────
app.post("/api/v1/sessions/join", async (req, reply) => {
  const body = JoinRequestSchema.safeParse(req.body);
  if (!body.success) {
    return reply.status(422).send({ error: { code: "VALIDATION", message: "Invalid request" } });
  }

  const { code, student_name, student_id, device } = body.data;

  // Check error codes
  if (code === "EXPIRED-0000") {
    return reply.status(410).send({ error: { code: "SESSION_EXPIRED", message: "Phiên thi đã hết hạn" } });
  }
  if (code === "ENDED-0000") {
    return reply.status(410).send({ error: { code: "SESSION_ENDED", message: "Phiên thi đã kết thúc" } });
  }

  try {
    const session = store.join({
      code,
      student_name,
      student_id,
      machine_id: device.machine_id,
      dev_mode: device.dev_mode,
      base_url: BASE_URL,
    });

    return reply.send({
      session_id: session.session_id,
      token: session.token,
      ws_url: session.ws_url,
      chain_seed: session.chain_seed,
      server_time_ms: Date.now(),
      heartbeat_interval_ms: session.heartbeat_interval_ms,
      exam: session.exam,
      student: { name: session.student_name, student_id: session.student_id },
      policy: session.policy,
    });
  } catch (err) {
    if (err instanceof Error && err.message === "INVALID_CODE") {
      return reply.status(404).send({ error: { code: "INVALID_CODE", message: "Mã phiên không đúng" } });
    }
    if (err instanceof Error && err.message === "ACTIVE_ON_OTHER_DEVICE") {
      return reply.status(409).send({
        error: { code: "ACTIVE_ON_OTHER_DEVICE", message: "Tài khoản đang hoạt động trên thiết bị khác" },
      });
    }
    throw err;
  }
});

// ─── Get Policy ───────────────────────────────────────────────────────────────
app.get<{ Params: { id: string } }>(
  "/api/v1/sessions/:id/policy",
  async (req, reply) => {
    const session = getAuthSession(req);
    if (!session) return reply.status(401).send({ error: { code: "UNAUTHORIZED", message: "Invalid token" } });
    if (session.session_id !== req.params.id) return reply.status(403).send({ error: { code: "FORBIDDEN", message: "" } });
    return { policy: session.policy };
  }
);

// ─── Post Events (HTTP fallback) ──────────────────────────────────────────────
app.post<{ Params: { id: string } }>(
  "/api/v1/sessions/:id/events",
  async (req, reply) => {
    const session = getAuthSession(req);
    if (!session) return reply.status(401).send({ error: { code: "UNAUTHORIZED", message: "Invalid token" } });
    if (session.state !== "active") return reply.status(410).send({ error: { code: "SESSION_ENDED", message: "" } });

    const body = PostEventsBodySchema.safeParse(req.body);
    if (!body.success) {
      return reply.status(422).send({ error: { code: "VALIDATION", message: "Invalid events" } });
    }

    const events = body.data.events;
    const acked: { id: string; seq: number }[] = [];
    const rejected: { id: string; reason: string }[] = [];

    for (const event of events.sort((a, b) => a.seq - b.seq)) {
      // Idempotent check
      if (session.events.find((e) => e.id === event.id)) {
        acked.push({ id: event.id, seq: event.seq });
        continue;
      }

      const expected = session.last_seq_received + 1;
      if (event.seq !== expected) {
        return reply.status(409).send({
          error: { code: "SEQ_GAP", message: `Expected seq ${expected}` },
          expected_seq: expected,
        });
      }

      const hashOk = verifyHash(event);
      session.events.push({ ...event, hash_mismatch: !hashOk });
      session.last_seq_received = event.seq;
      acked.push({ id: event.id, seq: event.seq });

      // Broadcast to SSE
      broadcastSse("event", {
        ...event,
        hash_mismatch: !hashOk,
      });
    }

    return { up_to_seq: session.last_seq_received, acked, rejected };
  }
);

// ─── Finish ───────────────────────────────────────────────────────────────────
app.post<{ Params: { id: string } }>(
  "/api/v1/sessions/:id/finish",
  async (req, reply) => {
    const session = getAuthSession(req);
    if (!session) return reply.status(401).send({ error: { code: "UNAUTHORIZED", message: "Invalid token" } });

    const body = FinishBodySchema.safeParse(req.body);
    if (!body.success) return reply.status(422).send({ error: { code: "VALIDATION", message: "" } });

    const { last_seq, reason } = body.data;

    if (session.last_seq_received < last_seq) {
      return reply.status(409).send({
        error: { code: "INCOMPLETE", message: `Server only received up to seq ${session.last_seq_received}` },
        expected_seq: session.last_seq_received + 1,
      });
    }

    store.finish(session.session_id, reason);
    return { status: "finished", received_up_to_seq: session.last_seq_received };
  }
);

// ─── Mock Control Endpoints ───────────────────────────────────────────────────

// List sessions
app.get("/mock/sessions", async () => ({
  sessions: store.all().map((s) => ({
    session_id: s.session_id,
    code: s.code,
    student_name: s.student_name,
    student_id: s.student_id,
    state: s.state,
    last_seq_received: s.last_seq_received,
    event_count: s.events.length,
    created_at: s.created_at,
  })),
}));

// Get events for a session
app.get<{ Params: { id: string }; Querystring: { since?: string } }>(
  "/mock/sessions/:id/events",
  async (req, reply) => {
    const session = store.getById(req.params.id);
    if (!session) return reply.status(404).send({ error: "Not found" });
    const since = parseInt(req.query.since ?? "0", 10);
    return {
      events: session.events.filter((e) => e.seq > since),
      last_seq: session.last_seq_received,
    };
  }
);

// Send command to session
app.post<{ Params: { id: string } }>(
  "/mock/sessions/:id/command",
  async (req, reply) => {
    const session = store.getById(req.params.id);
    if (!session) return reply.status(404).send({ error: "Not found" });

    const body = CommandBodySchema.safeParse(req.body);
    if (!body.success) return reply.status(422).send({ error: "Invalid" });

    broadcastCommand(session.session_id, body.data.action, body.data.text);
    return { ok: true };
  }
);

// Update policy
app.post<{ Params: { id: string } }>(
  "/mock/sessions/:id/policy",
  async (req, reply) => {
    const session = store.getById(req.params.id);
    if (!session) return reply.status(404).send({ error: "Not found" });

    const patch = req.body as Record<string, unknown>;
    session.policy = { ...session.policy, ...patch };
    broadcastPolicyUpdate(session.session_id, session.policy);
    return { ok: true, policy: session.policy };
  }
);

// Set faults
app.post("/mock/faults", async (req, reply) => {
  const body = FaultSchema.safeParse(req.body);
  if (!body.success) return reply.status(422).send({ error: "Invalid fault spec" });
  setFault(body.data);
  return { ok: true, fault: body.data };
});

app.delete("/mock/faults", async () => {
  clearFault();
  return { ok: true };
});

// Live SSE stream
app.get("/mock/live/stream", async (req, reply) => {
  const res = reply.raw;
  res.setHeader("Content-Type", "text/event-stream");
  res.setHeader("Cache-Control", "no-cache");
  res.setHeader("Connection", "keep-alive");
  res.writeHead(200);

  sseClients.add(res);
  req.socket.on("close", () => sseClients.delete(res));

  // Send initial session list
  res.write(
    `event: session\ndata: ${JSON.stringify(
      store.all().map((s) => ({
        session_id: s.session_id,
        code: s.code,
        student_name: s.student_name,
        state: s.state,
      }))
    )}\n\n`
  );

  // Keep connection alive
  const keepalive = setInterval(() => {
    try { res.write(": keepalive\n\n"); } catch { clearInterval(keepalive); sseClients.delete(res); }
  }, 15000);

  req.socket.on("close", () => clearInterval(keepalive));
  await new Promise(() => {}); // Keep handler alive
});

// Live dashboard page
app.get("/mock/live", async (_, reply) => {
  reply.type("text/html").send(LIVE_PAGE_HTML);
});

// ─── Demo Exam Pages ──────────────────────────────────────────────────────────
app.get("/demo-exam", async (_, reply) => {
  reply.type("text/html").send(DEMO_EXAM_HTML);
});

app.get("/demo-exam/page2", async (_, reply) => {
  reply.type("text/html").send(DEMO_EXAM_PAGE2_HTML);
});

app.get("/demo-exam/file.txt", async (_, reply) => {
  reply.header("Content-Disposition", "attachment; filename=file.txt");
  reply.type("text/plain").send("Test file for download blocking.");
});

// ─── WebSocket upgrade ────────────────────────────────────────────────────────
httpServer.on("upgrade", (req, socket, head) => {
  if (req.url?.startsWith("/ws/v1")) {
    handleUpgrade(wss, req, socket as import("net").Socket, head);
  } else {
    socket.destroy();
  }
});

// ─── Start ────────────────────────────────────────────────────────────────────
await app.ready();
httpServer.listen(PORT, "127.0.0.1", () => {
  console.log(`\n🚀 Mock Server running at http://127.0.0.1:${PORT}`);
  console.log(`   REST: http://127.0.0.1:${PORT}/api/v1`);
  console.log(`   WS:   ws://127.0.0.1:${PORT}/ws/v1`);
  console.log(`   Live: http://127.0.0.1:${PORT}/mock/live`);
  console.log(`   Demo: http://127.0.0.1:${PORT}/demo-exam\n`);
  console.log("Seed codes: DEMO-1234, STRICT-0001, SHORT-0001, SURVEY-0001");
  console.log("Error codes: EXPIRED-0000, ENDED-0000\n");
});
