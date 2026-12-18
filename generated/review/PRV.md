# PRV — Bí mật và dữ liệu cá nhân

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: mọi lần update.

**Có bí mật hay dữ liệu cá nhân nào đi tới nơi không nên tới không?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| PRV-01 | critical | Secret trong code, config hoặc test (CWE-798) | Key, token, mật khẩu, private key, connection string thật | Thu hồi và xoay key, rồi chuyển sang secret store; xóa dòng là chưa đủ | G05.01 |
| PRV-02 | critical | Secret đã nằm trong lịch sử git | Secret bị xóa ở commit sau nhưng còn ở commit trước | Thu hồi key ngay | G05.01 |
| PRV-03 | high | Secret hoặc token bị log | Log header Authorization, request đầy đủ, URL có token, env | Che trường nhạy cảm ở logger | G05.01 |
| PRV-04 | high | PII trong log, metric hoặc trace | Email, số điện thoại, địa chỉ, nội dung người dùng | Dùng ID nội bộ; che hoặc bỏ | G05.01 |
| PRV-05 | high | API trả dư trường nhạy cảm | Serialize thẳng entity, có hash mật khẩu, token, ghi chú nội bộ | DTO đầu ra allowlist | G05.01 |
| PRV-06 | high | Secret lọt xuống frontend bundle | Biến VITE_, NEXT_PUBLIC_, REACT_APP_ chứa key bí mật | Gọi qua server | G05.01 |
| PRV-08 | high | Gửi dữ liệu người dùng cho bên thứ ba chưa được phép | Thêm SDK analytics, LLM, dịch vụ ngoài nhận nội dung | Kiểm tra consent/policy; giảm dữ liệu gửi đi | G05.01 |
| PRV-07 | medium | Secret trong URL hoặc tham số dòng lệnh | Token ở query string, mật khẩu hiện trong ps | Đưa vào header, stdin hoặc file quyền hẹp | G05.01 |
| PRV-09 | medium | Không có thời hạn lưu và cách xóa | Bảng, bucket, file tạm chứa dữ liệu cá nhân giữ mãi | Quy định retention và luồng xóa đủ mọi bản sao | G05.01 |
| PRV-10 | medium | Dữ liệu thật trong fixture hoặc ảnh chụp | Email, tên, token thật trong test, docs, evidence | Thay bằng dữ liệu giả | G05.01 |
| PRV-11 | medium | File bí mật quyền quá rộng hoặc thiếu ignore | .env, khóa, dump DB đọc được bởi mọi user hoặc git theo dõi | Quyền 600 và thêm vào .gitignore/.dockerignore | G05.01 |
