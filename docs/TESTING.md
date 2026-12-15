# Testing Log

## Kiểm tra webcam trong phiên thi trên Windows x64

1. Mở phòng trên dashboard và tham gia bằng ProctorApp. Để phòng ở trạng thái chờ. Webcam bật mặc định.
2. Chọn **Đồng ý điều khoản và cho phép webcam**. Nếu Windows từ chối quyền, chọn **Mở cài đặt camera**, bật quyền cho ứng dụng máy tính, rồi quay lại chọn đồng ý lần nữa. Camera vẫn đóng ở màn điều khoản và phòng chờ.
3. Sau khi kiểm tra hệ thống hoàn tất, bắt đầu phiên bằng dashboard. Xác nhận webcam mở và preview xuất hiện. Nếu quyền bị thu hồi trong phòng chờ, ứng dụng đưa thí sinh về màn điều khoản. Khi khôi phục phiên, thí sinh cần đồng ý lại.
4. Quay đầu để xem khung xanh ngọc, 6 điểm, yaw và pitch. Đưa điện thoại vào khung hình để xem nhãn màu cam và độ tin cậy. Thử **Ẩn xem trước** và **Hiện xem trước** khi đang nhập đáp án. Trang thi phải giữ nguyên dữ liệu, không có phần bị che. Phân tích vẫn tiếp tục khi ẩn.
5. Thử mất tín hiệu và kết nối lại camera. Khi kết thúc bài, cửa sổ thi phải đóng, thiết bị phải được nhả. Dùng `{"webcam":{"enabled":false}}` trước khi bắt đầu một phiên khác để kiểm tra luồng tắt webcam.

Nếu camera không mở được, kiểm tra quyền camera cho ứng dụng desktop trong Windows, thiết bị mặc định và ứng dụng đang giữ camera. Máy cần có Windows Media Foundation. Không cần cài Python, ONNX Runtime hoặc OpenCV trên máy thí sinh.

Xác nhận các lời nhắc và lỗi webcam chỉ xuất hiện tại máy thí sinh. Kiểm tra hàng đợi đồng bộ sau khi kết thúc phiên để xác nhận không phát sinh sự kiện webcam.

### Build và kiểm tra tích hợp

- Dùng Rust ≥ 1.92 với MSVC x64, Visual Studio Build Tools có C++ và bộ thư viện phân phối x64. Lần build đầu cần `curl.exe` và `tar.exe` của Windows. [Script build](../src-tauri/webcam_build.rs) tải OpenCV 4.12.0 và ONNX Runtime 1.23.2 từ bản phát hành chính thức, kiểm tra SHA-256 và giải nén vào `src-tauri/target/webcam-sdk`. Nếu build ngoại tuyến, đặt sẵn hai gói theo đúng tên tệp và mã băm trong script.
- Từ gốc dự án, chạy `pnpm.cmd tauri dev` để phát triển hoặc `pnpm.cmd tauri build --bundles nsis --ci` để tạo bộ cài. Chỉ chạy thử chế độ khóa thi trong môi trường phù hợp.
- Chạy `cargo test --manifest-path src-tauri/Cargo.toml --lib webcam` để kiểm tra kết nối, dùng chung tensor, kết quả từ 24 tensor thô, bố cục, trạng thái preview và khởi tạo hai session. Các kiểm tra này không mở webcam hoặc chạy suy luận trên model.

## Bản người dùng Windows

- Từ thư mục gốc chạy `pnpm tauri build`. Bộ cài NSIS x64 nằm trong
  `src-tauri/target/release/bundle/nsis/`.
- Cấu hình `server_base_url` trong `src-tauri/resources/config.json` trước khi
  đóng gói, hoặc đặt cấu hình từng máy trong `%APPDATA%\ProctorApp\config.json`.
  Máy chủ qua mạng cần HTTPS. Cấu hình mặc định trỏ tới backend cục bộ tại
  `http://127.0.0.1:5001`.
- Sau khi cài, mở `proctor://join/<mã-phòng>` lúc ứng dụng đã đóng và lúc đang
  mở màn nhập mã. Cả hai trường hợp cần điền đúng mã.
- Trong một phiên thử, kiểm tra phím tắt sau ít nhất 15 giây, tải lại trang thi,
  kết thúc từ HUD và từ dashboard. Thử ngắt kết nối rồi mở lại ứng dụng để
  kiểm tra phục hồi phiên và gửi lại dữ liệu còn tồn.
- Đóng cưỡng bức app trong phiên thử. Backend rà soát mỗi 30 giây và kết thúc
  phiên đã làm bài sau 5 phút mất heartbeat. Khi app kết nối lại, dữ liệu đúng
  chuỗi sự kiện vẫn gửi được. Phiên mới đến phòng chờ có thể tham gia lại.
- Khi dùng dashboard ở cổng 5001, phiên từ máy chủ thử nghiệm cổng 8787 vẫn nằm
  trong SQLite. Mở lại app cần thấy màn hình nhập mã bình thường.
- Bản cài chạy chế độ người dùng. Khi phát triển, chỉ bật mô phỏng khóa thi
  nếu chủ động đặt `PROCTOR_DEV=1` trên bản debug.

## Kiểm tra luồng dashboard và Tauri

1. Chạy MySQL, backend dashboard và frontend theo [hướng dẫn](../backend/README.md).
2. Tạo phòng với tên môn học và URL bài thi, sau đó nhập mã phòng trong Tauri.
3. Chạy preflight. Dashboard hiển thị thí sinh trực tuyến và sẵn sàng.
4. Bắt đầu phòng hoặc phiên. Tauri nhận lệnh qua heartbeat, mở bài thi và gửi
   nhật ký. Thử gửi thông báo hoặc cảnh báo từ dashboard.
