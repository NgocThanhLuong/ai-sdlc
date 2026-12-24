# THIẾT KẾ NHÁP — Sub-agent trong AI SDLC

Phiên bản 0.1 · Ngày 06/12/2026 · Trạng thái **Đã duyệt** (owner, 2026-12-23)

Owner: chưa gán. Tài liệu con của [ai-sdlc-portable.md](ai-sdlc-portable.md); liên quan [ai-sdlc-install.md](ai-sdlc-install.md) (file adapter của sub-agent được sinh khi cài).

> Kế thừa các quyết định đã chốt Q1–Q9 và PORT-01..10, đặc biệt Q5: reviewer độc lập dùng cùng model nhưng context riêng. Quyết định riêng của phần này (SA1–SA6, đã chốt) nằm ở mục 11.

## 1. Vì sao cần sub-agent

Một agent làm hết mọi bước trong cùng một cuộc hội thoại thì tự viết spec, tự viết test, tự code, rồi tự chấm. Đó vẫn là vibe, chỉ dài hơn. Sub-agent giải quyết ba việc:

| Mục đích | Giải thích |
|---|---|
| **Độc lập** | Người kiểm tra không thấy suy luận của người làm, chỉ thấy sản phẩm. Đây là điều kiện để review có giá trị (Q5, M5) |
| **Chuyên môn hóa và tối thiểu quyền** | Mỗi vai chỉ có đúng quyền đọc/ghi cần thiết: người viết test không sửa được mã nguồn, reviewer không sửa được gì |
| **Song song** | Các task độc lập chạy cùng lúc (mức nâng cao, mục 7) |

## 2. Khái niệm

| Khái niệm | Định nghĩa |
|---|---|
| **Skill** | Quy trình/kiến thức để làm một việc (12 skill hiện có, ví dụ `test-verification-ai`). Không có danh tính, không có quyền |
| **Sub-agent** | Một vai chạy trong context riêng, có quyền riêng, có hợp đồng input/output, dùng một hoặc nhiều skill |
| **Orchestrator** | Agent chính trong phiên làm việc của người dùng: đọc `ai-sdlc status`, chọn bước tiếp theo, giao việc cho sub-agent, dừng ở cổng duyệt. Orchestrator không tự viết spec, test hay code |
| **Handoff packet** | Gói input của một sub-agent: các file và revision được phép đọc. Sub-agent nhận việc qua gói này, **không qua transcript hội thoại** |
| **Agent result** | Kết quả chuẩn hóa sub-agent trả về (mục 4.4) |

Quy ước tên theo AGENTS.md: tên logic hậu tố `-AI` (ví dụ `Agent-Reviewer-AI`), tên dùng trong tool hậu tố `-ai` (ví dụ `reviewer-ai`). Tên sub-agent không được trùng tên skill.

## 3. Nguồn định nghĩa duy nhất

Theo nguyên tắc P6, sub-agent được định nghĩa **một lần** trong engine rồi sinh ra file cho từng tool:

```json
{
  "id": "reviewer-AI",
  "logical_name": "Agent-Reviewer-AI",
  "host_name": "reviewer-ai",
  "sdd_steps": ["converge"],
  "purpose": "Review diff against spec, AI contract and evidence; score G01-G12.",
  "skills": ["prod-readiness-AI", "spec-code-test-alignment-AI",
             "architecture-conformance-AI", "minimal-change-AI"],
  "reads": ["handoff"],
  "writes": [".ai-sdlc/runs/{run_id}/review.json"],
  "can_run": ["ai-sdlc check", "ai-sdlc status"],
  "isolation_min": "L2",
  "independent_from": ["implementer-AI", "test-writer-AI"],
  "budget": { "max_turns": 40, "max_minutes": 20 },
  "output_schema": "schemas/agent-result.schema.json"
}
```

- `reads`/`writes` dùng tên đường dẫn trong `project.json` (`paths.source`, `paths.tests`…) hoặc mẫu cụ thể; không hard-code theo project.
- `isolation_min`: mức cách ly tối thiểu (mục 5).
- `independent_from`: các vai mà sub-agent này không được trùng context hay trùng lượt chạy.
- `ai-sdlc check-definitions` kiểm tra: tên và hậu tố, skill tham chiếu tồn tại, không trùng tên skill, `writes` không chứa `approvals/`, `locks/`, `project.json`.

