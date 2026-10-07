# TÀI LIỆU YÊU CẦU — AI SDLC
## Quy trình phát triển phần mềm với AI là lực lượng triển khai chủ lực
Phiên bản 1.4 · Ngày 07/10/2026 · Trạng thái Architecture baseline

Phạm vi: bộ quy chuẩn repository và nền tảng Hub điều phối phát triển phần mềm với AI. Quy chuẩn được version hóa; policy của từng dự án phải được owner phê duyệt trước khi áp dụng.

## 1. Mục đích và vấn đề cần giải quyết
Các dự án dùng AI rời rạc, mỗi người tự dùng theo cách riêng. Context không thống nhất; tài liệu BA, thiết kế, function implementation và test thiếu liên kết. Developer thiếu process đủ rõ và cơ chế tuân thủ; rework và rủi ro vẫn cao. Tester còn nhiều thao tác thủ công. Tài liệu và notes không tự chuyển thành công việc có owner, evidence và follow-up.

Mục tiêu là xây một quy trình phát triển phần mềm có AI làm lực lượng triển khai chủ lực. Con người tập trung vào xác định tính năng chính/phụ, ưu tiên, nghiệp vụ, UI/UX, kiến trúc, review và quyết định rủi ro. AI đảm nhiệm phần lớn công việc implementation, phân tích kỹ thuật, tạo/cập nhật tests, kiểm tra impact, cập nhật docs và xử lý maintenance trong phạm vi được giao.

Technical debt phải được phát hiện, ghi nhận, ưu tiên và chủ động xử lý. Mục tiêu quản trị debt là giảm công theo dõi thủ công và tránh tồn đọng bị bỏ quên; không coi mọi docs/note hay mọi PR AI là bằng chứng debt đã được giải quyết.

## 2. Quản trị yêu cầu
Yêu cầu được quản lý bằng ID ổn định, revision và tiêu chí nghiệm thu. MUST là điều kiện bắt buộc; SHOULD là khuyến nghị cần lý do khi điều chỉnh. Các giá trị về môi trường, người phê duyệt, ngưỡng chất lượng và quyền thực thi thuộc cấu hình dự án. Baseline kiến trúc không tự thay thế quyết định nghiệp vụ hoặc release approval.

## 3. Danh mục năng lực
| Năng lực | Phạm vi |
|---|---|
| Quản trị tri thức | Docs, context, memory, skills, tools; liên kết requirement tới release |
| Quy trình thống nhất | Developer và AI dùng process gốc; execution adapter hậu tố AI |
| Quản trị thay đổi | CR, enhancement, bugfix, hotfix, PR, promotion và Prod |
| Kiểm chứng | Impact, minimum scope, unit/integration tests, 12 quality gates |
| Kiến trúc | SA discovery, design, ADR, NFR, conformance, incident và evolution |
| Tài liệu | Human view và AI contract từ cùng nguồn có phiên bản |
| Vận hành | Debug tracing, release registry, maintenance và debt remediation |
| Thành viên AI | Onboarding, role, readiness, execution, checkpoint và handoff |

## 4. Vai trò và phân công
| Vai trò | Trọng tâm con người | Công việc AI hỗ trợ/chủ lực | Quyết định chịu trách nhiệm |
|---|---|---|---|
| Product Owner / BA | Giá trị tính năng, phạm vi, ưu tiên, business rules | Làm rõ story, tìm gaps, AC, impact nghiệp vụ | Chấp nhận rule, scope, AC và UAT |
| UI/UX | Journey, usability, interaction và chất lượng trải nghiệm | Draft flows, alternatives, checks và tài liệu | Thiết kế/trải nghiệm được chấp nhận |
| SA — Solution Architect | Boundary, NFR, trade-offs, architecture governance | Phân tích phương án, ADR drafts, capacity, threat/impact và conformance | Kiến trúc, ngoại lệ, mức rủi ro |
| Developer / Tech Lead | Review thiết kế/code, domain correctness, phân rã task | Implementation, tests, debug, quality checks và docs | Chất lượng kỹ thuật; bàn giao/merge theo policy |
| QA / Tester | Expected results, test strategy, exploratory/UAT | Test scenarios, data, automated tests, regression và failure triage | Bằng chứng acceptance và chất lượng kiểm thử |
| Ops / Release Owner | Vận hành, recovery, quyền release | Readiness checks, manifests, runbooks và post-release analysis | Promotion, Prod và recovery |
| AI execution | Thực hiện công việc đã được giao, thu evidence | Chạy workflow/skills/tools theo quyền | Không tự cấp quyền hoặc ký human approval |

Phân công mô tả mục tiêu vận hành, không đòi mọi dự án có đủ chức danh riêng. Một người có thể giữ nhiều vai trò; review độc lập theo mức rủi ro vẫn cần được xác định.

## 5. Mô hình tri thức, context và artifact
| ID | Mức độ | Yêu cầu |
|---|---|---|
| KNOW-01 | MUST | Có nguồn truy cập chung cho docs, context, memory, skills, tools và workflow |
| KNOW-02 | MUST | Liên kết requirement → rule → AC → design → task → implementation → tests → PR → release |
| KNOW-03 | MUST | Mỗi artifact có ID, owner, version, status, source và dependencies |
| KNOW-04 | MUST | Xác định nguồn chính thức cho từng loại; không bắt buộc chuyển mọi dữ liệu khỏi Git/ticket/docs hiện có |
| KNOW-05 | MUST | Phân biệt normative rule, explanation, proposal, observed behavior và historical decision |
| KNOW-06 | MUST | Context cho task là snapshot theo role, scope và source versions; không nhồi toàn bộ dự án |
| KNOW-07 | MUST | Tìm exact ID/dependency trước, tìm ngữ nghĩa để bổ sung; kiểm soát quyền và trạng thái nguồn |
| KNOW-08 | MUST | Rule thay đổi tạo revision và đánh dấu artifacts phụ thuộc cần đánh giá lại |
| KNOW-09 | MUST | Docs và notes phải phục vụ triển khai, debug và bảo trì, không chỉ dùng làm tài liệu tham khảo |
| KNOW-10 | MUST | Links nghiệp vụ quan trọng được xác nhận; sự tồn tại của link chưa chứng minh implementation đúng |

