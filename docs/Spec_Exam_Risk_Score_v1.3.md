# Spec: Hệ thống điểm rủi ro và mức rà soát (Exam Risk Score)

**Trạng thái:** Bản nháp v1.3 · **Phạm vi:** ứng dụng thi (Tauri/WebView2) + backend + giao diện admin

**Thay đổi ở v1.1:** `audio_speech` và `usb` chuyển lên nhóm A (hard flag, tăng điểm); thêm mục 6 và 12; thêm trần tín hiệu AI; sửa số liệu mâu thuẫn; thêm heartbeat; mục 11 chuyển sang server riêng + SSE.

**Thay đổi ở v1.2:** luật webcam theo model phát hiện người, điện thoại, laptop, sách; thêm mục 13 (lưu bằng chứng audio và ảnh).

**Thay đổi ở v1.3:** ngừng lưu ảnh/audio mới khi bài đã lên 🔴 (mục 13.1).

## 1. Tổng quan

### 1.1 Mục tiêu

Từ các sự kiện giám sát của một phiên thi, hệ thống tính **điểm rủi ro** và gán **một trong 3 mức rà soát** (🟢 / 🟡 / 🔴) để admin quyết định có rà soát thủ công bài đó hay không.

### 1.2 Nguyên tắc

1. Điểm chỉ dùng để **ưu tiên hàng đợi rà soát của người**. Hệ thống không kết luận gian lận và không tự xử phạt.
2. Mỗi luật có thể **bật/tắt** admin đặt trước kỳ thi.
3. Tín hiệu xác định (phiên từ xa, tiến trình cấm, màn hình mới, thiết bị USB) đáng tin hơn tín hiệu AI từ webcam/âm thanh. Tín hiệu AI, dù đơn lẻ hay cộng lại, **không được tự đẩy bài lên 🔴** (bước 9, mục 6).
4. Mỗi luật có **trần điểm** để một hành vi lặp lại không lấn át các tín hiệu khác.
5. **Lưu sự kiện thô kể cả khi luật tắt.** Cho phép chấm lại sau thi, mọi lần chấm đều có phiên bản và có thể giải trình.
6. Mức 🟢 vẫn được lấy mẫu ngẫu nhiên để kiểm tra bỏ sót.

### 1.3 Ngoài phạm vi

- Tự động xử phạt, tự động hủy bài thi.
- Thay đổi cách các monitor phát hiện sự kiện (đã có sẵn).
- Nhận diện danh tính hoặc phân tích nhân khẩu học thí sinh.

### 1.4 Thuật ngữ

| Thuật ngữ | Nghĩa |
| --- | --- |
| Sự kiện (event) | Bản ghi từ monitor, ví dụ `app.focus.lost`. |
| Episode | Một đợt liên tục của cùng loại sự kiện, có thời điểm bắt đầu, kết thúc và thời lượng. |
| Luật (rule) | Đơn vị cấu hình gồm một hoặc nhiều loại sự kiện, có bật/tắt, trọng số, điểm gốc, trần gốc. |
| Nhóm tín hiệu (group) | Nhóm các luật cùng nguồn, dùng cho quy tắc "≥4 nhóm" và trần webcam. |
| Trọng số (weight) | Số nhân của admin. `0` = tắt, `1` = điểm gốc, `2` = gấp đôi. |
| Trần gốc | Điểm tối đa một luật được đóng góp, trước khi nhân trọng số. |
| Hard flag | Luật mà một khi có tín hiệu thì bài tối thiểu phải ở mức 🟡. |
| Score run | Một lần chấm điểm một phiên với một cấu hình cụ thể. |

## 2. Luồng tổng thể

```
sự kiện thô → chuẩn hóa thành episode (dedupe) → luật 
  → trần từng luật → trần nhóm webcam → cộng tổng
  → (tùy chọn) điểm tổ hợp → ngưỡng → luật nâng/hạ mức
  → mức rà soát (🟢/🟡/🔴) + chỉ báo chất lượng dữ liệu
```

Ba mức rà soát là **kết quả** sau khi có tổng điểm. Trọng số là **cấu hình** đầu vào. Hai khái niệm này độc lập.

## 3. Cấu hình kỳ thi

### 3.1 Các tham số

