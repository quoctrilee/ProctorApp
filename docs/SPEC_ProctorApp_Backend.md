# SPEC: Proctoring Backend Server

## Dashboard Tauri hiện tại

- Dashboard React và ứng dụng Tauri gọi trực tiếp backend Express. Mặc định
  backend nghe tại `127.0.0.1:5001`. Tauri có thể cấu hình địa chỉ qua
  `PROCTOR_SERVER_URL` hoặc tham số `--server`. Dashboard dùng `VITE_API_URL`.
- Backend lấy mã thi, tên môn học và URL từ `exam_rooms`. Giáo viên sở hữu phòng
  và phiên của phòng đó. API giáo viên yêu cầu access token của dashboard.
  Tauri dùng bearer token riêng của phiên.
- Phiên và nhật ký lưu vào MySQL trong `tauri_sessions` và `tauri_events`.
  Backend bổ sung cột `exam_url` nếu cơ sở dữ liệu phòng thi cũ chưa có cột này.
- Tauri gọi `POST /api/v1/sessions/join` rồi gửi heartbeat xác thực mỗi 5 giây
  qua `POST /api/v1/sessions/:id/heartbeat`. Heartbeat báo trạng thái thí sinh,
  nhận lệnh bắt đầu/kết thúc, policy trước khi thi và thông báo chờ xác nhận.
  Lệnh kết thúc còn hiệu lực khi thí sinh kết nối lại.
- Tauri gửi nhật ký qua `POST /api/v1/sessions/:id/events` và hoàn tất qua
  `POST /api/v1/sessions/:id/finish`. Backend kiểm tra thứ tự, nhận lại batch
  trùng và đánh dấu tính hợp lệ của hash. Tauri giữ sự kiện chưa gửi trong SQLite.
- Giáo viên quản lý phòng tại `/api/exam-rooms`, xem và điều khiển phiên tại
  `/api/v1/teacher/sessions`. Bắt đầu phòng cho phép các thí sinh đã qua
  preflight vào thi. Kết thúc phòng gửi yêu cầu kết thúc cho mọi phiên còn mở.
- `GET /api/v1/health` kiểm tra backend. Quy trình chạy nằm trong
  [backend/README.md](../backend/README.md).

## Đặc tả Phase 1 ban đầu

Phần còn lại lưu thiết kế Phase 1, gồm phương án PostgreSQL và WebSocket.
Triển khai hiện tại dùng MySQL và heartbeat HTTP như mô tả ở trên.

> Phiên bản spec: 1.0 · Giai đoạn: **Phase 1 – REST API + WebSocket + Session Management + Event Storage**
> Đối tượng đọc: coding agent. Spec này tương ứng với `SPEC_ProctorApp_Tauri.md`

---

## 0. Cách dùng spec này

- Từ khoá **MUST / SHOULD / MAY** theo nghĩa RFC 2119.
- Mọi tên identifier (endpoint, field JSON, tên bảng) viết bằng tiếng Anh đúng như spec.
- Khi spec mâu thuẫn với thực tế API của framework/thư viện, ưu tiên **mục đích** của spec và ghi chú vào `docs/DECISIONS.md`.
- Mọi tính năng quản lý (CRUD exams, users, admin dashboard) không thuộc Phase 1; mock server đã cung cấp đủ cho client test.

---

## 1. Mục tiêu và phạm vi

### 1.1 Trong phạm vi (Phase 1)

1. **REST API**: Join session, get policy, upload events (dự phòng), finish session
2. **WebSocket**: Nhận event real-time, gửi command/policy update, heartbeat monitoring
3. **Session Management**: Quản lý trạng thái phiên thi, điều khiển chuyển trạng thái webview (WAITING → EXAM → ENDED)
4. **Event Storage**: Lưu trữ event với xác minh hash-chain, phát hiện seq gap
5. **Basic Teacher Control**: API để giáo viên gửi lệnh start_exam, end_session, message/warn, cập nhật policy

### 1.2 Ngoài phạm vi (KHÔNG làm ở Phase 1)

- Hệ thống đăng nhập/phân quyền đầy đủ (SSO, RBAC)
- Tạo/quản lý đề thi, dashboard giáo viên phức tạp
- Risk Score, AI analysis, phân tích hành vi
- Lưu trữ bằng chứng (screenshot, webcam photos)
- Scale production (clustering, Redis, message queue)
- Email notification, báo cáo PDF

---

## 2. Quyết định kỹ thuật

