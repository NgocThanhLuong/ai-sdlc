# Chuẩn logging

Mục tiêu: một dòng log trả lời được "chuyện gì, ở đâu, của yêu cầu nào, kết quả ra sao" mà không lộ dữ liệu nhạy cảm.

## Quy tắc

1. **Log có cấu trúc** (JSON, một dòng một sự kiện). `aisdlc logs` tách JSON và nhóm lỗi theo các trường dưới đây.
2. **Trường bắt buộc:** `ts` (UTC, ISO 8601), `level`, `service`, `event` (tên sự kiện nghiệp vụ, ví dụ `order.created`), `trace_id`, `result` (`ok` | `error`).
3. **`trace_id` đi xuyên service.** Nhận từ header `traceparent` hoặc `X-Request-Id`; không có thì tạo mới và trả lại trong response. Mọi lần gọi service khác mang theo.
4. **Mức log:** `ERROR` chỉ khi cần người xem; `WARN` khi tự phục hồi được (retry thành công); `INFO` cho sự kiện nghiệp vụ, không cho từng bước nhỏ; `DEBUG` tắt ở prod.
5. **Không log:** mật khẩu, token, khóa API, số thẻ, dữ liệu cá nhân (email, số điện thoại, địa chỉ) và toàn bộ body request. Cần nhận diện thì log id hoặc hash. `aisdlc guard scan` bắt secret trong code, không bắt log lúc chạy: review log mới như review code.
6. **Lỗi:** log một lần ở nơi xử lý nó, kèm `error.type`, `error.message` ngắn, và stack trace ở mức `ERROR`. Không log rồi ném lại rồi log tiếp.
7. **Cardinality:** không đưa id người dùng hay id yêu cầu vào tên metric hoặc nhãn; chỉ vào trường log.
8. **Mỗi luồng quan trọng có tín hiệu phát hiện và tín hiệu rollback** (tỉ lệ lỗi, độ trễ, hàng đợi) ghi trong release note.

## Ví dụ

```json
{"ts":"2026-12-23T08:15:02Z","level":"INFO","service":"orders","event":"order.created","trace_id":"4bf92f3577b34da6","order_id":"o-1042","result":"ok","ms":38}
```
