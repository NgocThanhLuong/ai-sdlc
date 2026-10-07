# Chính sách SDLC và trách nhiệm Solution Architect

## Nguồn quy chuẩn

`.ai-sdlc/workflows.json` định nghĩa role workflows và reusable skills. `.ai-sdlc/processes.json` định nghĩa các bước có thể thực thi bởi Hub. Human và AI tuân cùng entry criteria, business rules, quality gates và Definition of Done. Execution adapter AI bổ sung context loading, tool invocation, evidence và recovery; không tạo approval authority mới.

Project policy xác định owners, supported branches, risk tiers, môi trường, commands và thresholds. Thay policy cần review, revision mới và đánh giá lại task/readiness liên quan.

## CR

CR thay đổi business baseline, public contract hoặc acceptance đã duyệt. BA/PO xác nhận change request và các bên ảnh hưởng; SA đánh giá compatibility, data ownership, migration và NFR. Analysis phải chỉ rõ baseline trước/sau, AC IDs, consumers và unknowns. Plan xác định scope, release strategy, regression và architectural approvals.

Developer-AI triển khai patch có giới hạn, cập nhật tests/docs trong cùng candidate commit. Impact được kiểm tra lại trên diff cuối; không đưa refactor ngoài scope vào CR. Reviewer kiểm tra các approval references tại production review.

## Enhance

Enhancement bổ sung năng lực trong baseline đã được chấp nhận. Analysis xác định tính năng chính/phụ, UI/UX states, permission states, errors và AC. Nếu phát hiện thay baseline hoặc phá contract, chuyển sang CR trước khi triển khai. Plan phân rã chức năng và xác định unit/integration/contract tests theo impact.

## Bugfix

Analysis ghi exact release, environment, expected/actual, reproduction và telemetry references. Phân biệt hypothesis với root cause có evidence. Plan yêu cầu minimal causal fix và regression thất bại trên bản lỗi, thành công trên bản sửa khi tái hiện tự động được. Thiếu reproduction phải ghi giới hạn xác minh và owner; không thay assertion để làm mất triệu chứng.

## Hotfix

Incident Owner xác định severity, mitigation, recovery và release authority. Baseline phải từ exact commit/artifact đang chạy Prod. Patch chỉ giải quyết sự cố; feature chưa phát hành không được đưa vào candidate. PR ghi regression, residual risks, monitoring owner và kế hoạch backport.

Runtime v0.2 giữ toàn bộ 12 gates và command dependencies. Chưa có cơ chế emergency waiver tự động. Policy fast path ở cấp tổ chức chỉ được áp dụng khi có approval có scope/revision, expiry và follow-up; không đánh dấu kiểm tra chưa chạy thành Pass. Sau release, tạo backport PR tới main và supported branches, verify lại ở từng đích, hoàn thành RCA/debt/runbook updates.

## Maintenance

Schedule hoặc debt finding tạo remediation task có owner, acceptance và context snapshot. Phân biệt vi phạm với accepted trade-off. Findings ngoài scope trở thành task riêng. Debt được đóng khi remediation task Accepted, closure evidence hợp lệ và Reviewer xác nhận. Worker không tự đóng debt bằng narrative.

## Chuỗi hậu implementation

1. Bind exact candidate commit; ghi minimum scope và diff impact.
2. Chạy unit/regression, integration/contract theo applicability, build và security commands từ reviewed runner configuration.
3. Developer-AI đánh giá toàn bộ common và stack criteria; mỗi kết quả có status, evidence và reason khi N/A.
4. Reviewer độc lập xác nhận G01–G12 trên đúng commit/context. Required Fail hoặc NotRun chặn bàn giao.
5. Hoàn thành requirement-code-test alignment, documentation/debt/memory notes và PR handoff.
6. Reviewer chấp nhận cuối; CI và repository policy kiểm soát merge/release.