| Hạng mục | Quyết định |
|---|---|
| Framework | NestJS (Node.js ≥20, TypeScript strict) hoặc Spring Boot (Java 17+) |
| Database | PostgreSQL ≥14 (với JSONB) |
| WebSocket | `@nestjs/websockets` với `ws` adapter hoặc Spring WebSocket |
| Validation | `class-validator` + `class-transformer` (NestJS) hoặc Bean Validation (Spring) |
| ORM | TypeORM (NestJS) hoặc JPA/Hibernate (Spring) |
| Migration | TypeORM migrations hoặc Flyway/Liquibase |
| Hash | Node `crypto` với SHA-256 hoặc Java `MessageDigest` |
| Log | `@nestjs/logger` hoặc SLF4J + Logback |
| Test | Jest (NestJS) hoặc JUnit 5 (Spring) |
| Package manager | pnpm ≥9 (Node) hoặc Maven/Gradle (Java) |

**Lưu ý**: Spec này dùng NestJS làm ví dụ, nhưng có thể triển khai bằng bất kỳ framework nào thỏa mãn yêu cầu.

---

## 3. Kiến trúc

```
┌─────────────────────────────────────────────────────────┐
│  REST API (/api/v1)                                      │
│  - POST /sessions/join                                   │
│  - GET  /sessions/:id/policy                             │
│  - POST /sessions/:id/events                             │
│  - POST /sessions/:id/finish                             │
│  - GET  /health                                          │
└────────────────┬────────────────────────────────────────┘
                 │
┌────────────────▼────────────────────────────────────────┐
│  WebSocket Gateway (/ws/v1)                              │
│  - Authentication                                        │
│  - Heartbeat monitoring                                  │
│  - Command dispatch (start_exam, end_session, etc)       │
└────────────────┬────────────────────────────────────────┘
                 │
┌────────────────▼────────────────────────────────────────┐
│  Core Services                                           │
│  - SessionService: Máy trạng thái phiên                  │
│  - EventService: Xác minh hash-chain, lưu trữ            │
│  - PolicyService: Quản lý policy mỗi phiên               │
│  - WebViewStateService: Điều khiển WAITING/EXAM/ENDED   │
│  - HeartbeatMonitor: Theo dõi kết nối thí sinh          │
└────────────────┬────────────────────────────────────────┘
                 │
┌────────────────▼────────────────────────────────────────┐
│  Database (PostgreSQL)                                   │
│  - sessions                                              │
│  - events                                                │
│  - exam_codes (seed data cho Phase 1)                    │
└──────────────────────────────────────────────────────────┘
```

---

## 4. Database Schema

### 4.1 Table: `exam_codes`

Lưu trữ mã phiên đã tạo trước (seed data cho Phase 1).

```sql
CREATE TABLE exam_codes (
  id               UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  code             VARCHAR(20) UNIQUE NOT NULL,
  exam_title       VARCHAR(200) NOT NULL,
  exam_url         TEXT NOT NULL,
  starts_at        TIMESTAMPTZ,           -- null = không giới hạn giờ bắt đầu
  ends_at          TIMESTAMPTZ,           -- null = không giới hạn giờ kết thúc
  policy_json      JSONB NOT NULL,
  status           VARCHAR(20) NOT NULL,  -- ACTIVE | EXPIRED | ENDED
  created_at       TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  INDEX idx_code ON exam_codes(code)
);
```

### 4.2 Table: `sessions`

```sql
CREATE TABLE sessions (
  id                 UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  exam_code_id       UUID NOT NULL REFERENCES exam_codes(id),
  code               VARCHAR(20) NOT NULL,
  token              VARCHAR(64) NOT NULL UNIQUE,  -- SHA-256(UUID + salt)
  student_name       VARCHAR(100) NOT NULL,
  student_id         VARCHAR(50) NOT NULL,
  machine_id         VARCHAR(64) NOT NULL,
  state              VARCHAR(20) NOT NULL,         -- JOINED | READY | IN_PROGRESS | FINISHING | FINISHED
  webview_state      VARCHAR(20) NOT NULL,         -- WAITING | EXAM | ENDED
  device_json        JSONB NOT NULL,
  policy_json        JSONB NOT NULL,
  chain_seed         VARCHAR(64) NOT NULL,         -- hex 256 bit
  last_seq           INTEGER NOT NULL DEFAULT 0,
  last_hash          VARCHAR(64) NOT NULL,
  joined_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  started_at         TIMESTAMPTZ,
  ended_at           TIMESTAMPTZ,
  finish_reason      VARCHAR(50),
  finish_synced      BOOLEAN NOT NULL DEFAULT FALSE,
  last_heartbeat_at  TIMESTAMPTZ,
  connection_status  VARCHAR(20),                   -- ONLINE | OFFLINE | DISCONNECTED
  
  UNIQUE(exam_code_id, student_id),  -- Một thí sinh chỉ join một lần
  INDEX idx_token ON sessions(token),
  INDEX idx_state ON sessions(state),
  INDEX idx_machine ON sessions(machine_id)
);
```

