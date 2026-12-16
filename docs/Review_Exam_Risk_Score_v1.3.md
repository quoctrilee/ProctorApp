# Review trước triển khai · Điểm rủi ro phiên thi v1.3

**Đề xuất duyệt có điều kiện.** Giữ mô hình ba mức để ưu tiên người rà soát. Có thể bắt đầu bằng bộ ca kiểm thử và chấm thử sau thi. Trước khi dùng màu để điều phối giám thị, cần chốt cách đếm sự kiện, đo thời lượng và xử lý dữ liệu đến muộn. Cùng một phiên hiện có thể ra Vàng hoặc Đỏ tùy cách hiểu các mục 5 và 6.

Đối chiếu [đặc tả v1.3](Spec_Exam_Risk_Score_v1.3.md) với mã nguồn trong workspace ngày 16/12/2026. Đây là đánh giá thiết kế và tính tay trên tình huống giả định. Chưa có tập phiên thi được gán nhãn để kết luận độ chính xác hay xác nhận ngưỡng 30/70. Các lựa chọn dưới đây là đề xuất để duyệt.

## 1. Những quyết định cần chốt trước khi viết bộ tính điểm

| Duyệt | Vấn đề | Phương án đề xuất | Tác động |
| --- | --- | --- | --- |
| [ ] | Hai bản ghi có phải hai hành vi? | Loại bản gửi lại theo định danh trước. Sau đó gộp theo từng luật và đối tượng. Chỉ đếm USB lần hai khi xác nhận được một lần cắm mới. | Tránh một lần cắm tạo 70 điểm do nhiều thông báo. |
| [ ] | Hard flag nào được nâng Đỏ vì kéo dài? | Chỉ áp dụng cho trạng thái có mốc bắt đầu và bằng chứng còn tiếp diễn. Tạm tắt nâng theo thời lượng khi thiếu dữ liệu. Sự kiện tức thời như cắm USB không tự kéo dài đến cuối phiên. | Một lần cắm 40 điểm vẫn Vàng sau 60 giây. |
| [ ] | Điều kiện nào có quyền quyết định cuối cùng? | Giữ bước 9 làm chốt cuối. Chỉ đếm lặp trong cùng một luật không AI. Bắt buộc ngưỡng điểm ngoài AI lớn hơn 0 và luôn cấm AI đơn độc lên Đỏ. | Trọng số thấp có thể làm mất hiệu lực nâng Đỏ. Hiển thị lý do cho admin. |
| [ ] | Tín hiệu dễ nhầm có nên bắt buộc rà soát? | Chạy thử hai cấu hình trên cùng dữ liệu. Giữ bản gốc làm mốc, bản thử bỏ hard flag audio và tạm để USB chưa phân loại ở timeline. | Đo được số ca tiết kiệm và số ca đáng xem bị bỏ sót trước khi đổi mặc định. |
| [ ] | Khi nào kết quả được coi là chính thức? | Chốt theo tập sự kiện đã nhận đủ. Phiên timeout có nhãn thiếu dữ liệu. Nếu nhận bù, tạo lần chấm mới và giữ quyết định cũ. | Có thể giải thích thay đổi sau khi mất mạng. |
| [ ] | Có dừng lưu ngay khi Đỏ? | Tách khỏi MVP chấm điểm. Nếu triển khai v1.3, giữ bằng chứng của sự kiện làm chuyển Đỏ và chốt rõ thời điểm ngừng ở mục 5 bên dưới. | Giảm dung lượng nhưng có thể mất ngữ cảnh của các sự kiện sau. |

## 2. Ưu điểm và giới hạn của cách tính

**Nên giữ**

- Ba mức gắn với hành động cụ thể. Xanh vẫn có lấy mẫu, Vàng cần xem, Đỏ ưu tiên bắt buộc. Giám thị quyết định sau khi xem dữ liệu. Điểm 70 không biểu thị xác suất gian lận 70%.
- Trần từng luật giới hạn tác động của tín hiệu lặp. Trần webcam rồi trần AI hạn chế cộng dồn nhiều phát hiện từ cùng môi trường. Điều kiện điểm ngoài AI vẫn có tác dụng khi admin hạ T2.
- Lưu cấu hình và từng lần chấm cho phép so sánh chính sách trên cùng một kỳ thi. Tách chất lượng dữ liệu giúp phân biệt phiên ít tín hiệu với phiên thiếu giám sát.