| Tham số | Mặc định | Ghi chú |
| --- | --- | --- |
| `rules[id].enabled` | theo bảng 4 | Tắt thì không tính điểm. |
| `rules[id].weight` | 1 | Số thực từ 0 đến 5, bước 0,5. `0` tương đương tắt. |
| `thresholds.review` (T1) | 30 | Từ T1 trở lên là 🟡. |
| `thresholds.mandatory` (T2) | 70 | Từ T2 trở lên là 🔴. Bắt buộc T2 > T1. |
| `webcam_group_cap` | 60 | Trần tổng cho nhóm webcam, nhân với trọng số lớn nhất trong các luật webcam đang bật. |
| `ai_group_cap` | 60 | Trần tổng cho mọi tín hiệu AI (webcam + âm thanh), không nhân trọng số. |
| `min_non_ai_score_for_red` | 30 | Điểm tối thiểu từ tín hiệu không phải AI để bài được lên 🔴. |
| `stop_evidence_at_red` | true | Ngừng lưu ảnh/audio mới khi phiên đã lên 🔴 (mục 13.1). |
| `correlation_enabled` | false (MVP) | Bật điểm cộng tổ hợp (mục 7). |
| `random_sample_rate` | 3% | Tỷ lệ bài 🟢 đưa vào hàng đợi kiểm tra ngẫu nhiên (khoảng 2–5%). |
| `repeat_hard_flag_count` | 2 | Số episode hard flag được coi là "lặp lại". |
| `long_hard_flag_seconds` | 60 | Thời lượng hard flag được coi là "kéo dài". |

### 3.2 Ràng buộc

- Luật phụ thuộc policy (webcam, mic, USB, kiểm tra toàn vẹn thời gian) **tự vô hiệu** nếu tính năng tương ứng tắt trong policy. UI hiển thị mờ kèm lý do.
- Cấu hình được **chốt (snapshot)** khi kỳ thi bắt đầu và gắn vào mọi phiên của kỳ thi. Không sửa giữa chừng.
- Sau thi, admin có thể **chấm lại** với cấu hình khác (mục 9).

### 3.3 Cấu hình mẫu

```json
{
  "exam_id": "EXAM-2026-001",
  "config_version": 1,
  "thresholds": { "review": 30, "mandatory": 70 },
  "webcam_group_cap": 60,
  "ai_group_cap": 60,
  "min_non_ai_score_for_red": 30,
  "stop_evidence_at_red": true,
  "correlation_enabled": false,
  "random_sample_rate": 0.03,
  "rules": {
    "remote_session":    { "enabled": true,  "weight": 2 },
    "blocked_process":   { "enabled": true,  "weight": 2 },
    "monitor_added":     { "enabled": true,  "weight": 1 },
    "webcam_phone":      { "enabled": true,  "weight": 1 },
    "webcam_multi_person": { "enabled": true,  "weight": 1 },
    "webcam_laptop":     { "enabled": true,  "weight": 1 },
    "webcam_book":       { "enabled": true,  "weight": 1 },
    "audio_speech":      { "enabled": true,  "weight": 1 },
    "focus_lost":        { "enabled": true,  "weight": 1 },
    "usb":               { "enabled": true,  "weight": 1 },
    "clipboard_blocked": { "enabled": true,  "weight": 1 }
  }
}
```

Luật không liệt kê dùng giá trị mặc định ở bảng 4.

## 4. Danh mục luật và điểm gốc

Điểm của luật = `min(trần_gốc × weight, Σ điểm_episode × weight)`.

### 4.1 Nhóm A: nghiêm trọng

| Luật (id) | Sự kiện | Điểm gốc | Trần gốc | Nhóm | Hard flag |
| --- | --- | --- | --- | --- | --- |
| `remote_session` | `REMOTE_SESSION_DETECTED` | 70 | 70 | system | ✅ |
| `blocked_process` | `process.blacklisted` | 50 cho tiến trình đầu, +20 cho mỗi tiến trình khác, +20 nếu có tiến trình tồn tại liên tục >5 phút | 70 | process | ✅ |
| `monitor_added` | `monitor.added` | 40 mỗi lần | 80 | display | ✅ |
| `time_changed` | `SYSTEM_TIME_CHANGED` | 25 | 50 | system |  |
| `monitor_failed` | `MONITOR_FAILED` | 20 mỗi monitor | 40 | system |  |
| `usb` | `USB_DEVICE_ATTACHED` | 40 mỗi lần cắm | 70 | device | ✅ |
| `audio_speech` | `AUDIO_SPEECH_DETECTED` (tín hiệu AI) | 30 mỗi đoạn, 40 nếu >5s | 60 | audio | ✅ |