### 4.3 Table: `events`

```sql
CREATE TABLE events (
  id              UUID PRIMARY KEY,
  session_id      UUID NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
  seq             INTEGER NOT NULL,
  type            VARCHAR(50) NOT NULL,
  source          VARCHAR(20) NOT NULL,  -- app | webview | os
  severity        VARCHAR(20) NOT NULL,  -- info | warning | critical
  ts              BIGINT NOT NULL,       -- epoch ms
  mono_ms         BIGINT NOT NULL,
  payload         JSONB NOT NULL,
  prev_hash       VARCHAR(64) NOT NULL,
  hash            VARCHAR(64) NOT NULL,
  hash_valid      BOOLEAN NOT NULL DEFAULT TRUE,
  received_at     TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  
  UNIQUE(session_id, seq),
  INDEX idx_session_seq ON events(session_id, seq),
  INDEX idx_type ON events(type),
  INDEX idx_severity ON events(severity),
  INDEX idx_received ON events(received_at)
);
```

### 4.4 Table: `session_commands` (lưu lịch sử lệnh gửi xuống client)

```sql
CREATE TABLE session_commands (
  id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  session_id      UUID NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
  command_id      UUID NOT NULL UNIQUE,
  action          VARCHAR(50) NOT NULL,  -- start_exam | end_session | message | warn
  text            TEXT,
  sent_at         TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  INDEX idx_session ON session_commands(session_id)
);
```

---

## 5. REST API Endpoints

Base path: `/api/v1`

Mọi endpoint trả lỗi theo định dạng:
```json
{
  "error": {
    "code": "ERROR_CODE",
    "message": "Human readable message"
  }
}
```

### 5.1 GET /health

Health check.

**Response 200**:
```json
{
  "status": "ok",
  "server_time_ms": 1760000000000
}
```

### 5.2 POST /sessions/join

Thí sinh tham gia phiên thi.

**Request**:
```json
{
  "code": "DEMO-1234",
  "student_name": "Nguyễn Văn A",
  "student_id": "23IT001",
  "device": {
    "machine_id": "sha256(MachineGuid + salt)",
    "os": "windows",
    "os_build": "10.0.22631",
    "app_version": "0.1.0",
    "dev_mode": false,
    "locale": "vi-VN"
  }
}
```

**Response 200**:
```json
{
  "session_id": "uuid",
  "token": "opaque_64_chars",
  "ws_url": "wss://example.com/ws/v1",
  "chain_seed": "64_hex_chars",
  "server_time_ms": 1760000000000,
  "exam": {
    "title": "Giữa kỳ CTDL",
    "url": "https://exam.example.com/test/123",
    "starts_at": 1760000000000,  // null nếu không giới hạn
    "ends_at": 1760003600000     // null nếu không giới hạn
  },
  "student": {
    "name": "Nguyễn Văn A",
    "student_id": "23IT001"
  },
  "policy": { /* Policy object */ }
}
```

**Logic**:
1. Kiểm tra `code` trong bảng `exam_codes` với `status = ACTIVE`
2. Kiểm tra `starts_at` và `ends_at` (nếu có):
   - Nếu `ends_at` < now ⇒ `410 SESSION_EXPIRED`
   - `exam_codes.status = EXPIRED` cũng ⇒ `410 SESSION_EXPIRED`
   - `exam_codes.status = ENDED` ⇒ `410 SESSION_ENDED`
3. Kiểm tra `student_id` đã join chưa (trong `sessions` với cùng `exam_code_id`):
   - Nếu cùng `machine_id` ⇒ idempotent: trả lại session cũ với **token mới**
   - Nếu khác `machine_id` ⇒ `409 ACTIVE_ON_OTHER_DEVICE`
4. Sinh `chain_seed` ngẫu nhiên (256 bit), `token` (SHA-256 UUID + salt)
5. Tạo record `sessions` với `state = JOINED`, `webview_state = WAITING`
6. Trả về thông tin đầy đủ

