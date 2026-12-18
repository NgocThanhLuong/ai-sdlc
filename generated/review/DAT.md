# DAT — Dữ liệu và transaction

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: khi diff chạm tới; impact: db, writes.

**Dữ liệu có còn đúng khi lỗi giữa chừng hoặc có nhiều người ghi không?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| DAT-03 | critical | UPDATE/DELETE sai phạm vi | Thiếu WHERE, WHERE theo biến có thể null, thiếu điều kiện tenant | Bắt buộc điều kiện; kiểm số dòng ảnh hưởng | G06.01 |
| DAT-01 | high | Thiếu transaction cho nhiều lần ghi liên quan | Hai lệnh ghi phải cùng thành công mà commit riêng | Một transaction hoặc bù trừ | G06.01 |
| DAT-02 | high | Gọi mạng trong transaction | HTTP, LLM, upload khi đang giữ connection và row lock | Đưa ra ngoài transaction | G06.01 |
| DAT-04 | high | Bất biến chỉ kiểm ở code | Không có unique, foreign key, check, not null | Thêm constraint ở DB | G06.01 |
| DAT-05 | high | Không kiểm số dòng bị ảnh hưởng | UPDATE có điều kiện trả 0 dòng nhưng vẫn báo thành công | Kiểm và trả conflict/not found | G06.01 |
| DAT-06 | high | Truy vấn N+1 | Query trong vòng lặp, lazy load khi serialize | Join, fetch theo lô | G08.01 |
| DAT-07 | high | Thiếu index cho truy vấn mới | Lọc, join, sort trên cột không index ở bảng lớn | Thêm index, xem EXPLAIN với dữ liệu thật | G08.01 |
| DAT-12 | high | Cache không được làm mới sau khi ghi | Ghi DB nhưng không invalidate, hoặc khóa cache thiếu tenant/version | Invalidate sau commit, khóa đủ thành phần | G06.01 |
| DAT-08 | medium | Isolation không đủ | Đọc số dư/tồn kho rồi quyết định ở read committed | Khóa dòng, serializable hoặc ràng buộc | G06.01 |
| DAT-09 | medium | Soft delete bị quên | Query mới không lọc deleted, unique constraint vướng bản đã xóa | Bộ lọc chung; partial unique index | G06.01 |
| DAT-10 | medium | NULL làm sai so sánh | NOT IN với NULL, cột nullable trong khác/bằng, COUNT(col) | IS DISTINCT FROM, NOT EXISTS | G06.01 |
| DAT-11 | medium | Truy vấn phụ thuộc thứ tự mặc định | LIMIT không có ORDER BY | Thêm ORDER BY duy nhất | G06.01 |
| DAT-13 | medium | JSON trong DB không có version | Đổi hình dạng JSON, bản ghi cũ không đọc được | Version hóa, đọc được cả hai dạng | G06.01 |
| DAT-14 | medium | Xóa để lại dữ liệu mồ côi | File, object storage, bản ghi con không được dọn | Luồng xóa đầy đủ hoặc job dọn | G06.01 |
