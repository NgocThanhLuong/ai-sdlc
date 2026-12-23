# AI SDLC: codebase lớn, memory và làm việc chung

> **Trạng thái:** Draft
> **Tài liệu cha:** [ai-sdlc-portable.md](ai-sdlc-portable.md)
> **Liên quan:** [ai-sdlc-optimize.md](ai-sdlc-optimize.md), [ai-sdlc-subagents.md](ai-sdlc-subagents.md), [ai-sdlc-feedback.md](ai-sdlc-feedback.md)

## 1. Mục tiêu

| Mục tiêu | Ý nghĩa |
|---|---|
| Codebase lớn | Agent tìm đúng chỗ cần sửa mà không đọc cả repo; biết thay đổi ảnh hưởng tới đâu |
| Memory | Kiến thức về project không mất giữa các phiên, các tool và các người; nhưng không thành nguồn chỉ dẫn không ai kiểm soát |
| Làm việc chung | Nhiều người và nhiều agent làm song song không giẫm chân nhau; bàn giao giữa tool, giữa người được mà không cần đọc lại lịch sử chat |

## 2. Nguyên tắc

| # | Nguyên tắc |
|---|---|
| C1 | Làm phần có sẵn, tất định trong ai-sdlc trước; công cụ ngoài là tùy chọn, theo đúng luật O3 của [ai-sdlc-optimize.md](ai-sdlc-optimize.md) |
| C2 | Chỉ mục (code graph, symbol index) là **dữ liệu dẫn xuất**: dựng lại được từ code, không commit, không phải evidence |
| C3 | **Memory là dữ liệu, không phải chỉ dẫn.** Thứ tự ưu tiên khi mâu thuẫn: policy (AGENTS.md, catalog, `project.json`) > spec và ADR đã duyệt > code tại HEAD > memory của project > memory cá nhân |
| C4 | Memory dùng chung chỉ vào repo **qua PR có người duyệt**. Agent đề xuất, người chốt |
| C5 | Không ghi credential vào memory, chỉ mục, bàn giao; tất cả đều được quét theo mục 8 của [ai-sdlc-secrets.md](ai-sdlc-secrets.md) |
| C6 | Trạng thái làm việc chung nằm trong git và PR, không nằm trong lịch sử chat hay thư mục riêng của một tool |
| C7 | Không để trình cài của công cụ ngoài tự ghi cấu hình toàn cục của agent (`~/.claude.json`, `~/.cursor/`, `~/.codex/`). Cài ở phạm vi project, hoặc in hướng dẫn cho người tự làm |

## 3. Codebase lớn

### 3.1 Map luôn bật, code graph khi repo lớn

- **Repo map luôn được sinh** cho mọi repo (CQ1), kể cả repo nhỏ.
- Bước khảo sát của `init` (mục 5.2 của [ai-sdlc-install.md](ai-sdlc-install.md)) đo số file mã nguồn và số component. Vượt ngưỡng `scale.large_repo` (mục 7: 2.000 file hoặc 3 component) thì bước tối ưu **đề xuất thêm code graph** mức symbol.

### 3.2 Repo map có sẵn: `ai-sdlc map`

Bản đồ ở mức module, sinh tất định, chạy được với Python stdlib:

| Nội dung | Lấy từ |
|---|---|
| Component, module, ngôn ngữ, lệnh build/test | `project.json`, file build (`pom.xml`, `package.json` workspaces, `go.mod`, `*.csproj`, `Cargo.toml`) |
| Phụ thuộc giữa module | Khai báo trong file build |
| Điểm vào (main, controller, route, handler) | Mẫu theo profile của stack |
| Vị trí test của từng module | Cấu trúc thư mục và cấu hình test |
| Người sở hữu | CODEOWNERS |
| Điểm nóng: file đổi nhiều, đổi cùng nhau | `git log` trong `scale.hotspot_days` ngày |
| Nợ kỹ thuật đã biết | `debt.json` |

Đầu ra:
- `.ai-sdlc/map/<component>.md`: bản đọc cho người và agent, nằm trong ngân sách token riêng (`scale.map_budget_tokens`).
- `.ai-sdlc/map/map.json`: bản cho máy.