**Errors**:
- `404 INVALID_CODE`: Mã không tồn tại
- `410 SESSION_EXPIRED`: Đã quá `ends_at`
- `410 SESSION_ENDED`: Exam code đã kết thúc
- `409 ACTIVE_ON_OTHER_DEVICE`: Thí sinh đang thi trên máy khác
- `422 VALIDATION`: Dữ liệu không hợp lệ

### 5.3 GET /sessions/:id/policy

Lấy lại policy (dùng khi client resume phiên).

**Headers**: `Authorization: Bearer <token>`

**Response 200**:
```json
{
  "policy": { /* Policy object */ }
}
```

**Errors**:
- `401 UNAUTHORIZED`: Token không hợp lệ
- `404 NOT_FOUND`: Session không tồn tại

### 5.4 POST /sessions/:id/events

Gửi lô event (HTTP fallback khi WebSocket không khả dụng).

**Headers**: `Authorization: Bearer <token>`

**Request**:
```json
{
  "events": [
    {
      "id": "uuid",
      "session_id": "uuid",
      "seq": 17,
      "type": "FOCUS_LOST",
      "source": "os",
      "severity": "warning",
      "ts": 1760000000123,
      "mono_ms": 183450,
      "payload": { /* ... */ },
      "prev_hash": "64_hex",
      "hash": "64_hex"
    }
    // ... tối đa 100 events hoặc 256 KB
  ]
}
```

**Response 200**:
```json
{
  "up_to_seq": 42,
  "acked": [
    {"id": "uuid", "seq": 41}
  ],
  "rejected": [
    {"id": "uuid", "reason": "SCHEMA_INVALID"}
  ]
}
```

**Logic** (xem 6.1 Event Processing):
1. Xác thực token
2. Kiểm tra `seq` liên tục (không có gap)
3. Xác minh hash-chain (optional: ghi cờ nếu sai, không từ chối)
4. Lưu vào bảng `events`
5. Cập nhật `sessions.last_seq`, `sessions.last_hash`
6. Trả về kết quả

**Errors**:
- `401 UNAUTHORIZED`
- `409 SEQ_GAP`: `{"error": {...}, "expected_seq": 18}`
- `413 PAYLOAD_TOO_LARGE`: Quá 256 KB

### 5.5 POST /sessions/:id/finish

Kết thúc phiên thi.

**Headers**: `Authorization: Bearer <token>`

**Request**:
```json
{
  "reason": "student_finish",
  "last_seq": 57,
  "ended_at_ms": 1760003000000
}
```

**Response 200**:
```json
{
  "status": "finished",
  "received_up_to_seq": 57
}
```

**Logic**:
1. Kiểm tra `last_seq` khớp với `sessions.last_seq`
   - Nếu thiếu event ⇒ `409 INCOMPLETE {"expected_seq": N}`
2. Cập nhật `sessions.state = FINISHED`, `sessions.webview_state = ENDED`, `sessions.finish_synced = TRUE`, `sessions.ended_at`, `sessions.finish_reason`
3. Gửi lệnh `end_session` qua WebSocket (nếu còn kết nối) để đảm bảo client chuyển UI

**Errors**:
- `401 UNAUTHORIZED`
- `409 INCOMPLETE`: Chưa nhận đủ event đến `last_seq`

---

## 6. Event Processing

### 6.1 Thuật toán nhận event

```typescript
async processEvents(sessionId: string, events: Event[]): Promise<ProcessResult> {
  const session = await getSession(sessionId);
  const expectedSeq = session.last_seq + 1;
  
  // 1. Kiểm tra seq liên tục
  if (events[0].seq !== expectedSeq) {
    throw new SeqGapError(expectedSeq);
  }
  
  const acked = [];
  const rejected = [];
  
  for (const event of events) {
    // 2. Kiểm tra trùng lặp (idempotent)
    const existing = await findEventById(event.id);
    if (existing) {
      acked.push({ id: event.id, seq: event.seq });
      continue;
    }
    
    // 3. Validate schema
    const validationError = validateEventSchema(event);
    if (validationError) {
      rejected.push({ id: event.id, reason: 'SCHEMA_INVALID' });
      continue;
    }
    
    // 4. Xác minh hash (không bắt buộc ở Phase 1)
    const expectedHash = computeHash(event, session.last_hash || session.chain_seed);
    const hashValid = (event.hash === expectedHash);
    
    // 5. Lưu vào DB
    await insertEvent({
      ...event,
      hash_valid: hashValid
    });
    
    // 6. Cập nhật session
    await updateSession(sessionId, {
      last_seq: event.seq,
      last_hash: event.hash
    });
    
    acked.push({ id: event.id, seq: event.seq });
  }
  
  return { up_to_seq: session.last_seq, acked, rejected };
}
```

