# Đặc tả tích hợp một webcam với hai model ONNX trong Rust

**Bản 0.4 · Tích hợp phiên thi trên Windows x64**

Webcam bật mặc định theo policy của ứng dụng. Giáo viên có thể tắt cho từng phiên bằng mục **Cập nhật policy** với `{"webcam":{"enabled":false}}` trước khi bắt đầu. [Hướng dẫn kiểm tra webcam trong phiên thi](TESTING.md#kiểm-tra-webcam-trong-phiên-thi-trên-windows-x64) mô tả luồng cấp quyền và mở camera.

Bản 0.3 bổ sung [ô xem trước webcam ở góc dưới bên phải](#5-ô-xem-trước-webcam-trong-cửa-sổ-thi) để hiển thị đồng thời kết quả của hai model. Trang thi có vùng hiển thị riêng để người dùng thao tác được với các nút ở góc dưới.

**Hai model dùng chung được một khung hình từ Rust.** Cả hai nhận cùng tensor `images`. Mỗi model trả một tensor `output0` riêng. Rust giải mã từng tensor theo đúng số kênh rồi ghép kết quả của cùng `frame_id`. Giữ nguyên cả bốn tệp trong [models/models/](../src-tauri/models/models/). Không cần train lại, export lại hay gộp hai model.

[model.json](../src-tauri/models/models/model.json) khai báo hai đầu vào giống nhau. Trong [Recognition.infer](../src-tauri/models/recognition.py#L125), dòng 130 tạo `blob`, dòng 137 truyền `blob` cho `pose6` và dòng 143 truyền chính `blob` đó cho `objects` khi đến lượt quét. Đây là cơ sở để áp dụng cùng cách xử lý trong Rust.

**Phạm vi tích hợp** gồm cách lấy một khung hình, chia sẻ đầu vào, đọc hai đầu ra và vẽ kết quả lên đúng hình webcam trong cửa sổ thi. [Bộ xử lý Rust](../src-tauri/src/monitors/webcam/mod.rs) dùng [cầu nối OpenCV](../src-tauri/native/vision.cpp) cho Media Foundation, xử lý ảnh và PnP. Chưa đo tốc độ trên thiết bị webcam thật.

## 1. Luồng xử lý một khung hình

```text
Một webcam → Rust đọc khung N một lần → RGB đã lật gương, frame_id=N
                                           │
                               Tiền xử lý ảnh chính một lần
                                           │
                                images [1,3,640,640]
                                  ┌────────┴────────┐
                            pose6.onnx         objects.onnx
                           [1,17,8400]         [1,84,8400]
                                  │                 │
                          Mặt + 6 điểm          Vật thể
                          Góc và độ lệch            │
                                  └────────┬────────┘
                                 FrameResult của N
                                  ├→ Luật cảnh báo → HUD
                                  └→ Ghép với ảnh N → Ô xem trước
```

- Rust giữ **một kết nối camera** và khởi tạo hai session ONNX Runtime một lần. Đề xuất chạy tuần tự trên CPU với cùng vùng dữ liệu đầu vào chỉ đọc. Không cần mở hai webcam hoặc chạy hai luồng suy luận song song.
- Gắn `frame_id` tăng dần, thời điểm chụp đơn điệu, kích thước gốc và thông số resize vào từng khung. Giữ nguyên bộ đệm của khung đang xử lý đến khi cả hai nhánh hoàn tất. Khi quá tải, chỉ thay khung đang chờ bằng khung mới nhất.
- Đề xuất `object_every=1` để mỗi khung được chọn xử lý có đủ hai đầu ra. Nếu sau này giảm tần suất quét vật thể, dùng chỉ số lượt suy luận bắt đầu từ 0, độc lập với `frame_id` khi có bỏ khung.
- Giữ `mirror-check` như bản tham chiếu. Riêng `pose6` chạy thêm một lượt trên bản sao lật ngang của chính khung N trước khi resize. Dùng bộ đệm riêng cho bản lật, giữ nguyên tensor chính cho `objects`. Như vậy mỗi khung có **một lần lấy ảnh và ba lượt suy luận** khi quét cả hai model. Không đọc thêm khung từ webcam.

## 2. Đầu vào chung từ Rust

| Bước | Quy ước |
|---|---|
| Thu hình | Dùng kích thước thực `W × H`. Giải mã định dạng camera và xử lý đúng số byte mỗi hàng. Chuyển thành RGB `uint8` liên tục `[H,W,3]`. Nếu nguồn là BGR thì đảo kênh đúng một lần. |
| Hệ tọa độ | Ảnh chính và ảnh xem trước cùng chiều gương. Chỉ lật nếu nguồn chưa lật. Không lật thêm bằng CSS. |
| Resize và đệm | `s = 640/max(W,H)`. Resize tuyến tính, làm tròn kích thước về số chẵn khi đúng nửa đơn vị, tối thiểu 1 px. Đệm đều bằng 114, phần dư lẻ ở phải và dưới. Giữ `s`, `pad_left`, `pad_top` cho cả hai bộ giải mã. |
| Tensor | Tên `images`, kiểu `float32`, RGB theo NCHW `[1,3,640,640]`. Ba mặt phẳng R, G, B liên tiếp. Chia 255 đúng một lần. Tổng cộng 1.228.800 giá trị. |

Ví dụ với webcam 1280×720, ảnh sau resize là 640×360, đệm 140 px ở trên và dưới. Cả hai model nhận cùng ảnh 640×640. Tâm ảnh đệm `(320,320)` tương ứng `(640,360)` trên ảnh gốc. Không kéo giãn hình và không cắt riêng vùng mặt để đưa vào `objects`.

## 3. Hai đầu ra thô từ ONNX

Cả hai đầu ra có tên `output0` trong hai session độc lập. Rust phải phân biệt theo model. Không lưu cả hai dưới cùng một khóa `output0` trong một bảng chung.

| Model | Kiểu và kích thước | Nội dung tại dự đoán `i` |
|---|---|---|
| `pose6.onnx` | `float32 [1,17,8400]` | Kênh 0–3 là `cx,cy,w,h`, kênh 4 là điểm mặt, kênh 5–16 là 6 cặp x,y. Mỗi điểm chỉ có hai tọa độ. |
| `objects.onnx` | `float32 [1,84,8400]` | Kênh 0–3 là `cx,cy,w,h`, kênh 4–83 là điểm của 80 lớp. Không có kênh objectness riêng. |

Đọc theo `output0[0,c,i]` hoặc `buffer[c*8400+i]` nếu dữ liệu liên tục. `8400` là số dự đoán trước lọc. **Không ghép dự đoán thứ i của hai model với nhau.** Hai nhánh chỉ liên kết qua khung hình gốc. Bỏ dự đoán có số không hữu hạn hoặc kích thước không dương. Không áp dụng sigmoid lần nữa.

### 3.1 Giải mã khuôn mặt

- Giữ điểm ≥ 0,25 rồi lọc hộp trùng bằng NMS IoU 0,70. Thứ tự điểm là mũi, cằm, khóe mắt ngoài trái và phải, khóe miệng trái và phải theo ảnh.
- Hoàn nguyên lượt lật bằng `x = W−1−x`, đảo hai biên x của hộp và đổi thứ tự điểm `[0,1,3,2,5,4]`. Ghép mặt một-một theo IoU lớn nhất ≥ 0,60 và quy tắc `merge` trong [recognition.py](../src-tauri/models/recognition.py). Không cộng số mặt từ hai lượt.
- Chỉ khi có đúng một mặt, Rust dùng [geometry.py](../src-tauri/models/geometry.py) làm chuẩn để tính góc bằng SQPnP, refine LM và RQDecomp3x3, cùng hai độ lệch mũi. Các giá trị này do Rust tính từ điểm mốc sau giải mã.

### 3.2 Giải mã vật thể

Lấy argmax trên cả 80 lớp trước khi lọc theo [objects.labels.json](../src-tauri/models/models/objects.labels.json). Giữ `person=0`, `laptop=63`, `cell phone=67`, `book=73`. Điểm của lớp `k` nằm ở kênh `4+k`, ví dụ điện thoại ở kênh 71. Dùng ngưỡng 0,20 cho điện thoại và 0,35 cho ba lớp còn lại. NMS riêng từng lớp với IoU 0,50. Số người và số mặt là hai kết quả độc lập.

### 3.3 Khôi phục tọa độ chung

Đổi hộp từ tâm và kích thước sang hai góc. Sau NMS, khôi phục từng điểm bằng `x=(x640−pad_left)/s` và `y=(y640−pad_top)/s`. Chặn hộp vào biên ảnh, lấy phần nguyên cho hộp mặt và làm tròn cho hộp vật thể, bỏ hộp rỗng. Tính hình học trên điểm mốc dạng số thực trước khi cắt biên. Khi trả kết quả mới cắt điểm vào biên và chuẩn hóa x theo W, y theo H.

## 4. Đầu ra Rust giao cho ProctorApp

Đề xuất một `FrameResult` cho mỗi khung xử lý thành công, giữ đúng tên trường và kiểu dữ liệu trong [results.json](../src-tauri/models/golden_test/results.json). Mỗi phần tử của tệp mẫu là một kết quả. Trong ứng dụng, Rust chuyển trực tiếp cấu trúc này cho bộ xử lý cảnh báo.

| Trường | Kiểu dữ liệu và ý nghĩa |
|---|---|
| `frame_id`, `width`, `height` | Số nguyên không âm cho ID, chiều rộng và cao dương của ảnh gốc. Thời điểm chụp đi kèm trong nội bộ Rust, nằm ngoài JSON tham chiếu. |
| `face_count`, `faces` | `face_count` bằng số phần tử của `faces`. Mỗi mặt có `rect`, `score` và `kpts` gồm đúng 6 cặp `[x,y]`. |
| `yaw`, `pitch` | Số thực theo độ, dương sang phải và lên trên ảnh gương. Cả hai cùng `null` nếu PnP không hợp lệ. |
| `nose_offset`, `vertical_offset` | Số thực theo phần trăm trước hiệu chuẩn. Mỗi trường có thể `null` độc lập. Khi số mặt khác 1, cả bốn trường hình học đều `null`. |
| `objects_scanned`, `objects` | Boolean và danh sách vật thể. Mỗi vật thể có `class_id` nguyên, `name` đúng nhãn, `score` và `rect`. `true` với `[]` nghĩa là đã quét và không thấy lớp cần giữ. `false` với `[]` nghĩa là chủ động bỏ lượt. |
| `rect`, `kpts`, `score` | `rect=[x1,y1,x2,y2]`. Tọa độ và điểm tin cậy đều hữu hạn trong `[0,1]`. Không thay `null` bằng 0 hay bỏ trường khi tuần tự hóa. |

Ví dụ dưới đây lấy từ `frame_id=1` trong kết quả tham chiếu có sẵn, làm tròn để dễ đọc.

```json
{
  "frame_id": 1,
  "width": 480,
  "height": 731,
  "face_count": 1,
  "faces": [{
    "rect": [0.1313, 0.2449, 0.9083, 0.7934],
    "score": 0.9557,
    "kpts": [
      [0.5240, 0.5417], [0.5321, 0.7541],
      [0.3192, 0.4407], [0.7130, 0.4335],
      [0.4016, 0.6241], [0.6488, 0.6191]
    ]
  }],
  "yaw": 0.3385,
  "pitch": 0.8325,
  "nose_offset": 0.8801,
  "vertical_offset": -56.6894,
  "objects_scanned": true,
  "objects": [{
    "class_id": 0,
    "name": "person",
    "score": 0.9355,
    "rect": [0.0, 0.0164, 0.9979, 0.9973]
  }]
}
```

## 5. Ô xem trước webcam trong cửa sổ thi

Khi webcam được bật, người dùng đã đồng ý và phiên chuyển sang `InProgress`, ProctorApp tự hiện **một ô xem trước ở góc dưới bên phải**. Người xem có thể thấy các điểm mốc di chuyển khi quay đầu và khung vật thể xuất hiện khi đưa điện thoại vào ảnh.

```text
┌──────────────────────────────────────────────────────────────────┐
│ HUD 40 px                 [Ẩn xem trước]   [Tải lại]   [Nộp bài] │
├───────────────────────────────────────────┬──────────────────────┤
│                                           │                      │
│          WebView trang thi                │                      │
│                                           │                      │
│          Câu hỏi và đáp án                │  Pose6 · 1 mặt       │
│                                           │  Yaw +12°  Pitch −4° │
│                                           │  Objects · 2 vật thể │
│                                           │ ┌──────────────────┐ │
│                                           │ │ Webcam trực tiếp │ │
│                                           │ │  Mặt + 6 điểm    │ │
│  [Câu trước]                  [Câu tiếp]  │ │  Điện thoại 92%  │ │
│                                           │ └──────────────────┘ │
└───────────────────────────────────────────┴──────────────────────┘
```

### 5.1 Bố cục không che đề thi

Trong [exam_window.rs](../src-tauri/src/webview/exam_window.rs), giữ `hud` cao 40 px trên toàn chiều rộng. Bên dưới, Rust chia diện tích thành hai hình chữ nhật liền kề. WebView `exam` chứa trang thi bên trái. WebView nội bộ `webcam-preview` ở cột phải, căn cụm thông số và ảnh sát đáy cột. Không chèn nội dung vào DOM của đề thi, không đặt cửa sổ nổi lên trên đề.

| Kích thước cửa sổ theo px logic | Khung ảnh 4∶3 | Chiều rộng trang thi còn lại |
|---|---:|---:|
| 1280 × 720 | 320 × 240 | 936 px |
| 1366 × 768 | 340 × 255 | 1.002 px |
| 1536 × 864 | 384 × 288 | 1.128 px |
| 1920 × 1080 | 448 × 336 | 1.448 px |

- Đề xuất chiều rộng khung ảnh bằng 25% chiều rộng cửa sổ, làm tròn xuống bội số 4, tối đa 448 px. Cột phải cộng thêm 12 px lề mỗi bên. Đáy ảnh cách đáy cửa sổ 12 px. Các kích thước dùng px logic sau khi tính tỉ lệ hiển thị Windows.
- Trên màn hình hẹp, thu nhỏ ảnh theo cùng tỉ lệ. Nếu thiếu chiều cao, giảm đồng thời cả hai chiều của khung để đủ chỗ cho các dòng thông số và lề. Dùng cùng phép tính khi tạo cửa sổ, đổi kích thước, thay đổi DPI và ẩn hoặc hiện preview.
- Nút **Ẩn xem trước** trên [HUD](../src/routes/Hud.tsx) trả lại toàn bộ chiều rộng cho `exam`. Nút **Hiện xem trước** khôi phục bố cục. Giữ nguyên WebView thi đang mở, nội dung đã nhập và luồng giám sát. Khi webcam tắt, ẩn cả nút và cột phải.

### 5.2 Nội dung demo hai model

| Nguồn | Vẽ trên cùng ảnh webcam | Thông số phía trên khung ảnh |
|---|---|---|
| `pose6` | Khung mặt màu xanh ngọc và 6 chấm có viền tương phản trên mỗi mặt. | Số mặt, yaw và pitch theo độ có dấu. Hiện `—` cho góc `null`. |
| `objects` | Khung màu cam kèm tên tiếng Việt và độ tin cậy, ví dụ **Điện thoại 92%**, **Người 96%**. | Tổng số vật thể khi đã quét. Hiện **Chưa quét** khi `objects_scanned=false`. |

Ảnh giữ đúng chiều gương và tỉ lệ gốc. Hiển thị trọn ảnh trong khung theo kiểu `contain`. Dùng nền đậm dưới nhãn, giữ nhãn trong khung và tránh che các điểm mốc trên mặt.

Vẽ theo tọa độ chuẩn hóa ở mục 4 và kích thước phần ảnh thực sau khi căn giữa. Ví dụ, ảnh 16∶9 trong khung 320 × 240 chiếm 320 × 180 px với khoảng trống 30 px ở trên và dưới. Điểm `(x,y)` trên ảnh tương ứng `(320x, 30 + 180y)` trong khung. Không lật lần hai hoặc lấy tọa độ trên tensor 640 × 640 để vẽ trực tiếp.

### 5.3 Đồng bộ hình và kết quả

- Rust ghép ảnh RGB chính đã thu nhỏ với dữ liệu hiển thị từ `FrameResult` có cùng `frame_id`. Không đổi cấu trúc ở mục 4. Mỗi lần cập nhật, thay đồng thời ảnh, khung nhận dạng và số liệu. Khi không có phát hiện hoặc bỏ lượt quét, xóa các khung tương ứng của lượt trước.
- Chỉ chuyển dữ liệu trong RAM đến WebView nội bộ `webcam-preview` qua IPC riêng. Không cấp quyền webcam cho trang `exam`, không dùng `getUserMedia`, không phát ảnh qua sự kiện chung, không ghi ảnh ra đĩa hoặc gửi lên server. Preview dùng lại kết quả hiện có, không thêm lượt suy luận.
- Chỉ giữ gói hình mới nhất. Khi ẩn, dừng tạo và gửi ảnh xem trước nhưng vẫn xử lý cảnh báo. Khi hiện lại, chờ khung mới. Lúc khởi tạo hiện **Đang chờ hình ảnh**. Khi camera gián đoạn, xóa ảnh và khung cũ, hiện **Mất tín hiệu webcam**. Khi kết thúc phiên, ngừng gửi và hủy WebView xem trước cùng cửa sổ thi.

## 6. Tích hợp và tiêu chí nghiệm thu

- [Cargo.toml](../src-tauri/Cargo.toml) dùng `ort` với ONNX Runtime CPU. Rust thực hiện NMS. [Cấu hình NSIS](../src-tauri/tauri.conf.json) đóng gói 4 tệp model và các DLL cần thiết. Python chỉ là tài liệu tham chiếu.
- Khi thí sinh đồng ý điều khoản, ứng dụng kiểm tra quyền camera và yêu cầu cấp quyền nếu Windows hỗ trợ hộp thoại. Thí sinh có thể mở cài đặt Windows nếu quyền bị chặn. Ứng dụng kiểm tra lại quyền trước khi bắt đầu thi mà chưa mở camera.
- `WebcamMonitor` chỉ mở thiết bị khi phiên chuyển sang `InProgress` và đã được cấp quyền. Khi kết thúc phiên, monitor nhả thiết bị và bỏ kết quả trả muộn. HUD và preview hiển thị cảnh báo, trạng thái và kết quả nhận diện tại máy. Dữ liệu webcam nằm trong RAM và không đi vào hàng đợi đồng bộ.
- Nếu sai tên, kiểu, kích thước tensor, khác `frame_id` hoặc một nhánh bắt buộc lỗi, loại kết quả của khung đó và báo lỗi kỹ thuật. Không dùng dữ liệu khung trước, không biến lỗi thành `face_count=0` hay `objects_scanned=false`.

Nghiệm thu tập trung vào kết nối Rust và hiển thị preview. Có thể dùng nguồn ảnh giả, hai session giả và [tensor thô có sẵn](../src-tauri/models/golden_test/raw/) để kiểm tra dữ liệu mà không chạy lại model.

| Tình huống | Điều kiện đạt |
|---|---|
| Một khung cấp cho hai session | Camera được đọc một lần. Hai nhánh chính nhận cùng `frame_id`, cùng dữ liệu `images` và cùng phép biến đổi. Bản lật của `pose6` không ghi đè đầu vào `objects`. |
| Khung N+1 đến khi đang xử lý N | Kết quả N chỉ chứa dữ liệu của N. Khung đang chờ có thể bị thay thế toàn bộ. |
| Hai tensor cùng tên `output0` | Giải mã đúng nhánh 17 và 84 kênh, đúng thứ tự điểm, đúng ID lớp và cùng hệ tọa độ. |
| Không có mặt, nhiều mặt, PnP lỗi, quét rỗng hoặc bỏ quét | Cấu trúc và giá trị `null`, `[]`, `objects_scanned` đúng mục 4. Lỗi thiết bị hoặc lỗi session đi theo đường lỗi riêng. |
| Bố cục và thao tác | Ở các kích thước mục 5 và DPI 100%, 125%, 150%, hai vùng không giao nhau. Cuộn, nhập đáp án và bấm nút sát góc dưới bên phải của đề được bình thường. Ẩn và hiện preview không tải lại bài, không gây cảnh báo mất focus. |
| Demo hai model | Dùng ảnh và kết quả mẫu cùng ID để kiểm tra ảnh 4∶3 và 16∶9. Khung mặt, 6 điểm và khung vật thể bám đúng vị trí sau khi đổi kích thước. Ảnh N không hiển thị kết quả N−1. |
| Vòng đời preview | Chỉ một kết nối webcam. Ẩn preview không dừng suy luận. Khi mất tín hiệu không còn hình cũ. Khi kết thúc phiên không còn gói hình gửi tới giao diện. |

HUD hiển thị lời nhắc dựa vào khung gần nhất khi không thấy mặt, có nhiều mặt hoặc phát hiện điện thoại. Các lời nhắc chỉ hiển thị tại máy thí sinh.
