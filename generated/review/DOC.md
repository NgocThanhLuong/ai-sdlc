# DOC — Tài liệu và nợ kỹ thuật

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: mọi lần update.

**Người vận hành và người dùng API có được báo đúng về thay đổi này không?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| DOC-05 | high | Breaking change không được thông báo | Không có changelog hoặc hướng dẫn chuyển đổi | Ghi rõ ai bị ảnh hưởng và phải làm gì | G12.01 |
| DOC-07 | high | Sửa ADR cũ để hợp thức hóa code | Nội dung ADR đã chấp nhận bị thay đổi | Viết ADR mới thay thế | G12.01 |
| DOC-01 | medium | README, hướng dẫn chạy không còn đúng | Đổi lệnh, cổng, biến môi trường, bước cài | Cập nhật và chạy thử theo tài liệu | G12.01 |
| DOC-02 | medium | Biến cấu hình mới không có trong .env.example | So biến code đọc với file mẫu | Thêm kèm giải thích, không kèm giá trị thật | G12.01 |
| DOC-03 | medium | OpenAPI hoặc schema không theo kịp code | Field, mã lỗi, ví dụ lệch | Sinh lại hoặc sửa cùng PR | G12.01 |
| DOC-04 | medium | Runbook thiếu cách xử lý lỗi mới | Trạng thái lỗi, job, alert mới | Thêm triệu chứng, kiểm tra, cách phục hồi | G12.01 |
| DOC-06 | medium | Đường tắt không ghi vào sổ nợ | Biết là tạm nhưng không có debt item | Thêm owner, rủi ro, điều kiện hoàn thành | G12.01 |
| DOC-08 | low | Link hoặc ví dụ hỏng | Đường dẫn file đã đổi, lệnh ví dụ không chạy | Sửa lại | G12.01 |
