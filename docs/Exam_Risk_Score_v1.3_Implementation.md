# Điểm rà soát trong ProctorApp

## Luật chấm 1.4.0

Tổng điểm bằng tổng các dòng tín hiệu. Hệ thống vẫn gộp sự kiện lặp và giới hạn điểm riêng cho từng loại. Đã bỏ trần chung của webcam và trần gộp webcam với micro, kể cả khi phòng đã lưu cấu hình 1.3. Điểm là chỉ số ưu tiên rà soát và có thể vượt 100.

Khi cả điện thoại và tiếng nói đều được tính điểm trong cùng phiên, tổng đạt ngưỡng Đỏ (mặc định 70) sẽ vào hàng đợi bắt buộc rà soát ngay cả khi chưa có 30 điểm ngoài AI. Hai tín hiệu có thể xuất hiện vào các thời điểm khác nhau. Các trường hợp khác vẫn áp dụng điều kiện tối thiểu về điểm ngoài AI.

Ví dụ, hai đợt điện thoại được 60 điểm, một đợt tiếng nói trên 5 giây được 40 điểm và một lần mất webcam ngắn được 10 điểm. Tổng là **110 điểm, mức Đỏ**. Một đợt điện thoại 30 điểm và tiếng nói 30 điểm vẫn ở mức Vàng.

Các lần chấm cũ giữ nguyên điểm, mức và quyết định đã lưu. Khi chọn một thí sinh đã thi xong, **Xem trước chấm lại** mặc định chỉ xem phiên đó và hiển thị cả điểm lẫn mức trước và sau. Chỉ thao tác **Xác nhận chấm lại** mới ghi lần chấm mới.

## Cách dùng

Trang **Tổng quan** chỉ gọi API thống kê, gồm số liệu toàn bộ phòng của giảng viên và biểu đồ 7 ngày. Vào **Phòng thi**, chọn một phòng rồi bấm tên thí sinh để mở nhật ký ngay dưới dòng tương ứng. Bấm lại để thu gọn. Mục **Vi phạm và cảnh báo** cho phép lọc theo loại sự kiện. Mục **Điểm và rà soát** giải thích cách chấm. Với phiên đang hoạt động, dùng **Quản lý phiên** để gửi thông báo hoặc kết thúc phiên.

1. Chọn **Tạo phòng thi**, nhập môn và đường dẫn, bấm **Tiếp tục · Quy tắc giám sát**. Bật hoặc tắt các chức năng áp dụng chung cho phòng. Có thể sửa khi phòng còn chờ và chưa có ai tham gia. Trong phòng, mở **Quy tắc giám sát** để xem lại. Hệ thống quản lý cấu hình chấm điểm.
2. Khi thi, dashboard ưu tiên Đỏ, Vàng rồi Xanh. Trong cùng mức, điểm cao xếp trước. Nhấn vào bộ đếm để lọc theo mức. Mở **Xem** để xem điểm từng luật, các khoản giảm do trần, lý do thay đổi mức, gián đoạn và nhật ký. Điểm tạm tính có thể thay đổi.
3. Sau khi thi, ghi nhận kết quả rà soát theo từng lần chấm. Mỗi lần chấm lưu một quyết định. Mục **Lịch sử chấm** hiển thị cả quyết định cũ khi chấm lại.
4. Trong phòng, chọn một phiên đã thi xong hoặc toàn bộ phiên đã thi xong, chọn **Xem trước chấm lại**. Chỉ khi xác nhận mới tạo kết quả mới. Nếu đầu vào thay đổi, phải xem trước lại. Phiên cũ chưa có điểm không được tự động chấm hàng loạt khi nâng cấp. Có thể đưa các phiên này vào lần chấm lại.
5. Mức rà soát không tự quyết định kết quả thi. Cần thi thử và đối chiếu với nhận xét của giám thị trước khi dùng ngưỡng mặc định 30/70 cho kỳ thi thật.

## Cài đặt và dữ liệu

Bản cập nhật quy tắc phòng dùng [cột monitoring_policy](Supabase_Monitoring_Policy.sql). Backend tự thêm cột khi khởi động nếu có quyền DDL. Phòng cũ chưa lưu quy tắc dùng mặc định bật cả 10 chức năng cho phiên mới. Khi thí sinh vào lại phòng chờ hoặc ứng dụng nhận quy tắc mới, app yêu cầu xác nhận và kiểm tra lại nếu quy tắc thay đổi. Bài thi đã bắt đầu giữ quy tắc của phiên ban đầu.

Mã nguồn app, backend và dashboard đã có trong cùng kho Git. Trên máy mới, xem [hướng dẫn thiết lập](../backend/README.md) và tạo tệp `.env` riêng cho từng dịch vụ từ `.env.example`. Kiểm tra `GET /api/v1/health` trả `monitoring_policy_version` bằng `1` và `score_algorithm` bằng `1.4.0`. Dashboard kiểm tra phiên bản trước khi lưu và đối chiếu cả 10 công tắc với dữ liệu máy chủ trả về.

### Kiểm tra đồng bộ quy tắc

