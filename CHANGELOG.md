# Changelog

Phiên bản theo `MAJOR.MINOR.PATCH`. Trước 1.0, MINOR có thể đổi định dạng và phần đó được ghi ở mục "Cần làm khi nâng cấp".

## 0.8.0 - 2026-12-24

### Thêm
- 66 công cụ mới, chia 11 nhóm: Git, file, chất lượng mã, API, database, hạ tầng, bảo mật, dữ liệu, văn bản, thời gian và mạng, log và trace. Dùng được từ trang **Công cụ**, từ `aisdlc tool` và qua MCP (tổng 86 tool cho AI). Chỉ đọc hoặc tính toán, chạy trên máy, che chuỗi giống secret. Danh sách ở [docs/tools.md mục 7](docs/tools.md#7-tool-dev-local-và-research).
- `aisdlc tool list|help TÊN|TÊN key=value`.
- Mọi trang và mọi công cụ trên console có giải thích: trang để làm gì, cách dùng, thuật ngữ. Công cụ có nút **Điền ví dụ**.
- Trang **Công cụ** có ô tìm kiếm và các nhóm.

### Thay đổi
- Console thiết kế lại: menu bên trái theo nhóm (cửa sổ hẹp thì thu thành cột icon), trang Tổng quan có số liệu, biểu đồ việc theo trạng thái, hoạt động 14 ngày, công cụ theo nhóm, việc nên làm tiếp và việc vừa diễn ra; bảng việc, kho công cụ, trang đăng nhập làm mới; theo chế độ sáng hoặc tối của máy. Vẫn không có JavaScript.
- Bỏ các form cũ `json get`, `json diff`, `kit`, `changelog`, `test-report flaky` trên web, vì công cụ mới làm cùng việc và không hỏi PIN. Lệnh dòng lệnh giữ nguyên.

### Sửa
- `aisdlc db diff` giữa hai engine khác nhau mà thiếu `--ignore-types` giờ từ chối ngay, trước khi đọc secret hay kết nối.
- Unit test Rust không còn đọc vault hay ghi audit log thật trong `~/.ai-sdlc`. Trước đây `cargo test` có thể treo trên Mac vì chờ hộp thoại Keychain.

### Cần làm khi nâng cấp
- Chạy `upgrade <project>` như thường. Trên Windows thêm `--tools build`.
- Khởi động lại tool AI và `aisdlc console` đang chạy để thấy công cụ mới. Số tool MCP tăng từ 20 lên 86, nên tool AI tốn thêm context cho danh sách này.

## 0.7.0 - 2026-12-24

### Thêm
- Bảng việc tự viết, kiểu Jira: epic, story, task, bug, sprint, bình luận, lịch sử (`aisdlc issue`, trang **Bảng việc**, `.ai-sdlc/tracker.db`). Từ một issue giao được cho AI worker (tạo task nháp, hỏi PIN). Chỉ người đặt được `done`.
- Công cụ mới, chạy hoàn toàn trên máy: `code outline|symbols|stats|todo`, `changelog`, `sbom`, `test-report` và `flaky`, `json get|diff|check`, `kit`, `wait`, `fake`.
- Giao diện cho công cụ trên `aisdlc console`: trang **Công cụ** (form cho từng tool), **Dịch vụ** (bật, tắt mock, máy nhận mail, trace, proxy lỗi, gom log) và **Cấu hình** (sửa file của `http`, `mock`, `env`, `db`).
- Kho tri thức: tìm kiếm, liên kết ngược, lịch sử từ git và mẫu trang (ADR, runbook, biên bản họp, hướng dẫn).
- 9 tool MCP cho AI worker, tổng 20: `issue_list`, `issue_get`, `issue_create`, `issue_update`, `issue_comment`, `code_outline`, `symbol_find`, `test_report`, `json_check`.
- Trình cài đặt và `status` báo khi `aisdlc` trên máy cũ hơn nguồn.
- `backup` mang theo `.ai-sdlc/tracker.db`.

### Thay đổi
- `aisdlc` và nguồn dùng chung một số phiên bản (`VERSION`, `rust/Cargo.toml`).
- `upgrade` tự build lại `aisdlc` khi project đang nối guard hoặc MCP, bản trên máy cũ hơn và máy có `cargo` (macOS, Linux). Giữ bản cũ thì thêm `--tools path`. Windows chỉ cảnh báo.
- `aisdlc http send` in thêm header và body của response, secret được che.

### Sửa
- Console dùng được trên trình duyệt thật: trước đây mọi form, kể cả đăng nhập, bị từ chối "nguồn gốc sai" vì header `Referrer-Policy: no-referrer` làm trình duyệt gửi `Origin: null`.
- `.ai-sdlc/.gitignore` không còn bỏ sót `state.db` khi một tool khác đã tạo file này trước.
- `gate` không còn bỏ sót một lần sửa giữ nguyên kích thước file, làm ngay sau lần ghi index của git: trước đây bằng chứng cũ vẫn được coi là còn hiệu lực.
- Test `a_worker_starts_in_its_own_worktree…` hỏng trên Mac: leader và worker giả ghi cùng một file. Cấp quyền không sai; test nay kiểm thêm là worker không thấy token của leader.
- Test không còn chạy `cargo` hay `aisdlc` của máy (trước đây có thể build thật, hoặc tải image và chạy container).

### Cần làm khi nâng cấp
- Chạy `upgrade <project>` như thường. Trên Windows thêm `--tools build`.

## 0.6.0 - 2026-12-24

### Thêm
- Gợi ý theo ngữ cảnh: `sdlc.py tips` cho biết nên làm gì tiếp theo tình trạng project, `tips --all` liệt kê khi nào dùng skill nào, `tips --json` cho chương trình khác. Claude Code hiện gợi ý lúc mở phiên và khi câu bạn gõ khớp một skill; mỗi gợi ý một lần, tắt bằng `tips off` ([docs/tips.md](docs/tips.md)).
- Ngôn ngữ Swift: 5 tiêu chí, category `SWF` và `APL` với 27 lỗi cần soi.
- Tự nhận diện ngôn ngữ từ file mã nguồn khi project không có file build quen thuộc; `--profiles auto` và lệnh `sdlc.py profiles`.
- `--no-mcp`.

### Thay đổi
- Câu hỏi về harness nêu mỗi công cụ được gì và tên 15 đội làm sẵn; chỉ hỏi về các đội này khi chọn Copilot.
- Câu hỏi về `aisdlc` liệt kê các công cụ bên trong và cho chọn nối guard, MCP hay cả hai.
- Tài liệu: guard chặn gì, chỉnh luật bằng `.ai-sdlc/policy/policy.json` và giới hạn ([docs/tools.md](docs/tools.md) mục 4).

### Sửa
- Trình cài đặt im lặng bỏ qua câu hỏi về `aisdlc` khi `~/.cargo/bin` không nằm trên `PATH`. Nay nó tự tìm `cargo` ở đó; thật sự thiếu Rust thì nói rõ.
- Test không còn phụ thuộc máy có sẵn công cụ AI nào.
- Guard: AI đứng ở thư mục con không còn sửa được `.claude/settings.json` và các file bảo vệ khác của project, và `policy.json` có tác dụng ở mọi thư mục con. AI không tạo được policy mới trong thư mục con.
- Guard: `delete_roots` có tác dụng với mọi độ dài đường dẫn; không xóa được chính thư mục đó hay thư mục chứa project.

### Cần làm khi nâng cấp
- Đã cài `aisdlc` thì build lại để có bản sửa guard: chạy lại `install <project> --tools build`.
- `generated/` có thêm file. Tạo lại báo cáo review nếu project khai thêm `swift`.

## 0.5.0 - 2026-12-24

### Thêm
- `sdlc.py install <project> [all|default]`: một lệnh cho cả cài mới và nâng cấp, trên macOS, Linux và Windows; `install.sh`, `install.ps1` gọi lệnh này. `--tools build` build `aisdlc` bằng cargo; gói `all` nối guard và MCP cho mọi công cụ AI, nâng cấp làm mới các mục đã nối.
- `sdlc.py backup` và `sdlc.py restore`: một file zip có `manifest.json` (sha256 từng file) mang bài học, memory, sổ nợ và cấu hình sang máy hay project khác. Restore kiểm hash trước khi ghi, từ chối đường dẫn ra ngoài project, có `--dry-run`, chỉ thay file khác khi có `--replace` (bản cũ chép vào `.ai-sdlc/backup/`). Vault và `hub.key` không bao giờ nằm trong backup. Bài học mang sang project khác (`--only lessons`) vào ở trạng thái `needs-review`.
- `rust/`: công cụ Rust `aisdlc` (vault, guard, sandbox, policy engine, hub, MCP). Build và test bằng `rust/dev.sh` trong Docker, hoặc build khi cài bằng `--tools build`.
- `sdlc.py gate run|stamp-review|status`: bằng chứng check và review gắn với fingerprint của code, hết hạn khi code đổi ([docs/tools.md](docs/tools.md)).
- `sdlc.py init <thư-mục> --linked <repo>`: context nằm ngoài repo, repo chỉ được đọc.
- Grok Build là công cụ thứ tư (`--providers grok`, nhận cả `cursor`): rule `.cursor/rules/ai-sdlc.mdc`, skill dùng chung `.agents/skills/`.
- Sáu subagent review (architect, code-reviewer, integration, performance, security, risk-qa) viết một lần ở `templates/agents/`, sinh cho Claude Code, Codex, Copilot và Grok Build. Mẫu CI GitLab `templates/ci-gitlab.yml`.
- `sdlc.py guard enable|disable|status` và `sdlc.py mcp enable|disable|status`: nối binary `aisdlc` vào hook và danh sách MCP của từng công cụ, chỉ động tới mục của ai-sdlc.
- `aisdlc mcp` (9 tool: tra cứu bài học và kho tri thức, đề xuất bài học và trang, ghi lỗi, review plan, gate) và `aisdlc hub` (chỉ mục FTS5 trong `state.db`).
- `aisdlc identity init`, `aisdlc console`, `aisdlc kb serve`, `aisdlc hub stop`: trang web local (không JavaScript) xem audit và kiểm chuỗi hash, duyệt bài học, xem và sửa kho tri thức (mỗi lần sửa là một nhánh `kb/*` với một commit), nhận đề xuất của agent. Đăng nhập bằng PIN, phiên 8 giờ, việc nhạy cảm hỏi lại PIN ([docs/tools.md](docs/tools.md) mục 6).
- Tool dev local trong `aisdlc`: `env` (profile, secret từ vault, kiểm phiên bản runtime), `http` (collection trong git, assert, nhập Postman), `mock` (mock HTTP, kịch bản nhiều bước, forward, OpenAPI), `db` (SQLite, PostgreSQL, chỉ đọc mặc định), `logs` (gom log container, `trace_id`, nhóm lỗi), `bench`, `research code`; MCP thêm `code_search` và `db_query`. Chưa có TLS ([docs/tools.md](docs/tools.md) mục 7).
- Leader và worker agent (`aisdlc agents`, `aisdlc console`): hub SQLite với bộ luật trong code (một task một worker, lease, chồng đường dẫn, evidence ký cho đúng commit, câu hỏi leo thang, lịch làm việc, báo cáo theo giờ), launcher (git worktree, tiến trình headless, token theo task, dừng và khởi lại leader), 12 tool MCP chỉ có khi phiên mang token, hook file giới hạn ghi theo `paths` của token, `run --sandbox --task` ghi evidence. Chưa chạy với tool AI thật ([docs/tools.md](docs/tools.md) mục 8).
- TLS trong `aisdlc` (`rustls` + `ring`): `https://` cho `http`, `mock` forward và `research`; PostgreSQL qua TLS (`sslmode: verify-full`, mặc định trừ localhost; `sslrootcert`); chứng chỉ và tên máy chủ luôn được kiểm, `AISDLC_CA_FILE` thêm CA nội bộ. `research docs` (bản chụp tài liệu lên nhánh `kb/research-...`) và `research deps` (tra osv.dev cho `Cargo.lock`, `poetry.lock`, `package-lock.json`, `pom.xml`, `requirements.txt`). Build `--no-default-features` bỏ TLS.
- `research deps --licenses [--deny-license A,B]`: license từng phiên bản từ deps.dev, thoát 1 khi gặp license trong danh sách chặn (mặc định `GPL-2.0, GPL-3.0, AGPL-3.0, SSPL-1.0`, tạm, chủ dự án quyết định); không tìm thấy license thì in `license unknown`.
- `aisdlc agents pause|unpause` (và nút trên trang Worker): không task nào được nhận hay khởi chạy, worker đang chạy làm nốt. Khác `stop`, không kill.
- `aisdlc agents agent pause|run ID` (nút Tạm dừng / Cho chạy): một worker giữ lease và tiến trình nhưng không nộp, không hỏi, không sửa file (hook từ chối); thời gian tạm dừng không tính vào giới hạn thời gian của task.
- Tool MCP `review_request` (tool thứ 13 của hub): tạo lại review cho task `InReview` khi review cũ đã mất; có giới hạn số lần.
- `kb_get` thêm commit cuối của trang khi trang nằm trong git.
- `kb_search` trả thêm `commit` cho trang nằm trong git.
- `sdlc.py run --sandbox [--image] [--deps]`; `init` điền thêm lệnh `security` (`aisdlc research deps`) và đề xuất `sandbox.image` theo profile Java và Python; 9 template vận hành trong `.ai-sdlc/templates/ops/` (Dockerfile Python và Java, runbook, release note, checklist sau release, recovery, chuẩn logging, ADR, OpenAPI trước).
- `aisdlc db diff` (so sánh schema hai kết nối), `aisdlc http load` (độ trễ và lỗi, mặc định chỉ nhắm vào máy này), `aisdlc mock record` (ghi traffic thật thành mock, che secret), `mock from-openapi` đọc được YAML.
- Hub kiểm task `integrate` trên git (đủ commit đã review, không đổi sau review, không file ngoài phạm vi, evidence cho commit đã gộp) và chặn push khi nhánh đổi sau lần kiểm; commit worker báo phải là đầu nhánh.
- `ask` có `wait: true`: worker nhả task trong lúc chờ trả lời. Sửa lỗi: tiến trình còn treo sau khi đã nộp bài không còn bị tính là quá giờ.
- macOS: khóa của vault nằm trong Keychain; guard chặn lệnh đọc Keychain.
- Cài lần đầu tự bật guard khi có `aisdlc` (`--no-guard` để bỏ); `uninstall` gỡ hook và mục MCP.
- `learn fix`, `learn mr` (comment MR GitLab), nhắc bài học khi bị chặn lần thứ hai.
- `aisdlc env install` (bản ghim sha256, người xác nhận), `agents.daily_budget_usd`.
- Worker: quyền theo vai cho Claude Code, Codex, Grok Build; tool `task_commit`, `task_test`; chạy trong container với `agents serve` và `mcp --connect` (mTLS); `tools-test.sh`.
- Spec-writer và planner: `aisdlc agents spec new|show|approve`, `task reject`, tool `plan_propose`; người duyệt spec và từng task, trả lại kèm lý do trên CLI hoặc console.
- Worker chạy trong job CI (mức 3): `agents.runner: "ci"`, `aisdlc agents runner-token`, `aisdlc agents work`, mẫu `templates/ci-gitlab-worker.yml`. Hub kiểm từng commit nhận về.
- Lệnh mặc định cho Copilot CLI, chỉ trong container hoặc job CI.
- Sửa lỗi: worker tự chọn được lệnh test khi ghi evidence; `research deps` báo đạt khi không kiểm được gì; một lỗ hổng bị liệt kê hai lần; mọi lỗi đều mang chữ `sqlite:`.
- Sửa lỗi: file backup hỏng phần dữ liệu nén giờ báo lỗi rõ ràng thay vì traceback.
- `sdlc.py learn trial`: chạy task mẫu có và không có bản sửa harness, chỉ đề nghị giữ khi có task tốt lên và không task nào kém đi. `learn enable` chọn tên Python chạy được trên máy; `status` báo hook đang im lặng.
- `aisdlc logs collect --ssh user@host` và trang Log trên console.
- `aisdlc mcp --http PORT`: MCP qua HTTP trên loopback với key sinh mỗi lần chạy; `aisdlc db diff` so thêm khóa chính, index, khóa ngoại.
- `aisdlc mail` (SMTP giả), `aisdlc fault` (proxy TCP chèn lỗi), `aisdlc trace` (nhận OTLP JSON và protobuf, waterfall theo `trace_id`).
- `aisdlc profile run|list|show` (`cProfile`, `tracemalloc`, JFR; kết quả theo commit), `sdlc.py metrics` (số liệu giao hàng từ git), 6 skill mới (`spike-ai`, `recover-control-ai`, `metrics-ai`, `adr-ai`, `api-contract-ai`, `quality-review-ai`), workflow `Workflow-Spike-AI`, template `scorecard.md`.
- `rust/vendor.sh`: chép 69 crate vào Docker volume và build offline từ bản chép (RS1).
- `sdlc.py learn record` và `learn add --propose`.
- `sdlc.py backup --with-incidents` kèm bản chụp nhất quán của `state.db` (`VACUUM INTO`).

### Thay đổi
- Lỗi thô và bộ đếm của tự học chuyển từ file JSON sang SQLite `.ai-sdlc/state.db` (WAL, ghi trong giao dịch): 10 hook chạy song song không mất bản ghi. File cũ được nhập một lần.
- Trình cài đặt mặc định hỏi từng phần một (ngôn ngữ, công cụ AI, harness, tự học, tiết kiệm token, kiểm tra trên GitHub) thay vì hỏi một câu chính rồi chọn gói. Bỏ qua hỏi vẫn được bằng `--preset all|default` hoặc `--yes`.
- Category review `CON` (Đồng thời) đổi thành `CNC`, check `CON-01`..`CON-11` thành `CNC-01`..`CNC-11`. `CON.md` là tên thiết bị dành riêng của Windows: git từ chối file `generated/review/CON.md`. `check-definitions` chặn mọi tên dành riêng.

### Sửa
- Worker, sau ba lượt review bảo mật: hub kiểm từng commit nhận từ job CI trong chỗ riêng, có giới hạn dung lượng, bộ nhớ và thời gian; `stop` và tạm dừng chặn cả lúc ghi nhánh; người duyệt thấy đúng văn bản spec mà worker đọc (không định dạng, không ký tự vô hình), và không duyệt nhầm bản đã đổi; tên file cũng được quét credential.
- `aisdlc`: vài mẫu dò credential và trình hiển thị Markdown chạy rất chậm trên văn bản dài lặp lại; nay thời gian tăng tuyến tính.
- Cài đặt: `install.sh` chưa có quyền chạy trong git; mỗi lần `upgrade` đảo thứ tự hook trong `.claude/settings.json`; Windows không nhận ra `aisdlc.EXE`; mục MCP trong `.codex/config.toml` bị coi là sửa tay; lệnh kiểm tra kiểu `./gradlew` hay `cd 'a b'` không chạy trên Windows.
- Worker: review trả `changes` thì implementer của vòng làm lại không biết phải sửa gì (hub chỉ đếm finding rồi bỏ). Finding nay được lưu và in trong `handoff`.
- Worker: nhánh của task sửa file ngoài `paths` (qua lệnh shell) vẫn được nhận. Hub nay so diff của nhánh lúc nộp và lúc duyệt.
- Tự học: hook `UserPromptSubmit` nhắc AI khi người dùng sửa cách làm; AI phải hỏi người trước khi ghi bài học. Nội dung prompt không được lưu. Project đã cài cần `sdlc.py learn enable` để thêm hook này.
- `aisdlc`: ghi audit log từ nhiều tiến trình cùng lúc làm đứt chuỗi hash (hai dòng cùng nhận một dòng trước). Đọc hash cuối và ghi dòng mới nay nằm trong một giao dịch `BEGIN IMMEDIATE`; thời gian chờ khóa SQLite tăng từ 5 lên 30 giây.
- Windows: lệnh chạy không có người (test, agent, CI) không còn bị hỏi rồi dừng với "Đã dừng, chưa ghi gì". `NUL` cũng trả `isatty()`, nên chỉ coi là có người khi cả stdin và stdout là terminal.
- Hook tự học luôn thoát 0. Trước đây thiếu `scripts/sdlc.py` hoặc `sdlc.py` cũ không có `learn hook` làm Python thoát 2, và Claude Code coi đó là hook Stop chặn agent kết thúc. Hook chạy Python ở chế độ `-I`, nên file của project như `json.py` không che được thư viện chuẩn.
- Thư mục nguồn không có git (giải nén từ file nén): cache của editor (`.mypy_cache`, `.pytest_cache`, `.ruff_cache`) không còn chặn cài đặt.
- Repo nguồn có `.gitattributes` (`eol=lf`): clone trên Windows không làm `install.sh` thành CRLF.

### Cần làm khi nâng cấp
- Báo cáo review cũ có `check_id` `CON-xx` cần tạo lại với `CNC-xx`.
- Chạy `upgrade` để hook tự học trong `.claude/settings.json` được thay bằng bản mới.

## 0.4.0 - 2026-12-18

### Thêm
- Trình cài đặt hỏi bằng lời dễ hiểu: một câu chính (Đầy đủ, Gọn, Tự chọn), nhấn Enter là chọn đầy đủ, gõ sai thì hỏi lại. Chạy `install.sh` không tham số là đủ.
- Gặp file trùng, thiếu git hoặc project đã cài thì hỏi cách xử lý ngay tại chỗ.
- `status` và cuối lệnh cài in bảng kiểm tra từng phần, kèm kết luận đủ, đúng như đã chọn, hay chưa ổn.
- `status` phát hiện cả hook tự học, hướng dẫn tiết kiệm token và luật chặn đọc file bị mất.
- `upgrade --preset all` bổ sung mọi phần còn thiếu bằng một lệnh.

### Sửa
- Chỉ ghi `.claude/settings.json` khi project dùng Claude Code.
- Cách cài công cụ ngoài có tên gói và phiên bản cụ thể.

## 0.3.0 - 2026-12-18

### Thêm
- `uninstall`: gỡ phần ai-sdlc đã cài, giữ dữ liệu của project; `--purge` xóa hết và cần xác nhận bằng tên project.
- `install.sh`, `install.ps1` và `init --preset default|all`: cài bằng một lệnh, không hỏi, không cần AI. `presets` in nội dung từng gói; cuối lệnh báo phần nào chưa gồm.
- Tự học từ lỗi theo mô hình Google Harness²: lệnh `learn`, hook Claude Code, skill `experience-learning-ai`.
- Hỗ trợ Claude, Codex, Copilot (`--providers`) và harness kèm sẵn của revfactory và drvoss (`--harness`).
- Lệnh build/test được đọc từ file build khi cài.
- [Tài liệu bảo mật](docs/security.md).

### Bảo mật
- Lệnh cài, `generate` và `token-options` không còn ghi qua symlink đặt sẵn trong project, kể cả ở file tạm.
- `project.json` và `install.json` bị sửa không còn làm mất luật `deny` của người dùng hay xóa file ngoài phạm vi ai-sdlc.
- `run` chỉ nhận lệnh đã khai trong `project.json` khi không có terminal, để không thành đường vòng qua quyền của agent.
- File trong `scripts/` của project không che được thư viện chuẩn; git không chạy `core.fsmonitor` của repo.
- Nguồn từ xa phải do người xác nhận trong terminal trước khi chạy code.
- Log của `run` chỉ chủ sở hữu đọc được; ký tự điều khiển trong tên file và log bị lọc khi in.
- Luật chặn đọc `.env` áp cho mọi thư mục con; CI ghim action theo commit SHA và không giữ credential.

### Cần làm khi nâng cấp
- Khai lệnh trong `project.json` `commands` để dùng `run unit`, `run build`. Lệnh chưa khai thì chạy trực tiếp.

## 0.2.0 - 2026-12-18

### Thêm
- Lệnh `init`, `upgrade`, `status`, `version` và bảng phân phối `.ai-sdlc/distribution.json`.
- Danh mục lỗi review theo category, lệnh `review-plan`, skill `code-review-ai`, bước `code-review` trong `Workflow-PostImplementation-AI`.
- Lựa chọn tiết kiệm token (`token-options`) và lệnh `run` rút gọn output.
- Profile `c-cpp`.

### Sửa
- `check` bỏ qua `.DS_Store` trong `generated/`.
- `review-plan` chạy được khi repo chưa có commit.

### Cần làm khi nâng cấp
- Báo cáo review phải có `review_coverage`; mỗi finding phải có `check_id`, `location`, `summary`, `failure_scenario`. Báo cáo cũ cần tạo lại.

## 0.1.0 - 2026-10-07

- Baseline đầu tiên: catalog 12 gate, 6 profile, workflows, 12 skill, kiểm tra cấu trúc. Cài bằng cách chép tay.
