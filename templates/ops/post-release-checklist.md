# Checklist sau release

Người làm: <tên> · Phiên bản: <phiên bản> · Môi trường: <stg | prod> · Giờ bắt đầu: <hh:mm>

Đánh dấu từng mục và ghi bằng chứng (kết quả lệnh, ảnh dashboard, link). Mục nào không làm được thì ghi lý do, không bỏ trống.

| # | Việc | Bằng chứng | Xong |
|---|---|---|---|
| 1 | Phiên bản đang chạy đúng là bản vừa release (`/version` hoặc tag image) | | [ ] |
| 2 | Health của mọi instance trả OK | | [ ] |
| 3 | Migration đã chạy, schema đúng phiên bản | | [ ] |
| 4 | Một luồng nghiệp vụ chính chạy từ đầu đến cuối (smoke test) | | [ ] |
| 5 | Tỉ lệ lỗi 5xx và độ trễ trong 30 phút đầu không tệ hơn trước release | | [ ] |
| 6 | Log không có `ERROR` mới lặp lại | | [ ] |
| 7 | Cấu hình và dữ liệu cần chuẩn bị đã có (xem release note) | | [ ] |
| 8 | Cảnh báo (alert) không kêu; kênh thông báo nhận đúng thông điệp thử | | [ ] |
| 9 | Người trực biết có release và biết cách rollback ([runbook.md](runbook.md)) | | [ ] |

Kết luận: <ổn | rollback | theo dõi thêm>. Nếu rollback hoặc theo dõi thêm, ghi nguyên nhân và việc tiếp theo.
