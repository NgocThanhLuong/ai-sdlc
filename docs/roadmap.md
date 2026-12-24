# Lộ trình hoàn thiện ai-sdlc

Bản 2026-12-23. Owner: Trần Ngọc Lương. Mục tiêu: một bộ AI SDLC dùng chung, cài được vào mọi project (Java, Python, các stack khác) và mọi tool AI (Claude Code, Codex, Copilot, Grok Build), mang được từ máy này sang máy khác, và cuối cùng có worker agent làm task cho người.

Thay mục 11 của [ai-sdlc-portable.md](design/ai-sdlc-portable.md). Thiết kế chi tiết của từng phần vẫn ở các file trong `design/`; tài liệu này nói thứ tự, kết quả kiểm chứng được và quyết định.

## Tóm tắt

- Owner chốt ngày 2026-12-23: **mọi tool của ai-sdlc viết bằng Rust**, không dùng tool open source của bên thứ ba cho các chức năng đã liệt kê; lưu trữ bằng **SQLite**; kho tri thức nằm trong **git, có nhánh**, chưa mã hóa; bảo mật theo **zero trust** ([ai-sdlc-zero-trust.md](design/ai-sdlc-zero-trust.md)). Danh sách đầy đủ ở [mục 12](#12-quyết-định).
- Giai đoạn 0 (Done): sửa nền để chạy trên Windows; bộ test xanh.
- Giai đoạn 1 đến 5: gate có bằng chứng, Grok Build (trước là Cursor) là tool thứ tư, guard chặn hành động cấm, sandbox container, hub SQLite với MCP, tự học vào harness, backup/restore, vault secret, kho tri thức.
- Giai đoạn 6 đến 8: toolchain Java và Python, bộ tool dev local viết bằng Rust, tool research.
- Giai đoạn 9 là đích cuối: leader cùng các worker agent làm task, hỏi nhau qua hub, báo cáo theo giờ, quản lý trên console ([ai-sdlc-workers.md](design/ai-sdlc-workers.md)).
- Engine `sdlc.py` giữ Python; mọi tool mới là binary Rust `aisdlc`, tự viết tối đa, chỉ dùng crate cho SQLite và mã hóa, TLS (RS1, RS2, RS3 chốt 2026-12-23, [mục 11](#11-kiến-trúc-rust)).

## Mục tiêu và tiến độ

**Đích (owner đặt 2026-12-23):** cài ai-sdlc vào một project Java hoặc Python bằng một lệnh. Sau đó một leader và các worker agent nhận task, làm trong sandbox, hỏi nhau qua hub, báo cáo theo giờ trên console. Người chỉ duyệt spec, plan và MR. Mọi tool của ai-sdlc là binary Rust `aisdlc`; engine vẫn là `sdlc.py`.

**Done khi** mọi kịch bản nghiệm thu pass bằng test tự động: SEC-01..11, ZT-01..07, W-01..12, và mục "Kiểm chứng" của từng giai đoạn.

| Mốc | Nội dung | Kiểm chứng | Status |
|---|---|---|---|
| M0 | Giai đoạn 0: nền Windows | 115 test OK | Done (2026-12-23) |
| M1 | `aisdlc` khung: SQLite, audit chuỗi hash, JSON tự viết, CLI | 12 test, clippy `-D warnings` sạch; chạy trong Docker (`rust/dev.sh`, Linux). Build native Windows chưa kiểm: máy chưa có MSVC Build Tools, và owner muốn hạn chế cài vào máy | Done (2026-12-23, Linux) |
| M2 | `aisdlc vault` và `guard prompt` | SEC-02..06, 08..11: 43 test đơn vị + 6 test chạy binary thật, clippy sạch, chạy trong Docker (Linux); code Windows (DPAPI, nhập ẩn) chỉ qua `cargo check`, chưa chạy. Còn mở: mục "Trạng thái cài đặt" của [ai-sdlc-secrets.md](design/ai-sdlc-secrets.md) | Done một phần (2026-12-23) |
| M3 | `guard` cho lệnh, git hook, policy engine | 89 test đơn vị + 10 test chạy binary thật (4 guard + 6 vault), clippy sạch; Linux/Docker, code Windows chỉ `cargo check`. Bộ test lách theo các lớp: nháy, `$'\x72m'`, `eval`, `sh -c`, heredoc, `find -exec`, `HEAD:main`, `-c core.hooksPath`; chưa có danh sách R3-11..17 gốc để đối chiếu từng mục. ZT-01..04 ở mức token và `decide`; kênh named pipe và danh tính tiến trình làm cùng hub (M6). Hook chưa nối vào tool (M5) | Done một phần (2026-12-23) |
| M4 | `run --sandbox` | Cờ cách ly có test (95 test đơn vị, clippy sạch). Kiểm tay trên Docker thật (Rancher, image busybox): `--network none` chỉ còn `lo` còn bridge có `eth0`; ghi `/etc` trong container không để lại dấu vết; `CapEff` bằng 0; chỉ bản copy bị ghi. **Chưa chứng minh**: gọi mạng ngoài bị chặn (máy này không ra internet cả ở bridge), và hai lần chạy cùng commit cho cùng kết quả (chưa chạy `run --sandbox` thật vì binary chỉ build được trong Docker). Dùng lệnh `docker` thay cho Engine API | Done một phần (2026-12-23) |
| M5 | Engine Python: `gate`, `init --linked`, Grok Build, 6 subagent, CI GitLab, nối hook, backup/restore | Kiểm chứng giai đoạn 1 và 5.3; [tools.md](tools.md) | Done một phần (2026-12-23): backup/restore, `gate` (11 test), `init --linked` (4 test, `git status` của repo sạch), Grok Build và 6 subagent sinh cho 4 công cụ (test cài, `status`, `upgrade`), mẫu CI GitLab, `guard`/`mcp enable` (ghi và gỡ đúng mục của ai-sdlc, 8 test). Open: Grok Build thật nạp rule, skill, MCP, hook (định dạng chỉ theo tài liệu); subagent Copilot chưa kiểm. Từ 2026-12-24 `sdlc.py install <project> [all]` cài mới hoặc nâng cấp bằng một lệnh trên macOS, Linux, Windows và tự nối guard, MCP |
| M6 | `hub`, `mcp`, tự học vào harness | Kiểm chứng giai đoạn 4 | Done một phần (2026-12-23): `aisdlc mcp` (9 tool, stdio) và `aisdlc hub` (chỉ mục FTS5 trong `state.db`, lùi về LIKE); lỗi thô và bộ đếm chuyển sang SQLite; 10 hook và 10 client MCP chạy song song không mất bản ghi (test Python và test binary thật trong Docker); audit log nhiều tiến trình giữ nguyên chuỗi hash (lỗi đã sửa). Rust: 112 test đơn vị + 14 test chạy binary, clippy sạch, `cargo check` Windows OK. Open: kênh HTTP và named pipe (mới có stdio), bước 4 của 5.2 (chạy lại task trong sandbox có và không có bản sửa), bài học từ lời sửa của người đi hết vòng thành MR, đo trước (task mẫu có và không có bài học), nhận biết bài học từ MR comment, tạo nhánh `feature/harness-*` |
| M7 | `console`, `kb serve` | ZT-05..07; kiểm chứng giai đoạn 5 | Done một phần (2026-12-23): `identity init`, `console` (tổng quan, audit, bài học, kho tri thức), `kb serve`, `hub stop`. ZT-05 (chuỗi audit đứt hiện trên console), ZT-06 (phiên hết hạn sau 8 giờ, mỗi việc nhạy cảm hỏi lại PIN) và phần token của ZT-07 có test. Sửa kho tri thức = một nhánh `kb/*`, một commit, nhánh chính và working tree không đổi (test). Open: trang Worker/Task/Câu hỏi/Báo cáo/Duyệt/Ngân sách và dừng worker trong 10 s (cùng M9), Windows Hello, kênh named pipe, chưa mở trang trong trình duyệt thật (test qua socket và HTTP thô), `kb_search`/`kb_get` chưa trả kèm commit |
| M8 | Tool dev: `db`, `http`, `mock`, `env`, `logs`; tool research | Kiểm chứng giai đoạn 7, 8 | Done một phần (2026-12-23): `env`, `http`, `mock`, `db` (SQLite và PostgreSQL), `logs`, `bench`, `research code`, MCP `code_search` và `db_query`; xem [tools.md](tools.md) mục 7. Test lúc đó: Rust 224 test đơn vị + 24 test chạy binary trong Docker, clippy sạch, `cargo check` Windows OK; sau khi thêm TLS: 307 test đơn vị + 28 test chạy binary, chạy thật với osv.dev, docs.rs và PostgreSQL 16 qua TLS (`cargo check` Windows chạy với `--no-default-features --bins`, vì `ring` cần trình biên dịch C cho target); client PostgreSQL chạy với PostgreSQL 16 thật (`rust/pg-test.sh`, SCRAM-SHA-256, server tự từ chối ghi) và SCRAM khớp ví dụ RFC 7677. `aisdlc http` chạy một collection Postman nhập vào (test nhập: có, chạy trên mock thật) và `aisdlc logs` gom log của 5 container giả lập qua `docker` giả (không phải container thật). TLS đã thêm sau đó (xem dòng Giai đoạn 7 và [tools.md](tools.md)): `https://`, PostgreSQL qua TLS, `research docs`, `research deps`. Kiểm license đã có (`research deps --licenses`, deps.dev; chạy thật trên 69 crate của repo này: 0 bị chặn, danh sách chặn mặc định là tạm). Open: profiling, MySQL/Oracle, trang log trên console, thu log qua SSH, `mail`/`fault`/`trace`, `Workflow-Spike-AI`; chưa chạy trên Windows thật; `logs collect` chưa thử với Docker thật |
| M9 | Leader và worker | W-01..12 | Done một phần (2026-12-24): hub (`rust/src/agents/`: task, lease, câu hỏi, evidence ký, báo cáo, lịch), 16 tool MCP có token, spec-writer và planner, worker trong container (mức 2) và trong job CI (mức 3), launcher (git worktree, tiến trình headless, lease, quá giờ, dừng, khởi lại leader), `aisdlc agents`, 5 trang console, hook file theo `paths` của token. W-01..W-06, W-08..W-12 có test ở mức luật hub (277 test đơn vị, 27 test chạy binary, clippy sạch, `cargo check` Windows); một task đi từ plan đến `Verified` qua tiến trình thật, token và MCP thật, AI là script giả. Open: chưa chạy với Claude Code, Codex, Grok Build thật (cờ lệnh theo tài liệu); container worker thật; job trên GitLab thật; supervisor chưa chạy thử trên Windows. Xem [tools.md](tools.md) mục 8 |

## 1. Giai đoạn 0: nền ổn định trên Windows

| Việc | Status |
|---|---|
| `git init` local, commit ảnh chụp 0.4.0 như nhận được (`6e88d82`, branch `feature/baseline-0.4.0`); các bản sửa dưới đây ở `49f14a1` | Done |
| `has_terminal()` dùng chung: stdin và stdout đều là terminal. Trên Windows `NUL` cũng trả `isatty()`, nên installer hỏi rồi dừng khi chạy từ test, agent hay CI | Done |
| Category review `CON` thành `CNC`: `generated/review/CON.md` là tên thiết bị dành riêng của Windows, git từ chối index. `check-definitions` chặn tên dành riêng | Done |
| `.gitattributes` `eol=lf`: clone trên Windows với `core.autocrlf=true` làm `install.sh` thành CRLF | Done |
| Bỏ qua cache của editor (`.mypy_cache`, `.pytest_cache`, `.ruff_cache`) khi quét thư mục nguồn không có git | Done |
| Hook tự học luôn thoát 0 (Claude Code coi exit 2 ở hook Stop là chặn agent kết thúc), chạy `python3 -I` để file của project không che thư viện chuẩn | Done |
| Giữ CRLF của file người dùng khi cài, gỡ, đổi token options | Done |
| Bộ test xanh trên Windows: 115 test OK, 13 skip (symlink, pseudo terminal, `sh`), 2026-12-23; ghi trong `docs/verification.json` | Done |
| Máy Windows không có `python3`: hook không chạy, `status` vẫn báo tự học OK | Done (2026-12-24): bộ cài chọn tên Python chạy được (`python` trên Windows), `status` báo khi hook không chạy |
| Chạy bộ test trên Linux và macOS; giảm thời gian chạy (1.472 s trên Windows) | Open |
| Tạo `main` từ nhánh này và tag `v0.5.0` | Open: owner làm |

## 2. Giai đoạn 1: gate, kit và tool thứ tư

Lấy từ bản đã chạy thật trong `c:\Data\Sources\engineering\` (`govern.py` 476 dòng), đưa vào engine Python (`sdlc.py`, theo RS2):

| Lấy vào | Thành phần ai-sdlc |
|---|---|
| Gate theo fingerprint: `run`, `stamp-review`, `gate`. Code đổi sau khi test thì bằng chứng cũ hết hạn | `sdlc.py gate`; bước cuối của `Workflow-PostImplementation-AI` |
| Chế độ liên kết: context nằm ngoài repo | `sdlc.py init --linked <thư mục context>`, bên cạnh chế độ cài vào repo |
| 6 subagent review: architect, code-reviewer, integration, performance, security, risk-qa; `/quality-review` tối đa 3 vòng | Sinh cho mọi tool từ một nguồn; mỗi subagent chỉ nhận category mà `review-plan` chọn |
| CI GitLab | `templates/ci-gitlab.yml`, cạnh `ci-github.yml` |
| Metrics, `/recover-control`, chuẩn logging, recovery, release | Skill và template mới |

Không lấy `pre_tool.py`: bộ chặn lệnh theo chữ này còn 7 lỗi HIGH mở (R3-11..R3-17, lách được). Giai đoạn 2 thay nó.

**Grok Build (trước là Cursor) là tool thứ tư**, `--providers grok` (nhận cả `cursor`). Theo `docs.grok.com/build`, đọc 2026-12-23. Owner cho biết Cursor đã đổi tên và bán; trang tài liệu không nói chuyện này, nhưng vẫn giữ đường dẫn `.cursor/`, biến `CURSOR_*` và CLI cũ `cursor-agent`.

| File cài vào project | Dùng cho |
|---|---|
| Khối ai-sdlc trong `AGENTS.md` (đọc cả ở thư mục con) | Chỉ dẫn chung |
| `.cursor/rules/ai-sdlc.mdc` (frontmatter `description`, `globs`, `alwaysApply`; file `.md` thường bị bỏ qua) | Rule của project |
| `.agents/skills/<skill>/SKILL.md` | Skill, dùng chung với Codex và Copilot |
| `.cursor/agents/<vai>.md` (frontmatter `name`, `description`, `model`, `readonly`, `is_background`) | Subagent review |
| `.cursor/mcp.json` (`mcpServers`, `type: "stdio"`) | MCP của ai-sdlc |
| `.cursor/hooks.json` (`"version": 1`; sự kiện `beforeSubmitPrompt`, `beforeShellExecution`, `beforeReadFile`, `afterFileEdit`, `preToolUse`, `postToolUse`, `stop`…; từ chối bằng `"permission": "deny"` hoặc exit 2; lỗi khác cho qua trừ khi `failClosed: true`) | Guard và tự học; ai-sdlc đặt `failClosed: true` cho guard |
| `.cursorignore` | Đã có: mục `ignore-context` của token options |

Worker headless chạy bằng `grok -p`, xác thực CI bằng `XAI_API_KEY`.

Kiểm chứng: sửa code sau khi đã test thì `gate` báo hết hạn; `init --linked` không ghi file nào vào repo (`git status` sạch); `init --providers grok` trên repo mẫu và Grok Build thật nạp được rule, skill, MCP và hook.

## 3. Giai đoạn 2: zero trust và guard chặn hành động cấm

Nguyên tắc ở [ai-sdlc-zero-trust.md](design/ai-sdlc-zero-trust.md): danh tính cho mọi chủ thể, token ngắn hạn, policy engine mặc định từ chối, audit log chống sửa, xác nhận lại cho việc nhạy cảm.

Một file policy `.ai-sdlc/policy/` sinh cấu hình cho từng lớp:

| Lớp | Chặn ở đâu | Ghi chú |
|---|---|---|
| 1. Quyền của tool AI | Claude `permissions.deny`; Grok Build `.cursor/hooks.json`; Codex, Copilot **(cần kiểm tra)** | Chặn trước khi lệnh chạy |
| 2. Hook trước khi gọi tool | `aisdlc guard`: phân tích lệnh bằng parser shell, không bằng regex; lệnh không phân tích được thì từ chối | Gọi policy engine; mọi quyết định vào audit log |
| 3. Hook trước khi gửi prompt | `aisdlc guard prompt`: chặn prompt có secret, lưu vào vault ([ai-sdlc-secrets.md](design/ai-sdlc-secrets.md) mục 4) | Claude `UserPromptSubmit`, Grok Build `beforeSubmitPrompt` |
| 4. Hook sau khi ghi file | `aisdlc guard scan`: secret, test bị tắt (`@Disabled`, `pytest.mark.skip`), luật lint bị nới | Báo cho agent sửa ngay |
| 5. Git hook `pre-commit`, `pre-push` | `aisdlc guard` | Chặn mọi tool, kể cả người gõ tay |
| 6. Server | Protected branch, push rules, CI bắt buộc | Lớp duy nhất mà máy local không vượt qua được |

Hành động cấm ban đầu, mỗi mục có test riêng:
- Commit hoặc push vào `main`, `master`, `develop`, `release/*`; `push --force`; `--no-verify`.
- Đọc file secret: `.env*`, `*.pem`, `id_rsa*`, `vault.db`, thư mục secret do project khai.
- Sửa chính lớp bảo vệ: file hook, settings của tool AI, `.ai-sdlc/policy/`, CI config.
- Tải và chạy code: `curl … | sh`, `iex (irm …)`.
- Xóa ngoài thư mục làm việc; `DROP`/`TRUNCATE` vào DB không phải local; `kubectl`, `helm`, `terraform apply` vào context PROD.
- Gửi dữ liệu ra domain ngoài danh sách cho phép.

Hook là lớp phụ; ranh giới thật là sandbox (giai đoạn 3), policy engine của hub và lớp 6.

Kiểm chứng: bộ test "lách" gồm các cách lách R3-11..R3-17 và mỗi mục trên; guard chặn hết, lệnh bình thường của Java và Python không bị chặn nhầm; 7 kịch bản ZT-01..ZT-07 và SEC-01..SEC-11.

## 4. Giai đoạn 3: sandbox container

`aisdlc run --sandbox <lệnh>` chạy lệnh test hay build trong container:
- Bản copy của worktree, `--network none`, giới hạn CPU và RAM, không mount Docker socket.
- Image theo stack, khai trong `project.json`: ví dụ `python:3.13-slim`, `maven:3.9-eclipse-temurin-21`.
- Hai pha: tải dependency (có mạng, qua Nexus hoặc PyPI), rồi chạy test (không mạng). Cache dependency ở named volume.
- Integration test dùng Testcontainers, chạy từ host.
- Evidence ghi commit, digest của image và exit code, ghi thẳng vào hub.

`aisdlc` gọi lệnh `docker` (Docker, Rancher Desktop, Podman đều có), không tự nói chuyện với Engine API (đổi 2026-12-23: ít code hơn, cùng kết quả). Container runtime là nền tảng của hệ điều hành, không viết lại.

Kiểm chứng: test cố gọi mạng thì fail; test ghi ra ngoài `/work` không ảnh hưởng máy; hai lần chạy cùng commit và cùng image cho cùng kết quả.

## 5. Giai đoạn 4: hub SQLite, MCP, tự học vào harness, backup/restore

**Harness² lưu gì.** Theo README và `docs/EXPERIMENTS.md` của `google-research/harness2` (chưa đọc mã nguồn): học ở hai mức (trong task, vòng Propose–Probe–Compose sửa harness; sau task, reflection lưu harness được chọn và bài học có bằng chứng vào thư viện của từng domain). Lưu bằng file trong `runs/`, không DB, không MCP. ai-sdlc chỉ làm lại vòng ngoài ([learning.md](learning.md)).

| Dữ liệu | Hiện tại | Sau giai đoạn 4 |
|---|---|---|
| Bài học dùng chung | `.ai-sdlc/lessons/*.json`, commit, review trong PR | Giữ nguyên: đây là nguồn chính |
| Lỗi thô, bộ đếm | `.ai-sdlc/learning/`, JSON, mất cập nhật khi hook chạy song song | SQLite `.ai-sdlc/state.db` (gitignore, WAL) |
| Chỉ mục tìm kiếm | Không có | Bảng FTS5 trên bài học, memory, kho tri thức |
| Audit log | Không có | Bảng chỉ thêm, chuỗi hash |

Không commit file DB: file nhị phân không review được và hay bị conflict.

MCP server `aisdlc mcp` (Rust, JSON-RPC qua stdio, named pipe hoặc HTTP) cho mọi tool AI:

| Tool MCP | Việc | Ghi |
|---|---|---|
| `lessons_search`, `kb_search`, `kb_get` | Tra cứu | Chỉ đọc |
| `lesson_propose`, `kb_propose` | Đề xuất bài học, trang mới hoặc bản sửa | Tạo nhánh và bản `proposed`; người duyệt mới thành `active` |
| `incident_record` | Ghi lỗi khi tool không có hook | Thay hook với Codex, Copilot |
| `review_plan`, `gate_status` | Chọn category review, xem gate | Chỉ đọc |

Không có tool MCP để duyệt, mở khóa hay đổi policy.

**Đo trước khi mở rộng:** [learning.md](learning.md) ghi rằng phiên có và không có bài học cho kết quả như nhau. Giai đoạn này bắt đầu bằng một bộ task mẫu, chạy có và không có bài học, đo số lần fail, số lượt và token.

### 5.1 Tự phát hiện bài học

| Tín hiệu | Lấy từ | Status |
|---|---|---|
| Lệnh build, test fail từ 2 lần rồi pass | Hook sau khi gọi tool; `aisdlc run` | Có (bản Python) |
| Người sửa sai AI ("sai rồi", "không phải", "đừng…") | Hook trước khi gửi prompt; AI tóm tắt lời sửa và hỏi người xác nhận trước khi ghi | Mới |
| Finding chặn của reviewer, task `ChangesRequested`, câu hỏi lặp lại giữa worker | Báo cáo review, hub | Mới |
| Gate fail, guard chặn | Gate, audit log | Mới |
| Comment yêu cầu sửa trong MR | API GitLab, GitHub, gọi trực tiếp từ Rust | Mới |

### 5.2 Đưa bài học vào harness

Harness² chia harness thành 8 thành phần; `sdlc_learn.py` đã có đúng danh sách này (`COMPONENTS`: system-prompt, guardrails, memory, tool-guidance, subagents, skills, scripts, plugins).

1. Gom các lỗi cùng dấu hiệu thành một bài học (ngưỡng 2 lần, đã có).
2. Bài học ghi thành phần cần sửa (trường `component`, đã có).
3. AI viết bản sửa vào nguồn canonical (skill, khối `AGENTS.md`, rule guard, định nghĩa subagent) trên nhánh `feature/harness-<mã bài học>`. Không sửa `generated/`.
4. Chạy lại task tái hiện lỗi trong sandbox, có và không có bản sửa, mỗi bên vài lần. Chỉ giữ bản sửa làm tăng tỉ lệ pass mà không làm giảm các task mẫu khác (bước adoption của Harness²).
5. Người duyệt MR; bài học thành `active`. Lỗi vẫn lặp 3 lần sau đó thì bài học bị ngừng (`WEAK_AFTER`, đã có).

Tự học chỉ được thêm chỉ dẫn. Bản sửa nới guard, nới quyền hay xóa, tắt test luôn chờ người.

### 5.3 Backup và restore

`sdlc.py backup <project> [--out <file>] [--only lessons,kb] [--hub] [--user] [--with-incidents]` và `sdlc.py restore <file> <project> [--dry-run] [--replace]` (engine Python, theo RS2).

| Phần | Trong bản backup |
|---|---|
| `.ai-sdlc/` của project: `project.json`, `install.json`, bài học, memory, sổ nợ | Có |
| `state.db` | Có; chụp bằng `VACUUM INTO` để nhất quán khi hook đang ghi |
| Lỗi thô | Chỉ khi `--with-incidents` |
| Hub của worker, dữ liệu cấp người dùng `~/.ai-sdlc/` | Khi `--hub`, `--user` |
| Vault | Không bao giờ. Mang secret sang máy khác bằng `vault export --to <khóa công khai>` |

- Định dạng: một file `.zip` có `manifest.json`: phiên bản engine, phiên bản schema, sha256 từng file, đường dẫn tương đối.
- Restore kiểm hash, nâng schema khi bản backup cũ hơn, chạy thử trước khi ghi. File khác nội dung chỉ bị thay khi có `--replace`; bản cũ được chép vào `.ai-sdlc/backup/`.
- `--only lessons,kb` mang bài học và kho tri thức sang project khác; bài học nhập vào ở trạng thái `needs-review`.

Kiểm chứng: 10 hook chạy song song không mất bản ghi; Codex gọi `lessons_search` qua MCP và thấy bài học do Claude tạo; một bài học từ lời sửa của người đi hết vòng 5.2 thành MR; backup trên Windows rồi restore trên Linux vào đường dẫn khác cho cùng `status` và `learn`; file backup bị sửa một byte thì restore từ chối.

## 6. Giai đoạn 5: kho tri thức dự án

Owner chốt 2026-12-23: Markdown trong git, có nhánh, chưa mã hóa.

- Nội dung: nghiệp vụ, quyết định (ADR), API, runbook, bẫy hay gặp, kết quả research. Trạng thái và báo cáo của agent không nằm ở đây mà ở hub (mục 10). Thiết kế memory ở [ai-sdlc-codebase-cowork.md](design/ai-sdlc-codebase-cowork.md) mục 4 là phần nền.
- Nơi lưu: thư mục `kb/` của repo project, hoặc một repo kb riêng khi nhiều project dùng chung.
- Sửa: mọi thay đổi (của người, của AI qua `kb_propose`) nằm trên nhánh `kb/<chủ đề>`; người duyệt rồi merge. Không ai sửa thẳng nhánh chính.
- Tra cứu: chỉ mục FTS5 trong SQLite, dựng lại từ git; MCP `kb_search`, `kb_get` trả kèm commit và trạng thái.
- Xem và sửa: `aisdlc kb serve` (trang web local, Rust), cho cả người không quen git: sửa trên trang thì tool tự tạo nhánh và commit.
- Xuất sang Confluence: làm sau, khi project cần.

Kiểm chứng: hỏi một business rule qua `kb_search` thì nhận đúng trang, kèm commit; một đề xuất qua MCP chỉ lên nhánh chính sau khi người duyệt; sửa trên trang web tạo đúng một nhánh và một commit.

## 7. Giai đoạn 6: toolchain Java và Python, từ BA tới vận hành

Khai lệnh thật vào `project.json commands` của profile `java-spring` và `python-fastapi`, kèm skill và category review tương ứng. Các tool dưới đây là toolchain của chính project (build, test), không phải tool của ai-sdlc; ai-sdlc chỉ gọi chúng.

| Bước | Python | Java |
|---|---|---|
| BA: yêu cầu, tiêu chí nghiệm thu, test case | Skill `test-case-design`, truy vết theo ID yêu cầu | Như Python |
| Thiết kế | ADR, OpenAPI viết trước, sơ đồ `.drawio.svg`, import-linter | ArchUnit |
| Chất lượng code | `ruff check`, `ruff format`, `mypy` | Spotless, Checkstyle, SpotBugs |
| Test và coverage | pytest, pytest-cov, mutmut | JUnit 5, JaCoCo, PIT |
| Integration, contract | Testcontainers, test migration Alembic | Testcontainers, Flyway |
| Bảo mật | `aisdlc guard scan` (secret), `aisdlc research deps` (CVE) | Như Python |
| Đóng gói, vận hành | Mẫu Dockerfile, runbook, release note, checklist sau release | Như Python |

Kiểm chứng: `init` trên một repo FastAPI mẫu và một repo Spring Boot mẫu điền đủ lệnh; `run unit`, `run security` chạy được, kể cả với `--sandbox`.

## 8. Giai đoạn 7: bộ tool dev local, viết bằng Rust

Mỗi tool là một lệnh con của binary `aisdlc`, dữ liệu trong SQLite, cấu hình dạng file trong git, giao diện web local qua `aisdlc console`. Bản đầu của từng tool chỉ gồm phần ghi ở cột "Bản đầu".

| Tool | Thay cho | Bản đầu | Sau |
|---|---|---|---|
| `aisdlc db` | DBeaver, client DB | PostgreSQL và SQLite; chạy truy vấn, xem schema, `EXPLAIN`; mặc định chỉ đọc; lịch sử truy vấn; MCP `db_query` chỉ đọc cho AI | MySQL, Oracle; so sánh schema |
| `aisdlc http` | Postman | Collection là file trong git; biến từ `aisdlc env`; secret bằng `secret:<tên>`; assert trên response; chạy trong CI; nhập collection Postman | Test hiệu năng đơn giản |
| `aisdlc mock` | MockServer | Mock theo đường dẫn, method, body; forward sang hệ thật; kịch bản nhiều bước; mock từ file OpenAPI; nhật ký request; API quản trị | Ghi lại traffic thật thành mock |
| `aisdlc vault` | Vault, sops | Theo [ai-sdlc-secrets.md](design/ai-sdlc-secrets.md) | Chia sẻ trong team |
| `aisdlc env` | mise, direnv | Profile `local`, `dev`, `stg`; sinh `.env` từ profile và tham chiếu vault; kiểm phiên bản Java, Python, Maven | Tự tải runtime |
| `aisdlc logs` | Log tập trung, tool "DataDog Open" | Đọc log mọi container qua Docker Engine API; tách JSON; lưu SQLite có hạn giữ; tìm kiếm, live tail, nhóm lỗi, theo `trace_id` qua nhiều service | Gom log từ server dev qua SSH |

Đề xuất thêm, khi cần:

| Tool | Việc |
|---|---|
| `aisdlc mail` | SMTP giả, giữ mọi email để xem (test luồng gửi mail) |
| `aisdlc fault` | Proxy chèn trễ, lỗi, ngắt kết nối (test retry, timeout) |
| `aisdlc trace` | Nhận trace OpenTelemetry (OTLP), vẽ waterfall theo `trace_id` |

Kiểm chứng: mỗi tool có test tích hợp trên Windows và Linux; `aisdlc http` chạy được một collection Postman nhập vào; `aisdlc logs` gom log của 5 container và tìm theo `trace_id`.

## 9. Giai đoạn 8: tool research khi phát triển

| Nhu cầu | Tool | Ghi |
|---|---|---|
| Tài liệu thư viện mới nhất | `aisdlc research docs <thư viện>`: tải trang tài liệu chính thức, lưu bản chụp có ngày vào kho tri thức (nhánh `kb/research/...`) | Không qua dịch vụ trung gian |
| Hiểu code lớn, nhiều repo | `aisdlc research code`: chỉ mục FTS5 trên mã nguồn nhiều repo; MCP `code_search` | Chạy local |
| Dependency, CVE, license | `aisdlc research deps`: đọc `pom.xml`, `poetry.lock`, `Cargo.lock`; tra cơ sở dữ liệu lỗ hổng công khai OSV qua API | Dùng dữ liệu, không dùng tool của bên ngoài |
| Đo hiệu năng | `aisdlc bench`: chạy lệnh N lần trong sandbox, thống kê | |
| Profiling | Profiler có sẵn trong runtime: JFR (JDK), `cProfile`, `tracemalloc` (Python); `aisdlc` thu và lưu kết quả | Không viết lại profiler |
| Truy vấn DB | `aisdlc db explain` | |
| Research trên web | WebSearch, WebFetch của tool AI, skill `deep-research`; kết quả vào kho tri thức kèm nguồn, ngày | |

Workflow mới `Workflow-Spike-AI`: câu hỏi → các phương án → prototype trong sandbox → đo → bản nháp ADR và trang trong kho tri thức. Mỗi kết luận ghi nguồn, đánh dấu phần đã kiểm và phần **(suy luận)**.

## 10. Giai đoạn 9: leader và worker agent làm task

Thiết kế đầy đủ: [ai-sdlc-workers.md](design/ai-sdlc-workers.md).

- Leader (`leader-ai`) chia việc, giao task, trả lời câu hỏi của worker trước, báo cáo mỗi giờ trong giờ làm việc và cuối ngày, chuyển lên người việc vượt quyền.
- Worker là phiên headless của Claude Code, Codex, Copilot hoặc Grok Build, đóng một vai, mỗi task một worktree và một sandbox. Worker hỏi nhau qua hub, có hạn trả lời và giới hạn vòng.
- Hub (Rust, SQLite) thực thi mọi luật; leader chỉ đề xuất giao việc, hub kiểm rồi mới chạy.
- Console `aisdlc console` để xem và quản lý worker, task, câu hỏi, báo cáo, ngân sách, audit. Trạng thái agent và mọi báo cáo lưu trong SQLite của hub, không lưu vào git (owner, 2026-12-23).

Cần trước: gate (giai đoạn 1), guard và zero trust (2), sandbox (3), hub và MCP (4).

Kiểm chứng: 12 kịch bản W-01..W-12 ở [ai-sdlc-workers.md](design/ai-sdlc-workers.md) mục 11.

## 11. Kiến trúc Rust

Chốt 2026-12-23 (RS1, RS2, RS3):

| Phần | Ngôn ngữ | Gồm |
|---|---|---|
| Engine | Python, `sdlc.py` (giữ nguyên, RS2) | `init`, `upgrade`, `uninstall`, `status`, `generate`, `check`, `review-plan`, `learn`, `gate`, `backup`, `restore`, sinh file cho từng tool AI |
| Tool | Rust, một binary `aisdlc` | `vault`, `guard`, `run --sandbox`, `hub`, `mcp`, `console`, `kb serve`, `db`, `http`, `mock`, `env`, `logs`, `research`, `bench` |

Engine gọi `aisdlc` khi cần (ví dụ `sdlc.py run --sandbox` chuyển sang `aisdlc run --sandbox`); hai bên dùng chung các file SQLite theo một schema có phiên bản.

**Crate (RS1: tự viết tối đa).** Đã dùng từ 2026-12-23: `sha2`, `chacha20poly1305`, `argon2` (mã hóa) và `rustls` (provider `ring`) cùng `rustls-native-certs` (TLS); `rcgen` chỉ để tạo chứng chỉ trong test. `Cargo.lock` khóa phiên bản; `rust/vendor.sh` chép cả 69 crate (110 MB) vào Docker volume và build lại không cần mạng (`--network none`, đã chạy 2026-12-23: thành công); **việc commit thư mục `vendor/` vào git (110 MB, chủ yếu `windows-sys`) là quyết định của chủ dự án**, chưa làm (`sh vendor.sh --export` chép ra `rust/vendor/`, đã gitignore). Chỉ hai nhóm được dùng crate, vì không được tự viết:

| Nhóm | Lý do |
|---|---|
| SQLite (binding kèm mã nguồn engine SQLite) | Engine SQLite là public domain, biên dịch vào binary; binding viết tay qua FFI cũng được nếu owner muốn bỏ nốt |
| Mã hóa và TLS (AEAD, Argon2id, Ed25519, TLS cho mTLS) | Tự viết thuật toán mã hóa gần như chắc chắn tạo lỗ hổng |

Mọi phần khác tự viết: JSON, HTTP server và client, CLI, MCP (JSON-RPC), parser shell của guard, Docker Engine API, binding API Windows (DPAPI, named pipe) qua FFI viết tay. Crate được dùng phải chép vào repo (`cargo vendor`), khóa phiên bản trong `Cargo.lock`, và review mỗi lần đổi.

**Cấu trúc.** Một Cargo workspace trong `rust/`: `core` (cấu hình, SQLite, audit, danh tính, policy engine, JSON), `net` (HTTP, named pipe, Unix socket), `mcp`, `web` (giao diện HTML, CSS, JavaScript thuần nhúng trong binary), và một crate cho mỗi nhóm lệnh. Không dùng framework JavaScript bên ngoài.

**Build (RS3, đổi 2026-12-23).** Owner muốn hạn chế cài thêm vào máy dev, nên mọi build và test chạy trong container Docker từ image `rust` cố định (`rust/dev.sh`); không cần Visual Studio Build Tools. Hệ quả: code riêng cho Windows (DPAPI, nhập ẩn, `winsqlite3`) chỉ qua `cargo check --target x86_64-pc-windows-msvc`, chưa chạy thật; phải có một lần build native hoặc cross-build rồi chạy trên Windows trước khi phát hành.

**Thứ tự viết:** `core` → `vault` và `guard prompt` (dùng được ngay) → `guard` cho lệnh → `run --sandbox` → `hub`, `mcp` → `console` → tool dev → leader và worker.

Những phần nền tảng vẫn phải dùng: hệ điều hành, git, Docker hoặc Rancher Desktop, trình biên dịch và thư viện chuẩn của Rust, Python cho engine.

## 12. Quyết định

**Đã chốt** (owner, 2026-12-23):

| # | Quyết định |
|---|---|
| C1 | Mọi tool của ai-sdlc viết bằng Rust; không dùng tool open source của bên thứ ba cho các chức năng ở giai đoạn 7, 8, 9 và vault |
| C2 | Lưu trữ bằng SQLite (hub, state, vault, log, chỉ mục) |
| C3 | Kho tri thức: Markdown trong git, sửa trên nhánh, chưa mã hóa (trước là D1) |
| C4 | Grok Build (trước là Cursor) là tool thứ tư, theo tài liệu `docs.grok.com/build` (trước là D7) |
| C5 | Có leader AI điều phối; hub kiểm luật trong code (W2) |
| C6 | Bảo mật theo zero trust |
| C7 | Secret lỡ dán vào hội thoại được tự lưu vào vault Rust (SC1, SC5 của [ai-sdlc-secrets.md](design/ai-sdlc-secrets.md)) |
| C8 | Repo `c:\Data\ai-sdlc` chỉ dùng git local, chưa có remote |
| C9 | (2026-12-24) Tool của ai-sdlc tự viết bằng Rust, không dùng lại tool hay mã nguồn mở của bên khác, không dùng dịch vụ bên ngoài, mọi thứ chạy và lưu ở máy. Mở rộng C1 cho mọi tool; RS1 và RS2 vẫn giữ |
| C10 | (2026-12-24) Mọi tool có giao diện trên trang `aisdlc console` |
| C11 | (2026-12-24) Mọi thay đổi kết thúc bằng việc cập nhật phần cài đặt và nâng cấp (xem HANDOFF.md) |
| RS1 | Crate Rust chỉ cho SQLite và mã hóa, TLS; mọi phần khác tự viết, kể cả binding Windows |
| RS2 | Engine `sdlc.py` giữ Python; Rust cho các tool mới |
| RS3 | Build và test chỉ trong Docker (`rust/dev.sh`), không cài toolchain lên máy dev (đổi 2026-12-23; trước đó là rustup và Build Tools trên máy) |

**Chốt thêm (owner, 2026-12-23):**

| # | Quyết định |
|---|---|
| D5 | Cài thẳng vào repo; liên kết ngoài repo là tùy chọn |
| D6 | Mười bản thiết kế trong `design/` đã duyệt |
| D8 | Tự học được tạo nhánh và chạy thử bản sửa; không tự mở MR |
| D9 | Bản backup không mã hóa |
| W3–W7 | Theo đề xuất; ngân sách mỗi ngày không đặt mặc định ([ai-sdlc-workers.md](design/ai-sdlc-workers.md) mục 12) |
| — | Bỏ MySQL, Oracle, named pipe |

## 13. Việc còn lại (kiểm lại toàn bộ 2026-12-23)

Đối chiếu từng dòng của mục 1 đến 10 với code. Giai đoạn 2 (guard, các lớp 1 đến 5) và giai đoạn 3 (sandbox hai pha, `sandbox.image`) đã có đủ phần ghi trong roadmap. Cột Loại: **C** làm được bằng code trong Docker; **E** cần môi trường ngoài (Windows thật, tool AI thật, trình duyệt thật); **O** cần owner quyết hoặc làm tay. Status dùng Done, Open, Blocked; Done ghi commit hoặc ngày.

| ID | Việc | Loại | Status |
|---|---|---|---|
| R-01 | Hook tự học chạy bằng binary Rust, không cần `python3` (giai đoạn 0) | C | Done theo cách khác (2026-12-23): engine giữ Python (RS2), `learn enable` chọn tên Python chạy được và `status` báo khi hook không chạy được; máy không có Python nào vẫn không tự học. Port hook sang Rust chỉ làm nếu owner muốn |
| R-02 | Chạy bộ test Python trên Linux và macOS (giai đoạn 0) | E | Done một phần (2026-12-24): bộ test Python chạy trên Linux trong container; mã macOS qua kiểm tra kiểu (`rust/mac-check.sh`). Open: chạy `sh mac-test.sh` trên một máy Mac |
| R-03 | Tạo `main` và tag `v0.5.0`; sửa author của các commit (đang là danh tính tạm) | O | Done một phần (2026-12-24): còn đúng một nhánh `main`. Open: tag và author, chủ dự án làm |
| R-04 | Commit thư mục `rust/vendor/` (110 MB) vào git, hay giữ trong Docker volume | O | Done (2026-12-23): owner đồng ý không commit `rust/vendor/` |
| R-05 | Skill và template: metrics, `/recover-control`, chuẩn logging, recovery, release (giai đoạn 1) | C | Done (2026-12-23): template chuẩn logging, recovery, release note, checklist sau release, scorecard; skill `metrics-ai`, `recover-control-ai`; lệnh `sdlc.py metrics` ([tools.md](tools.md) mục 9) |
| R-06 | Vòng `/quality-review` tối đa 3 vòng; subagent Copilot kiểm với tool thật; installer tự bật guard (M5) | C/E | Done một phần (2026-12-23): vòng review tối đa 3; cài lần đầu tự bật guard, `uninstall` gỡ hook (commit 2e4421c). Open: subagent Copilot cần tool thật |
| R-07 | Tín hiệu tự học 5.1: lời sửa của người (hook prompt), finding của reviewer và `ChangesRequested`, gate fail và guard chặn, comment MR | C | Done (2026-12-24): thêm nhắc bài học khi bị chặn lần thứ hai (cae38bb) và `learn mr` đọc comment GitLab (6d2d3f5). Chưa thử với GitLab thật |
| R-08 | Đưa bài học vào harness 5.2 bước 3 đến 5: nhánh `feature/harness-<mã>`, chạy lại task có và không có bản sửa, người duyệt MR; đo trước (D8) | C | Done (2026-12-23): `learn trial` và `learn fix` (nhánh `feature/harness-<mã>`, chỉ nhận dòng thêm trong file hướng dẫn); người mở MR |
| R-09 | MCP qua HTTP và named pipe (mới có stdio) | C | Done (2026-12-23): `mcp --http`; named pipe bỏ (owner) |
| R-10 | `kb_search` trả kèm commit và trạng thái (`kb_get` đã có commit) | C | Done (2026-12-23): hit có `status` và `commit` khi trang nằm trong git; test với trang có và không có trong git |
| R-11 | Lệnh `commands` theo profile `java-spring` và `python-fastapi`; `sdlc.py run --sandbox` chuyển sang `aisdlc run --sandbox` | C | Done (2026-12-23): `security` = `aisdlc research deps`, `sandbox.image` đề xuất theo profile, `run --sandbox [--image] [--deps]`; 3 test Python mới (chạy trên Windows với `aisdlc` giả) |
| R-12 | Template vận hành: Dockerfile mẫu, runbook, release note, checklist sau release; skill ADR và OpenAPI (giai đoạn 6) | C | Done (2026-12-23): template trong `templates/ops/` cài vào `.ai-sdlc/templates/ops/`; skill `adr-ai`, `api-contract-ai` |
| R-13 | Kiểm chứng giai đoạn 6: `init` trên repo FastAPI và Spring Boot mẫu điền đủ lệnh, `run unit` và `run security` chạy được | C/E | Done một phần (2026-12-24): `sh rust/verify.sh fastapi` và `spring` chạy `init`, `run unit`, `run security` trên project mẫu; sửa được lỗi Spring Boot kiểm 0 dependency mà vẫn đạt. Open: `run --sandbox` cho hai stack, và một project thật |
| R-14 | `aisdlc db`: so sánh schema, MySQL, Oracle | C | Done (2026-12-23): `db diff`; MySQL và Oracle bỏ (owner) |
| R-15 | `aisdlc http`: test hiệu năng đơn giản | C | Done (2026-12-23): `http load`, có ngưỡng p95 và tỉ lệ lỗi, chỉ nhắm vào máy này nếu không có `--allow-remote` |
| R-16 | `aisdlc mock`: ghi lại traffic thật thành mock; mock từ OpenAPI YAML | C | Done (2026-12-23): `mock record` (che secret, bỏ header nhạy cảm) và bộ đọc YAML viết tay cho `from-openapi`. Open: chưa thử với một file OpenAPI thật của một dự án |
| R-17 | `aisdlc env`: tự tải runtime | C | Done một phần (2026-12-23): `env install` (bản ghim sha256, người gõ xác nhận, không chạy file) (021b749). Open: chưa thử với một bản tải thật |
| R-18 | `aisdlc logs`: trang log trên console; gom log qua SSH; thử với Docker thật | C/E | Done một phần (2026-12-24): đọc đúng output `docker logs --timestamps` thật. Open: `logs collect` gọi Docker thật và SSH tới một máy thật |
| R-19 | `aisdlc mail`, `aisdlc fault`, `aisdlc trace` | C | Done (2026-12-23): đã thử với exporter OpenTelemetry chính thức và `smtplib` (`sh rust/verify.sh otlp-mail`); thêm giải mã subject RFC 2047 |
| R-20 | Profiling: thu và lưu kết quả JFR, `cProfile`, `tracemalloc` | C | Done (2026-12-23): `aisdlc profile`; JFR kiểm tay với JDK 21 ([tools.md](tools.md) mục 7) |
| R-21 | Workflow `Workflow-Spike-AI` | C | Done (2026-12-23): workflow và skill `spike-ai`; chưa có lần chạy thật |
| R-22 | M9: nhả lease khi chờ trả lời; ngân sách bằng tiền; planner và spec-writer thật; mức 2 và 3 | C/E | Code xong (2026-12-24): ngân sách tiền theo ngày; mức 2 (`agents serve`, `mcp --connect`, `agents.container`); spec-writer và planner (`agents spec new|show|approve`, `plan_propose`); mức 3 (`agents work`, `templates/ci-gitlab-worker.yml`). Open: chạy với tool AI thật, container worker thật, GitLab thật |
| R-23 | W-07: ba task với integrator thật merge git | C | Done (2026-12-23): test `w07_..._pushed_as_one_feature_branch` chạy ba task, review bằng tool khác, merge git, evidence, push lên remote cục bộ. Phát hiện và sửa: hub tin `done` của integrator mà không kiểm git. Chưa chạy với tool AI thật (R-02) |
| R-24 | Worker thật: Claude Code, Codex, Copilot, Grok Build (cờ lệnh, hook, MCP, rule, skill nạp được) | E | Open: cần máy đã đăng nhập tool; chạy `sh tools-test.sh claude|codex|grok`. Quyền, guard và MCP cho từng tool đã sửa theo tài liệu (e0397fe). Copilot có lệnh mặc định, chỉ trong container hoặc job CI |
| R-25 | Chạy native trên Windows: DPAPI, `winsqlite3`, nhập ẩn, supervisor, TLS; named pipe; Windows Hello | E | Open: mã Windows qua kiểm tra kiểu. Chạy `sh mac-test.sh` bằng Git Bash trên một máy Windows ngoài (owner: không chạy trên máy này) |
| R-26 | Mở console trên trình duyệt thật | E | Open |
| R-27 | M4: chứng minh gọi mạng ngoài bị chặn trong sandbox; hai lần chạy cùng commit cho cùng kết quả | E | Done (2026-12-24): chạy đúng dòng `docker run` mà `--dry-run` in ra: mạng bị chặn, hai lần cho cùng kết quả |
| R-28 | Duyệt 10 bản thiết kế (D6) và các quyết định D5, D8, D9, W3–W7; danh sách license bị chặn mặc định | O | Done một phần (2026-12-23): owner duyệt 10 bản thiết kế, D5, D8, D9, W3–W7. Open: danh sách license bị chặn mặc định vẫn là tạm |
| R-29 | Hook file của worker chỉ chặn công cụ sửa file, lệnh shell vẫn ghi được ra ngoài `paths` | C | Done một phần (2026-12-23): hub từ chối nhận và duyệt nhánh có file ngoài `paths`. Open: lệnh shell vẫn ghi được ra ngoài worktree trên máy chạy worker; chặn được bằng cách chạy worker trong container (mức 2) |

Thứ tự làm các việc loại C: R-10, R-11, R-12, R-13 (giai đoạn 6 là đích "cài vào Java hoặc Python bằng một lệnh"); R-19, R-16, R-14, R-15 (tool dev); R-20, R-21 (research); R-05, R-07, R-08, R-09 (harness); R-22, R-23 (worker); R-01, R-17, R-18.
