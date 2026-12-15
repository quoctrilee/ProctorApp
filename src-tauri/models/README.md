# ProctorApp · Giao tiếp bộ nhận dạng 1.0

Giao cho bên Rust thư mục models và tài liệu này. Dùng golden_test để so kết quả. Các file Python là bản tham chiếu chạy ONNX Runtime CPU, không cần tích hợp Python vào app. Không có camera, UI, bộ đếm vi phạm, điểm, EMA hoặc hiệu chuẩn trong gói này.

## Dùng thử trên Windows

Mở PowerShell tại thư mục đã giải nén. Dùng Python 3.10 x64.

~~~powershell
py -3.10 -m venv .venv
.\.venv\Scripts\python.exe -m pip install -r requirements.txt
.\.venv\Scripts\python.exe verify.py
.\.venv\Scripts\python.exe recognition.py golden_test/frames/front.png --frame-id 1
~~~

Trong Python, khởi tạo engine một lần rồi gọi cho từng ảnh.

~~~python
from recognition import Recognition
engine = Recognition(mode="mirror-check", object_every=1)
result = engine.infer(rgb, frame_id=42)
~~~

## Dữ liệu vào

- Camera lật gương khung hình đúng một lần trước khi giao cho bộ nhận dạng và preview. Ảnh mẫu đã ở hệ tọa độ đầu vào. Hàm infer nhận RGB uint8 liên tục theo hàng [H,W,3], không đổi kênh hay lật lại ảnh gốc. Chỉ CLI chuyển ảnh BGR của OpenCV sang RGB lúc đọc file.
- frame_id là số nguyên không âm do ứng dụng gán. Khi bỏ qua frame, có thể truyền index là số thứ tự lượt inference bắt đầu từ 0 để lên lịch vật thể. Nếu thiếu index, dùng frame_id. Khi index chia hết cho object_every thì chạy vật thể.
- models/model.json chứa metadata cho cả hai model và SHA-256. Kiểm tra checksum theo byte trước khi tạo session. Khi đổi file nhãn cũng cần cập nhật labels_sha256. Hai model xuất lại từ trọng số dự án với opset 17, simplify=True, dynamic=False. Version 1.0.0 là phiên bản bàn giao.
- s = 640/max(W,H). Đổi kích thước bằng INTER_LINEAR, làm tròn W*s và H*s về số nguyên gần nhất, nửa đơn vị làm tròn về số chẵn. Đệm màu 114, trái và trên lấy phần nguyên của nửa khoảng trống. Tensor images float32 RGB NCHW [1,3,640,640], chia 255 đúng một lần.

## Đầu ra thô output0

Dữ liệu float32 [1,C,8400]. Trong mảng liên tục, phần tử của kênh c tại dự đoán i ở c*8400+i. Bốn kênh đầu là cx,cy,w,h trên ảnh đệm 640. Không áp dụng sigmoid lần nữa. Bỏ hàng có giá trị không hữu hạn hoặc kích thước không dương.

| Model | Các kênh tiếp theo | Lọc |
|---|---|---|
| pose6.onnx, C=17 | 4 là score. 5–16 là 6 cặp x,y theo thứ tự mũi, cằm, khóe mắt ngoài trái/phải, khóe miệng trái/phải theo ảnh | score ≥ 0.25, NMS IoU 0.70 |
| objects.onnx, C=84 | 4–83 là điểm 80 lớp COCO. Lấy argmax trên cả 80 lớp trước khi lọc. Không có objectness riêng | Điện thoại ≥ 0.20, lớp khác ≥ 0.35, NMS riêng mỗi lớp IoU 0.50 |

objects.labels.json liệt kê đủ 80 lớp. Bản tham chiếu chỉ trả person 0, cell phone 67, book 73 và laptop 63. Chỉ lớp 67 có is_phone và prohibited bằng true theo cách xử lý hiện tại của V2. Rust quyết định cảnh báo và điểm.

## Tọa độ và hình học