## 4. Mức chuẩn (bắt buộc cho bản đầu)

### 4.1 Bộ sub-agent chuẩn

| Sub-agent | Bước SDD | Đọc | Ghi | Skill chính |
|---|---|---|---|---|
| `spec-writer-ai` | 1 Specify, 2 Clarify | Yêu cầu, code (chỉ đọc), spec cũ | `specs/<REQ>/spec.md`, `clarify.md` | — |
| `checklist-ai` | 3 Checklist | Spec, clarify | `specs/<REQ>/checklist.md` | `spec-code-test-alignment-ai` |
| `planner-ai` | 4 Plan, 5 Tasks | Spec đã duyệt, code, ADR | `plan.md`, `tasks.md` (mỗi task có phạm vi đường dẫn) | `architecture-design-ai`, `impact-analysis-ai` |
| `analyzer-ai` | 6 Analyze | Spec, plan, tasks | Báo cáo analyze | `spec-code-test-alignment-ai` |
| `test-writer-ai` | 7 Test | Spec đã duyệt, plan, tasks | **Chỉ** `paths.tests` | `test-verification-ai` |
| `implementer-ai` | 8 Implement | Spec, plan, task được giao, test đã khóa (chỉ đọc) | **Chỉ** phạm vi đường dẫn của task; không ghi `paths.tests` | `minimal-change-ai`, `impact-analysis-ai` |
| `reviewer-ai` | 9 Converge | Handoff packet: spec, diff, AI contract, evidence | Chỉ báo cáo review | `prod-readiness-ai`, `spec-code-test-alignment-ai`, `architecture-conformance-ai`, `minimal-change-ai` |
| `surveyor-ai` | Cài đặt brownfield | Toàn bộ repo trừ file bí mật | `.ai-sdlc/survey/*.md` | `debt-discovery-ai`, `architecture-conformance-ai` |

Không sub-agent nào được ghi `approvals/`, `locks/`, `project.json`, hay chạy `approve`, `unlock`, `setup-github`.

Bổ sung từ [ai-sdlc-skill-rules.md](ai-sdlc-skill-rules.md) mục 5: `doc-reviewer-ai` (mức chuẩn) và `design-reviewer-ai` (mức nâng cao). Mọi sub-agent nạp skill theo `skill_rules` trước khi tạo tài liệu hay thiết kế, và dùng credential chỉ qua `ai-sdlc run --secret` ([ai-sdlc-secrets.md](ai-sdlc-secrets.md)).

### 4.2 Tách nhiệm vụ (separation of duties)

| Cặp | Luật |
|---|---|
| `spec-writer-ai` ↔ `checklist-ai` | Không cùng context: người viết spec không tự soát spec |
| `test-writer-ai` ↔ `implementer-ai` | Không cùng context; test-writer chạy cách ly tối thiểu L2 (SA1) |
| `implementer-ai` ↔ `reviewer-ai` | Không cùng context, cách ly tối thiểu L2 (Q5: cùng model, context riêng) |

Mỗi lượt chạy sub-agent được ghi vào `runs/<run-id>.json` (mục 4.5). `validate-review` từ chối báo cáo review nếu run log cho thấy reviewer chạy cùng context với implementer hoặc không có run log.

Giới hạn trung thực: run log do máy của người dùng ghi, nên không chứng minh tuyệt đối việc cách ly. Người duyệt cuối vẫn là người (mục 7 của tài liệu cha).

### 4.3 Handoff qua artifact, không qua hội thoại

- Lệnh `ai-sdlc handoff <role> <REQ>` sinh handoff packet **tất định**: danh sách file được phép đọc cho vai đó, kèm revision và hash.
- Cùng một packet dùng được cho cả năm tool, nên kết quả tái lập được.
- Packet không chứa file bí mật và không chứa transcript của vai khác.
- Sub-agent đọc file ngoài packet thì phải ghi lý do vào kết quả (mục `extra_reads`).

### 4.4 Hợp đồng kết quả

Mọi sub-agent trả về cùng một dạng (`schemas/agent-result.schema.json`, đề xuất):