Tiêu chí nghiệm thu: chọn một business rule phải tìm được AC, implementation, test evidence và release liên quan; context chỉ dùng phiên bản được phép; conflict hiện rõ thay vì AI tự chọn rule.

## 6. Naming, workflows, skills và tools
| ID | Mức độ | Yêu cầu |
|---|---|---|
| FLOW-01 | MUST | Có workflows cho Developer và workflows tương ứng cho AI |
| FLOW-02 | MUST | Thành phần workflow/skill nội bộ chuyên dành cho AI có hậu tố AI |
| FLOW-03 | MUST | Tên logical dùng -AI; adapter cho host yêu cầu lowercase dùng -ai và giữ mapping; tool nhà cung cấp giữ tên gốc |
| FLOW-04 | MUST | Workflow có trigger, inputs, preconditions, steps, outputs, transitions, owner và failure handling |
| FLOW-05 | MUST | States gồm Ready/Analyzing/Planned/Implementing/Verifying/ReviewReady/Blocked/Failed và trạng thái human/release liên quan |
| FLOW-06 | MUST | AI output là ReadyForHumanReview, Blocked hoặc Failed; không đồng nghĩa Approved/Merged/Released |
| FLOW-07 | MUST | Trusted CI/policy kiểm tra gate; không phụ thuộc prompt hay AI nhớ tự gọi kiểm tra |
| FLOW-08 | MUST | Run có ID, revision, context versions, tool/model/skill versions, logs evidence và next owner |
| FLOW-09 | MUST | Có retry/time budget, checkpoint, chống event cũ và side effects trùng |
| FLOW-10 | MUST | Quyền đọc/sửa/push/PR/merge/deploy/data operations riêng theo task/policy |

Các cặp bắt buộc: Workflow-CR/-AI; Workflow-Enhance/-AI; Workflow-Bugfix/-AI; Workflow-Hotfix/-AI; Workflow-ReviewPR/-AI; Workflow-PromoteRelease/Workflow-ReleaseReadiness-AI; Workflow-PostRelease/-AI.
Skills có owner, version, inputs/outputs, allowed tools và case đánh giá; project khóa phiên bản đã kiểm chứng. Policy không được chính PR đang review tự thay để mở gate.

## 7. Hoạt động của Solution Architect
SA là Solution Architect. SA hoạt động xuyên suốt discovery, design, implementation, release, incident và evolution.

| ID | Hoạt động SA | Workflow AI | Đầu ra/gate |
|---|---|---|---|
| SA-01 | Đánh giá yêu cầu kiến trúc, constraints và NFR | Workflow-ArchitectureDiscovery-AI | Scope, dependencies, uncertainty và NFR đo được |
| SA-02 | Chọn solution, boundaries, integration sync/async và data ownership | Workflow-SolutionDesign-AI | Phương án, trade-offs, diagrams, API/events/data contracts |
| SA-03 | Ghi nhận quyết định quan trọng | Workflow-ADRPreparation-AI | ADR context/options/decision/consequences/status; SA review |
| SA-04 | Capacity và performance planning | Workflow-CapacityAssessment-AI | Assumptions, workloads, query/resource budgets và verification plan |
| SA-05 | Security/threat và failure analysis | Workflow-ArchitectureRiskReview-AI | Threats/failure modes, tenant/auth boundaries, recovery và residual risk |
| SA-06 | Review tác động thay đổi | Workflow-ArchitectureImpactReview-AI | Compatibility, migration, consumer/infra effects và mức review |
| SA-07 | Kiểm tra code theo architecture đã chấp nhận | Workflow-ArchitectureConformance-AI | Module dependencies, forbidden coupling và violations |
| SA-08 | Review release theo NFR/operability | Workflow-ArchitectureReadiness-AI | Scale, resiliency, observability và recovery evidence |
| SA-09 | Review incident và debt/evolution | Workflow-ArchitectureEvolution-AI | Root-cause learnings, debt priorities, ADR mới khi cần |

Developer workflows tương ứng bỏ hậu tố -AI. SA xác nhận những thay đổi kiến trúc/rủi ro quan trọng; thay đổi nhỏ theo blueprint đã duyệt không bắt buộc SA review thủ công mọi PR.
ADR accepted lưu lịch sử; quyết định mới supersede ADR cũ, không viết lại lịch sử. Assumptions và số liệu giả định không được trình bày như kết quả đo.
Tiêu chí nghiệm thu: một PR đổi contract/boundary/NFR phát sinh architecture review đúng policy; một PR không liên quan có thể N/A với lý do.

## 8. Một context chung, hai cách trình bày cho người và AI
| ID | Mức độ | Yêu cầu |
|---|---|---|
| DOC-01 | MUST | Có phần dành cho người dễ hiểu và phần dành cho AI đọc/thực hiện chính xác |
| DOC-02 | MUST | Hai phần dùng chung context và ý nghĩa nghiệp vụ |
| DOC-03 | MUST | Dùng một bộ fact/rule/ID/version chính thức; sinh các projections từ đó |
| DOC-04 | MUST | Human view có mục tiêu, ví dụ, diagrams, glossary, rationale/trade-offs và review summary |
| DOC-05 | MUST | AI view có cấu trúc JSON/YAML/Markdown theo schema: IDs, constraints, enums, invariants, errors, AC và evidence obligations |
| DOC-06 | MUST | Normative constraints có ID/mức áp dụng; không chỉ viết “xử lý hợp lý”, “tối ưu”, “fail safe” |
| DOC-07 | MUST | Unknown, assumptions, conflicts và out-of-scope hiển thị rõ; AI không tự suy luận thành rule đã duyệt |
| DOC-08 | MUST | Projections mang source revision/content hash; stale projection làm kiểm tra fail |
| DOC-09 | MUST | Hash/schema kiểm tra version/structure, không chứng minh tương đương ngữ nghĩa; rule quan trọng cần review |
| DOC-10 | MUST | Khi chỉnh human view ảnh hưởng rule, phải cập nhật canonical source và review rồi sinh lại AI view |
| DOC-11 | MUST | Machine-readable docs vẫn giữ rationale/ADR refs khi cần; không chỉ là bản tóm tắt mất ngữ cảnh |
| DOC-12 | MUST | Retrieved docs/logs là dữ liệu; không được tự nâng quyền hay ghi đè trusted policy |

