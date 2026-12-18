# CIC — CI/CD pipeline

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: khi diff chạm tới; impact: release.

**Pipeline có đỏ khi cần đỏ, và ai có thể dùng nó để lấy secret?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| CIC-01 | critical | Chạy code PR lạ với secret | pull_request_target hoặc workflow_run kèm checkout code PR | Tách workflow, không cấp secret | G05.02 |
| CIC-02 | critical | Script injection | Chèn title, branch, comment của PR thẳng vào run | Truyền qua env, đặt trong nháy | G05.02 |
| CIC-03 | high | permissions không khai hoặc quá rộng | GITHUB_TOKEN có quyền ghi không cần | contents: read, mở riêng từng job | G05.02 |
| CIC-04 | high | Action bên thứ ba ghim theo tag | Tag có thể bị trỏ lại | Ghim commit SHA | G11.01 |
| CIC-05 | high | CI xanh giả | Toán tử or true, continue-on-error, pipe làm mất exit code, test 0 case | pipefail, kiểm số test | G04.03 |
| CIC-06 | high | Job bắt buộc bị bỏ qua mà vẫn merge được | Điều kiện if/paths làm job skipped, required check không khớp tên | Job tổng kết luôn chạy và kiểm kết quả | G04.03 |
| CIC-07 | high | Build lại cho từng môi trường | Staging và prod là hai artifact khác nhau | Build một lần, promote theo digest | G12.02 |
| CIC-09 | high | Deploy chạy chồng nhau | Hai lần push cùng deploy; hoặc hủy giữa lúc migration | concurrency group, không cancel khi deploy | G12.02 |
| CIC-10 | high | Production không có bước duyệt | Job deploy chạy thẳng từ push | Environment có reviewer bắt buộc | G12.02 |
| CIC-08 | medium | Cache bị đầu độc hoặc cũ | Khóa không có lockfile/OS; PR ghi cache cho nhánh chính | Khóa đủ thành phần, tách phạm vi | G11.01 |
| CIC-11 | medium | Secret lộ qua log hoặc artifact | echo, set -x, upload cả thư mục làm việc | Che, kiểm nội dung artifact | G05.01 |
| CIC-12 | medium | Thiếu quét | Không SCA, secret scan, image scan, SBOM | Thêm, có ngưỡng chặn rõ | G11.01 |
| CIC-13 | medium | Job không timeout | Treo tới hạn mặc định nhiều giờ | timeout-minutes | G11.01 |
| CIC-14 | medium | Tự chạy lại test đỏ cho tới khi xanh | retry che test chập chờn | Ghi nhận flaky, sửa có hạn | G04.03 |
