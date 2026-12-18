# MIG — Migration

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: khi diff chạm tới; impact: migration.

**Chạy migration trên dữ liệu thật, trong lúc bản cũ vẫn chạy, có an toàn không?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| MIG-01 | critical | Sửa migration đã phát hành | File V cũ thay đổi trong diff | Hoàn tác, tạo migration mới | G06.02 |
| MIG-03 | critical | Mất dữ liệu không thể phục hồi | DROP, đổi kiểu thu hẹp, TRUNCATE, DELETE không backup | Expand/contract; sao lưu; xóa ở bản phát hành sau | G06.03 |
| MIG-02 | high | Trùng hoặc nhảy số version | Hai nhánh cùng tạo một version | Đánh số lại trước khi merge | G06.02 |
| MIG-04 | high | Không tương thích với bản app cũ | Đổi tên/xóa cột ngay khi app cũ còn chạy | Thêm cột, ghi đôi, backfill, chuyển đọc, rồi xóa | G06.03 |
| MIG-05 | high | NOT NULL hoặc constraint trên bảng có dữ liệu | Bản ghi cũ vi phạm, migration hỏng giữa chừng | Backfill trước; kiểm tra số dòng vi phạm | G06.03 |
| MIG-06 | high | Khóa bảng lâu | Tạo index thường, viết lại bảng lớn, ALTER kiểu cột | CREATE INDEX CONCURRENTLY, lock_timeout, chia lô | G08.01 |
| MIG-07 | high | Backfill một lệnh cho toàn bảng | UPDATE triệu dòng trong một transaction | Theo lô, chạy lại được, có tiến độ | G06.03 |
| MIG-08 | high | Không chạy được trên DB trống hoặc DB thật | Chỉ thử một trong hai | Chạy cả từ đầu và từ bản dump ẩn danh | G06.03 |
| MIG-10 | high | Không có kế hoạch lùi | Rollback app không chạy được với schema mới | Ghi rõ rollback hoặc forward-fix | G06.03 |
| MIG-09 | medium | Không có cách kiểm tra sau khi chạy | Không query xác minh | Thêm câu kiểm tra và kết quả mong đợi | G06.03 |
| MIG-11 | medium | Migration phụ thuộc code ứng dụng | Import entity/model hiện hành vào migration | Viết SQL độc lập | G06.03 |
