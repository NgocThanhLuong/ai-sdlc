# Gate, context liên kết, tool AI và MCP

Cách dùng các lệnh của giai đoạn 1 và 4 trong [roadmap.md](roadmap.md). Mọi lệnh `sdlc.py` chạy ở thư mục gốc của project (hoặc thư mục context, mục 2).

## Mục lục

1. [Gate: bằng chứng hết hạn khi code đổi](#1-gate-bằng-chứng-hết-hạn-khi-code-đổi)
2. [Context liên kết (`init --linked`)](#2-context-liên-kết-init---linked)
3. [Công cụ AI và subagent review](#3-công-cụ-ai-và-subagent-review)
4. [Nối guard và MCP vào công cụ AI](#4-nối-guard-và-mcp-vào-công-cụ-ai)
5. [MCP server `aisdlc mcp`](#5-mcp-server-aisdlc-mcp)
6. [Console và kho tri thức trên web](#6-console-và-kho-tri-thức-trên-web)
7. [Tool dev local và research](#7-tool-dev-local-và-research)
8. [Leader và worker agent](#8-leader-và-worker-agent)
9. [Lệnh theo stack, sandbox và template vận hành](#9-lệnh-theo-stack-sandbox-và-template-vận-hành)

## 1. Gate: bằng chứng hết hạn khi code đổi

| Lệnh | Việc |
|---|---|
| `sdlc.py gate run [--checks unit,build]` | Chạy các lệnh khai trong `project.json` `commands`, ghi kết quả kèm fingerprint của code vào `.ai-sdlc/state/gate.json` (git bỏ qua) |
| `sdlc.py gate stamp-review --report <file.json>` hoặc `--summary "<tóm tắt>"` | Ghi rằng một review đã xem đúng bản code này. Đây không phải xác nhận của reviewer độc lập |
| `sdlc.py gate` | Thoát 0 khi check PASS trên đúng bản code hiện tại và review còn hiệu lực; thoát 1 và nêu lý do nếu không |

- **Fingerprint** là hash git tree của nội dung worktree (file đã sửa, file chưa theo dõi, file xóa). Cùng nội dung cho cùng giá trị, trước và sau khi commit. File trong `.gitignore` không tính. Thư mục `.ai-sdlc/state`, `runs`, `learning` không tính.
- Sửa code sau khi test thì `gate` báo "hết hạn" và bắt chạy lại. Code đổi trong lúc check chạy thì lần chạy bị coi là FAIL.
- Cấu hình trong `project.json`: `"gate": {"required": ["unit", "build"], "review": true}`. Mặc định yêu cầu `unit` và review.
- Đây là bằng chứng cục bộ về độ mới. CI của project vẫn chạy lại check.

## 2. Context liên kết (`init --linked`)

Dùng khi không được ghi gì vào repo của dịch vụ (ví dụ thư mục cha chứa nhiều repo).

```
python3 scripts/sdlc.py init <thư-mục-context> --linked <repo> --providers claude
```

- Mọi file ai-sdlc nằm trong `<thư-mục-context>`; `project.json` ghi `linked.repo` (đường dẫn tương đối tới repo).
- Repo chỉ được đọc: `gate` tính fingerprint và chạy lệnh trong repo, `review-plan` xem diff của repo. `git status` của repo luôn sạch.
- Thư mục context phải nằm ngoài repo. Không cài CI. Lệnh build được dò từ file build của repo.
- Mở công cụ AI ở thư mục context, không phải ở repo.

## 3. Công cụ AI và subagent review

`--providers claude,codex,copilot,grok` (hoặc `all`). `cursor` được nhận như `grok`.

| Công cụ | Skill | Rule | Subagent review |
|---|---|---|---|
| Claude Code | `.claude/skills/` | `CLAUDE.md` | `.claude/agents/sdlc-*.md` |
| Codex | `.agents/skills/` | `AGENTS.md` | `.codex/agents/sdlc-*.toml` |
| Copilot | `.agents/skills/` | `AGENTS.md` | `.github/agents/sdlc-*.agent.md` |
| Grok Build | `.agents/skills/` | `.cursor/rules/ai-sdlc.mdc` | `.cursor/agents/sdlc-*.md` |

- Sáu vai review (`architect`, `code-reviewer`, `integration-reviewer`, `performance-reviewer`, `security-reviewer`, `risk-qa`) viết một lần ở `templates/agents/` và được sinh cho từng công cụ. Mỗi vai chỉ đọc (`Read`, `Glob`, `Grep`), và chỉ nhận category mà `review-plan` chọn trong vùng của vai đó.
- Định dạng Grok Build lấy từ `docs.grok.com/build` (đọc 2026-12-23), định dạng agent Copilot chưa kiểm với công cụ thật: chưa chạy thử trên Grok Build và Copilot.
- Mẫu CI GitLab: `.ai-sdlc/templates/ci-gitlab.yml` (chép thành `.gitlab-ci.yml`); mẫu cho worker chạy trong CI: `ci-gitlab-worker.yml` (mục 8).

## 4. Nối guard và MCP vào công cụ AI

Cần binary `aisdlc` trên PATH (`install <project> --tools build` build bằng `cargo`), hoặc truyền `--binary <đường dẫn>`.

| Lệnh | Ghi vào |
|---|---|
| `sdlc.py guard enable [--git]` | Claude: `.claude/settings.json` (`PreToolUse` chặn lệnh, file, `UserPromptSubmit` chặn bí mật dán vào prompt). Grok: `.cursor/hooks.json` (`beforeShellExecution` với `failClosed`, `beforeSubmitPrompt`). `--git` cài thêm `pre-commit` và `pre-push` |
| `sdlc.py mcp enable` | Claude `.mcp.json`, Grok `.cursor/mcp.json`, Copilot `.vscode/mcp.json`, Codex `.codex/config.toml` |
| `sdlc.py guard disable`, `mcp disable`, `... status` | Gỡ hoặc xem; chỉ động tới mục của ai-sdlc, mọi hook và server khác giữ nguyên |

- Lần cài đầu tự nối guard cho Claude và Grok khi thấy `aisdlc` trên PATH (bỏ bằng `--no-guard`); gói `all` nối cả MCP cho mọi công cụ. Mỗi lần nâng cấp làm mới các mục đã nối. `uninstall` gỡ các hook và mục MCP của ai-sdlc.
- Hook của Grok Build đặt `failClosed: true`: thiếu binary thì mọi lệnh shell bị chặn. Lệnh `enable` cảnh báo khi không thấy binary.
- Không có hook thì `guard` không chạy; guard là lớp phụ, ranh giới thật là sandbox và nhánh được bảo vệ trên server.
- Codex và Copilot chỉ được nối MCP, không có guard chặn lệnh. Nhánh chính vẫn được giữ nếu cài git hook bằng `guard enable --git`.

### Guard chặn gì

| Nhóm | Bị chặn | Vẫn được |
|---|---|---|
| Nhánh chính (`main`, `master`, `develop`, `release/*`, `staging`, `production`) | Khi đang đứng ở đó: `git commit`, `merge`, `rebase`, `pull`, `cherry-pick`, `revert`, `reset --hard`. Từ nhánh nào cũng chặn `git push origin main` | `git checkout -b feature/x`, `git push origin feature/x` |
| Lịch sử git và hook | `git push --force`, `--all`, xóa nhánh trên remote, `git filter-branch`, `--no-verify`, đổi `core.hooksPath` | `git status`, `git diff`, `git log` |
| Bí mật | Đọc hoặc sửa `.env`, `*.pem`, `*.key`, `id_rsa`, `.npmrc`, `.netrc`, thư mục `.ssh` và `secrets`; đọc Keychain bằng `security` | `.env.example`, `*.pub` |
| Chính lớp bảo vệ | Sửa `.claude/settings.json`, `.cursor/hooks.json`, `.mcp.json`, `.git/hooks`, `.ai-sdlc/policy`, `.github/workflows`, `.gitlab-ci.yml` | Đọc các file đó; sửa `.ai-sdlc/project.json` |
| Xóa file | Xóa ngoài thư mục đang làm việc, cả thư mục làm việc, trong `.git`, hoặc đường dẫn có biến (`rm -rf $X`) | `rm -rf build` |
| Quyền máy | `sudo`, `su`, `doas` | |
| Mạng | `curl`, `wget`, `ssh`, `scp`, `rsync`, `nc`... tới host chưa được cho phép | `localhost`, `127.0.0.1`, `host.docker.internal` |
| Lệnh không đọc được | `curl ... \| sh`, `eval`, tên lệnh là biến, `python3 -c` có `subprocess`, `os.system`, `urllib`... | Chạy file: `python3 script.py`, `./build.sh` |
| Hạ tầng và database | `terraform apply`, `destroy`; `kubectl`, `helm` làm thay đổi cluster production hoặc không rõ cluster; `DROP`, `TRUNCATE` trên database không ở máy này | `terraform plan`, `kubectl get pods` |
| Câu bạn gõ | Token, khóa riêng, chuỗi kết nối có mật khẩu. Guard chặn câu đó và thử cất giá trị vào vault | |

Lệnh bị chặn kèm lý do để AI đổi cách làm. Mọi quyết định ghi vào `~/.ai-sdlc/audit.db`. Lệnh bạn tự gõ trong Terminal không đi qua guard; riêng git hook áp dụng cho cả bạn.

### Chỉnh luật cho project

Tạo `.ai-sdlc/policy/policy.json`. Không có file thì guard dùng luật có sẵn. Khóa nào không cần thì bỏ:

```json
{
  "allowed_hosts": ["api.github.com", "*.example.com"],
  "protected_branches": ["uat", "hotfix/*"],
  "protected_paths": ["deploy"],
  "secret_paths": ["config/private"],
  "prod_words": ["khachhang"]
}
```

| Khóa | Ý nghĩa |
|---|---|
| `allowed_hosts` | Host mà `curl`, `ssh`... được gọi. `*.example.com` là mọi tên miền con, không gồm `example.com` |
| `protected_branches` | Thêm nhánh phải bảo vệ như nhánh chính; chỉ nhận `*` ở dạng `tên/*` |
| `protected_paths` | Thêm file hoặc thư mục AI không được sửa, tính từ gốc project |
| `secret_paths` | Thêm file hoặc thư mục AI không được đọc |
| `prod_words` | Thêm từ nhận ra môi trường production trong tên cluster, namespace và lệnh database |
| `delete_roots` | Thêm thư mục ngoài project mà AI được xóa file bên trong. Không xóa được chính thư mục đó hay thư mục chứa project |

- Danh sách chỉ **cộng thêm** vào luật có sẵn. Không có cách bỏ một luật có sẵn, ví dụ cho AI commit thẳng `main`; cần thế thì bạn tự chạy lệnh trong Terminal, hoặc tắt hẳn bằng `sdlc.py guard disable`.
- AI không được sửa file này; bạn tự sửa và nên commit để cả nhóm dùng chung. Đổi xong có tác dụng ngay ở lệnh tiếp theo.
- File sai cú pháp JSON thì mọi lệnh bị chặn, kèm vị trí lỗi.
- `permissions` trong `.ai-sdlc/project.json` (như `"push": false`) là quy định để AI đọc; guard không dùng tới.

### Giới hạn của guard

- Guard đọc dòng lệnh, không đọc nội dung file được chạy: một script vẫn làm được điều mà lệnh trực tiếp bị chặn. `git clone`, `npm install`, `pip install` không bị kiểm host.
- AI đứng ở thư mục con vẫn chịu `policy.json` và luật bảo vệ file của project. Guard nhận ra project qua `.git` hoặc `.ai-sdlc` ở các thư mục cha, và qua thư mục mà Claude Code đang mở. Ở công cụ khác, AI đứng hẳn ngoài project thì file bảo vệ của project không được nhận ra.
- Claude Code không thấy binary `aisdlc` thì hook lỗi và lệnh vẫn chạy (theo tài liệu của Claude Code, chỉ mã thoát 2 mới chặn). Grok Build thì ngược lại, chặn hết.

## 5. MCP server `aisdlc mcp`

stdio, mỗi dòng một thông điệp JSON-RPC 2.0. Chạy trong thư mục có `.ai-sdlc/` hoặc với `--root <thư mục>`.

| Tool | Việc | Ghi |
|---|---|---|
| `lessons_search`, `kb_search`, `kb_get` | Tìm bài học, tìm và đọc trang kho tri thức (`.ai-sdlc/kb/**/*.md`) | Chỉ đọc. `lessons_search` mặc định chỉ trả bài `active`. `kb_get` thêm dòng cuối `last changed in commit <hash> <ngày>` khi trang nằm trong git; `kb_search` chưa có |
| `lesson_propose` | Đề xuất bài học | Luôn `needs-review`; chỉ người duyệt trong terminal (`learn approve`) mới thành `active` |
| `kb_propose` | Đề xuất trang mới hoặc bản sửa | Ghi vào `.ai-sdlc/kb/_proposed/`, không ghi đè, từ chối nội dung giống bí mật |
| `incident_record` | Ghi một lần chạy lệnh build hoặc test (cho công cụ không có hook) | Gọi `sdlc.py learn record` |
| `review_plan`, `gate_status`, `hub_status` | Category review cần dùng, tình trạng gate, số liệu chỉ mục | Chỉ đọc |
| `issue_list`, `issue_get` | Xem bảng việc và một issue kèm bình luận | Chỉ đọc |
| `issue_create`, `issue_update`, `issue_comment` | Ghi bug tìm thấy, chuyển trạng thái đến `review`, bình luận | Ghi vào `.ai-sdlc/tracker.db`. Không đặt được `done`, không mở lại issue đã `done` |
| `code_outline`, `symbol_find` | Hàm và class của một file, tìm chỗ khai báo | Chỉ đọc, chỉ file trong project, không đọc file secret |
| `test_report`, `json_check` | Tóm tắt báo cáo JUnit, kiểm JSON theo JSON Schema | Chỉ đọc |
| 66 tool của `aisdlc tool` (mục 7) | Git, file, chất lượng mã, API, database, hạ tầng, bảo mật, dữ liệu, văn bản, tính toán, log | Chỉ đọc hoặc tính toán. Không có qua MCP từ xa (container, job CI) |

- Không có tool để duyệt, mở khóa, đổi policy hay chạy lệnh tùy ý. Tên tool ngoài danh sách bị từ chối.
- Mọi lệnh gọi (cả bị từ chối) vào audit log `~/.ai-sdlc/audit.db`, chuỗi hash; bí mật trong tham số bị che.
- Tham số kiểm chặt: độ dài, ký tự đường dẫn, ref git. Lệnh Python nhận argv, không qua shell.
- Chỉ mục tìm kiếm nằm trong `.ai-sdlc/state.db` (SQLite WAL, git bỏ qua), dùng FTS5, lùi về `LIKE` khi bản SQLite không có FTS5. Bài học và kho tri thức trong git vẫn là nguồn chính; chỉ mục tự dựng lại khi file đổi.
- `aisdlc hub status|index|search lesson|kb <từ>` xem cùng chỉ mục từ dòng lệnh.
- Lỗi thô và bộ đếm nằm cùng `state.db`, ghi trong giao dịch nên hook chạy song song không mất bản ghi. File JSON cũ ở `.ai-sdlc/learning/` được nhập một lần.

## 6. Console và kho tri thức trên web

Trang web local cho người, không cần JavaScript. Cần một lần: `aisdlc identity init` (tên và PIN hoặc passphrase từ 8 ký tự; chỉ lưu hash Argon2id trong `~/.ai-sdlc/identity.json`, không ghi đè được).

| Lệnh | Việc |
|---|---|
| `aisdlc console [--root DIR] [--port N]` | Toàn bộ trang dưới đây (mặc định cổng 7788, `127.0.0.1`) |
| `aisdlc kb serve [--root DIR] [--port N]` | Chỉ trang Kho tri thức, cho người không quen git |
| `aisdlc hub stop` | Đổi khóa ký token (`hub.key`): mọi token đã cấp hết hiệu lực ngay (ZT-07, phần token). Bằng chứng test đã ghi cũng hết hiệu lực, phải chạy lại |

| Trang | Làm được gì |
|---|---|
| Tổng quan | Số việc đang mở, công cụ, trang kho, bài học, lỗi đã ghi; tình trạng chuỗi audit; biểu đồ việc theo trạng thái, hoạt động 14 ngày, công cụ theo nhóm; việc nên làm tiếp, sáu dòng audit mới nhất; lối tắt; nút **Thu hồi token** (hỏi PIN) |
| Audit | 200 dòng mới nhất, kiểm chuỗi hash: sửa một dòng thì hiện "ĐỨT tại dòng N" (ZT-05) |
| Bài học | Duyệt (`needs-review` → `active`) hoặc ngừng dùng, hỏi PIN mỗi lần. Ghi thẳng vào `.ai-sdlc/lessons/*.json` cùng định dạng Python; xem `git diff` rồi commit |
| Kho tri thức | Tìm, xem trang (Markdown đã escape), trang liên kết tới và lịch sử git, sửa, tạo trang mới từ mẫu, nhận đề xuất của agent (hỏi PIN) |
| Bảng việc | Cột theo trạng thái, lọc, tạo và sửa issue, bình luận, chuyển cột bằng nút ◀ ▶, giao cho AI worker (hỏi PIN) |
| Công cụ | Tìm và chọn tool theo nhóm; mỗi tool có giải thích, nút **Điền ví dụ** và output ngay trên trang. Tool ghi, xóa hoặc chạy lệnh thì hỏi PIN; 66 tool của `aisdlc tool` chỉ đọc nên không hỏi |
| Dịch vụ | Bật, tắt `mock run`, `mock record`, `mail run`, `trace run`, `fault run`, `logs collect`; tối đa 8, tắt console là tắt hết |
| Cấu hình | Sửa file trong `.ai-sdlc/http`, `mock`, `env`, `db`: hỏi PIN, kiểm JSON, từ chối nội dung giống secret |
| Worker, Task AI, Câu hỏi, Báo cáo, Ngân sách, Log | Theo dõi và điều khiển worker (mục 8) |

Mỗi trang có một khung giải thích: trang để làm gì, cách dùng, thuật ngữ. Menu bên trái chia theo nhóm; màu theo chế độ sáng hoặc tối của máy.

**Sửa kho tri thức.** Lưu một trang tạo đúng một nhánh `kb/<trang>` với một commit, bằng lệnh git cấp thấp (`commit-tree`, `update-ref`): working tree, index và nhánh hiện tại không đổi, không có gì vào nhánh chính. Sửa lần nữa cùng trang thì ra nhánh `kb/<trang>-2`. Nội dung giống bí mật bị từ chối. Kho tri thức phải nằm trong repo git có ít nhất một commit; context liên kết không có git thì chỉ xem được.

**Bảo mật.**
- Chỉ nghe `127.0.0.1`; từ chối mọi `Host` khác (chống DNS rebinding).
- Cookie `HttpOnly; SameSite=Strict`, hết hạn sau 8 giờ không dùng (ZT-06); mỗi form có mã CSRF và kiểm `Origin`; header `Content-Security-Policy: default-src 'none'`, không có script.
- Form công cụ chạy chính binary `aisdlc`, không qua shell, tối đa 90 giây và 200 KB output. Giá trị bắt đầu bằng `-` bị từ chối, secret đi qua stdin.
- Việc nhạy cảm (duyệt bài học, nhận đề xuất, thu hồi token) hỏi PIN trong chính form đó, mỗi lần. Sai 5 lần thì khóa đăng nhập 5 phút.
- Mọi đăng nhập, từ chối và thay đổi vào audit log với tên người; PIN không bao giờ được ghi.
- Chưa có: Windows Hello; kéo thả trên bảng việc (trang không dùng JavaScript).
- Chỉ làm được ở terminal: `vault reveal`, `vault scrub --apply`, `env install`, `db --write`, `token issue|check`, `identity init`.

## 7. Tool dev local và research

### Bộ công cụ `aisdlc tool`

66 tool nhỏ cho việc hằng ngày, dùng được từ ba chỗ với cùng tên và cùng tham số: trang **Công cụ**, dòng lệnh và MCP.

```sh
aisdlc tool list
aisdlc tool help cron_next
aisdlc tool cron_next expr="0 9 * * 1-5" count=3
```

Giá trị `-` (`text=-`) đọc từ stdin.

| Nhóm | Tool |
|---|---|
| Git | `git_status`, `git_log`, `git_diff`, `git_show`, `git_blame`, `git_branches`, `git_hotspots` |
| File và tìm kiếm | `file_tree`, `file_find`, `file_grep`, `file_read`, `file_largest`, `file_duplicates`, `file_hygiene` |
| Chất lượng mã | `code_long_functions`, `code_deep_nesting`, `code_duplicates`, `code_env_usage`, `code_untested`, `code_who_uses` |
| API | `api_routes`, `api_spring_beans`, `openapi_list`, `openapi_diff`, `http_status` |
| Database | `sql_check`, `sql_migrations`, `db_connections`, `db_schema` (chỉ kết nối có `"mcp": true`, không phải `prod`) |
| Hạ tầng và CI/CD | `docker_check`, `compose_check`, `k8s_check`, `ci_check` |
| Bảo mật | `security_secret_scan`, `security_risky_code`, `security_open_files` |
| Dữ liệu | `json_format`, `json_query`, `json_compare`, `json_schema_from`, `yaml_to_json`, `csv_to_json`, `json_to_csv` |
| Văn bản và tài liệu | `text_diff`, `text_stats`, `text_case`, `text_sort_lines`, `text_encode`, `md_toc`, `md_links`, `release_notes` |
| Thời gian, mạng, số | `time_convert`, `time_between`, `cron_next`, `version_bump`, `net_cidr`, `net_port_check` (chỉ máy này), `num_base`, `file_mode` |
| Log, mail, trace, test | `log_search`, `log_errors`, `trace_recent`, `trace_show`, `mail_inbox`, `mail_read`, `test_flaky` |

- Không tool nào sửa file hay chạy lệnh của project. Chỉ `db_schema` có thể nối ra mạng, tới database bạn đã cho phép. Tool Git gọi `git` chỉ để đọc, tắt hook, fsmonitor, textconv và diff ngoài.
- Chỉ đọc file trong project. Không đọc file secret, thư mục `.git`; trong `.ai-sdlc/` chỉ đọc `kb`, `lessons`, `http`, `mock`, `env`, `db`.
- Chuỗi giống secret trong output bị thay bằng `***`; output dài quá 60 kB bị cắt. Cách nhận secret theo mẫu nên có thể sót.
- Các tool soi code và hạ tầng tìm theo mẫu, không phân tích cú pháp đầy đủ. Kết quả là chỗ nên xem, không phải kết luận.

### Các lệnh khác

Mọi tool là lệnh con của `aisdlc`, cấu hình là file trong git, mặc định `--root` là thư mục hiện tại. **TLS** (crate `rustls` với provider `ring`, RS1): `http`, `mock` (forward) và `research` chạy cả `http://` lẫn `https://`; PostgreSQL chạy qua TLS. Chuỗi chứng chỉ được kiểm với chứng chỉ gốc của hệ điều hành cộng file PEM trong biến `AISDLC_CA_FILE` (CA nội bộ), và tên máy chủ được kiểm; không có cách tắt kiểm tra.

**Secret trong file cấu hình.** Viết `secret:<tên>` thay cho giá trị. Tool chỉ nhận giá trị khi mục `allowed` của secret có đúng mục đích: `env:<profile>`, `http:<collection>`, `db:<connection>`, hoặc `env:*`, `http:*`, `db:*`. Ví dụ `aisdlc vault set shop-ro --kind dev --env TOKEN --allow "db:shop"`. Giá trị được che (`***secret:<tên>***`) trong mọi thứ in ra; audit log chỉ ghi tên.

| Lệnh | Việc | File |
|---|---|---|
| `env list\|show\|render\|check` | Profile `local`, `dev`, `stg`; `${VAR}` nối biến; `render` ghi `.env` (quyền chủ sở hữu) và **từ chối nếu git không bỏ qua file đó**; `check` so phiên bản java, python, maven, node, go, rust, docker, git với yêu cầu | `.ai-sdlc/env/<profile>.env`, `.ai-sdlc/env/runtimes.json` (`{"java": ">=17"}`) |
| `http run\|send\|load\|import-postman\|list` | Collection API: biến `{{x}}` từ collection, profile (`--env`) và `save` từ response trước; assert `status` (`200` hoặc `"2xx"`), `header`+`contains`, `json`+`equals`\|`exists`, `body_contains`, `max_ms`; thoát 1 khi có assert hỏng (chạy được trong CI); `--json`. Nhập Postman v2.1: giá trị giống secret bị thay bằng `secret:imported-N`, script Postman không chuyển (có cảnh báo) | `.ai-sdlc/http/<tên>.json` |
| `mock run\|record\|from-openapi\|list` | Mock HTTP: khớp method, path (`/users/{id}`, `/files/*`), query, header, nội dung body; nhiều bước (`responses`, `loop`), `delay_ms`, `{{path.id}}` và `{{query.x}}` trong response; request không khớp thì forward sang hệ thật (`forward`) hoặc 404; nhật ký request; API quản trị `/__mock/requests\|reset\|mocks` (chỉ khi nghe loopback). OpenAPI 3 dạng JSON (YAML chưa đọc) | `.ai-sdlc/mock/<tên>.json` |
| `db list\|query\|schema\|diff\|explain\|history` | SQLite và PostgreSQL (SCRAM-SHA-256, viết tay, đã chạy với PostgreSQL 16 thật). Mặc định chỉ đọc: một câu SELECT; SQLite mở file chỉ đọc; PostgreSQL chạy trong `BEGIN READ ONLY`. `--write` chỉ trên kết nối `local`/`dev`, cần người gõ tên kết nối ở terminal. Lịch sử trong `state.db` (đã che secret) | `.ai-sdlc/db/connections.json`; mật khẩu chỉ là `secret:<tên>` |
| `logs collect\|ingest\|search\|tail\|errors\|trace\|purge\|stats` | Gom log của container qua `docker logs` (không dùng Engine API), tách JSON và text, tìm `trace_id`, folding stack trace, nhóm lỗi theo fingerprint, giữ 24 giờ và 200000 dòng (đổi bằng `--max-age`, `--max-rows`), che secret trước khi lưu | `.ai-sdlc/logs.db` (git bỏ qua) |
| `bench -n N -- lệnh` | Chạy lệnh N lần, in min, mean, median, p95, max, stddev (`--json`) | |
| `research code index\|search\|repos` | Chỉ mục FTS5 mã nguồn nhiều repo (bỏ `.git`, `node_modules`, `target`, file secret, file nhị phân) | `.ai-sdlc/code.db` |

**Tên trình thông dịch của hook.** `learn enable` chọn tên chạy được trên máy (`python3`, `python`, `py`; Windows thường có `python3` giả không chạy) và giữ tên đang ghi nếu nó còn chạy được. `status` báo khi hook gọi một tên không chạy được ở máy này. Team dùng lẫn hệ điều hành mà không tên nào chung thì đặt hook trong `.claude/settings.local.json` của từng người.

**Thử một bản sửa harness.** `sdlc.py learn trial --candidate feature/harness-<mã> [--base HEAD] --task "LỆNH" [--task ...] [--runs 3]`: mỗi lần chạy lấy một worktree tạm của từng commit, chạy lệnh bằng shell, đếm số lần thoát 0, rồi xóa worktree. Chỉ đề nghị giữ (thoát 0) khi có task tốt lên và không task nào kém đi. Lệnh do người gõ; muốn chạy cách ly thì viết `--task "aisdlc run --sandbox -- ..."`. `trial` không tự tạo nhánh, không tự merge.

**Để AI viết bản sửa.** `sdlc.py learn fix <mã bài học> --writer "LỆNH" --task "LỆNH"` tạo nhánh `feature/harness-<mã>`, đưa yêu cầu vào stdin của lệnh `--writer`, chỉ nhận dòng thêm mới trong file hướng dẫn (`AGENTS.md`, `CLAUDE.md`, skill, rule, agent, memory), commit rồi chạy `trial`. Không tốt hơn thì xóa nhánh. Người xem và mở MR.

**Học từ comment MR (GitLab).** Comment chỉ được in ra, không tự thành bài học.

```
aisdlc vault set gitlab --env GITLAB_TOKEN --allow "python3 scripts/sdlc.py learn mr --url https://gitlab.example.com"
aisdlc run --secret gitlab -- python3 scripts/sdlc.py learn mr --url https://gitlab.example.com
```

Token chỉ cần quyền `read_api`. Mặc định đọc MR của nhánh đang đứng (`--mr N` để chọn). Dòng `--allow` khóa luôn địa chỉ nhận token. Đã test với server giả, chưa thử với GitLab thật.

**MCP qua HTTP.** `aisdlc mcp --http PORT` cho công cụ không tự khởi chạy được tiến trình: mỗi `POST /mcp` là một thông điệp JSON-RPC. Chỉ nghe `127.0.0.1`; mỗi lần chạy sinh một key mới, ghi vào `.ai-sdlc/mcp-http.key` (git bỏ qua, không in ra màn hình) và client gửi `Authorization: Bearer <key>`; `Host` hoặc `Origin` không phải máy này bị từ chối, để trang web trong trình duyệt không gọi được. Không có SSE, không có batch. Named pipe (Windows) không làm (owner, 2026-12-23).

**Qua MCP** (thêm 2 tool): `code_search` (chỉ đọc) và `db_query` (một SELECT, tối đa 200 dòng, chỉ trên kết nối chủ project đã đặt `"mcp": true`, không bao giờ `prod`).

**Giới hạn của `db`.** Bộ kiểm câu lệnh là lớp phụ: từ chối nhiều câu lệnh, ghi, `SELECT INTO`, vài hàm nguy hiểm. Ranh giới thật là tài khoản database: cấp cho kết nối một tài khoản chỉ có quyền đọc. PostgreSQL: khóa `sslmode` của kết nối là `verify-full` (mặc định với mọi host trừ `localhost`, `127.0.0.1`, `::1`) hoặc `disable` (phải ghi rõ); `sslrootcert` trỏ tới PEM của CA nội bộ. Chế độ mã hóa mà không kiểm chứng chỉ không được cung cấp. Chỉ đăng nhập SCRAM-SHA-256.

**Research.**

| Lệnh | Việc |
|---|---|
| `research docs URL\|crate:NAME\|py:NAME\|npm:NAME [--print] [--out FILE]` | Tải trang tài liệu chính thức (registry cho biết địa chỉ trang tài liệu; theo tối đa 5 redirect, không bao giờ từ https xuống http), đổi sang Markdown, che secret, ghi nguồn, ngày, sha256 và dòng "chưa ai kiểm", rồi lưu lên **một nhánh `kb/research-...` với một commit**; không động tới working tree hay nhánh chính. Là lệnh cho người, không có tool MCP: một tool tải URL tùy ý cho agent là đường cho prompt injection và để đưa dữ liệu ra ngoài |
| `research deps [DIR] [--json] [--fail-on any\|high\|none] [--licenses [--deny-license A,B]]` | Đọc `Cargo.lock`, `poetry.lock`, `package-lock.json`, `pom.xml` (có tính `${property}`), `requirements.txt` (`==`), hỏi osv.dev (`api.osv.dev`, đổi bằng `AISDLC_OSV_URL`) về từng phiên bản chính xác, in lỗ hổng theo mức độ kèm phiên bản sửa. Thoát 1 khi có lỗ hổng (mặc định), nên chạy được trong CI. Phiên bản không cố định trong file (khoảng, POM cha, BOM) được liệt kê là "không kiểm", không bao giờ là "an toàn"; OSV không trả lời thì lệnh lỗi, không phải "sạch". `--licenses` hỏi thêm deps.dev (`api.deps.dev`, đổi bằng `AISDLC_DEPSDEV_URL`, tối đa 1000 dependency mỗi lần) license của từng phiên bản và thoát 1 khi gặp license trong danh sách chặn. Danh sách mặc định `GPL-2.0, GPL-3.0, AGPL-3.0, SSPL-1.0` là **tạm, chủ dự án quyết định** (đổi bằng `--deny-license`). Biểu thức SPDX đọc đơn giản: `A OR B` ổn khi một vế ổn, `A AND B` bị chặn khi một vế bị chặn, `WITH` bỏ qua; biểu thức có ngoặc mà nhắc tới license bị chặn thì in `REVIEW` cho người đọc. Không tìm thấy license thì in `license unknown`, không bao giờ là "ổn" |

**Bảng việc và tiện ích cho worker.** Tất cả đều có form ở trang Công cụ (bảng việc có trang riêng).

| Lệnh | Việc |
|---|---|
| `issue add\|list\|show\|set\|move\|comment` | Bảng việc trong `.ai-sdlc/tracker.db` (git bỏ qua, có trong `backup`). Loại `task`, `story`, `bug`, `epic`; trạng thái `backlog`, `todo`, `doing`, `review`, `done`. Đặt `done` hoặc mở lại cần terminal thật hoặc bảng trên console |
| `code outline\|symbols\|stats\|todo` | Đọc cấu trúc project mà không mở từng file. Nhận diện theo dạng dòng khai báo, không phải parser đầy đủ |
| `changelog [--from REF]` | Ghi chú phát hành từ commit, gom theo loại |
| `sbom [DIR] [--json]` | Danh sách thư viện đọc từ file khóa, không ra mạng |
| `test-report PATH [--save]`, `test-report flaky` | Đọc JUnit XML; `--save` giữ lịch sử trong `.ai-sdlc/tests.db` để tìm test lúc đỗ lúc hỏng |
| `json get\|diff\|check` | Lấy giá trị, so hai file, kiểm theo một phần của JSON Schema (từ khóa chưa hỗ trợ thì báo lỗi) |
| `kit OP [TEXT]` | base64, url, hex, sha256, đọc JWT (không kiểm chữ ký), uuid, thời gian |
| `wait HOST:PORT\|URL` | Chờ service sẵn sàng; chỉ địa chỉ trên máy, trừ khi thêm `--allow-remote` |
| `fake FIELDS [--rows N] [--format json\|csv\|sql]` | Dữ liệu test giả, cùng `--seed` cho cùng kết quả |

**Ba tool test luồng gửi mail, lỗi mạng và trace** (không có tool MCP cho cả ba, chỉ chạy bằng tay hoặc trong test; cả ba mặc định chỉ nghe ở `127.0.0.1`):

| Lệnh | Việc |
|---|---|
| `mail run [--port 2525]`, `mail list`, `mail show ID`, `mail wait --to A [--subject S] [--timeout 30]`, `mail clear` | SMTP giả: giữ mọi mail service gửi vào `.ai-sdlc/mail.db` (1000 mail gần nhất), không bao giờ chuyển đi. Không TLS, không đăng nhập: đặt client "không TLS, không login". `wait` chỉ tính mail đến sau khi lệnh bắt đầu (dùng trong test: gọi API rồi `mail wait`). Tối đa 10 MB một mail, 100 người nhận, 16 kết nối, chờ 30 giây. Subject mã hóa RFC 2047 (UTF-8, ASCII, Latin-1) được giải mã |
| `fault run --to HOST:PORT [--listen P] [--connect-delay MS] [--delay MS] [--refuse %] [--blackhole %] [--cut-after BYTES] [--seed N]` | Proxy TCP phá kết nối có chủ đích để test retry và timeout: chậm lúc kết nối, chậm từng gói, đóng ngay, nhận rồi không trả lời, cắt câu trả lời sau N byte. Không hiểu giao thức (HTTP, PostgreSQL, Redis đều được). `--seed` cho chạy lại đúng kịch bản; `--refuse` và `--blackhole` là phần trăm, cộng lại tối đa 100 |
| `trace run [--port 4318]`, `trace list [--service S] [--errors]`, `trace show TRACE_ID` | Nhận OTLP/HTTP `POST /v1/traces` (JSON hoặc protobuf, không nén, tối đa 1 MB một lần gửi) vào `.ai-sdlc/trace.db` (50.000 span gần nhất), vẽ waterfall của một trace. `trace_id` trùng với `aisdlc logs search --trace`. Chỉ đọc trace; metric và log OTLP chưa nhận. Đặt exporter của service: `OTEL_EXPORTER_OTLP_ENDPOINT=http://127.0.0.1:4318`, `OTEL_EXPORTER_OTLP_COMPRESSION=none` |

**Thêm 2026-12-23.**
- `db diff CONN_A CONN_B [--ignore-types] [--json]`: so sánh bảng, cột, kiểu và `not null` của hai kết nối (chỉ đọc, qua `schema`); thoát 1 khi khác. Hai engine khác nhau (SQLite với PostgreSQL) phải thêm `--ignore-types`, vì tên kiểu không bao giờ khớp. Hai kết nối cùng engine thì so thêm khóa chính, index và khóa ngoại theo định nghĩa, bỏ qua tên (PostgreSQL: cả ràng buộc `CHECK` và `UNIQUE`); hai engine khác nhau thì không so phần này.
- `http load METHOD URL [-n 100] [-c 4] [--max-p95 MS] [--max-errors %] [--json]`: gửi cùng một request `n` lần với `c` kết nối cùng lúc, in mã trạng thái, số request mỗi giây, min, mean, median, p95, max; thoát 1 khi vượt ngưỡng. Là bài kiểm tra độ trễ và lỗi, không phải công cụ chịu tải: tối đa 100.000 request và 64 kết nối. **Chỉ nhắm vào máy này** (`localhost`, `127.0.0.1`, `::1`); máy khác cần `--allow-remote`.
- `mock record --to URL [--name N] [--port N]`: proxy chuyển request tới hệ thật và ghi câu trả lời thành file mock `.ai-sdlc/mock/<name>.json` (ghi lại sau mỗi request). Khớp theo method, path, query; không lưu header hay body của request. Câu trả lời bỏ `Set-Cookie`, `Authorization`, `Date`, `Server`...; chuỗi giống secret (token, khóa, mật khẩu) thay bằng `***`; cùng một request trả lời khác nhau thì thành các bước của một kịch bản. Người đọc file trước khi commit. Body nhị phân không được giữ nguyên.
- `mock from-openapi FILE.yaml` đọc cả YAML: bộ đọc viết tay cho phần YAML mà OpenAPI dùng (map, list, chuỗi có và không nháy, số, boolean, flow một dòng, `|` và `>`, comment). Từ chối rõ ràng anchor, alias, tag, nhiều document, tab, giá trị trải nhiều dòng.

**Log từ máy khác và trên console.** `aisdlc logs collect --ssh user@host` chạy `ssh host docker ...` bằng khóa SSH của người dùng (`BatchMode=yes`, không bao giờ hỏi mật khẩu); dòng log lưu với tên `container@host`. Chỉ tên container và mốc thời gian gồm ký tự an toàn mới được đưa sang shell của máy kia. Đổi chương trình bằng `AISDLC_SSH`. Console có trang **Log** (chỉ đọc): lọc theo chữ, container, mức, `trace_id`, 10 nhóm lỗi trong 24 giờ, 200 dòng mới nhất.

**Profiling.** `aisdlc profile run --kind cprofile|tracemalloc|jfr [--name N] -- LỆNH`, `profile list`, `profile show ID [--top N]`. Dùng profiler có sẵn của runtime, không viết lại: `cprofile` và `tracemalloc` cần lệnh `python script.py` hoặc `python -m module`; `jfr` đặt `JAVA_TOOL_OPTIONS`, nên chạy được cả `mvn test` (mỗi JVM một file `.jfr`; `show` cần `jfr` của JDK trong `PATH`). Kết quả ở `.ai-sdlc/profiles/<id>/` (git bỏ qua) kèm commit, lệnh đã che secret, thời gian và mã thoát. Lệnh thoát khác 0 vẫn giữ profile. Đã kiểm: `cProfile`, `tracemalloc` với `python3` thật trong container test; JFR với JDK 21 (`eclipse-temurin:21`) bằng tay, không có test tự động. `py-spy` và async-profiler không dùng.

**Tải runtime.** `aisdlc env install <tool>` tải đúng bản đã ghim trong `.ai-sdlc/env/downloads.json` (`{"<tool>": {"version": "...", "<os>-<arch>": {"url": "https://...", "sha256": "..."}}}`), kiểm sha256, giải nén vào thư mục home của ai-sdlc và **không chạy gì**. Người phải gõ lại tên tool ở terminal. Phần mềm bảo mật có thể báo động khi tải file thực thi: hỏi IT trước. Chưa thử với một bản tải thật.

**Đã thử với phần mềm thật** (`sh rust/verify.sh otlp-mail`, 2026-12-23): exporter OpenTelemetry chính thức và `smtplib`; subject tiếng Việt được giải mã.

**Không làm.** MySQL, Oracle (owner, 2026-12-23).

## 8. Leader và worker agent

Thiết kế ở [ai-sdlc-workers.md](design/ai-sdlc-workers.md). Hub là một database SQLite (`.ai-sdlc/agents.db`, git bỏ qua) cùng bộ luật nằm trong code Rust: leader là AI nên hub kiểm mọi lời gọi và từ chối, ghi audit, khi sai luật.

**Chạy thử một vòng.**

```
aisdlc identity init                       # một lần
aisdlc agents plan import plan.json        # task vào trạng thái Draft
aisdlc agents task approve A               # người duyệt plan (hoặc trên console, hỏi PIN)
aisdlc agents run                          # supervisor: khởi leader, worker, giữ lease, dừng khi quá giờ
aisdlc console                             # trang Worker, Task, Câu hỏi, Báo cáo, Ngân sách
```

`plan.json`: `{"tasks":[{"id":"A","req":"REQ-1","title":"...","paths":["src/model"],"depends":[],"budget_minutes":60,"spec_rev":"3"}]}`; `kind` là `implement` (mặc định), `test` hoặc `integrate`. Task review do hub tạo.

**Cấu hình** (`.ai-sdlc/project.json`, khóa `agents`, mọi khóa đều có mặc định):

| Khóa | Mặc định | Nghĩa |
|---|---|---|
| `max_workers` | 2 | Số task `Assigned` + `Claimed` cùng lúc |
| `tools` | `["claude","codex"]` | Tool được giao; reviewer phải khác tool của implementer khi có tool khác |
| `lease_ttl_secs` | 3600 | Lease hết hạn sau từng này giây không heartbeat thì task về `Ready` |
| `question_deadline_secs`, `max_turns` | 600, 3 | Hạn trả lời mỗi cấp; số lượt qua lại tối đa trước khi chuyển lên leader |
| `max_retry` | 2 | Số vòng `ChangesRequested` trước khi `Blocked` |
| `required_checks` | `["test"]` | Evidence phải có và `pass` cho mỗi mục, trên đúng commit |
| `schedule` | 08:00-18:00, thứ Hai đến thứ Sáu, `+07:00`, báo cáo mỗi giờ | `utc_offset` hoặc `timezone` (múi giờ không có giờ mùa hè), `workdays`, `hours`, `report_every`, `outside_hours` |
| `runner` | `local` | `ci`: worker là job CI, supervisor không tự khởi worker |
| `commands` | xem dưới | Lệnh khởi từng tool headless |

**Lệnh khởi tool.** Mặc định dưới đây viết theo tài liệu của từng tool, **chưa chạy với bản cài thật**; sửa trong `agents.commands`.

| Tool | Người viết code (`implementer`, `test-writer`, `integrator`) | Leader, reviewer |
|---|---|---|
| Claude Code | `claude -p` với `--permission-mode acceptEdits`, được dùng `Bash`, `PowerShell` và tool của hub; guard gắn qua `--settings` cho từng lượt (`onFailure: block`, cần bản 2.1.295 trở lên) | Chỉ tool của hub |
| Codex | `codex exec --sandbox workspace-write`, MCP cấu hình qua `-c` | `--sandbox read-only` |
| Grok Build | `grok -p --always-approve`; ghi `.cursor/hooks.json` và `.grok/config.toml` vào worktree nếu chưa có | Giống cột trái, leader chạy ở thư mục repo |
| Copilot | `copilot -p --no-ask-user --allow-tool=shell,write,ai-sdlc`, MCP qua `--additional-mcp-config`. Chỉ chạy trong container hoặc job CI: tài liệu của Copilot không nói tới hook nào để gắn guard. Đăng nhập bằng `COPILOT_GITHUB_TOKEN` trong `agents.container.env` | `--allow-tool=ai-sdlc`; không làm leader được |

Biến thay được: `{prompt_file}`, `{mcp_config}`, `{settings}`, `{run_dir}`, `{exe}`, `{root}`, `{workdir}`, `{model}`, `{task}`, `{agent}`, `{mcp_args}`, `{mode}`, `{allow}`, `{sandbox}`, `{copilot_config}`, `{copilot_allow}`. Token chỉ nằm trong biến môi trường `AISDLC_TOKEN` (và trong file MCP config quyền chủ sở hữu ở `.ai-sdlc/runs/<task>/`), không bao giờ trên dòng lệnh. Trên Windows launcher tự tìm file `.cmd` mà npm cài.

Không giao việc tích hợp cho Codex: sandbox của nó không cho ghi `.git`, nên không merge được.

**Chạy thử với tool thật.** Trên máy đã đăng nhập tool: `sh tools-test.sh claude` (hoặc `codex`, `grok`). Script tạo một project tạm, giao một task nhỏ, in kết quả `PASS` hoặc `FAIL` và ghi `tools-test.log`. Tốn tiền trên tài khoản của bạn. `sh rust/verify.sh worker` chạy cùng chuỗi đó với một worker giả trong Docker (đã đạt).

**Tool MCP của hub** (chỉ có khi phiên MCP mang token): `task_list`, `task_assign`, `task_rescope`, `task_claim`, `task_heartbeat`, `task_report`, `review_request`, `ask`, `answer`, `questions`, `evidence_get`, `report_post`, `hub_state`, `task_commit`, `task_test`, `plan_propose` (16 tool). `task_commit` commit hộ worker khi sandbox của tool không cho ghi `.git`: chỉ file trong `paths` của task, sau khi quét secret. Commit message cũng được quét. Ghi chú `ai-sdlc: allow` không có tác dụng ở đây, worktree chứa một git repository khác thì bị từ chối, và submodule có sẵn được để nguyên. `task_test` chạy test của project trong container và ghi evidence. `review_request` (worker của task đó hoặc leader) tạo task review trên tool khác cho một task đang `InReview` mà không còn review nào chờ (review cũ hỏng); đã có review chờ thì hub nói vậy và không tạo thêm; tối đa `max_retry + 2` review cho một task, quá thì hỏi người. Không có tool để duyệt plan, merge, thêm evidence, mở khóa, đổi policy, xem secret hay nâng ngân sách; các lệnh `aisdlc agents ...` đó từ chối chạy khi `AISDLC_TOKEN` được đặt.

**Từ yêu cầu tới plan.** Người quyết định hai lần, AI viết phần còn lại:

1. `aisdlc agents spec new REQ-7 "Thêm hàm mul"` (hoặc `--file yeu-cau.md`, thêm `--tool`, `--model`). Hub tạo task `SPEC-REQ-7` cho vai `spec-writer`, nhánh riêng, chỉ được sửa `specs/REQ-7/`.
2. Worker nộp `specs/REQ-7/spec.md`. Task dừng ở `InReview` chờ người, không giao AI khác review.
3. Người đọc bằng `aisdlc agents spec show REQ-7` hoặc trang Task trên console, rồi `aisdlc agents task approve SPEC-REQ-7`, hoặc trả lại: `aisdlc agents task reject SPEC-REQ-7 "thiếu trường hợp số 0"`. Lý do nằm trong `handoff` của lượt sau.
4. Duyệt xong hub tạo `PLAN-REQ-7` cho vai `planner`. Planner chỉ đọc, đề xuất task bằng tool `plan_propose` (tối đa 40 task, đều ở `Draft`, luôn gắn với yêu cầu này và đúng commit của spec đã duyệt).
5. Người duyệt từng task như trước, hoặc trả cả plan bằng `task reject PLAN-REQ-7 "..."` khi chưa duyệt task nào; các task `Draft` của plan đó bị xóa.

Spec tự viết tay thì commit vào git rồi chạy `aisdlc agents spec approve REQ-7 --rev <commit>` để bắt đầu từ bước 4. Worker, reviewer và integrator của yêu cầu đều đọc spec đã duyệt trong `handoff`. Ngoài giờ làm việc hoặc hết chỗ thì task vẫn được tạo, leader giao sau.

**Luật hub thực thi** (mỗi điều có test): một task chỉ một worker nhận (W-01); lease hết hạn thì task về `Ready` và worker mới làm tiếp trên nhánh cũ (W-02); hai task chồng đường dẫn không chạy cùng lúc (W-03); không có tool duyệt (W-04); `Verified` cần evidence do sandbox ghi cho đúng commit, ký bằng khóa của hub, lời worker không tính (W-05); quá giờ hai lần ở một bước thì `Failed` rồi `Blocked` (W-06); câu hỏi không ai trả lời lên leader rồi lên người và task `Blocked` (W-08); quá 3 lượt thì lên leader (W-09); câu trả lời là dữ liệu, không đổi phạm vi, và hook file chặn ghi ngoài `paths` của token (W-10); leader chết thì supervisor khởi leader mới, hub tự đăng báo cáo giờ (W-11); từ 18:00 không giao và không nhận task mới, task đang chạy làm nốt, báo cáo cuối ngày nằm trong database, không có commit (W-12).

**Evidence.** `task_test` (hoặc `aisdlc run --sandbox --task <id>`) chạy commit đầu nhánh của task, checkout từ repo gốc ra thư mục mới, rồi ghi kết quả cho đúng commit đó. File chưa commit và file bị git ignore không có trong lượt chạy; worktree còn thay đổi chưa commit thì tính là `fail`. Mỗi lượt như vậy dùng cache dependency riêng (`sandbox.cache`) và xóa sau khi chạy, nên lượt nào cũng tải lại dependency: lượt trước không để lại gì được cho lượt sau. Lệnh và image lấy từ `commands.unit`, `sandbox.image` (thêm `sandbox.deps`, `sandbox.cache` nếu cần) trong `project.json` của repo gốc: worker không truyền được lệnh. Hook `guard tool` còn giới hạn công cụ sửa file của worker trong `paths` của task (và trong worktree của nó); lệnh shell vẫn ghi được chỗ khác, nên hub kiểm lại diff của nhánh (đoạn dưới), lệnh chạy trong sandbox và nhánh chính được bảo vệ trên git server.

**Phạm vi được kiểm lại trên git.** Khi worker nộp `done`, và lần nữa khi reviewer duyệt, commit được báo phải là đầu nhánh (hash ngắn được đổi thành hash đầy đủ, thêm commit sau khi báo thì review bị từ chối), và hub so cả nhánh của task với `HEAD` (`git diff HEAD...<nhánh>`): có file ngoài `paths` thì từ chối và nêu tên file, dù file được ghi bằng công cụ sửa file hay bằng lệnh shell. Chỉ nội dung đã commit được xét, và chỉ nội dung đã commit mới được merge.

**Tích hợp được kiểm lại trên git.** Task `integrate` chỉ xong khi nhánh `feature/<req>` chứa commit đã review của mọi task `Verified`, không nhánh task nào đổi sau review, không file nào ngoài `paths` của các task, và có evidence `pass` cho đúng commit đã gộp. Trước khi push, `aisdlc agents push` từ chối nếu nhánh có thêm commit sau lần kiểm đó. Phần giải xung đột nằm trong `paths` chỉ được test và người duyệt MR kiểm.

**Finding quay về implementer.** Khi review trả `changes`, hub lưu tóm tắt cùng từng finding (tối đa 4000 ký tự) và `handoff` của vòng làm lại in chúng ra, đánh dấu là dữ liệu chứ không mở rộng phạm vi, kèm lời nhắc đề xuất bài học bằng `lesson_propose` (bài học chờ người duyệt).

**Ngân sách tiền.** `agents.daily_budget_usd`: khi chi phí trong ngày (UTC) đạt mức này thì không khởi worker mới. Chi phí đọc từ `total_cost_usd` mà Claude Code in ra; tool không báo chi phí thì không tính được. Không đặt thì không giới hạn.

**Worker trong container (mức 2).** Thêm vào `project.json`:

```json
{"agents": {"container": {"image": "ten-image-worker", "hub": "https://host.docker.internal:8443",
                          "certs": "/etc/aisdlc/client", "env": ["ANTHROPIC_API_KEY"]}}}
```

1. `certs` là thư mục có `ca.pem`, `client.pem`, `client.key`. Chứng chỉ do CA của bạn ký; chứng chỉ server phải có tên mà container gọi tới.
2. Image có sẵn tool AI và binary `aisdlc` (bản Linux).
3. Trên server chạy hai tiến trình ở thư mục repo: `aisdlc agents serve --listen 0.0.0.0:8443 --cert server.pem --key server.key --client-ca ca.pem` và `aisdlc agents run`.

Container chỉ thấy worktree (reviewer: chỉ đọc), file của lượt chạy, chứng chỉ và `.git` (chỉ đọc, gồm cả file `.git` trong worktree); không thấy repo, database và khóa của hub. Hub chỉ trả lời client có chứng chỉ và token còn hạn, và chỉ mở 16 tool của hub. Leader vẫn chạy trên server, chỉ được gọi hub. Trong thư mục `.git` (kể cả config của submodule, file được `include` và file credentials) có URL chứa mật khẩu hoặc token, hoặc có `extraheader`, thì worker không khởi chạy. Mạng ra ngoài của container **không bị chặn**: tool AI cần gọi model; muốn chặn thì đặt ở firewall của server.

Đã kiểm: hai lệnh `agents serve` và `mcp --connect` qua TLS thật; dòng lệnh `docker run` được kiểm như dữ liệu. **Chưa khởi một container worker thật nào.**

**Worker là job CI (mức 3).** Mỗi job nhận một task, làm xong thì hết job. Trong `project.json` của repo gốc trên server hub đặt `{"agents": {"runner": "ci"}}`; `aisdlc agents run` khi đó chỉ giữ leader, lease và báo cáo, không tự khởi worker.

1. Trên server hub chạy `agents serve` và `agents run` như mức 2 (cùng chứng chỉ).
2. `aisdlc agents runner-token --days 30` in token cho job CI. Token này chỉ xin được việc, không gọi được tool nào của hub; `aisdlc hub stop` làm nó mất hiệu lực.
3. Chép `.ai-sdlc/templates/ci-gitlab-worker.yml` vào `.gitlab-ci.yml`, khai các biến ghi ở đầu file, đặt lịch chạy pipeline (ví dụ mỗi 15 phút). Không có việc thì job thoát 0 ngay.

Luồng của một job: `aisdlc agents work` đọc rồi xóa file token, xin một task `Assigned` của đúng tool, nhận commit cần dùng (cả lịch sử, tối đa 500 MB), `handoff` và token riêng cho task đó, chạy tool AI trong repo tạm. Khi worker gọi `task_commit`, `task_test`, `task_report` hoặc `ask`, commit được gửi về hub trước (tối đa 1 MB mỗi task; sau khi giải nén tối đa 50 MB). Test và evidence vẫn chạy trên server hub.

Hub giải nén commit vào chỗ riêng và kiểm từng commit rồi mới ghi vào repo: chỉ nhánh của task, chỉ nối tiếp commit hub đang có, chỉ file trong `paths`, không credential kể cả trong commit đã bị commit sau xóa đi. Job không giữ quyền push lên GitLab. Tool AI chỉ thấy `PATH`, `HOME` và vài biến cơ bản cùng những biến nêu trong `--env`.

Giới hạn: tool AI chạy cùng user với job nên đọc được môi trường của tiến trình cha, gồm `CI_JOB_TOKEN`; vì vậy giữ quyền push của job token ở trạng thái tắt trong GitLab và chỉ khai cho job những biến ở trên. Biến kiểu File phải xóa được, nếu không `agents work` từ chối chạy. Mỗi job chạy trong container dùng một lần (Docker executor); không dùng shell executor, vì job sau đọc được thứ job trước để lại. Task bị tạm dừng giữ job sống tối đa 4 giờ, sau đó token của task hết hạn.

Đã kiểm: một job trọn vẹn với hub thật qua TLS trong test tự động, tool AI là script giả. **Chưa chạy trên GitLab thật.**

**Tạm dừng.** Hai mức, cả hai đều không kill. `aisdlc agents pause|unpause`: cả hub, không task nào được nhận hay khởi chạy, worker đang chạy làm nốt. `aisdlc agents agent pause|run ID`: một worker; nó giữ lease và tiến trình (launcher vẫn heartbeat), nhưng `task_report`, `review_request`, `ask`, `answer` bị từ chối, `task_heartbeat` trả lời kèm `PAUSED`, hook `guard tool` từ chối mọi sửa file, và thời gian bị tạm dừng không tính vào giới hạn thời gian của task. Lệnh shell của worker không bị chặn bởi hook (giới hạn cũ), và nếu hook không đọc được hub thì coi là không tạm dừng: biên giới thật là phạm vi của token. Worker trong container không có hub để hỏi, nên tạm dừng chỉ chặn tool của hub, không chặn sửa file. Chỉ `agent stop ID` và `stop` mới kill.

**Chờ trả lời mà không giữ chỗ.** `ask` với `wait: true` (worker phải commit trước): task về `Ready`, không được giao khi câu hỏi còn mở, không chiếm chỗ trong `max_workers`; worker sau đọc câu hỏi và trả lời trong `handoff` (đánh dấu là dữ liệu). Không ai trả lời và câu hỏi lên tới người thì task thành `Blocked`. Tiến trình worker không thoát sau khi đã nộp hoặc nhả task thì bị kill khi hết giờ, nhưng không tính là `timeout` của task.

**Console.** Worker (tạm dừng và cho chạy từng worker, dừng một worker hoặc tất cả, tạm dừng cả hub; hỏi PIN), Task (đọc và duyệt spec, duyệt plan, trả lại kèm lý do, đưa `Blocked` về `Ready`, đổi ưu tiên, "Đã merge MR"), Câu hỏi (trả lời câu hỏi chờ người), Báo cáo, Ngân sách (phút chạy theo task).

**Giới hạn hub áp dụng cho mọi mức.** Spec tối đa 60 KB và không có ký tự vô hình (người duyệt phải thấy đúng thứ worker sẽ đọc). `budget_minutes` tối đa 480 (**tạm, chủ dự án quyết định**). Tên nhánh của task phải chưa tồn tại trong repo. Mỗi worker chỉ nộp commit hoặc chạy test một việc một lúc. `stop` và tạm dừng từ chối cả commit đang nộp dở. Form duyệt trên console từ chối khi task đã đổi sau lúc mở trang: tải lại và đọc lại.

**Giới hạn còn lại.** Worker mức 1 chạy cùng tài khoản hệ điều hành với hub. Sandbox `workspace-write` của Codex theo tài liệu chỉ chặn ghi, nên worker vẫn có thể đọc `~/.ai-sdlc/hub.key` (chưa kiểm trên bản cài thật); muốn chắc thì dùng container (mức 2) hoặc tài khoản hệ điều hành riêng. Nếu config git của project có `filter.*` gọi script bằng đường dẫn tương đối, `task_commit` sẽ chạy script trong worktree của worker: dùng đường dẫn tuyệt đối.

**Chưa làm hoặc chưa kiểm chứng.** Chưa chạy với Claude Code, Codex, Grok Build hay Copilot thật: test dùng script giả làm AI, cờ lệnh theo tài liệu. Tạm dừng tiến trình thật của worker (chỉ có cách hợp tác: hub và hook từ chối, tiến trình vẫn chạy; không treo tiến trình vì cách đó trên Windows cần API gọi vào tiến trình khác); spec-writer và planner với AI thật (luồng đã có test, chất lượng spec và plan thì chưa biết); container worker thật; job CI trên GitLab thật; Windows (supervisor có test chỉ trên Linux; mã Windows qua `cargo check`). Luồng ba task (W-07) đã có test chạy trọn trên git thật với remote cục bộ (worktree, review bằng tool khác, merge, evidence, push nhánh tính năng); test tự làm phần việc của worker và integrator, chưa có tool AI thật.

## 9. Lệnh theo stack, sandbox và template vận hành

**Lệnh khai sẵn.** `sdlc.py init` đọc file build và điền `commands` trong `.ai-sdlc/project.json` (chỉ đề xuất, người xác nhận): Maven và Gradle (`build`, `unit`), Python (`unit` khi có pytest), Node, Go, .NET, Rust, CMake. Khi thấy `pom.xml`, `poetry.lock`, `package-lock.json`, `Cargo.lock` hoặc `requirements*.txt`, thêm `security` là `aisdlc research deps . --fail-on high` (tra CVE theo đúng phiên bản; cần binary `aisdlc`). Với Maven, lệnh chạy `mvn dependency:list` trước để biết version mà POM cha và BOM quyết định. Không kiểm được dependency nào thì thoát 2, không tính là đạt. Profile `java-spring` đề xuất `sandbox.image` là `maven:3.9-eclipse-temurin-21`, `python-fastapi` là `python:3.13-slim`. Cả hai chỉ ghi khi project mới cài và chưa có giá trị.

**Chạy trong sandbox.** `sdlc.py run --sandbox [--image IMG] [--deps "LỆNH"] <tên | -- lệnh>` chuyển từng lệnh sang `aisdlc run --sandbox`: bản copy của worktree, lệnh `--deps` chạy trước với mạng (tải dependency), lệnh chính chạy không mạng. Lệnh vẫn phải được khai trong `project.json` khi không có terminal. Cần binary `aisdlc` trong `PATH` hoặc biến `AISDLC_BIN`; không có thì lệnh thoát 2 và nói rõ. Ví dụ Java: `sdlc.py run --sandbox --deps "mvn -B dependency:go-offline" unit`.

**Template vận hành** (cài vào `.ai-sdlc/templates/ops/`, project tự chép và sửa): `Dockerfile.python`, `Dockerfile.java` (hai stage, không chạy bằng root, có healthcheck), `runbook.md`, `release-note.md`, `post-release-checklist.md`, `recovery.md`, `logging-standard.md` (log JSON, `trace_id` xuyên service, không log dữ liệu nhạy cảm), `adr.md`, `openapi-first.md` (hợp đồng API viết trước, checklist một endpoint).

**Metrics.** `sdlc.py metrics --since YYYY-MM-DD [--ref NHÁNH]` in CSV theo tuần ISO từ lịch sử git: merge, merge hotfix, revert, commit sửa lỗi, `revert_rate`. Đây là số thay thế (proxy): git không biết sự cố. Các cột còn lại ở `.ai-sdlc/templates/ops/scorecard.md` do người điền từ nguồn có thật.

**Skill cài kèm (thêm 2026-12-23).** `spike-ai` (câu hỏi, phương án, prototype trong sandbox, đo, ADR nháp; workflow `Workflow-Spike-AI`), `recover-control-ai`, `metrics-ai`, `adr-ai`, `api-contract-ai`, `quality-review-ai` (tối đa 3 vòng review; giới hạn này là chỉ dẫn cho agent, code không đếm vòng).

**Đã kiểm trong Docker** (`sh rust/verify.sh fastapi` và `spring`, 2026-12-23): `init` điền lệnh đúng, `run unit` và `run security` chạy được trên một project mẫu nhỏ. **Chưa làm.** Thử trên một project thật của team, `run --sandbox` cho hai stack này, Gradle với `--deps`.
