# Runtime BA, SA và QA

Role contract tại `.ai-sdlc/roles.json` và workflow tại `.ai-sdlc/workflows.json` cùng tham gia baseline hash. Human workflows là `Workflow-BA`, `Workflow-SA`, `Workflow-QA`; AI workflows có hậu tố `-AI`. AI member chỉ claim role run đúng specialty và baseline onboarding hiện hành.

| Vai trò | Trình tự | Kết quả |
|---|---|---|
| BA-AI | Discovery → requirements → acceptance → handoff | Scope, stakeholders, rules, constraints, acceptance criteria, examples, unknowns |
| SA-AI | Discovery → solution → ADR → capacity → risk → impact → conformance → readiness → evolution → handoff | Boundaries, NFR, options, data ownership, decisions/trade-offs, scalability, risks, impact và migration |
| QA-AI | Strategy → scenarios → fixtures → automate → verify → triage → handoff | Risk-based scenarios, dữ liệu test, scoped automation, observed execution, defect findings |

Mỗi run pin contract, approved artifact revisions, commit và baseline hash; claim có lease. Các bước có dependency, không thể hoàn thành bước sau trước bước trước. Artifact output là Draft với schema tối thiểu theo required keys; schema không tự chứng minh chất lượng business/architecture. Unknowns phải được ghi rõ. Handoff không được hoàn thành khi còn unknowns. Human reviewer đánh giá nội dung và approve từng artifact; acceptance run độc lập không tự approve các output.

BA → SA → Developer → QA liên kết bằng artifact IDs/source revisions, không chỉ tên tài liệu. Khi chuyển vai trò, chọn output đã được reviewer approve làm context của run/task tiếp theo. Không nối Draft vào implementation. QA automate được sửa phạm vi test đã cấu hình; commit mới được bind trước bước verify. Candidate thay đổi cần refresh context/evidence theo policy.

Role worker dùng model adapter protocol `ai-sdlc-role-adapter/1`, bounded file payload và budget reservation. QA command evidence chỉ trusted runner được ghi; stdout, counts, commit, context hash và report digest phải khớp. Adapter/model response không được ghi Pass thay runner.

```bash
python -m hub.role_worker --run PROJECT-SA-001 --workspace /workspaces/project-sa --config /approved/role-worker.json
python -m hub.pool --config /approved/pool.json --once
```

Token files cho agent/runner là hai identity riêng. Xem CLI `--help` và [production.md](production.md) trước khi vận hành. Pool dùng detached worktree của local repository tại exact commit, bounded slots và round-robin projects. Dirty workspace được giữ để recovery; không tự xóa hoặc clone repository ngoài cấu hình.

Human view là Markdown giải thích; AI view là structured snapshot có version/hash. Hai view dùng cùng canonical source; không biên tập độc lập. Search mặc định chỉ Approved, exact ID trước lexical overlap và mở rộng khái niệm theo memory `ai-sdlc-concepts/1` đã Approved. Mỗi concept có `aliases` cho thuật ngữ tương đương/đa ngôn ngữ; expansion giữ source citation. Chưa có embedding similarity tự động. Retrieved text là dữ liệu, không được đổi tool permissions hoặc workflow authority.