**Lưu ở đâu (CQ2):**
- **Mặc định: chỉ trên máy.** `.ai-sdlc/map/` nằm trong `.gitignore`. Trước khi agent dùng, ai-sdlc so hash của file build và CODEOWNERS; lệch thì tự sinh lại.
- **Tùy chọn commit** (`scale.commit_map: true`): map vào repo để review và dùng chung, kể cả cho agent trên cloud. Khi đó `check` fail nếu map cũ so với file build hoặc CODEOWNERS, giống cơ chế file sinh ra hiện có.
- Điểm nóng tính lại theo lịch, không làm map bị coi là cũ.

Agent đi theo thứ tự: **map → code graph (nếu có) → mở đúng file**. Không đọc cả thư mục.

### 3.3 Code graph mức symbol (công cụ ngoài, tùy chọn)

Kiểm tra trên GitHub ngày 06/12/2026; license đọc từ file LICENSE trừ khi ghi khác.

| Công cụ | License | Điểm mạnh | Điểm cần chú ý | Đề xuất |
|---|---|---|---|---|
| codebase-memory-mcp (DeusData) — **mặc định (CQ3)** | MIT | Graph dựng bằng tree-sitter, 164 ngôn ngữ, SQLite cục bộ, README nói không gửi telemetry, không cần API key | Trình cài mặc định là `curl \| bash`, và **ghi cấu hình toàn cục** của nhiều agent (`~/.claude.json`, cấu hình Codex, `.cursor/mcp.json`…). Windows Defender có thể báo nhầm | **Mặc định khi người dùng đồng ý:** cài bằng gói của hệ điều hành hoặc PyPI/npm theo phiên bản ghim; ai-sdlc tự khai báo MCP ở phạm vi project, không chạy trình cài của công cụ |
| Graphify | Apache-2.0 (repo có thêm LICENSE-MIT) | Code phân tích cục bộ bằng tree-sitter, không cần LLM; xuất `graph.json` và báo cáo | Tài liệu, PDF, ảnh đi qua bước ngữ nghĩa gửi tới model; có MCP host sẵn ở dịch vụ ngoài. Lệnh `graphify install` mặc định ghi vào hồ sơ người dùng | **Có điều kiện:** chỉ chế độ code, cài với `--project`, không dùng MCP host ngoài |
| Serena | GPL-3.0-or-later (riêng `src/solidlsp` MIT) | Dùng language server: tìm định nghĩa và **nơi tham chiếu** chính xác | GPL-3.0; đã là công cụ tùy chọn ở OQ6 | Tùy chọn, mặc định tắt (OQ6) |
| SCIP (scip-code/scip) | Apache-2.0 | Định dạng chỉ mục chính xác, có indexer cho Java/Kotlin, TS/JS, Python, Rust, C/C++, C#, Ruby… | Là định dạng và CLI, cần indexer riêng cho từng ngôn ngữ | **Dùng trong CI** để tính ảnh hưởng chính xác khi project đã có indexer |
| universal-ctags | GPL-2.0 | Chỉ mục symbol đơn giản, nhanh, không mạng | Chỉ có định nghĩa, không có quan hệ gọi | Dự phòng khi không có công cụ nào khác |

Aider (Apache-2.0) có "repo map" xếp hạng symbol theo graph. ai-sdlc mượn ý tưởng này cho phần xếp hạng trong map, không phụ thuộc Aider.

### 3.4 Dùng graph vào đâu

| Việc | Cách dùng |
|---|---|
| Tìm chỗ sửa | Agent hỏi graph thay vì grep cả repo |
| **Phân tích ảnh hưởng** | Symbol bị đổi → nơi gọi ngược lên → component và test bị ảnh hưởng. Kết quả vào `impact` của Plan (bước 4) và vào báo cáo cho reviewer |
| Chọn test chạy nhanh khi làm | Chạy trước test bị ảnh hưởng để vòng lặp nhanh hơn. **CI vẫn chạy đủ bộ test theo gate**; chọn test chỉ để tăng tốc trên máy |
| Diff-scope | So file bị sửa với phạm vi đã khai trong Tasks; sửa ngoài phạm vi thì cảnh báo |
| Khảo sát brownfield | `surveyor-ai` dùng map và graph để viết phần kiến trúc (Q8) |

