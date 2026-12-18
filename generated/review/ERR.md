# ERR — Xử lý lỗi

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: mọi lần update.

**Khi một bước hỏng, hệ thống có báo đúng và dừng ở trạng thái an toàn không?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| ERR-01 | high | Nuốt lỗi | catch rỗng, except pass, bỏ qua giá trị lỗi trả về | Xử lý, bọc thêm ngữ cảnh rồi ném tiếp, hoặc ghi lý do bỏ qua | G02.01 |
| ERR-02 | high | Báo thành công khi thực ra thất bại | catch rồi trả danh sách rỗng, null, 200 hoặc true | Trả lỗi phân biệt được với kết quả rỗng | G02.01 |
| ERR-05 | high | Để lại trạng thái dở dang | Lỗi ở bước 2 sau khi bước 1 đã ghi DB, file hoặc gọi ngoài | Transaction, bù trừ, hoặc trạng thái tiếp tục được | G02.01 |
| ERR-06 | high | Không giải phóng tài nguyên trên nhánh lỗi | File, connection, lock, process con, file tạm chỉ dọn ở nhánh thành công | try-with-resources, with, finally, defer | G02.01 |
| ERR-10 | high | Lỗi trong tác vụ nền bị mất | Thread, promise, goroutine, scheduler không ai chờ kết quả | Gắn handler lỗi, ghi trạng thái thất bại và cảnh báo | G02.01 |
| ERR-11 | high | Thất bại một phần trong batch bị che | Vòng lặp bỏ qua phần tử lỗi và vẫn báo hoàn tất | Trả số thành công/thất bại và danh sách lỗi | G02.01 |
| ERR-13 | high | Hủy bị coi là lỗi thường | Bắt cả tín hiệu cancel/interrupt rồi chạy tiếp hoặc retry | Truyền tiếp tín hiệu hủy | G02.01 |
| ERR-03 | medium | Bắt exception quá rộng | catch Exception/Throwable, except trần quanh khối lớn | Bắt đúng loại ở đúng chỗ xử lý được | G02.01 |
| ERR-04 | medium | Mất nguyên nhân gốc | Ném lỗi mới không kèm cause, chỉ log message | Giữ cause và ngữ cảnh ID | G02.01 |
| ERR-07 | medium | Log trùng ở nhiều tầng | Mỗi tầng log error rồi ném tiếp | Log một lần ở tầng xử lý cuối | G02.01 |
| ERR-08 | medium | Lỗi client bị xếp thành lỗi server | Validation sai trả 500, hoặc lỗi hệ thống trả 400 | Ánh xạ loại lỗi sang mã đúng | G02.01 |
| ERR-09 | medium | Thông báo lỗi không giúp hành động | Chỉ có "Error", "failed"; thiếu ID, giá trị, bước | Nêu việc gì hỏng, với đối tượng nào, làm gì tiếp | G02.01 |
| ERR-12 | medium | Lỗi trong finally/cleanup đè lỗi gốc | Cleanup ném exception hoặc return trong finally | Ghi nhận lỗi cleanup riêng, giữ lỗi gốc | G02.01 |
| ERR-14 | medium | Assert hoặc panic dùng cho lỗi đầu vào | Đầu vào người dùng làm sập process | Dùng lỗi nghiệp vụ; assert chỉ cho bất biến nội bộ | G02.01 |
