/** Demo exam HTML page for testing all blocked behaviors */
export const DEMO_EXAM_HTML = `<!DOCTYPE html>
<html lang="vi">
<head>
<meta charset="UTF-8">
<title>Đề thi Demo - Giữa kỳ CTDL</title>
<style>
body { font-family: system-ui, sans-serif; padding: 20px; max-width: 800px; margin: 0 auto; }
h1 { color: #1a56db; }
.section { border: 1px solid #ddd; border-radius: 8px; padding: 16px; margin: 16px 0; }
h2 { margin-top: 0; }
input, textarea { border: 1px solid #aaa; padding: 8px; border-radius: 4px; }
button { padding: 8px 16px; background: #1a56db; color: white; border: none; border-radius: 4px; cursor: pointer; margin: 4px; }
button:hover { background: #1e40af; }
button.danger { background: #dc2626; }
</style>
</head>
<body>
<h1>Đề thi Demo – Giữa kỳ Cấu trúc Dữ liệu</h1>
<p>Trang này dùng để kiểm thử các tính năng bảo mật của ProctorApp.</p>

<div class="section">
  <h2>Câu 1: Nhập văn bản (kiểm tra gõ phím bình thường)</h2>
  <textarea rows="4" style="width:100%" placeholder="Nhập câu trả lời..."></textarea>
</div>

<div class="section">
  <h2>Copy/Paste test</h2>
  <input type="text" value="Hãy thử copy dòng này" style="width:300px" readonly />
  <p>Nội dung để paste: <span style="user-select:all; background:#fef3c7; padding:2px 6px;">test-clipboard-content</span></p>
  <input type="text" placeholder="Dán vào đây..." style="width:300px" />
</div>

<div class="section">
  <h2>Kiểm tra điều hướng</h2>
  <button onclick="window.open('https://example.com')">window.open (ngoài whitelist - bị chặn)</button>
  <button onclick="window.open('/demo-exam/page2','_blank')">Mở /demo-exam/page2 (cùng origin - cho phép)</button>
  <a href="https://example.com">Liên kết ngoài (bị chặn)</a> |
  <a href="/demo-exam/page2" target="_blank">Same-origin _blank (cho phép)</a>
</div>

<div class="section">
  <h2>Tải file (bị chặn)</h2>
  <a href="/demo-exam/file.txt" download>Tải file.txt</a>
  <input type="file" />
</div>

<div class="section">
  <h2>Kéo thả file</h2>
  <div id="dropzone" style="border:2px dashed #aaa; padding:40px; text-align:center; border-radius:8px;">
    Kéo file vào đây (bị chặn)
  </div>
</div>

<div class="section">
  <h2>In trang</h2>
  <button onclick="window.print()">In trang (bị chặn)</button>
</div>

<div class="section">
  <h2>SPA Navigation</h2>
  <button onclick="history.pushState({}, '', '/demo-exam#section1')">pushState → #section1</button>
  <button onclick="history.replaceState({}, '', '/demo-exam#section2')">replaceState → #section2</button>
  <button onclick="location.hash='section3'">hash → #section3</button>
</div>

<div class="section">
  <h2>DevTools (bị chặn)</h2>
  <button onclick="console.log('test')">console.log</button>
  <p>Thử F12, Ctrl+Shift+I, Ctrl+Shift+J - đều bị chặn.</p>
</div>
</body>
</html>`;

export const DEMO_EXAM_PAGE2_HTML = `<!DOCTYPE html>
<html lang="vi">
<head><meta charset="UTF-8"><title>Trang 2 (cùng origin)</title></head>
<body>
<h1>Trang 2 (cùng origin http://127.0.0.1:8787)</h1>
<p>Trang này mở được vì cùng origin và new_window="same_view_if_allowed".</p>
<a href="/demo-exam">← Quay lại đề thi</a>
</body>
</html>`;
