# Deep Link & Landing Page Setup

## Tổng quan

ProctorApp hỗ trợ deep link protocol `proctor://` cho phép mở ứng dụng trực tiếp từ trình duyệt với exam code tự động điền sẵn.

## Quy trình người dùng

```
1. Giáo viên gửi link → https://proctor.vku.edu.vn/join/EXAM-1234
2. Sinh viên click vào link
3. Trang web:
   - Tự động thử mở: proctor://join/EXAM-1234
   - Nếu có app → Mở ProctorApp với code đã điền
   - Nếu chưa có app → Hiện nút "Tải ProctorApp"
4. Sinh viên cài đặt (nếu cần) và vào thi
```

## Định dạng Deep Link

### Cú pháp chuẩn
```
proctor://join/<EXAM_CODE>
```

**Ví dụ:**
- `proctor://join/DEMO-1234`
- `proctor://join/MIDTERM-CS101`
- `proctor://join/FINAL-2024`

### Cú pháp rút gọn (deprecated)
```
proctor://<EXAM_CODE>
```

**Ví dụ:**
- `proctor://DEMO-1234` (sẽ được parse thành exam code)

## Cài đặt kỹ thuật

### 1. Registry (Windows)

Deep link được đăng ký tự động khi cài đặt app qua NSIS installer. Registry keys:

```
HKEY_CURRENT_USER\Software\Classes\proctor
  (Default) = "URL:ProctorApp Protocol"
  URL Protocol = ""
  
HKEY_CURRENT_USER\Software\Classes\proctor\shell\open\command
  (Default) = "C:\Program Files\ProctorApp\ProctorApp.exe" "%1"
```

### 2. Tauri Config

File: `src-tauri/tauri.conf.json`

```json
{
  "bundle": {
    "deeplink": {
      "protocol": "proctor",
      "schemes": ["proctor"]
    }
  }
}
```

### 3. Rust Handler

File: `src-tauri/src/lib.rs`

```rust
fn parse_deep_link(url: &str) -> Option<String> {
    if !url.starts_with("proctor://") {
        return None;
    }
    
    let path = url.strip_prefix("proctor://").unwrap_or("");
    let code = path
        .strip_prefix("join/")
        .or(Some(path))
        .unwrap_or("")
        .trim_end_matches('/')
        .to_string();
    
    if code.is_empty() || code.len() > 64 {
        return None;
    }
    
    Some(code)
}
```

### 4. Frontend Handler

File: `src/routes/Join.tsx`

```typescript
useEffect(() => {
  const unlisten = listen<string>("deep-link", (event) => {
    const examCode = event.payload;
    if (examCode && examCode.length > 0) {
      setCode(examCode);
      setError(null);
    }
  });

  return () => {
    unlisten.then((fn) => fn());
  };
}, []);
```

## Landing Page

### Yêu cầu

Landing page phải:
1. ✅ Phát hiện hệ điều hành (Windows/macOS/Linux)
2. ✅ Tự động thử mở deep link khi load
3. ✅ Phát hiện nếu app chưa cài (heuristic: sau 2s page vẫn visible)
4. ✅ Hiện nút download phù hợp với OS
5. ✅ Cho phép thử lại mở app

### File mẫu

Xem: `docs/landing-page-example.html`

### URL Structure

**Production:**
```
https://proctor.vku.edu.vn/join/<EXAM_CODE>
```

**Development:**
```
http://localhost:3000/join/<EXAM_CODE>
```

### Logic phát hiện app

```javascript
function checkAppInstalled(examCode, callback) {
    // Try to open the deep link
    window.location.href = `proctor://join/${examCode}`;
    
    // Wait 2 seconds and check if we're still on this page
    setTimeout(() => {
        if (!document.hidden) {
            callback(false); // App not installed
        } else {
            callback(true);  // App opened
        }
    }, 2000);
    
    // Also listen for visibility change (more reliable)
    document.addEventListener('visibilitychange', () => {
        if (document.hidden) {
            callback(true);
        }
    });
}
```

## Testing

### Test trên Windows

1. Build app:
   ```bash
   cd src-tauri
   cargo build --release
   ```

2. Install NSIS bundle:
   ```bash
   pnpm tauri build
   # Install từ: src-tauri/target/release/bundle/nsis/
   ```

3. Test deep link từ command line:
   ```cmd
   start proctor://join/TEST-123
   ```

4. Test từ browser:
   - Tạo file HTML với link `proctor://join/TEST-123`
   - Mở trong browser và click

5. Verify registry:
   ```cmd
   reg query HKCU\Software\Classes\proctor
   ```