### 6.2 Hash-chain verification

Cài đặt **cùng thuật toán** với client (xem `SPEC_ProctorApp_Tauri.md` mục 6.2):

```typescript
function computeHash(event: Event, prevHash: string): string {
  const canonical = canonicalJSON(event.payload);
  const input = [
    prevHash,
    event.id,
    event.session_id,
    String(event.seq),
    event.type,
    String(event.ts),
    canonical
  ].join('\n');
  
  return crypto.createHash('sha256').update(input, 'utf8').digest('hex');
}

function canonicalJSON(obj: any): string {
  // Sort keys recursively, no extra whitespace
  // Same algorithm as Rust side
  // Test with protocol/test-vectors/hash.json
}
```

**Test**: Đọc `protocol/test-vectors/hash.json` và xác minh hash khớp.

---

## 7. WebSocket Protocol

### 7.1 Handshake

**Endpoint**: `GET /ws/v1?session_id=<uuid>`

**Headers**: 
- `Authorization: Bearer <token>`
- `Upgrade: websocket`

Server kiểm tra token, nâng cấp kết nối. Mỗi session chỉ có **một** kết nối WS tại một thời điểm. Kết nối mới ⇒ đóng kết nối cũ.

### 7.2 Message Format

Mọi message là JSON text:

```json
{
  "type": "message_type",
  "id": "uuid",
  "ts": 1760000000000,
  "payload": { /* ... */ }
}
```

### 7.3 Client → Server Messages

| type | payload |
|---|---|
| `hello` | `{ app_version: string, last_seq_sent: number }` |
| `events` | `{ events: Event[] }` (≤ 50 events / 64 KB) |
| `heartbeat` | `{ last_seq: number, state: string, pending: number, foreground_ok: boolean, uptime_ms: number }` |
| `bye` | `{ reason: string }` |

**hello**: Client gửi ngay sau khi kết nối.

**heartbeat**: Gửi theo `heartbeat_interval_ms` (từ `hello_ack`). Cập nhật `sessions.last_heartbeat_at`.

**events**: Tương tự REST API, trả về `events_ack`.

### 7.4 Server → Client Messages

| type | payload |
|---|---|
| `hello_ack` | `{ server_time_ms: number, heartbeat_interval_ms: number, last_seq_received: number }` |
| `events_ack` | `{ up_to_seq: number, acked: Array, rejected: Array }` |
| `policy_update` | `{ policy: Policy }` |
| `command` | `{ command_id: string, action: string, text?: string }` |
| `error` | `{ code: string, message: string, fatal: boolean, expected_seq?: number }` |

**command.action**:
- `start_exam`: Client chuyển webview từ WAITING → EXAM, điều hướng đến `exam.url`
- `end_session`: Client kết thúc phiên, chuyển webview sang ENDED
- `message` / `warn`: Hiển thị thông báo trên HUD

### 7.5 Heartbeat Monitoring

Service chạy mỗi 10 giây, quét `sessions` với `state IN ('IN_PROGRESS', 'READY', 'JOINED')`:

- Nếu `last_heartbeat_at` < (now - 3 * heartbeat_interval_ms):
  - Cập nhật `connection_status = 'OFFLINE'`
  - Log cảnh báo
  - (Phase sau: thông báo giáo viên)

- Khi nhận heartbeat mới:
  - Cập nhật `last_heartbeat_at = now`
  - Nếu trước đó OFFLINE ⇒ `connection_status = 'ONLINE'`, log

---

## 8. WebView State Management

### 8.1 State Machine

Mỗi session có `webview_state`:

```
WAITING ──(start_exam)──▶ EXAM ──(end_session)──▶ ENDED
```

**WAITING**: UI hệ thống (phòng chờ)
**EXAM**: Hiển thị `exam.url`
**ENDED**: UI hệ thống (kết thúc)

### 8.2 Trigger chuyển WAITING → EXAM

1. **Lệnh từ giáo viên**: `POST /api/v1/teacher/sessions/:id/start-exam`
   - Cập nhật `sessions.webview_state = 'EXAM'`, `sessions.started_at = now`
   - Gửi lệnh `start_exam` qua WebSocket
   - Client nhận, điều hướng `exam` webview đến `exam.url`, ghi event `EXAM_STARTED`

2. **Tự động theo thời gian**: Scheduler chạy mỗi 10 giây
   - Quét `sessions` với `state = 'READY'`, `webview_state = 'WAITING'`, `exam.starts_at <= now`
   - Gửi lệnh `start_exam` qua WebSocket cho các session đó
   - Cập nhật `webview_state = 'EXAM'`