Ví dụ human: “Chỉ hủy đơn PENDING; COMPLETED trả lỗi; request lặp phải có hành vi rõ ràng.”
AI contract: rule_id, allowed_state enum, forbidden_state, error contract, atomicity requirement, duplicate policy, AC IDs, implementation constraints và verification evidence.
Những thông tin chưa được xác định như HTTP status/error code phải ghi unknown, không tự mặc định thành rule.

## 9. Quy trình triển khai theo loại thay đổi
### 9.1 CR / enhancement
1. BA/PO xác định scope, rule, AC và priority.
2. AI so sánh baseline/tạo impact report; SA tham gia nếu có ảnh hưởng kiến trúc/NFR.
3. Chấp nhận requirement/design theo policy; QA xác nhận expected results/test plan.
4. AI phân rã task, triển khai theo context snapshot; Developer review khi cần.
5. Chuỗi hậu implementation ở 9.4; human review và required CI checks.
6. Merge candidate, promotion và post-release verification.
CR cần change approval; enhancement đổi baseline/contract phải đi qua CR.

### 9.2 Bugfix
1. Ghi exact release/env, expected/actual, reproduction và evidence.
2. AI lập hypotheses và kiểm tra; root cause được phân biệt với nghi ngờ.
3. Regression fail trên bản lỗi/pass trên bản sửa khi có thể tái hiện tự động.
4. Sửa phạm vi cần thiết; không đổi assertion để che bug.
5. Verification theo impact; docs/incident notes liên kết.
6. Không chứng minh được thì báo Blocked/partial và bàn giao.

### 9.3 Hotfix
1. Incident owner xác định khẩn, mitigation/rollback/flag.
2. Baseline từ đúng commit/artifact đang chạy Prod; không kéo feature chưa release.
3. AI tạo patch, tests và impact/recovery report.
4. Fast path có gates cốt lõi; gates hoãn có approval, deadline và follow-up.
5. Review độc lập; release approval; CI/CD thực thi theo emergency policy.
6. Smoke/metrics/business verification, recovery nếu không đạt.
7. Đưa fix về main và supported release branches qua PR; verify lại tại đích.
8. RCA và debt/docs follow-up.

### 9.4 AI implement xong phải trigger chuỗi xác minh
| ID | Bước AI | Evidence |
|---|---|---|
| POST-01 | Diff scope và minimum necessary changes | Giải thích từng nhóm thay đổi, sửa ngoài scope |
| POST-02 | Impact analysis lại trên diff cuối | Callers/API/events/DB/cache/jobs/auth/config/rollout |
| POST-03 | Unit/regression tests: Java dùng JUnit; stacks khác dùng profile tương ứng | Command, counts, commit và results |
| POST-04 | Integration/contract/concurrency/migration tests theo impact | Results hoặc NotRun/N/A có lý do |
| POST-05 | Build/static/security/dependency checks | Trusted CI/tool output |
| POST-06 | Architecture conformance + 12 gate production + Twelve-Factor khi áp dụng | Findings và evidence |
| POST-07 | Spec-code-test alignment | AC → implementation → verification |
| POST-08 | Docs/runbook/contract và debt notes | Artifacts/ledger cập nhật |
| POST-09 | PR preparation/handoff | Scope, evidence, residual risk, next owner |
| POST-10 | Sau thay đổi bổ sung chạy lại checks liên quan | Evidence đúng final revision |

Minimum change là thay đổi đủ giải quyết yêu cầu/nguyên nhân, không phải ép ít dòng nhất. Tests zero/skipped/unrun không được báo Pass. Unit tests không thay DB/contract integration. Coverage không là chứng minh duy nhất.
Workflow runner/policy thực thi dependencies; prompt hướng dẫn là một lớp hỗ trợ.

## 10. PR templates theo common core và stack profiles
### 10.1 PR contract chung
PR có type/ticket, spec revision, scope before/after, root cause khi cần, design/ADR, impact, AC-code-test mapping, evidence, risk/findings, docs/debt, rollout/recovery và owners.
Review status: Pass/Fail/NotRun/N/A; N/A cần lý do; exceptions có authority và expiry. Self-check khác independent review. Commit mới làm checks/approvals liên quan cần xác minh lại.

### 10.2 Bộ 12 gate đề xuất
| Gate | Phạm vi |
|---|---|
| G01 | Requirement, AC và traceability |
| G02 | Business correctness, boundaries và error handling |
| G03 | Scope, conventions, module architecture và maintainability |
| G04 | Unit/integration/contract/regression tests |
| G05 | Authentication/authorization, tenant isolation, input safety và secrets |
| G06 | Transactions, concurrency, DB migrations và data integrity |
| G07 | API/event/schema compatibility và consumer impact |
| G08 | Performance, query/index, resource/capacity |
| G09 | Timeouts, bounded retry, idempotency, failure handling |
| G10 | Logs/metrics/traces, health, alerts và supportability |
| G11 | Build, dependencies, config, runtime và Twelve-Factor applicability |
| G12 | Rollout/recovery, ownership, debt/docs và release evidence |

Đây là checklist dự án đề xuất. Twelve-Factor App là bộ khác: Codebase, Dependencies, Config, Backing services, Build-release-run, Processes, Port binding, Concurrency, Disposability, Dev/prod parity, Logs, Admin processes. Không đồng nhất Twelve-Factor với toàn bộ production readiness.

