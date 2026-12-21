# Changelog

Phiên bản theo `MAJOR.MINOR.PATCH`. Trước 1.0, MINOR có thể đổi định dạng và phần đó được ghi ở mục "Cần làm khi nâng cấp".

## Chưa phát hành

### Thay đổi
- Trình cài đặt mặc định hỏi từng phần một (ngôn ngữ, công cụ AI, harness, tự học, tiết kiệm token, kiểm tra trên GitHub) thay vì hỏi một câu chính rồi chọn gói. Bỏ qua hỏi vẫn được bằng `--preset all|default` hoặc `--yes`.

## 0.4.0 - 2026-12-18

### Thêm
- Trình cài đặt hỏi bằng lời dễ hiểu: một câu chính (Đầy đủ, Gọn, Tự chọn), nhấn Enter là chọn đầy đủ, gõ sai thì hỏi lại. Chạy `install.sh` không tham số là đủ.
- Gặp file trùng, thiếu git hoặc project đã cài thì hỏi cách xử lý ngay tại chỗ.
- `status` và cuối lệnh cài in bảng kiểm tra từng phần, kèm kết luận đủ, đúng như đã chọn, hay chưa ổn.
- `status` phát hiện cả hook tự học, hướng dẫn tiết kiệm token và luật chặn đọc file bị mất.
- `upgrade --preset all` bổ sung mọi phần còn thiếu bằng một lệnh.

### Sửa
- Chỉ ghi `.claude/settings.json` khi project dùng Claude Code.
- Cách cài công cụ ngoài có tên gói và phiên bản cụ thể.

## 0.3.0 - 2026-12-18

### Thêm
- `uninstall`: gỡ phần ai-sdlc đã cài, giữ dữ liệu của project; `--purge` xóa hết và cần xác nhận bằng tên project.
- `install.sh`, `install.ps1` và `init --preset default|all`: cài bằng một lệnh, không hỏi, không cần AI. `presets` in nội dung từng gói; cuối lệnh báo phần nào chưa gồm.
- Tự học từ lỗi theo mô hình Google Harness²: lệnh `learn`, hook Claude Code, skill `experience-learning-ai`.
- Hỗ trợ Claude, Codex, Copilot (`--providers`) và harness kèm sẵn của revfactory và drvoss (`--harness`).
- Lệnh build/test được đọc từ file build khi cài.
- [Tài liệu bảo mật](docs/security.md).

### Bảo mật
- Lệnh cài, `generate` và `token-options` không còn ghi qua symlink đặt sẵn trong project, kể cả ở file tạm.
- `project.json` và `install.json` bị sửa không còn làm mất luật `deny` của người dùng hay xóa file ngoài phạm vi ai-sdlc.
- `run` chỉ nhận lệnh đã khai trong `project.json` khi không có terminal, để không thành đường vòng qua quyền của agent.
- File trong `scripts/` của project không che được thư viện chuẩn; git không chạy `core.fsmonitor` của repo.
- Nguồn từ xa phải do người xác nhận trong terminal trước khi chạy code.
- Log của `run` chỉ chủ sở hữu đọc được; ký tự điều khiển trong tên file và log bị lọc khi in.
- Luật chặn đọc `.env` áp cho mọi thư mục con; CI ghim action theo commit SHA và không giữ credential.

### Cần làm khi nâng cấp
- Khai lệnh trong `project.json` `commands` để dùng `run unit`, `run build`. Lệnh chưa khai thì chạy trực tiếp.

## 0.2.0 - 2026-12-18

### Thêm
- Lệnh `init`, `upgrade`, `status`, `version` và bảng phân phối `.ai-sdlc/distribution.json`.
- Danh mục lỗi review theo category, lệnh `review-plan`, skill `code-review-ai`, bước `code-review` trong `Workflow-PostImplementation-AI`.
- Lựa chọn tiết kiệm token (`token-options`) và lệnh `run` rút gọn output.
- Profile `c-cpp`.

### Sửa
- `check` bỏ qua `.DS_Store` trong `generated/`.
- `review-plan` chạy được khi repo chưa có commit.

### Cần làm khi nâng cấp
- Báo cáo review phải có `review_coverage`; mỗi finding phải có `check_id`, `location`, `summary`, `failure_scenario`. Báo cáo cũ cần tạo lại.

## 0.1.0 - 2026-10-07

- Baseline đầu tiên: catalog 12 gate, 6 profile, workflows, 12 skill, kiểm tra cấu trúc. Cài bằng cách chép tay.
