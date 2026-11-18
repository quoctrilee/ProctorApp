import { WebSocket, WebSocketServer } from "ws";
import type { IncomingMessage } from "http";
import { randomUUID } from "crypto";
import { store } from "./store.js";
import { WsClientMessageSchema, type EventDto } from "./schemas.js";
import { verifyHash } from "./hash.js";
import type { Fault } from "./schemas.js";

interface WsClient {
  ws: WebSocket;
  session_id: string;
  token: string;
  last_heartbeat: number;
  hello_received: boolean;
}

const clients = new Map<string, WsClient>();
let currentFault: Fault = {};

export function setFault(f: Fault) {
  currentFault = f;
  if (f.ws_down) {
    // Close all existing connections
    for (const [id, client] of clients) {
      client.ws.close(1001, "ws_down fault");
      clients.delete(id);
    }
  }
}

export function clearFault() {
  currentFault = {};
}

export function broadcastCommand(
  session_id: string,
  action: string,
  text?: string
) {
  for (const client of clients.values()) {
    if (client.session_id === session_id) {
      sendToClient(client.ws, {
        type: "command",
        id: randomUUID(),
        ts: Date.now(),
        payload: { command_id: randomUUID(), action, text },
      });
    }
  }
}

export function broadcastPolicyUpdate(session_id: string, policy: unknown) {
  for (const client of clients.values()) {
    if (client.session_id === session_id) {
      sendToClient(client.ws, {
        type: "policy_update",
        id: randomUUID(),
        ts: Date.now(),
        payload: { policy },
      });
    }
  }
}

function sendToClient(ws: WebSocket, msg: unknown) {
  if (ws.readyState === WebSocket.OPEN) {
    ws.send(JSON.stringify(msg));
  }
}

function sendError(
  ws: WebSocket,
  code: string,
  message: string,
  fatal = false,
  extra?: Record<string, unknown>
) {
  sendToClient(ws, {
    type: "error",
    id: randomUUID(),
    ts: Date.now(),
    payload: { code, message, fatal, ...extra },
  });
}

function processEvents(
  session_id: string,
  events: EventDto[]
): {
  up_to_seq: number;
  acked: { id: string; seq: number }[];
  rejected: { id: string; reason: string }[];
} {
  const session = store.getById(session_id);
  if (!session) throw new Error("Session not found");

  const acked: { id: string; seq: number }[] = [];
  const rejected: { id: string; reason: string }[] = [];

  // Sort events by seq
  const sorted = [...events].sort((a, b) => a.seq - b.seq);

  for (const event of sorted) {
    // Check for idempotent: already received?
    const alreadyReceived = session.events.find((e) => e.id === event.id);
    if (alreadyReceived) {
      acked.push({ id: event.id, seq: event.seq });
      continue;
    }

    // Check seq continuity
    const expected = session.last_seq_received + 1;
    if (event.seq !== expected) {
      return {
        up_to_seq: session.last_seq_received,
        acked,
        rejected: [
          ...rejected,
          { id: event.id, reason: `SEQ_GAP: expected ${expected}, got ${event.seq}` },
        ],
      };
    }

    // Verify hash
    const hashOk = verifyHash(event);
    const eventRecord = { ...event, hash_mismatch: !hashOk };
    if (!hashOk) {
      console.warn(`[WS] Hash mismatch for event ${event.id} seq=${event.seq}`);
    }

    // Drop ack simulation
    if (currentFault.drop_ack_rate && Math.random() < currentFault.drop_ack_rate) {
      // Store but don't ack (simulates dropped ack packet)
      session.events.push(eventRecord);
      session.last_seq_received = event.seq;
      continue;
    }

    // Reject hash if fault set
    if (currentFault.reject_hash && !hashOk) {
      rejected.push({ id: event.id, reason: "HASH_INVALID" });
      continue;
    }

    session.events.push(eventRecord);
    session.last_seq_received = event.seq;
    acked.push({ id: event.id, seq: event.seq });
  }

  return { up_to_seq: session.last_seq_received, acked, rejected };
}

