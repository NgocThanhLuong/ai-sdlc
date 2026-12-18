# DBO — Vận hành cơ sở dữ liệu, cache và lưu trữ

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: khi diff chạm tới; impact: operations.

**Mất máy chủ DB ngay bây giờ thì mất bao nhiêu dữ liệu và mất bao lâu để chạy lại?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| DBO-01 | high | Backup chưa từng khôi phục thử | Chỉ có file dump hoặc thông báo thành công | Khôi phục định kỳ, đo thời gian | G06.01 |
| DBO-02 | high | Backup cùng máy, cùng tài khoản với dữ liệu | Hỏng đĩa hoặc lộ tài khoản là mất cả hai | Bản ngoài, bất biến, mã hóa | G06.01 |
| DBO-03 | high | Tổng kết nối vượt max_connections | Pool nhân số replica, worker, job, rollout gấp đôi | Tính tổng; PgBouncer | G08.01 |
| DBO-04 | high | PgBouncer transaction mode với tính năng theo session | SET, advisory lock session, LISTEN, prepared statement | Đổi mode hoặc cấu hình client | G06.01 |
| DBO-06 | high | Đọc replica ngay sau khi ghi | Trễ nhân bản khiến người dùng thấy dữ liệu cũ | Đọc primary cho read-your-writes | G06.01 |
| DBO-07 | high | App dùng tài khoản quản trị DB | superuser/owner cho runtime | Tách tài khoản migrate và runtime | G05.02 |
| DBO-08 | high | Redis vừa làm cache vừa làm dữ liệu chính | maxmemory-policy allkeys-* xóa mất queue/lock | Tách instance, noeviction cho dữ liệu cần giữ | G08.01 |
| DBO-11 | high | Nâng major DB không có kế hoạch | Đổi tag postgres:16 sang 17 trên volume cũ không khởi động được | pg_upgrade hoặc dump/restore đã thử | G06.01 |
| DBO-05 | medium | Transaction treo cản VACUUM | idle in transaction, replication slot bỏ quên | idle_in_transaction_session_timeout, cảnh báo slot | G08.01 |
| DBO-09 | medium | Redis không persistence mà dùng làm queue | Mất việc khi restart | AOF hoặc broker bền vững | G06.01 |
| DBO-10 | medium | Khóa Redis không TTL hoặc khóa quá lớn | KEYS, DEL khóa hàng triệu phần tử chặn server | TTL, SCAN, UNLINK | G08.01 |
| DBO-12 | medium | Không theo dõi đĩa, khóa, slow query | Biết khi đã đầy | Cảnh báo đĩa, lag, deadlock, pg_stat_statements | G10.02 |
| DBO-13 | medium | Object storage không lifecycle/versioning | File mồ côi tăng chi phí; xóa nhầm không lấy lại được | Lifecycle, versioning, job đối soát | G06.01 |
