# SHL — Shell, PowerShell và script vận hành

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: khi diff chạm tới; impact: operations.

**Script này bị ngắt giữa chừng, chạy hai lần hoặc gặp biến rỗng thì làm gì?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| SHL-03 | critical | Xóa đệ quy theo biến có thể rỗng | Đường dẫn cần xóa ghép từ biến chưa kiểm tra, biến rỗng thì trỏ lên thư mục gốc | Bắt buộc biến có giá trị, kiểm đường dẫn thật nằm trong thư mục dự kiến | G11.03 |
| SHL-01 | high | Không dừng khi lỗi | Thiếu set -euo pipefail; PowerShell thiếu ErrorActionPreference Stop | Bật strict mode | G11.03 |
| SHL-02 | high | PowerShell bỏ qua exit code của lệnh ngoài | try/catch không bắt docker, git lỗi | Kiểm $LASTEXITCODE sau mỗi lệnh | G11.03 |
| SHL-04 | high | Biến không đặt trong nháy | Đường dẫn có khoảng trắng hoặc dấu sao | Đặt trong nháy, dùng mảng tham số; shellcheck | G11.03 |
| SHL-05 | high | eval hoặc Invoke-Expression với dữ liệu ngoài | Injection | Gọi trực tiếp với mảng tham số | G05.02 |
| SHL-09 | high | Secret trên dòng lệnh hoặc trong transcript | Hiện ở danh sách process, history, set -x | Biến môi trường, stdin | G05.01 |
| SHL-06 | medium | Chạy lại gây hỏng | Thêm dòng trùng, tạo lại, báo lỗi đã tồn tại | Idempotent, kiểm trạng thái trước | G11.03 |
| SHL-07 | medium | Không dọn khi bị ngắt | File tạm, lock, container, process nền còn lại | trap EXIT; try/finally | G11.03 |
| SHL-08 | medium | File tạm đoán được tên | Tên cố định trong thư mục tạm dùng chung | mktemp | G11.03 |
| SHL-10 | medium | Khác biệt GNU/BSD và phiên bản shell | sed -i, date -d, grep -P; cú pháp bash 4 trên macOS; PowerShell 5 và 7 | Nêu yêu cầu, test trên các nền | G11.03 |
| SHL-11 | medium | Chờ bằng sleep cố định | Dịch vụ chậm thì hỏng, nhanh thì phí | Vòng chờ theo điều kiện có timeout | G11.03 |
| SHL-12 | medium | Encoding và xuống dòng | CRLF trong .sh, .ps1 tiếng Việt thiếu BOM trên PowerShell 5 | .gitattributes; lưu đúng encoding | G11.03 |