`usb` và `audio_speech` phụ thuộc policy (mục 3.2). `audio_speech` là hard flag (tối thiểu 🟡) nhưng vẫn chịu `ai_group_cap` và không được dùng để nâng lên 🔴.

### 4.2 Nhóm webcam (nhóm `webcam`, có trần tổng riêng)

| Luật (id) | Điều kiện (model phát hiện) | Điểm gốc | Trần gốc | Lưu ảnh |
| --- | --- | --- | --- | --- |
| `webcam_phone` | Điện thoại | 30 mỗi episode | 60 | Có |
| `webcam_multi_person` | Từ 2 người trở lên | 30 mỗi episode | 60 | Có |
| `webcam_laptop` | Laptop | 30 mỗi episode | 60 | Có |
| `webcam_book` | Sách (tắt nếu thi mở tài liệu) | 20 mỗi episode | 40 | Có |
| `webcam_no_person` | Không có người, kéo dài >3 giây | 10 mỗi episode | 30 | Không |
| `webcam_signal_lost` | Mất tín hiệu webcam | 10 mỗi episode, +5 nếu >30 giây | 40 | Không |

Với các luật phát hiện vật và nhiều người: chỉ tạo episode khi phát hiện ở ≥70% khung hình trong 3 giây. Tổng nhóm webcam bị chặn bởi `webcam_group_cap`.

### 4.3 Nhóm B: trung bình

| Luật (id) | Sự kiện | Điểm gốc | Trần gốc | Nhóm |
| --- | --- | --- | --- | --- |
| `focus_lost` | `app.focus.lost`, `WEBVIEW_VISIBILITY_CHANGED` (ẩn) | <5s: 2 · 5–30s: 5 · >30s: 10 | 30 | focus |
| `power_suspend` | `power.suspend` | 10, +5 nếu ngủ >60s | 30 | system |
| `session_locked` | `session.locked` | 10 | 20 | system |
| `print_attempt` | `PRINT_ATTEMPT` | 10 | 20 | blocked |
| `screenshot_keys` | `SHORTCUT_BLOCKED` với Print Screen, F12 | 8 | 24 | blocked |
| `shortcut_blocked` | `SHORTCUT_BLOCKED` khác (Alt+Tab, Win, Alt+F4, F11...) | 3 | 15 | blocked |
| `clipboard_blocked` | `CLIPBOARD_BLOCKED` | 4 | 20 | blocked |
| `navigation_blocked` | `NAVIGATION_BLOCKED` | 5 | 20 | blocked |
| `window_open_blocked` | `WINDOW_OPEN_BLOCKED` | 5 | 20 | blocked |
| `download_blocked` | `DOWNLOAD_BLOCKED` | 5 | 15 | blocked |
| `file_drop_blocked` | `FILE_DROP_BLOCKED` | 5 | 15 | blocked |

### 4.4 Nhóm C: thấp (dễ dương tính giả)

| Luật (id) | Sự kiện | Điểm gốc | Trần gốc | Nhóm |
| --- | --- | --- | --- | --- |
| `mouse_left` | `MOUSE_LEFT_WINDOW` | <3s: 1 · 3–15s: 3 · >15s: 6 | 15 | input |
| `input_anomaly` | `INPUT_ANOMALY` | 3 | 15 | input |
| `permission_denied` | `PERMISSION_DENIED` | 2 | 6 | blocked |
| `clipboard_change` | `clipboard.change` | 1 | 5 | blocked |
| `context_menu_blocked` | `CONTEXT_MENU_BLOCKED` | 1 | 5 | blocked |
| `drag_drop_blocked` | `DRAG_START_BLOCKED`, `DROP_BLOCKED` | 1 | 5 | blocked |
| `preflight_clock_skew` | Preflight `clock_integrity` lệch ≥60s | 5 | 5 | system |

### 4.5 Không tính điểm (chỉ hiển thị trên timeline)

`monitor.count` ban đầu, `session.unlocked`, `power.resume`, `USB_DEVICE_DETACHED`, `EXAM_PAGE_LOADED`, `WEBVIEW_NAVIGATED`.

### 4.6 Giá trị mặc định bật/tắt

