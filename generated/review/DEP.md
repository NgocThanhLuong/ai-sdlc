# DEP — Dependency và build

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: khi diff chạm tới.

**Thứ vừa thêm có cần, có an toàn và build lại có ra cùng kết quả không?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| DEP-01 | high | Dependency có lỗ hổng đã biết | Chạy audit/SCA trên lockfile mới | Nâng phiên bản hoặc ghi ngoại lệ có hạn | G11.01 |
| DEP-03 | high | Lockfile không khớp manifest | Sửa manifest mà không cập nhật lock, hoặc CI cài không theo lock | Cập nhật lock; dùng npm ci hoặc tương đương | G11.01 |
| DEP-05 | high | License không phù hợp | GPL/AGPL, phi thương mại, model weight có điều kiện | Kiểm với policy license trước khi dùng | G11.01 |
| DEP-07 | high | Script cài đặt hoặc nguồn lạ | postinstall, registry khác, URL git không ghim commit | Ghim SHA/checksum, xem nội dung script | G11.01 |
| DEP-02 | medium | Dependency không cần thiết | Thêm thư viện lớn cho một hàm nhỏ | Dùng thư viện chuẩn hoặc thứ đã có | G11.01 |
| DEP-04 | medium | Phiên bản thả nổi | latest, dấu sao, khoảng quá rộng | Ghim phiên bản | G11.01 |
| DEP-06 | medium | Nâng major lẫn trong PR khác | Đổi major không đọc changelog | PR riêng và test tích hợp | G11.01 |
| DEP-08 | medium | Dependency test nằm ở runtime | Thư viện test/lint trong bản production | Chuyển sang dev scope | G11.01 |
| DEP-09 | medium | Xung đột phiên bản bắc cầu | Hai phiên bản cùng thư viện, cảnh báo bị bỏ qua | Căn chỉnh qua BOM/constraints | G11.01 |
| DEP-10 | medium | Build phụ thuộc máy cá nhân | Cần file ngoài repo, mạng, công cụ cài sẵn | Khai báo và kiểm tra trong CI sạch | G11.01 |
