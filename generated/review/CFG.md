# CFG — Cấu hình và biến môi trường

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: khi diff chạm tới.

**Thiếu hoặc sai cấu hình thì có biết ngay lúc khởi động không?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| CFG-01 | high | Cấu hình thiếu chỉ phát hiện khi dùng tới | Đọc env trong đường chạy, không validate lúc khởi động | Validate khi start và báo tên biến | G11.02 |
| CFG-02 | high | Mặc định không an toàn | Debug bật, auth tắt, mật khẩu mặc định khi thiếu env | Mặc định an toàn; production thiếu thì dừng | G11.02 |
| CFG-09 | high | Đổi tên biến làm bản triển khai cũ im lặng dùng mặc định | Biến cũ bị bỏ không cảnh báo | Đọc cả hai trong giai đoạn chuyển và cảnh báo | G11.02 |
| CFG-03 | medium | Gắn cứng giá trị triển khai | URL, cổng, đường dẫn máy cá nhân, tên bucket | Đưa ra cấu hình | G11.02 |
| CFG-04 | medium | Cùng giá trị khai ở nhiều nơi bị lệch | compose, .env.example, code, docs khác nhau | Một nguồn; kiểm tra trong CI | G11.02 |
| CFG-05 | medium | Biến boolean/số parse sai | Chuỗi "false" được coi là true, số có khoảng trắng | Parser có kiểu | G11.02 |
| CFG-06 | medium | Thứ tự ưu tiên cấu hình không rõ | Env, file, DB, UI đè nhau | Ghi rõ thứ tự và test | G11.02 |
| CFG-07 | medium | Cờ tính năng không có hạn gỡ | Flag mới không chủ, không ngày xóa | Ghi owner và điều kiện gỡ | G11.02 |
| CFG-08 | medium | Chỉ test một trạng thái của cờ | Nhánh tắt không ai chạy | Test cả bật và tắt | G11.02 |