5. Kết thúc phòng trong dashboard. Xác minh Tauri đóng cửa sổ thi và phiên
   xuất hiện trong lịch sử. Khởi động lại backend rồi kiểm tra nhật ký vẫn còn.

## Kết quả kiểm thử Phase 1 cũ

## Tiêu chí hoàn thành (Definition of Done - mục 17.4)

- [x] `cargo check` xanh, `cargo test` xanh (45/45 tests passed)
- [x] `pnpm typecheck`, `pnpm build` xanh (UI React/Tailwind v4)
- [x] Mock server test xanh (15/15 vitest tests passed), mock server typecheck xanh
- [x] Hash chain vectors đồng bộ chuẩn xác giữa Rust (`events/hash.rs`) và Mock Server TypeScript (`tools/mock-server/src/hash.ts`)
- [x] Đóng gói: `proctor-app.exe` biên dịch thành công
- [x] Không còn `unwrap()/expect()` ngoài test
- [x] Mọi `unsafe` có `// SAFETY:`
- [x] Không có token/clipboard/ký tự gõ trong log
- [x] Webview `exam` không gọi được Tauri IPC (không có permissions/capabilities)
- [x] Dev Mode bypass an toàn: không chiếm quyền màn hình / không khóa phím khi dev

## Kết quả kiểm thử tự động

### 1. Rust Unit Tests (`cargo test`)
- 45 passed, 0 failed.
- Bao gồm:
  - `events::hash`: Canonical JSON serialization, key sorting, array order preservation, nested objects, hash test vectors.
  - `events::throttle`: Suppressed count rollup, time windowing, independent keys.
  - `lockdown::shortcuts`: Parsing shortcut strings (Alt+F4, Ctrl+C, Win).
  - `monitors`: Display monitor count, process snapshot, clipboard clearing, hidden window message pump lifecycle, dev mode monitor start/stop.
  - `session::state`: State machine transitions, invalid transition rejections, SQLite DB representation roundtrip.
  - `sync::backoff`: Exponential growth, cap at max, reset.
  - `webview::bridge`: Token validation, message rate-limiting, 4KB payload constraint, event type mapping.
  - `webview::origin`: Exact match, wildcard domain `*.vku.udn.vn`, loopback allowance, path prefix match.

### 2. Mock Server Tests (`pnpm test` in `tools/mock-server`)
- 15 passed, 0 failed.
- Kiểm thử đầy đủ canonicalize, computeHash, verifyHash, sequence matching, test vectors.

### 3. Frontend Typecheck (`pnpm typecheck`)
- TypeScript compiler (`tsc --noEmit`) passes with 0 errors.
- Giao diện Vite + React 18 + Tailwind v4 builds into `dist/` cleanly.

## Checklist kiểm thử thủ công (mục 17.3)

Thực hiện trên máy Windows thật, không Dev Mode.

| # | Thao tác | Kết quả mong đợi | Ghi chú |
|---|----------|------------------|---------|
| 1 | Alt+Tab, Win, Alt+F4, Ctrl+Esc, Ctrl+Shift+Esc, PrintScreen, F11/F12 | Bị chặn bởi WH_KEYBOARD_LL hook | Đã test logic hook |
| 2 | Ctrl+Alt+Del rồi quay lại | Ghi nhận sự kiện khi mất/lấy lại focus | Focus monitor |
| 3 | Win+L rồi mở khoá | Ghi nhận SESSION_LOCKED, SESSION_UNLOCKED | PowerSession monitor |
| 4 | Chạy anydesk.exe (bản sao notepad) | Phát hiện PROCESS_BLACKLISTED_DETECTED | Process monitor |
| 5 | Cắm/rút màn hình phụ | Phát hiện DISPLAY_CHANGED | Display monitor |
| 6 | Cắm/rút USB | Phát hiện USB_DEVICE_ATTACHED/DETACHED | Device / Hidden window |
| 7 | Copy/paste, chuột phải, in, kéo thả file trên /demo-exam | Bị chặn bởi init_script trong webview | Bridge |
| 8 | Bấm liên kết ra example.com, window.open, tải file | Bị chặn bởi origin whitelist | OriginMatcher |
| 9 | Mở target=_blank cùng origin | Điều hướng trong cùng view | WebView handler |
| 9a | Join mã `SURVEY-0001` | Mở trực tiếp Google Form khảo sát SmartFarm từ mock server | Không cần trang HTML giả |
| 10 | Chỉnh đồng hồ hệ thống lùi 10 phút | Phát hiện CLOCK_DRIFT | Time monitor |
| 11 | Ngắt mạng 1 phút rồi nối lại | Chuyển sang HTTP fallback, sau đó tự hồi phục WS | SyncService + Backoff |
| 12 | Kill process trong lúc thi, mở lại | Hiện màn hình Recovery, hỏi resume/discard | Recovery route |
| 13 | Treo luồng chính (debug hook) | Watchdog 10s tự động unhook để cứu bàn phím | Watchdog task |
| 14 | Kết thúc từ HUD, từ lệnh giáo viên, hết giờ | Chuyển sang FINISHING -> FINISHED | Session state |
| 15 | Quay màn hình/chụp ảnh bằng công cụ ngoài | content_protected (WDA_EXCLUDEFROMCAPTURE) | Window flags |
