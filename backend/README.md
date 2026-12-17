# Backend dashboard ProctorApp Tauri

## Ảnh và âm thanh trên Supabase Free

1. Trong Supabase Dashboard, mở **Storage → New bucket**, đặt tên `exam-evidence`,
   tắt **Public bucket**, giới hạn 1 MB và cho phép `image/jpeg`, `audio/wav`.
   Không thêm quyền đọc hoặc ghi cho `anon`. Backend dùng khóa riêng.
2. Lấy Project URL ở **Connect** và tạo Secret key ở **Settings → API Keys**.
   Thêm hai dòng sau vào `backend/.env`. Giữ nguyên `DATABASE_URL` nếu đã kết nối PostgreSQL.

   ```dotenv
   SUPABASE_URL=https://PROJECT_REF.supabase.co
   SUPABASE_SECRET_KEY=sb_secret_...
   ```

3. Chạy lại `npm start` trong backend, `npm run dev` trong frontend, `pnpm tauri dev`
   ở thư mục gốc. Backend tự thêm `tauri_events.evidence_path`. Không đưa khóa vào
   biến VITE, ứng dụng Tauri hoặc Git. Dùng HTTPS khi truyền dữ liệu qua mạng.
4. Bật webcam và micro cho phòng mới. Sau khi thí sinh đồng ý, tạo thử cảnh báo
   bằng cách nói liên tục hơn 3 giây hoặc để điện thoại trong khung hình.
   Mở **Chi tiết phòng** hoặc **Lịch sử thi**, chọn thí sinh, mở cảnh báo có nhãn
   **Ảnh** hoặc **Ghi âm** rồi bấm xem hoặc nghe.

Tệp nằm trong Storage theo thư mục `room_id/session_id`. PostgreSQL lưu đường dẫn
và thông tin sự kiện. Chỉ giám thị sở hữu phòng được đọc qua API. Giới hạn 20 tệp
mỗi phiên, dừng thu bằng chứng mới khi nhận lệnh dừng ở mức Đỏ. Chỉ tải khi xem.
Tệp chưa tải thành công có trạng thái `pending`. Kiểm tra tên bucket, khóa,
hạn mức Storage và nhật ký Tauri nếu trạng thái này kéo dài. Đổi cấu hình không
tự tải lại tệp cũ. Khi hết thời gian lưu theo quy định của đơn vị, xóa thư mục
phòng trong Storage và bản cục bộ. Xóa phòng trên dashboard chưa tự xóa tệp.

## Cấu hình và chạy (PostgreSQL / Supabase)

1. Tạo project trên [Supabase](https://supabase.com/) (hoặc dùng PostgreSQL ≥14).
2. *(Khuyến nghị bảo mật)* Mở **Supabase Dashboard → SQL Editor** và chạy file [`supabase/schema.sql`](./supabase/schema.sql) để tạo sẵn bảng, index JSONB và bật **Row Level Security (RLS)** chặn truy cập trực tiếp qua Supabase Data API (`anon`/`authenticated`). Nếu bỏ qua bước này, backend vẫn tự tạo bảng qua `sequelize.sync()`.
3. Trong `backend`, chép `.env.example` thành `.env`:
   - Mở **Supabase Dashboard → Connect → Connection String**: chọn **Session Pooler** (cổng `5432`, hỗ trợ IPv4 đầy đủ cho môi trường Windows/LAN) hoặc **Transaction Pooler** (cổng `6543`), sao chép URI vào `DATABASE_URL`.
   - Điền `ACCESS_TOKEN_SECRET`, sau đó chạy `npm ci` (hoặc `npm install`) rồi `npm start`.
4. Trong `frontend`, chép `.env.example` thành `.env`, chạy `npm ci` rồi
   `npm run dev`. Đăng nhập dashboard và tạo phòng bằng URL bài thi HTTP hoặc HTTPS.
5. Từ thư mục gốc, chạy `pnpm install` rồi `pnpm tauri dev`. Nhập mã phòng, xác nhận
   và hoàn thành kiểm tra thiết bị.
6. Trên dashboard, vào **Phòng thi** và chọn môn học. Khi giám thị bắt đầu phòng,
   thí sinh đã sẵn sàng sẽ tự vào thi. Người vào muộn được bắt đầu ngay khi sẵn sàng.
   Giám thị có thể bắt đầu riêng một phiên sẵn sàng trong **Quản lý phiên**.
7. Trong cột **Thao tác** hoặc thẻ **Quản lý phiên**, bấm **Chặn máy** để kết thúc
   phiên đang chờ hoặc đang thi trong phòng này. Máy nhận lệnh ở lần kết nối định kỳ
   tiếp theo. Các máy khác cùng mạng vẫn thi được.

Mỗi máy có một lượt thi trong mỗi phòng. Máy có phiên đang chờ hoặc đang thi chỉ
được vào lại phiên đó bằng đúng MSSV. Hủy trước khi bắt đầu sẽ giải phóng máy.
Sau khi kết thúc, đổi MSSV trên máy cũ hay nhập MSSV cũ trên máy khác đều không
tạo được lượt mới. **Bỏ chặn** cho phép đăng ký lại nếu máy bị chặn ở phòng chờ.
Với phiên đã bắt đầu, bỏ chặn vẫn giữ kết quả và không cấp thêm lượt thi.

Trên Windows, Tauri băm `MachineGuid` cùng mã phòng để tạo `machine_id` và chỉ gửi
giá trị băm. Dashboard hiển thị mã rút gọn. Backend dùng mã đầy đủ để đối chiếu.
Đây là mã nhận diện do ứng dụng cung cấp. Cài lại Windows có thể thay đổi mã,
còn các bản Windows nhân bản giữ cùng `MachineGuid` có thể trùng mã.

Khi nâng cấp, khởi động lại backend, dashboard và Tauri trước khi mở phòng mới.
Tauri cũ dùng mã theo tên máy và tài khoản Windows. Các lệnh chặn từ phiên bản cũ
có thể cần thực hiện lại khi ứng dụng chuyển sang cách nhận diện mới.
Backend tự thêm cột còn thiếu. Ứng dụng Tauri nhận URL đề thi qua heartbeat.

Ở **Phòng thi**, chi tiết phòng và **Lịch sử thi**, bấm tiêu đề cột để sắp xếp,
bấm lại để đảo chiều. Hai bảng phòng và thí sinh có biểu tượng phễu để lọc từng cột.
Lịch sử thi giữ các bộ lọc sẵn có.

Backend mặc định nghe tại `127.0.0.1:5001`. Nếu các máy kết nối qua mạng, cấu hình
`HOST`, `VITE_API_URL`, `CLIENT_URL` và địa chỉ backend của Tauri qua
`PROCTOR_SERVER_URL` hoặc `--server`. Nếu phục vụ dashboard khác site qua HTTPS,
đặt `COOKIE_SECURE=true`.

Phiên và sự kiện được lưu trong PostgreSQL (`tauri_sessions` và `tauri_events` dùng `JSONB`).
Với phòng cũ ở trạng thái chờ, mở chi tiết phòng để bổ sung URL bài thi trước khi cho thí sinh tham gia.