```json
{
  "agent": "reviewer-AI",
  "run_id": "RUN-2026-12-06-0012",
  "parent_run_id": "RUN-2026-12-06-0001",
  "req_id": "REQ-042",
  "step": "converge",
  "inputs": { "spec_revision": "3", "handoff_hash": "sha256:…", "commit": "abc1234" },
  "status": "ReadyForHumanReview",
  "artifacts": [".ai-sdlc/runs/RUN-2026-12-06-0012/review.json"],
  "findings": [],
  "unknowns": [],
  "evidence_refs": ["EV-0007", "EV-0008"],
  "extra_reads": []
}
```

- `status` chỉ được là `ReadyForHumanReview`, `Blocked` hoặc `Failed` (theo AGENTS.md).
- `Blocked` phải kèm `unknowns` hoặc lý do; orchestrator dừng và hỏi người.

### 4.5 Run log

`runs/<run-id>.json` ghi cho mỗi lượt: vai, tool, model, mức cách ly thực tế, run cha, hash input, artifact output, thời lượng, số lượt thử, trạng thái. Chỉ ghi hành động và output của công cụ, **không ghi suy luận ẩn** (theo `operations.md`).

### 4.6 Ngân sách và điểm dừng

- Mỗi vai có `max_turns` và `max_minutes`; vượt thì `Failed`.
- Vòng Converge giới hạn theo `max_retry` (Q6).
- Hai lần `Failed` liên tiếp ở cùng một bước → `Blocked`, chuyển cho người.

### 4.7 Orchestrator dừng ở cổng

Orchestrator gọi `ai-sdlc status` trước mỗi bước. Bước có cổng duyệt (Specify, Clarify, Checklist, Plan, Test) mà chưa có bản duyệt hợp lệ thì orchestrator dừng, tóm tắt artifact cần duyệt cho người, và không giao bước tiếp theo.

## 5. Mức cách ly và chạy được trên mọi tool

| Mức | Cách làm | Dùng được cho |
|---|---|---|
| **L1 — Sub-agent gốc của tool** | Tool hỗ trợ sub-agent có context riêng, giới hạn được công cụ | Mọi vai |
| **L2 — Phiên mới** | Mở phiên/hội thoại mới (hoặc chạy chế độ headless) chỉ với handoff packet | Mọi vai |
| **L3 — Cùng phiên, đổi vai** | Agent chính tự đóng vai theo hướng dẫn | Chỉ các vai không có ràng buộc `isolation_min`; **không dùng cho reviewer** |

Nếu một tool không hỗ trợ L1 hay L2 cho reviewer thì bước review phải do người làm hoặc chạy ở tool khác.

**Hỗ trợ theo tool** (theo hiểu biết tới giữa 2026; ô *(cần kiểm tra)* phải xác nhận ở giai đoạn 0 của lộ trình):

| Tool | L1: định nghĩa sub-agent | L2: phiên mới / headless | File sinh ra |
|---|---|---|---|
| Claude Code | Có: `.claude/agents/<name>.md` (giới hạn được công cụ, chọn model) | Có: phiên mới hoặc `claude -p` | `.claude/agents/*-ai.md` |
| GitHub Copilot | Custom agents `.github/agents/<name>.agent.md` *(cần kiểm tra khả năng gọi lồng)* | Phiên chat mới; coding agent trên cloud | `.github/agents/*-ai.agent.md` |
| Cursor | *(cần kiểm tra)* | Phiên agent mới; CLI headless *(cần kiểm tra)* | Rule cho từng vai trong `.cursor/rules/` |
| Codex | *(cần kiểm tra)* | Phiên mới; `codex exec` | Mục vai trong AGENTS.md / định dạng Codex *(cần kiểm tra)* |
| Kiro | *(cần kiểm tra)* | Phiên mới | Steering cho từng vai trong `.kiro/steering/` |

Khi tool không có L1, adapter sinh **hướng dẫn L2**: lệnh `ai-sdlc handoff <role> <REQ>` và đoạn prompt mở đầu để dán vào phiên mới.

## 6. Luồng một tính năng với sub-agent