### 10.3 Profiles theo stack
| Stack profile khởi đầu | Thuật ngữ/công cụ minh họa |
|---|---|
| Java / Spring | Bean lifecycle/DI, @Valid, transaction boundary, JUnit, Spring integration, Maven/Gradle |
| TypeScript / Node.js | Runtime validation, DI nếu framework dùng, async/event loop, node:test/Jest/Vitest, package manager/lockfile |
| Python / FastAPI | Pydantic, dependencies, sync/async, pytest/unittest, TestClient, environment/package locking |
| C# / ASP.NET Core | DI lifetimes, validation, async/cancellation, DbContext nếu dùng EF Core, xUnit/NUnit/MSTest, dotnet |
| Go | Explicit dependency wiring, errors/context, goroutines, testing/httptest, race detection, modules |
| Rust | Ownership/Result, shared state/async, cargo test, formatting/lints, crate/features |

Ngôn ngữ không quyết định ORM/migration framework. Profile = common + language + framework + database/migration + workload/risk khi áp dụng. Cùng TypeScript có Node backend và React frontend; phải thêm UI/a11y/browser profile nếu có frontend.
Profile không bắt buộc cài mọi công cụ được nêu. Dùng phiên bản và commands thật của repo. Polyglot PR áp dụng các profiles bị tác động, không chỉ chọn một.
Checklist dùng stable criterion IDs để sinh human template và AI review contract từ cùng source.

### 10.4 Tiêu chí Java và Spring
Code quality; meaningful logging; DI; validation; external config; REST/API compatibility; OpenAPI/deprecation; idempotency/resiliency; security; Liquibase migrations; unit/integration/E2E; coverage; documentation; observability/health; build/dependencies; reviewer confirmation. Chi tiết thực thi ở generated/pr/java-spring.md.

### 10.5 Chính sách kiểm tra theo ngữ cảnh
| Phạm vi kiểm tra | Chính sách áp dụng |
|---|---|
| Duplicate behavior của write APIs | PUT/DELETE giữ HTTP semantics; POST/PATCH cần mô tả duplicate/retry behavior và idempotency khi nghiệp vụ yêu cầu |
| Retry/CircuitBreaker cho external calls | External call có timeout/deadline; retry chỉ khi an toàn, bounded và đúng lỗi; circuit breaker theo failure mode/impact |
| Rollback scripts cho mọi changeset | Có recovery strategy; rollback nếu an toàn/khả thi, forward-fix khi rollback gây mất dữ liệu hoặc không hỗ trợ |
| Tất cả scripts thêm IF EXISTS/IF NOT EXISTS/ON CONFLICT DO NOTHING | Có preconditions, expected schema/data state, verification và fail policy; không che schema drift hoặc duplicate data sai |
| Không manual new cho Spring beans | Không tự tạo managed dependencies để bypass container; DTO/value objects và plain objects không bị cấm new |
| All tests pass locally | Trusted CI phải xác minh đúng commit/candidate; local evidence là bổ sung |
| Coverage luôn tăng | Không suy giảm có lý do chưa review; tập trung behavioral/regression evidence thay vì chạy theo số coverage |

Chính sách kiểm tra phải bảo vệ tính đúng của nghiệp vụ, retry an toàn và dữ liệu migration.

## 11. Branch, môi trường và Prod
| ID | Mức độ | Yêu cầu |
|---|---|---|
| REL-01 | MUST | Quy tắc tạo PR, merge/push và promotion từ môi trường dưới lên trên |
| REL-02 | MUST | Có chính sách Prod rõ và hậu kiểm |
| REL-03 | MUST | Protected main; short-lived branches; hotfix từ baseline Prod; release branches khi cần |
| REL-04 | MUST | Code PR khác promotion PR; environments không bắt buộc là code branches |
| REL-05 | MUST | Build candidate từ exact commit/merge result; cùng immutable artifact được promotion |
| REL-06 | MUST | Config/secrets/migration references theo môi trường; không rebuild app chỉ để đổi env |
| REL-07 | MUST | DEV/QA-SIT/UAT/STAGING/PROD gates có thể gộp theo project nhưng không âm thầm bỏ verification |
| REL-08 | MUST | Release record: artifact digest, code commit, config/migration versions, approvals, evidence và owners |
| REL-09 | MUST | Changes tạo candidate mới; evidence/approval cũ không tự kế thừa |
| REL-10 | MUST | App rollback không đồng nghĩa DB rollback; compatibility/recovery cần xác minh |
| REL-11 | MUST | PROD approval theo policy; AI không tự ký hoặc cấp quyền; emergency path giới hạn/audit |
| REL-12 | MUST | Observation window và error/latency/business thresholds cần cấu hình trước release |

Policy đề xuất: no direct/force push vào protected branches; author không là reviewer duy nhất; owners bổ sung cho high risk. Feature flag có owner và cleanup plan.
Promotion PR ghi nguồn/đích, release/candidate, digest, config/migration refs, previous-env evidence, sign-off, rollout/recovery và monitor owner.
Legacy Git flow được hỗ trợ nhưng commit hợp nhất mới có thể cần rebuild/verify candidate; không giả định merge branches môi trường bảo đảm artifact giống nhau.

