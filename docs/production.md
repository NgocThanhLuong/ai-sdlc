# Triển khai và nghiệm thu môi trường vận hành

Phiên bản 0.3 cung cấp các adapter và cấu hình triển khai. Trạng thái triển khai được xác định bằng bằng chứng tại môi trường đích; test fixtures không thay thế nghiệm thu IdP, model, GitHub integration hoặc production.

## Thành phần và ranh giới tin cậy

Hub giữ canonical context, quyền, state machine và audit. AI adapter chỉ nhận context đã chọn và các file được phép; không nhận Hub token hoặc runner token. Controller là thành phần tin cậy, chịu trách nhiệm worktree, model egress và chạy runner. Container verification là thành phần không tin cậy: non-root, network none, filesystem read-only ngoài workspace, giới hạn CPU/memory/pids và không mount socket/secret.

Controller có quyền Docker phải chạy trên host riêng hoặc cơ chế job provisioning được platform team quản lý. NetworkPolicy cho worker không thay thế việc cô lập từng command. Kubernetes manifests cung cấp Hub và network policy; worker cần local repository, runner image và trusted controller được cấp phát ở môi trường đích. Không cấp Docker socket cho model hoặc container test.

## Cấu hình bắt buộc

| Nhóm | Cấu hình | Điều kiện |
|---|---|---|
| Identity | `AI_SDLC_REQUIRE_IDENTITY=true`, `AI_SDLC_IDENTITY_CONFIG`, `AI_SDLC_IDP_CLIENT_SECRET_FILE` | Introspection HTTPS; issuer, audience, expiry và subject grant khớp chính xác |
| Database | `AI_SDLC_DATABASE_URL_FILE` | PostgreSQL cho nhiều replica; TLS và tài khoản hạn chế theo policy hạ tầng |
| Audit/evidence | `AI_SDLC_AUDIT_KEY_FILE`, `AI_SDLC_EVIDENCE_KEY_FILE` | Hai secret riêng, tối thiểu 32 ký tự; lưu anchor bên ngoài Hub |
| CI integration | `AI_SDLC_INTEGRATION_POLICY`, `AI_SDLC_GITHUB_TOKEN_FILE` | Repository, required check name/App ID, signature và freshness được review |
| Ingress | TLS certificate/key, OAuth2 Proxy config secret | Chỉ proxy được truy cập Hub; secure/HttpOnly cookies; PKCE; không ghi access token |
| Model | Fixed HTTPS endpoint, model, API key, data-egress approval | Endpoint/adapter nằm ngoài phạm vi patch; quota project có sẵn |
| Runner | `require_sandbox=true`, `runner_image` | Image digest bất biến, dependency đã có sẵn; không fallback chạy host |

Secret loader ưu tiên `NAME_FILE` thay cho `NAME`; từ chối symlink và file quá lớn. Không đưa secret vào repository, artifact browser, model payload hoặc log. Example config có placeholder, không phải cấu hình đã nghiệm thu. Required App ID bằng 0 và image digest toàn 0 phải được thay trước triển khai.

Production từ chối local bearer token, thiếu identity hoặc thiếu signing keys/policy khi khởi động. Khi acceptance không có CI policy thực thi của project, Hub chặn. Grant do administrator cấu hình, không lấy quyền trực tiếp từ nội dung tài liệu hoặc claims tùy ý. BFF dùng access token từ OAuth2 Proxy; Hub vẫn introspect token, không tin header như quyền độc lập.

Rate limit là giới hạn từng process, gồm dung lượng key hữu hạn. Khi chạy nhiều replica cần ingress rate limit dùng chung. Hub dùng HTTP nội bộ; TLS kết thúc tại ingress. Health check xác nhận process/database startup; không xác nhận provider/IdP/CI đang khỏe.

## Build và rollout

1. Chạy quality, PostgreSQL, browser và sandbox CI tại exact candidate commit. Lưu CI run ID, checks, screenshots, dependency versions, image digest và approval.
2. Build `Dockerfile`, quét dependency/image theo tool được tổ chức duyệt; xuất SBOM tại build pipeline. Pin image digest đầu ra. Dependency ranges trong `requirements-production.txt` cần lock theo build đã review; không coi chúng là immutable supply chain.
3. Provision PostgreSQL, IdP application, secrets, TLS/domain, integration policy và reviewer grants. Không tự tạo credential hoặc production approval.
4. Render `deploy/compose.production.yaml` hoặc `deploy/kubernetes.yaml`. Review service account, network ingress/egress, securityContext, quotas, volume ownership và TLS database.
5. Backup và lưu external audit anchor trước thay đổi. Deploy STAGING trước; chạy smoke, authentication/authorization negative tests, secret redaction, concurrent claims, backup/restore và rollback rehearsal.
6. Promote cùng artifact/image digest lên PROD theo independent release approval; không rebuild khác commit giữa môi trường. Ghi environment, reviewer, verification refs, rollback target và kết quả post-release.