```mermaid
sequenceDiagram
    participant H as Người
    participant O as Orchestrator
    participant S as spec-writer-ai
    participant C as checklist-ai
    participant P as planner-ai
    participant T as test-writer-ai
    participant I as implementer-ai
    participant R as reviewer-ai
    O->>S: handoff (yêu cầu)
    S-->>O: spec + câu hỏi
    O->>H: Cổng 1-2: duyệt spec, trả lời câu hỏi
    O->>C: handoff (spec đã duyệt)
    C-->>O: checklist
    O->>H: Cổng 3: QA duyệt
    O->>P: handoff (spec + checklist)
    P-->>O: plan + tasks
    O->>H: Cổng 4: Tech lead duyệt
    O->>T: handoff (spec, plan, tasks)
    T-->>O: test (đỏ)
    O->>H: Cổng 7: QA duyệt và khóa test
    loop Converge, tối đa max_retry
        O->>I: handoff (task, test đã khóa)
        I-->>O: code + evidence
        O->>R: handoff (spec, diff, contract, evidence)
        R-->>O: review
    end
    O->>H: ReadyForHumanReview hoặc Blocked
```

Bước 6 (Analyze) do `analyzer-ai` chạy giữa Plan và Test; lược khỏi sơ đồ cho gọn.

## 7. Mức nâng cao (theo giai đoạn)

| # | Tính năng | Mô tả | Điều kiện an toàn |
|---|---|---|---|
| A1 | **Implementer song song** | Các task không phụ thuộc nhau và có phạm vi đường dẫn không giao nhau chạy cùng lúc, mỗi task một git worktree và một nhánh | Phạm vi giao nhau thì chạy tuần tự; orchestrator gộp và chạy lại toàn bộ test sau khi gộp |
| A2 | **Review nhiều góc nhìn** | Tách reviewer theo góc: đúng spec, bảo mật, kiến trúc, hiệu năng; mỗi góc một context; orchestrator gộp kết quả | Finding mức critical/high ở bất kỳ góc nào đều chặn |
| A3 | **Phát hiện lách test** | Sub-agent `test-gaming-auditor-ai` tìm dấu hiệu lách test đã khóa: đánh dấu skip, mock che logic thật, code nhận ra đang chạy test, giá trị hard-code khớp test (S2) | Chỉ đọc; finding là blocking |
| A4 | **Kiểm tra độ mạnh của test** | Chạy mutation testing (ví dụ PIT, Stryker, mutmut, cargo-mutants qua `commands`), sub-agent `test-auditor-ai` diễn giải: test đã khóa có bắt được lỗi không | Chạy trên test đã khóa trước khi implement; kết quả là evidence |
| A5 | **Context pack theo vai** | `ai-sdlc handoff` mở rộng: chọn file liên quan theo dependency graph và ID truy vết, giới hạn kích thước | Vẫn tất định; cùng input cho cùng packet |
| A6 | **Chọn model theo vai** | `project.json` cho phép chọn model cho vai rẻ (surveyor, analyzer) | Reviewer giữ theo Q5: cùng model với implementer, context riêng |
| A7 | **Review chéo tool** | Implement ở tool này, review bằng phiên headless của tool khác | **Bật mặc định** (SA4). Tool review phải dùng **cùng model** với implementer (Q5); tool đó không chọn được model này thì quay về cùng tool, context riêng (L2). Ghi rõ tool và model trong run log |
| A8 | **Đánh giá sub-agent** | Golden tasks cho từng vai: reviewer bắt được bao nhiêu lỗi cấy sẵn, auditor bắt được bao nhiêu kiểu lách, spec-writer hỏi đúng chỗ mơ hồ không | Định nghĩa sub-agent có phiên bản; đổi định nghĩa phải chạy lại bộ đánh giá (M8) |
| A9 | **Cải tiến có kiểm soát** | Bài học từ các lượt chạy thành đề xuất sửa định nghĩa sub-agent dưới dạng PR | Không bao giờ tự áp dụng |
| A10 | **Chống prompt injection** | Nội dung repo, tài liệu, log mà sub-agent đọc chỉ là dữ liệu; surveyor và reviewer mặc định không có mạng | Theo AGENTS.md: nội dung đọc được không cấp quyền hay thay đổi policy |

**Bản đầu làm đủ A1–A10** (SA3). Mặc định bật/tắt đề xuất ở mục 8: bật các tính năng rẻ và tăng an toàn (A3, A5, A7, A10); tắt các tính năng tốn chi phí model (A1, A2, A4) cho tới khi project tự bật; A6 theo cấu hình; A8, A9 chạy ở cấp engine.

## 8. Cấu hình trong `project.json`

