# API contract

Base URL `/api`. Bearer tokens xác định subject, role và project scope. Mutation nhận `expected_revision` khi cập nhật bản ghi; revision mismatch trả 409. Body JSON tối đa 1 MiB. Error response có dạng `{"error":"message"}`. Role admin có quyền quản trị, nhưng independent task review vẫn chặn author/claimant tự chấp nhận.

| Method và endpoint | Role | Nội dung |
|---|---|---|
| GET /me, /catalog | Authenticated | Identity; process, criteria, skills và tools |
| GET /projects | Project scoped | Projects được phép truy cập |
| POST /projects | Admin | id, name, repository, profiles, environments |
| POST /credentials | Admin | project_id, subject, role; token chỉ trả một lần |
| POST /credentials/revoke | Admin | project_id, subject |
| GET /{kind}?project={id} | Project scoped | artifacts, members, tasks, debt, releases, incidents, schedules |
| GET /{kind}/{id} | Project scoped | Current record |
| GET /{kind}/{id}/history?revision={n} | Project scoped | Revision list hoặc exact historical record |
| POST /artifacts | Developer/Agent/Reviewer | Structured content, type, title, unknowns; luôn Draft |
| POST /artifacts/{id}/revise | Developer/Agent/Reviewer | Content revision mới; invalidate dependent tasks/readiness |
| POST /artifacts/{id}/approve | Reviewer | reason; không còn unknowns |
| POST /members | Admin | id, name, role agent/developer |
| POST /members/{id}/onboard | Reviewer | artifact_ids, capabilities, evidence_refs |
| POST /tasks | Developer/Agent/Reviewer | id, project_id, title, type, commit, artifact_ids |
| GET /tasks/{id}/context | Project scoped | Human view và AI contract có cùng snapshot |
| GET /tasks/{id}/trace | Project scoped | Task, historical release snapshots, incidents, debt, events |
| POST /tasks/{id}/claim | Agent/Developer | Expected revision; trả lease_token một lần |
| POST /tasks/{id}/heartbeat | Claimant | lease_token |
| POST /tasks/{id}/bind-commit | Claimant | commit; trước khi đóng implementation step |
| POST /tasks/{id}/begin-verification | Runner | step_id; trả verification_token một lần |
| POST /tasks/{id}/complete | Theo step kind | step_id, status, commit, context_hash, summary, evidence_refs |
| POST /tasks/{id}/wait-review | Claimant | Release lease tại review checkpoint |
| POST /tasks/{id}/block | Claimant | reason, lease_token |
| POST /tasks/{id}/resolve-verification | Reviewer | Reason sau khi xác nhận runner đã dừng |
| POST /tasks/{id}/refresh | Reviewer/Developer | Reset evidence, context và process; optional commit |
| POST /tasks/{id}/approve | Reviewer độc lập | reason; chỉ ReadyForHumanReview |
| POST /debt | Developer/Agent/Reviewer | risk, owner, acceptance, source_refs |
| POST /debt/{id}/transition | Theo target state | status, task_id, closure evidence hoặc deferred reason/review_date |
| POST /releases | Release Owner | accepted task_id, commit, digest, config_refs, recovery, evidence_refs |
| POST /releases/{id}/promote | Release Owner | environment, artifact_digest, evidence_refs, previous_env_evidence |
| POST /incidents | Project contributor | release_id, environment, trace_id, evidence_refs |
| POST /schedules | Admin | interval_seconds, artifact_ids, commit, title |
| POST /schedules/{id}/toggle | Admin | enabled |
| POST /maintenance/tick | Runner | project_id; bounded due-task enqueue |
| GET /audit?project={id}&entity={id} | Project scoped | Append-only events, tối đa 500 bản ghi |
| POST /integrations/github/sync | Integrator | project_id, repository, records |
| GET /integrations/github/inbox?project={id} | Integrator | Pending signed deliveries |
| POST /integrations/github/consume | Integrator | project_id, delivery_id; atomic import và acknowledge |
| POST /webhooks/github | HMAC authentication | Raw GitHub payload; X-Hub-Signature-256, X-GitHub-Delivery |

