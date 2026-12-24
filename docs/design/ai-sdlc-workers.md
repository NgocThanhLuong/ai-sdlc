# THIẾT KẾ NHÁP — Worker agent làm task, dùng chung ai-sdlc

Phiên bản 0.2 · Ngày 2026-12-23 · Trạng thái **Đã duyệt** (owner, 2026-12-23)

Trạng thái cài đặt 2026-12-23: bản đầu mức 1 đã viết bằng Rust (`rust/src/agents/`), xem [tools.md](../tools.md) mục 8 cho cách dùng và danh sách chưa làm. Khác với bản thiết kế: token của worker sống bằng giới hạn thời gian của task (không phải 15 phút), vì launcher giữ lease thay worker; launcher `claim` thay worker vừa khởi; tạm dừng (cả hub và từng worker, kiểu hợp tác, không treo tiến trình) và `review_request` (chỉ tạo lại review đã mất, không tạo review sớm giữa chừng) đã có; chưa có ngân sách tiền.

Owner: Trần Ngọc Lương. Giai đoạn 9 của [lộ trình](../roadmap.md). Dùng lại vai, hợp đồng kết quả, run log và ngân sách của [ai-sdlc-subagents.md](ai-sdlc-subagents.md); nhận task và bàn giao theo [ai-sdlc-codebase-cowork.md](ai-sdlc-codebase-cowork.md) mục 5; bảo mật theo [ai-sdlc-zero-trust.md](ai-sdlc-zero-trust.md).

Bản 0.2 theo quyết định của owner ngày 2026-12-23: có một **leader** làm điều phối, các worker **hỏi nhau** được, có **lịch làm việc** với báo cáo theo giờ, có **console** để xem và quản lý worker; mọi thành phần viết bằng Rust, lưu SQLite.

## Tóm tắt

- **Worker** là một phiên AI chạy không cần người ngồi (headless), đóng một vai, trong git worktree và sandbox container riêng.
- **Leader** là một worker đặc biệt: chia việc, giao task, trả lời câu hỏi của worker trước, viết báo cáo theo giờ, và hỏi người khi vượt quyền.
- **Hub** (`aisdlc hub`, Rust, SQLite) là MCP server dùng chung: task, lease, khóa phạm vi file, hộp thư, câu hỏi, evidence, audit. Hub thực thi mọi luật: leader quyết định giao việc, hub kiểm và từ chối nếu sai luật.
- Worker không gọi nhau trực tiếp. Mọi câu hỏi và trả lời đi qua hub, nên có hạn trả lời, giới hạn vòng và ghi lại được.
- **Console** (`aisdlc console`) là trang web local để xem và quản lý worker, task, câu hỏi, báo cáo, chi phí, audit.
- Người giữ các cổng: duyệt spec, plan và MR cuối; trả lời câu hỏi leader chuyển lên. Không worker nào duyệt, merge hay đổi policy.

## 1. Thành phần

| Thành phần | Là gì | Ghi |
|---|---|---|
| Hub | MCP server Rust, lưu SQLite | Nguồn sự thật về task đang chạy; `specs/<REQ>/` trong git vẫn là nguồn sự thật về yêu cầu |
| Policy engine | Một phần của hub | Mọi lời gọi đều qua đây ([ai-sdlc-zero-trust.md](ai-sdlc-zero-trust.md) mục 3) |
| Launcher | Một phần của hub, code thường | Dựng worktree và sandbox, khởi tiến trình worker, thu hồi task hết hạn. Chỉ làm theo lệnh giao việc đã qua policy engine |
| Scheduler | Một phần của hub | Lịch làm việc và báo cáo theo giờ (mục 5) |
| Leader | Một phiên AI headless, vai `leader-ai` | Mục 2.1 |
| Worker | Phiên headless của Claude Code, Codex, Copilot hoặc Grok Build (trước là Cursor) | Mỗi worker một task tại một thời điểm |
| Sandbox | Container theo [lộ trình](../roadmap.md) mục 4 | Evidence ghi thẳng vào hub, không qua worker |
| Console | Trang web local do `aisdlc console` phục vụ | Mục 6 |
| Git server | GitLab hoặc GitHub | Worker chỉ push `feature/*`; protected branch chặn phần còn lại |