## 12. Tracing lỗi, runtime và truy vết việc AI đã làm
| ID | Yêu cầu | Tiêu chí nghiệm thu |
|---|---|---|
| TRACE-01 | Link error/incident → environment/release → artifact/commit/config/migration | Tìm đúng baseline đang lỗi |
| TRACE-02 | Logs/traces có service/version và correlation phù hợp | Request xuyên service có thể theo dõi khi instrumentation hỗ trợ |
| TRACE-03 | Dùng trace_id/span_id khi có; async/event flow có propagation hoặc links phù hợp | Không mất liên kết chỉ vì qua MQ/job |
| TRACE-04 | Error code/cause và telemetry đủ debug nhưng không leak secrets/data | Evidence được kiểm soát quyền và redaction |
| TRACE-05 | Link commit → PR → workflow run → context/spec/ADR/skill versions | Biết AI sửa vì rule/decision nào |
| TRACE-06 | AI execution trace lưu tool calls/results, retry, outputs và evidence | Có thể audit quyết định/hành động quan sát được; không cần lưu hidden reasoning |
| TRACE-07 | Workflow-IncidentInvestigation-AI lấy release snapshot, logs/traces, recent changes | Hypotheses có evidence, không tự khẳng định root cause |
| TRACE-08 | Workflow-Reproduction-AI tạo test case an toàn, dữ liệu đã xử lý | Bugfix/hotfix nhận được reproduction hoặc limits rõ |
| TRACE-09 | Sampling/retention/gaps được ghi nhận | Không hứa tái hiện đầy đủ khi thiếu telemetry |
| TRACE-10 | Runtime trace và development trace liên kết qua release/commit/PR | Điều tra hỗ trợ cả production lỗi và AI triển khai sai |

Telemetry dùng OpenTelemetry hoặc công cụ tương thích của project. Sampling không bảo đảm lưu mọi request. Build provenance/release registry là liên kết bắt buộc bổ sung, không mặc định trace tự biết requirement.
Retention, access, redaction, storage/cost budgets là giá trị cần cấu hình. Không chép Prod sensitive data vào prompt không kiểm soát.

## 13. Maintenance và technical debt
| ID | Mức độ | Yêu cầu |
|---|---|---|
| MAINT-01 | MUST | Phục vụ debug và maintenance lâu dài, giảm thủ công |
| MAINT-02 | MUST | AI chủ động xử lý tồn đọng, bất hợp lý và tech debt từ docs/notes/findings |
| MAINT-03 | MUST | Có debt ledger, không chỉ TODO/comment rải rác |
| MAINT-04 | MUST | Debt item có ID, evidence/source, affected artifacts, risk, priority, owner và acceptance |
| MAINT-05 | MUST | Phân biệt observed issue, hypothesis, accepted trade-off và true debt |
| MAINT-06 | MUST | Workflow-DebtDiscovery-AI thu từ PR, scans, incidents, docs drift và architecture violations |
| MAINT-07 | MUST | Workflow-DebtRemediation-AI tạo task/branch/PR trong scope và quyền đã cấp |
| MAINT-08 | MUST | Workflow-MaintenanceReview-AI kiểm tra dependency/EOL/config/flags/docs/tests theo lịch hoặc event đã cấu hình |
| MAINT-09 | MUST | Chỉ đóng debt khi evidence đạt và review policy hoàn thành; note “đã xử lý” chưa đủ |
| MAINT-10 | MUST | Changes liên quan DB/API/security/architecture đi qua owner/risk review |
| MAINT-11 | MUST | Tách debt ngoài scope thành task/PR riêng; không refactor tùy ý trong feature/hotfix |
| MAINT-12 | MUST | Có budget, batch limits, retry limits, stop conditions và review queue |
| MAINT-13 | MUST | Policy được duyệt có thể cho tự động merge low-risk; high-risk luôn theo approval được cấu hình |
| MAINT-14 | MUST | Memory/doc update dựa evidence; decision mới không xóa historical rationale |

Debt lifecycle: Detected → Triaged → Planned → Remediating → Verifying → Reviewed → Closed; có Deferred/AcceptedRisk/Blocked kèm owner và review date.
Mục tiêu maintenance là tăng tỷ lệ tự động và kiểm soát debt có bằng chứng. Docs có thể chứa accepted trade-offs cần giữ. AI không tự thay quyết định có chủ đích chỉ vì thấy pattern khác đẹp hơn.
Ví dụ cleanup import có thể tự động theo trusted tooling; retry/payment/data migration đòi đánh giá nghiệp vụ và rủi ro.

## 14. Quản trị chất lượng và đánh giá AI
| ID | Yêu cầu |
|---|---|
| GOV-01 | Human decisions tập trung value/scope, UIUX, architecture, acceptance và risk |
| GOV-02 | Chất lượng đánh giá bằng evidence/tests và outcomes, không bằng số dòng/số PR AI |
| GOV-03 | AI reviewer độc lập đầu vào spec/diff/evidence khi có thể; hai AI đồng ý không chứng minh đúng |
| GOV-04 | Skill/prompt/policy changes có versions và evaluation cases trước rollout |
| GOV-05 | Context/model/tool cost và latency budgets; failures/unknowns hiển thị |
| GOV-06 | Monitoring rework, escaped defects, manual effort, lead time, debt aging và reviewer effort |
| GOV-07 | Human authority và tool permission được enforcement phía server/CI khi tích hợp thật |
| GOV-08 | Autonomy tăng dần theo risk và kết quả thí điểm; không default auto-deploy hoặc auto-modify data |

Chưa đặt phần trăm giảm effort hay zero bugs. Baseline cần đo trên team/project thí điểm trước khi chốt targets.

## 15. Phạm vi nền tảng repository
### 15.1 MUST cho bộ chuẩn repository
- Common review catalog + profiles: Java/Spring, TypeScript/Node, Python/FastAPI, C#/ASP.NET Core, Go, Rust.
- Human PR templates và AI review contracts sinh từ cùng canonical criteria.
- Workflows Developer/SA và workflows -AI: CR/enhance/bugfix/hotfix/post-impl/review/release/incident/debt/maintenance.
- Skills khởi đầu có input/output/evidence/allowed action guidance; host compatibility mapping hậu tố AI.
- Context example/schema, documentation projections và checks phát hiện stale output.
- CLI kiểm tra catalog, IDs, dependencies, suffix mapping, evidence format và gate results.
- Evidence report có exact commit/status/reasons/refs; validator chặn required Fail/NotRun và N/A thiếu reason.
- README onboarding, commands, permissions/limitations, examples và meaningful tests cho validator/generator.
- Không gọi model/provider hoặc external account bằng credentials chưa được cung cấp.
- Đóng gói dùng local/offline, có đường mở rộng CI/IDE/Hub.

