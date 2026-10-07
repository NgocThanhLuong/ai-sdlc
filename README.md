# AI SDLC

AI SDLC chuẩn hóa và điều phối phát triển phần mềm với AI là lực lượng triển khai chủ lực. Thành viên AI nhận task, sử dụng context có phiên bản và thực thi process chung của team. Con người quản trị nghiệp vụ, UI/UX, kiến trúc, review và quyết định rủi ro.

## Bức tranh tổng quan

![AI SDLC overview](docs/diagrams/01-overview.svg)

[Xem bốn góc nhìn: overview, Developer-AI, Hub architecture và tracing/maintenance](docs/overview.md).

## Năng lực v0.3 candidate

| Thành phần | Năng lực |
|---|---|
| Central Hub | Console và API cho projects, knowledge, members, tasks, debt, releases, incidents và maintenance |
| Context | Draft/Approved, immutable versions, task snapshots, history và invalidation khi nguồn thay đổi |
| Workflow runtime | CR, enhancement, bugfix, hotfix, maintenance; step dependencies, leases, checkpoints và recovery |
| Developer-AI | Model adapter, scoped patches, local Git commit, verification commands và review handoff |
| Quality | 12 production gates; common criteria và 6 stack profiles; evidence gắn đúng commit/context |
| GitHub | Read-only synchronization và signed webhook inbox; observations được review trước khi thành context |
| Traceability | Incident → release → accepted task revision → context, process và evidence |
| Role runtime | BA-AI / SA-AI / QA-AI ordered runs; Draft artifacts, QA command evidence và independent acceptance |
| Governance | Server-fetched CI, PR authorization/checkpoints, conservative model quota và audit chain |
| Production adapters | PostgreSQL, OIDC introspection/SSO proxy, mounted secrets, encrypted backup và isolated command runner |
| Maintenance | Schedule tạo task, queue worker nhận việc và debt closure có review |

Stack profiles: Java/Spring, TypeScript/Node.js, Python/FastAPI, C#/ASP.NET Core, Go và Rust. Human PR templates và AI review contracts được sinh từ cùng canonical source. Workflows, skills và tools dành riêng cho AI có hậu tố `AI`.

## Chạy Hub

Yêu cầu Python 3.11+, Git và trình duyệt; không cần cài dependencies ngoài standard library.

### Xem demo

```bash
python3 -m hub.demo --port 8080
```

Mở `http://127.0.0.1:8080` trên máy chạy lệnh. Console tự kết nối với dữ liệu mô phỏng về context, onboarding, bugfix/enhancement/CR, debt và maintenance. Demo sử dụng API Hub thật, chỉ cho phép xem và tạo database tạm riêng cho mỗi lần chạy. Tắt tiến trình để xóa dữ liệu demo. Các trạng thái approval/readiness và commit mẫu không phải evidence của dự án thực tế; demo không chạy model, worker hoặc deployment.

### Workspace vận hành

```bash
export AI_SDLC_ADMIN_TOKEN="$(python3 -c 'import secrets; print(secrets.token_urlsafe(32))')"
python3 -m hub.server --database .hub/hub.sqlite3 --port 8080
```

Mở `http://127.0.0.1:8080` và kết nối bằng admin token của phiên chạy. Làm theo [runbook](docs/runbook.md) để tạo project, phê duyệt context, onboarding, cấp identity độc lập và cấu hình worker. Hub quản lý quy trình ngay khi khởi động; AI implementation cần model adapter và runner commands đã được project review.

## Kiểm tra repository

```bash
python3 scripts/sdlc.py check-definitions
python3 scripts/sdlc.py check
python3 -m unittest discover -s tests -v
python3 scripts/security_check.py
python3 -m compileall -q hub scripts
node --check hub/static/app.js
```

Canonical sources nằm tại `.ai-sdlc/`. Sinh các baseline views bằng `python3 scripts/sdlc.py generate`; không sửa generated views riêng. Runtime process definitions nằm tại `.ai-sdlc/processes.json`, execution tools tại `.ai-sdlc/tools.json`. CI chạy trên Python 3.11 và 3.12.

## Tài liệu

- [Yêu cầu nền tảng](docs/requirements-baseline.md)
- [Kiến trúc Hub](docs/architecture.md)
- [Process policy, SA và promotion](docs/process-policy.md)
- [Vận hành, onboarding và recovery](docs/runbook.md)
- [API và model/runner contracts](docs/api.md)
- [Tracing, incident và maintenance](docs/operations.md)
- [Trạng thái triển khai và nghiệm thu](docs/implementation-status.md)
- [Kế hoạch hoàn thiện và dependencies](docs/delivery-plan.md)
- [Production rollout](docs/production.md)
- [Kết quả verification](docs/verification.json)
- [PR Java/Spring](generated/pr/java-spring.md) và [AI review contract](generated/ai/java-spring-AI.json)

## Biên triển khai

Phiên bản này là nền tảng pilot có persistence và runner thực thi, chạy loopback hoặc sau TLS reverse proxy. Hub không tự merge PR hoặc deploy Prod. Release registry ghi nhận evidence từ hệ thống bên ngoài. Worker cần workspace/container riêng; file scope không thay thế sandbox hệ điều hành.

Model/provider, CI scanners, GitHub permissions và deployment approvals thuộc cấu hình dự án. SSO, signed CI provenance, multi-replica database, workspace provisioning và kiểm định production được theo dõi trong implementation status. AI assessment cần review độc lập trước khi chấp nhận.

Bản xem tương tác offline: [docs/hub-demo.html](docs/hub-demo.html) — tải file rồi mở trong trình duyệt. Demo chỉ đọc dữ liệu mô phỏng, không kết nối backend. Role runtime: [docs/role-runtime.md](docs/role-runtime.md). Coverage index: [.ai-sdlc/requirements-trace.json](.ai-sdlc/requirements-trace.json).

CI evidence: [docs/ci-evidence.json](docs/ci-evidence.json). Quality 3.11/3.12, PostgreSQL, browser, sandbox và packaged Hub đã đạt; live pilot/target production/direct URL giữ trạng thái BlockedExternal trong delivery ledger.