Tất cả luật bật mặc định, trừ luật phụ thuộc policy đang tắt. Điểm gốc và trần gốc là **điểm khởi đầu**, phải hiệu chỉnh bằng dữ liệu thật (mục 12).

## 5. Chuẩn hóa sự kiện thành episode

1. **Dedupe:** `app.focus.lost` và `WEBVIEW_VISIBILITY_CHANGED` xảy ra trong cửa sổ 3 giây tính là một episode `focus_lost`.
2. **Gộp episode:** hai sự kiện cùng loại cách nhau ≤2 giây gộp thành một episode. Thời lượng = từ bắt đầu đến kết thúc.
3. **Episode chưa kết thúc** khi phiên đóng (ví dụ mất focus đến lúc nộp bài): thời lượng tính đến thời điểm kết thúc phiên.
4. **`SHORTCUT_BLOCKED`:** phân loại theo tổ hợp phím vào `screenshot_keys` hoặc `shortcut_blocked`.
5. **`process.blacklisted`:** mỗi tên tiến trình tính một lần cho lần phát hiện đầu. Quét lặp lại không cộng lại. Nếu cùng tiến trình xuất hiện liên tục >5 phút thì cộng thêm 20 một lần.
6. **Webcam:** chỉ tạo episode khi kéo dài trên ngưỡng thời gian ở mục 4.2.
7. Sự kiện luôn được lưu thô, bất kể luật bật hay tắt.
8. **Thời gian:** mỗi sự kiện có `event_id`, đồng hồ đơn điệu của client (`client_mono_ms`) và giờ nhận của server. Thời lượng và thứ tự trong phiên tính theo đồng hồ đơn điệu, neo với giờ server; app khởi động lại thì neo lại.

## 6. Thuật toán chấm điểm và xếp mức

*Mục đề xuất mới, cần bạn duyệt.* Luật **AI** gồm `audio_speech` và nhóm `webcam`; còn lại là **không AI**.

1. Chuẩn hóa sự kiện thành episode (mục 5).
2. Tính điểm từng luật đang bật: tổng điểm episode × trọng số.
3. Chặn theo trần luật: trần gốc × trọng số.
4. Chặn tổng nhóm webcam bằng `webcam_group_cap` (nhân trọng số lớn nhất của luật webcam đang bật).
5. Chặn tổng điểm AI (webcam sau bước 4 + âm thanh) bằng `ai_group_cap`.
6. Tổng = điểm không AI + điểm AI + điểm tổ hợp (nếu bật).
7. Xếp mức theo ngưỡng: ≥T2 là 🔴, ≥T1 là 🟡, còn lại 🟢.
8. Nâng mức:
   - Có hard flag, hoặc có điểm từ ≥4 nhóm tín hiệu: tối thiểu 🟡.
   - Một hard flag không AI lặp lại đủ `repeat_hard_flag_count` episode, hoặc kéo dài ≥ `long_hard_flag_seconds`: 🔴.
9. Chặn AI: nếu điểm không AI (sau trần) < `min_non_ai_score_for_red` thì mức tối đa là 🟡.
10. Ghi lại điểm, mức, lý do (từng luật và từng bước đổi mức).

Luật tắt hoặc trọng số `0` không tạo điểm, hard flag hay nhóm tín hiệu.

## 7. Điểm cộng khi tín hiệu trùng nhau (giai đoạn 2, mặc định tắt)

Cửa sổ 30 giây. Chỉ áp dụng khi **cả hai** luật thành phần đang bật. Điểm cố định, không nhân trọng số.

| Tổ hợp | Cộng thêm |
| --- | --- |
| `focus_lost` hoặc phím tắt bị chặn + `clipboard_change` | +10 |
| `audio_speech` + (`webcam_no_person` hoặc `webcam_multi_person`) | +10 |
| `webcam_phone` + (`audio_speech` hoặc `webcam_no_person`) | +10 |
| `monitor_added` + `focus_lost` | +15 |
| ≥5 thao tác bị chặn trong 60 giây | +10 |

Mỗi tổ hợp chỉ cộng một lần cho mỗi lần xảy ra. Tổ hợp chỉ gồm tín hiệu webcam và audio **vẫn chịu** quy tắc chặn AI ở bước 9, mục 6.

Lý do để mặc định tắt: đây là phần phức tạp nhất và cần dữ liệu thật để biết có thực sự cải thiện độ chính xác hay không.