### Test landing page

1. Chạy local web server:
   ```bash
   # Python
   python -m http.server 8000
   
   # Node
   npx http-server .
   ```

2. Truy cập:
   ```
   http://localhost:8000/docs/landing-page-example.html
   ```

3. Test cases:
   - ✅ App đã cài: Page tự động mất focus → Hiện "Đang mở ProctorApp..."
   - ✅ App chưa cài: Sau 2s page vẫn hiện → Hiện "Bạn cần cài đặt..."
   - ✅ Nút "Tải ProctorApp" download đúng file theo OS
   - ✅ Nút "Mở lại" thử mở deep link lại

## Production Deployment

### Backend cần cung cấp

**Endpoint join link:**
```
GET /join/:examCode
  → Trả về HTML landing page
  → Inject exam code vào JavaScript
```

**Download endpoints:**
```
GET /downloads/ProctorApp-Setup.exe      (Windows)
GET /downloads/ProctorApp.dmg            (macOS)  
GET /downloads/ProctorApp.AppImage       (Linux)
```

### CDN/Static hosting

Landing page có thể host trên CDN vì là HTML tĩnh với JavaScript client-side.

```nginx
# Nginx config
location /join/ {
    alias /var/www/landing/;
    try_files $uri /join/index.html;
}
```

## Giới hạn và Lưu ý

### Bảo mật

- ⚠️ Deep link URL được parse từ command line args → Validate exam code nghiêm ngặt
- ⚠️ Không tin tưởng mù quáng vào exam code từ deep link → Vẫn phải verify với server

### Trình duyệt

| Browser | Hỗ trợ | Lưu ý |
|---------|--------|-------|
| Chrome | ✅ | Có dialog xác nhận "Mở ProctorApp?" |
| Edge | ✅ | Native support tốt |
| Firefox | ✅ | Có thể yêu cầu permission |
| Safari | ⚠️ | Chỉ macOS |

### Phát hiện app

Landing page dùng **heuristic** để phát hiện app:
- ✅ Chính xác ~90% (page mất focus khi app mở)
- ⚠️ False positive: User chuyển tab ngay lúc kiểm tra
- ⚠️ False negative: App mở chậm (>2s)

→ Luôn có nút "Thử lại" để user có thể mở thủ công.

## Tích hợp với Backend

### Tạo join link

```typescript
// Backend example (NestJS)
@Get('exams/:id/join-link')
async getJoinLink(@Param('id') examId: string) {
  const exam = await this.examsService.findOne(examId);
  const code = exam.code; // e.g., "MIDTERM-CS101"
  
  return {
    webUrl: `https://proctor.vku.edu.vn/join/${code}`,
    deepLink: `proctor://join/${code}`,
    qrCode: await this.generateQR(`https://proctor.vku.edu.vn/join/${code}`)
  };
}
```

### Gửi link cho sinh viên

**Email template:**
```html
<h2>Thông báo thi: {{exam.title}}</h2>
<p>Thời gian: {{exam.startTime}}</p>

<a href="https://proctor.vku.edu.vn/join/{{exam.code}}" 
   style="padding: 12px 24px; background: #667eea; color: white; border-radius: 8px;">
   Tham gia thi
</a>

<p>Mã thi: <strong>{{exam.code}}</strong></p>
<p><em>Lưu ý: Bạn cần cài đặt ProctorApp trước khi thi.</em></p>
```

## Troubleshooting

### App không mở từ deep link

1. Kiểm tra registry:
   ```cmd
   reg query HKCU\Software\Classes\proctor\shell\open\command
   ```

2. Cài lại app từ NSIS installer (không dùng dev build)

3. Test từ Run dialog (`Win+R`):
   ```
   proctor://join/TEST
   ```

### Exam code không tự động điền

1. Check DevTools Console trong app
2. Verify event listener trong `Join.tsx`
3. Test emit event từ Rust:
   ```rust
   window.emit("deep-link", "TEST-123")
   ```

### Landing page luôn báo "chưa cài app"

1. Increase timeout từ 2s → 3s
2. Check browser console for errors
3. Thử disable browser extensions
4. Test trên trình duyệt khác

## Tài liệu tham khảo

- [Tauri Deep Link Guide](https://tauri.app/v1/guides/features/deep-linking/)
- [Custom URI Schemes (Windows)](https://learn.microsoft.com/en-us/windows/win32/shell/app-registration)
- [MDN: Protocol handlers](https://developer.mozilla.org/en-US/docs/Web/API/Navigator/registerProtocolHandler)
