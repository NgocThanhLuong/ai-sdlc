# Kế hoạch triển khai ai-sdlc CLI

Nhánh: `feat/ai-sdlc-cli`. Người dùng chọn: tự chia giai đoạn, làm thật (không phải MVP), làm liền một mạch, người duyệt ở cuối (ReadyForHumanReview).

Nguồn thiết kế: [docs/design/](design/ai-sdlc-portable.md).

## Quyết định kỹ thuật

| # | Quyết định | Lý do |
|---|---|---|
| D1 | Package Python `src/ai_sdlc/`, chỉ dùng thư viện chuẩn; lệnh `ai-sdlc` qua `pyproject.toml`, chạy được bằng `python -m ai_sdlc` | Yêu cầu 15.1, Q7, Q9 |
| D2 | Engine (catalog, workflows, skills) canonical vẫn ở `.ai-sdlc/` của repo này; bản đóng gói `src/ai_sdlc/engine_data/` là bản sinh ra, `ai-sdlc dev bundle` sinh lại và test kiểm tra khớp từng byte | Không sửa file sinh ra bằng tay (AGENTS.md); giữ `scripts/sdlc.py` và test cũ |
| D3 | Instance trong project đích: `.ai-sdlc/project.json` schema 2.0 cùng các thư mục `specs/`, `approvals/`, `locks/`, `evidence/`, `runs/`, `feedback/`, `memory/`, `map/`, `reports/` | Mục 5 của thiết kế cha |
| D4 | Mọi file ghi theo kiểu atomic (file tạm rồi `os.replace`), UTF-8, LF | INST-23, INST-24 |
| D5 | File managed có header và hash trong `.ai-sdlc/manifest.json`; managed block dùng dấu `ai-sdlc:begin/end` theo cú pháp comment của từng loại file; JSON gộp khóa | Mục 5.4 của thiết kế cài đặt |
| D6 | Bản duyệt: bản ghi JSON trong `approvals/<REQ>/`, chứa hash nội dung artifact và hash bản duyệt trước (chuỗi); quyền thật do CODEOWNERS + review PR, hoặc commit có chữ ký (`git verify-commit`) | Q3, Q4 |
| D7 | Adapter chỉ sinh định dạng đã xác minh ở giai đoạn 0; định dạng chưa xác minh được ghi rõ trong `reports/install.md` | Giai đoạn 0 |

## Giai đoạn 0: kết quả đối chiếu (06/12/2026)

| Tool | Đã xác minh | Chưa xác minh |
|---|---|---|
| Claude Code | `.claude/agents/*.md` (frontmatter `name`, `description`, `tools`, `model`…), `.mcp.json` (`mcpServers`), hook trong `.claude/settings.json` (`hooks.<Event>[{matcher, hooks:[{type:"command", command}]}]`), sự kiện `PreToolUse`, `UserPromptSubmit`, `SessionEnd`, `Stop`; đọc AGENTS.md khi không có CLAUDE.md | |
| Codex | `.codex/config.toml` (`[mcp_servers.<name>]`), skill ở `.agents/skills/<name>/SKILL.md` (`name`, `description`), hook bật bằng `features.hooks` | Luật tìm AGENTS.md lồng nhau, định dạng sub-agent, custom prompt |
| Kiro | `.kiro/steering/*.md` (`inclusion: always / fileMatch / manual / auto`), đọc AGENTS.md, hook ở `.kiro/hooks/<name>.json` (`version: v1`), MCP ở `.kiro/settings/mcp.json`, agent ở `.kiro/agents/<name>.json` | Danh sách trigger đầy đủ |
| Copilot | Đọc AGENTS.md (coding agent, CLI, VS Code), `.github/copilot-instructions.md`, `.github/prompts/*.prompt.md`, `.github/instructions/**/*.instructions.md`, custom agent (`description`, `tools`, `model`…) | Đường dẫn `.github/agents/`, frontmatter prompt file, `copilot-setup-steps.yml`, `.vscode/mcp.json` |
| Cursor | | Toàn bộ (tài liệu chính thức chuyển hướng sang trang khác trong lần kiểm tra) |

## Đối chiếu định dạng lần 2 (06/12/2026, sau khi impl)

Đọc lại tài liệu chính thức của từng tool; bộ sinh (`src/ai_sdlc/render.py`) đã sửa theo kết quả này. Điểm tài liệu chưa nói rõ được `doctor` báo ở dòng "Cần kiểm khi dùng lần đầu".

