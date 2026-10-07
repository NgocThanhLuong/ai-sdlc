# AI SDLC — tổng quan trực quan

Sơ đồ operating model v0.3 bổ sung role runtime, CI governance và production adapters. Bốn sơ đồ v0.2 giữ góc nhìn chi tiết của core. Đọc overview trước, sau đó theo luồng execution, component architecture và incident tracing. Các hình thể hiện quy trình và trách nhiệm; không phải screenshot giao diện Hub.

## Operating model v0.3

![AI member trong SDLC](diagrams/05-operating-model-v03.svg)

Đọc theo thứ tự BA → SA → Developer → QA/runner → review/release → operations/maintenance. Mỗi lần chuyển vai trò pin approved source; context và workflow gates do Hub quản lý. Xem [role-runtime.md](role-runtime.md) và [production.md](production.md) cho ranh giới triển khai.

## 1. Bức tranh tổng quan

![AI SDLC overview](diagrams/01-overview.svg)

Con người xác định nghiệp vụ, UI/UX, kiến trúc, test strategy và quyết định rủi ro. SA-AI chuẩn bị phương án/design/ADR; SA quyết định trade-offs. Hub giữ knowledge và trạng thái chính thức. Developer-AI sử dụng approved context, thực hiện scoped patch và verification. Review độc lập dẫn tới accepted handoff; CI/CD dự án thực thi phát hành. Incidents và debt trở thành công việc tiếp theo có owner và acceptance.

## 2. AI member tham gia và thực hiện công việc

![Developer-AI workflow](diagrams/02-developer-ai-flow.svg)

Readiness là reviewer attestation gắn với artifact set và baseline hash. Task phải có approved context, scope và exact Git commit. Workflow thực thi analysis, plan, implement, impact, unit, integration, build, security, AI assessment, production review, alignment, documentation và handoff. Independent acceptance là transition cuối. Unknowns, command failures hoặc stale context không được chuyển thành Pass bằng narrative.

Documentation step bàn giao notes và references; code/docs patch cần nằm trong implementation candidate trước verification. Thay files sau verification cần candidate mới và chạy lại checks. Worker không tự push, merge hoặc deploy.

## 3. Kiến trúc Hub và execution boundary

![Hub architecture](diagrams/03-hub-architecture.svg)

Hub API/domain/persistence chạy riêng với worker. Repository cung cấp versioned catalogs, processes, skills và tools. Worker gọi reviewed model adapter, thực thi commands trong workspace riêng và trả evidence. GitHub connector đưa observations vào Draft artifacts; không tự cấp quality approval. Khối nét đứt là external integration hoặc roadmap; không mô tả chúng là production capability đã nghiệm thu.

## 4. Tracing lỗi và maintenance

![Tracing and maintenance](diagrams/04-tracing-maintenance.svg)

Incident liên kết release, commit/digest, accepted task revision và versioned context. Evidence, review và optional model metadata nằm trong lịch sử task; PR/CI links có thể được đưa vào artifacts/evidence references. Refresh current task không làm mất release snapshot. RCA và learnings tạo bugfix/hotfix/maintenance task mới. Live telemetry ingestion, incident state machine và RCA automation còn thuộc roadmap.

## File và nguồn quy chuẩn

| Góc nhìn | Ảnh PNG | Nguồn SVG |
|---|---|---|
| Overview | [01-overview.png](diagrams/01-overview.png) | [01-overview.svg](diagrams/01-overview.svg) |
| Developer-AI | [02-developer-ai-flow.png](diagrams/02-developer-ai-flow.png) | [02-developer-ai-flow.svg](diagrams/02-developer-ai-flow.svg) |
| Hub architecture | [03-hub-architecture.png](diagrams/03-hub-architecture.png) | [03-hub-architecture.svg](diagrams/03-hub-architecture.svg) |
| Tracing/maintenance | [04-tracing-maintenance.png](diagrams/04-tracing-maintenance.png) | [04-tracing-maintenance.svg](diagrams/04-tracing-maintenance.svg) |

Nguồn: [architecture](architecture.md), [process policy](process-policy.md), [API contract](api.md), [runbook](runbook.md), [implementation status](implementation-status.md) và `.ai-sdlc/processes.json`.

## Hub đã chạy qua browser CI

![Hub desktop](screenshots/hub-overview-1280.png)

[Ảnh mobile 390px](screenshots/hub-overview-390.png) · [Bản tương tác offline](hub-demo.html) · [CI evidence](ci-evidence.json). Dữ liệu mô phỏng chỉ đọc; screenshots lấy từ actual Chromium session của CI.
