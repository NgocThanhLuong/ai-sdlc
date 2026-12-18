# NWK — Mạng, DNS, TLS, proxy và load balancer

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: khi diff chạm tới; impact: operations.

**Request đi qua từng chặng với timeout, header, kích thước và chứng chỉ nào?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| NWK-01 | high | Timeout giữa các tầng ngược nhau | LB 60 giây, proxy 30 giây, app 120 giây; keep-alive app ngắn hơn LB gây 502 | Giảm dần vào trong; keep-alive app dài hơn LB | G09.01 |
| NWK-02 | high | SSE/WebSocket bị đệm hoặc cắt | proxy_buffering bật, thiếu header Upgrade | Tắt buffering cho route đó, nâng read timeout | G11.03 |
| NWK-04 | high | Header X-Forwarded-For bị tin sai | Nối thêm giá trị client gửi, rate limit theo IP giả | Ghi đè ở biên, khai proxy tin cậy | G05.02 |
| NWK-05 | high | TLS cũ hoặc chứng chỉ sắp hết hạn | TLS 1.0/1.1, gia hạn tay, thiếu chain | TLS 1.2 trở lên, tự gia hạn, cảnh báo trước hạn | G05.02 |
| NWK-07 | high | alias/location sai gây đọc file ngoài | location không có gạch chéo cuối đi cùng alias | Khớp dấu gạch chéo; test ../ | G05.02 |
| NWK-09 | high | Proxy tự retry request ghi | proxy_next_upstream với non_idempotent | Chỉ retry GET và lỗi kết nối | G09.02 |
| NWK-10 | high | Health check LB sai | Kiểm trang chủ hoặc chỉ port TCP | Endpoint readiness, ngưỡng hợp lý | G11.03 |
| NWK-13 | high | Đường vào vòng qua lớp bảo vệ | Origin gọi được trực tiếp, bỏ qua WAF/CDN/auth proxy | Chỉ nhận từ proxy, mTLS hoặc allowlist | G05.02 |
| NWK-03 | medium | Giới hạn body không khớp app | client_max_body_size mặc định 1m trả 413 | Đặt theo route và thống nhất | G11.03 |
| NWK-06 | medium | Thiếu HSTS, CSP, nosniff | Header bị mất khi location con khai add_header | Include chung, test header | G05.02 |
| NWK-08 | medium | DNS upstream bị giữ cứng | Nginx phân giải một lần lúc khởi động; JVM cache DNS lâu | resolver và biến; TTL DNS hợp lý | G11.03 |
| NWK-11 | medium | SPA và API route đè nhau | try_files trả index.html 200 cho API hoặc asset thiếu | Tách location, 404 đúng | G11.03 |
| NWK-12 | medium | Cache và nén cấu hình sai | index.html bị cache dài, asset có hash lại không cache | no-cache cho index, immutable cho asset | G08.01 |
| NWK-14 | medium | Không rate limit ở biên | Login, upload, endpoint đắt tiền | limit_req theo khóa đúng | G05.02 |
