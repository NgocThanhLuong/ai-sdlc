# TST — Kiểm thử

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: mọi lần update.

**Nếu code này sai, test nào sẽ đỏ?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| TST-03 | critical | Sửa hoặc xóa test để cho xanh | Assertion nới lỏng, expected đổi theo output, test bị xóa trong cùng diff | Khôi phục; chỉ đổi khi rule đổi và có người duyệt | G04.01 |
| TST-01 | high | Hành vi mới không có test | Nhánh, rule, endpoint mới không được test nào chạm tới | Thêm test ở tầng thấp nhất bắt được lỗi | G04.01 |
| TST-02 | high | Bugfix không có regression test | Không có test đỏ trước khi sửa, xanh sau khi sửa | Viết test tái hiện và ghi lại lần chạy đỏ | G04.01 |
| TST-04 | high | Test không kiểm tra gì | Không assertion, chỉ not null, assert mock được gọi | Kiểm kết quả và trạng thái quan sát được | G04.01 |
| TST-05 | high | Mock chính thứ cần kiểm tra | Mock repository khi đang kiểm query, mock hàm đang test | Dùng thành phần thật hoặc container | G04.01 |
| TST-06 | high | Test bị skip hoặc không được chạy | skip, only, disabled, tên file không khớp pattern, số test giảm | Bật lại hoặc ghi lý do, chủ và hạn; so số test trước/sau | G04.03 |
| TST-10 | high | Thay đổi tích hợp chỉ có unit test | Đổi SQL, schema, contract, cấu hình DI mà không chạy với thành phần thật | Thêm integration/contract test | G04.02 |
| TST-11 | high | Test gọi dịch vụ thật có tác dụng phụ | Gửi mail, thanh toán, publish, gọi API tính tiền | Fake ở biên, chặn mạng trong test | G04.01 |
| TST-13 | high | Kết quả test không thuộc commit đang review | Log chạy ở commit khác hoặc trước lần sửa cuối | Chạy lại đúng commit, lưu lệnh và exit code | G04.03 |
| TST-07 | medium | Thiếu test biên và nhánh lỗi | Chỉ có happy path | Thêm rỗng, biên, sai kiểu, lỗi phụ thuộc, không đủ quyền | G04.01 |
| TST-08 | medium | Test chập chờn | sleep cố định, giờ hệ thống, thứ tự ngẫu nhiên, mạng thật | Đồng hồ giả, chờ theo điều kiện, seed cố định | G04.01 |
| TST-09 | medium | Test phụ thuộc lẫn nhau | Chạy riêng thì hỏng, dùng chung DB/file/biến toàn cục | Cô lập dữ liệu cho từng test | G04.01 |
| TST-12 | medium | Snapshot khổng lồ được cập nhật mù | File snapshot đổi lớn, không ai đọc | Assertion nhỏ, có chủ đích | G04.01 |
| TST-14 | medium | Tên test không nói lên rule | test1, shouldWork | Đặt theo điều kiện và kết quả mong đợi | G04.01 |
| TST-15 | medium | Test lặp lại logic của code | Expected được tính bằng cùng công thức | Dùng giá trị cụ thể tính độc lập | G04.01 |
