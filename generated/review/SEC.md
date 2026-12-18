# SEC — Bảo mật

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: mọi lần update.

**Kẻ xấu kiểm soát đầu vào này thì làm được gì?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| SEC-01 | critical | SQL/NoSQL injection (CWE-89) | Nối chuỗi vào query, ORDER BY hoặc tên cột lấy từ request | Dùng tham số; allowlist cho tên cột | G05.02 |
| SEC-02 | critical | Command injection (CWE-78) | shell=True, nối chuỗi vào lệnh, tham số người dùng bắt đầu bằng dấu gạch | Truyền mảng tham số, không qua shell, chặn option injection | G05.02 |
| SEC-03 | critical | Thiếu kiểm tra quyền trên đối tượng (IDOR, CWE-639) | Tìm theo ID từ request mà không kiểm tra chủ sở hữu hoặc tenant | Lọc theo principal ngay trong query; test bằng user khác | G05.02 |
| SEC-04 | critical | Endpoint thiếu xác thực (CWE-306) | Route mới không nằm trong rule bảo vệ hoặc được permitAll | Mặc định từ chối; mở từng route có lý do | G05.02 |
| SEC-09 | critical | Deserialize dữ liệu không tin cậy (CWE-502) | pickle, yaml.load, ObjectInputStream, type info đa hình của Jackson | Dùng định dạng dữ liệu thuần và schema | G05.02 |
| SEC-05 | high | Thiếu kiểm tra vai trò ở server | Chỉ ẩn nút ở UI | Kiểm tra quyền ở server cho từng hành động | G05.02 |
| SEC-06 | high | XSS (CWE-79) | innerHTML, dangerouslySetInnerHTML, template tắt escape, URL javascript: | Escape theo ngữ cảnh, sanitize, CSP | G05.02 |
| SEC-07 | high | SSRF (CWE-918) | Server tải URL do người dùng đưa, theo redirect, tới IP nội bộ/metadata | Allowlist host, chặn dải IP nội bộ sau khi resolve, kiểm tra lại mỗi redirect | G05.02 |
| SEC-08 | high | CSRF (CWE-352) | Xác thực bằng cookie mà thao tác ghi không có token/SameSite | Bật CSRF token hoặc SameSite phù hợp | G05.02 |
| SEC-10 | high | XXE (CWE-611) | Parser XML để mặc định DTD/external entity | Tắt DTD và external entity | G05.02 |
| SEC-11 | high | Open redirect (CWE-601) | Chuyển hướng tới URL từ tham số | Chỉ nhận path nội bộ hoặc allowlist | G05.02 |
| SEC-12 | high | Mass assignment (CWE-915) | Bind thẳng body vào entity, có thể gán role, ownerId, status | DTO riêng cho đầu vào, allowlist trường | G05.02 |
| SEC-13 | high | Kiểm chữ ký webhook sai hoặc thiếu | Không xác minh chữ ký, so sánh thường, không chống replay | HMAC trên raw body, so sánh hằng thời gian, giới hạn timestamp | G05.02 |
| SEC-14 | high | JWT/session kiểm tra thiếu | Không kiểm exp, aud, iss, thuật toán; không thu hồi khi logout | Cấu hình verifier đầy đủ, xoay vòng session | G05.02 |
| SEC-15 | high | Mật mã yếu hoặc tự chế (CWE-327) | MD5/SHA1 cho mật khẩu, ECB, IV cố định | Argon2/bcrypt cho mật khẩu, AEAD từ thư viện chuẩn | G05.02 |
| SEC-16 | high | Số ngẫu nhiên không an toàn (CWE-338) | Math.random/random cho token, mã OTP, tên file bí mật | Dùng CSPRNG | G05.02 |
| SEC-17 | high | TLS bị tắt kiểm tra (CWE-295) | verify=False, trust-all, rejectUnauthorized false | Bật lại; thêm CA đúng cách | G05.02 |
| SEC-18 | high | CORS quá rộng | Phản chiếu Origin kèm credentials, hoặc dấu sao cho API riêng tư | Allowlist origin | G05.02 |
| SEC-21 | high | Cổng quản trị hoặc debug mở ra ngoài | Actuator, profiler, docs, DB bind 0.0.0.0 không xác thực | Bind nội bộ, yêu cầu xác thực | G05.02 |
| SEC-23 | high | Kiểm tra rồi mới dùng (TOCTOU, CWE-367) | Kiểm quyền/file/số dư xong mới thực hiện ở bước tách rời | Gộp thành thao tác nguyên tử | G05.02 |
| SEC-19 | medium | Không giới hạn tần suất hành động nhạy cảm | Login, OTP, reset mật khẩu, tạo job đắt tiền | Rate limit theo user/IP và quota | G05.02 |
| SEC-20 | medium | Thông tin nội bộ lộ qua lỗi (CWE-209) | Stack trace, SQL, đường dẫn trả cho client | Trả mã lỗi và correlation ID, log chi tiết ở server | G05.02 |
| SEC-22 | medium | ReDoS (CWE-1333) | Regex lồng lượng từ chạy trên đầu vào dài | Viết lại regex, giới hạn độ dài, engine tuyến tính | G05.02 |
