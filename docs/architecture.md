# Kiến trúc AI SDLC Hub

## Quyết định kiến trúc

Hub quản lý trạng thái chính thức của dự án, artifacts, thành viên, task, evidence, approvals và release. Repository lưu process catalog, stack profiles và skills có phiên bản. Agent thực thi trong workspace riêng; Hub không thực thi shell command nhận từ trình duyệt.

Core dùng Python 3.11+ và HTTP API cùng origin. SQLite WAL dành cho single-instance pilot; PostgreSQL adapter cung cấp shared durable storage với advisory lock serialize writers. Phiên bản 0.3 bổ sung role workers, fair pool, CI/PR operations, retrieval, RCA, quota và production adapters. Worker là process riêng, sử dụng runner configuration được kiểm soát trong repository. Model adapter nhận JSON qua stdin và trả JSON; credentials được quản lý tại adapter.

## Các thành phần

| Thành phần | Trách nhiệm |
|---|---|
| Hub API | Authentication, project scope, optimistic locking và domain transitions |
| Persistence | Immutable artifact versions, task snapshots, evidence và audit events |
| Process catalog | Process gốc cho cả human và AI; dependencies, kind và outputs |
| Agent worker AI | Nhận task, gọi model adapter, áp dụng patch được phép và bàn giao |
| Verification runner AI | Chạy argv allowlist, timeout, kiểm tra commit và thu kết quả thực |
| Web console | Quản lý knowledge, members, task, review, release và maintenance |
| Repository CI | Kiểm tra definitions, projections, unit và HTTP integration tests |

## Các invariant

1. Artifact mới tạo ở trạng thái Draft. AI không tự phê duyệt context, onboarding hoặc task.
2. Approved context không có unknowns; mỗi task giữ immutable context và process snapshots.
3. Context revision thay đổi làm task stale. Refresh reset evidence, lease và review liên quan.
4. Step không hoàn thành trước dependencies. Unit/build chỉ Pass từ runner identity; unit phải thực thi ít nhất một test.
5. Evidence giữ exact code commit, context hash, actor và source. AI narrative không tương đương runner evidence.
6. Lease và expected revision bảo vệ task khỏi nhiều worker đồng thời. Recovery không lặp command đang có kết quả chưa xác định.
7. Reviewer độc lập với task author và claimant; AI không được phát hành human approval.
8. Promotion giữ immutable artifact digest và commit; Prod cần release identity cùng evidence từ môi trường trước.
9. Debt chỉ Closed khi remediation task đã được accepted và có closure evidence.
10. API key bị giới hạn theo project và role; audit không lưu token.

## Biên triển khai

MVP phục vụ pilot có kiểm soát, trên loopback hoặc sau reverse proxy có TLS. HTTP server chuẩn Python không phải ingress production. Token provisioning là local administration; chưa có SSO/OIDC, PostgreSQL, external credential vault, evidence signatures hoặc live telemetry ingestion. Không có production deployment adapter. Release registry ghi nhận bằng chứng deployment do hệ thống bên ngoài cung cấp.

Model adapter có thể sử dụng IDE agent hoặc provider bất kỳ; khả năng thực tế phụ thuộc adapter, tools và context. Hub quản lý quy trình và quyền; không suy diễn nghiệp vụ còn thiếu.

GitHub connector nhập read-only issue/PR/check observations và signed webhook inbox. Imports là Draft artifacts; không chuyển trực tiếp thành quality gate Pass. CI evidence authenticity cần tích hợp provenance của trusted provider. Chi tiết boundaries và backlog nằm tại `implementation-status.md`.

## Runtime và vận hành 0.3

Role contracts và toàn bộ workflow/skill bodies tham gia baseline hash. Mỗi role/run và developer task pin approved sources và commit. Human/AI context là hai projections từ một source snapshot. Quota, CI evidence, authorizations, PR operations và telemetry metadata là scoped records có revision/audit. Xem [role-runtime.md](role-runtime.md), [production.md](production.md) và [ci-evidence.json](ci-evidence.json).