Runtime kiểm soát cấu trúc, dependencies, identity và revision. Tính đúng đắn nghiệp vụ, chất lượng evidence và architecture trade-offs vẫn cần trusted tooling và review. Code/docs thay đổi sau verification tạo candidate commit mới và phải chạy lại checks.

## Hoạt động của SA và SA-AI

| Hoạt động | SA | SA-AI | Artifact và điều kiện kết thúc |
|---|---|---|---|
| Discovery | Xác nhận boundaries, constraints, NFR | Trích rule/unknown, lập context và dependency map | Requirement/design được review; NFR có cách đo |
| Solution design | Chọn options và trade-offs | So sánh phương án, chuẩn bị diagrams/contracts | Design có ownership, failure paths và compatibility |
| ADR | Quyết định và chấp nhận residual risk | Draft rationale, alternatives và consequences | Accepted ADR có ID/revision; quyết định mới supersede bản cũ |
| Capacity/security | Chọn budgets và risk controls | Workload/threat/failure analysis | Assumptions phân biệt với measured results; verification plan |
| Change impact | Xác định mức review | Kiểm tra API, events, DB, coupling và deployment | Impact report dẫn tới reviewers/tests/migration plan |
| Conformance | Review violations và exceptions | So architecture baseline với diff/dependencies | Findings có evidence, owner và disposition |
| Release readiness | Chấp nhận NFR/recovery risk | Tổng hợp performance/resiliency/observability evidence | Gate references theo candidate commit/artifact |
| Evolution | Ưu tiên debt và kiến trúc kế tiếp | Liên kết incidents, recurring findings và ADR | Evolution backlog có acceptance và review date |

SA-AI sử dụng `Skill-ArchitectureSupport-AI` và các workflow adapters trong role catalog. Hub lưu design/ADR artifacts và review references; chưa có dedicated SA scheduling hoặc semantic architecture approval tự động. Thay đổi nhỏ tuân blueprint không cần SA ký mọi PR; thay public contract, trust boundary, migration strategy hoặc NFR phải có SA disposition theo project policy.

## PR, branches và môi trường

| Loại PR | Nguồn → đích | Điều kiện |
|---|---|---|
| CR/enhance/bugfix | `work/<task-id>` → `main` | Scoped diff, approved context, common+stack checklist, trusted CI, independent review |
| Release stabilization | `release/<version>` → supported release branch | Candidate isolation, compatibility/migration checks và release owner |
| Hotfix | exact Prod ref → supported release branch | Incident scope, minimal patch, recovery và approved release candidate |
| Backport | accepted hotfix commit → `main`/supported branches | PR riêng; kiểm tra conflicts và verification tại đích |
| Promotion | candidate artifact → DEV → STAGING → PROD | Cùng digest/commit; config/migration refs riêng; previous-env evidence và release approval |

Tên branches là convention khởi đầu và phải được project cấu hình. Promotion chuyển immutable artifact qua môi trường; không dùng merge giữa môi trường để chứng minh đã deploy. Đổi code hoặc accepted task revision phải đăng ký candidate mới. Main cần required checks, review và quyền merge giới hạn; workflow CI trong repo chưa tự cấu hình GitHub branch protection.

## Tiêu chí PR review

PR phải nêu problem/result, requirement/AC/ADR IDs, scope/impact, exact commit, test commands/results, G01–G12 evidence, applicability, findings, docs/runbook/memory/debt updates và rollout/recovery owner. Dùng template trong `.github/pull_request_template.md` cùng profile tại `generated/pr/`.

Common catalog cover code quality, framework/config, API compatibility, duplicate/retry behavior, security, database migrations, tests, documentation, observability, build/dependencies, architecture/NFR và release readiness. Stack profiles chuyển tiêu chí thành thuật ngữ/thực hành tương ứng; không thay đổi nghĩa chung. Retry chỉ áp dụng khi an toàn; rollback database phải khả thi theo migration strategy; `IF EXISTS` không thay thế kiểm tra trạng thái schema.