## 8. Chỉ báo chất lượng dữ liệu (tách riêng khỏi điểm)

Chỉ báo này **không đổi mức rà soát**, nhưng hiển thị cạnh mức để admin biết kết quả có đáng tin không.

**Tính toán:** `coverage = thời gian mọi monitor bắt buộc hoạt động / thời lượng phiên`. Khoảng trống gồm: máy ngủ, khóa phiên, mất webcam (nếu bật), mic không hoạt động (nếu bật), mất heartbeat, `MONITOR_FAILED`, ứng dụng bị đóng bất thường.

| Coverage | Nhãn |
| --- | --- |
| ≥95% | Tốt |
| 80–95% | Trung bình |
| <80% | Kém |

Quy tắc bổ sung:

- Bài 🟢 có dữ liệu **Kém** được tự động đưa vào hàng đợi kiểm tra (không phụ thuộc tỷ lệ lấy mẫu ngẫu nhiên).
- Timeline hiển thị các khoảng trống bằng nhãn riêng.

## 9. Snapshot, chấm lại và phiên bản

- Khi kỳ thi bắt đầu, lưu `exam_config_snapshot` (bất biến).
- Mỗi lần chấm điểm tạo một **score run** gồm: `run_id`, `session_id`, `config_version`, `config_json`, `created_by`, `created_at`, kết quả (điểm, mức, lý do, chất lượng dữ liệu).
- Lần chấm tự động đầu tiên ngay sau khi phiên kết thúc dùng cấu hình snapshot.
- Admin có thể tạo **cấu hình chấm lại**, chạy trên toàn bộ phiên của kỳ thi hoặc một phần. Hệ thống hiển thị trước phân bố 🟢🟡🔴 mới so với phân bố cũ trước khi xác nhận.
- Một score run được đánh dấu **current** để hiển thị. Các run cũ giữ nguyên, không xóa.
- Quyết định rà soát đã nhập gắn với `run_id` nó dựa trên.

## 10. Giao diện admin

### 10.1 Cấu hình kỳ thi

- Bảng luật: bật/tắt, tag "phụ thuộc policy".

### 10.2 Danh sách bài thi

- Cột: thí sinh, điểm, mức (màu). Bấm vào một dòng để xổ xuống danh sách sự kiện.
- Lọc theo mức, trạng thái, chất lượng dữ liệu. Sắp xếp theo điểm. Hàng đợi "lấy mẫu ngẫu nhiên" hiển thị riêng.

### 10.3 Chi tiết bài thi

- Điểm và mức, lý do đóng góp (từng luật: số episode, điểm sau trần, trọng số áp dụng).
- Timeline sự kiện gắn ảnh/âm thanh bằng chứng, khoảng trống giám sát được tô riêng.

## 11. Dashboard thời gian thực (server riêng + SSE)

Server riêng nhận sự kiện, chấm điểm và đẩy lên dashboard bằng SSE. Supabase dùng làm PostgreSQL (và Auth, Storage nếu cần). Không dùng Supabase Realtime.

### 11.1 Kiến trúc

```
App thi ──lô 2–3s──> Server ──insert theo lô──> Supabase Postgres
                       │ state từng phiên trong RAM → chấm điểm
                       └──SSE, gom 1s──> Dashboard
```

Yêu cầu: **một instance server chạy liên tục**. Nhiều instance cần thêm pub/sub (ví dụ Redis).

### 11.2 Luồng xử lý

1. App gửi lô sự kiện kèm `event_id`; sự kiện hard flag gửi ngay. App giữ hàng đợi cục bộ đến khi server trả OK.
2. Server xác thực phiên, insert vào `session_event` (`on conflict do nothing`), ghi xong mới trả OK.
3. Server cập nhật state trong RAM và chấm theo mục 6. Chỉ đọc lại toàn bộ sự kiện từ DB khi khởi động lại.
4. Server upsert `session_score_live` (tăng `version`), tối đa 1 lần mỗi giây mỗi phiên.
5. Mỗi giây gửi một gói các phiên đã đổi; cảnh báo hard flag mới hoặc chuyển 🔴 gửi ngay.
6. Khi dashboard kết nối hoặc nối lại, server gửi snapshot toàn kỳ thi rồi mới gửi thay đổi.
7. Khi admin mở một phiên, tải 50 sự kiện mới nhất qua API, rồi nhận sự kiện mới của phiên đó qua stream.
8. App gửi heartbeat mỗi 15 giây. Quá 45 giây không nhận được thì đánh dấu mất kết nối. Vài giây một lần, server tính lại episode đang diễn ra.
9. Kết thúc phiên: chạy score run chính thức (mục 9), đặt `provisional = false`.