| Tool | Theo tài liệu | Còn mở |
|---|---|---|
| Cursor | Trang `cursor.com/docs` chuyển hướng (308) sang `docs.grok.com/build/agents-window/*`, sản phẩm mang tên "Grok Build" nhưng giữ bố cục `.cursor/`. Rules `.cursor/rules/*.mdc` (`description`, `globs`, `alwaysApply`); commands đã thay bằng skills (`.cursor/skills/`, cũng đọc `.agents/skills/`, `.claude/skills/`); sub-agent `.cursor/agents/*.md` (`name`, `description`, `model`, `readonly`, `is_background`); MCP `.cursor/mcp.json` (`mcpServers`); hooks `.cursor/hooks.json` (`version: 1`, sự kiện `preToolUse`, `beforeSubmitPrompt`, `sessionEnd`…; exit 2 chặn); `.cursorignore` | Tên tool sửa file cho matcher của `preToolUse` không được nêu; hook xét mọi lời gọi tool có đường dẫn file |
| Codex | Hooks ở `.codex/hooks.json` (`hooks.<Event>[{matcher, hooks:[{type:"command", command, timeout}]}]`), sự kiện `PreToolUse`, `UserPromptSubmit`, `Stop`…; sửa file qua tool `apply_patch`; exit 2 hoặc `permissionDecision: "deny"` chặn, `ask` chưa hỗ trợ; hook bật mặc định (`features.hooks`), hook mới hoặc đổi phải được duyệt trong `/hooks`, project phải được tin cậy | Đường dẫn trong `apply_patch` lấy từ nội dung patch (`*** Update File: …`), tài liệu không mô tả trường riêng |
| Copilot | Custom agent `.github/agents/NAME.agent.md`; skills đọc từ `.github/skills`, `.claude/skills`, `.agents/skills` (cloud agent, CLI, VS Code); prompt files chỉ chạy ở harness Local đã bị khai tử, tài liệu khuyên đổi sang skills; MCP ở `.mcp.json` gốc workspace (`mcpServers`), `.vscode/mcp.json` là di sản; hooks `.github/hooks/*.json` (`version: 1`, `preToolUse`, `userPromptSubmitted`, `sessionEnd`; exit 2 chặn, cloud agent coi `ask` là từ chối); `copilot-setup-steps.yml` cần job tên `copilot-setup-steps`, nằm ở nhánh mặc định, `timeout-minutes` tối đa 59 | Tên trường payload hook (`toolName`, `toolArgs`) lấy từ bản tóm tắt tài liệu; bảng của VS Code chỉ liệt kê `.github/skills/` cho Copilot |
| Kiro | Hooks `.kiro/hooks/<id>.json` (`version: "v1"`, trigger `PreToolUse`, `PromptSubmit`, `Stop`…; lệnh trả mã khác 0 thì chặn) | Cách lệnh hook nhận payload không được mô tả; khi không có payload, kiểm tra cho qua (CI vẫn chặn) |

Thay đổi theo kết quả trên:

- Cursor: bỏ `.cursor/commands/` và rule theo vai; sinh `.cursor/agents/*-ai.md`, `.cursor/hooks.json`; skills dùng chung.
- Copilot: bỏ `.github/prompts/` và `.vscode/mcp.json`; MCP vào `.mcp.json` (dùng chung với Claude Code); sinh `.github/hooks/ai-sdlc.json`; sửa `copilot-setup-steps.yml` (bỏ ghi chú "chưa xác minh", thêm trigger kiểm tra và `timeout-minutes`).
- Codex: sinh `.codex/hooks.json`. Kiro: thêm hook `PreToolUse` và `PromptSubmit`.
- Skill mới `sdd-steps-ai` gom hướng dẫn từng bước SDD (thay cho commands và prompt files).
- Hook `pre-edit` đọc payload của cả năm tool (`tool_input`, `toolArgs` dạng object hoặc chuỗi JSON, patch của `apply_patch`). Đường dẫn tương đối tính theo `cwd` trong payload. Với tool không hỗ trợ `ask`, sửa test đã khóa bị chặn hẳn.
- File hook dùng chung với người dùng (`.claude/settings.json`, `.codex/hooks.json`, `.cursor/hooks.json`): ai-sdlc chỉ sở hữu mục có `ai-sdlc hook`, giữ nguyên hook của người dùng, gỡ cài đặt chỉ xóa mục của mình.
- `sync`/`upgrade` xóa file bản cũ sinh ra mà bản mới không còn sinh; file đã bị sửa tay thì giữ và báo.

## Giai đoạn