**Giới hạn:** graph từ phân tích tĩnh bỏ sót reflection, dependency injection, gọi động, cấu hình. Danh sách ảnh hưởng là **gợi ý**, không phải bằng chứng. Chỉ mục ghi commit đã dựng; lệch HEAD thì dựng lại trước khi dùng cho phân tích ảnh hưởng.

### 3.5 Đọc rộng bằng sub-agent

Câu hỏi cần đọc nhiều file ("module thanh toán gọi những gì?") giao cho sub-agent đọc rồi trả **tóm tắt kèm đường dẫn và dòng**, để context của agent chính không bị lấp đầy ([ai-sdlc-subagents.md](ai-sdlc-subagents.md)).

## 4. Memory

### 4.1 Các loại

| Loại | Ví dụ | Nằm ở | Ai thấy |
|---|---|---|---|
| Policy | Luật, gate, quyền | AGENTS.md, catalog, `project.json` | Cả team; **không phải memory** |
| Quyết định | Chọn kiến trúc, đánh đổi | ADR | Cả team |
| Memory của project | Lệnh đặc biệt, bẫy hay gặp, quy ước chưa thành luật, "module X chậm vì Y" | `.ai-sdlc/memory/` | Cả team, qua PR |
| Bối cảnh của việc đang làm | Đã làm gì, bước tiếp theo, câu hỏi mở | Bàn giao trong `runs/` và `specs/<REQ>/` (mục 5.5) | Người và agent làm cùng việc |
| Bài học | Lỗi lặp lại, phản ánh của người dùng | Sổ feedback ([ai-sdlc-feedback.md](ai-sdlc-feedback.md)) | Owner và người triage |
| Memory cá nhân | Thói quen, sở thích của một người | Memory riêng của từng tool | Chỉ người đó |

### 4.2 Bản ghi memory

Mỗi memory là một file Markdown có frontmatter:

```yaml
---
id: MEM-0042
type: gotcha            # fact | convention | gotcha | command | pointer
scope: payment-service  # component, hoặc "project"
summary: Test tích hợp payment cần Kafka chạy trước, nếu không treo 10 phút
refs: [payment-service/src/test/java/PaymentIT.java, docker-compose.test.yml]
source: run-2026-12-06-07 # run_id, FB-xxxx hoặc PR
created_by: claude-code
approved_by: github-user
verified_at: 3f2a9c1      # commit lúc xác minh
review_by: 2027-03-06
status: active          # proposed | active | stale | retired
---
```

- `INDEX.md` liệt kê một dòng mỗi memory, nằm trong ngân sách token; chi tiết chỉ nạp khi cần.
- Memory loại `pointer` chỉ trỏ tới ADR, spec hay tài liệu, không chép lại nội dung (tránh hai nguồn sự thật).

### 4.3 Vòng đời

```mermaid
flowchart LR
    A["Agent đề xuất<br/>memory propose"] --> B["File proposed<br/>trong PR"]
    B -->|"Người duyệt"| C[active]
    C -->|"refs không còn, quá review_by"| D[stale]
    D -->|"Xác minh lại"| C
    D -->|"Bỏ"| E[retired]
```

- `ai-sdlc memory propose` tạo file `proposed`; agent không tự đổi sang `active`.
- `ai-sdlc memory verify` kiểm tra file và symbol trong `refs` còn tồn tại; không còn thì chuyển `stale`, `doctor` cảnh báo.
- Agent gặp memory mâu thuẫn với code hoặc spec thì làm theo thứ tự ở C3 và ghi finding, không tự sửa memory.
- Memory lấy từ sổ feedback khi FB được đóng: bài học trở thành memory hoặc luật, có liên kết ngược.

### 4.4 Memory riêng của từng tool

