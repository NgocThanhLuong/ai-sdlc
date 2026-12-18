# Bảo mật của bộ SDLC

## Mô hình tin cậy

| Thành phần | Mức tin |
|---|---|
| Repo nguồn ai-sdlc ở phiên bản bạn chọn | Tin: cài đặt và nâng cấp chạy code từ đó |
| `scripts/sdlc*.py` trong project | Tin như mọi code của project; ai sửa được nó thì chạy được code |
| `project.json`, `install.json`, nội dung diff, tên file, log | Không tin: không được làm ghi, xóa ngoài phạm vi hay nới quyền |
| Agent AI | Không có quyền gì thêm nhờ bộ SDLC |

## Các lớp bảo vệ

- Chỉ dùng thư viện chuẩn Python. Không gửi dữ liệu ra ngoài, không tự cài phần mềm, không commit hay push.
- Ghi file nguyên tử, không đi qua symlink. Chỉ xóa file trong danh sách cố định của ai-sdlc, khi nội dung còn đúng bản đã cài; file đã sửa thì dừng lại hỏi.
- `run` không có terminal chỉ chạy lệnh khai trong `project.json`.
- Nguồn từ xa chỉ chạy khi người dùng xác nhận trong terminal, có hiện commit.
- Harness kèm theo được ghim commit và sha256. Script trong đó không gọi mạng và không chạy lệnh ngoài; một test giữ điều này.
- Bài học tự rút ra chỉ là lời khuyên, phải có bằng chứng, được che bí mật; bài học nới lỏng bảo vệ phải chờ người duyệt.
- CI chỉ có quyền đọc, action ghim theo SHA, không giữ credential.

Mỗi lỗi bảo mật đã sửa có một test dựng lại tình huống tấn công trong `tests/test_install.py`.

## Người dùng cần làm

- **Không cho phép sẵn cả `python3 scripts/sdlc.py *`** trong quyền của agent. Chỉ nên cho phép từng lệnh đọc: `check`, `check-definitions`, `status`, `version`, `review-plan`.
- Bật branch protection và CODEOWNERS cho `.ai-sdlc/`, `scripts/sdlc*.py`, `.github/workflows/`. Thiếu lớp này thì chính PR đang review có thể sửa luật hoặc validator để tự qua.
- Xem lại diff sau mỗi `upgrade` trước khi commit.

## Giới hạn đã biết

- `status: configured`, `approval` và `owners` chỉ là dữ liệu trong file. Chưa có cơ chế chứng minh đúng người đã duyệt.
- Phần chỉ dẫn (Markdown) của ba bộ harness được quét theo mẫu nguy hiểm và ký tự ẩn, nhưng chưa được đọc hết từng dòng. Xem lại trước khi dùng ở project nhạy cảm.
- Bài học trong `.ai-sdlc/lessons/` đi vào context của AI. Hãy xem lại chúng trong PR như file chỉ dẫn; bộ lọc từ khóa không bắt được mọi cách lách.
- Validator kiểm cấu trúc của báo cáo và evidence, không chứng minh test đã chạy thật.
- Luật `deny` chặn công cụ đọc file của Claude Code, không chặn hết cách đọc qua shell. Bảo vệ chắc chắn là không để bí mật trong thư mục làm việc.
- Log trong `.ai-sdlc/runs/` và bản sao lưu trong `.ai-sdlc/backup/` có thể chứa bí mật; chúng không được commit nhưng vẫn nằm trên đĩa.
- Tag phát hành chưa được ký; hãy đối chiếu commit khi lấy nguồn từ nơi khác.
- Chưa có công cụ quét secret đi kèm.
