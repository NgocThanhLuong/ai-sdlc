# THIẾT KẾ NHÁP — Ghi nhận phản ánh của người dùng để cải tiến

Phiên bản 0.1 · Ngày 06/12/2026 · Trạng thái **Đã duyệt** (owner, 2026-12-23)

Tài liệu con của [ai-sdlc-portable.md](ai-sdlc-portable.md). Phản ánh được **ai-sdlc** ghi nhận; việc tự đề xuất cải tiến harness dùng thêm **Google Harness²** (mục 6), theo xác nhận của người dùng ngày 06/12/2026.

## 1. Mục tiêu

Mỗi lần người dùng sửa sai AI, phàn nàn hoặc góp ý quy trình, phản ánh đó phải:

1. Được **ghi lại**, không trôi mất theo hội thoại.
2. Được **phân loại và giao người xử lý**.
3. Được **sửa tận gốc**: sửa skill, sub-agent, luật hay template, không chỉ sửa lần đó.
4. Có **bằng chứng không tái phát**: mỗi bản sửa kèm một golden task tái hiện lỗi cũ.

## 2. Nguồn ghi nhận

| Nguồn | Cách ghi |
|---|---|
| Người dùng sửa sai hoặc phàn nàn trong hội thoại | Luật trong AGENTS.md: agent ghi bằng `ai-sdlc feedback add`, tóm tắt bằng lời của mình và nói cho người dùng biết đã ghi |
| Người dùng chủ động | `ai-sdlc feedback add "<nội dung>"` |
| Hệ thống tự ghi | Cổng duyệt bị từ chối, finding blocking của reviewer, Converge `Blocked`, PR bị yêu cầu sửa |

## 3. Bản ghi `.ai-sdlc/feedback/FB-<số>.json`

```json
{
  "id": "FB-0012",
  "date": "2026-12-06",
  "source": "user",
  "tool": "cursor",
  "run_id": "RUN-2026-12-06-0012",
  "req_id": "REQ-042",
  "category": "process-violation",
  "summary": "Agent sửa file test đã khóa để test xanh.",
  "quote": "sai rồi, đừng sửa test",
  "affected": ["agent:implementer-AI", "rule:locked-tests"],
  "severity": "high",
  "scope": "engine",
  "status": "New",
  "fix_refs": [],
  "regression_refs": [],
  "reviewed_by": null
}
```

| Loại (`category`) | Ví dụ |
|---|---|
| `wrong-output` | Code sai, tài liệu sai |
| `process-violation` | Bỏ qua cổng, sửa test đã khóa, sửa ngoài phạm vi |
| `misunderstood-requirement` | Hiểu sai yêu cầu |
| `docs-quality` | Tài liệu dài, khó hiểu, sai giọng |
| `tooling` | CLI, hook, adapter lỗi |
| `experience` | Hỏi thừa, chậm, báo cáo khó đọc |
| `suggestion` | Đề xuất cải tiến |

`scope`: `project` (chỉ project này) hoặc `engine` (lỗi của chính ai-sdlc, áp dụng cho mọi project).

## 4. Vòng đời

`New` → `Triaged` → `Planned` → `Fixing` → `Verifying` → `Closed`

Nhánh phụ: `Duplicate`, `Rejected`, `Deferred` (phải có lý do; `Deferred` có ngày xem lại).

**Điều kiện `Closed`:** có `fix_refs` (PR sửa), có `regression_refs` (golden task hoặc test tái hiện lỗi cũ và nay pass), có `reviewed_by` là người. Validator dùng chung kiểu kiểm tra với sổ nợ kỹ thuật.

## 5. Từ phản ánh tới cải tiến

1. **Triage định kỳ** do owner của project: gộp trùng, chọn mức độ, quyết định `scope`.
2. **Sửa tận gốc** bằng PR: định nghĩa sub-agent, skill, luật AGENTS.md, template hoặc CLI. Không có thay đổi nào tự áp dụng (A9 trong [ai-sdlc-subagents.md](ai-sdlc-subagents.md)).
3. **Chặn tái phát:** thêm golden task vào bộ đánh giá (A8); lỗi cũ quay lại thì bộ đánh giá fail.
4. **Đưa lên engine:** `ai-sdlc feedback promote FB-0012` soạn sẵn issue cho repo ai-sdlc, đã bỏ dữ liệu riêng của project. **Người dùng xác nhận** trước khi gửi.
5. **Đo:** số phản ánh theo loại, thời gian xử lý, tỷ lệ tái phát (M8).

## 6. Tích hợp Google Harness²