**Cần cân nhắc khi duyệt trọng số**

| Hiện tượng | Ví dụ với mặc định | Hệ quả và đề xuất |
| --- | --- | --- |
| AI có thể quyết định việc chuyển Đỏ | Một USB 40 + một đoạn thoại 3 giây 30 = 70. Điểm ngoài AI là 40 nên qua bước 9. | Mục 4.1 nói audio không được dùng để nâng Đỏ. Cần ghi rõ chỉ cấm nâng trực tiếp theo hard flag hay cấm cả cộng điểm. Đề xuất giữ phép cộng của mục 6 và sửa câu ở 4.1. |
| Bỏ hard flag chưa chắc giảm hàng đợi | Audio 3 giây đã đạt T1 = 30. Bỏ cờ riêng lẻ vẫn Vàng. | Với bản thử ở mục 1, đặt thêm trọng số audio 0,5. Một đoạn ngắn còn 15 điểm. Đo riêng ảnh hưởng của từng thay đổi. |
| Nhiều nhóm chưa chắc là nhiều bằng chứng độc lập | Mất focus 4 giây (2), chuột ra ngoài 2 giây (1), đổi clipboard (1), lệch giờ preflight (5) = 9 nhưng đủ 4 nhóm nên Vàng. | Hai tín hiệu đầu có thể đi cùng một thao tác. Ghi lý do nâng mức và đo riêng các phiên chỉ Vàng do quy tắc này. |
| Lỗi giám sát có thể góp phần làm bài Đỏ | Hai monitor lỗi được 40 điểm, thêm 30 điểm webcam là Đỏ. | Mục 8 tách coverage nhưng mục 4 vẫn tính lỗi kỹ thuật. Đề xuất thử chuyển `monitor_failed` sang cảnh báo kỹ thuật, giữ kiểm tra bắt buộc khi dữ liệu kém. |
| Trọng số thay đổi cả trần | Một tiến trình cấm được 50 điểm mặc định, nhưng 100 điểm theo JSON mẫu mục 3.3. | Hiển thị rõ cấu hình mẫu khác mặc định. Tổng có thể vượt 100. Không hiển thị dạng phần trăm. |
| Trần webcam phụ thuộc luật khác | Nếu đặt trọng số sách = 2, trần webcam tăng từ 60 lên 120 ngay cả khi không thấy sách. Trần AI mặc định 60 che hiệu ứng này. | Nếu cho phép tăng trần AI, nên dùng trần webcam cố định hoặc hiển thị trần hiệu lực khi chỉnh luật. |

## 3. Khoảng cách giữa đặc tả và mã nguồn

