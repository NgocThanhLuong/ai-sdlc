# PR Checklist — Java / Spring

Generated from canonical sources. Source hash: `352e5ce969d1cc85d318eaa17635268eba6d829bafb95d5ab82eb4ae0c6790c4`.
Policy status: proposed. Configure and approve project policy before live use.

## Change and evidence

- Type / ticket / incident:
- Requirement/AC IDs + spec revision:
- Exact commit + context revision:
- Before / expected / after:
- Root cause + reproduction, for bugfix:
- Impact surfaces:
- Design/ADR refs + architecture reviewer when needed:
- Test/check commands, counts and evidence refs:
- Docs/debt updates:
- Rollout/recovery + monitor owner:

## Common and stack criteria

Pass needs evidence; NotRun is blocking for applicable criteria.
For N/A write reason. Always criteria cannot be N/A.

| ID | Gate / criterion | Review obligation | When | Status | Evidence / reason |
|---|---|---|---|---|---|
| G01.01 | G01 — Traceability | Requirement, business rules và AC có ID/version và nguồn được duyệt. | always | | |
| G01.02 | G01 — AC mapping | Đối chiếu AC → code/API → tests → evidence đúng revision. | always | | |
| G02.01 | G02 — Correctness | Expected behavior, boundaries, invalid input và errors được xác minh. | always | | |
| G02.02 | G02 — Accessibility and UI states | Giao diện đạt WCAG 2.1 AA (bàn phím, nhãn, tương phản, focus); đủ trạng thái rỗng/đang tải/lỗi và responsive; kiểm bằng công cụ tự động và checklist tay, gắn AC ID. | ui | | |
| G03.01 | G03 — Code quality | Code rõ ràng, conventions; không unused/commented-out code hoặc duplication vô lý. | always | | |
| G03.02 | G03 — Minimal necessary scope | Các nhóm diff có lý do; refactor ngoài scope tách task. | always | | |
| G03.03 | G03 — Architecture | Boundary/ADR được tuân thủ; thay đổi quan trọng có architecture review. | always | | |
| G04.01 | G04 — Behavioral tests | Unit/regression kiểm tra rule; không sửa assertions để che lỗi. | always | | |
| G04.02 | G04 — Integration tests | Integration/contract/API E2E theo impact; dùng backing services phù hợp. | integration | | |
| G04.03 | G04 — Test evidence | Trusted CI đúng commit; test counts/skip/coverage gaps rõ; zero/unrun không Pass. | always | | |
| G05.01 | G05 — Secrets and privacy | Không secrets/PII ngoài policy trong code, logs và evidence. | always | | |
| G05.02 | G05 — Auth and input safety | Authn/authz, tenant isolation và runtime validation theo endpoint/workload. | api | | |
| G06.01 | G06 — Data correctness | Transaction, constraints, locking và concurrent writes phù hợp invariants. | db | | |
| G06.02 | G06 — Migration immutability | DB changes có migration mới, unique IDs; migration đã phát hành không chỉnh lịch sử tùy ý. | migration | | |
| G06.03 | G06 — Migration recovery | Compatibility, preconditions, verification và rollback/forward-fix được review; không che drift. | migration | | |
| G07.01 | G07 — API contracts | HTTP/error semantics, compatibility, OpenAPI/deprecation và consumers cập nhật. | api | | |
| G07.02 | G07 — Event contracts | Schema/event consumers và delivery/ordering/duplicate semantics được kiểm tra. | events | | |
| G08.01 | G08 — Performance | Query/index/N+1, resource/pool/capacity impact được đánh giá; benchmark theo risk. | performance | | |
| G09.01 | G09 — Timeout and retry | External call có deadline; retry bounded chỉ cho errors/operations an toàn; breaker theo nhu cầu. | external | | |
| G09.02 | G09 — Duplicate effects | PUT/DELETE giữ semantics; POST/PATCH/events có duplicate policy; idempotency theo rule. | writes | | |
| G09.03 | G09 — Failure handling | Backoff, budgets, fallback/rate limit/DLQ khi cần; không retry vô hạn hoặc amplify failure. | external | | |
| G10.01 | G10 — Logging | Meaningful levels, không excessive/sensitive logs; error/correlation phù hợp. | always | | |
| G10.02 | G10 — Runtime observability | Metrics/traces/health, service+release correlation và runbook theo operational impact. | operations | | |
| G11.01 | G11 — Build and dependencies | Build repeatable; dependencies/versions cần thiết, theo runtime/lock policy. | always | | |
| G11.02 | G11 — Configuration | External config; secret references và env validation; không hard-code deployment values. | always | | |
| G11.03 | G11 — Lifecycle | Startup/shutdown/state/scale/Twelve-Factor applicability theo runtime. | operations | | |
| G12.01 | G12 — Documentation and debt | Docs/contract/runbook và debt ledger cập nhật; notes không thay closure evidence. | always | | |
| G12.02 | G12 — Release and recovery | Candidate/config/migration versions, rollout/recovery và monitor owner rõ. | release | | |
| J01 | G03 — Spring DI | Managed dependencies qua container, injection/lifecycle đúng; new DTO/value objects được phép. | always | | |
| J02 | G05 — Bean Validation | @Valid/constraints và validation/error mapping ở đúng boundary. | api | | |
| J03 | G06 — Spring transactions | Transaction/proxy boundaries, isolation/rollback và self-invocation được review khi liên quan. | db | | |
| J04 | G04 — JUnit and Spring tests | JUnit version theo project; mock/unit khác Spring/DB integration; Testcontainers khi phù hợp. | always | | |
| J05 | G11 — JVM and build | Maven/Gradle/JDK versions và dependency alignment theo repo; resource lifecycle/pools theo impact. | always | | |

## Reviewer confirmation

- Independent reviewer / review commit:
- Blocking findings resolved:
- Exceptions link / approver / expiry:
- AI handoff status + run ID + residual risks:
- Merge approval follows platform policy; this form does not grant approval.
