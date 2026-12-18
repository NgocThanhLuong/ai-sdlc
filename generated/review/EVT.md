# EVT — Event, queue và webhook

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: khi diff chạm tới; impact: events.

**Message đến trễ, trùng, sai thứ tự hoặc hỏng thì sao?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| EVT-01 | high | Consumer không idempotent | Message giao lại tạo tác dụng hai lần | Khóa dedupe lưu cùng transaction với tác dụng | G09.02 |
| EVT-02 | high | Ghi DB và publish không nguyên tử | Commit xong mới publish hoặc ngược lại | Outbox hoặc CDC | G07.02 |
| EVT-03 | high | Ack trước khi xử lý xong | Auto-ack, ack ở đầu hàm | Ack sau khi ghi bền vững | G07.02 |
| EVT-04 | high | Message hỏng chặn cả hàng đợi | Lỗi vĩnh viễn bị retry mãi | Phân loại lỗi, giới hạn retry, DLQ có người theo dõi | G09.03 |
| EVT-05 | high | Giả định thứ tự không được bảo đảm | Update đến trước create, nhiều partition | Khóa partition đúng, so version, bỏ event cũ | G07.02 |
| EVT-06 | high | Đổi schema event làm hỏng consumer | Xóa/đổi field khi consumer cũ và message cũ còn tồn tại | Chỉ thêm field tùy chọn, có version | G07.02 |
| EVT-07 | medium | Event không có ID, thời điểm, version | Không dedupe hay truy vết được | Envelope chuẩn | G07.02 |
| EVT-08 | medium | Publish bên trong transaction sẽ rollback | Consumer đọc dữ liệu chưa tồn tại | Publish sau commit | G07.02 |
| EVT-09 | medium | Không có backpressure | Consumer kéo không giới hạn vào bộ nhớ | Giới hạn prefetch và concurrency | G08.01 |
| EVT-10 | medium | Payload quá lớn hoặc chứa dữ liệu nhạy cảm | Đẩy nguyên object hoặc file | Gửi tham chiếu ID | G07.02 |
| EVT-11 | medium | Không theo dõi lag và DLQ | Không có metric độ trễ, số message chết | Thêm metric và cảnh báo | G10.02 |
