# SPEC: Proctoring Companion App (Tauri 2, Windows)

> Kiến trúc đang chạy được mô tả trong [Dashboard Tauri hiện tại](SPEC_ProctorApp_Backend.md#dashboard-tauri-hiện-tại).
> Tauri kết nối backend ở cổng 5001 mặc định, chờ lệnh bắt đầu sau preflight
> và nhận điều khiển qua heartbeat HTTP. Phần dưới lưu lại đặc tả Phase 1 cũ.

> Phiên bản spec: 1.0 · Giai đoạn: **Phase 1 – Launcher + Exam WebView + OS Core + Local Store + Sync + Mock Server**
> Đối tượng đọc: coding agent. Hãy đọc **toàn bộ** file trước khi viết code, sau đó làm theo mục **18. Milestones** theo đúng thứ tự.

---

## 0. Cách dùng spec này

- Từ khoá **MUST / SHOULD / MAY** theo nghĩa RFC 2119. MUST là bắt buộc, SHOULD là nên làm trừ khi có lý do chính đáng (ghi lý do vào `docs/DECISIONS.md`), MAY là tuỳ chọn.
- Mọi tên identifier (type sự kiện, field JSON, tên command, tên file) viết bằng tiếng Anh đúng như spec. Chuỗi hiển thị cho người dùng viết bằng **tiếng Việt**.
- Khi spec mâu thuẫn với thực tế API của phiên bản thư viện đang cài, ưu tiên **mục đích** của spec, chọn API gần nhất và ghi chú vào `docs/DECISIONS.md`.
- Mỗi milestone kết thúc bằng một commit riêng, build và test phải xanh trước khi sang milestone tiếp.
- **Tuyệt đối không** làm máy dev bị khoá cứng khi phát triển: mọi tính năng lockdown phải tắt được bằng **Dev Mode** (mục 16.2). Hãy dùng Dev Mode trong toàn bộ quá trình phát triển và chỉ test lockdown thật theo checklist mục 17.3.

---

## 1. Mục tiêu và phạm vi

### 1.1 Trong phạm vi (Phase 1)

1. **Launcher**: nhập mã phiên, thông tin thí sinh, xem thông báo đồng ý, chạy kiểm tra trước khi thi (preflight), bắt đầu và kết thúc phiên, khôi phục phiên sau khi app bị tắt đột ngột.
2. **Exam WebView**: hiển thị URL đề thi do giáo viên cấu hình trong cửa sổ toàn màn hình bị khoá, kèm thanh HUD của app, theo dõi hành vi trong trang.
3. **OS Core (Windows)**: khoá phím tắt, giám sát tiến trình, focus, màn hình, USB/thiết bị ảo, clipboard, VM, remote session, đổi giờ hệ thống, khoá máy/ngủ máy.
4. **Event pipeline**: Event Bus, gán `seq`, hash-chain, throttle, ghi SQLite.
5. **Local Store (SQLite, outbox pattern)** và **Sync Service** (WebSocket chính, HTTP dự phòng, offline-first, retry).
6. **Mock Server** (Node.js/TypeScript) cài đặt đầy đủ giao thức để agent test end-to-end, kèm trang đề thi giả.

### 1.2 Ngoài phạm vi (KHÔNG làm ở Phase 1)

- Mọi mô hình AI (khuôn mặt, hướng nhìn, YOLO, VAD, STT), và việc **dùng** webcam/mic để phân tích.
- Chụp ảnh bằng chứng (screenshot, ảnh webcam). Chỉ ghi **sự kiện**. Thiết kế phải dễ mở rộng (xem 6.5).
- Risk Score, Dashboard giáo viên thật, backend thật (NestJS/Spring...).
- macOS/Linux, đăng nhập SSO, auto-update, ký mã (code signing).

### 1.3 Chính sách thực thi (quyết định của chủ dự án)

| Nhóm | Hành vi |
|---|---|
| Phím tắt, đóng app, chuyển cửa sổ, DevTools, clipboard trong trang thi, điều hướng ngoài whitelist, cửa sổ mới, tải file, in, thả file | **Chặn cứng** và ghi sự kiện |
| Việc **không thể chặn** (Ctrl+Alt+Del, Win+L, tắt nguồn/ngủ máy, màn hình phụ, USB, thiết bị ảo, remote desktop, VM, phần mềm bị cấm đang chạy, đổi giờ, Task Manager chạy quyền cao...) | **Phát hiện và báo** (sự kiện `warning`/`critical`) + cảnh báo trên HUD |

---

## 2. Quyết định kỹ thuật đã chốt

| Hạng mục | Quyết định |
|---|---|
| Nền tảng | Windows 10 (build ≥ 19041 / 2004) và Windows 11, x64. Không cần quyền admin |
| Desktop shell | **Tauri 2.x** (stable), Rust edition 2021, toolchain stable |
| Giao diện | React 18 + TypeScript (strict) + Vite + Tailwind CSS + zustand + `@tauri-apps/api` v2. Router: hash router (`react-router-dom`) |
| WebView engine | WebView2 (Evergreen) do Tauri dùng. Cấu hình sâu qua `Webview::with_webview` + crate `webview2-com` |
| Bố cục cửa sổ thi | **1 cửa sổ fullscreen + 2 child webview** (`hud` ở trên 40 px, `exam` phía dưới) dùng feature `unstable` (multiwebview) của Tauri. **Fallback** nếu multiwebview lỗi nặng: 2 cửa sổ (HUD và exam) đặt sát nhau, lúc đó focus giữa hai cửa sổ của chính app KHÔNG được tính là vi phạm (so PID, xem 12.2) |
| Async runtime | `tokio` (multi-thread) |
| Lưu cục bộ | SQLite, crate `rusqlite` (feature `bundled`), chế độ WAL, migration bằng `rusqlite_migration` |
| HTTP, WebSocket client | `reqwest` (rustls) và `tokio-tungstenite` (rustls) |
| Win32 | crate `windows` (version khớp bản mà `tauri-runtime-wry` đang dùng, kiểm tra `cargo tree -i windows`) |
| Sinh type TS từ Rust | `ts-rs` (xuất vào `src/bindings/`) |
| Log | `tracing` + `tracing-subscriber` + `tracing-appender` (file xoay vòng) |
| Lỗi | `thiserror` cho lib, `anyhow` chỉ ở ranh giới command/main. **Không** `unwrap()/expect()` ngoài test |
| Mock server | Node ≥ 20, TypeScript, Fastify, `ws`, `zod`, `vitest`. Package manager: pnpm ≥ 9 |
| Đóng gói | Tauri bundler **NSIS**, cài per-user (`currentUser`), WebView2 `embedBootstrapper` |

Tauri plugin được phép dùng: `tauri-plugin-single-instance` (MUST). Không bật các plugin `shell`, `fs`, `http`, `opener` cho UI (nguyên tắc đặc quyền tối thiểu).

---

## 3. Kiến trúc và cấu trúc repo

```
┌──────────────────── Máy thí sinh (Windows) ────────────────────┐
│ Window "main" (Launcher, React)                                 │
│ Window "exam" (fullscreen): child webview "hud" (React, 40px)   │
│                            child webview "exam" (URL của GV)    │
│       │  Tauri IPC (chỉ main + hud)   │ WebView2 postMessage    │
│  ┌────▼──────────────────────────────▼───────────────────────┐  │
│  │ Rust Core                                                 │  │
│  │  SessionManager ── PolicyStore                            │  │
│  │  Monitors (process/focus/display/device/clipboard/...)    │  │
│  │  Lockdown (keyboard hook, kiosk, foreground guard)        │  │
│  │  Event Bus (tokio mpsc) → EventPipeline (seq+hash+throttle)│ │
│  │        → Local Store (SQLite outbox) → SyncService        │  │
│  └───────────────────────────────┬───────────────────────────┘  │
└──────────────────────────────────┼──────────────────────────────┘
                                   │ WSS (chính) / HTTPS (dự phòng)
                       Mock Server (tools/mock-server)
```

```
proctor/
├─ package.json, pnpm-workspace.yaml
├─ src/                          # React: launcher + hud
│  ├─ bindings/                  # ts-rs sinh ra (commit vào git)
│  ├─ routes/ (Join, Consent, Preflight, Running, Summary, Recovery, Hud)
│  ├─ components/, store/, i18n/vi.ts
├─ src-tauri/
│  ├─ Cargo.toml, tauri.conf.json, capabilities/
│  ├─ resources/ (default_blacklist.json, default_shortcuts.json, config.json)
│  └─ src/
│     ├─ lib.rs, main.rs, app_state.rs, config.rs, error.rs
│     ├─ commands/        (app.rs, session.rs, sync.rs)
│     ├─ session/         (manager.rs, state.rs, policy.rs, preflight.rs)
│     ├─ events/          (model.rs, bus.rs, pipeline.rs, hash.rs, throttle.rs, catalog.rs)
│     ├─ store/           (db.rs, migrations/, outbox.rs, session_repo.rs)
│     ├─ sync/            (service.rs, ws.rs, http.rs, protocol.rs, backoff.rs)
│     ├─ webview/         (exam_window.rs, bridge.rs, settings.rs, init_script.js, origin.rs)
│     ├─ monitors/        (mod.rs, process.rs, focus.rs, display.rs, devices.rs, clipboard.rs,
│     │                    power_session.rs, time_integrity.rs, vm.rs, integrity.rs)
│     ├─ lockdown/        (keyboard_hook.rs, kiosk.rs, foreground_guard.rs, shortcuts.rs)
│     └─ platform/windows/ (hidden_window.rs, process_util.rs, wmi_util.rs)
├─ tools/mock-server/
├─ protocol/                     # schema + test vectors dùng chung Rust và mock
├─ docs/ (DECISIONS.md, TESTING.md)
└─ .github/workflows/ci.yml
```

Quy ước code:
- Toàn bộ `unsafe` và gọi Win32 nằm trong `monitors/`, `lockdown/`, `platform/`. Mỗi khối `unsafe` có comment `// SAFETY:`.
- Mỗi Monitor là một đối tượng triển khai trait dưới đây, do `SessionManager` khởi tạo và dừng.

```rust
pub struct MonitorCtx {
    pub policy: Arc<Policy>,
    pub bus: EventSender,          // gửi RawEvent
    pub shutdown: CancellationToken, // tokio_util
}
#[async_trait] // hoặc trait đồng bộ + thread riêng
pub trait Monitor: Send {
    fn name(&self) -> &'static str;
    fn start(&mut self, ctx: MonitorCtx) -> Result<(), MonitorError>;
    fn stop(&mut self);            // MUST idempotent và không block quá 2s
}
```
- Nếu `start()` của một monitor lỗi: ghi `MONITOR_FAILED` (`warning`), HUD hiện cảnh báo nhẹ, các monitor khác vẫn chạy.
- Các monitor cần message loop Win32 chạy trên **thread std riêng**, dừng bằng `PostThreadMessageW(WM_QUIT)`.

---

## 4. Máy trạng thái phiên

```
Idle ─join OK─▶ Joined ─preflight OK─▶ Ready ─start─▶ InProgress ─finish─▶ Finishing ─▶ Finished
  ▲               │ cancel                                  │ fatal/expired/teacher end        │
  └───────────────┴─────────────────────────────────────────┴──────────────────────────────────┘
Khởi động app: nếu DB có session chưa Finished ⇒ Recovering ⇒ (resume) InProgress/Joined | (discard) Finished
```

| State | Cho phép | Ghi chú |
|---|---|---|
| `Idle` | `session_join` | Không có phiên |
| `Joined` | preflight, `session_cancel` | Sync Service đã chạy; sự kiện đã được ghi (seq bắt đầu từ 1). **Webview hiển thị UI phòng chờ** |
| `Ready` | `session_start`, chạy lại preflight | Preflight đạt các điều kiện bắt buộc của policy. **Webview tiếp tục hiển thị UI phòng chờ** |
| `InProgress` | `session_finish`, `emergency_exit` | Cửa sổ thi, monitor, lockdown đang chạy. **Webview điều hướng đến URL thi** |
| `Finishing` | không | Flush outbox, gọi `finish`. **Webview hiển thị UI kết thúc** |
| `Finished` | xem Summary | Có thể còn sự kiện chưa đồng bộ (`finish_synced=0`). **Webview giữ UI kết thúc** |

Chuyển trạng thái trái phép phải trả lỗi `INVALID_STATE`. Trạng thái được **lưu bền** vào bảng `session` trong cùng transaction với thay đổi liên quan.

### 4.1 Quản lý trạng thái webview từ server

Sau khi `session_join` thành công, webview chịu sự quản lý từ server thông qua ba trạng thái:

1. **WAITING** (Phòng chờ): Hiển thị từ khi join cho đến khi server cho phép bắt đầu thi
   - UI hệ thống hiển thị: "Đang chờ đến giờ thi..." hoặc "Đang chờ giáo viên cho phép..."
   - Thông tin hiển thị: Tên kỳ thi, thông tin thí sinh, thời gian bắt đầu dự kiến (nếu có)
   - Trạng thái của app: `Joined` hoặc `Ready`

2. **EXAM** (Đang thi): Webview hiển thị trang thi từ `exam.url`
   - Được kích hoạt bởi: 
     - Server gửi lệnh `start_exam` qua WebSocket
     - Đến giờ `exam.starts_at` (nếu có) và preflight đã pass
   - Trạng thái của app: `InProgress`

3. **ENDED** (Kết thúc): UI hệ thống thông báo kết thúc
   - UI hệ thống hiển thị: "Phiên thi đã kết thúc. Cảm ơn bạn đã hoàn thành."
   - Trạng thái của app: `Finishing` hoặc `Finished`

Server điều khiển chuyển trạng thái webview qua:
- Lệnh `command` với `action = "start_exam"` (WAITING → EXAM)
- Lệnh `command` với `action = "end_session"` (EXAM → ENDED)
- Hoặc tự động theo `exam.starts_at` và `exam.ends_at`

**Trình tự `session_start`** (thứ tự quan trọng):
1. Kiểm tra state `Ready`.
2. Nếu `clipboard_action = clear`: xoá clipboard.
3. Tạo cửa sổ `exam` và hai child webview (mục 11), hiển thị **UI phòng chờ** trong webview `exam`.
4. Cài keyboard hook và bật kiosk (mục 12.9) trừ Dev Mode.
5. Khởi động các monitor (mỗi monitor chụp **baseline** trước khi theo dõi thay đổi).
6. Ghi `SESSION_STARTED`; chuyển `InProgress`.
7. **Chờ lệnh `start_exam` từ server** hoặc đến giờ `exam.starts_at` thì mới điều hướng webview `exam` tới `exam.url`.

**Trình tự kết thúc** (`session_finish`, lệnh từ giáo viên, hết giờ):
1. Ghi `SESSION_ENDED`, chuyển `Finishing`.
2. **Gỡ keyboard hook và kiosk trước tiên** (không bao giờ để người dùng bị kẹt).
3. Dừng monitor, đóng cửa sổ `exam`, xoá dữ liệu WebView nếu policy yêu cầu.
4. Flush outbox tối đa 15 s, gọi `POST /finish`. Thất bại ⇒ `finish_synced=0`, tiếp tục đồng bộ nền.
5. Chuyển `Finished`, hiện lại cửa sổ `main` ở màn Summary.

**Hết giờ**: khi `exam.ends_at` (giờ server, quy đổi bằng `clock_offset_ms`) tới, tự kết thúc với `reason="expired"`. HUD cảnh báo ở còn 5 phút và còn 1 phút.

---

## 5. Policy (chính sách phiên)

Server trả `policy` khi join, có thể đẩy cập nhật qua WS (`policy_update`). Mọi field thiếu dùng **giá trị mặc định** bên dưới (ví dụ JSON dưới đây CHÍNH LÀ bộ mặc định; cài đặt bằng `#[serde(default)]` cho từng struct). Chuỗi `"default"` nghĩa là dùng danh sách đóng gói sẵn trong `resources/`; mảng cụ thể thì ghi đè.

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
  "webview": { "allowed_permissions": [], "clear_data_on_end": true },
  "monitoring": {
    "heartbeat_interval_ms": 5000,
    "process": { "enabled": true, "interval_ms": 2000, "default_action": "report", "rules": "default" },
    "display": { "enabled": true },
    "devices": { "usb": true, "virtual_devices": "default" },
    "clipboard": { "enabled": true, "log_text_hash": true },
    "focus": { "enabled": true, "log_window_titles": true },
    "vm": { "enabled": true },
    "remote_session": true,
    "time_integrity": true,
    "input_anomaly": { "enabled": true, "window_keys": 20, "max_avg_interval_ms": 10 }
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

Ngữ nghĩa:
- `clipboard_action`: `"report"` (chỉ ghi nhận thay đổi clipboard từ nguồn ngoài) hoặc `"clear"` (ghi nhận rồi xoá clipboard).
- `new_window`: `"block"` hoặc `"same_view_if_allowed"` (nếu URL thuộc `allowed_origins` thì mở trong chính webview thi, ngược lại chặn).
- `allowed_origins`: danh sách `scheme://host[:port]`, hỗ trợ wildcard subdomain `https://*.google.com`. Origin của `exam.url` luôn được phép khi `start_url_always_allowed = true`. Matcher nằm trong `webview/origin.rs` và có unit test (phân biệt `a.com` với `a.com.evil.com`, port, scheme).
- `process.default_action`: `"report"` hoặc `"terminate"`. Mỗi rule có thể ghi đè bằng field `action`.
- `log_full_url=false`: mọi URL ghi vào sự kiện chỉ giữ `scheme://host/path` (bỏ query và fragment).
- `emergency_exit_code_sha256`: nếu có, thí sinh/giám thị nhập mã thoát khẩn cấp (mục 13) để kết thúc phiên với `reason="emergency_exit"`.
- Cập nhật policy giữa chừng: áp dụng ngay cho navigation, danh sách phím, rule tiến trình, thiết bị. Các thiết lập chỉ áp dụng lúc tạo cửa sổ (`kiosk`, `exclude_from_capture`) cần khởi động lại phiên nên bị bỏ qua và ghi log cảnh báo.

---

## 6. Hệ thống sự kiện

### 6.1 Cấu trúc

Event gửi lên server (và lưu trong outbox):

```json
{
  "id": "0192f0c4-....",
  "session_id": "uuid",
  "seq": 17,
  "type": "FOCUS_LOST",
  "source": "os",
  "severity": "warning",
  "ts": 1760000000123,
  "mono_ms": 183450,
  "payload": { },
  "prev_hash": "64 hex",
  "hash": "64 hex"
}
```

- `id`: UUID v7. `seq`: số nguyên tăng đúng 1 theo phiên, bắt đầu từ 1, không có lỗ hổng.
- `ts`: epoch ms theo đồng hồ máy (wall clock). `mono_ms`: ms từ lúc phiên bắt đầu theo đồng hồ đơn điệu (`Instant`); sau khôi phục phiên được tính lại và bắt đầu bằng `SESSION_RESUMED`.
- `source`: `app | webview | os`. `severity`: `info | warning | critical`.
- `payload`: object JSON phẳng, mỗi `type` có payload riêng (6.4). Payload tối đa 4 KB.

### 6.2 Hash-chain

```
canonical(payload)  = JSON với khoá object sắp xếp tăng dần theo thứ tự byte UTF-8 (đệ quy),
                      không khoảng trắng thừa, số nguyên không dấu thập phân, chuỗi UTF-8 escape tối thiểu
input               = prev_hash + "\n" + id + "\n" + session_id + "\n" + seq + "\n" + type + "\n" + ts + "\n" + canonical(payload)
hash                = hex_lowercase( SHA-256(input) )
prev_hash của seq=1 = chain_seed (server cấp lúc join), các seq sau = hash của event trước
```

- Cài đặt trong `events/hash.rs` và **cùng thuật toán** trong mock server (`tools/mock-server/src/hash.ts`).
- Tạo **test vectors** trong `protocol/test-vectors/hash.json` (ít nhất 6 trường hợp: payload rỗng, lồng nhau, số âm, Unicode tiếng Việt, ký tự escape, thứ tự khoá đảo). Sinh bằng bản TS (tham chiếu), cả hai phía đều có test đọc file này. Đây là điều kiện để Rust và mock khớp nhau.
- Mục đích: server phát hiện event bị xoá/sửa/chèn trong file SQLite. Hash-chain **không** chống được kẻ có toàn quyền máy, chỉ làm tăng chi phí giả mạo. Ghi giới hạn này trong `docs/DECISIONS.md`.

### 6.3 Pipeline

```
Producers (monitors, webview bridge, session manager)
   │  RawEvent { type, source, severity, ts, mono_ms, payload }
   ▼  tokio::mpsc::channel(1024)  (try_send; đầy thì đếm drop và ghi log)
EventPipeline (đúng 1 consumer, 1 task)
   1. Throttle / coalesce
   2. Gán id (UUIDv7), seq, prev_hash, tính hash
   3. Transaction SQLite: INSERT event_outbox + UPDATE session.last_seq/last_hash
   4. Notify SyncService (tokio::sync::Notify)
   5. Emit Tauri event "event-recorded" (bản tóm tắt) cho UI/HUD
```

- Ghi SQLite chạy trong `spawn_blocking` hoặc thread riêng giữ `Connection`; pipeline **không** được block monitor (monitor chỉ `try_send`).
- Callback của keyboard hook **không** được chờ pipeline; chỉ `try_send` vào queue không khoá.
- **Throttle**: khoá `(type, key)` với `key` do producer cung cấp (ví dụ combo phím, pid). Cửa sổ mặc định 1 s cho `SHORTCUT_BLOCKED`, `KEY_BLOCKED`, `CONTEXT_MENU_BLOCKED`, `CLIPBOARD_BLOCKED`, `MOUSE_LEFT_WINDOW`; nếu trong cửa sổ có event trùng thì bị nuốt và cộng vào `payload.suppressed` của event kế tiếp cùng khoá. Các event còn lại không throttle. Có unit test với đồng hồ giả.

### 6.4 Danh mục sự kiện

Cột "Sev" là mức mặc định; ghi chú nếu thay đổi theo điều kiện.

**App/Session**

| type | src | Sev | payload |
|---|---|---|---|
| `SESSION_STARTED` | app | info | `exam_origin, policy_version, app_version, os_build, dev_mode` |
| `EXAM_STARTED` | app | info | `trigger(server_command\|scheduled_time), ts` |
| `SESSION_ENDED` | app | info | `reason(student_finish\|student_cancel\|teacher_command\|expired\|emergency_exit\|fatal_error), duration_ms` |
| `SESSION_RESUMED` | app | warning | `reason(crash_recovery\|app_restart), gap_ms` |
| `PREFLIGHT_RESULT` | app | info (warning nếu có warn/fail) | `checks:[{id,status,detail}]` |
| `POLICY_UPDATED` | app | info | `version` |
| `APP_CLOSE_ATTEMPT` | app | warning | `via` |
| `CONNECTIVITY_LOST` / `CONNECTIVITY_RESTORED` | app | info | `offline_ms` (ở RESTORED) |
| `MONITOR_FAILED` | app | warning | `monitor, error` |
| `SYSTEM_TIME_CHANGED` | os | warning | `delta_ms` |
| `DEBUGGER_ATTACHED` | os | critical | `kind` (chỉ build release) |

**WebView**

| type | src | Sev | payload |
|---|---|---|---|
| `EXAM_PAGE_LOADED` | webview | info | `url` |
| `PAGE_NAVIGATED` | webview | info | `url` (đổi route kiểu SPA) |
| `NAVIGATION_BLOCKED` | webview | warning | `url, reason` |
| `WINDOW_OPEN_BLOCKED` | webview | warning | `url` |
| `PAGE_VISIBILITY_CHANGED` | webview | warning khi ẩn | `visible, away_ms?` |
| `KEY_BLOCKED` | webview | info | `combo` (chỉ combo bị chặn, **không bao giờ ghi ký tự gõ**) |
| `CLIPBOARD_BLOCKED` | webview | warning | `action(copy\|cut\|paste)` |
| `CONTEXT_MENU_BLOCKED` | webview | info | `{}` |
| `FILE_DROP_BLOCKED` | webview | warning | `count` |
| `DOWNLOAD_BLOCKED` | webview | warning | `url, ext` |
| `PRINT_ATTEMPT` | webview | warning | `{}` |
| `MOUSE_LEFT_WINDOW` | webview | info (warning nếu `away_ms` > 2000) | `away_ms` (phát khi chuột quay lại) |
| `INPUT_ANOMALY` | webview | warning | `kind("burst"), keys, avg_interval_ms` |
| `PERMISSION_DENIED` | webview | info | `permission, origin` |
| `BRIDGE_MISSING` | webview | warning | `url` (sau điều hướng 5 s không nhận `PAGE_READY`) |

**OS**

| type | src | Sev | payload |
|---|---|---|---|
| `SHORTCUT_BLOCKED` | os | info | `combo` |
| `FOCUS_LOST` | os | warning | `to:{pid,process,title?}` |
| `FOCUS_REGAINED` | os | info | `away_ms` |
| `PROCESS_BLACKLISTED_DETECTED` | os | theo rule (mặc định critical) | `rule_id, category, process, pid, path?` |
| `PROCESS_BLACKLISTED_EXITED` | os | info | `rule_id, process, pid` |
| `PROCESS_TERMINATED` | os | info | `rule_id, process, pid, ok` |
| `DISPLAY_CHANGED` | os | warning khi >1 màn hình | `count, change, displays:[{id,primary,x,y,w,h}]` |
| `USB_DEVICE_ATTACHED` / `USB_DEVICE_DETACHED` | os | warning / info | `vid,pid,name,class` |
| `VIRTUAL_DEVICE_DETECTED` | os | critical | `kind(camera\|microphone), name, rule_id` |
| `VM_DETECTED` | os | critical | `signals:[...]` |
| `REMOTE_SESSION_DETECTED` | os | critical | `{}` |
| `CLIPBOARD_CHANGED` | os | warning | `formats, text_len, sha256_prefix?, owner_process?, cleared` (**không** ghi nội dung) |
| `SESSION_LOCKED` / `SESSION_UNLOCKED` | os | warning / info | `away_ms` (ở UNLOCKED) |
| `SYSTEM_SUSPENDED` / `SYSTEM_RESUMED` | os | warning / info | `away_ms` |

### 6.5 Mở rộng sau này

- Thêm `evidence_id` (nullable) vào event và bảng `evidence` ở phase sau bằng migration mới, **không** đổi định dạng hash hiện tại (đưa `evidence_id` vào `payload`).
- Thêm type mới chỉ cần thêm vào `catalog.rs` (enum + mức severity mặc định) và bảng trên.

---

## 7. Giao thức Client ↔ Server

Base URL cấu hình ở `config.json`/biến môi trường (mục 16.1). Production **MUST** dùng `https`/`wss`; `http`/`ws` chỉ chấp nhận cho `localhost`/`127.0.0.1` hoặc khi Dev Mode.

Định dạng lỗi REST: `{ "error": { "code": "STRING", "message": "…" } }`. Xác thực: `Authorization: Bearer <token>` (trừ `join` và `health`).

### 7.1 REST `/api/v1`

| Method | Path | Mô tả |
|---|---|---|
| GET | `/health` | `{status:"ok", server_time_ms}` |
| POST | `/sessions/join` | Tham gia phiên (bên dưới) |
| GET | `/sessions/{id}/policy` | Lấy lại policy (dùng khi resume) |
| POST | `/sessions/{id}/events` | Gửi lô event (HTTP dự phòng) |
| POST | `/sessions/{id}/finish` | Báo kết thúc phiên |

**POST /sessions/join**

Request:
```json
{
  "code": "DEMO-1234",
  "student_name": "Nguyễn Văn A",
  "student_id": "23IT001",
  "device": {
    "machine_id": "sha256(MachineGuid + salt)",
    "os": "windows", "os_build": "10.0.22631",
    "app_version": "0.1.0", "dev_mode": false, "locale": "vi-VN"
  }
}
```
Response 200:
```json
{
  "session_id": "uuid",
  "token": "opaque",
  "ws_url": "ws://127.0.0.1:8787/ws/v1",
  "chain_seed": "64 hex",
  "server_time_ms": 1760000000000,
  "exam": { "title": "Giữa kỳ CTDL", "url": "http://127.0.0.1:8787/demo-exam", "starts_at": null, "ends_at": 1760003600000 },
  "student": { "name": "Nguyễn Văn A", "student_id": "23IT001" },
  "policy": { }
}
```
Lỗi: `404 INVALID_CODE`, `410 SESSION_ENDED`, `410 SESSION_EXPIRED`, `409 ACTIVE_ON_OTHER_DEVICE` (cùng `student_id` đang hoạt động trên `machine_id` khác), `422 VALIDATION`. Join lại cùng `machine_id` ⇒ trả lại cùng `session_id` (idempotent) với `token` mới.

**POST /sessions/{id}/events**: body `{ "events": [Event, …] }` (tối đa 100 event hoặc 256 KB). Response 200:
```json
{ "up_to_seq": 42, "acked": [{"id":"…","seq":41}], "rejected": [{"id":"…","reason":"SCHEMA_INVALID"}] }
```
Server yêu cầu `seq` **liên tục**. Nếu lô bắt đầu sau `up_to_seq+1` ⇒ `409 SEQ_GAP` với `{ "expected_seq": N }`. Event trùng `id` đã nhận ⇒ coi như đã ack (idempotent). Hash không khớp ⇒ **vẫn nhận** nhưng gắn cờ `hash_mismatch` phía server (mất dữ liệu còn tệ hơn).

**POST /sessions/{id}/finish**: `{ "reason": "...", "last_seq": 57, "ended_at_ms": 1760003000000 }`. Nếu server chưa nhận đủ tới `last_seq` ⇒ `409 INCOMPLETE { "expected_seq": N }` (client gửi bù rồi gọi lại). Thành công: `{ "status": "finished", "received_up_to_seq": 57 }`.

Mã `401` ở bất kỳ endpoint nào ⇒ client dừng đồng bộ, UI báo "Phiên đã hết hiệu lực", **không** xoá dữ liệu cục bộ.

### 7.2 WebSocket `GET /ws/v1`

Header `Authorization: Bearer <token>` và query `?session_id=<id>`. Mọi message là JSON text:

```json
{ "type": "…", "id": "uuid", "ts": 1760000000000, "payload": { } }
```

Client → Server:

| type | payload |
|---|---|
| `hello` | `{ app_version, last_seq_sent }` (gửi ngay sau khi kết nối) |
| `events` | `{ events: [Event, …] }` (≤ 50 event hoặc 64 KB) |
| `heartbeat` | `{ last_seq, state, pending, foreground_ok, uptime_ms }` mỗi `heartbeat_interval_ms` |
| `bye` | `{ reason }` |

Server → Client:

| type | payload |
|---|---|
| `hello_ack` | `{ server_time_ms, heartbeat_interval_ms, last_seq_received }` |
| `events_ack` | `{ up_to_seq, acked:[…], rejected:[…] }` |
| `policy_update` | `{ policy }` |
| `command` | `{ command_id, action("start_exam"\|"end_session"\|"message"\|"warn"), text? }` |
| `error` | `{ code, message, fatal, expected_seq? }` |

Quy tắc:
- Server đóng kết nối nếu thiếu `heartbeat` trong 3 chu kỳ; đánh dấu thí sinh "mất kết nối" (phía mock chỉ log).
- `hello_ack.last_seq_received` cho phép client đánh dấu SENT mọi event `≤` giá trị đó mà không cần gửi lại.
- `command`: client **MUST** xử lý:
  - `start_exam`: Chuyển webview từ UI phòng chờ sang URL thi (`exam.url`), ghi event `EXAM_STARTED`
  - `end_session`: Kết thúc phiên `reason="teacher_command"`, chuyển webview sang UI kết thúc
  - `message`/`warn`: Hiển thị lên HUD (`warn` dạng nổi bật)
- `error.fatal=true` ⇒ đóng WS, không reconnect tự động (ví dụ token hết hạn).

---

## 8. Local Store (SQLite)

Vị trí DB: `%LOCALAPPDATA%\ProctorApp\data\proctor.db`. Mở với `PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON; PRAGMA busy_timeout=5000;`. Migration đầu tiên (`0001_init.sql`):

```sql
CREATE TABLE session (
  id               TEXT PRIMARY KEY,
  code             TEXT NOT NULL,
  token            TEXT NOT NULL,
  server_base_url  TEXT NOT NULL,
  ws_url           TEXT NOT NULL,
  chain_seed       TEXT NOT NULL,
  exam_json        TEXT NOT NULL,
  student_json     TEXT NOT NULL,
  policy_json      TEXT NOT NULL,
  state            TEXT NOT NULL,           -- JOINED|READY|IN_PROGRESS|FINISHING|FINISHED
  clock_offset_ms  INTEGER NOT NULL DEFAULT 0,
  joined_at        INTEGER NOT NULL,
  started_at       INTEGER,
  ended_at         INTEGER,
  finish_reason    TEXT,
  finish_synced    INTEGER NOT NULL DEFAULT 0,
  last_seq         INTEGER NOT NULL DEFAULT 0,
  last_hash        TEXT NOT NULL
);

CREATE TABLE event_outbox (
  session_id  TEXT NOT NULL REFERENCES session(id) ON DELETE CASCADE,
  seq         INTEGER NOT NULL,
  id          TEXT NOT NULL UNIQUE,
  type        TEXT NOT NULL,
  source      TEXT NOT NULL,
  severity    TEXT NOT NULL,
  ts          INTEGER NOT NULL,
  mono_ms     INTEGER NOT NULL,
  payload     TEXT NOT NULL,                -- canonical JSON
  prev_hash   TEXT NOT NULL,
  hash        TEXT NOT NULL,
  status      TEXT NOT NULL DEFAULT 'PENDING',  -- PENDING|SENT
  attempts    INTEGER NOT NULL DEFAULT 0,
  last_error  TEXT,
  sent_at     INTEGER,
  PRIMARY KEY (session_id, seq)
);
CREATE INDEX idx_outbox_pending ON event_outbox(session_id, status, seq);
```

Yêu cầu:
- Gán `seq`, tính hash, `INSERT` event và `UPDATE session SET last_seq, last_hash` trong **một transaction**.
- Sau khi nhận ack, đánh dấu `SENT` theo `seq ≤ up_to_seq`.
- Khi khởi động: `PRAGMA integrity_check` nhanh (`quick_check`); DB hỏng ⇒ đổi tên thành `proctor.db.corrupt-<ts>`, tạo DB mới, hiện cảnh báo trên UI.
- Dọn dẹp lúc khởi động: xoá phiên `FINISHED` có `finish_synced=1` và `ended_at` cũ hơn 7 ngày.
- `token` lưu trong DB ở Phase 1 (cần cho khôi phục); SHOULD ghi chú trong `docs/DECISIONS.md` rằng phase sau chuyển sang Windows Credential Manager (`keyring`).

---

## 9. Sync Service

Một task tokio chạy từ lúc `Joined` đến khi phiên `Finished` và đã đồng bộ hết.

```
Disconnected ─▶ Connecting ─▶ Connected(hello_ack) ─▶ Draining ⇄ Idle
      ▲              │ lỗi                                │ lỗi/đóng
      └──── backoff ◀┴────────────────────────────────────┘
```

- **Backoff**: 1 s, 2 s, 4 s … tối đa 30 s, jitter ±20%. Reset khi kết nối thành công.
- **Gửi**: lấy các event `PENDING` theo `seq` tăng dần, lô ≤ 50 event / 64 KB, đợi `events_ack` (timeout 10 s) rồi mới gửi lô tiếp. Có `Notify` từ pipeline để gửi gần thời gian thực (gộp trong cửa sổ 200 ms).
- **Heartbeat** theo `heartbeat_interval_ms`, kể cả khi outbox rỗng.
- **Dự phòng HTTP**: sau 3 lần kết nối WS liên tiếp thất bại (nhưng `GET /health` được), chuyển sang gửi bằng `POST /events` với cùng thuật toán lô; vẫn thử lại WS mỗi 30 s và chuyển về WS khi thành công.
- **Mất mạng**: khi chuyển từ Connected sang Disconnected ghi `CONNECTIVITY_LOST`; khi nối lại ghi `CONNECTIVITY_RESTORED{offline_ms}`. Hai event này đi vào outbox như event thường (gửi sau khi có mạng).
- **Command từ server**: chuyển cho `SessionManager` qua channel.
- `SEQ_GAP`: đọc `expected_seq`, gửi lại từ `seq` đó. `401`/`error.fatal`: dừng, báo UI.
- Trạng thái xuất cho UI qua event `sync-status`: `{ connection: "offline"|"connecting"|"online"|"http_fallback", pending: n, last_ack_at, last_error? }`.
- **Sau khi phiên Finished**: Sync Service vẫn chạy đến khi outbox rỗng và `finish_synced=1`. Nếu app thoát giữa chừng, lần khởi động sau tiếp tục (mục 13, màn Recovery).

---

## 10. Cửa sổ chính (Launcher)

- Cửa sổ `main`: 960×640, có thể đổi kích thước, title "Ứng dụng giám sát thi". Được hiển thị lúc khởi động; ẩn khi phiên `InProgress`, hiện lại khi Finished.
- `tauri-plugin-single-instance`: mở lần hai ⇒ đưa cửa sổ hiện có lên trước, không tạo process mới.
- Luồng màn hình: `Recovery?` → `Join` → `Consent` → `Preflight` → `Ready` (nút "Bắt đầu thi") → (cửa sổ thi) → `Summary`.
- Chi tiết UI ở mục 13.

---

## 11. Exam Window và WebView

### 11.1 Cửa sổ `exam`

Tạo bằng Rust (`WebviewWindowBuilder` / `Window::add_child`), **không** khai báo trong `tauri.conf.json`:

| Thuộc tính | Giá trị (khi không Dev Mode) |
|---|---|
| fullscreen | true |
| decorations | false; resizable=false; minimizable=false; closable=false |
| always_on_top | true |
| content_protected | `policy.enforcement.exclude_from_capture` (WDA_EXCLUDEFROMCAPTURE: ảnh chụp/chia sẻ màn hình sẽ thấy đen) |
| skip_taskbar | true |
| `CloseRequested` | `prevent_close()` và ghi `APP_CLOSE_ATTEMPT`, trừ khi phiên đang `Finishing` |

Child webview:
- `hud`: URL app `index.html#/hud`, vị trí (0,0), cao **40 px logic**, rộng toàn cửa sổ. Có capability IPC (mục 14.3).
- `exam`: URL `about:blank` ban đầu, vị trí (0,40), phần còn lại. **KHÔNG có capability nào** (không IPC Tauri), không có `withGlobalTauri`.
- Khi cửa sổ `Resized`/`ScaleFactorChanged` ⇒ cập nhật vị trí/kích thước hai child (xử lý scale factor).
- Thư mục dữ liệu WebView riêng cho phiên: `%LOCALAPPDATA%\ProctorApp\webview\<session_id>`; xoá hoàn toàn khi phiên kết thúc nếu `clear_data_on_end`. (Đăng nhập Google trong lúc thi không được lưu lại.)

### 11.2 Cô lập bảo mật (MUST)

- Trang thi là nội dung **không tin cậy**. Webview `exam` không được thấy `__TAURI_INTERNALS__`/`invoke`. Không tạo bất kỳ capability nào cho label `exam`, kể cả `remote.urls`.
- Kênh duy nhất từ trang thi về Core là **WebView2 `chrome.webview.postMessage`** (mục 11.4), được lắng nghe phía Rust qua `with_webview` và `ICoreWebView2::add_WebMessageReceived`. Mỗi thông điệp phải: (a) mang đúng `channel_token` ngẫu nhiên 128 bit sinh mỗi lần mở cửa sổ, (b) kích thước ≤ 4 KB, (c) `type` nằm trong allowlist, (d) đến từ origin được phép (`args.source()`), (e) qua rate limit (≤ 30 thông điệp/giây/type). Sai ⇒ bỏ và đếm.
- Token được nhúng vào init script dưới dạng biến trong closure (không gắn vào `window`).

### 11.3 Cấu hình WebView2 (qua `with_webview`, MUST trừ Dev Mode ở các mục có ghi)

| Thiết lập | Giá trị |
|---|---|
| `AreDevToolsEnabled` | false (Dev Mode: true) |
| `AreDefaultContextMenusEnabled` | false |
| `AreBrowserAcceleratorKeysEnabled` | false (vô hiệu F5, Ctrl+P, Ctrl+F…) |
| `IsStatusBarEnabled` | false |
| `IsZoomControlEnabled` | false |
| `IsSwipeNavigationEnabled` | false |
| `IsGeneralAutofillEnabled`, `IsPasswordAutosaveEnabled` | false |
| Event `NewWindowRequested` | `Handled=true`; xử lý theo `new_window` (11.5) |
| Event `DownloadStarting` | `Cancel=true` + `DOWNLOAD_BLOCKED` (nếu `block_downloads`) |
| Event `PermissionRequested` | Từ chối mặc định; cho phép các loại trong `webview.allowed_permissions` (ví dụ `"camera"`, `"microphone"`); từ chối ⇒ `PERMISSION_DENIED` |
| Event `NavigationCompleted` | Bắt đầu đồng hồ 5 s chờ `PAGE_READY`, quá hạn ⇒ `BRIDGE_MISSING` |

Điều hướng: dùng `on_navigation` của Tauri hoặc `NavigationStarting`. Chỉ lọc **điều hướng top-level**. Không lọc iframe và subresource. URL không thuộc whitelist ⇒ huỷ, ghi `NAVIGATION_BLOCKED`, HUD hiện toast. Giữ nút "Về trang thi" trên HUD.

Ghi chú: bật nút/chức năng cho phép HUD gọi `session_reload_exam` (điều hướng lại tới trang hiện tại hoặc `exam.url`) vì F5/Ctrl+R đã bị vô hiệu.

### 11.4 Init script (tiêm vào webview `exam`)

Rust tạo chuỗi script từ `init_script.js` bằng cách thay `__TOKEN__` và `__CFG__` (JSON cấu hình lấy từ policy), nạp bằng `initialization_script` (hoặc `AddScriptToExecuteOnDocumentCreated`). Mặc định chỉ main frame; nếu phiên bản Tauri hỗ trợ `initialization_script_for_all_frames` thì **không** bật.

Hành vi script (viết trong closure, không để lộ biến global):

```js
(() => {
  if (window.__pcInstalled) return;
  Object.defineProperty(window, "__pcInstalled", { value: true });
  const TOKEN = "__TOKEN__";
  const CFG = __CFG__; // { blockClipboard, blockContextMenu, blockPrint, blockFileDrop, blockedKeys:[...], anomaly:{enabled,windowKeys,maxAvgIntervalMs} }
  const send = (type, payload) => {
    try {
      window.chrome.webview.postMessage(JSON.stringify({ t: TOKEN, type, ts: Date.now(), payload: payload || {} }));
    } catch (_) {}
  };
  const stop = (e) => { e.preventDefault(); e.stopImmediatePropagation(); };

  send("PAGE_READY", { href: location.href });

  document.addEventListener("visibilitychange", () => send("PAGE_VISIBILITY_CHANGED", { visible: !document.hidden }), true);

  if (CFG.blockClipboard) ["copy", "cut", "paste"].forEach((a) =>
    document.addEventListener(a, (e) => { stop(e); send("CLIPBOARD_BLOCKED", { action: a }); }, true));

  if (CFG.blockContextMenu) document.addEventListener("contextmenu", (e) => { stop(e); send("CONTEXT_MENU_BLOCKED"); }, true);
  if (CFG.blockPrint) window.addEventListener("beforeprint", () => send("PRINT_ATTEMPT"), true);

  if (CFG.blockFileDrop) {
    ["dragover", "drop"].forEach((n) => document.addEventListener(n, (e) => {
      if (e.dataTransfer && Array.from(e.dataTransfer.types || []).includes("Files")) {
        stop(e); if (n === "drop") send("FILE_DROP_BLOCKED", { count: e.dataTransfer.files.length });
      }
    }, true));
  }

  const comboOf = (e) => [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", e.metaKey && "Win", e.key].filter(Boolean).join("+");
  const blocked = new Set(CFG.blockedKeys); // ví dụ "F12","Ctrl+Shift+I","Ctrl+U","Ctrl+P","Ctrl+S"
  let times = [];
  document.addEventListener("keydown", (e) => {
    const c = comboOf(e);
    if (blocked.has(c)) { stop(e); send("KEY_BLOCKED", { combo: c }); return; }
    if (CFG.anomaly.enabled) { // KHÔNG ghi ký tự; chỉ đo nhịp
      const n = performance.now(); times.push(n);
      if (times.length > CFG.anomaly.windowKeys) times.shift();
      if (times.length === CFG.anomaly.windowKeys) {
        const avg = (times[times.length - 1] - times[0]) / (times.length - 1);
        if (avg < CFG.anomaly.maxAvgIntervalMs) { send("INPUT_ANOMALY", { kind: "burst", keys: times.length, avg_interval_ms: Math.round(avg) }); times = []; }
      }
    }
  }, true);

  let left = 0;
  document.documentElement.addEventListener("mouseleave", () => { left = performance.now(); }, true);
  document.documentElement.addEventListener("mouseenter", () => { if (left) { send("MOUSE_LEFT_WINDOW", { away_ms: Math.round(performance.now() - left) }); left = 0; } }, true);

  const wrap = (m) => { const o = history[m]; history[m] = function () { const r = o.apply(this, arguments); send("PAGE_NAVIGATED", { href: location.href }); return r; }; };
  wrap("pushState"); wrap("replaceState");
  window.addEventListener("hashchange", () => send("PAGE_NAVIGATED", { href: location.href }), true);
})();
```

Phía Rust (`bridge.rs`): với mỗi thông điệp hợp lệ tạo `RawEvent` (`source:"webview"`) theo bảng 6.4; chuyển `PAGE_READY` thành `EXAM_PAGE_LOADED` và dừng đồng hồ `BRIDGE_MISSING`. URL trong payload đi qua bộ làm sạch (`log_full_url`).

Giới hạn: script chỉ đo nhịp phím, **không bao giờ** gửi nội dung phím gõ hay nội dung ô nhập.

### 11.5 Cửa sổ mới

`NewWindowRequested`: nếu `new_window = "same_view_if_allowed"` và URL thuộc whitelist ⇒ điều hướng chính webview `exam` tới URL đó (trong `try`), ngược lại `Handled` + `WINDOW_OPEN_BLOCKED`.

---

## 12. OS Core (Windows)

Mọi monitor đều ghi event theo bảng 6.4. Khi chạy ở nhịp polling, monitor **so sánh với trạng thái trước** và chỉ phát event khi có thay đổi (trừ khi nêu khác). Mỗi monitor chụp baseline lúc `start()`.

### 12.1 Cửa sổ ẩn nhận thông báo hệ thống (`platform/windows/hidden_window.rs`)

Tạo **một cửa sổ top-level ẩn** (class riêng, `WS_EX_TOOLWINDOW`, không hiển thị) trên một thread có message loop. **Không dùng message-only window (`HWND_MESSAGE`)**: loại cửa sổ này không nhận các thông điệp broadcast như `WM_DISPLAYCHANGE`, `WM_DEVICECHANGE`, `WM_TIMECHANGE`. Cửa sổ này đăng ký:
- `AddClipboardFormatListener` (→ `WM_CLIPBOARDUPDATE`)
- `RegisterDeviceNotificationW` cho `GUID_DEVINTERFACE_USB_DEVICE` và nhóm camera/audio (→ `WM_DEVICECHANGE`)
- `WTSRegisterSessionNotification(NOTIFY_FOR_THIS_SESSION)` (→ `WM_WTSSESSION_CHANGE`)
- `RegisterPowerSettingNotification`/`WM_POWERBROADCAST` (suspend/resume)
- Nhận `WM_DISPLAYCHANGE`, `WM_TIMECHANGE`.

Cửa sổ ẩn dùng chung cho các monitor `clipboard`, `display`, `devices`, `power_session`, `time_integrity` qua một bộ phân phối nội bộ.

### 12.2 Focus (`monitors/focus.rs`)

- `SetWinEventHook(EVENT_SYSTEM_FOREGROUND, WINEVENT_OUTOFCONTEXT)` trên thread có message loop (có thể dùng chung thread hook).
- Khi foreground window đổi: lấy `pid`, tên process, tiêu đề cửa sổ (cắt 120 ký tự, bỏ nếu `log_window_titles=false`). Nếu `pid` **khác PID của app** ⇒ bắt đầu "away", ghi `FOCUS_LOST`; khi quay lại ⇒ `FOCUS_REGAINED{away_ms}`. Tiến trình của chính app (kể cả process con WebView2 thuộc cây tiến trình app) **không** tính là rời focus (để cho HUD, webview và cả phương án 2 cửa sổ).
- Cờ `foreground_ok` được dùng cho heartbeat.

### 12.3 Foreground guard (`lockdown/foreground_guard.rs`)

Khi `force_foreground=true` và phiên `InProgress`: mỗi 500 ms, nếu cửa sổ `exam` không phải foreground thì cố gắng đưa lên (`SetForegroundWindow` kèm kỹ thuật `AttachThreadInput`/`AllowSetForegroundWindow` khi cần, rồi `SetWindowPos(HWND_TOPMOST)`). Giới hạn tối đa 3 lần/giây, ghi log (không ghi event). Đây là nỗ lực tối đa, mọi lần mất focus vẫn được ghi bởi 12.2.

### 12.4 Process Monitor (`monitors/process.rs`)

- Quét danh sách tiến trình mỗi `interval_ms` (khuyến nghị `CreateToolhelp32Snapshot`; hoặc `sysinfo`). Chỉ khi một tiến trình khớp rule mới gọi `QueryFullProcessImageNameW` để lấy đường dẫn.
- Rule (xem phụ lục A.1): `{ id, category, severity, process (tên .exe, không phân biệt hoa thường), title_regex?, path_contains?, action? }`.
- Khớp mới ⇒ `PROCESS_BLACKLISTED_DETECTED` (một lần cho mỗi pid; cùng pid không báo lại). Tiến trình thoát ⇒ `PROCESS_BLACKLISTED_EXITED`.
- Hành động `terminate` (theo policy hoặc rule): `TerminateProcess` với `OpenProcess(PROCESS_TERMINATE)`; ghi `PROCESS_TERMINATED{ok}`. Thất bại (do quyền cao hơn) ⇒ `ok=false`, vẫn giữ event DETECTED. Mặc định là `report`.
- HUD hiển thị banner đỏ cho tới khi tiến trình thoát: "Phát hiện phần mềm không được phép: {process}. Hãy đóng nó. Sự việc đã được ghi nhận."
- Trong preflight: nếu có tiến trình khớp và `refuse_on_blacklisted_process` ⇒ preflight `fail`, nêu tên tiến trình.

### 12.5 Display (`monitors/display.rs`)

- Liệt kê màn hình bằng `EnumDisplayMonitors` (+ `GetMonitorInfoW`); SHOULD phát hiện chế độ nhân bản (clone) bằng `QueryDisplayConfig`.
- Kích hoạt khi nhận `WM_DISPLAYCHANGE`, kèm poll an toàn mỗi 10 s. Số màn hình > 1 hoặc thay đổi cấu hình ⇒ `DISPLAY_CHANGED`. Baseline có >1 màn hình cũng báo ngay (và preflight theo `require_single_display`).

### 12.6 Devices (`monitors/devices.rs`)

- Baseline: liệt kê thiết bị PnP bằng WMI (`Win32_PnPEntity`; dùng crate `wmi` hoặc SetupAPI). Truy vấn WMI chạy trong thread blocking, **debounce 1 s** sau mỗi `WM_DEVICECHANGE`, kèm poll an toàn mỗi 10 s.
- **USB**: thiết bị có `PNPDeviceID` bắt đầu `USB\` xuất hiện/biến mất so với baseline ⇒ `USB_DEVICE_ATTACHED/DETACHED{vid,pid,name,class}`. Lớp thiết bị lưu trữ hoặc HID (bàn phím/chuột mới) ⇒ `warning`; còn lại ⇒ `info`.
- **Thiết bị ảo**: camera (`PNPClass` = `Camera`/`Image`) và micro (`AudioEndpoint`) có tên khớp danh sách regex (phụ lục A.2) ⇒ `VIRTUAL_DEVICE_DETECTED`.
- Bỏ qua thiết bị gắn sẵn trong baseline cho USB (chỉ báo thay đổi), nhưng thiết bị ảo thì báo cả khi nằm trong baseline.

### 12.7 Clipboard (`monitors/clipboard.rs`)

- Nhận `WM_CLIPBOARDUPDATE`. Bỏ qua cập nhật do chính app gây ra (đối chiếu `GetClipboardSequenceNumber` sau khi app tự xoá).
- Ghi `CLIPBOARD_CHANGED{formats, text_len, sha256_prefix?, owner_process?, cleared}`: **không** ghi nội dung. `sha256_prefix` là 8 ký tự hex đầu của SHA-256 nội dung văn bản (chỉ khi `log_text_hash=true`).
- `clipboard_action="clear"`: sau khi ghi nhận, gọi `OpenClipboard` (thử lại tối đa 5 lần/20 ms vì có thể bị app khác giữ) + `EmptyClipboard`. Lúc bắt đầu phiên cũng xoá một lần.

### 12.8 Các monitor khác

- **Power/Session** (`power_session.rs`): `WTS_SESSION_LOCK/UNLOCK` ⇒ `SESSION_LOCKED/UNLOCKED{away_ms}` (bắt được Win+L, và có thể cả các trường hợp chuyển user); `PBT_APMSUSPEND/PBT_APMRESUMEAUTOMATIC` ⇒ `SYSTEM_SUSPENDED/RESUMED`. Đây là cách **phát hiện** những thứ không chặn được. Ctrl+Alt+Del không có event riêng; nó biểu hiện bằng `FOCUS_LOST` (foreground chuyển sang `LogonUI`/`Winlogon`) và mất message hook.
- **Time integrity** (`time_integrity.rs`): mỗi 5 s so độ lệch giữa `SystemTime` và `Instant`; nếu `|Δwall − Δmono| > 2000 ms` ⇒ `SYSTEM_TIME_CHANGED{delta_ms}` (đồng thời xử lý `WM_TIMECHANGE`). Bỏ qua khoảng thời gian ngay sau resume từ ngủ.
- **Remote session** (`vm.rs`/`integrity.rs`): `GetSystemMetrics(SM_REMOTESESSION) != 0` ⇒ `REMOTE_SESSION_DETECTED`; kiểm tra lúc preflight, lúc bắt đầu và định kỳ 10 s.
- **VM** (`vm.rs`): tín hiệu chính là WMI `Win32_ComputerSystem` (Manufacturer/Model) và `Win32_BIOS` có chuỗi `VMware|VirtualBox|QEMU|KVM|Xen|Parallels|Microsoft Corporation + Virtual Machine`; tín hiệu phụ là bit hypervisor CPUID. **Lưu ý**: bit hypervisor cũng bật trên máy thật có Hyper-V/VBS, vì vậy **không** dùng riêng bit này làm căn cứ kết luận VM (chỉ ghi vào `signals` ở độ tin cậy thấp). Chạy ở preflight và lúc bắt đầu.
- **Integrity** (`integrity.rs`, chỉ build release): `IsDebuggerPresent`/`CheckRemoteDebuggerPresent` mỗi 5 s ⇒ `DEBUGGER_ATTACHED`.

### 12.9 Lockdown (`lockdown/`)

**Keyboard hook** (`keyboard_hook.rs`): `SetWindowsHookExW(WH_KEYBOARD_LL)` trên thread riêng có `GetMessage` loop.
- Callback phải rất nhanh (giới hạn `LowLevelHooksTimeout`, mục tiêu < 1 ms): chỉ tra bảng, `try_send` vào queue lock-free, rồi trả `1` (nuốt) hoặc gọi `CallNextHookEx`.
- Tự theo dõi trạng thái modifier (Ctrl/Alt/Shift/Win) từ chính các sự kiện phím (và cờ `LLKHF_ALTDOWN`), không dùng `GetAsyncKeyState` trong callback.
- Danh sách chặn là `ArcSwap<ShortcutSet>` đọc không khoá, nạp từ policy (phụ lục A.3). Nuốt **cả keydown lẫn keyup** của phím bị chặn; riêng phím Win (VK_LWIN/VK_RWIN) nuốt khi đứng một mình và khi là modifier.
- Chỉ chặn khi phiên `InProgress` và không Dev Mode. Mỗi lần chặn gửi `SHORTCUT_BLOCKED{combo}` (qua throttle).
- **Watchdog an toàn**: thread hook kiểm tra mỗi 2 s một "heartbeat" do luồng chính của Core cập nhật; nếu quá 10 s không có (app treo) ⇒ **tự gỡ hook** để không làm kẹt máy. Hook cũng được gỡ trong `Drop`, trong panic hook và khi thoát tiến trình.

**Kiosk** (`kiosk.rs`): các thiết lập cửa sổ ở 11.1 + `SetWindowPos(HWND_TOPMOST)`; ẩn con trỏ không cần thiết thì không làm. Gỡ toàn bộ khi kết thúc.

**Khả năng chặn (phải ghi vào `docs/DECISIONS.md` và hiển thị trong màn Consent theo cách dễ hiểu):**

| Hành vi | Chặn được? | Cách xử lý |
|---|---|---|
| Alt+Tab, Win, Ctrl+Esc, Alt+Esc, Alt+F4, Alt+Space, PrintScreen, F11/F12 | Có (hook) | Chặn + `SHORTCUT_BLOCKED` |
| Ctrl+Shift+Esc (Task Manager) | Thường có (hook) | Chặn; nếu vẫn mở ⇒ `FOCUS_LOST` |
| Ctrl+Alt+Del, Win+L, nút nguồn, ngủ máy | **Không** | Phát hiện: `FOCUS_LOST`, `SESSION_LOCKED`, `SYSTEM_SUSPENDED` |
| Khi cửa sổ có quyền admin đang giữ focus | Hook không thấy phím (UIPI) | Phát hiện `FOCUS_LOST`; `terminate` thất bại ⇒ `ok=false` |
| Màn hình phụ, USB, thiết bị ảo, VM, remote desktop, phần mềm bị cấm | **Không** (mặc định) | Báo + banner HUD |
| Gõ 5 lần Shift (Sticky Keys) | Không | Ghi nhận giới hạn, không xử lý |

---

## 13. Giao diện (React)

Ngôn ngữ: tiếng Việt, tất cả chuỗi nằm trong `src/i18n/vi.ts`. Giao diện sáng/tối theo hệ thống; dùng Tailwind; font hệ thống.

### 13.1 Màn hình launcher (`main`)

1. **Recovery** (hiện khi lúc khởi động có phiên chưa kết thúc): hiện tên kỳ thi, thời điểm, số sự kiện chưa đồng bộ. Nút "Tiếp tục phiên thi" (⇒ `session_resume`) hoặc "Bỏ phiên này" (xác nhận, ⇒ `session_discard`, ghi `SESSION_ENDED{fatal_error}` nếu còn gửi được). Nếu phiên đã `Finished` nhưng chưa đồng bộ: banner "Còn N sự kiện chưa gửi" + nút "Gửi ngay" (⇒ `sync_retry_now`), tự biến mất khi xong.
2. **Join**: ô Mã phiên, Họ tên, MSSV (kiểm tra bắt buộc, trim, tối đa 64 ký tự); nút "Tham gia". Hiện lỗi theo mã (`INVALID_CODE` ⇒ "Mã phiên không đúng", `SESSION_ENDED/EXPIRED`, `ACTIVE_ON_OTHER_DEVICE`, lỗi mạng ⇒ "Không kết nối được máy chủ"). Hiển thị phiên bản app và địa chỉ server ở chân trang (nhỏ).
3. **Consent**: thông tin kỳ thi + danh sách rõ ràng **những gì ứng dụng làm và thu thập** (khoá phím tắt, toàn màn hình; ghi nhận tên tiến trình, tiêu đề cửa sổ, thiết bị USB/màn hình, hành vi trong trang thi; **không** ghi nội dung gõ phím, không ghi nội dung clipboard, ở giai đoạn này chưa dùng camera/mic) + lưu ý những việc không chặn được sẽ được ghi nhận. Checkbox đồng ý bắt buộc để tiếp tục.
4. **Preflight**: danh sách kiểm tra với trạng thái `pass/warn/fail/skipped` và mô tả. Nút "Kiểm tra lại". Nút "Bắt đầu thi" bật khi không có `fail` chặn. Danh sách kiểm tra:
   `server_reachable`, `webview2_runtime`, `os_supported` (≥ build 19041), `clock_sync` (lệch giờ so với server < 60 s, nếu không thì `warn`), `single_display`, `blacklisted_processes`, `vm`, `remote_session`, `virtual_devices`, và (nếu bật trong policy) `camera_present`, `microphone_present` (chỉ kiểm tra có thiết bị, chưa phân tích).
   Kết quả tổng hợp ghi thành event `PREFLIGHT_RESULT`.
5. **Running** (hiện khi phiên `InProgress` và cửa sổ main bị ẩn; chỉ hiện nếu Dev Mode): trình xem log sự kiện trực tiếp phục vụ phát triển.
6. **Summary**: kết thúc phiên, thời lượng, số sự kiện theo mức, trạng thái đồng bộ ("Đã gửi hết" / "Còn N sự kiện, đang gửi…"), nút "Thoát ứng dụng" (chỉ cho phép khi đã đồng bộ hết hoặc xác nhận rõ ràng).

### 13.2 HUD (`hud`, 40 px)

Một thanh ngang, gồm từ trái sang phải: tên kỳ thi · tên thí sinh · đồng hồ (đếm ngược nếu có `ends_at`, ngược lại đếm tiến) · khoảng giữa dùng cho **toast/banner** (thông báo cảnh báo nổi bật 4 s, banner tiến trình bị cấm hiển thị liên tục màu đỏ) · chỉ báo kết nối (Online / Đang gửi / Offline + số sự kiện chờ) · số cảnh báo đã ghi · nút "Tải lại trang" · nút "Kết thúc bài" (hộp thoại xác nhận hai bước; ẩn nếu `allow_student_finish=false`) · mục "Thoát khẩn cấp" ẩn trong menu ba chấm (chỉ khi policy có `emergency_exit_code_sha256`; nhập mã, so SHA-256 ở Rust).

Toast hiển thị cho: `SHORTCUT_BLOCKED` ("Phím tắt này bị khoá trong khi thi"), `NAVIGATION_BLOCKED`, `CLIPBOARD_BLOCKED`, lệnh `warn`/`message` từ giáo viên, cảnh báo hết giờ, và các phát hiện `critical`.

### 13.3 State

`zustand` store lắng nghe các event của Core (14.2). Không lưu secret ở frontend; `localStorage` chỉ dùng cho tuỳ chọn giao diện (nếu có).

---

## 14. Hợp đồng Tauri (Command và Event)

### 14.1 Command (Rust ⇒ UI, mọi type sinh bằng `ts-rs`)

| Command | Tham số | Kết quả |
|---|---|---|
| `app_get_info` | — | `{ app_version, dev_mode, server_base_url, os_build, unsynced_events }` |
| `session_get_recovery` | — | `Option<RecoveryInfo>` |
| `session_resume` / `session_discard` | — | `SessionSnapshot` / `()` |
| `session_join` | `{ code, student_name, student_id }` | `SessionSnapshot` (không gồm token) |
| `session_cancel` | — | `()` (chỉ khi `Joined`/`Ready`) |
| `preflight_run` | — | `PreflightReport` (kèm event `preflight-progress` từng check) |
| `session_start` | — | `()` |
| `session_finish` | `{ reason? }` | `()` |
| `session_reload_exam` | — | `()` |
| `emergency_exit` | `{ code }` | `Result<(), "WRONG_CODE">` |
| `sync_get_status` / `sync_retry_now` | — | `SyncStatus` / `()` |
| `session_get_state` | — | `SessionSnapshot` |
| `debug_list_events` | `{ limit }` | `Vec<EventSummary>` (chỉ Dev Mode) |

Lỗi trả về luôn có dạng `{ code: string, message: string }` với `code` thuộc enum cố định (`INVALID_STATE`, `INVALID_CODE`, `NETWORK`, `SERVER`, `UNAUTHORIZED`, `PREFLIGHT_FAILED`, `INTERNAL`, ...). Không bao giờ trả token về frontend.

### 14.2 Event (Rust ⇒ UI)

| Event | Payload |
|---|---|
| `session-state` | `SessionSnapshot` (state, exam, student, ends_at, counters) |
| `sync-status` | `SyncStatus` |
| `event-recorded` | `{ seq, type, severity, ts }` |
| `hud-notice` | `{ level, text, sticky?, id }` (và `{ clear: id }` để gỡ banner sticky) |
| `preflight-progress` | `{ id, status, detail }` |

### 14.3 Capabilities (`src-tauri/capabilities/`)

- `main.json`: áp cho cửa sổ/webview `main`: `core:default`, `core:event:default`, và quyền cho các command ở 14.1 (trừ `emergency_exit`, `session_reload_exam`).
- `hud.json`: áp cho webview `hud` (`"webviews": ["hud"]`): `core:event:default` (lắng nghe) và chỉ các command `session_get_state`, `sync_get_status`, `session_finish`, `session_reload_exam`, `emergency_exit`.
- **Không có** capability cho `exam`. Có bài kiểm tra tự động (đọc các file `capabilities/*.json` và khẳng định không chứa `exam` hay `remote`).
- CSP cho UI nội bộ: `default-src 'self'; connect-src ipc: http://ipc.localhost; style-src 'self' 'unsafe-inline'; img-src 'self' data:`.

---

## 15. Mock Server (`tools/mock-server`)

Mục tiêu: cài đặt **đầy đủ** giao thức ở mục 7, đủ để agent chạy end-to-end và tự động hoá test. Chạy: `pnpm --filter mock-server dev` (cổng mặc định `8787`, đổi bằng `PORT`).

### 15.1 Dữ liệu mẫu (seed)

| Mã phiên | Hành vi |
|---|---|
| `DEMO-1234` | Hợp lệ 60 phút; `exam.url = http://127.0.0.1:8787/demo-exam`; policy mặc định với `allowed_origins=["http://127.0.0.1:8787"]` |
| `STRICT-0001` | Như trên nhưng `require_single_display=true`, `refuse_on_vm=true`, `new_window="block"` |
| `SHORT-0001` | Kết thúc sau 3 phút (kiểm thử tự hết giờ) |
| `SURVEY-0001` | Mở trực tiếp Google Form khảo sát SmartFarm (không dùng trang HTML giả) |
| `EXPIRED-0000` | `410 SESSION_EXPIRED` |
| `ENDED-0000` | `410 SESSION_ENDED` |
| bất kỳ mã khác | `404 INVALID_CODE` |

### 15.2 Chức năng bắt buộc

- REST và WS đúng 100% theo mục 7: xác thực token, kiểm tra `seq` liên tục (`SEQ_GAP`), idempotent theo `id`, **xác minh hash-chain** (sai ⇒ nhận nhưng gắn cờ), `hello_ack`, `events_ack`, `heartbeat` (log thời điểm), đóng kết nối khi thiếu heartbeat 3 chu kỳ, `finish` với `INCOMPLETE`.
- Lưu mọi thứ vào `tools/mock-server/data/<session_id>.jsonl` (mỗi dòng một event kèm cờ) và `sessions.json`.
- Zod schema cho mọi payload ngoài (event, join, finish, WS messages). Sai schema ⇒ `rejected: SCHEMA_INVALID` (WS/HTTP events) hoặc `422`.
- **Trang đề thi giả** `GET /demo-exam` (HTML tự chứa) để kiểm thử chặn: ô nhập văn bản, vùng để copy/paste, nút `window.open('https://example.com')`, liên kết ra `https://example.com`, liên kết tải file `/demo-exam/file.txt` (Content-Disposition: attachment), `<input type="file">` và vùng thả file, nút `window.print()`, nút đổi route bằng `history.pushState`, liên kết `target=_blank` tới `/demo-exam/page2` (cùng origin) để kiểm tra `same_view_if_allowed`.
- **Điều khiển giáo viên (tối giản)**:
  - `GET /mock/sessions`, `GET /mock/sessions/:id/events?since=seq` (JSON, có cờ).
  - `POST /mock/sessions/:id/command` `{action,text?}` ⇒ đẩy `command` qua WS.
  - `POST /mock/sessions/:id/policy` ⇒ đẩy `policy_update` (gộp patch vào policy hiện tại).
  - `GET /mock/live`: trang HTML tự cập nhật (SSE) liệt kê sự kiện theo thời gian thực, tô màu theo severity, đánh dấu `hash_mismatch`.
- **Chèn lỗi** để test offline-first: `POST /mock/faults` với `{ ws_down?:bool, http_500?:bool, latency_ms?:number, drop_ack_rate?:number(0..1), reject_hash?:bool }`; `DELETE /mock/faults` để xoá. `ws_down=true` ⇒ từ chối upgrade WS và đóng các kết nối hiện có.
- Test (vitest): hash vectors, `SEQ_GAP`, idempotency, `INCOMPLETE`, `drop_ack_rate`, chuỗi sự kiện đầy đủ qua WS.

---

## 16. Cấu hình, Dev Mode, đóng gói

### 16.1 Cấu hình

Thứ tự ưu tiên (cao đến thấp): tham số dòng lệnh → biến môi trường → `%APPDATA%\ProctorApp\config.json` → `resources/config.json` đóng gói.

```json
{ "server_base_url": "http://127.0.0.1:8787", "allow_insecure_loopback": true, "log_level": "info" }
```
Biến môi trường: `PROCTOR_SERVER_URL`, `PROCTOR_DEV=1`, `PROCTOR_LOG=debug`. Tham số: `--dev`, `--server <url>`.

### 16.2 Dev Mode (`--dev` hoặc `PROCTOR_DEV=1`; luôn bật khi `debug_assertions`)

- **Không** fullscreen, **không** always_on_top, **không** content protection, **không** cài keyboard hook, **không** foreground guard, DevTools bật.
- Các monitor vẫn chạy và vẫn ghi sự kiện (để test), nhưng `terminate` bị vô hiệu. Cờ `device.dev_mode=true` được gửi lên server và HUD hiện nhãn "DEV".
- Màn `Running` có trình xem log sự kiện (`debug_list_events`).
- Build release **bỏ** `--dev` trừ khi truyền `PROCTOR_DEV` rõ ràng; sinh cảnh báo log khi bật Dev Mode ở release.

### 16.3 Log

`tracing` ghi vào `%LOCALAPPDATA%\ProctorApp\logs\proctor.log` (xoay vòng hằng ngày, giữ 7 ngày). **Không bao giờ** log token, nội dung clipboard hay ký tự gõ; token luôn che (`***`). Panic hook ghi log, gỡ keyboard hook rồi thoát.

### 16.4 Đóng gói

- `tauri build` tạo installer NSIS per-user, `webviewInstallMode: embedBootstrapper`. `productName: "ProctorApp"`, identifier `vn.edu.vku.proctor`.
- Bật `[profile.release]`: `lto = true`, `codegen-units = 1`, `strip = true`, `panic = "unwind"` (để panic hook chạy).
- Không bật feature `devtools` của Tauri trong release.

---

## 17. Kiểm thử và nghiệm thu

### 17.1 Unit test (Rust, `cargo test`)

Hash-chain và canonical JSON (dùng `protocol/test-vectors/hash.json`); parse policy và giá trị mặc định; `origin` matcher (wildcard, port, scheme, `a.com` vs `a.com.evil.com`); throttle (đồng hồ giả); khớp rule blacklist (hoa/thường, title regex, path); backoff; máy trạng thái phiên (mọi chuyển hợp lệ/không hợp lệ); outbox (transaction, đánh dấu SENT, tiếp tục seq sau khởi động lại); bộ ShortcutSet (chuẩn hoá combo, modifier); phân tích thông điệp bridge (sai token, quá kích thước, type lạ, rate limit); kiểm tra file capabilities.

### 17.2 Integration test (tự động)

`scripts/e2e.ps1` khởi động mock server rồi chạy `cargo test --test e2e` (đánh dấu `#[cfg(windows)]`). Core có thể chạy **headless** (không tạo cửa sổ) với `SessionManager` + Sync + Store + pipeline; phát sinh event giả và kiểm tra phía mock:
1. Join `DEMO-1234` ⇒ gửi 200 event ⇒ mock nhận đủ, `seq` liên tục, không cờ hash.
2. `ws_down=true`, gửi 50 event, bật lại ⇒ toàn bộ đến nơi đúng thứ tự (kiểm thử offline-first). Kiểm tra cả đường HTTP dự phòng.
3. `drop_ack_rate=0.5` ⇒ không mất, không trùng (idempotent).
4. Giết process giữa chừng (mô phỏng) rồi khởi động lại ⇒ resume, `seq`/`prev_hash` nối tiếp, có `SESSION_RESUMED`.
5. `command end_session` ⇒ phiên kết thúc, `finish` thành công.
6. `finish` khi mock chưa nhận đủ ⇒ client xử lý `INCOMPLETE`.

### 17.3 Checklist kiểm thử thủ công (máy Windows thật, không Dev Mode)

Ghi kết quả vào `docs/TESTING.md`. Mẹo giả lập tiến trình bị cấm: sao chép `notepad.exe` thành `anydesk.exe` rồi chạy.

| # | Thao tác | Kết quả mong đợi |
|---|---|---|
| 1 | Alt+Tab, Win, Alt+F4, Ctrl+Esc, Ctrl+Shift+Esc, PrintScreen, F11/F12 | Không có tác dụng; `SHORTCUT_BLOCKED`; toast HUD |
| 2 | Ctrl+Alt+Del rồi quay lại | `FOCUS_LOST` rồi `FOCUS_REGAINED` |
| 3 | Win+L rồi mở khoá | `SESSION_LOCKED`, `SESSION_UNLOCKED` |
| 4 | Chạy `anydesk.exe` (bản sao notepad) | `PROCESS_BLACKLISTED_DETECTED`, banner đỏ; thoát ⇒ `..._EXITED` |
| 5 | Cắm/rút màn hình phụ | `DISPLAY_CHANGED` |
| 6 | Cắm/rút USB | `USB_DEVICE_ATTACHED/DETACHED` |
| 7 | Copy/paste, chuột phải, in, kéo thả file trên `/demo-exam` | Bị chặn; event tương ứng |
| 8 | Bấm liên kết ra `example.com`, `window.open`, tải file | Bị chặn; event tương ứng |
| 9 | Mở `target=_blank` cùng origin | Mở trong chính webview, không báo vi phạm |
| 10 | Chỉnh đồng hồ hệ thống lùi 10 phút | `SYSTEM_TIME_CHANGED` |
| 11 | Ngắt mạng 1 phút rồi nối lại | HUD Offline→Online; `CONNECTIVITY_*`; không mất event |
| 12 | Kill process trong lúc thi, mở lại | Màn Recovery, resume đúng `seq`, `SESSION_RESUMED` |
| 13 | Treo luồng chính (debug hook) | Keyboard hook tự gỡ sau ~10 s |
| 14 | Kết thúc từ HUD, từ lệnh giáo viên, hết giờ | Hook gỡ ngay, cửa sổ main hiện Summary |
| 15 | Quay màn hình/chụp ảnh bằng công cụ ngoài | Thấy vùng đen ở cửa sổ thi |

### 17.4 Tiêu chí hoàn thành (Definition of Done)

- [ ] `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test` xanh; `pnpm typecheck`, `pnpm lint`, `pnpm test` xanh (UI và mock-server).
- [ ] Toàn bộ mục 17.2 tự động chạy xanh; checklist 17.3 hoàn tất và có ghi chú.
- [ ] Mọi event trong bảng 6.4 đều có thể sinh ra và đến mock server đúng schema.
- [ ] `tauri build` ra được installer NSIS cài/gỡ sạch (không xoá dữ liệu chưa đồng bộ khi gỡ nếu còn event chờ: hỏi người dùng).
- [ ] Không còn `unwrap()/expect()` ngoài test; mọi `unsafe` có `// SAFETY:`.
- [ ] Không có token/clipboard/ký tự gõ trong log hay event (có test grep trên log mẫu).
- [ ] Webview `exam` không gọi được Tauri IPC (test tự động bằng trang thử gọi `window.__TAURI_INTERNALS__`).
- [ ] CPU trung bình < 3% và RAM của process Core < 150 MB khi idle trong phiên (đo bằng Task Manager, ghi vào `docs/TESTING.md`; không tính process WebView2).
- [ ] `docs/DECISIONS.md` ghi mọi chỗ lệch spec và các giới hạn đã biết (mục 19).

---

## 18. Milestones (làm tuần tự)

| M | Nội dung | Điều kiện hoàn thành |
|---|---|---|
| **M0** | Dựng monorepo: Tauri 2 + React/Vite/Tailwind, pnpm workspace, CI (GitHub Actions `windows-latest`), `tracing`, `thiserror`, `ts-rs`, single-instance, cấu hình/Dev Mode | `pnpm tauri dev` mở được cửa sổ main; CI xanh |
| **M1** | `protocol/` + **Mock Server** hoàn chỉnh (mục 15) + test vectors hash | `vitest` xanh; chạy tay `join` + gửi event bằng script mẫu |
| **M2** | `events/` (model, hash, throttle, catalog, pipeline) + `store/` (migrations, outbox, session repo) | Unit test mục 17.1 cho phần này xanh; khởi động lại giữ nguyên seq/hash |
| **M3** | `sync/` (WS, HTTP dự phòng, backoff, heartbeat, command) + `SessionManager` + state machine + `commands/` (join, cancel, finish, resume, status) chạy **headless** | Integration test 17.2 (1–6) xanh |
| **M4** | Launcher UI: Recovery, Join, Consent, Preflight (với các check chưa cần monitor thật thì dùng stub), Summary; type bindings | Luồng Join→Summary chạy được với mock trong Dev Mode |
| **M5** | Exam window (multiwebview), HUD, bridge WebView2, init script, cấu hình WebView2, whitelist, cửa sổ mới, tải file, cô lập IPC | Test thủ công #7–#9; test capability/IPC isolation xanh |
| **M6** | OS monitors: hidden window, focus, process, display, devices, clipboard, power/session, time, VM, remote session | Test thủ công #2–#6, #10 (trừ phần phím) |
| **M7** | Lockdown: keyboard hook + watchdog, kiosk, foreground guard, content protection | Test thủ công #1, #13–#15 |
| **M8** | Hoàn thiện: preflight thật, hết giờ, emergency exit, recovery, dọn dữ liệu, tối ưu hiệu năng, NSIS, `docs/` | Toàn bộ mục 17.4 |

Quy tắc làm việc: mỗi milestone một nhánh/commit gộp rõ ràng; không bỏ qua test; nếu M5–M7 vướng API của Tauri/WebView2, ghi lại `docs/DECISIONS.md` rồi chọn phương án gần nhất thay vì dừng lại.

---

## 19. Giới hạn và rủi ro đã biết (ghi vào docs, không cần giải quyết ở Phase 1)

1. Máy thí sinh là môi trường không tin cậy; mọi biện pháp phía client chỉ **làm tăng chi phí** gian lận. Hash-chain không chống được kẻ nắm toàn quyền máy.
2. Phần mềm chống virus có thể cảnh báo nhầm keyboard hook và quét tiến trình; cần ký mã và khai báo ở phase phát hành.
3. Cửa sổ chạy quyền cao (UIPI) khiến hook không thấy phím và `terminate` thất bại; chỉ phát hiện được qua mất focus.
4. Multiwebview của Tauri còn nằm sau cờ `unstable`; đã có phương án dự phòng 2 cửa sổ (mục 2).
5. Một số trang thi (ví dụ đăng nhập Google) có thể có hành vi riêng trong WebView nhúng; chính sách `allowed_origins` do giáo viên chịu trách nhiệm khai báo đủ miền.
6. Quyền riêng tư: cần thông báo và sự đồng ý của thí sinh (màn Consent) và tuân thủ quy định bảo vệ dữ liệu cá nhân hiện hành của Việt Nam. Dữ liệu cục bộ được dọn theo mục 8.
7. Chưa dùng camera/mic và chưa có bằng chứng ảnh ở Phase 1 (xem 6.5 để mở rộng).

---

## Phụ lục A. Dữ liệu mặc định đóng gói trong `resources/`

### A.1 `default_blacklist.json` (tối thiểu)

```json
[
  { "id": "remote-anydesk",     "category": "remote_access",  "severity": "critical", "process": "anydesk.exe" },
  { "id": "remote-teamviewer",  "category": "remote_access",  "severity": "critical", "process": "teamviewer.exe" },
  { "id": "remote-teamviewer-s","category": "remote_access",  "severity": "critical", "process": "teamviewer_service.exe" },
  { "id": "remote-rustdesk",    "category": "remote_access",  "severity": "critical", "process": "rustdesk.exe" },
  { "id": "remote-ultraviewer", "category": "remote_access",  "severity": "critical", "process": "ultraviewer_desktop.exe" },
  { "id": "remote-parsec",      "category": "remote_access",  "severity": "critical", "process": "parsecd.exe" },
  { "id": "remote-chrome-rd",   "category": "remote_access",  "severity": "critical", "process": "remoting_host.exe" },
  { "id": "remote-mstsc",       "category": "remote_access",  "severity": "warning",  "process": "mstsc.exe" },
  { "id": "vm-vmware",          "category": "virtual_machine","severity": "critical", "process": "vmware-vmx.exe" },
  { "id": "vm-vmware-ui",       "category": "virtual_machine","severity": "critical", "process": "vmware.exe" },
  { "id": "vm-vbox",            "category": "virtual_machine","severity": "critical", "process": "virtualboxvm.exe" },
  { "id": "vm-qemu",            "category": "virtual_machine","severity": "critical", "process": "qemu-system-x86_64.exe" },
  { "id": "vcam-obs",           "category": "virtual_camera", "severity": "warning",  "process": "obs64.exe" },
  { "id": "vcam-manycam",       "category": "virtual_camera", "severity": "critical", "process": "manycam.exe" },
  { "id": "vcam-xsplit",        "category": "virtual_camera", "severity": "warning",  "process": "xsplitvcam.exe" },
  { "id": "rec-bandicam",       "category": "screen_capture", "severity": "warning",  "process": "bdcam.exe" },
  { "id": "rec-sharex",         "category": "screen_capture", "severity": "warning",  "process": "sharex.exe" },
  { "id": "chat-discord",       "category": "messaging",      "severity": "warning",  "process": "discord.exe" },
  { "id": "chat-telegram",      "category": "messaging",      "severity": "warning",  "process": "telegram.exe" },
  { "id": "chat-zalo",          "category": "messaging",      "severity": "warning",  "process": "zalo.exe" },
  { "id": "tool-cheatengine",   "category": "debug_tool",     "severity": "critical", "process": "cheatengine-x86_64.exe" },
  { "id": "tool-processhacker", "category": "debug_tool",     "severity": "warning",  "process": "processhacker.exe" }
]
```

### A.2 Regex thiết bị ảo (không phân biệt hoa/thường)

- Camera: `OBS Virtual Camera|ManyCam|XSplit|Snap Camera|e2eSoft|VCam|DroidCam|Iriun|EpocCam|Camo|NDI Video|Virtual (Camera|Webcam)`
- Micro/âm thanh: `VB-Audio|VoiceMeeter|Virtual Audio Cable|CABLE (Input|Output)|Voicemod|Virtual (Mic|Microphone)`

### A.3 `default_shortcuts.json` (phím bị chặn ở mức hook)

```json
[
  "Alt+Tab", "Alt+Shift+Tab", "Ctrl+Alt+Tab", "Alt+Esc", "Alt+Shift+Esc",
  "Ctrl+Esc", "Ctrl+Shift+Esc", "Alt+F4", "Alt+Space",
  "Win", "Win+*", "Apps", "Shift+F10",
  "PrintScreen", "Alt+PrintScreen",
  "F11", "F12"
]
```
Ghi chú định dạng: `*` nghĩa là bất kỳ phím nào kèm modifier đó; tên phím theo tên chuẩn hoá nội bộ (map từ virtual-key code). Danh sách `blockedKeys` truyền vào init script (11.4) gồm tập con phím trình duyệt: `F12, Ctrl+Shift+I, Ctrl+Shift+J, Ctrl+Shift+C, Ctrl+U, Ctrl+P, Ctrl+S, Ctrl+O, Ctrl+N, Ctrl+T, Ctrl+W, Ctrl+L, F5, Ctrl+R`.