### 11.3 Bảo mật

- Endpoint stream kiểm tra admin được phân công kỳ thi. Dùng cookie, hoặc đọc stream bằng `fetch` nếu dùng header `Authorization`.
- Thí sinh chỉ gửi được sự kiện cho phiên của mình.
- Khóa service role chỉ nằm ở server. Bật RLS trên các bảng, không cấp quyền cho client.
- Dùng HTTPS với HTTP/2; tắt buffering ở reverse proxy cho endpoint stream.

### 11.4 Bảng `session_score_live`

| Cột | Kiểu | Ghi chú |
| --- | --- | --- |
| `session_id` | uuid, khóa chính |  |
| `exam_id` | uuid | Index `(exam_id, total_score DESC)` |
| `total_score` | numeric |  |
| `level` | smallint | 0 = 🟢, 1 = 🟡, 2 = 🔴 |
| `hard_flags`, `groups_triggered` | text\[\] |  |
| `top_reasons` | jsonb | 3 lý do đóng góp nhiều nhất |
| `data_quality` | jsonb | Coverage và nhãn (mục 8) |
| `provisional` | boolean | `true` khi phiên chưa kết thúc |
| `version` | integer | Dashboard bỏ qua bản cũ hơn |
| `updated_at` | timestamptz |  |

### 11.5 Giao diện dashboard (React)

- Vá từng dòng theo `version`; vẽ lại tối đa 1 lần mỗi giây; cuộn ảo khi vượt vài trăm dòng.
- Bộ đếm theo 3 mức, nhãn "tạm thời" cho phiên đang thi.
- Cảnh báo (toast, âm thanh tùy chọn) và chỉ báo trạng thái kết nối.

### 11.6 Hạn mức Supabase Free cần theo dõi

Database 500 MB, egress 5 GB, Storage 1 GB; project bị tạm dừng sau 1 tuần không hoạt động và không có backup tự động. Ảnh/âm thanh bằng chứng để ở Storage, có lịch xóa. Nên cân nhắc gói Pro cho kỳ thi thật.

### 11.7 Kiểm thử

| # | Kịch bản | Kỳ vọng |
| --- | --- | --- |
| 1 | Sự kiện làm đổi mức 🟢 sang 🔴 | Dashboard cập nhật dưới 3 giây, có cảnh báo |
| 2 | 100 sự kiện trong 1 giây của một phiên | Gom thành tối đa 1 bản cập nhật mỗi giây |
| 3 | Dashboard mất kết nối 60 giây | Nhận snapshot mới, đúng trạng thái |
| 4 | App thi mất mạng rồi gửi bù | Không trùng, không mất, thời lượng đúng |
| 5 | Server khởi động lại giữa ca | Dựng lại state từ DB |
| 6 | Admin không được phân công mở stream | Bị từ chối |
| 7 | Chỉ có tín hiệu webcam và âm thanh | Tối đa 🟡 |
| 8 | Cắm USB 2 lần | 🔴 |

## 12. Hiệu chỉnh và công bằng

- Trước kỳ thi thật, chạy thi thử, gán nhãn thủ công và so với mức hệ thống để chỉnh điểm, trần, ngưỡng.
- Theo dõi tỷ lệ dương tính giả từng luật, nhất là `audio_speech` (tiếng ồn) và `usb` (chuột, tai nghe cắm lại).
- Đặt ngưỡng confidence riêng cho từng lớp vật thể; kiểm tra nhầm lẫn của `webcam_book`, `webcam_laptop` và độ chính xác theo điều kiện ánh sáng.

## 13. Lưu trữ bằng chứng (audio và ảnh)

### 13.1 Nguyên tắc

Chỉ lưu khi có vi phạm. File nằm trong bucket **private** của Supabase Storage, database chỉ giữ metadata. Sự kiện gửi trước, file gửi sau.

**Ngừng lưu khi lên 🔴** (`stop_evidence_at_red`):