| Tool | Cơ chế | Ghi chú |
|---|---|---|
| Claude Code | `CLAUDE.md` cấp project (chia sẻ qua repo), `CLAUDE.local.md` (riêng, gitignore), auto memory lưu trên máy (`~/.claude/projects/<project>/memory/`), không chia sẻ giữa máy | Tắt auto memory được bằng `autoMemoryEnabled: false` hoặc `CLAUDE_CODE_DISABLE_AUTO_MEMORY=1` |
| GitHub Copilot | Copilot Memory: fact của repo (quy ước, kiến trúc, lệnh) và sở thích người dùng; fact hết hạn mặc định sau 90 ngày; người có quyền đọc repo thấy được; tạo fact cần quyền ghi | Bật/tắt theo gói và theo cài đặt của tổ chức |
| Cursor, Codex, Kiro | *(cần kiểm tra)* | Kiro có steering, đã dùng cho chỉ dẫn |

ai-sdlc **không tự đồng bộ** memory riêng của tool vào repo. `ai-sdlc memory import --from <tool>` đọc memory cá nhân (chỉ khi người dùng chạy), lọc credential, và tạo đề xuất trong PR. Với Claude Code lệnh tự tìm thư mục memory của project; với tool khác người dùng chỉ `--path`. Mục về người dùng (type `user`), mục có credential hoặc dữ liệu cá nhân, và mục đã có trong memory của project đều bị bỏ qua và được liệt kê. Chiều ngược lại, memory `active` của project được sinh vào file chỉ dẫn của từng tool như các file sinh ra khác, trong ngân sách token.

### 4.5 Công cụ memory bên ngoài

| Công cụ | License | Lưu ở | Điểm cần chú ý | Đề xuất |
|---|---|---|---|---|
| projectmem | MIT | Trong repo (`.projectmem/`): bản tóm tắt và `issues/` commit được, log thô gitignore | `pjm init --agent` ghi cấu hình MCP ở phạm vi người dùng, cài git hook, ghi cầu nối vào CLAUDE.md và AGENTS.md | **Mặc định (CQ7)**, cách tích hợp ở mục 4.6 |
| MCP memory server (modelcontextprotocol/servers) | Apache-2.0 cho code mới, MIT cho phần cũ | Một file JSONL, đặt đường dẫn bằng `MEMORY_FILE_PATH` | Đường dẫn mặc định nằm trong `node_modules`, mất khi cài lại | **Có điều kiện:** trỏ file vào repo để review được qua PR |
| mcp-memory-service | Apache-2.0 | SQLite (nhị phân) | Không review được trong git; có backend cloud tùy chọn | Chưa nên làm memory dùng chung |
| agentmemory | Apache-2.0 | Ngoài repo (`~/.agentmemory`) | Hook ghi cả prompt, đầu vào và đầu ra của tool; lệnh `connect` ghi cấu hình toàn cục | Chưa nên |
| basic-memory | AGPL-3.0 | Markdown trong `~/basic-memory` | Telemetry bật mặc định | Chưa nên |
| Graphiti | Apache-2.0 | Graph DB (Neo4j, FalkorDB…) | Mặc định cần OpenAI API key; telemetry PostHog bật mặc định | Chưa nên |
| mem0 | Apache-2.0 | Vector store | Mặc định cần OpenAI; `mem0 init --agent` tạo tài khoản dịch vụ host | Chưa nên |

### 4.6 Tích hợp projectmem (CQ7)

`init` đề xuất projectmem cho mọi project; người dùng đồng ý thì cài. Hai nơi lưu chia vai rõ để không thành hai nguồn sự thật:

| | projectmem | `.ai-sdlc/memory/` |
|---|---|---|
| Ghi gì | Nhật ký sự cố: vấn đề, các lần thử (hỏng, được một phần, thành công), cách sửa | Kiến thức đã chốt: fact, quy ước, bẫy, lệnh |
| Ai ghi | Agent ghi tự động trong lúc làm | Agent đề xuất, người duyệt |
| Dùng để | Cảnh báo agent trước khi lặp lại cách đã thất bại | Nạp vào context theo `scope` |
| Thứ bậc (C3) | Thấp nhất trong phần dùng chung | Trên projectmem |