### 8.3 Trigger chuyển EXAM → ENDED

1. **Lệnh từ giáo viên**: `POST /api/v1/teacher/sessions/:id/end`
   - Gửi lệnh `end_session` qua WebSocket
   - Client xử lý (gọi `session_finish`)

2. **Tự động hết giờ**: Scheduler
   - Quét `sessions` với `webview_state = 'EXAM'`, `exam.ends_at <= now`
   - Gửi `end_session`

3. **Thí sinh tự kết thúc**: Client gọi `POST /sessions/:id/finish`
   - Server cập nhật state, gửi `end_session` để đồng bộ UI

---

## 9. Teacher Control API (Phase 1 minimal)

Base path: `/api/v1/teacher`

**Lưu ý**: Phase 1 không có authentication đầy đủ; các endpoint này dùng simple token hoặc không auth (chỉ dùng internal/test).

### 9.1 GET /teacher/sessions

Liệt kê session đang hoạt động.

**Response 200**:
```json
{
  "sessions": [
    {
      "id": "uuid",
      "code": "DEMO-1234",
      "student_name": "Nguyễn Văn A",
      "student_id": "23IT001",
      "state": "IN_PROGRESS",
      "webview_state": "WAITING",
      "connection_status": "ONLINE",
      "last_seq": 42,
      "event_counts": {
        "info": 30,
        "warning": 10,
        "critical": 2
      },
      "joined_at": "2024-10-29T10:00:00Z",
      "started_at": "2024-10-29T10:05:00Z"
    }
  ]
}
```

### 9.2 POST /teacher/sessions/:id/start-exam

Cho phép thí sinh bắt đầu thi (chuyển WAITING → EXAM).

**Response 200**:
```json
{
  "status": "ok",
  "message": "Lệnh start_exam đã gửi"
}
```

**Logic**:
1. Kiểm tra `state = 'READY'` hoặc `'IN_PROGRESS'`, `webview_state = 'WAITING'`
2. Cập nhật `webview_state = 'EXAM'`, `started_at = now` (nếu chưa có)
3. Gửi lệnh `start_exam` qua WebSocket
4. Lưu vào `session_commands`

### 9.3 POST /teacher/sessions/:id/end

Kết thúc phiên thi từ phía giáo viên.

**Response 200**:
```json
{
  "status": "ok",
  "message": "Lệnh end_session đã gửi"
}
```

### 9.4 POST /teacher/sessions/:id/message

Gửi thông báo cho thí sinh.

**Request**:
```json
{
  "text": "Còn 10 phút",
  "level": "warn"  // "message" | "warn"
}
```

**Response 200**: `{ "status": "ok" }`

**Logic**: Gửi lệnh `message` hoặc `warn` qua WebSocket.

### 9.5 POST /teacher/sessions/:id/policy

Cập nhật policy giữa chừng.

**Request**:
```json
{
  "policy": { /* partial policy update */ }
}
```

**Response 200**: `{ "status": "ok" }`

**Logic**:
1. Merge policy mới vào `sessions.policy_json`
2. Gửi `policy_update` qua WebSocket
3. Client nhận, cập nhật policy cục bộ, ghi event `POLICY_UPDATED`

### 9.6 GET /teacher/sessions/:id/events

Lấy danh sách event của phiên.

**Query params**:
- `since_seq` (optional): Chỉ lấy event từ seq này trở đi
- `limit` (optional, default 100)

**Response 200**:
```json
{
  "events": [
    {
      "id": "uuid",
      "seq": 17,
      "type": "FOCUS_LOST",
      "severity": "warning",
      "ts": 1760000000123,
      "payload": { /* ... */ },
      "hash_valid": true,
      "received_at": "2024-10-29T10:05:23Z"
    }
  ]
}
```

---

## 10. Seed Data (Phase 1)

Tạo sẵn các exam code trong bảng `exam_codes`:

### 10.1 DEMO-1234

```json
{
  "code": "DEMO-1234",
  "exam_title": "Kiểm tra demo",
  "exam_url": "http://localhost:8787/demo-exam",
  "starts_at": null,
  "ends_at": null,  // Hoặc đặt 60 phút sau khi seed
  "policy_json": {
    // Policy mặc định theo SPEC_ProctorApp_Tauri.md mục 5
    "version": 1,
    "enforcement": {
      "kiosk": true,
      "block_shortcuts": true,
      "blocked_shortcuts": "default",
      // ...
    },
    "navigation": {
      "allowed_origins": ["http://localhost:8787", "http://127.0.0.1:8787"]
    }
    // ...
  },
  "status": "ACTIVE"
}
```

