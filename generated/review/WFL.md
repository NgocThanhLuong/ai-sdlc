# WFL — Workflow bền vững và tác vụ nền

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: khi diff chạm tới.

**Worker chết giữa chừng, deploy bản mới hay người dùng bấm hủy thì workflow có tiếp tục đúng không?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| WFL-01 | critical | Code workflow không tất định | Giờ hệ thống, random, UUID, I/O, biến toàn cục, thứ tự map trong workflow Temporal | Dùng API của Workflow hoặc chuyển vào activity | G09.02 |
| WFL-02 | critical | Đổi workflow làm hỏng lượt đang chạy | Thêm, bớt, đổi thứ tự activity/timer khi còn execution cũ | Versioning/patch và replay test với history thật | G12.02 |
| WFL-03 | high | Activity retry gây tác dụng lặp | Tạo job trả phí, upload, publish trong activity không có khóa | Idempotency key theo workflow và bước | G09.02 |
| WFL-04 | high | Thiếu timeout cho activity | Không có start-to-close, hoặc bằng vô hạn | Đặt timeout theo thời gian thực tế | G09.01 |
| WFL-05 | high | Activity dài không heartbeat | Worker chết phải chờ hết timeout mới biết, không hủy được | Heartbeat kèm tiến độ, kiểm tra hủy | G09.02 |
| WFL-06 | high | Retry lỗi không thể tự hết | Validation, hết quota, 4xx vẫn retry | Khai báo lỗi không retry | G09.03 |
| WFL-07 | high | Hủy không dọn tài nguyên | Process con, job GPU, file tạm, lock còn lại | Dọn trong phạm vi không bị hủy, xác minh đã dừng | G09.02 |
| WFL-08 | high | Trạng thái DB lệch trạng thái workflow | UI báo đang chạy trong khi workflow đã kết thúc | Một nguồn sự thật, có bước đối soát | G09.02 |
| WFL-09 | high | Vượt hoặc bỏ qua bước người duyệt | Nhánh mới, timeout, retry dẫn tới bước sau mà không có signal duyệt | Kiểm tra trạng thái duyệt ngay trước hành động | G02.01 |
| WFL-11 | high | Lịch chạy chồng nhau | Lượt mới bắt đầu khi lượt cũ chưa xong, nhiều instance cùng chạy | Khóa phân tán hoặc overlap policy | G09.02 |
| WFL-10 | medium | Payload/history quá lớn | Truyền nội dung file hoặc danh sách dài qua workflow | Truyền tham chiếu; continue-as-new | G08.01 |
| WFL-12 | medium | Tiếp tục từ giữa dùng lại kết quả cũ | Đầu vào đã đổi nhưng checkpoint/cache bước trước vẫn được dùng | Khóa cache theo hash đầu vào và phiên bản | G09.02 |
