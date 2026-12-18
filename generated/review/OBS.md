# OBS — Log và quan sát

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: mọi lần update.

**Lúc 3 giờ sáng hệ thống lỗi, log và metric có đủ để tìm nguyên nhân không?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| OBS-05 | high | Log injection (CWE-117) | Ghi thẳng chuỗi người dùng có xuống dòng | Log có cấu trúc hoặc lọc ký tự điều khiển | G10.01 |
| OBS-07 | high | Nhãn metric có số giá trị không giới hạn | user ID, URL đầy đủ, message lỗi làm label | Chỉ dùng tập giá trị hữu hạn | G10.02 |
| OBS-01 | medium | Sai log level | Lỗi người dùng ở ERROR, lỗi mất dữ liệu ở INFO | ERROR chỉ cho việc cần người xử lý | G10.01 |
| OBS-02 | medium | Log thiếu ngữ cảnh | Không có ID đối tượng, request, tenant, bước | Thêm trường có cấu trúc | G10.01 |
| OBS-03 | medium | Không nối được giữa các service | Không truyền traceparent/correlation ID qua HTTP, queue, job | Truyền và ghi ID ở mọi biên | G10.01 |
| OBS-04 | medium | Log trong vòng lặp hoặc đường nóng | Một dòng mỗi phần tử, mỗi frame, mỗi poll | Gộp, lấy mẫu hoặc hạ mức | G10.01 |
| OBS-06 | medium | Luồng mới không có metric | Không đếm được thành công, lỗi, độ trễ | Thêm counter/histogram ở biên | G10.02 |
| OBS-08 | medium | Health check nói dối | Luôn trả OK, hoặc liveness phụ thuộc DB làm restart dây chuyền | Tách liveness và readiness | G10.02 |
| OBS-09 | medium | Lỗi không kích hoạt cảnh báo nào | Job hỏng chỉ nằm trong log | Cảnh báo theo tỉ lệ lỗi hoặc job quá hạn, kèm runbook | G10.02 |
| OBS-10 | medium | Đổi tên log/metric mà dashboard đang dùng | Chuỗi log, tên metric, label đổi | Cập nhật dashboard/alert cùng PR | G10.01 |
