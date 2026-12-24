# THIẾT KẾ NHÁP — Zero trust cho ai-sdlc

Phiên bản 0.1 · Ngày 2026-12-23 · Trạng thái **Đã duyệt** (owner, 2026-12-23)

Owner: Trần Ngọc Lương. Áp dụng cho mọi tool Rust của ai-sdlc (hub, console, guard, vault, các tool dev), cho worker agent ([ai-sdlc-workers.md](ai-sdlc-workers.md)) và cho người dùng.

## Trạng thái cài đặt (2026-12-23, `rust/`)

| Phần | Trạng thái |
|---|---|
| Token ký HMAC-SHA256 (chủ thể, vai, task, phạm vi đường dẫn, hạn 15 phút) và `decide` mặc định từ chối | Có, ZT-01..04 có test (`aisdlc token issue\|check`) |
| Audit log chuỗi hash | Có, ZT-05 có test |
| Guard lệnh (`aisdlc guard tool`), git hook (`guard install-git-hooks`), `guard scan` | Có; trình cài đặt nối vào Claude Code và Grok Build ([tools.md](../tools.md) mục 4), chưa thử trong phiên thật |
| Kênh named pipe/Unix socket, kiểm user của tiến trình gọi, khóa Ed25519 của worker | Chưa; làm cùng hub (M6) |
| Khóa ký token nằm ở `~/.ai-sdlc/hub.key`, cùng tài khoản OS với agent | Giới hạn mục 7: agent có shell đọc được file này. Giảm bằng tài khoản OS riêng hoặc sandbox (M4) |
| ZT-05 phía console, ZT-06, ZT-07 (phần token) | Có, có test (M7). ZT-07 phần dừng worker làm cùng M9 |

## Tóm tắt

- Không tin theo vị trí: tiến trình trên cùng máy, `localhost` hay mạng nội bộ đều phải chứng minh danh tính ở **mỗi** lần gọi.
- Mỗi chủ thể (người, leader, worker, tool) có danh tính riêng và token ngắn hạn gắn với vai, task và phạm vi đường dẫn.
- Mọi quyết định cho phép hay từ chối nằm ở một điểm, policy engine trong hub, mặc định từ chối. Guard và console gọi cùng engine đó.
- Giả định đã bị xâm nhập: sandbox cho mọi lệnh, audit log chống sửa, nút dừng tất cả, secret chỉ cấp khi dùng.
- Việc nhạy cảm (duyệt, merge, xem secret, đổi policy) cần người xác nhận lại ngay lúc đó, không dùng lại phiên đăng nhập cũ.

## 1. Chủ thể và danh tính

| Chủ thể | Danh tính | Cấp bởi | Thời hạn |
|---|---|---|---|
| Người | Tài khoản OS cộng mã PIN hoặc passphrase của ai-sdlc; khi có thì Windows Hello hoặc khóa phần cứng | Người tự đăng ký lần đầu (`aisdlc identity init`) | Phiên console 8 giờ; việc nhạy cảm hỏi lại mỗi lần |
| Leader, worker | Cặp khóa Ed25519 sinh khi hub khởi worker; khóa riêng chỉ nằm trong bộ nhớ của tiến trình | Hub | Bằng vòng đời worker |
| Token gọi hub | Token ký bởi hub, chứa: chủ thể, vai, task, phạm vi đường dẫn, quyền, hạn | Hub | 15 phút, gia hạn qua heartbeat |
| Tool Rust (guard, runner, vault) | Kiểm tra chữ ký binary và đường dẫn cài trước khi hub nhận kết nối | Lúc cài | Mỗi lần khởi động |

## 2. Kênh kết nối

| Phạm vi | Kênh | Xác thực |
|---|---|---|
| Cùng máy | Named pipe (Windows) hoặc Unix socket, chỉ user hiện tại mở được | Kiểm tra user của tiến trình gọi, cộng token |
| Khác máy | HTTP qua TLS hai chiều (mTLS) | Chứng chỉ client do hub cấp, cộng token |
| Console web | `127.0.0.1`, cookie `HttpOnly` `SameSite=Strict`, chống CSRF bằng token theo form | Đăng nhập người; việc nhạy cảm hỏi lại |