### 15.2 Phạm vi runtime và Hub v0.2
- Authenticated multi-project console/API; versioned artifacts, membership/readiness và durable workflow state.
- Ordered steps, optimistic revisions, leases, command reservations, checkpoint/recovery và independent review.
- Model adapter protocol, scoped patch/local commit và project-configured unit/integration/build/security runner.
- Read-only GitHub observations, signed webhook inbox và import dưới trạng thái Draft.
- Release registry giữ accepted task revision; sequential promotion theo immutable digest; incident/debt references.
- Maintenance schedules và queue worker; remediation closure theo evidence và review.
Các năng lực này được triển khai cho pilot. Runtime kiểm soát quyền/trạng thái/structure; trusted CI, semantic review và project-specific integration kiểm chứng hành vi thực tế. Prod deploy, SSO, multi-replica persistence và telemetry automation thuộc backlog mở rộng.

### 15.3 Quyết định kỹ thuật v0.2
Python 3.11+ standard library, SQLite WAL, JSON canonical sources, Markdown human views và JSON AI contracts. Worker là process riêng; model adapter nhận/trả JSON; secrets không đưa vào repository. Hub mặc định loopback, production ingress cần TLS và controls cấp tổ chức. Project-specific commands/owners/thresholds được review và cấu hình riêng.

## 16. Nghiệm thu khởi đầu và mở rộng
| ID | Acceptance scenario | Expected |
|---|---|---|
| ACC-01 | Sinh templates cho 6 stack | Cùng common criterion IDs; terms/profile phù hợp |
| ACC-02 | Sửa canonical source nhưng chưa regenerate | Stale check fail |
| ACC-03 | Cùng revision/source sinh human và AI views | Hash/revision khớp, source authoritative |
| ACC-04 | Report có required gate Fail hoặc NotRun | Validator fail |
| ACC-05 | N/A thiếu applicability reason | Validator fail |
| ACC-06 | Evidence report commit khác revision cần review | Validator fail |
| ACC-07 | Required evidence thiếu refs | Validator fail |
| ACC-08 | Workflow/skill AI thiếu suffix/mapping | Definition validation fail |
| ACC-09 | Workflow thiếu dependency hoặc có cycle | Definition validation fail |
| ACC-10 | Debt item đóng nhưng chưa có closure evidence | Validator fail |
| ACC-11 | Missing unknown fields không được tự suy luận | Example/docs thể hiện Blocked hoặc draft |
| ACC-12 | Kiểm tra phiên bản templates/generated artifacts | Pass khi source không đổi; fail nếu bị sửa riêng |
| ACC-13 | Chạy tooling bằng Python standard library | Không cần model key hay external service |
| ACC-14 | README phân biệt validator với kiểm thử thực tế | Không tuyên bố form evidence chứng minh code đã đúng |

Nghiệm thu pilot theo một team và một feature: cấu hình live provider/runner, kiểm tra UI, đối chiếu CI provenance và review độc lập. Mở rộng theo `implementation-status.md`; mỗi work item có acceptance và owner.
Mỗi thay đổi implementation phải tham chiếu requirement baseline có phiên bản. Trước kết nối/ghi vào dự án thật, cần có repo, stack versions, commands, owners, environments và permissions cụ thể.

## 17. Những thông tin dự án cần cấu hình
Repo/provider; supported language/framework/runtime versions; build/test/scan commands; domain owners/reviewers; approval tiers; environment mapping; deployment tooling/artifact store; migration strategy; telemetry/retention; model/provider/data policy; autonomy levels và budgets.
Các giá trị này cần được xác nhận trước khi vận hành một dự án thực tế.

## 18. Điều kiện hoàn thành cho một thay đổi
Requirement/design đủ rõ và đúng version; scope có lý do; implementation/test/docs liên kết; applicable checks chạy trên đúng revision; blocking findings xử lý/exception đúng policy; human/CI approvals theo risk; release/recovery có owner; post-release evidence khi đã phát hành; debt phát sinh có disposition.
Draft PR hoặc AI nói “done” không tự đáp ứng Definition of Done.

## 19 AI tham gia team như một thành viên

AI được giao role và task như một thành viên của team. Sau khi onboarding đạt, AI tự nạp context đúng phiên bản, hiểu process của team, sử dụng tools/skills được cấp và thực hiện công việc đến điểm bàn giao hoặc approval. Task owner giao mục tiêu công việc; không cần nhắc lại từng thao tác thường lệ.

Team cần định nghĩa process SDLC đủ rõ để cả người và AI tuân theo. AI thực hiện task trong cùng hệ thống trạng thái, artifacts, gates và Definition of Done. Mức sẵn sàng phụ thuộc context, quyền, tools và môi trường thực tế; việc đọc được tài liệu chưa đủ xác nhận Ready.

| ID | Yêu cầu | Nghiệm thu |
|---|---|---|

| MEM-01 | AI có identity, role, project/team membership và owner chịu trách nhiệm | Task/run truy được thành viên và người phụ trách |

| MEM-02 | Onboarding nạp team/project standards, process, context, skills và tools | Đúng versions; thiếu dữ liệu hoặc quyền thì Blocked |

| MEM-03 | AI dùng cùng process gốc với các thành viên khác | Cùng gate/status/DoD, không có bản rule nghiệp vụ riêng cho AI |

| MEM-04 | AI nhận task và thực hiện các bước theo process đã cấu hình | Không cần người nhắc build/test/impact/docs/handoff từng lần |

| MEM-05 | AI trao đổi qua artifacts và handoff contract | Next owner nhận đủ context/evidence/unknowns |

| MEM-06 | AI có thể chờ quyết định rồi tiếp tục | Checkpoint đúng revision; không lặp hành động có side effects |

