# Tracing, incident và maintenance

## Hợp đồng truy vết

Runtime correlation sử dụng incident/error, trace/span, service/version và environment để xác định release. Release registry giữ artifact digest, commit, config/migration references và accepted task revision. Task snapshot giữ requirement/ADR/contract versions, process/baseline hash, actor, tool/model metadata và evidence.

`GET /api/tasks/{id}/trace` trả current task, historical accepted snapshots của releases, incidents, debt và audit events. `GET /api/tasks/{id}/history` cung cấp revisions; historical context không bị mất khi refresh task. Human view và AI JSON context được lấy từ cùng snapshot. Capture actions và observable outputs, không lưu hidden reasoning.

Hub hỗ trợ lưu trace references; instrumenting OpenTelemetry, sampling, propagation cho HTTP/MQ/jobs và telemetry ingestion thuộc ứng dụng. Thiếu retention hoặc propagation có thể làm incident không tái dựng đầy đủ; ghi rõ unknowns trong RCA.

## Incident workflow và Incident-AI

1. Incident Owner ghi severity, exact release/environment, trace references và phạm vi ảnh hưởng.
2. Incident-AI đọc historical context/evidence của release, so sánh changes và lập hypotheses có references.
3. Tái hiện trong môi trường kiểm soát bằng dữ liệu đã làm sạch. Phân biệt causal evidence với giả thuyết.
4. Owner chọn mitigation, rollback, bugfix hoặc hotfix theo authority của team.
5. Task thực hiện regression/impact và review. Release Owner ghi deployment/recovery evidence.
6. Xác minh metrics và nghiệp vụ sau phát hành; cập nhật RCA, runbook, regression và debt follow-up.

v0.2 lưu incident cùng hypotheses ban đầu và liên kết release. Incident triage/state transitions, auto telemetry ingestion và RCA automation chưa được triển khai đầy đủ; không suy diễn incident đã resolved từ trạng thái task.

## Maintenance và Maintenance-AI

Schedule có interval, context references và baseline commit. Trusted runner hoặc project worker kiểm tra đến hạn, tạo tối đa một active task cho mỗi schedule. Worker nhận task theo readiness, process, scope và commit. Approval của maintenance task cập nhật schedule baseline sang accepted commit. Schedule không thay thế OS/service supervision; nếu worker không chạy, task không tự thực thi.

Debt ledger dùng trạng thái Detected → Triaged → Planned → Remediating → Verifying → Reviewed → Closed. Deferred/AcceptedRisk cần reason và review date. Closure cần accepted remediation task và review evidence. Hub không tự chọn priority/risk hoặc sửa accepted architectural trade-offs.

## Release và recovery

Release Owner đăng ký candidate từ accepted task revision. Promotion giữ artifact digest, code commit, config/migration references, previous-environment evidence và actor. Thay accepted task revision làm candidate cũ không đủ điều kiện promotion; historical snapshot vẫn phục vụ tracing.

Application rollback khác database rollback. Expand/contract, forward fix, feature flags và recovery rehearsal được chọn theo project migration strategy. Hub ghi registry; deployment adapter bên ngoài thực thi và trả evidence. Prod approval phải đúng identity và candidate revision.

## Data operations

SQLite persistence giữ record revisions và append-only audit API; đây không phải tamper-evident audit store. Backup bằng SQLite backup API, kiểm thử restore và giới hạn filesystem access. Evidence retention/redaction, logs storage và secrets thuộc runbook/policy. Không ghi credentials hoặc dữ liệu nhạy cảm vào memory artifacts.

## RCA và maintenance 0.3

Incident gắn release đã promote vào đúng environment. Integrator nhập telemetry metadata gồm trace ID, service, method/status/error type và duration; không nhập payload giao dịch hoặc secret. Hypothesis có trạng thái Unproven/Supported/Refuted và evidence refs; không dùng confidence thay bằng chứng.

Chuyển Resolved cần root cause, accepted remediation task và verification refs. Chuyển Closed cần reviewer độc lập với resolution actor, learning và preventive actions. Reopen giữ lịch sử. Trace dùng immutable release/task/artifact snapshot để điều tra đúng hành vi tại thời điểm deploy, thay vì chỉ đọc tài liệu mới nhất.

Worker pool gọi discovery/tick: stale task context, unknown artifact và deferred-risk review đến hạn tạo Detected debt có fingerprint; không tạo trùng mỗi vòng và không tự đóng debt. Owner chọn/remediate bằng maintenance task; Closed cần Accepted task và evidence. AI được giao xử lý backlog trong phạm vi approved plan, không đảm bảo technical debt bằng 0 hoặc tự chấp nhận rủi ro.
