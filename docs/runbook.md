# Hướng dẫn triển khai và vận hành

## Demo chỉ đọc

Chạy `python3 -m hub.demo --port 8080` và mở `http://127.0.0.1:8080` trên cùng máy. Không cần token hoặc model key. Console dùng API thật và database tạm được seed bằng dữ liệu mô phỏng; context, member readiness và commit mẫu đều được đánh dấu demo. Không có test Pass, accepted task hoặc release giả.

Mọi POST, bao gồm GitHub webhook, bị từ chối tại HTTP gateway. Dữ liệu mất khi tắt tiến trình; không trỏ demo vào database vận hành. `--host` mặc định là loopback. Chế độ này dành cho xem giao diện và luồng dữ liệu, chưa thay thế visual/responsive/accessibility acceptance hoặc kiểm chứng live model.

## Khởi động Hub

Yêu cầu Python 3.11+, Git và trình duyệt. Hub không cần model key để quản lý dự án và quy trình.

```bash
export AI_SDLC_ADMIN_TOKEN="$(python3 -c 'import secrets; print(secrets.token_urlsafe(32))')"
python3 -m hub.server --database .hub/hub.sqlite3 --port 8080
```

Mở `http://127.0.0.1:8080`, chọn Kết nối và nhập admin token từ secret store của phiên chạy. Không lưu token trong code hoặc docs. Token trong giao diện chỉ giữ trong bộ nhớ tab. Khởi động lại dịch vụ cần cùng admin token và database để giữ quyền quản trị.

## Tiếp nhận dự án và thành viên

1. Tạo project, repository URL, stack profile và danh sách môi trường qua API hoặc console.
2. Tạo requirement, design, ADR, contract, runbook và memory. Nội dung phải thể hiện business rules, acceptance và các unknowns.
3. Cấp identity Reviewer độc lập tại Thành viên. Reviewer kiểm tra và phê duyệt context. Các approvals được lưu bằng identity xác thực.
4. Tạo Developer-AI hoặc Developer. Thực hiện capability evaluation trong workspace riêng, lưu report và để Reviewer xác nhận onboarding với cùng artifact set mà task sẽ sử dụng.
5. Cấp token riêng cho agent, runner, reviewer, release và integrator. Token runner chỉ dành cho trusted runner process; không giao token runner cho model adapter.
6. Tạo task với context được duyệt và Git baseline commit đầy đủ. IDs phải duy nhất toàn Hub; dùng prefix của project để tránh trùng giữa các team.

Onboarding trong MVP là owner attestation có evidence. Hub không tự kiểm chứng nội dung capability report; worker sẽ kiểm tra workspace, commit, scope và commands khi thực thi. Context/process/catalog/skills/tools thay đổi làm readiness hoặc task cần đánh giá lại.

## Thực thi công việc

Cấu hình runner ở một file được review và nằm ngoài phạm vi patch của agent. Ví dụ Python và Java/Spring nằm tại `config/`. Điều chỉnh commands, test report format, paths, timeouts và model adapter theo project. Không sử dụng profile Maven giả định nếu project chưa định nghĩa.

```bash
export AI_SDLC_AGENT_TOKEN="<project-agent-token>"
export AI_SDLC_RUNNER_TOKEN="<project-runner-token>"
python3 -m hub.worker --hub http://127.0.0.1:8080 \
  --task PAY-BUG-204 --workspace /path/to/isolated-worktree \
  --config /path/to/reviewed-worker.json
```

Worker gọi model adapter qua JSON stdin, áp dụng patch trong paths được phép, tạo local Git commit, bind commit vào task, chạy unit/integration/build/security, tạo assessment theo common và stack criteria, rồi dừng tại production review. Worker không push, merge hoặc deploy code.

Reviewer xem AI assessment cùng CI evidence và xác nhận đủ 12 gates. Chạy lại worker sau review để hoàn thành alignment, documentation và handoff. Reviewer độc lập chấp nhận bàn giao cuối. Docs cần chỉnh sửa phải được đưa vào implementation patch; thay code/docs sau verification cần commit mới và refresh task để chạy lại checks.

Worker có thể nhận công việc theo project và kiểm tra lịch maintenance:

```bash
python3 -m hub.worker --project PAYMENTS --workspace /path/to/isolated-worktree \
  --config /path/to/reviewed-worker.json --poll-interval 15
```

Pilot sử dụng một workspace cho một worker. Queue mode chỉ thực hiện task Ready hoặc task sau review phù hợp; context khác readiness, workspace khác commit hoặc process thiếu tool sẽ dừng. Multi-workspace provisioning và horizontal worker pools thuộc giai đoạn mở rộng.

## Model adapter

`hub/adapters/chat.py` hỗ trợ endpoint Chat Completions tương thích, dùng `MODEL_ENDPOINT`, `MODEL_NAME` và `MODEL_API_KEY`. `MODEL_ENDPOINT` là URL đầy đủ, HTTPS; `MODEL_NAME` do operator chọn. Adapter chỉ gửi tracked text files trong paths được phép, giới hạn kích thước và báo files bị bỏ qua. Phê duyệt data egress trước khi đặt `data_egress_approved: true` trong config. Credentials Hub không được kế thừa vào child process. Provider credentials chỉ được forward cho model adapter bằng `adapter_env_names` được review.