> Cập nhật 18/12/2026: vòng tự học đã làm ở bản 0.3.0 theo [docs/learning.md](../learning.md), không gọi Harness². Phần dưới (chạy Harness² thật để đề xuất harness) vẫn là thiết kế, chưa làm: kiểm tra repo cho thấy nó chỉ chạy ba bộ benchmark có sẵn, muốn chạy task riêng phải viết thêm benchmark.

### 6.1 Harness² là gì

[Harness²](https://github.com/google-research/harness2) (Apache-2.0) là framework nghiên cứu của Google Cloud AI Research. Nó cải tiến **harness** (prompt, công cụ, memory, skill, sub-agent… bao quanh model) mà không đổi model, theo vòng **Propose–Probe–Compose**:

1. Chạy harness hiện tại trên một task làm mốc.
2. Đề xuất các chỉnh sửa (chung và riêng theo lĩnh vực).
3. Chạy thử từng chỉnh sửa trên cùng task.
4. Ghép bản harness mới từ khác biệt hành vi giữa các lần chạy, kèm các bài học có bằng chứng.

Tám thành phần sửa được: system prompt, guardrails, memory, tool guidance, subagents, skills, scripts, plugins.

**Điểm cần biết trước khi dựa vào** (theo README của repo, trừ chỗ ghi khác):
- **Không phải sản phẩm chính thức** của Google.
- Executor được tài liệu hóa chỉ có **OpenCode và Codex**. Không thấy hỗ trợ chạy qua Claude Code, Cursor, Copilot hay Kiro.
- Vòng lặp **không cần đáp án đúng**, nên cũng **không đảm bảo bản mới đúng hơn**.
- **Executor có mạng không giới hạn, và Codex chạy với sandbox bị tắt.** Có báo cáo một lượt chạy tự tải về rubric chấm điểm (nguồn thứ cấp).
- **Tốn chi phí model:** một bài viết thứ cấp ước tính khoảng 4×k lượt chạy executor cho mỗi task ở chế độ song song.
- Cần Python 3.12 + `uv` trên Linux; lượt chạy có model cần Vertex AI và `gcloud`.
- Kết quả benchmark là số tự công bố của tác giả.

### 6.2 Vai trò trong ai-sdlc

ai-sdlc có thứ Harness² thiếu: **đáp án từ phản ánh thật** (golden task của từng feedback). Harness² có thứ ai-sdlc thiếu: **cơ chế tự đề xuất và thử chỉnh sửa harness**. Vì vậy:

- **Harness²** chỉ **đề xuất** bản harness tốt hơn.
- **ai-sdlc** **chấm** đề xuất bằng golden task, và **người** quyết định có áp dụng hay không.

| Thành phần Harness² | Nguồn tương ứng trong ai-sdlc | Khi nhập về |
|---|---|---|
| system prompt | Khối luật AGENTS.md (sinh từ engine) | Đề xuất sửa nguồn canonical |
| guardrails | Luật chặn (hook, `check`, CI) | **Chỉ được siết thêm**; mọi thay đổi nới lỏng bị từ chối |
| memory | Bài học → bản ghi feedback `suggestion` | Không tự áp dụng |
| tool guidance | Hướng dẫn dùng CLI trong adapter | Đề xuất sửa nguồn canonical |
| subagents | Định nghĩa sub-agent trong engine | Đề xuất sửa nguồn canonical |
| skills | Skills trong engine | Đề xuất sửa nguồn canonical |
| scripts, plugins | CLI, adapter | Chỉ thành feedback `suggestion`; sửa code đi theo quy trình SDD bình thường |

### 6.3 Luồng chạy

**Ai chạy, khi nào (FQ7):** owner của engine ai-sdlc, mỗi tháng một lần, có trần chi phí cho mỗi lần chạy ghi trong cấu hình; vượt trần thì dừng.

1. **Chọn task.** Từ các feedback có golden task, chọn một nhóm nhỏ làm bộ task cho Harness².
2. **Xuất harness.** `ai-sdlc harness export --format harness2` chuyển định nghĩa canonical (luật, skill, sub-agent, hướng dẫn công cụ) sang cấu trúc thư mục của Harness². Cấu trúc file chính xác phải kiểm tra lại ở giai đoạn 0.
3. **Chọn executor (FQ5).** `ai-sdlc harness run` tự nhận diện executor có sẵn trên máy (Codex, OpenCode) rồi hỏi người dùng chạy bằng executor nào.
   - Không có executor nào: ghi chú vào run log và đề xuất làm executor tùy biến cho tool đang dùng (ví dụ chạy Claude Code ở chế độ headless), nếu Harness² cho phép cắm executor mới.
   - Không làm được executor tùy biến: cảnh báo và dừng, không chạy.
4. **Chạy trong sandbox.** Container hoặc máy ảo riêng, mạng bị giới hạn, **không có credential của project**, chỉ dùng **repo mẫu hoặc bản đã làm sạch** (FQ6), `--k` nhỏ, có trần chi phí. `ai-sdlc harness run` kiểm tra các điều kiện này trước, thiếu thì từ chối.
5. **Nhập về.** `ai-sdlc harness import <thư mục kết quả>` chuyển bản harness được chọn thành thay đổi trên nguồn canonical, trên một nhánh mới. Bài học thành feedback `suggestion`.
6. **Chấm bằng ai-sdlc.** Chạy bộ golden task trên harness cũ và mới. Chỉ mở PR khi bản mới không làm hỏng golden task nào và cải thiện ít nhất một.
7. **Người duyệt PR** theo Q4. Không bao giờ tự áp dụng (A9).

Harness² là **tích hợp tùy chọn**, chạy tách biệt. Lõi ai-sdlc vẫn chỉ dùng thư viện chuẩn Python và không phụ thuộc Harness².

**Khác biệt giữa các tool:** Harness² chỉ thử trên Codex/OpenCode. Cải tiến có ích ở đó chưa chắc có ích ở Claude Code, Cursor, Copilot hay Kiro, nên golden task cần được chạy thêm trên các tool đó trước khi kết luận.

## 7. Riêng tư và an toàn

- Ghi **tóm tắt kèm một trích dẫn ngắn** lời người dùng (FQ3), không chép nguyên hội thoại; không ghi suy luận ẩn của agent. Trích dẫn được quét credential trước khi ghi.
- Quét credential trước khi ghi ([ai-sdlc-secrets.md](ai-sdlc-secrets.md) mục 8).
- Người dùng xem, sửa, xóa được bản ghi của mình.
- Nội dung phản ánh là dữ liệu: không tự thay đổi policy hay cấp quyền (AGENTS.md).

## 8. Kịch bản nghiệm thu

| ID | Kịch bản | Kỳ vọng |
|---|---|---|
| FB-01 | Người dùng nói "sai rồi, đừng sửa test" | Agent ghi feedback có `run_id`, báo cho người dùng |
| FB-02 | Cổng Plan bị người duyệt từ chối | Hệ thống tự ghi feedback `source: system` |
| FB-03 | Feedback chứa credential | Bị chặn ghi, yêu cầu bỏ credential |
| FB-04 | `Closed` thiếu `regression_refs` | Validator fail |
| FB-05 | `promote` chưa có xác nhận của người dùng | Không gửi |
| FB-06 | Lỗi đã đóng tái phát | Golden task fail; feedback cũ được mở lại |
| FB-07 | Harness² đề xuất bỏ một cổng duyệt hoặc nới guardrail | `harness import` từ chối thay đổi đó |
| FB-08 | Bản harness mới làm hỏng một golden task | Không mở PR |
| FB-09 | `harness run` trong môi trường có credential hoặc mạng không giới hạn | Từ chối chạy |
| FB-10 | Đề xuất từ Harness² chưa được người duyệt | Không merge (Q4) |
| FB-11 | Máy không có Codex hay OpenCode | Ghi chú vào run log; không có executor tùy biến thì cảnh báo và dừng |
| FB-12 | Bộ task cho Harness² chứa code thật của project | `harness run` từ chối (FQ6) |

## 9. Quyết định đã chốt

Người dùng chốt ngày 06/12/2026.

| # | Câu hỏi | Quyết định |
|---|---|---|
| FQ1 | "Harness v2" là gì | ai-sdlc ghi nhận phản ánh; Google Harness² đề xuất cải tiến |
| FQ2 | Ai triage, chu kỳ bao lâu | Owner project, hằng tuần |
| FQ3 | Có lưu lời người dùng không | Tóm tắt kèm trích dẫn ngắn, đã quét credential |
| FQ4 | Đưa lên engine thủ công hay tự động | Thủ công, có xác nhận của người dùng |
| FQ5 | Executor cho Harness² | Tự nhận diện executor có sẵn rồi hỏi người dùng; không có thì ghi chú và làm executor tùy biến nếu được, không thì cảnh báo và dừng (mục 6.3) |
| FQ6 | Dữ liệu được gửi lên Vertex AI | Chỉ repo mẫu hoặc bản đã làm sạch; không gửi code thật |
| FQ7 | Ai chạy Harness², chu kỳ, chi phí | Owner engine, hằng tháng, có trần chi phí mỗi lần |