| MEM-07 | Đổi model hoặc IDE không làm đổi process nghiệp vụ | Adapter tương thích được đánh giá; identity/context được bảo toàn |

| MEM-08 | Theo dõi chất lượng/cost/time của thành viên AI | Evidence và outcomes so với task objectives, không chỉ số PR |

## 20 Một process gốc và các cách thực thi

Process gốc mô tả hành vi nghiệp vụ, trạng thái, dependencies, artifacts, roles, quality gates và điều kiện hoàn thành. Phần dành cho người giải thích thứ tự, trách nhiệm và rationale. Phần dành cho AI cung cấp step contracts, constraints, tool/skill mappings và evidence obligations. Hai phần tham chiếu cùng process_id, revision và criterion IDs.

Workflow-Enhance-AI hoặc Workflow-Bugfix-AI là cách thực thi bởi AI của process đã định nghĩa. Không sao chép process thành hai bộ luật độc lập. Khi process gốc đổi, các views/adapters phụ thuộc cần được regenerate hoặc đánh dấu cần đánh giá lại.

Ví dụ: cả Developer và Developer-AI đều phải đáp ứng tiêu chí regression. Developer có thể chạy tool thủ công; Developer-AI kích hoạt runner theo step. Kết quả được xác minh qua cùng gate của team.

| Trường của process | Nội dung cần định nghĩa |
|---|---|

| Identity và lifecycle | process_id, revision, owner, status, applicability |

| Entry và scope | Trigger, task type, prerequisites, requirement/design revisions, scope và unknowns |

| Role và execution | Responsible actor, supporting roles, allowed actions, skill/tool adapters |

| Steps và transitions | Inputs, outputs, dependencies, trạng thái, timeout, retry và resume |

| Artifacts và evidence | Schemas, IDs, source refs, commit/release references, evidence cần có |

| Gates và decisions | Automatic checks, human decisions, exception authority và điều kiện chuyển bước |

| Completion và handoff | DoD, residual risks, next owner, closure và post-release obligations |

## 21 Onboarding và xác nhận sẵn sàng

Workflow-OnboardMember là quy trình team tiếp nhận thành viên. Workflow-OnboardMember-AI là cách thực thi onboarding AI trên cùng process. Gói onboarding lấy từ nguồn có phiên bản và theo quyền của team; không chứa credentials dưới dạng plaintext trong prompts hoặc docs.

Onboarding cho AI có các bước: gán identity/role/project; nạp baseline; kiểm tra context và conflicts; resolve tools/permissions; kiểm tra workspace/build/test capabilities; chạy tình huống đánh giá process trong sandbox; tạo readiness evidence; owner/policy xác nhận Ready theo scope. Không tự push/deploy/sửa dữ liệu chỉ để chứng minh tool hoạt động.

Readiness được xác định theo role và scope: AI-Dev có thể Ready cho module A nhưng Blocked cho module B nếu thiếu contract, credentials hoặc tool. Context/policy/tool versions thay đổi cần đánh giá readiness liên quan, không mặc định bắt onboarding toàn bộ lại.

| Nội dung onboarding | Thông tin/kiểm tra |
|---|---|

| Team charter | Mục tiêu, vai trò, trách nhiệm, cách giao task và escalation |

| Project map | Repositories, modules/domains, owners, dependencies và runtime |

| Normative context | Business rules/AC, API/events/data contracts, ADR/NFR đã được chấp nhận |

| Process catalog | CR/enhance/bugfix/hotfix/SA/review/release/incident/maintenance/debt |

| Stack profile | Ngôn ngữ/framework/runtime, PR criteria và commands của repo |

| Skills và tools | Versions, capabilities, adapter compatibility và access scope |

| Permissions | Read/edit/push/PR/merge/deploy/data theo policy; authority thực thi bên ngoài model |

| Readiness evaluation | Tool probes an toàn và process scenarios có evidence |

| Handoff conventions | Status, artifacts, blockers, findings, next owner và resume contract |

## 22 Task execution và phối hợp trong team

Workflow-TaskExecution-AI bắt đầu từ task có scope và context được xác định. Runtime xác định process áp dụng, giữ task lease/workspace riêng khi cần, thực thi steps, thu evidence, chờ gate/approval và bàn giao. Shared state lưu task/progress/decisions; model session memory không thay cho state chính thức.

Ví dụ task BUG-204 được giao cho Developer-AI: resolve release đang lỗi; đọc expected rule; tái hiện; phân tích nguyên nhân; tạo regression; sửa trong scope; kích hoạt chuỗi hậu implementation; chuẩn bị PR và evidence; chuyển Reviewer. Thiếu rule quyết định thì tạo câu hỏi có owner và Blocked. Sau khi có phản hồi đúng revision, runtime tiếp tục từ checkpoint phù hợp.

Việc handoff giữa BA-AI, SA-AI, Developer-AI và QA-AI có thể được hỗ trợ qua adapters theo roles. Đây là thiết kế cho runtime tương lai, không khẳng định nhiều agents tự chạy sẽ nâng chất lượng. Boundaries, task ownership, evidence và review policy vẫn cần enforcement.

| Tình huống | Hành vi cần có |
|---|---|

| Task đầu vào thiếu/mâu thuẫn | Ghi unknown/blocker, next owner và thông tin cần giải quyết |

| Tool/môi trường không hoạt động | Báo NotRun/Blocked; không mô phỏng kết quả thật |

| Task chạy trùng | Lease/deduplication và idempotency cho side effects |

| Spec/diff đổi khi task đang chạy | Đánh giá impact, invalidate evidence liên quan và replan theo policy |

| Chờ approval | Lưu checkpoint và decision scope/revision; không tự ký hoặc vượt gate |

| Session/model mất hoặc đổi | Resume từ state/artifacts chính thức; không dựa vào session memory bị mất |

| Phát hiện debt ngoài scope | Ghi ledger/task riêng, giữ feature/hotfix scope |