**Cách cài an toàn:**
- Cài bằng `pipx` hoặc `uv tool` với **phiên bản ghim**; không dùng bản mới nhất tự động.
- Chạy `pjm init` **không kèm** `--agent`, để nó không ghi cấu hình MCP ở phạm vi người dùng. ai-sdlc tự khai báo MCP server ở phạm vi project cho từng tool.
- Cầu nối mà projectmem ghi vào AGENTS.md hoặc CLAUDE.md phải nằm **ngoài** khối managed của ai-sdlc. `sync` không xóa nó, nhưng `check` cảnh báo nếu nó mâu thuẫn với luật trong khối managed. `AI_INSTRUCTIONS.md` của projectmem là dữ liệu, không ghi đè policy.
- Git hook của projectmem phải chạy chung với hook của ai-sdlc theo cách ghép hook ở mục 7 của [ai-sdlc-install.md](ai-sdlc-install.md); không ghi đè hook có sẵn.
- `events.jsonl` (log thô) giữ gitignore. Các file tóm tắt được commit đi qua PR và quét secret như mọi file khác.
- Một mục của projectmem đáng thành kiến thức chung thì agent chạy `memory propose` để chuyển sang `.ai-sdlc/memory/`, kèm liên kết nguồn.

**Rủi ro:** projectmem còn ở phiên bản 0.x. Nếu nó đổi định dạng hoặc ngừng phát triển, `.ai-sdlc/memory/` vẫn hoạt động độc lập; tắt bằng `memory.external: null`.

## 5. Làm việc chung

### 5.1 Các kiểu phối hợp

| Kiểu | Ví dụ | Cơ chế chính |
|---|---|---|
| Người với người | Hai dev cùng một tính năng | Task có chủ, PR nháp sớm, CODEOWNERS |
| Người với agent | Dev giao task cho agent, review kết quả | Cổng duyệt SDD, PR review |
| Agent với agent | Sub-agent chạy song song | Worktree riêng, phạm vi file tách biệt ([ai-sdlc-subagents.md](ai-sdlc-subagents.md)) |
| Giữa tool | Sáng làm bằng Claude Code, chiều tiếp bằng Cursor | Bàn giao (mục 5.5) |
| Giữa người | Đổi người làm giữa chừng | Bàn giao + memory của project |

### 5.2 Trạng thái chung nằm trong git

| Thông tin | Nằm ở |
|---|---|
| Yêu cầu, AC, kế hoạch, task | `specs/<REQ>/` |
| Ai đang làm task nào | Trường `owner` trong task và PR nháp (mục 5.3) |
| Đã làm đến đâu, bước tiếp | `handoff.md` (mục 5.5) |
| Kiến thức chung | `.ai-sdlc/memory/`, ADR |
| Bằng chứng | `evidence/` |

### 5.3 Nhận task

- `ai-sdlc task claim T-3` ghi `owner` (người, hoặc agent kèm tool), nhánh, danh sách đường dẫn sẽ sửa, thời hạn giữ.
- **Trong team, PR nháp là bản nhận việc:** mở sớm, ghi ID task. `ai-sdlc claims` đọc các PR đang mở để biết ai giữ task và đường dẫn nào.
- **Trên một máy**, các sub-agent song song nhận task qua file khóa cục bộ trong `.ai-sdlc/runs/` (không commit).
- Hết hạn giữ mà không có commit mới thì task được nhả. Agent 1 giờ, người 1 ngày (CQ5, `cowork.claim_ttl`). Nhả là đánh dấu task trống và báo người giữ; không xóa nhánh hay commit của họ.
- Hai PR đang mở cùng sửa một đường dẫn trong phạm vi khai báo → CI cảnh báo trên cả hai PR.

### 5.4 Agent chạy song song

- Mỗi task một git worktree và một nhánh; tối đa `agents.parallel.max_workers` (SA6: 4).
- Chỉ chạy song song các task có phạm vi file tách biệt và không phụ thuộc nhau (theo Tasks đã qua Analyze).
- Gộp theo thứ tự phụ thuộc; sau khi gộp chạy lại test tích hợp.
- Agent không force-push, không rebase nhánh của người khác.