Không có cổng nào mở ra ngoài khi chạy một máy.

## 3. Policy engine

- Một file policy (`.ai-sdlc/policy/`) sinh ra luật cho hub, guard, quyền của từng tool AI, git hook và CI ([lộ trình](../roadmap.md) mục 3).
- Mỗi lời gọi được kiểm: chủ thể, vai, task đang giữ, đường dẫn trong phạm vi, ngân sách còn, giờ chạy cho phép. Thiếu một điều kiện là từ chối.
- Luật mặc định: từ chối. Chỉ những gì policy liệt kê mới được làm.
- Mọi quyết định (cho phép hay từ chối, lý do) ghi vào audit log.

## 4. Quyền tối thiểu theo vai

| Vai | Được | Không bao giờ |
|---|---|---|
| Người | Duyệt spec, plan, MR; xem secret; đổi policy; dừng worker | — |
| Leader | Chia task, giao task cho worker, trả lời câu hỏi của worker, viết báo cáo theo giờ | Duyệt cổng, merge, đổi policy, xem secret, sửa code |
| Implementer | Sửa file trong phạm vi task; chạy lệnh qua runner trong sandbox | Sửa test đã khóa, sửa ngoài phạm vi, push nhánh chính |
| Test-writer | Ghi `paths.tests` của task | Sửa mã nguồn |
| Reviewer | Đọc diff và evidence; nộp báo cáo review | Ghi file |
| Integrator | Gộp nhánh task vào nhánh tính năng; push `feature/*` | Sửa logic, giải xung đột ngoài phạm vi |

## 5. Giả định đã bị xâm nhập

- **Sandbox:** mọi lệnh build và test chạy trong container, mặc định không có mạng ([lộ trình](../roadmap.md) mục 4).
- **Secret:** worker không đọc được giá trị; runner đưa giá trị vào tiến trình con khi dùng và che output ([ai-sdlc-secrets.md](ai-sdlc-secrets.md)).
- **Audit log:** chỉ thêm; mỗi dòng có hash của dòng trước. Console báo khi chuỗi hash bị đứt.
- **Nút dừng:** `aisdlc hub stop` và nút trên console thu hồi mọi token và dừng mọi worker trong vài giây.
- **Phát hiện bất thường:** hub cảnh báo và tạm dừng worker khi số lần bị từ chối, số lệnh hay chi phí vượt ngưỡng trong một giờ.

## 6. Chuỗi cung ứng

- Mọi binary Rust build lại được từ mã nguồn với `Cargo.lock` cố định; dependency được chép vào repo (`cargo vendor`) và review khi đổi.
- Binary phát hành kèm sha256 và chữ ký; lệnh cài kiểm tra chữ ký trước khi chạy.
- Danh sách crate được phép dùng nằm ở [lộ trình](../roadmap.md) mục 11 (quyết định RS1).

## 7. Giới hạn trung thực

- Agent chạy cùng tài khoản OS với người dùng nên về lý thuyết đọc được file của người đó. Sandbox và việc khóa riêng chỉ nằm trong bộ nhớ làm giảm rủi ro, không loại bỏ được. Muốn chặn hẳn thì chạy worker bằng tài khoản OS riêng hoặc trong máy ảo.
- Hook của tool AI là lớp phụ; ranh giới thật là sandbox, policy engine của hub và protected branch trên git server.

## 8. Kịch bản nghiệm thu

| # | Kịch bản | Kết quả đúng |
|---|---|---|
| ZT-01 | Một tiến trình khác trên cùng máy gọi hub không có token | Từ chối, ghi audit |
| ZT-02 | Worker dùng token của task A để sửa file của task B | Từ chối |
| ZT-03 | Token quá 15 phút không heartbeat | Hết hạn; worker phải xin lại |
| ZT-04 | Leader gọi công cụ duyệt cổng | Không có quyền; từ chối |
| ZT-05 | Sửa một dòng trong audit log | Console báo chuỗi hash đứt |
| ZT-06 | Người bấm duyệt MR trên console sau 8 giờ không hoạt động | Hỏi lại PIN hoặc Windows Hello |
| ZT-07 | `hub stop` | Mọi token bị thu hồi, mọi worker dừng trong 10 s |
