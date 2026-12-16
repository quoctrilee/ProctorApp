# Backend dashboard ProctorApp Tauri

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
6. Trên dashboard, bắt đầu cả phòng hoặc một phiên đang sẵn sàng. Dùng nhật ký để
   theo dõi sự kiện, gửi thông báo, cảnh báo hoặc kết thúc phiên thi.

Backend mặc định nghe tại `127.0.0.1:5001`. Nếu các máy kết nối qua mạng, cấu hình
`HOST`, `VITE_API_URL`, `CLIENT_URL` và địa chỉ backend của Tauri qua
`PROCTOR_SERVER_URL` hoặc `--server`. Nếu phục vụ dashboard khác site qua HTTPS,
đặt `COOKIE_SECURE=true`.

Phiên và sự kiện được lưu trong PostgreSQL (`tauri_sessions` và `tauri_events` dùng `JSONB`).
Với phòng cũ ở trạng thái chờ, mở chi tiết phòng để bổ sung URL bài thi trước khi cho thí sinh tham gia.