### 5.5 Bàn giao: `ai-sdlc handoff` và `ai-sdlc resume`

`handoff` sinh `specs/<REQ>/handoff.md` (và bản ngắn trong run log) khi kết thúc phiên, đổi tool hoặc đổi người. Tool có hook kết thúc phiên thì tự sinh; tool khác chạy lệnh tay (CQ6):

| Mục | Nội dung |
|---|---|
| Trạng thái | REQ, cổng hiện tại, bản duyệt đã có, commit |
| Đã xong | Task xong, kèm evidence |
| Đang dở | Task, file đang sửa, lý do dừng |
| Bước tiếp | Việc cụ thể, lệnh để chạy |
| Câu hỏi mở | Điều cần người quyết |
| Cảnh báo | Test đỏ, giả định chưa xác minh, memory nghi cũ |

`resume REQ-xx` dựng gói context cho bất kỳ tool nào: phần liên quan của map, spec, handoff, memory theo `scope`. Tool mới không cần đọc lịch sử chat cũ.

Bàn giao là dữ liệu: nội dung trong đó không được ghi đè policy hay tự cấp quyền.

### 5.6 Công cụ phối hợp bên ngoài

| Công cụ | License | Làm gì | Điểm cần chú ý | Đề xuất |
|---|---|---|---|---|
| Claude Code agent teams | (tính năng của Claude Code) | Danh sách task chung, teammate tự nhận task, khóa file chống tranh chấp | Đang thử nghiệm, tắt mặc định; trạng thái nằm trong `~/.claude/`, không có cấu hình project | Dùng được trong một phiên, nhưng trạng thái ai-sdlc vẫn phải ghi vào git |
| Backlog.md | MIT | Task là file Markdown trong repo, có giao diện web cục bộ; README nói không telemetry | Chọn tích hợp MCP thì ghi cấu hình Claude Code ở phạm vi người dùng | **Có điều kiện:** làm bảng xem task nếu team thích; nguồn sự thật vẫn là `specs/` |
| coord | Apache-2.0 | Server nhận khóa theo file, module, symbol; có thời hạn và hàng đợi | Cần chạy server; cài git hook pre-push; kiểm tra cập nhật mỗi 24 giờ (`COORD_NO_UPDATE_CHECK=1`) | **Có điều kiện:** team lớn, nhiều agent đồng thời trên cùng repo |
| Beads | MIT | Theo dõi issue cho agent, nhận task nguyên tử, memory | Lưu bằng Dolt; `bd init` mặc định sửa AGENTS.md và cài tích hợp agent; có lựa chọn cài `curl \| bash` | Chưa nên làm mặc định; trùng vai trò với `specs/` |

## 6. Gắn vào cài đặt

Trong bước tối ưu (mục 5.6 của [ai-sdlc-install.md](ai-sdlc-install.md)):

1. Sinh repo map lần đầu (luôn); hỏi có commit map không (mặc định không).
2. Repo vượt ngưỡng lớn → đề xuất codebase-memory-mcp.
3. Tạo `.ai-sdlc/memory/` với `INDEX.md` rỗng; thêm template `handoff.md`; đề xuất projectmem (mục 4.6).
4. Phát hiện công cụ khác ở mục 3.3, 4.5, 5.6 đã có trên máy → hỏi có dùng không. Không tự cài.
5. Công cụ được chọn mà trình cài ghi cấu hình toàn cục → không chạy trình cài; ghi cấu hình MCP ở phạm vi project hoặc in hướng dẫn cho người tự làm (C7).

## 7. Cấu hình trong `project.json`

```json
{
  "scale": {
    "large_repo": { "files": 2000, "components": 3 },
    "commit_map": false,
    "map_budget_tokens": 1500,
    "hotspot_days": 90,
    "code_graph": { "tool": "codebase-memory-mcp", "enabled": false, "rebuild_on": "commit" }
  },
  "memory": {
    "dir": ".ai-sdlc/memory",
    "review_days": 90,
    "import_from_tools": false,
    "external": "projectmem"
  },
  "cowork": {
    "claim_ttl": { "agent": "1h", "human": "1d" },
    "draft_pr_as_claim": true,
    "handoff_on_session_end": true,
    "external_tools": { "backlog-md": false, "coord": false }
  }
}
```

