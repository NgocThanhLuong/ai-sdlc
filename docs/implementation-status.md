# Trạng thái triển khai và nghiệm thu

Phiên bản 0.3 · Xem [delivery-plan.md](delivery-plan.md) cho toàn bộ 20 task và [verification.json](verification.json) cho kết quả kiểm tra có source hashes.

## Năng lực đã triển khai

- Central Hub, approved/versioned context và human/AI projections dùng chung canonical source; sáu stack PR profiles và 12 production gates.
- Developer-AI ordered execution, scoped patch/Git commit, actual command counts, durable leases/reservations, independent production review và alignment.
- BA-AI/SA-AI/QA-AI role contracts, worker, Draft artifact outputs, QA automation scope và independent handoff acceptance.
- Exact/scoped retrieval với citations và approved concept aliases; domain cases và static architecture probes.
- GitHub paginated observations/webhook inbox, server-fetched trusted CI checks và reviewer-authorized Draft PR operations với uncertain-outcome recovery.
- Claim-bound atomic model quota, immutable detached workspaces, fair worker pool và fresh container verification.
- Production identity introspection adapter, mounted secrets, process rate limits, TLS/OIDC proxy deployment package.
- SQLite/PostgreSQL stores, immutable checksum migrations, encrypted empty-target restore, signed evidence và externally anchored audit verification.
- Release/environment trace, redacted telemetry metadata, incident hypotheses/RCA/verified remediation và scheduled drift/debt follow-up.
- Hub console có role runs, search, CI/provenance/budget governance; read-only running demo và offline snapshot.

## Phạm vi kiểm chứng

Tests dùng temporary repositories và synthetic records. Developer/role integration tests thực sự chạy HTTP, Git, subprocess và command verification; model responses là local mock adapter. Identity/GitHub write tests kiểm tra protocol/state guards với mocked remote services. GitHub CI đã chạy thành công real PostgreSQL (25 tests), Chromium desktop/mobile/offline, Docker sandbox và packaged Hub non-root/read-only. Quality suite chạy 86 tests trên Python 3.11 và 3.12, skip 25 PostgreSQL tests tại job không có database; không cộng đôi tests giữa matrix. Bằng chứng tại `docs/ci-evidence.json`. Không suy diễn các kết quả này thành live business/model hoặc target deployment acceptance.

## Điều kiện còn phụ thuộc môi trường

D17 là live pilot nghiệp vụ; D18 là production enforcement/security/restore acceptance; D19 là URL backend đang chạy và truy cập được. Chưa có provider credential/data-egress approval, IdP/vault/domain/host target hoặc reviewer acceptance tương ứng. Các mục có code nhưng cần deployment acceptance vẫn giữ dependency trong ledger.

## Giới hạn thiết kế hiện tại

Search dùng lexical ranking và approved terminology expansion, chưa dùng embedding similarity. Architecture probe kiểm tra static imports, không chứng minh dynamic/runtime boundaries. Telemetry là metadata API, chưa có OTLP collector. HMAC/audit anchor không thay thế Sigstore/independent attestation. Worker không remote push, PR adapter không merge/deploy; branch publishing và rollout thuộc project CI đã authorize. PostgreSQL serialize writers bằng advisory lock, chưa có high-throughput/load acceptance. Quota charge conservative tokens, không thay thế billing cap. Deployment package cần pin/lock dependencies và SBOM từ pipeline trước promotion.

Human reviewer vẫn chịu trách nhiệm business semantics, kiến trúc, chất lượng UX và residual risk. AI xử lý technical debt theo approved scope/evidence, không tự đóng debt hoặc đảm bảo backlog bằng 0.