## Step evidence

Artifact steps cần claimant lease và references. Command steps cần runner reservation, verification_token, exit_code, command và output_digest; unit thêm counts executed/failed/skipped. Unit Pass yêu cầu executed > 0 và failed = 0. Chỉ integration được N/A với reason. Không nhận NotRun như kết quả hoàn thành.

Production assessment chứa `criteria_results` đủ common và project stack IDs; mỗi entry có id, status, evidence_refs, reason nếu N/A. Always criteria không được N/A. Fail/NotRun khiến assessment step Failed. Production review cần Reviewer độc lập, đủ G01–G12, evidence cho từng gate; core gates không được N/A. Human approval không được thay bằng model metadata.

## Adapter protocol AI

Input: `protocol`, `step`, `task`, `context`, `workspace`, `allowed_paths`, `data_egress_approved`, `instructions`.
Output: `summary`, `evidence_refs`, optional `changes: [{path,content}]`, `criteria_results`, `model_metadata`, hoặc `blocked_reason`.

Chỉ implementation step có file changes. Worker kiểm tra path, clean baseline, local commit và real runner output. Adapter không được push/merge/deploy. Worker lưu model/usage metadata khi adapter cung cấp; đây là thông tin quan sát, không cấp quyền.

## API mở rộng 0.3

Tất cả endpoint trừ health/static yêu cầu identity và project scope. Mutation dùng JSON; actions trên record có `expected_revision`. Chi tiết required fields xem implementation và tests, không gửi object Pass tùy ý.

| Endpoint | Quyền/thực thi |
|---|---|
| `GET /api/catalog` | Baseline hash, roles, runtime sandbox/budget controls |
| `POST /api/role_runs` | Developer/reviewer; approved artifact IDs, full commit, BA-AI/SA-AI/QA-AI |
| `GET /api/role_runs/{id}/context` | Human Markdown và AI snapshot cùng source hash |
| `POST /api/role_runs/{id}/{action}` | Claim/heartbeat/block/bind-commit/begin-verification/complete/approve; ordered contracts, lease và independent review |
| `GET /api/search?project=P&q=ID` | Exact ID/lexical scoped approved sources và citations |
| `POST /api/retrieve` | project_id, query, limit; approved content và version/hash |
| `GET /api/contracts/export?artifact=ID` | Approved domain/architecture contract projection |
| `POST /api/telemetry` | Integrator; allowlisted release/trace metadata, không raw logs |
| `GET /api/incidents/{id}/trace` | Release → task/artifact snapshots → telemetry/history |
| `POST /api/incidents/{id}/transition` | Investigating/Mitigating/Resolved/Closed; verified remediation và independent closure |
| `POST /api/budgets` | Admin cấu hình quota project |
| `POST /api/budgets/reserve` | Claim-bound reservation; project_id, call_id, entity_kind/entity_id, max_tokens |
| `POST /api/budgets/settle` | Conservative accounting; recovery cần reviewer/admin reason |
| `POST /api/authorizations` | Reviewer authorize Accepted exact task/head/base, bounded TTL |
| `POST /api/integrations/github/ci` | Integrator; server fetch required trusted check/App at commit |
| `POST /api/integrations/github/pr` | Integrator; consume authorization, durable operation reservation, Draft PR |
| `POST /api/integrations/github/reconcile-pr` | Read reconciliation, exact branch/marker/candidate, không retry write tự động |
| `POST /api/pr_operations/{id}/recover` | Reviewer recovery của reservation treo; reason/evidence refs |
| `POST /api/maintenance/discover` | Runner/integrator; deduplicated drift/unknown debt findings |
| `GET /api/audit/integrity?head=HASH` | Global admin; chained/signature/external-anchor validation |

GitHub PR adapter không publish branch, merge PR hoặc deploy. Branch phải có exact accepted commit từ pipeline publish đã được team authorize. Promotion trong Hub ghi policy/evidence, không tự thực hiện rollout hạ tầng. Telemetry ingestion nhận metadata đã redacted qua integrator; chưa có OTLP receiver hoặc collector agent native.
