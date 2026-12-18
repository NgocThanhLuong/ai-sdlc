# MNT — Dễ đọc và bảo trì

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: mọi lần update.

**Người chưa viết đoạn này có hiểu và sửa an toàn được không?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| MNT-01 | medium | Tên gây hiểu sai | get nhưng có ghi, isX trả không phải boolean, tên cũ sau khi đổi nghĩa | Đổi tên theo hành vi thật | G03.01 |
| MNT-03 | medium | Hàm quá dài hoặc lồng sâu | Phải cuộn và nhớ nhiều trạng thái, hơn 3 tầng lồng | Guard clause, tách hàm theo bước | G03.01 |
| MNT-04 | medium | Số và chuỗi ma thuật | Hằng số nghiệp vụ không tên hoặc lặp nhiều nơi | Đặt hằng có tên, đơn vị và nguồn | G03.01 |
| MNT-05 | medium | Copy-paste có chỉnh nhẹ | Hai khối gần giống, dễ sửa một quên một | Gộp phần chung nếu thay đổi cùng lý do | G03.01 |
| MNT-08 | medium | Comment sai với code | Comment mô tả hành vi trước khi sửa | Cập nhật hoặc xóa | G03.01 |
| MNT-10 | medium | Mẹo khó hiểu không có giải thích | Workaround, thứ tự bắt buộc, sleep, ép kiểu | Ghi lý do và link issue | G03.01 |
| MNT-12 | medium | TODO/FIXME không có chủ | Không link ticket, không điều kiện hoàn thành | Tạo debt item hoặc làm luôn | G03.01 |
| MNT-13 | medium | Tắt cảnh báo linter hoặc type checker | suppress, ignore, any, nolint không kèm lý do | Sửa gốc; nếu cần tắt thì hẹp phạm vi và ghi lý do | G03.01 |
| MNT-02 | low | Tên mơ hồ | data, tmp, handle2, process ở phạm vi rộng | Đặt theo khái niệm nghiệp vụ | G03.01 |
| MNT-06 | low | Code bị comment lại | Khối code cũ để dự phòng | Xóa, git đã giữ lịch sử | G03.01 |
| MNT-07 | low | Biến, import, tham số, file không dùng | Linter báo hoặc không có nơi tham chiếu | Xóa | G03.01 |
| MNT-09 | low | Comment kể lại code | Nhắc lại dòng dưới thay vì nêu lý do | Chỉ giữ lý do, ràng buộc, cảnh báo | G03.01 |
| MNT-11 | low | Lệch quy ước của repo | Khác cách đặt tên, cấu trúc, xử lý lỗi của file lân cận | Theo quy ước sẵn có | G03.01 |
| MNT-14 | low | Log hoặc code debug còn sót | console.log, print, cờ debug bật sẵn | Xóa | G03.01 |
