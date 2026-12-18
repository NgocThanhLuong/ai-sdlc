# RST — Rust

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: stack rust; mọi diff có stack này.

**Có đường nào panic, chặn executor hoặc dùng unsafe không có căn cứ không?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| RST-02 | critical | unsafe không nêu bất biến | Không có chú thích SAFETY, không test Miri | Bỏ unsafe hoặc chứng minh và cô lập | R01 |
| RST-01 | high | unwrap/expect trên đường chạy thật | Đầu vào, I/O, lock, parse | Trả Result với ngữ cảnh | R01 |
| RST-03 | high | Chặn trong async | std::fs, thread::sleep, tính nặng trong task | spawn_blocking hoặc API async | R03 |
| RST-04 | high | Giữ std Mutex guard qua await | Deadlock hoặc future không Send | Thu hẹp phạm vi, tokio Mutex khi thật cần | R03 |
| RST-05 | high | Future không an toàn khi bị hủy | select! bỏ nhánh giữa chừng làm mất dữ liệu | Dùng thao tác cancel-safe | R03 |
| RST-06 | high | Tràn số ở bản release | Phép tính từ đầu vào, ép as làm cắt số | checked_*/try_from | R01 |
| RST-07 | medium | clone để né borrow checker | Sao chép lớn trên đường nóng | Mượn hoặc Arc | R01 |
| RST-08 | medium | JoinHandle bị bỏ | Lỗi/panic của task không ai thấy | Chờ hoặc JoinSet | R03 |
| RST-09 | medium | serde bỏ qua trường lạ | Gõ sai cấu hình không báo | deny_unknown_fields khi phù hợp | R02 |
| RST-10 | medium | Feature flag không được build/test | Chỉ kiểm feature mặc định | CI chạy các tổ hợp hỗ trợ | R05 |