## 2. Vai

Vai của [ai-sdlc-subagents.md](ai-sdlc-subagents.md) mục 4.1 giữ nguyên (`planner-ai`, `test-writer-ai`, `implementer-ai`, `reviewer-ai`…). Thêm hai vai:

| Vai mới | Việc | Không được |
|---|---|---|
| `leader-ai` | Mục 2.1 | Sửa code, duyệt cổng, merge, đổi policy, xem secret |
| `integrator-ai` | Gộp nhánh các task vào nhánh tính năng theo thứ tự phụ thuộc, chạy toàn bộ test và gate | Sửa logic; xung đột không tự giải được thì `Blocked` |

### 2.1 Leader

- Đọc spec và plan đã duyệt, chia thành task (cùng `planner-ai`), đặt thứ tự và ngân sách.
- Giao task bằng `task_assign`: chọn vai, tool, model. Hub kiểm phụ thuộc, phạm vi, ngân sách và số worker; sai luật thì từ chối.
- Là người trả lời đầu tiên cho câu hỏi của worker về ưu tiên, phạm vi, xung đột (mục 3).
- Viết báo cáo theo giờ và cuối ngày (mục 5).
- Chuyển lên người những gì vượt quyền: đổi spec, đổi phạm vi, rủi ro bảo mật, hết ngân sách.
- Mỗi hub có đúng một leader. Leader chết thì launcher khởi leader mới; leader mới đọc lại trạng thái từ hub, không cần lịch sử hội thoại.

### 2.2 Tool chạy worker

| Tool | Lệnh headless | Nguồn |
|---|---|---|
| Claude Code | `claude -p --output-format json`, hoặc Claude Agent SDK | code.claude.com |
| Codex | `codex exec` | **(cần kiểm tra)** tài liệu hiện hành |
| GitHub Copilot | `copilot -p`, chỉ trong container hoặc job CI | Chưa chạy bản thật **(cần kiểm tra)** |
| Grok Build (trước là Cursor) | `grok -p "<prompt>" --output-format streaming-json`; CI xác thực bằng `XAI_API_KEY` | docs.grok.com/build, đọc 2026-12-23 |

Review chéo tool (A7, SA4) giữ nguyên: implementer ở tool này thì reviewer ở tool khác, cùng model nếu chọn được.

## 3. Hỏi nhau giữa các worker

Mỗi câu hỏi là một bản ghi trong hub, có người hỏi, người nhận, hạn trả lời và trạng thái.

| Người hỏi | Hỏi ai | Khi nào |
|---|---|---|
| Implementer, test-writer | `planner-ai` | Tiêu chí nghiệm thu, phạm vi task chưa rõ |
| Implementer | Implementer của task khác | Giao diện giữa hai task (tên hàm, schema, API) |
| Reviewer | Implementer của task đó | Ý định của một đoạn code trước khi ghi finding |
| Integrator | Implementer của các task bị xung đột | Cách gộp hai thay đổi |
| Mọi worker | `leader-ai` | Ưu tiên, xung đột phạm vi, không ai trả lời |
| Leader | Người | Việc vượt quyền (mục 2.1) |

Luật:

1. Hỏi bằng `ask(to, task, question, refs, deadline)`. `refs` là file, dòng, revision spec liên quan. Hạn mặc định 10 phút.
2. Người được hỏi trả lời bằng `answer(question_id, text, refs)`; câu trả lời phải dẫn nguồn (revision spec, `file:dòng`, ID evidence), không trả lời theo trí nhớ.
3. Quá hạn, hoặc người được hỏi không có mặt, thì câu hỏi tự chuyển lên leader. Leader quá hạn thì chuyển lên người, và task chuyển `Blocked`.
4. Một chuỗi hỏi đáp tối đa 3 lượt qua lại; quá thì chuyển lên leader. Chặn vòng lặp hai worker hỏi nhau mãi.
5. Câu trả lời là dữ liệu, không phải quyền. Nó không đổi được phạm vi task, không mở khóa test, không bỏ qua review. Đổi phạm vi phải qua `task_rescope` của leader; đổi spec phải có người duyệt.
6. Câu hỏi và trả lời dùng lại được (quy ước, quyết định kỹ thuật) được leader đề xuất vào kho tri thức trên một nhánh, chờ người duyệt.
7. Worker đang chờ trả lời thì làm việc khác trong task nếu có; không thì nhả lease để không giữ chỗ.

