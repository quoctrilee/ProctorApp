# Decisions Log

Mọi quyết định lệch so với spec hoặc giới hạn đã biết được ghi ở đây theo yêu cầu của spec mục 0 và mục 19.

## Phase 1 – Giới hạn và quyết định đã chốt

### Bảo mật

**[DEC-001] Token lưu trong SQLite ở Phase 1**
- **Lý do**: Cần hỗ trợ recovery sau crash (mục 4). Windows Credential Manager phức tạp hơn và cần thêm crate `keyring`.
- **Phase sau**: Chuyển sang `keyring` / Windows Credential Manager.

**[DEC-002] Hash-chain có giới hạn**
- Hash-chain chỉ làm tăng chi phí giả mạo; không chống được kẻ có toàn quyền máy và quyền chỉnh sửa SQLite.
- Mục đích: server phát hiện event bị xoá/sửa/chèn trong file SQLite.

### Kỹ thuật

**[DEC-003] Multiwebview & Isolation**
- Child webviews `hud` và `exam` được tách biệt rõ ràng.
- `exam` webview hoàn toàn không có Tauri IPC (`__TAURI_INTERNALS__`). Kênh giao tiếp duy nhất là bridge qua `chrome.webview.postMessage` với 128-bit random token, 4KB payload limit, whitelist types và rate-limiting (30 msgs/s).

**[DEC-004] Dev Mode luôn bật trong debug build**
- `cfg!(debug_assertions)` luôn trả `true` trong `cargo dev` / `tauri dev` / debug builds.
- Khi Dev Mode bật: mọi tính năng can thiệp OS (keyboard hook blocking, kiosk topmost, foreground guard) chuyển sang chế độ logging-only, không làm phiền môi trường phát triển.
- Build release cần `PROCTOR_DEV=1` hoặc `--dev` để bật Dev Mode.

**[DEC-005] `dirs-next` thay cho `dirs`**
- Dùng `dirs-next` vì crate `dirs` không còn được maintain tích cực.

**[DEC-006] Milestone Implementation Progress**
- M0: Hoàn tất setup toolchain, Tauri 2, icons, capabilities.
- M1: SQLite schema, migration, outbox queue, atomic transaction hoàn thành.
- M2: Event pipeline, hash chain canonical JSON, SHA-256 test vectors, throttle hoàn thành.
- M3: Session state machine, session repository, WebSocket & HTTP fallback sync service hoàn thành.
- M4: Giao diện React Tailwind v4 (Join, Consent, Preflight, Running, Summary, Recovery, Hud) kết nối đầy đủ Tauri commands và Zustand store.
- M5: Exam window, origin matcher với wildcard, injected init script, postMessage security bridge.
- M6: OS Monitors Windows: focus tracking, toolhelp32 process scanning, EnumDisplayMonitors, clipboard listener, power & session lock notifications qua hidden top-level window.
- M7: Lockdown: WH_KEYBOARD_LL hook với watchdog 10s tự động tháo, kiosk window topmost, foreground guard thread.
- M8: Đóng gói NSIS, icons đầy đủ kích thước, kiểm thử tự động toàn diện.

**[DEC-007] Cấu hình tauri-plugin-single-instance**
- Trong Tauri v2, `tauri-plugin-single-instance` dùng unit type `()` làm config.
- Trong `tauri.conf.json`, không khai báo mục `"single-instance"` dưới `"plugins"` (tránh lỗi `invalid type: map/boolean, expected unit`). Plugin được kích hoạt thông qua `tauri_plugin_single_instance::init(...)` trong `lib.rs`.

## Giới hạn đã biết (mục 19 spec)

1. Môi trường không tin cậy: mọi biện pháp client chỉ tăng chi phí gian lận.
2. AV có thể cảnh báo nhầm keyboard hook; cần ký mã ở phase release.
3. UIPI: cửa sổ quyền cao khiến hook không thấy phím, `terminate` thất bại.
4. Một số trang thi có hành vi riêng trong WebView nhúng; `allowed_origins` do giáo viên khai báo.
5. Privacy: cần tuân thủ quy định bảo vệ dữ liệu cá nhân VN; màn Consent thông báo rõ.
6. Chưa dùng camera/mic ở Phase 1.