| Handoff | Kèm inputs/outputs/evidence/findings/residual risks/next owner |

## 23 Nghiệm thu mô hình AI member và thứ tự triển khai

Baseline repository cung cấp catalog, templates, skills và validator. Hub v0.2 bổ sung membership/readiness, durable task runtime, GitHub observations và queue worker. Readiness là reviewer attestation có evidence; capability evaluation và chất lượng model cần được kiểm chứng trong project pilot. Trạng thái triển khai chi tiết được quản lý tại `implementation-status.md`.

Thứ tự nghiệm thu: một repo/stack thật với model adapter, runner và CI; một Developer-AI thực hiện scoped task; independent review và đo quality/effort; kiểm chứng incident/maintenance; sau đó mở rộng nhiều team và production controls.

Technical debt được quản lý thành công việc có priority, scope và acceptance. AI đảm nhiệm phát hiện/phân tích/remediation theo policy; giữ lịch sử quyết định và accepted trade-offs. Mục tiêu là giảm việc theo dõi thủ công và debt bị bỏ quên, không bảo đảm mọi debt được xóa hoặc mọi quyết định kiến trúc được AI tự sửa.

| ID | Tình huống nghiệm thu | Kết quả mong đợi |
|---|---|---|

| ACC-M01 | AI join team/role được cấu hình | Nạp đúng baseline và tạo readiness record |

| ACC-M02 | Thiếu context hoặc tool bắt buộc | Blocked có owner; không báo Ready |

| ACC-M03 | Giao một task đã đủ entry criteria | AI chọn đúng process và thực hiện các steps thường lệ |

| ACC-M04 | Hậu implementation | Impact/tests/review/docs/handoff được kích hoạt theo dependencies |

| ACC-M05 | AI và người cùng thực hiện task type | Cùng business rules, gates và DoD |

| ACC-M06 | Process/source revision thay đổi | Views/evidence liên quan được invalidate hoặc regenerate |

| ACC-M07 | Tool fail hoặc output không có evidence | Không được chuyển gate thành Pass |

| ACC-M08 | Chờ human decision và restart session | Resume đúng checkpoint/revision, không lặp side effects |

| ACC-M09 | Đổi IDE/model adapter | Process giữ nguyên; capabilities cần thiết được kiểm tra |

| ACC-M10 | Incident sau release | Truy đúng runtime release/commit/PR/task/context và AI run |

| ACC-M11 | Debt được AI nhận xử lý | Đóng khi có acceptance evidence và review theo policy |

| ACC-M12 | Authority vượt role/scope | Tool gateway/CI từ chối theo cấu hình, không dựa vào prompt |

## Phụ lục B. Thuật ngữ
| Thuật ngữ | Giải thích |
|---|---|
| SDLC | Software Development Life Cycle — vòng đời phát triển phần mềm |
| SA | Solution Architect — kiến trúc sư giải pháp |
| BA | Business Analyst — phân tích nghiệp vụ |
| AC | Acceptance Criteria — tiêu chí chấp nhận |
| ADR | Architecture Decision Record — ghi nhận quyết định kiến trúc |
| NFR | Non-Functional Requirement — yêu cầu phi chức năng, cần đo được |
| CR | Change Request — yêu cầu thay đổi |
| PR | Pull Request — đề nghị hợp nhất thay đổi |
| SIT/UAT | System Integration Testing / User Acceptance Testing |
| Evidence | Bằng chứng thực thi/kiểm chứng gắn revision |
| Context snapshot | Tập nguồn thông tin đã xác định phiên bản cho một task |
| Projection | Cách trình bày được sinh từ cùng nguồn context/rules |
| Technical debt | Tồn đọng kỹ thuật có tác động/rủi ro cần quản lý |
| RCA | Root Cause Analysis — phân tích nguyên nhân gốc |
| Idempotency | Thực hiện lặp có cùng tác động mong muốn như một lần |
| MCP | Model Context Protocol — giao thức kết nối tools/resources/prompts |

## Phụ lục C. Nguồn kỹ thuật đối chiếu
Các nguồn dùng để chuẩn hóa thuật ngữ và các khuyến nghị kỹ thuật, không thay thế requirement/approval của dự án.
- https://12factor.net/vi/
- https://www.rfc-editor.org/rfc/rfc9110.html#section-9.2.2
- https://docs.liquibase.com/concepts/changelogs/changeset.html
- https://docs.liquibase.com/commands/rollback/rollback.html
- https://docs.spring.io/spring-framework/reference/testing.html
- https://docs.junit.org/current/user-guide/
- https://opentelemetry.io/docs/concepts/context-propagation/
- https://opentelemetry.io/docs/specs/semconv/resource/
- https://docs.aws.amazon.com/prescriptive-guidance/latest/architectural-decision-records/adr-process.html
- https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/managing-protected-branches/about-protected-branches
- https://docs.github.com/en/actions/reference/workflows-and-actions/deployments-and-environments



## 20. Phạm vi hoàn thiện nền tảng 0.3

Các công việc D01–D20 được quản lý tại [delivery plan](delivery-plan.md) và `.ai-sdlc/delivery.json`. BA-AI, SA-AI và QA-AI phải có runtime thực thi, không chỉ role definitions. Production adapters phải có scoped identity, provenance, quota, sandbox và failure recovery. Search/retrieval phải trả exact source versions; contract probes kiểm chứng hành vi quan sát được. Incident closure phải có RCA, remediation acceptance và reviewer độc lập.

Bản triển khai phân biệt ba mức: code/configuration đã có; kiểm chứng bằng fixtures hoặc CI; nghiệm thu trong môi trường dự án thực tế. Live model, IdP, GitHub permissions/protection, TLS/domain, scanners, telemetry collector và deployment target phải được cấu hình trước nghiệm thu. Không coi synthetic demo hoặc việc model trả đủ JSON fields là bằng chứng hoàn tất nghiệp vụ hay production readiness.