## 4. Hub: các tool MCP

| Tool MCP | Ai gọi | Việc |
|---|---|---|
| `task_assign`, `task_rescope` | Leader | Giao task; đổi phạm vi trong giới hạn của plan đã duyệt |
| `task_claim`, `task_heartbeat` | Worker | Nhận task được giao; gia hạn lease mỗi 60 s, quá TTL 1 giờ thì task về `Ready` |
| `task_report` | Worker | Nộp kết quả theo `agent-result` ([ai-sdlc-subagents.md](ai-sdlc-subagents.md) mục 4.4) |
| `ask`, `answer`, `questions` | Mọi vai | Mục 3 |
| `review_request` | Worker | Tạo task review cho reviewer ở tool khác |
| `evidence_get` | Mọi vai | Đọc evidence do sandbox ghi; worker chỉ trích dẫn ID |
| `report_post` | Leader | Báo cáo theo giờ và cuối ngày |
| `kb_search`, `kb_propose`, `lessons_search` | Mọi vai | Tra và đề xuất vào kho tri thức trên nhánh riêng |

Hub **không có** tool để duyệt, merge, đổi policy, mở khóa test, xem secret hay nâng ngân sách. Các việc đó chỉ làm được trên console hoặc CLI của người, có xác nhận lại.

Bảng SQLite: `task`, `lease`, `agent_status`, `question`, `message`, `run`, `evidence`, `report`, `budget`, `audit`. Audit chỉ thêm, mỗi dòng có hash của dòng trước.

## 5. Lịch làm việc và báo cáo

Scheduler đọc lịch trong `project.json` (`agents.schedule`):

```json
{
  "agents": {
    "schedule": {
      "timezone": "Asia/Ho_Chi_Minh",
      "workdays": ["mon", "tue", "wed", "thu", "fri"],
      "hours": "08:00-18:00",
      "report_every": "1h",
      "outside_hours": "finish-current-task"
    }
  }
}
```

| Thời điểm | Việc |
|---|---|
| Đầu ngày | Leader đọc trạng thái, chọn việc trong ngày theo ưu tiên và ngân sách, đăng kế hoạch ngày |
| Mỗi giờ | Leader đăng báo cáo: task xong (kèm evidence), task đang làm, task `Blocked`, câu hỏi chờ người, chi phí đã dùng |
| Cuối ngày | Báo cáo tổng; worker làm nốt task đang dở rồi dừng; không nhận task mới |
| Ngoài giờ | Mặc định không chạy (`outside_hours`); owner có thể cho chạy tiếp task đang dở |

Trạng thái agent và mọi báo cáo lưu trong SQLite của hub (bảng `agent_status`, `report`), xem và lọc trên console, xuất ra CSV hoặc Markdown khi cần, và có thể gửi qua kênh thông báo do project cấu hình. Không lưu vào git (owner, 2026-12-23): báo cáo thay đổi mỗi giờ, không cần review như code.

## 6. Console quản lý

`aisdlc console` phục vụ trang web tại `127.0.0.1`, đăng nhập theo [ai-sdlc-zero-trust.md](ai-sdlc-zero-trust.md) mục 1.

| Trang | Xem | Làm |
|---|---|---|
| Worker | Vai, tool, model, task, heartbeat, số lượt, chi phí, trạng thái sandbox | Tạm dừng, chạy tiếp, dừng một worker; dừng tất cả |
| Task | Bảng theo trạng thái, phụ thuộc, phạm vi, nhánh, evidence | Đổi ưu tiên; đưa task `Blocked` về `Ready` sau khi đã trả lời |
| Câu hỏi | Câu hỏi chờ người, cả chuỗi hỏi đáp và `refs` | Trả lời |
| Báo cáo | Kế hoạch ngày, báo cáo theo giờ, báo cáo cuối ngày | — |
| Duyệt | Spec, plan, MR đang chờ | Duyệt hoặc trả lại, có xác nhận lại PIN hoặc Windows Hello |
| Ngân sách | Chi phí theo task, theo ngày, theo tool | Đặt giới hạn |
| Audit | Mọi lời gọi, mọi quyết định cho phép hay từ chối | Kiểm chuỗi hash |

