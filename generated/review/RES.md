# RES — Gọi dịch vụ ngoài và chịu lỗi

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: khi diff chạm tới; impact: external.

**Dịch vụ ngoài chậm, lỗi, hết quota hoặc trả rác thì sao?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| RES-01 | high | Không có timeout | Client dùng mặc định vô hạn | Đặt connect, read và tổng | G09.01 |
| RES-02 | high | Timeout trong dài hơn timeout ngoài | Tầng trên bỏ cuộc trong khi tầng dưới còn chạy và tính tiền | Deadline giảm dần theo tầng | G09.01 |
| RES-03 | high | Retry thao tác không an toàn | Retry POST tạo tài nguyên, thanh toán, sinh ảnh/video | Idempotency key hoặc tra trạng thái trước khi gửi lại | G09.02 |
| RES-04 | high | Retry nhân lên nhiều tầng | SDK, service, workflow cùng retry | Retry ở một tầng, có ngân sách | G09.03 |
| RES-06 | high | Retry lỗi vĩnh viễn | 400, 401, 403, 422 vẫn thử lại | Chỉ retry lỗi tạm thời | G09.01 |
| RES-07 | high | Tin dữ liệu trả về | Không kiểm status, content-type, schema, kích thước | Validate như đầu vào không tin cậy | G09.01 |
| RES-09 | high | Không có trần chi phí/quota | Vòng lặp hoặc retry gọi API tính tiền | Ngân sách theo job, dừng khi vượt | G09.03 |
| RES-10 | high | Timeout không rõ kết quả bị coi là thất bại | Gửi lệnh, timeout, đánh dấu lỗi rồi gửi lại | Trạng thái unknown và đối soát | G09.01 |
| RES-05 | medium | Retry không backoff/jitter hoặc bỏ qua Retry-After | Gọi lại ngay khi 429/503 | Exponential backoff có jitter, tôn trọng header | G09.03 |
| RES-08 | medium | Hỏng phụ thuộc phụ làm sập luồng chính | Analytics, thumbnail, gợi ý lỗi khiến request lỗi | Tách, cho phép thiếu | G09.03 |
| RES-11 | medium | Fallback đổi chất lượng hoặc chi phí mà không báo | Tự chuyển nhà cung cấp đắt hơn hoặc kém hơn | Theo policy; ghi nhà cung cấp đã dùng | G09.01 |
| RES-12 | medium | Không đóng response/client | Stream chưa đọc hết, session không close | Quản lý vòng đời, đóng khi shutdown | G09.01 |