1. Sau NMS đổi về pixel bằng cách trừ phần đệm trái/trên rồi chia s. Chặn box vào [0,W−1] và [0,H−1]. Box mặt lấy phần nguyên, box vật thể làm tròn. Dùng keypoint float chưa cắt biên để kiểm tra tính hợp lệ trước khi tính góc. Khi trả JSON mới cắt keypoint vào biên.
2. fast chỉ thử ảnh lật khi không thấy mặt. mirror-check luôn chạy thêm trên RGB lật ngang trước letterbox. Đổi lại x = W−1−x và hoán đổi thứ tự điểm [0,1,3,2,5,4]. Ghép một-một theo IoU lớn nhất ≥ 0.6 cho từng mặt ban đầu. Giữ box gốc, lấy trung bình score và điểm khi PnP hợp lệ. Nếu cả kết quả gốc và trung bình đều không đo được nhưng ảnh lật đo được, dùng ảnh lật. Khi ảnh gốc không có mặt, dùng kết quả ảnh lật. Không tính trùng hai lượt.
3. geometry.py giữ công thức và cổng kiểm tra của test.py. K có fx=fy=W, tâm ((W−1)/2,(H−1)/2), không méo. SQPnP rồi refine LM và RQDecomp3x3. Hai mắt cách ít nhất 30 px, đúng thứ tự, điểm trong ảnh, R[2][2]>0, tz>180, sai số tái chiếu trung bình / khoảng cách mắt ≤ 0.16 và |roll| ≤ 75°.
4. Với L,R là hai khóe mắt, E=R−L, M=(L+R)/2, D=(-Ey,Ex)/|E|, N là mũi, B là trung điểm hai khóe miệng. nose_offset = 100·dot(N−M,E)/|E|². vertical_offset = −100·dot(N−M,D)/dot(B−M,D). Dùng các kiểm tra hình học trong geometry.py. Cả hai là giá trị thô, chưa trừ mốc. vertical_offset thường âm khi nhìn thẳng.
5. Không tái sử dụng vùng mặt từ frame trước như webcam V2. Mục tiêu là đối chiếu từng frame độc lập. Không lấy kết quả vật thể từ frame trước để ghép vào ảnh mới.

## JSON giao cho ứng dụng

Xem golden_test/results.json để lấy mẫu trực tiếp. Mỗi lần gọi trả một object.

| Trường | Ý nghĩa |
|---|---|
| frame_id, width, height | ID gốc và kích thước ảnh đầu vào, không phải kích thước preview |
| face_count, faces | Số mặt và danh sách {rect,score,kpts}. kpts là 6 cặp [x,y]. Các mặt dùng hệ tọa độ ảnh đã lật |
| yaw, pitch | Độ theo [-yaw,-pitch] của phép phân rã. Dương sang phải và lên. Không hợp lệ thì cả hai null |
| nose_offset, vertical_offset | Đơn vị phần trăm, mỗi chỉ số có thể null độc lập |
| objects_scanned, objects | Có chạy model vật thể hay không và danh sách {class_id,name,score,rect}. false với [] là bỏ qua lượt quét, không dùng để kết luận vật thể đã biến mất |

rect = [x1,y1,x2,y2]. Chia x cho W và y cho H để đưa box và kpts về [0,1]. Score là số từ 0 đến 1. Nếu không có mặt hoặc nhiều mặt, cả bốn chỉ số hình học là null. Monitor của ứng dụng tự lấy thời điểm đơn điệu, xử lý các góc, trạng thái và tạo JSON cuối cho webview.

## Đối chiếu với Rust

- Dùng 8 PNG trong golden_test/frames theo frame_id trong expected_results.json, chế độ mirror-check, ngưỡng mặc định, object_every=1. Các file raw/*.npy lưu output0 float32 cho từng lượt chạy, kể cả pose6_flip trước khi hoàn nguyên. Tên file hướng là tư thế mẫu do Python ước lượng, không phải góc thật đã đo.
- Rust ghi một mảng JSON giống results.json rồi chạy `python verify.py rust_results.json`. So khớp theo frame_id, số mặt, trạng thái null, lớp và số vật thể. Sai lệch góc tối đa 0.5°, offset 0.5 điểm phần trăm. Bộ kiểm tra bổ sung dung sai score 0.005 và tọa độ chuẩn hóa 2/min(W,H).
- `python verify.py` chạy lại ONNX Runtime, so cả tensor thô, kiểm thử hình học chuẩn và kiểm thử mô phỏng cho các ngưỡng lớp, NMS, kiểm tra hash, fast và bỏ lượt quét. Không có ảnh thật điện thoại, laptop hoặc sách được gán nhãn trong bộ mẫu này.
- comparison_v2.json ghi đối chiếu với V2 Python dùng OpenCV DNN trên 8 ảnh đã chọn. Không dùng kết quả này để suy ra độ chính xác ngoài thực tế. Ảnh tĩnh được lấy từ tập test HELEN, ảnh ví dụ Ultralytics và ảnh tổng hợp. Không ghi lại webcam. Thông tin nguồn từng ảnh có trong expected_results.json.