### 10.2 STRICT-0001

Giống DEMO-1234 nhưng policy nghiêm ngặt hơn:
```json
{
  "preflight": {
    "require_single_display": true,
    "refuse_on_vm": true
  },
  "enforcement": {
    "new_window": "block"
  }
}
```

### 10.3 SHORT-0001

Kết thúc sau 3 phút (để test tự động hết giờ):
```json
{
  "ends_at": "<now + 3 minutes>"
}
```

### 10.4 EXPIRED-0000, ENDED-0000

```json
{
  "code": "EXPIRED-0000",
  "status": "EXPIRED"
}
```

---

## 11. Scheduler Tasks

### 11.1 Auto Start Exam

Chạy mỗi 10 giây:

```typescript
async function autoStartExam() {
  const sessions = await findSessions({
    state: 'READY',
    webview_state: 'WAITING',
    // exam.starts_at <= now AND exam.starts_at IS NOT NULL
  });
  
  for (const session of sessions) {
    if (session.exam.starts_at && new Date(session.exam.starts_at) <= new Date()) {
      await sendCommand(session.id, 'start_exam');
      await updateSession(session.id, {
        webview_state: 'EXAM',
        started_at: new Date()
      });
    }
  }
}
```

### 11.2 Auto End Exam

Chạy mỗi 10 giây:

```typescript
async function autoEndExam() {
  const sessions = await findSessions({
    state: 'IN_PROGRESS',
    webview_state: 'EXAM',
    // exam.ends_at <= now AND exam.ends_at IS NOT NULL
  });
  
  for (const session of sessions) {
    if (session.exam.ends_at && new Date(session.exam.ends_at) <= new Date()) {
      await sendCommand(session.id, 'end_session');
    }
  }
}
```

### 11.3 Heartbeat Monitor

Chạy mỗi 10 giây:

```typescript
async function monitorHeartbeat() {
  const sessions = await findSessions({
    state_in: ['JOINED', 'READY', 'IN_PROGRESS']
  });
  
  for (const session of sessions) {
    const timeout = session.heartbeat_interval_ms * 3;
    const deadline = new Date(Date.now() - timeout);
    
    if (session.last_heartbeat_at < deadline) {
      await updateSession(session.id, {
        connection_status: 'OFFLINE'
      });
      logger.warn(`Session ${session.id} went offline`);
    }
  }
}
```

---

## 12. Testing

### 12.1 Unit Tests

- Hash-chain: Sử dụng `protocol/test-vectors/hash.json`
- Event validation: Schema validation với các trường hợp hợp lệ/không hợp lệ
- Seq gap detection: Test các trường hợp seq liên tục, gap, trùng lặp
- State transitions: Test máy trạng thái session và webview_state

### 12.2 Integration Tests

1. **Full flow**: Join → Preflight → Start → Send events → Finish
2. **WebSocket**: Kết nối, hello/hello_ack, events, heartbeat, commands
3. **HTTP fallback**: Gửi events qua REST khi WS down
4. **Idempotency**: Gửi cùng event nhiều lần
5. **Seq gap**: Client gửi thiếu event, server trả SEQ_GAP
6. **Auto start/end**: Mock thời gian, test scheduler
7. **Teacher control**: Gửi lệnh start_exam, end_session, message

### 12.3 E2E với Client

Kết nối với Tauri app (xem `SPEC_ProctorApp_Tauri.md` mục 17.2):
- Join → gửi 200 events → verify hash và seq
- Test offline/online
- Test resume sau crash
- Test lệnh từ giáo viên

---

## 13. Deployment (Phase 1 minimal)

### 13.1 Environment Variables

```bash
DATABASE_URL=postgresql://user:pass@localhost:5432/proctor
JWT_SECRET=<random_secret>
PORT=3000
WS_PORT=3000  # Cùng port với HTTP
NODE_ENV=production
```

### 13.2 Database Migration

```bash
npm run migration:run
npm run seed  # Seed exam_codes
```

### 13.3 Start Server

```bash
npm run build
npm run start:prod
```

### 13.4 Health Check

```bash
curl http://localhost:3000/api/v1/health
```

---

## 14. Logging và Monitoring

### 14.1 Logs

Log levels: `error | warn | info | debug`

**Phải log**:
- Mọi join/finish session
- Seq gap, hash mismatch (warning)
- WebSocket connect/disconnect
- Lệnh từ giáo viên
- Session offline/online