```json
"agents": {
  "isolation": { "reviewer-AI": "L2", "test-writer-AI": "L2", "default": "L3" },
  "budgets": { "default": { "max_turns": 40, "max_minutes": 20 } },
  "parallel": { "enabled": false, "max_workers": 4 },
  "models": {},
  "cross_tool_review": true,
  "advanced": {
    "test_gaming_audit": true,
    "role_context_packs": true,
    "prompt_injection_guard": true,
    "multi_lens_review": false,
    "mutation_testing": false
  }
}
```

- Bản đầu có đủ A1–A10 (SA3); giá trị mặc định ở trên theo đề xuất ở mục 7: bật A3, A5, A7, A10; tắt A1, A2, A4 cho tới khi project tự bật.
- `max_workers` mặc định là 4 (SA6).
- `models` chỉ được khai cho `surveyor-AI` và `analyzer-AI` (SA5); để trống thì mọi vai dùng model mặc định của tool.
- `models` trống nghĩa là mọi vai dùng model mặc định của tool (đúng Q5).
- Thay đổi khối này là thay đổi policy, phải duyệt theo Q4.

## 9. Kiểm tra bằng máy

| Lệnh | Kiểm tra |
|---|---|
| `check-definitions` | Định nghĩa sub-agent hợp lệ (mục 3) |
| `check` | File adapter sub-agent khớp nguồn; không bị sửa tay (PORT-09) |
| `diff-scope` | Implementer không ghi ngoài phạm vi task; test-writer chỉ ghi `paths.tests` |
| `validate-review` | Có run log; reviewer cách ly đủ mức, không trùng context với implementer; kết quả đúng schema |
| CI | Mọi kiểm tra trên + không sub-agent nào thay đổi `approvals/`, `locks/`, `project.json` |

## 10. Kịch bản nghiệm thu

| ID | Kịch bản | Kỳ vọng |
|---|---|---|
| SUB-01 | Báo cáo review không có run log | `validate-review` fail |
| SUB-02 | Run log cho thấy reviewer chạy cùng context với implementer (L3) | `validate-review` fail |
| SUB-03 | Handoff packet của reviewer chứa transcript của implementer | `handoff` không bao giờ sinh ra như vậy; kiểm tra packet fail |
| SUB-04 | `test-writer-ai` ghi vào mã nguồn | `diff-scope` fail |
| SUB-05 | `implementer-ai` sửa test đã khóa | Hook cảnh báo; CI fail (PORT-02) |
| SUB-06 | Sub-agent ghi vào `approvals/` | CI fail (PORT-08) |
| SUB-07 | Hai lần `Failed` liên tiếp ở cùng bước | Trạng thái `Blocked`, chuyển cho người |
| SUB-08 | Tool không hỗ trợ L1 | Adapter sinh hướng dẫn L2 cho reviewer |
| SUB-09 | Sửa tay file `.claude/agents/reviewer-ai.md` | `check` phát hiện |
| SUB-10 | Định nghĩa sub-agent cho phép ghi `locks/` | `check-definitions` fail |
| SUB-11 | (A1) Hai task song song có phạm vi giao nhau | Orchestrator chạy tuần tự |
| SUB-12 | (A3) Implementer thêm đánh dấu skip vào test đã khóa | Auditor báo finding blocking |
| SUB-13 | Orchestrator gặp cổng chưa duyệt | Dừng, không giao bước tiếp theo |

## 11. Quyết định đã chốt

Người dùng chốt ngày 06/12/2026.

| # | Câu hỏi | Quyết định |
|---|---|---|
| SA1 | Mức cách ly mặc định cho các vai ngoài reviewer | L3; riêng `test-writer-ai` là L2 |
| SA2 | Bộ sub-agent chuẩn | Giữ 8 vai ở mục 4.1, cộng `doc-reviewer-ai` |
| SA3 | Tính năng nâng cao trong bản đầu | Đủ A1–A10 |
| SA4 | Review chéo tool (A7) | Bật mặc định; khác tool nhưng **cùng model** nếu chọn được, không thì cùng tool, context riêng (giữ Q5) |
| SA5 | Chọn model theo vai ngoài reviewer (A6) | Có, chỉ cho surveyor và analyzer |
| SA6 | Số implementer song song tối đa (A1) | 4 |