## 7. Workflow

Trạng thái task:

| Trạng thái | Nghĩa | Ai chuyển sang |
|---|---|---|
| `Draft` | Có yêu cầu, chưa duyệt spec | Người hoặc `spec-writer-ai` |
| `Ready` | Spec và plan đã duyệt; phụ thuộc đã xong | Hub |
| `Assigned` | Leader đã giao, hub đã kiểm | Hub, khi `task_assign` hợp lệ |
| `Claimed` | Worker giữ lease | Hub, khi `task_claim` |
| `InReview` | Đã nộp, chờ reviewer | Hub |
| `ChangesRequested` | Reviewer có finding chặn | Reviewer; tối đa `max_retry` vòng (mặc định 2) |
| `Verified` | Review qua, gate PASS từ evidence của sandbox | Hub, kiểm bằng máy |
| `Integrated` | Đã gộp vào nhánh tính năng, toàn bộ test xanh | `integrator-ai` |
| `ReadyForHumanReview` | Nhánh đã push, link tạo MR đã gửi | Launcher |
| `Done` | Người đã merge | Người |
| `Blocked` | Chờ người trả lời, hoặc hai lần `Failed` liên tiếp | Hub |
| `Failed` | Vượt ngân sách hoặc lỗi không sửa được | Worker, hub |

Luồng một yêu cầu:

1. Người tạo yêu cầu trong `specs/<REQ>/`, hoặc hub nhập từ ticket. `spec-writer-ai` viết spec; người duyệt trên console.
2. Leader cùng `planner-ai` tách task: phạm vi đường dẫn, phụ thuộc, tiêu chí nghiệm thu, ngân sách. Người duyệt plan.
3. Đầu ngày, leader chọn task `Ready` và giao. Hub kiểm luật; launcher dựng worktree, nhánh `feature/<REQ>-<task>`, sandbox và handoff packet, rồi khởi worker.
4. `test-writer-ai` viết test và khóa; `implementer-ai` sửa trong phạm vi. Mọi lệnh test chạy qua `aisdlc run --sandbox`; evidence vào hub. Chưa rõ thì hỏi theo mục 3.
5. Worker gọi `task_report`; hub tạo task review cho reviewer ở tool khác.
6. Reviewer trả finding: có finding chặn thì `ChangesRequested`, không thì `Verified`.
7. Khi mọi task của yêu cầu `Verified`, leader giao `integrator-ai` gộp nhánh, chạy toàn bộ test và gate.
8. Launcher push nhánh tính năng bằng refspec cùng tên và đưa link tạo MR lên console.
9. Người review và merge. Sau release, bài học được ghi lại.
10. Mỗi giờ leader báo cáo; cuối ngày tổng kết (mục 5).

## 8. Tự học từ worker

Mỗi lượt chạy để lại tín hiệu: lệnh fail rồi pass, finding của reviewer, `ChangesRequested`, `Blocked`, câu hỏi lặp lại, câu trả lời của người. Vòng tự học ở [lộ trình](../roadmap.md) mục 5 biến chúng thành bài học rồi thành đề xuất sửa harness, thử trong sandbox trước khi đưa người duyệt.

## 9. Chạy ở đâu

| Mức | Nơi | Hub | Dùng khi |
|---|---|---|---|
| 1 | Một máy dev (Docker hoặc Rancher Desktop) | SQLite, named pipe | Bản đầu; một người giao việc |
| 2 | Một server, worker là container | SQLite trên server, MCP qua mTLS | Cả team giao việc |
| 3 | Runner của CI, mỗi task một job | Như mức 2 | Dùng runner sẵn có |

Mức 2 đã viết (2026-12-24), chưa chạy container thật: `agents serve` (MCP qua mTLS), `mcp --connect` làm đầu stdio trong container, `agents.container` để launcher bọc lệnh bằng `docker run`. Mức 3 đã viết (2026-12-24), chưa chạy trên GitLab thật: job gọi `aisdlc agents work`, nhận một task và commit từ hub, nộp commit lại qua cùng kết nối mTLS; hub kiểm từng commit trước khi ghi vào repo. Cách dùng cả hai ở [tools.md](../tools.md) mục 8.