| Mức ưu tiên | Bằng chứng trong mã | Việc cần làm |
| --- | --- | --- |
| Trước khi tính thời lượng | [RawEvent::new](../src-tauri/src/events/model.rs) gán `mono_ms = ts` từ giờ hệ thống. [Pipeline](../src-tauri/src/events/pipeline.rs) chuyển tiếp giá trị này. [Hash backend](../backend/src/libs/eventHash.js) chưa bao gồm `mono_ms`. | Dùng đồng hồ đơn điệu chung, định danh mỗi lần khởi động và mốc neo server. Phiên bản hóa định dạng hash và bộ test nếu thêm trường. Dùng `seq` để kiểm tra thứ tự truyền. Không trừ trực tiếp hai mốc thuộc hai lần khởi động. |
| Trước khi chấm focus và tiến trình | [Focus](../src-tauri/src/monitors/focus.rs) chỉ ghi log `away_ms` khi quay lại. [Process](../src-tauri/src/monitors/process.rs) xóa trạng thái khi thoát nhưng không gửi sự kiện thoát. | Gửi mốc kết thúc hoặc thời lượng xác nhận được. Mất focus 4 giây có thể bị tính 10 thay vì 2 nếu đóng ở cuối bài. Tiến trình thoát sau 10 giây có thể bị nâng Đỏ oan ở giây 60. |
| Trước khi áp dụng whitelist USB | [Power/session](../src-tauri/src/monitors/power_session.rs) gửi payload rỗng cho cả cắm và rút. | Chưa thể nhận biết chuột, tai nghe hay ghép chắc chắn từng thiết bị. Bổ sung loại và mã tương quan trong phiên nếu cần. Không suy ra loại từ số lần thông báo. |
| Trước khi đồng bộ điểm | [API Tauri](../backend/src/routes/tauriRoute.js) yêu cầu `seq` liên tục, kiểm tra gửi trùng và lưu `hash_valid`. [TauriEvent](../backend/src/models/TauriEvent.js) dùng khóa `(session_id, seq)`. | Tận dụng `tauri_events` và `id` hiện có. Khi có hard flag, gửi sớm cả các sự kiện đứng trước để tránh `SEQ_GAP`. Chỉ cập nhật điểm từ bản ghi mới đã commit. Tách bản ghi hash lỗi để kiểm tra, gắn nhãn kết quả chưa đủ tin cậy. |
| Trước khi tính coverage | [API Tauri](../backend/src/routes/tauriRoute.js) dùng heartbeat 5 giây, trạng thái offline ở 15 giây và timeout phiên sau 5 phút không hoạt động. Mục 11 dùng 15/45 giây. API nhận thêm sự kiện sau `connection_timeout`. | Dùng chung cấu hình cho app, backend và dashboard. Lưu lịch sử khoảng mất kết nối và tình trạng monitor để chấm lại. Phân biệt mất mạng với ngừng giám sát cục bộ. |
| Trước khi chấm AI | [Audio](../src-tauri/src/monitors/audio/detector.rs) đã có `clip_id`, `duration_ms` và metadata clip. Cần xác nhận đường truyền kết quả [webcam](../src-tauri/src/monitors/webcam/) thành sự kiện đủ điều kiện 70% trong 3 giây. | Quy định bên kiểm tra ngưỡng, số khung hợp lệ tối thiểu, phiên bản model và mã episode. Gửi cập nhật kết thúc bằng sự kiện mới cùng mã episode để giữ nguyên sự kiện cũ. |
| Trước khi cam kết chấm lại | [Throttle](../src-tauri/src/events/throttle.rs) có thể gộp sự kiện. [WebView bridge](../src-tauri/src/webview/bridge.rs) có giới hạn tần suất. | Chỉ có thể chấm lại từ dữ liệu đã ghi. Không nhân điểm bằng `suppressed` vì thiếu mốc của từng thao tác. Luật tắt tính điểm vẫn có thể có dữ liệu nếu policy cho phép thu. Monitor không chạy thì ghi rõ thiếu nguồn. |

**Hệ quả về phạm vi.** Mục 1.3 loại thay đổi monitor khỏi phạm vi. Nếu giữ giới hạn đó, MVP chỉ nên chấm các luật đã có đủ trường. Muốn thực hiện đầy đủ v1.3 cần bổ sung dữ liệu đầu ra của monitor, đặc biệt là các mốc kết thúc.

## 4. Quy ước đề xuất để hai lần chấm luôn khớp

