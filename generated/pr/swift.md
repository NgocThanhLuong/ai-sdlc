# PR Checklist — Swift (macOS, iOS)

Generated from canonical sources. Source hash: `4f69fd66d781badcb458dd56ab5fe7986506abd149242fb898a80296f02db6b2`.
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
| SW01 | G03 — Optionals and errors | Không force unwrap/try!/as! trên dữ liệu ngoài; lỗi được ném hoặc báo cho người dùng, không nuốt bằng try?. | always | | |
| SW02 | G09 — Concurrency and lifetime | UI chỉ đổi trên MainActor; Task có đường hủy; không retain cycle; dữ liệu chia sẻ có Sendable/actor hoặc khóa rõ ràng. | always | | |
| SW03 | G05 — Permissions and local secrets | Quyền hệ thống (TCC), entitlements và sandbox ở mức tối thiểu; bí mật ở Keychain; đầu vào từ URL scheme, file, tiến trình con được kiểm. | always | | |
| SW04 | G04 — Swift tests | XCTest/Swift Testing hoặc runner của repo; logic tách khỏi View để test được; test async có giới hạn thời gian. | always | | |
| SW05 | G11 — Build, signing and OS versions | Phiên bản Swift, deployment target và dependency ghim; API mới có #available; ký, notarize và số phiên bản theo policy. | always | | |

## Code review

- Review plan (base..head) + category đã soi / N/A kèm lý do:
- Finding theo mức critical/high/medium/low, mỗi finding có mã lỗi và file:dòng:
- Danh mục lỗi: `generated/review/index.md`

## Reviewer confirmation

- Independent reviewer / review commit:
- Blocking findings resolved:
- Exceptions link / approver / expiry:
- AI handoff status + run ID + residual risks:
- Merge approval follows platform policy; this form does not grant approval.