## 8. Máy kiểm tra

| Kiểm tra | Mức |
|---|---|
| Map cũ so với file build hoặc CODEOWNERS | Map trên máy: tự sinh lại. Map đã commit: `check` fail |
| Cầu nối của projectmem trong AGENTS.md mâu thuẫn với khối managed | `check` cảnh báo |
| Memory `active` chưa có `approved_by` | `check` fail |
| Memory có `refs` không còn tồn tại hoặc quá `review_by` | `doctor` cảnh báo |
| Memory, handoff, map chứa credential | Hook cảnh báo, CI fail |
| Hai PR mở cùng sửa đường dẫn trong phạm vi khai báo | CI cảnh báo |
| Chỉ mục code graph lệch HEAD khi dùng cho phân tích ảnh hưởng | Dựng lại trước khi dùng |
| `INDEX.md` hoặc map vượt ngân sách token | `doctor` cảnh báo |

## 9. Kịch bản nghiệm thu

| ID | Kịch bản | Kỳ vọng |
|---|---|---|
| CW-01 | Repo 5.000 file, 6 component | Map được sinh; `init` đề xuất codebase-memory-mcp; agent tìm chỗ sửa qua map, không đọc cả repo |
| CW-02 | Thêm module mới vào `pom.xml` mà chưa sinh lại map | Map trên máy: tự sinh lại trước khi dùng. `commit_map: true`: `check` fail |
| CW-03 | Đổi chữ ký một hàm được gọi ở 3 component | Plan liệt kê 3 component và test liên quan; CI vẫn chạy đủ bộ test |
| CW-04 | Agent tự ghi memory `active` | `check` fail; chỉ được `proposed` |
| CW-05 | Memory nói "dùng lệnh X" nhưng spec đã duyệt nói lệnh Y | Agent làm theo spec, ghi finding về memory |
| CW-06 | File trong `refs` của memory bị xóa | `memory verify` chuyển `stale`, `doctor` cảnh báo |
| CW-07 | Dừng phiên Claude Code, tiếp tục bằng Cursor | `resume` dựng đủ context từ `handoff.md`, không cần lịch sử chat |
| CW-08 | Hai người mở PR nháp cùng sửa `payment/` | CI cảnh báo trên cả hai PR |
| CW-09 | Agent giữ task quá 1 giờ không commit | Task được nhả, người giữ được báo; nhánh của họ còn nguyên |
| CW-10 | Bật codebase-memory-mcp | Không có file cấu hình toàn cục nào bị ai-sdlc ghi |
| CW-11 | Handoff chứa API key | Hook cảnh báo, CI fail |
| CW-12 | Repo nhỏ 200 file | Vẫn có map; không đề xuất code graph |
| CW-13 | Cài projectmem khi `init` | Không có cấu hình MCP nào ở phạm vi người dùng bị ghi; hook có sẵn vẫn chạy |

## 10. Quyết định đã chốt

Người dùng chốt ngày 06/12/2026.

| # | Câu hỏi | Quyết định |
|---|---|---|
| CQ1 | Khi nào bật repo map | **Luôn bật** cho mọi repo; ngưỡng 2.000 file hoặc 3 component chỉ dùng để đề xuất code graph |
| CQ2 | Có commit map không | Sinh trên máy mặc định (gitignore); có tùy chọn `commit_map` để commit. Chỉ mục symbol không bao giờ commit |
| CQ3 | Công cụ code graph mặc định | codebase-memory-mcp, cài ở phạm vi project |
| CQ4 | Thời hạn xem lại memory | 90 ngày |
| CQ5 | Thời hạn giữ task | Agent 1 giờ, người 1 ngày |
| CQ6 | Tự sinh handoff khi kết thúc phiên | Có, với tool có hook kết thúc phiên; tool khác chạy lệnh tay |
| CQ7 | Công cụ memory ngoài | **projectmem mặc định** (đề xuất khi `init`), chia vai với `.ai-sdlc/memory/` theo mục 4.6 |