- Tạo phòng, tắt micro, webcam và đồng hồ hệ thống. Cuộn đến cuối danh sách để kiểm tra từng công tắc rồi lưu. Mở chi tiết phòng và kiểm tra có 7/10 chức năng được bật.
- Vào phòng từ app. Kiểm tra thông báo về webcam và micro. Danh sách kiểm tra trước thi chỉ liệt kê các mục áp dụng. Các kiểm tra bắt buộc gồm kết nối, WebView2, phiên bản Windows và Remote Desktop.
- **Chống chụp màn hình** điều khiển bảo vệ nội dung cửa sổ. Khi bật thêm **Phím tắt hệ thống**, app chặn Print Screen. Tắt chống chụp cho phép phím Print Screen đi qua. Phím Windows và Alt+Tab vẫn chịu quy tắc phím tắt hệ thống. Quy tắc trong trang thi như chặn F12 vẫn áp dụng.
- Bản chấm 1.3.1 bỏ qua sự kiện Print Screen, bộ nhớ tạm, phím tắt Windows và lỗi bộ giám sát tương ứng khi quy tắc liên quan bị tắt. Nhật ký gốc và điểm đã lưu vẫn được giữ. Dùng **Xem trước chấm lại** để đối chiếu trước khi quyết định chấm lại phiên cũ.

- Backend dùng PostgreSQL và Sequelize như trước. Khi khởi động, `connectDB` tạo bảng `score_runs`, thêm các cột cấu hình, kết quả, khoảng mất kết nối, mốc dừng lưu clip và bật RLS cho bảng mới. Tài khoản DB của server cần quyền DDL và quyền truy cập qua RLS theo cấu hình hiện có. [Schema Supabase](../backend/supabase/schema.sql) cũng chứa thay đổi này. Không cần xóa bảng hay đặt lại dữ liệu.
- Chạy backend với `npm run start --prefix backend`, dashboard với `npm run dev --prefix frontend`, app với `pnpm tauri dev` theo cấu hình URL của dự án. Đừng bật `PROCTOR_DEV` khi kiểm tra tín hiệu OS vì một số monitor ở chế độ này chỉ ghi log.
- Điểm hiện tại và tham chiếu lần chấm hiện tại nằm trong `tauri_sessions.risk_score`. Mỗi lần chấm chính thức lưu cấu hình, mã băm cấu hình, phiên bản thuật toán, mốc seq/hash, policy, thời gian, dữ liệu gián đoạn và kết quả trong `score_runs`. Xóa cả phòng theo chức năng hiện có cũng xóa phiên và các lần chấm liên quan.
- Chi tiết phòng dùng SSE có xác thực theo giáo viên, gom thay đổi theo phiên mỗi giây. Có cập nhật danh sách qua HTTP mỗi 3 giây cho thông tin kết nối, sự kiện và dự phòng. Tránh buffering trên reverse proxy. Phát trực tiếp dựa trên một tiến trình backend. Cache được dựng lại từ nhật ký đã commit. Nếu chạy nhiều instance, cập nhật giữa các instance hiện dựa vào lượt tải HTTP.
- Heartbeat giữ nhịp 5 giây của app hiện có, sau 15 giây coi là mất kết nối và sau 5 phút hết hạn phiên. Phiên timeout có thể nhận bổ sung sự kiện theo chuỗi seq, tạo lần chấm mới nếu đầu vào thay đổi.

## Phạm vi và giới hạn

- Áp dụng 31 luật với giới hạn riêng từng loại. USB 40 và audio 30 đạt Đỏ. Chỉ tiến trình có mốc thời gian mới được nâng do kéo dài. USB chưa có mã thiết bị thì phải có lần rút ở giữa để xác nhận lần cắm tiếp theo. Chưa có whitelist phân loại phụ kiện.
- App mới băm cả mốc đơn điệu và mã lần khởi động trong `payload._clock`. Phiên thiếu dữ liệu đồng hồ cũ hoặc có hash lỗi có cảnh báo riêng. Không thể tạo lại dữ liệu monitor chưa thu. Coverage là ước tính dựa trên heartbeat và các khoảng ngừng giám sát đã ghi nhận.
- Chưa bật điểm tổ hợp giai đoạn 2. Webcam gửi loại phát hiện, số khung hình đạt điều kiện và thời lượng. Ảnh chỉ dùng cho xem trước tại máy. Audio vẫn dùng WAV cục bộ, tối đa 10 clip trong một lần chạy monitor. Khi nhận lệnh dừng lưu sau mức Đỏ, app vẫn gửi sự kiện. Chưa bổ sung upload và phát lại bằng chứng trên Supabase Storage. Chấm lại không thể khôi phục clip đã bỏ qua.
- Các nhóm phiên Xanh có dữ liệu kém hoặc cảnh báo cần kiểm tra được tách khỏi lấy mẫu. Chọn mẫu dựa trên hash ID phiên để chấm lại không làm đổi mẫu khi giữ nguyên tỷ lệ.

## Kiểm tra

- `node --test backend/test/risk.test.js` chạy độc lập các ca tính điểm.
- `node --test backend/test/risk-api.test.js` cần đặt `PGLITE_MODULE` đến đường dẫn tuyệt đối của `@electric-sql/pglite/dist/index.js` (đã thử 0.3.16). Test dùng PostgreSQL trong bộ nhớ và gán giáo viên thử để kiểm tra quyền sở hữu. Đặt thêm `RISK_BROWSER` đến Edge sau khi build frontend để kiểm tra giao diện headless. Không đặt biến PGlite thì test tích hợp được bỏ qua.
- `cargo test --manifest-path src-tauri/Cargo.toml --lib --offline`, `npm run build` và `npm run build --prefix frontend` kiểm tra app và dashboard.
- Cần kiểm tra tại phòng thi với thiết bị thật và tải đồng thời dự kiến. Chưa có số đo độ chính xác hoặc cam kết độ trễ dưới tải thực.