1. Chốt cấu hình sau khi điền mặc định và áp dụng policy. Lưu cả phiên bản thuật toán, phiên bản danh mục luật, phạm vi `seq`, dấu nhận diện tập đầu vào và mốc kết thúc dùng để tính. Cùng cấu hình nhưng khác tập sự kiện phải phân biệt được.
2. Tách gửi trùng khỏi gộp hành vi. Áp dụng cửa sổ 3 giây cho hai nguồn báo cùng lần mất focus. Chỉ dùng cửa sổ 2 giây cho cùng đối tượng khi chưa có dấu hiệu kết thúc rõ ràng. Hai tiến trình khác tên trong một giây vẫn là hai tiến trình. Một tên xuất hiện lại chỉ tính điểm gốc một lần, số đợt độc lập dùng riêng cho điều kiện lặp.
3. Tính thời lượng từ khoảng hoạt động đã xác nhận. Chỉ đóng ở cuối phiên khi nguồn vẫn hoạt động và trạng thái còn mở. Thiếu mốc do gián đoạn thì ghi thời lượng chưa xác định, không tự cộng phần kéo dài. Với audio, tính thời gian có tiếng nói, loại khoảng đệm và im lặng. Đề xuất dùng 60 giây nghỉ webcam cho lưu ảnh, còn điểm theo episode ở mục 5 của spec. Cần sửa mục 13.2 nếu duyệt cách này.
4. Giữ điểm chính xác theo đơn vị 0,5 đến khi so ngưỡng. Đếm nhóm có điểm dương sau trần từng luật, trước trần dùng chung. Hiển thị phần bị trừ ở từng trần chung để tổng khớp. Ví dụ webcam 60 + audio 40 − 40 do trần AI = 60. Chưa bật tổ hợp cho đến khi quy định cách ghép, giới hạn số lần cộng và cách áp trần AI.
5. Lưu mức theo ngưỡng, từng lý do nâng hoặc hạ và mức cuối. Sắp hàng theo mức cuối rồi theo điểm trong mức. Phiên Vàng 80 điểm do chốt AI không nên đứng trước phiên Đỏ 50 điểm do tiến trình kéo dài.
6. Coverage tính trên hợp các khoảng thiếu trong thời gian làm bài, cắt phần ngoài phiên. Dưới 80% là Kém, từ 80% đến dưới 95% là Trung bình, từ 95% là Tốt. Phiên không có thời lượng hợp lệ ghi Chưa xác định và chuyển kiểm tra kỹ thuật. Lưu kết quả lấy mẫu Xanh để chấm lại không làm đổi mẫu ngẫu nhiên.

## 5. Điểm cần duyệt riêng cho v1.3 — dừng lưu bằng chứng

Dừng sớm giảm dữ liệu nhạy cảm và dung lượng. Đổi lại, một lần chuyển Đỏ tạm thời có thể khiến giám thị mất tư liệu về diễn biến sau đó, kể cả khi chấm lại xuống Vàng. Không thể phục hồi file chưa từng tạo.

**Nếu bật**, đề xuất giữ file của episode gây chuyển Đỏ, cho hoàn tất clip đang ghi và dừng tạo file mới từ khi app nhận lệnh. Ghi cả thời điểm server quyết định và mốc app xác nhận, gắn với phiên và phiên bản điểm. Đây là thay đổi so với mốc từ chối upload ngay khi server lên Đỏ ở mục 13.1. Cần duyệt cách xử lý file phát sinh trong khoảng trễ trước khi bật. Trong cùng phiên, không tự bật lại khi điểm tạm giảm. Timeline phân biệt dừng theo chính sách, hết hạn mức, upload lỗi và file đã hết hạn lưu.

**Ca phải thử** gồm chuyển Đỏ giữa clip, mất mạng trước khi nhận lệnh, gửi bù file cũ, chấm lại xuống Vàng và khởi động lại app sau khi dừng. Trước khi thu thật, chốt quyền truy cập, thông báo cho thí sinh, thời hạn lưu và quy trình giữ file khi có khiếu nại theo mục 13.6.

## 6. Bộ ca nghiệm thu tối thiểu

Dùng mặc định mục 3.1, trọng số 1, policy liên quan bật, tổ hợp tắt, trừ khi ghi khác. Các dòng có dấu * phụ thuộc quy ước đề xuất, cần duyệt trước khi dùng làm kết quả chuẩn.