- Khi phiên đạt mức 🔴 (điểm ≥T2 hoặc bị nâng mức, sau bước 9 mục 6), server trả `capture_evidence: false`; app không tạo ảnh/clip mới.
- Sự kiện vẫn ghi và chấm điểm như bình thường.
- File đã tạo trước đó, gồm cả clip đang ghi dở, vẫn được lưu và upload.
- Server từ chối cấp URL cho bằng chứng phát sinh sau thời điểm lên 🔴. Timeline ghi rõ "không lưu bằng chứng vì đã lên 🔴".

### 13.2 Ảnh

- Lưu 1 ảnh có confidence cao nhất mỗi episode, JPEG 640×480 (~40 KB).
- Vật vẫn còn trong khung thì không lưu thêm. Mỗi loại nghỉ 60 giây sau khi episode kết thúc trước khi tính episode mới.
- Ảnh lưu không vẽ khung; dashboard tự vẽ từ `bbox`.

### 13.3 Audio

Phát hiện bằng Silero VAD v5 (cửa sổ 512 mẫu ở 16 kHz, ngưỡng 0,6).

| Tham số | Giá trị |
| --- | --- |
| Kích hoạt | Nói liên tục ≥3 giây, hoặc cộng dồn ≥5 giây trong 30 giây |
| Bộ đệm vòng | 30 giây PCM trong RAM |
| Pre-roll | 2 giây; nếu do cộng dồn thì lấy các đoạn có tiếng nói trong 30 giây, mỗi đoạn đệm 1 giây |
| Kết thúc episode | Im lặng liên tục 5 giây |
| Định dạng | Ogg/Opus mono 16 kHz, 24 kbps |
| Độ dài clip tối đa | 30 giây (~90 KB) |
| Giới hạn | 10 clip mỗi phiên; vượt quá vẫn ghi sự kiện |

Nói tiếp sau khi clip đủ 30 giây chỉ cập nhật `duration_ms`. Sự kiện gửi ngay khi kích hoạt kèm `clip_id`, rồi cập nhật `duration_ms`, `sha256`, `storage_path` khi kết thúc; chỉ tính là một episode. Điểm theo mục 4.1.

### 13.4 Upload

1. Tính SHA-256, ghi file vào hàng đợi mã hóa trên máy thí sinh.
2. Xin signed upload URL từ server (server kiểm quyền theo phiên).
3. Upload thẳng lên Storage, mỗi máy một file một lúc, lỗi thì thử lại với khoảng chờ tăng dần.
4. Server kiểm hash và kích thước, đặt `status = verified`; app xóa file cục bộ.

### 13.5 Bảng `evidence`

`id`, `session_id`, `event_id`, `type` (`image`/`audio`), `storage_path` (`exam_id/session_id/event_id.ext`), `captured_at`, `duration_ms`, `size_bytes`, `sha256`, `label`, `confidence`, `bbox`, `model_version`, `status`, `delete_after`.

### 13.6 Truy cập, thời hạn và quyền riêng tư

- Admin được phân công mới xem được, qua signed URL có hạn vài phút; chỉ tải khi bấm xem/nghe; ghi log truy cập.
- Xóa qua Storage API sau 30 ngày nếu không có khiếu nại (giá trị đề xuất).
- Lấy sự đồng ý rõ ràng trước khi thi, nêu rõ ảnh và audio được tải lên server.
- Cần pháp chế rà soát theo Luật Bảo vệ dữ liệu cá nhân và Nghị định 356/2025, kể cả việc lưu dữ liệu ngoài Việt Nam.

### 13.7 Kiểm thử

| Kịch bản | Kỳ vọng |
| --- | --- |
| Điện thoại nằm trong khung 5 phút | 1 episode, 1 ảnh |
| Nói chuyện liên tục 2 phút | 1 episode, 1 clip 30 giây, đúng `duration_ms` |
| Mất mạng khi có vi phạm | File gửi bù sau khi nối lại, hash khớp |
| Admin không được phân công xin URL | Bị từ chối |
| Vi phạm mới sau khi phiên đã 🔴 | Có sự kiện, không có file mới |

## 14. Câu hỏi mở

1. Số thí sinh và admin đồng thời tối đa?
2. Server dùng ngôn ngữ gì, triển khai ở đâu?
3. Admin và thí sinh đăng nhập bằng gì?
4. Có whitelist thiết bị USB (chuột, bàn phím, tai nghe) không?
