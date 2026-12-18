# PER — Hiệu năng và tài nguyên

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: khi diff chạm tới; impact: performance.

**Dữ liệu lớn gấp 100 lần hoặc tải gấp 10 lần thì điểm nào gãy trước?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| PER-01 | high | Độ phức tạp xấu trên dữ liệu lớn | Vòng lồng nhau, tìm tuyến tính trong vòng lặp | Dùng map/set, sắp xếp một lần | G08.01 |
| PER-02 | high | Tải toàn bộ vào bộ nhớ | findAll, đọc cả file/video/response lớn | Stream, phân trang, giới hạn kích thước | G08.01 |
| PER-03 | high | Rò bộ nhớ | Cache, map, listener, danh sách chỉ tăng | Giới hạn kích thước, TTL, hủy đăng ký | G08.01 |
| PER-04 | high | Tạo client/connection cho mỗi lần gọi | new HttpClient, engine, model trong hàm xử lý | Dùng lại qua pool/singleton | G08.01 |
| PER-05 | high | Pool cạn | Giữ connection lâu, pool nhỏ hơn concurrency, gọi lồng cần hai connection | Tính lại kích thước, rút ngắn thời gian giữ | G08.01 |
| PER-11 | high | Không giải phóng GPU/VRAM hoặc model | Nạp model mới khi model cũ còn giữ bộ nhớ | Unload tường minh, giới hạn job GPU đồng thời | G08.01 |
| PER-06 | medium | Gọi ngoài tuần tự khi độc lập | Chuỗi await từng cái | Chạy song song có trần hoặc API theo lô | G08.01 |
| PER-07 | medium | Tính lại thứ không đổi | Parse config, compile regex, nạp model mỗi request | Tính một lần; cache có invalidation | G08.01 |
| PER-08 | medium | Cache stampede | Hết hạn đồng loạt, mọi request cùng tính lại | Single-flight, TTL có jitter | G08.01 |
| PER-09 | medium | Polling quá dày | setInterval ngắn, vòng lặp sleep ngắn | Đẩy sự kiện, backoff, dừng khi tab ẩn | G08.01 |
| PER-10 | medium | Tối ưu không có số đo | Code phức tạp hơn với lý do nhanh hơn | Benchmark trước/sau hoặc bỏ | G08.01 |