| GĐ | Nội dung | Trạng thái |
|---|---|---|
| 1 | Package, tiện ích ghi file, engine bundle, cấu hình schema 2.0, nhận diện stack/lệnh/tool, nháp tự động (PORT-10), `init` (journal, dry-run, không tương tác), `status` | Xong |
| 2 | `doctor`, báo cáo cài đặt, `hooks install`, CI workflow, workflow theo lịch, CODEOWNERS, `.gitignore`/`.gitattributes`, `sync`, `uninstall` | Xong |
| 3 | SDD: `specify`, template, `approve` chuỗi hash, `lock-tests`, `run` (evidence), `diff-scope`, ma trận AC → test → evidence, `check` mở rộng (`--ci`) | Xong |
| 4 | Sinh AGENTS.md và adapter 5 tool, sub-agent, skill | Xong (định dạng chưa xác minh được ghi trong báo cáo cài đặt) |
| 5 | Credential (`secret`), quét secret, coverage, repo map, memory, handoff/resume, task claim, feedback, optimize, telemetry export, skill ngoài | Xong |
| 6 | Chạy thử trên repo mẫu, test, review, tài liệu | Xong, chờ người duyệt |

## Kết quả

Trạng thái: **ReadyForHumanReview**. Code chưa commit, nằm trên nhánh `feat/ai-sdlc-cli` (gốc `73d9d0a`).

### Đã làm

- Package `src/ai_sdlc/` (30 module, khoảng 6.700 dòng, chỉ thư viện chuẩn), lệnh `ai-sdlc` với 38 lệnh con; `pyproject.toml`; engine đóng gói trong `src/ai_sdlc/engine_data/` (sinh bằng `ai-sdlc dev bundle`).
- Catalog: thêm impact `ui` và tiêu chí `G02.02` (accessibility, trạng thái UI) theo SR4; tăng `revision` của catalog và workflows lên 2; sinh lại `generated/`.
- Test mới: `tests/test_ai_sdlc_cli.py` (56 test) phủ PORT-01..10, SEC-02..07, cài đặt, hook của năm tool, định dạng file sinh, `setup-github`, `memory import`, sops + age thật, Betterleaks/Gitleaks thật, coverage, memory, feedback, cowork, Kiro, telemetry. Test cũ giữ nguyên.
- Lệnh mới: `setup-github` (người admin bật branch protection qua `gh`), `memory import --from <tool>` (người dùng chạy).

### Kiểm chứng (chạy thật ngày 06/12/2026, Windows 11, Python 3.14.3)

| Kiểm tra | Kết quả |
|---|---|
| `python -m unittest discover -s tests` (có sops 3.13.3, age 1.4.0, gitleaks 8.30.1, betterleaks 1.10.1 cài qua winget) | 82 test, OK |
| `python scripts/sdlc.py check` | PASS |
| `ai-sdlc dev check-bundle`, `ai-sdlc check-definitions` | PASS |
| `pip install --no-build-isolation --no-index .` vào venv tạm, chạy `ai-sdlc version` | Chạy được, có đủ engine (20 skill) |
| Repo mẫu Python: `init --non-interactive` → specify → 5 cổng → test đỏ → khóa test → code → test xanh → `diff-scope` → `converge` | `ReadyForHumanReview`; báo cáo cài đặt 0 Failed |
| Git pre-commit hook trên repo mẫu (commit có token) | Cảnh báo, không chặn commit (đúng PORT-02/SEC-07: CI mới chặn) |
| Hook Claude qua stdin JSON: sửa `approvals/` / sửa test đã khóa / prompt có token / kết thúc phiên | exit 2 / hỏi người (`ask`) / exit 2 / ghi `handoff.md` |
| `ai-sdlc approve`, `secret set`, `setup-github`, `memory import` trong phiên Claude Code | Bị từ chối (human-only), exit 2 |
| Hook qua CLI trên repo mẫu: patch `apply_patch` của Codex sửa test đã khóa; `toolArgs` của Copilot sửa `approvals/`; Cursor sửa `src/` của task đã duyệt | exit 2 / exit 2 / exit 0 |
| sops + age thật: khóa age hậu lượng tử (`age1pq1…`, mặc định của age 1.4) tạo riêng cho lần thử, giá trị thử do script sinh | File mã hóa có `ENC[`, không chứa giá trị; thư mục tạm sạch; lệnh ngoài `allowed_commands` bị từ chối; `doctor_backend` không lỗi |
| `ai-sdlc run --secret demo_token -- python check_env.py` | Biến môi trường được tiêm (đúng độ dài); stdout và raw log chỉ còn `***secret:demo_token***` |
| `ai-sdlc scan --all` / `--history` với betterleaks rồi gitleaks trên repo tạm có khóa giả trong lịch sử | Cả hai scanner chạy; tìm khóa ở file đang theo dõi và ở commit đã xóa |
| betterleaks `dir` trên `src/`, `tests/`, `docs/`; gitleaks `dir` trên `src/` | Không có phát hiện (sau khi dựng chuỗi fixture `PASSWORD` lúc chạy) |