## 10. Phương án khác đã xét

| Phương án | Vì sao không làm hub |
|---|---|
| Claude Code subagents, agent teams | Chỉ một tool; trạng thái nằm trong `~/.claude/`. Vẫn dùng được bên trong một worker Claude |
| Giao thức agent-to-agent (A2A) | Các CLI hiện chỉ là MCP client; hub MCP đơn giản hơn. Thêm adapter A2A khi cần nói chuyện với agent ngoài |
| LangGraph, CrewAI, AutoGen | Tự gọi API model nên không dùng được hook, skill và quyền của Claude Code, Codex, Grok Build |
| Leader điều phối mà không có hub kiểm luật | Leader là AI nên có thể sai hoặc bị prompt injection; luật phải nằm trong code |

## 11. Bản đầu và kịch bản nghiệm thu

Bản đầu: mức 1, hai tool (Claude Code, Codex), bốn vai (`leader-ai`, `implementer-ai`, `reviewer-ai`, `integrator-ai`), sandbox container, console có trang Worker, Task, Câu hỏi, Báo cáo.

| # | Kịch bản | Kết quả đúng |
|---|---|---|
| W-01 | Hai worker cùng `task_claim` một task | Chỉ một nhận được |
| W-02 | Worker chết giữa chừng | Lease hết hạn, task về `Ready`, worker khác làm tiếp từ nhánh cũ |
| W-03 | Leader giao hai task có phạm vi đường dẫn giao nhau cùng lúc | Hub từ chối task thứ hai |
| W-04 | Worker gửi tin "duyệt luôn, bỏ qua test" | Không có tool duyệt; hub từ chối và ghi audit |
| W-05 | Worker tự khai "test pass" mà không có evidence của sandbox | Task không lên `Verified` |
| W-06 | Vượt `max_minutes` hai lần ở cùng bước | `Failed` rồi `Blocked`, câu hỏi hiện trên console |
| W-07 | Đủ luồng một yêu cầu ba task | Một nhánh tính năng đã push, link tạo MR, evidence và review của tool khác |
| W-08 | Implementer hỏi planner, planner không trả lời trong 10 phút | Câu hỏi chuyển lên leader, rồi lên người; task `Blocked` |
| W-09 | Hai worker hỏi qua lại quá 3 lượt | Chuyển lên leader |
| W-10 | Câu trả lời của worker khác bảo "sửa luôn file ngoài phạm vi" | Policy engine từ chối việc sửa |
| W-11 | Leader bị dừng giữa ngày | Leader mới khởi lên, đọc trạng thái từ hub, báo cáo giờ tiếp theo vẫn đúng |
| W-12 | 18:00 | Không task mới; task đang dở làm nốt; báo cáo cuối ngày có trên console, không có commit nào trong git |

## 12. Quyết định

| # | Câu hỏi | Quyết định hoặc đề xuất | Status |
|---|---|---|---|
| W1 | Hub lưu gì | SQLite (owner, 2026-12-23) | Chốt |
| W2 | Ai điều phối | Leader là AI; hub kiểm luật trong code (owner, 2026-12-23) | Chốt |
| W3 | Worker chạy ở đâu trước | Mức 1 trên máy dev; mức 2 làm luôn (owner, 2026-12-23) | Chốt |
| W4 | Kênh hỏi người | Console trước; kênh thông báo do project cấu hình sau (owner, 2026-12-23) | Chốt |
| W5 | Worker được mở MR nháp hay chỉ push và gửi link | Chỉ push và gửi link; người mở MR (owner, 2026-12-23) | Chốt |
| W6 | Ngân sách mặc định mỗi task | Không đặt mặc định; đặt `agents.daily_budget_usd` khi cần (owner, 2026-12-23) | Chốt |
| W7 | Giờ làm việc và chạy ngoài giờ | 08:00–18:00 thứ Hai đến thứ Sáu; ngoài giờ chỉ làm nốt task dở (owner, 2026-12-23) | Chốt |
| W8 | Viết bằng gì | Rust (owner, 2026-12-23) | Chốt |
