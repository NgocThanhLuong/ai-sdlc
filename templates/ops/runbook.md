# Runbook: <tên service>

Owner: <tên> · Cập nhật: <yyyy-mm-dd> · Môi trường: <dev | stg | prod>

Trang này cho người trực xử lý sự cố lúc nửa đêm: ngắn, có lệnh cụ thể, có kết quả mong đợi.

## 1. Service làm gì

Một đến ba câu: vai trò, ai gọi nó, nó gọi ai. Link tới thiết kế hoặc ADR.

## 2. Kiểm tra sống hay chết

| Kiểm tra | Lệnh hoặc link | Kết quả bình thường |
|---|---|---|
| Health | `curl -fsS <url>/health` | HTTP 200 |
| Log lỗi 15 phút gần nhất | <link dashboard hoặc lệnh> | Không có `ERROR` lặp lại |
| Dependency (DB, queue, service khác) | <lệnh> | OK |

## 3. Sự cố thường gặp

| Triệu chứng | Nguyên nhân hay gặp | Cách xử lý | Khi nào chuyển lên |
|---|---|---|---|
| <ví dụ: 5xx tăng> | <ví dụ: DB hết connection> | <lệnh, kèm kết quả mong đợi> | <ví dụ: sau 30 phút chưa hết> |

## 4. Rollback

1. Tìm phiên bản trước: <lệnh hoặc link>.
2. Triển khai lại phiên bản đó: <lệnh>.
3. Kiểm tra: mục 2.
4. Migration DB đã chạy thì xem [recovery.md](recovery.md) trước khi rollback code.

## 5. Liên hệ

| Việc | Ai | Kênh |
|---|---|---|
| Trực chính | <tên> | <kênh> |
| Chuyển lên | <tên> | <kênh> |