**Không được log**:
- Token (luôn mask `***`)
- Payload chi tiết của event (chỉ type và seq)

### 14.2 Metrics (Phase 1 optional)

- Số session đang active
- Số event nhận được/giây
- WebSocket connections
- Heartbeat timeout count

---

## 15. Security

### 15.1 Token

- Sinh bằng `crypto.randomBytes(32).toString('hex')` hoặc SHA-256(UUID + salt)
- Lưu plain text trong DB (Phase 1); Phase sau dùng hash
- Expire sau 24h kể từ join (check ở middleware)

### 15.2 Rate Limiting

- REST API: 100 requests/phút/IP
- WebSocket: Không rate limit (vì đã có heartbeat throttle)

### 15.3 Input Validation

- Mọi input phải validate bằng DTO với `class-validator`
- Event payload tối đa 4 KB
- Batch events tối đa 100 events hoặc 256 KB

### 15.4 CORS

- REST API: Cho phép `http://localhost:*` và `http://127.0.0.1:*` (dev)
- Production: Chỉ origin của frontend

---

## 16. API Documentation

Sử dụng Swagger/OpenAPI:

```bash
npm run docs  # http://localhost:3000/api/docs
```

Mọi endpoint phải có:
- Mô tả rõ ràng
- Request/response examples
- Error codes

---

## 17. Milestones

| M | Nội dung | Điều kiện hoàn thành |
|---|---|---|
| **M0** | Setup NestJS + PostgreSQL + TypeORM + migrations | `npm run start:dev` chạy được |
| **M1** | Database schema + migrations + seed data | Migration chạy xanh, seed 4 exam codes |
| **M2** | REST API: /health, /sessions/join, /sessions/\*/policy | Postman test xanh |
| **M3** | Event storage + hash verification + tests với test-vectors | Unit test xanh |
| **M4** | REST API: /sessions/\*/events, /sessions/\*/finish | Integration test với mock events |
| **M5** | WebSocket gateway + hello/heartbeat/events/commands | WebSocket client test |
| **M6** | WebView state management + scheduler (auto start/end) | Test với mock time |
| **M7** | Teacher control API + heartbeat monitoring | E2E test với Tauri client |
| **M8** | Documentation + deployment script + final testing | Swagger docs hoàn chỉnh |

---

## 18. Known Limitations

1. **Authentication**: Phase 1 không có user login, token sinh tự động khi join
2. **Authorization**: Teacher API không có phân quyền chi tiết
3. **Scalability**: Single instance, không cluster/Redis
4. **Storage**: Không cleanup old events (cần cronjob sau)
5. **Monitoring**: Không có dashboard/alerting đầy đủ

---

## Phụ lục A: Policy Schema

(Xem `SPEC_ProctorApp_Tauri.md` mục 5 để biết chi tiết đầy đủ)

Ví dụ policy mặc định:
```json
{
  "version": 1,
  "enforcement": {
    "kiosk": true,
    "exclude_from_capture": true,
    "block_shortcuts": true,
    "blocked_shortcuts": "default",
    "force_foreground": true,
    "block_clipboard_in_exam": true,
    "clipboard_action": "clear",
    "block_context_menu": true,
    "block_devtools": true,
    "block_print": true,
    "block_downloads": true,
    "block_file_drop": true,
    "new_window": "same_view_if_allowed",
    "allow_student_finish": true,
    "emergency_exit_code_sha256": null
  },
  "navigation": {
    "allowed_origins": [],
    "start_url_always_allowed": true,
    "log_full_url": false
  },
  "webview": {
    "allowed_permissions": [],
    "clear_data_on_end": true
  },
  "monitoring": {
    "heartbeat_interval_ms": 5000,
    "process": {
      "enabled": true,
      "interval_ms": 2000,
      "default_action": "report",
      "rules": "default"
    },
    "display": { "enabled": true },
    "devices": {
      "usb": true,
      "virtual_devices": "default"
    },
    "clipboard": {
      "enabled": true,
      "log_text_hash": true
    },
    "focus": {
      "enabled": true,
      "log_window_titles": true
    },
    "vm": { "enabled": true },
    "remote_session": true,
    "time_integrity": true,
    "input_anomaly": {
      "enabled": true,
      "window_keys": 20,
      "max_avg_interval_ms": 10
    }
  },
  "preflight": {
    "require_single_display": false,
    "refuse_on_blacklisted_process": true,
    "refuse_on_vm": false,
    "refuse_on_remote_session": true,
    "check_camera": false,
    "check_microphone": false
  }
}
```

---

**END OF SPEC**