Đường dẫn adapter trong `config/worker.chat.example.json` cần trỏ đến bản cài đặt Hub thực tế. Có thể thay adapter bằng IDE/CLI agent theo cùng protocol. Chất lượng model cần đánh giá trên task nghiệp vụ thật; kiểm thử protocol bằng fixture không chứng minh năng lực model.

## Recovery

- Lease giữ quyền thực hiện task trong 20 phút; worker gia hạn trước mỗi bước.
- Command có durable reservation. Khi worker gián đoạn và chưa có kết quả, không tự chạy lại command.
- Reviewer xác nhận runner/container đã dừng, kiểm tra side effects và dùng Phục hồi runner. Sau đó Refresh task với đúng commit/context để chạy lại từ đầu.
- Blocked do thiếu nghiệp vụ cần owner trả lời hoặc context revision mới. Queue mode không tự retry task Blocked.
- Database lưu mọi record revision. Release giữ accepted task revision để bảo toàn context/evidence cũ khi task được refresh.

## GitHub synchronization

Cấu hình repository URL đúng project. Cấp integrator token có scope project và GitHub token chỉ có read permission cần thiết.

```bash
export AI_SDLC_INTEGRATOR_TOKEN="<project-integrator-token>"
export GITHUB_TOKEN="<repository-read-token>"
python3 -m hub.connectors.github --project PAYMENTS --commit <full-commit-sha>
```

Sync ban đầu giới hạn 100 issues/PRs và 100 check runs tại commit được chọn. Nội dung import là Draft observations, không tự phê duyệt requirement hoặc chuyển quality gate thành Pass. Repeated import dùng content hash để tránh tạo revision trùng.

Webhook receiver là `/api/webhooks/github`. Operator cấu hình secret `AI_SDLC_GITHUB_WEBHOOK_SECRET`, TLS ingress và GitHub webhook cho issues/pull_request/check_run/workflow_run. Hub kiểm tra HMAC SHA-256 trên raw body và delivery ID, lưu inbox bền vững. Integrator chạy `--consume-webhooks` để đưa inbox vào Draft artifacts. Endpoint chỉ chấp nhận repository mapping duy nhất.

## Release và maintenance

Release Owner đăng ký release từ Accepted task, immutable artifact digest, config/migration refs, recovery plan và deployment evidence. Promotion theo thứ tự môi trường; luôn giữ cùng digest và lưu previous-environment evidence. Registry không trực tiếp triển khai hệ thống.

Maintenance schedules được lưu trong database. Worker queue hoặc trusted runner gọi `/api/maintenance/tick`; mỗi lịch chỉ tạo một task đang mở. Sau khi maintenance task được accepted, schedule baseline chuyển sang accepted commit cho lượt tiếp theo. Debt closure cần remediation task được accepted, evidence và Reviewer. AI không tự đóng debt chỉ bằng ghi chú.

## Triển khai pilot và mở rộng

Bind loopback mặc định. Đưa dịch vụ sau TLS reverse proxy khi phục vụ team; giới hạn ingress, bảo vệ secret store và workspace. Chạy runner trong container/worktree riêng với identity Git và quyền tối thiểu. Repository code có thể thực thi trong tests; file scope không phải sandbox hệ điều hành.

Sao lưu SQLite bằng SQLite backup API; không sao chép file database đang ghi mà bỏ qua WAL. Audit retention và redaction cần policy tổ chức. Evidence logs dùng directory riêng và quyền file hạn chế; review dữ liệu đầu ra trước khi đưa vào hệ thống chia sẻ.

Production rollout cần SSO/OIDC, database migration strategy, PostgreSQL khi cần nhiều replica, vault/KMS, signed CI provenance, worker/container provisioning, rate limits, retention và load/security testing. Required checks và branch/deployment protection cần cấu hình tại GitHub theo khả năng tài khoản. Không đổi visibility để mở tính năng quản trị.

## Gói vận hành 0.3 và kiểm chứng

Chạy demo đóng gói bằng `docker compose -f deploy/compose.demo.yaml up --build`; mở port 8080 trên cùng máy. Production sử dụng [production.md](production.md), immutable images, PostgreSQL, identity/policy và mounted secrets. Worker roles/pool dùng [role-runtime.md](role-runtime.md).

GitHub CI đã thực thi packaged Hub non-root/read-only, real PostgreSQL, fresh Docker sandbox và Chromium desktop/mobile. Xem [ci-evidence.json](ci-evidence.json); screenshots là synthetic demo, không chứa credentials hay nghiệp vụ thật. Do artifact storage quota hiện hết, kết quả/ảnh được lưu trong CI logs; upload artifact là optional.

Bản tương tác [hub-demo.html](hub-demo.html) mở offline sau khi tải; không chạy mutation/backend. Direct deployed URL và production acceptance vẫn cần môi trường đích.
