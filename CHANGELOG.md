# Changelog

Phiên bản theo `MAJOR.MINOR.PATCH`. Trước 1.0, MINOR có thể đổi định dạng và phần đó được ghi ở mục "Cần làm khi nâng cấp".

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
