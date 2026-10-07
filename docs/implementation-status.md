# Trạng thái triển khai và nghiệm thu

Phiên bản 0.2 · Ngày 07/10/2026 · Phạm vi: operational pilot

## Năng lực đã triển khai

| Requirement area | Implementation | Verification |
|---|---|---|
| Central Hub | Authenticated API; project console; knowledge/members/tasks/debt/releases/incidents/schedules | HTTP boundary và project scope tests |
| Read-only demo | Console dùng API thật và database tạm với synthetic context/tasks/debt; mọi POST và webhook bị chặn | HTTP read/write boundary, operational authentication isolation và no-fabricated-evidence tests |
| Canonical human/AI docs | Catalog, generated stack templates/contracts, task context projections | Hash/revision và stale projection tests |
| Member onboarding | Reviewer attestation, capabilities/evidence, context/process readiness | Unknowns/readiness/permission tests |
| Developer workflow AI | Scoped patch, local commit, durable task state, ordered dependencies, review handoff | Real HTTP + subprocess + Git fixture workflow |
| Post-implementation | Impact, unit/integration/build/security, complete criterion assessment, 12 gates, alignment/docs/handoff | Zero-test, mismatch, failed evidence và independent review tests |
| Recovery | Optimistic revision, lease, durable command reservation, explicit recovery | Concurrent claims, timeout, expired lease và restart tests |
| GitHub integration | Read-only issue/PR/check import; HMAC-signed webhook inbox | Scope, replay, deduplication và Draft import tests |
| Traceability | Release pins accepted task revision; history, incidents và evidence links | Refresh sau release và promotion revision regression tests |
| Maintenance/debt | Durable schedule, queue tick, debt transitions và accepted closure | Duplicate schedule task và closure invariants tests |
| SA | Requirements, design/ADR artifacts, architecture support skill và role workflows | Baseline definitions/projections; semantic decisions cần SA review |

## Giới hạn kiểm chứng

Verification dùng test fixtures và temporary repositories; worker thực sự chạy HTTP, Git và commands trong tests. Chat adapter được kiểm thử protocol qua local mock endpoint. Chưa chạy paid/live model trên nghiệp vụ thực tế và chưa kết nối Hub với tài khoản GitHub/CI/telemetry của dự án pilot.

Java/Spring và các stack templates đã có, nhưng runner commands/JUnit reports của dự án thật cần cấu hình và kiểm thử riêng. GitHub Actions quality workflow được commit; trạng thái chạy và required checks phải xác nhận tại repository. Browser QA không thực hiện được do môi trường trình duyệt từ xa chặn localhost. Static JavaScript syntax và static HTTP routes được kiểm tra; visual/responsive/accessibility nghiệm thu là việc còn lại của pilot.

## Phần mở rộng còn lại

| Priority | Work item | Acceptance |
|---|---|---|
| P0 pilot | Live model/provider, approved data egress và project-specific runners | Một business task có actual model output, regression/CI evidence và independent acceptance |
| P0 pilot | Visual, responsive và accessibility review | Console vận hành được trên desktop/mobile; keyboard, focus và error recovery đạt tiêu chí team |
| P0 pilot | CI provenance và branch/deployment protection | Evidence xác thực từ trusted CI tại exact commit; server-side merge/release controls |
| P0 production | TLS ingress, SSO/OIDC, vault, rate limits và container isolation | Security review, least privilege và không forward Hub credentials vào model |
| P1 | Multi-workspace provisioning, fair queue và worker pools | Parallel projects độc lập; recovery không lặp side effects |
| P1 | Full GitHub pagination, bidirectional approved PR automation và CI evidence mapping | Không mất records; writes có task/authority scope; không auto approve |
| P1 | PostgreSQL/schema migrations và multi-replica operations | Migrate/restore/concurrency/load tests với retention policy |
| P1 | Incident state machine, telemetry ingestion và RCA workflow | Exact release correlation, hypothesis evidence và verified resolution |
| P1 | Structured domain contracts và automated scope/AC/architecture probes | Kiểm tra business rules bằng executable contracts; SA approval theo risk |
| P1 | BA-AI, SA-AI và QA-AI orchestration chuyên biệt | Worker thực thi từng role contract, handoff có version và quality gates; role definitions không thay thế runtime |
| P2 | Evidence signatures, tamper-evident audit, search/RAG và budget controls | Provenance, redaction, freshness, provider budgets và replay protection |

Các mục trên là backlog có acceptance, không được xem là đã đáp ứng production chỉ vì schema hoặc narrative có đủ fields.