Compose demo chỉ bind loopback và dữ liệu tạm. Codespaces `.devcontainer` chạy demo tại port 8080; forwarded URL được môi trường Codespaces cấp khi workspace thực sự chạy. `docs/hub-demo.html` là bản xem offline, không phải deployed backend.

## Migration, backup và rollback

`hub/migrations/{sqlite,postgres}` gồm SQL forward migrations và checksum. Hub áp dụng trong transaction khi khởi động; PostgreSQL serialize migration/writers bằng advisory lock. Không sửa migration đã áp dụng. Database có version không nằm trong code hiện tại bị từ chối; rollback image chỉ được phép nếu migration tương thích.

SQLite dành cho một instance pilot; PostgreSQL adapter đã có transactional semantics, nhưng advisory lock toàn store giới hạn write throughput. Cần capacity/load acceptance trước production traffic lớn.

```bash
python -m hub.backup export --database .hub/hub.sqlite3 --file /backup/hub.enc
python -m hub.backup restore --database /restore/empty.sqlite3 --file /backup/hub.enc
```

Cấp `AI_SDLC_BACKUP_KEY_FILE` chứa base64 của 32 random bytes; key phải nằm ngoài backup. PostgreSQL dùng `AI_SDLC_DATABASE_URL_FILE`. Export dùng AES-GCM và mode 0600, không overwrite. Restore chỉ vào store rỗng, kiểm tra authenticated encryption và audit anchor; dùng cùng code/migration và signing-key history. Metadata export giới hạn 64 MiB; database lớn dùng native backup/PITR được review. Evidence blobs, runner logs, external anchor và key history cần retention/backup riêng.

Audit chain phát hiện sửa/xóa nội dung; external anchor phát hiện truncation hoặc rewrite toàn bộ chain. HMAC không phải bằng chứng chống chối bỏ giữa các bên cùng giữ key. Legacy events được checkpoint tại thời điểm upgrade, không được mô tả như chữ ký đã tồn tại trước đó. Key rotation cần export/checkpoint và quy trình dual-key verification trước khi đổi; chưa có tự động key rotation hay Sigstore verifier trong Hub.

Rollback: dừng promotion; xác định exact last-good image và compatible schema; restore backup vào store riêng nếu cần; verify integrity; chuyển traffic sau smoke và reviewer approval. Không sửa lịch sử ADR, changeset hoặc audit để làm rollback trông như chưa từng xảy ra.

## Nghiệm thu live pilot

Chọn một business task nhỏ có owner, repository, acceptance criteria và approved context. BA-AI tạo Draft requirements; reviewer phê duyệt; SA-AI tạo solution/ADR/risk và reviewer phê duyệt; Developer-AI implement trên approved source; trusted runner ghi tests/security/build; reviewer kiểm tra 12 production gates và alignment; QA-AI chạy verification trên candidate commit; release role promote theo môi trường.

Lưu model endpoint/model/usage/latency, data-egress approval, exact context, scoped diff, actual test counts, trusted App checks, Draft PR URL, independent reviewers, release digest, telemetry/incident trace và maintenance follow-up. Không chấp nhận zero tests, thiếu source version, Draft chưa approve, signature không hợp lệ, stale context hoặc unresolved critical findings.

| Mục chờ môi trường | Dữ liệu cần có | Bằng chứng hoàn tất |
|---|---|---|
| D17 | Provider/model key, business project, runners, reviewer | Một task thật Accepted với CI/test evidence; không dùng synthetic fixture |
| D18 | IdP/vault/TLS, repository enforcement, deployment target | Kiểm chứng deny paths, environment protection, restore/rollback và security acceptance |
| D19 | Host/domain hoặc Codespaces đang chạy | URL truy cập được; browser acceptance với backend thật |

Repository protection hiện chưa được xác nhận khả dụng với quyền/gói repository hiện tại. PR review và Hub gate không tự thay thế server-side branch/environment protection. Không thay đổi visibility để bỏ qua giới hạn này.
