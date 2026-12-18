# COR — Logic và tính đúng đắn

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: mọi lần update.

**Với đầu vào bình thường, biên và sai, kết quả có đúng không?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| COR-01 | high | Lệch một đơn vị | So < với <=, length với length-1, trang bắt đầu từ 0 hay 1, khoảng đóng hay mở | Viết test tại biên và biên ±1 | G02.01 |
| COR-02 | high | Điều kiện bị đảo hoặc sai and/or | Phủ định kép, điều kiện gộp nhiều vế; tự lập bảng chân trị | Tách biến có tên rõ; test từng tổ hợp | G02.01 |
| COR-03 | high | Null, undefined hoặc vắng mặt không được xử lý | Giá trị từ DB, API, map lookup, optional được dùng ngay | Xử lý tường minh tại boundary | G02.01 |
| COR-05 | high | Tập rỗng hoặc một phần tử làm sai kết quả | Lấy phần tử đầu, trung bình, min/max, reduce không giá trị khởi đầu | Định nghĩa kết quả cho tập rỗng và test | G02.01 |
| COR-06 | high | Chia cho 0, NaN hoặc Infinity | Mẫu số đến từ dữ liệu: tổng, thời lượng, số lượng | Chặn trước phép chia và trả lỗi rõ | G02.01 |
| COR-07 | high | Tràn số hoặc mất độ chính xác | Nhân số nguyên lớn, ép long sang int, ID 64-bit vào number của JavaScript | Dùng kiểu đủ rộng, phép toán có kiểm tra, ID dạng chuỗi | G02.01 |
| COR-08 | high | Dùng số thực cho tiền | double/float trong giá, phí, cộng dồn số dư | Dùng decimal hoặc đơn vị nhỏ nhất; quy định cách làm tròn | G02.01 |
| COR-10 | high | Sai múi giờ | Dùng giờ local của server, cắt ngày không có zone, so instant với local time | Lưu UTC, chuyển zone ở biên, truyền zone rõ ràng | G02.01 |
| COR-15 | high | Chuyển trạng thái không hợp lệ | Gán status trực tiếp mà không kiểm tra trạng thái hiện tại | Tập trung luật chuyển trạng thái, từ chối chuyển sai | G02.01 |
| COR-17 | high | Sửa nhầm dữ liệu dùng chung | Thay đổi tham số, mảng mặc định, object trong cache hoặc hằng số | Sao chép trước khi sửa hoặc dùng kiểu bất biến | G02.01 |
| COR-22 | high | Kết quả phụ thuộc thứ tự thực hiện ẩn | Phải gọi A trước B nhưng không có gì bắt buộc | Gộp vào một API hoặc kiểm tra điều kiện trước | G02.01 |
| COR-23 | high | Vòng lặp hoặc đệ quy có thể không dừng | Điều kiện thoát phụ thuộc dữ liệu ngoài, đồ thị có chu trình, phân trang lặp token | Thêm giới hạn và phát hiện lặp | G02.01 |
| COR-04 | medium | Không phân biệt rỗng, 0, false với không có giá trị | Dùng truthy check hoặc toán tử or để gán mặc định | Kiểm tra null/undefined đúng nghĩa | G02.01 |
| COR-09 | medium | Làm tròn sai chỗ | Làm tròn từng dòng rồi cộng, tổng không khớp | Chỉ làm tròn ở bước đã quy định; test tổng | G02.01 |
| COR-11 | medium | Sai đơn vị | ms với giây, byte với MB, phần trăm với tỉ lệ; tên biến không có đơn vị | Đưa đơn vị vào tên hoặc kiểu | G02.01 |
| COR-12 | medium | Tính ngày bằng cách cộng 24 giờ | Cộng 86400 giây, cuối tháng, năm nhuận, đổi giờ DST | Dùng API lịch của thư viện | G02.01 |
| COR-13 | medium | So sánh sai kiểu hoặc sai nghĩa | So tham chiếu thay vì giá trị, so số thực bằng ==, so chuỗi số theo chữ cái | Dùng so sánh đúng nghĩa, có epsilon khi cần | G02.01 |
| COR-14 | medium | Sắp xếp không ổn định hoặc không xác định | Sort theo khóa trùng, dựa thứ tự map/set hay thứ tự DB trả về | Thêm khóa phụ duy nhất | G02.01 |
| COR-16 | medium | Nhánh enum mới bị bỏ sót | Thêm enum nhưng switch, map, UI, query khác rơi vào default | Tìm mọi nơi dùng enum; default phải báo lỗi | G02.01 |
| COR-18 | medium | Vừa duyệt vừa sửa collection | Xóa/thêm trong vòng lặp trên chính nó | Duyệt bản sao hoặc gom lại rồi áp dụng | G02.01 |
| COR-19 | medium | Unicode và chuẩn hóa chuỗi | Đếm độ dài, cắt chuỗi, so tên tiếng Việt NFC/NFD, emoji, lowercase theo locale | Chuẩn hóa ở biên, cắt theo grapheme khi hiển thị | G02.01 |
| COR-20 | medium | Regex sai phạm vi | Thiếu neo đầu cuối, dấu chấm chưa escape, không nhận chữ có dấu | Neo regex; test mẫu đúng và mẫu gần đúng | G02.01 |
| COR-21 | medium | Giá trị mặc định che lỗi dữ liệu | Trường bắt buộc thiếu nhưng code lặng lẽ dùng 0, chuỗi rỗng hay now | Báo lỗi hoặc ghi rõ nguồn mặc định | G02.01 |
| COR-24 | medium | Code chết hoặc điều kiện luôn đúng/sai | Nhánh không thể tới, biến gán mà không dùng, guard trùng | Xóa, hoặc sửa điều kiện nếu đây là dấu hiệu lỗi | G02.01 |
