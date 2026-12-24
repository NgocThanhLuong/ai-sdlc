# CNC — Đồng thời

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: khi diff chạm tới; impact: writes.

**Hai luồng hoặc hai instance chạy đoạn này cùng lúc thì chuyện gì xảy ra?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| CNC-01 | high | Đọc rồi ghi không nguyên tử | Lấy giá trị, tính, ghi lại; check-exists rồi insert | UPDATE có điều kiện, unique constraint, khóa hoặc CAS | G06.01 |
| CNC-02 | high | Biến dùng chung không được bảo vệ | Field của singleton, cache map thường, list chung | Cấu trúc an toàn luồng hoặc không chia sẻ | G06.01 |
| CNC-03 | high | Deadlock | Lấy nhiều khóa khác thứ tự, gọi ngoài khi giữ khóa | Thống nhất thứ tự, thu hẹp vùng khóa, timeout | G06.01 |
| CNC-04 | high | Khóa trong process nhưng chạy nhiều instance | synchronized hoặc Lock dùng để chống chạy trùng giữa các pod | Khóa ở DB/Redis có hạn và fencing | G06.01 |
| CNC-05 | high | Khóa không được nhả | Nhánh lỗi, return sớm, process chết | finally/with; khóa phân tán phải có TTL | G06.01 |
| CNC-07 | high | Concurrency không có trần | Promise.all trên cả danh sách, tạo thread theo request | Pool hoặc semaphore | G08.01 |
| CNC-08 | high | Chặn event loop | I/O đồng bộ, tính toán nặng trong hàm async | API async hoặc đẩy sang thread/process | G06.01 |
| CNC-06 | medium | Giữ khóa khi làm I/O | Gọi mạng, ghi file trong vùng khóa | Chuẩn bị ngoài khóa, chỉ đổi trạng thái trong khóa | G08.01 |
| CNC-09 | medium | Tác vụ không ai chờ | create_task, promise, goroutine khởi tạo rồi bỏ | Giữ tham chiếu, chờ khi shutdown, bắt lỗi | G06.01 |
| CNC-10 | medium | Kết quả về sai thứ tự | Response cũ ghi đè response mới | So sequence hoặc hủy request cũ | G06.01 |
| CNC-11 | medium | Ngữ cảnh rò giữa request | ThreadLocal, MDC, tenant context không được xóa hoặc không được truyền | Xóa ở finally, truyền qua executor | G06.01 |