/** Start heartbeat watchdog: close connections missing 3 cycles */
function startWatchdog(heartbeat_interval_ms: number) {
  setInterval(() => {
    const deadline = Date.now() - heartbeat_interval_ms * 3;
    for (const [id, client] of clients) {
      if (client.hello_received && client.last_heartbeat < deadline) {
        console.log(
          `[WS] Client ${client.session_id} missed 3 heartbeats, closing`
        );
        client.ws.close(1001, "heartbeat_timeout");
        clients.delete(id);
      }
    }
  }, heartbeat_interval_ms);
}

startWatchdog(5000);

export function handleUpgrade(
  wss: WebSocketServer,
  req: IncomingMessage,
  socket: import("net").Socket,
  head: Buffer
) {
  if (currentFault.ws_down) {
    socket.destroy();
    return;
  }

  // Extract token and session_id from query string
  const url = new URL(req.url ?? "/", "http://localhost");
  const session_id = url.searchParams.get("session_id");
  const authHeader = req.headers.authorization ?? "";
  const token = authHeader.startsWith("Bearer ") ? authHeader.slice(7) : "";

  const session = store.getById(session_id ?? "");
  if (!session || session.token !== token || session.state !== "active") {
    socket.destroy();
    return;
  }

  wss.handleUpgrade(req, socket, head, (ws) => {
    const clientId = randomUUID();
    const client: WsClient = {
      ws,
      session_id: session.session_id,
      token,
      last_heartbeat: Date.now(),
      hello_received: false,
    };
    clients.set(clientId, client);
    console.log(`[WS] Client connected: session=${session_id}`);

    ws.on("message", (data) => {
      let raw: unknown;
      try {
        raw = JSON.parse(data.toString());
      } catch {
        return;
      }

      const parsed = WsClientMessageSchema.safeParse(raw);
      if (!parsed.success) {
        console.warn("[WS] Invalid message:", parsed.error.issues);
        sendError(ws, "SCHEMA_INVALID", "Invalid message schema");
        return;
      }

      const msg = parsed.data;

      if (currentFault.latency_ms) {
        setTimeout(() => handleClientMessage(client, msg), currentFault.latency_ms);
      } else {
        handleClientMessage(client, msg);
      }
    });

    ws.on("close", () => {
      console.log(`[WS] Client disconnected: session=${session_id}`);
      clients.delete(clientId);
    });

    ws.on("error", (err) => {
      console.error(`[WS] Error for session=${session_id}:`, err);
      clients.delete(clientId);
    });
  });
}

function handleClientMessage(client: WsClient, msg: ReturnType<typeof WsClientMessageSchema.parse>) {
  const session = store.getById(client.session_id);
  if (!session) {
    sendError(client.ws, "SESSION_NOT_FOUND", "Session not found", true);
    client.ws.close();
    return;
  }

  switch (msg.type) {
    case "hello": {
      client.hello_received = true;
      client.last_heartbeat = Date.now();
      // Mark events already sent as received
      const lastSeqSent = msg.payload.last_seq_sent;
      sendToClient(client.ws, {
        type: "hello_ack",
        id: randomUUID(),
        ts: Date.now(),
        payload: {
          server_time_ms: Date.now(),
          heartbeat_interval_ms: session.heartbeat_interval_ms,
          last_seq_received: Math.min(lastSeqSent, session.last_seq_received),
        },
      });
      break;
    }

    case "events": {
      if (!client.hello_received) {
        sendError(client.ws, "HELLO_REQUIRED", "Send hello first");
        return;
      }
      const result = processEvents(client.session_id, msg.payload.events);
      sendToClient(client.ws, {
        type: "events_ack",
        id: randomUUID(),
        ts: Date.now(),
        payload: result,
      });
      break;
    }

    case "heartbeat": {
      client.last_heartbeat = Date.now();
      console.log(
        `[WS] Heartbeat: session=${client.session_id} seq=${msg.payload.last_seq} state=${msg.payload.state} pending=${msg.payload.pending}`
      );
      break;
    }

    case "bye": {
      console.log(`[WS] Bye: session=${client.session_id} reason=${msg.payload.reason}`);
      client.ws.close(1000, "bye");
      break;
    }
  }
}
