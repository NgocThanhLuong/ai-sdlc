# AIC — Lỗi đặc trưng của code do AI viết

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: mọi lần update.

**Đoạn này đúng thật hay chỉ trông có vẻ đúng?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| AIC-02 | critical | Package không có thật hoặc tên gần giống | Dependency mới lạ, ít tải, vừa tạo, sai chính tả | Kiểm tra registry, chủ sở hữu, repo trước khi cài | G11.01 |
| AIC-03 | critical | Tuyên bố đã test mà không có output | Ghi "đã kiểm tra", "all tests pass" nhưng không có lệnh, số test, exit code | Chuyển NotRun và chạy thật | G04.03 |
| AIC-01 | high | API, tham số hoặc option không tồn tại | Tra chữ ký trong đúng phiên bản thư viện đã khóa | Đối chiếu source/docs của phiên bản đó; chạy thử | G11.01 |
| AIC-04 | high | Stub hoặc dữ liệu giả ở đường chạy thật | Trả giá trị cố định, "in a real implementation", TODO trong hàm được gọi | Hiện thực hoặc báo lỗi chưa hỗ trợ | G02.01 |
| AIC-05 | high | Code viết riêng để qua test | Nhánh if cho đúng giá trị trong test, phát hiện môi trường test | Xóa; thêm test với đầu vào khác | G02.01 |
| AIC-06 | high | Fallback im lặng che lỗi | try cách A, hỏng thì âm thầm dùng B hoặc giá trị mặc định | Bỏ fallback hoặc ghi log, metric và cho người dùng biết | G02.01 |
| AIC-10 | high | Xóa mất xử lý cũ khi viết lại | So bản cũ: mất nhánh biên, workaround, comment cảnh báo | Khôi phục hoặc chứng minh không còn cần | G02.01 |
| AIC-13 | high | Giả định ngầm không được nêu | AI tự chọn ý nghĩa khi yêu cầu mơ hồ | Liệt kê giả định trong handoff, hỏi owner | G01.01 |
| AIC-14 | high | Chỉ sửa một đầu của contract | Backend đổi mà worker, UI, schema, docs chưa đổi | Dò mọi bên dùng contract và sửa cùng lúc | G02.01 |
| AIC-07 | medium | Phòng thủ thừa | Kiểm null với thứ không thể null, try/catch quanh mọi dòng | Giữ ở biên, bỏ ở trong | G03.01 |
| AIC-08 | medium | Viết lại thứ repo đã có | Helper mới trùng chức năng helper cũ | Tìm trong repo trước, dùng lại | G03.01 |
| AIC-09 | medium | Sửa ngoài phạm vi yêu cầu | Đổi format, đổi tên, "tiện tay cải thiện" | Hoàn tác phần không được yêu cầu | G03.02 |
| AIC-11 | medium | Trộn pattern của framework/phiên bản khác | Cú pháp cũ, API đã deprecated, idiom của ngôn ngữ khác | Theo phiên bản và quy ước của repo | G03.03 |
| AIC-12 | medium | Comment và tài liệu nói quá | Mô tả tính năng mà code không có | Sửa cho khớp code | G12.01 |
