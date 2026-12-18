# FIL — File, upload và xử lý media

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: khi diff chạm tới.

**File độc hại, khổng lồ, trùng tên hoặc hỏng giữa chừng thì sao?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| FIL-01 | critical | Path traversal (CWE-22) | Tên file hoặc ID từ người dùng ghép vào đường dẫn | Tự sinh tên; resolve rồi kiểm nằm trong thư mục gốc | G05.02 |
| FIL-02 | high | Upload không giới hạn (CWE-434) | Không giới hạn kích thước/số lượng, tin đuôi file hoặc Content-Type | Giới hạn, kiểm nội dung thật, lưu ngoài web root | G05.02 |
| FIL-03 | high | Giải nén không an toàn | Zip slip, zip bomb | Kiểm từng entry, giới hạn tổng kích thước và số file | G05.02 |
| FIL-04 | high | Symlink bị theo ra ngoài | Đọc/ghi/xóa theo link trong thư mục người dùng kiểm soát | Từ chối symlink hoặc kiểm đường dẫn thật | G05.02 |
| FIL-05 | high | Ghi file không nguyên tử | Tiến trình khác đọc file đang ghi dở | Ghi file tạm cùng ổ đĩa rồi rename | G06.01 |
| FIL-06 | high | Hai job ghi cùng đường dẫn | Tên cố định như output.mp4 | Đường dẫn theo job ID và attempt | G06.01 |
| FIL-08 | high | Process con không timeout, không kill cả cây | ffmpeg treo, hủy chỉ dừng process cha | Timeout, kill process group, chờ thoát | G09.01 |
| FIL-09 | high | Không kiểm exit code và output | Chỉ kiểm file tồn tại | Kiểm exit code, stderr, probe thời lượng/stream | G02.01 |
| FIL-10 | high | Pipe stdout/stderr bị đầy gây treo | Mở pipe nhưng không đọc | Đọc song song hoặc chuyển ra file | G08.01 |
| FIL-07 | medium | File tạm không được dọn | Job lỗi hoặc bị kill để lại file | Thư mục tạm theo job, job dọn định kỳ | G08.01 |
| FIL-11 | medium | Hết đĩa không được xử lý | Render/ghi lớn không kiểm dung lượng | Kiểm trước, báo lỗi rõ, dọn phần dở | G08.01 |
| FIL-12 | medium | Lệch tiếng, hình, phụ đề | Cộng dồn làm tròn, fps biến thiên, sample rate khác nhau | Một timeline chuẩn, kiểm sai số cuối | G02.01 |
| FIL-13 | medium | Đường dẫn không chạy trên OS khác | Ghép bằng dấu gạch, phân biệt hoa thường, ký tự cấm Windows | Dùng thư viện path, chuẩn hóa tên | G02.01 |