| Đầu vào | Điểm | Mức và lý do |
| --- | ---: | --- |
| Không sự kiện, coverage 100% | 0 | Xanh, có thể được lấy mẫu |
| Audio đúng 5.000 ms / 5.001 ms | 30 / 40 | Vàng cả hai, kiểm tra dấu > |
| Audio 3 giây, trọng số 0,5 | 15 | Vàng do hard flag dù dưới T1 |
| Audio trọng số 0, USB bị policy tắt | 0 | Xanh, không cờ và không nhóm |
| Điện thoại 30 + nhiều người 30 + sách 20 + audio 40 | 60 | Vàng, webcam 80 → 60 rồi AI 100 → 60 |
| AI 60 + hai lần in độc lập 20 | 80 | Vàng, điểm ngoài AI 20 < 30 |
| AI 60 + hai lần in 20 + khóa phiên 10 | 90 | Đỏ, điểm ngoài AI đúng 30 |
| USB 40 + audio 30 | 70 | Đỏ theo mục 6, cần xác nhận cách hiểu mục 4.1 |
| Một lần cắm USB, gửi lại cùng id và seq | 40 | Vàng, chỉ một lần cắm |
| Hai lần cắm USB đã xác nhận, có rút ở giữa, cách nhau 10 giây | 70 | Đỏ, trần luật và cờ lặp |
| Một tiến trình cấm tồn tại 59.999 ms / 60.000 ms | 50 / 50 | Vàng / Đỏ do nâng mức, chưa có thưởng >5 phút |
| Cùng tiến trình liên tục 300.000 ms / 300.001 ms | 50 / 70 | Đỏ cả hai, khác điểm thưởng |
| * Hai tiến trình khác tên cách nhau 1 giây | 70 | Đỏ, không gộp mất tiến trình thứ hai |
| * Mất focus ở giây 0, trang ẩn ở giây 2, cả hai trở lại ở giây 5 | 5 | Xanh, một episode đúng 5 giây |
| Bốn nhóm ở ví dụ mục 2 | 9 | Vàng do đủ nhóm |
| * Phiên 100 phút, thiếu camera 15 phút và mic 10 phút, trùng 5 phút, không có sự kiện tính điểm | 0 | Xanh, coverage 80%, Trung bình |
| Phiên không điểm, coverage 79%, tỷ lệ lấy mẫu 0% | 0 | Xanh, bắt buộc vào hàng đợi do dữ liệu Kém |
| * Sau timeout nhận bù sự kiện remote hợp lệ, trước đó 0 điểm | 0 → 70 | Xanh → Đỏ, giữ lần chấm cũ và không nhân đôi khi gửi lại |

## 7. Lộ trình và tiêu chí đưa vào dùng

1. **Chấm thử sau thi.** Viết bộ tính điểm độc lập với dashboard, đọc lại sự kiện đã lưu và trả bảng giải thích. Chạy cùng dữ liệu theo lô, từng sự kiện và sau khởi động lại. Khi đã nhận đủ dữ liệu, điểm, mức, lý do và coverage phải khớp. Đánh dấu rõ luật chưa đủ dữ liệu.
2. **Hiệu chỉnh bằng thi thử.** Cho giám thị xem phiên trước khi biết màu, gán nhãn cần rà soát, không cần hoặc thiếu dữ liệu. So sánh cấu hình gốc và bản thử trên cùng phiên. Tách một đợt thi khác để kiểm tra lại sau khi chỉnh.
3. **Đánh giá sức tải.** Báo cáo tỷ lệ phiên thực sự cần xem trong từng màu, tỷ lệ bỏ sót ước tính từ mẫu Xanh ngẫu nhiên, số phiên đổi mức theo từng luật và tổng phút rà soát. Tách mẫu Xanh ngẫu nhiên khỏi nhóm Xanh bị buộc xem vì coverage kém. Nếu lấy mẫu khác tỷ lệ theo màu, tính theo quy mô từng nhóm khi suy ra toàn kỳ.
4. **Chỉ mở live sau khi chấm lại ổn định.** Dùng chung bộ tính điểm cho SSE và kết quả cuối. Thử gửi trùng, gửi bù, mất kết nối, khởi động lại và kiểm tra phân quyền. Chốt số phiên đồng thời, số giám thị, thời gian họ có thể dành để xem và mức bỏ sót chấp nhận được trước khi quyết định triển khai thật.

**Khuyến nghị cuối.** Duyệt cấu trúc tính điểm và chạy thử. Giữ ngưỡng 30/70 làm mốc so sánh ban đầu. Ưu tiên sửa dữ liệu thời gian và quy tắc nâng Đỏ trước khi tinh chỉnh trọng số. Hoãn điểm tổ hợp, SSE và thu bằng chứng mới đến khi kết quả từng phiên có thể tái hiện và giải thích được.