Bản duyệt trong test và repo mẫu được ghi qua Python API, đứng thay người duyệt có tên; CLI không cho agent tự duyệt.

### Khác hoặc bổ sung so với thiết kế

| Điểm | Lý do |
|---|---|
| Khóa test được ghi khi QA chạy `approve <REQ> test`; `lock-tests --check` cho agent xem trước; `lock-tests --as` (người) để khóa lại | Agent không được ghi `locks/` (luật 2 của AGENTS.md) |
| Bản duyệt Specify được coi là còn hiệu lực khi Clarify đã duyệt spec mới | Clarify sửa spec.md theo thiết kế; mọi thay đổi spec sau đó vẫn làm mất hiệu lực các cổng sau (PORT-03) |
| Evidence gắn với **trạng thái nguồn** (hash nội dung file, bỏ qua bản ghi của ai-sdlc) thay vì chỉ commit | Commit file evidence không làm evidence mất hiệu lực; vẫn đúng "Pass trên đúng mã nguồn" |
| Hash nội dung file chuẩn hóa xuống dòng LF | `core.autocrlf` trên Windows cho CRLF, CI Linux cho LF |
| CI đọc người duyệt từ `project.json` của **base**, kiểm review APPROVED trên đúng head commit qua GitHub API (`GITHUB_TOKEN`), hoặc commit ký khớp `approval.signers` | PR không tự thêm mình làm người duyệt được (PORT-08) |
| Khóa mới: `policy.unscoped_source_changes` (`fail`/`warn`), `ci.rerun`, `approval.signers` | Cần cho M1, chạy lại test trên CI và commit ký |
| Lệnh thêm: `next`, `configure`, `evidence`, `claims`; `run-evidence` là bí danh của `run` | Tiện cho agent và bootstrap (install doc mục 8) |
| Feedback lưu mỗi mục một file `feedback/FB-xxxx.json` | Đúng ai-sdlc-feedback.md mục 3 |

### Giới hạn và việc còn lại

- Điểm tài liệu tool chưa nói rõ (bảng "Đối chiếu định dạng lần 2"): `doctor` báo để người kiểm khi dùng lần đầu. Chưa chạy thử trong chính Cursor, Codex, Copilot, Kiro (máy này chỉ có Claude Code); hook của các tool đó mới được thử bằng payload mẫu qua stdin.
- Lỗi tìm thấy khi chạy thật và đã sửa:
  - Betterleaks/Gitleaks không còn lệnh `detect`. Nay dùng `dir` và `git`, không bật `--validation`, nên không gửi secret ra mạng.
  - sops không áp creation rule cho file tạm. Nay dùng `--filename-override`.
  - `path_regex` trong `.sops.yaml` nay nhận cả dấu `\` của đường dẫn Windows.
  - Khóa age hậu lượng tử dài hơn 62 ký tự từng bị cắt. Nay nhận đủ.
  - `init` từ chối khi người dán nhầm khóa age bí mật.
  - Hook tính đường dẫn tương đối theo thư mục của tiến trình. Nay tính theo `cwd` trong payload (Codex gửi đường dẫn tương đối).
- `setup-github` mới thử với `gh` giả lập (đường đi, payload, từ chối khi thiếu quyền); chưa gọi GitHub thật vì đó là thay đổi bảo mật của repo, người admin tự chạy.
- `memory import` tự tìm memory của Claude Code; các tool khác cần `--path` vì không có vị trí chuẩn được xác minh.
- Chưa làm: `feedback promote` tự gửi (chỉ soạn nháp, người gửi), Harness².
- Evidence ở máy là "tin nhưng kiểm": người sửa tay file evidence được thì CI chỉ bắt lỗi cấu trúc. Muốn chắc, đặt `ci.rerun: ["unit"]` để CI tự chạy lại test.
- Nhận diện agent bằng biến môi trường chỉ là lớp cản ở máy; quyền thật nằm ở CI + CODEOWNERS + branch protection (người admin bật).
