# Bàn giao: ai-sdlc đang ở đâu

Bản 2026-12-24, viết ngay sau commit `52e603b` của nhánh `main`. File này dành cho người hoặc AI mở folder mà chưa biết gì về việc đã làm. Đọc xong thì chạy được test, biết việc nào còn dở và không làm lại điều đã quyết.

## Tóm tắt

- ai-sdlc là bộ quy trình và công cụ phát triển phần mềm có AI, cài được vào mọi project và dùng với Claude Code, Codex, Copilot, Grok Build.
- Có hai phần: `scripts/sdlc.py` (Python, cài đặt và quy trình) và `rust/` (binary `aisdlc`: vault, guard, sandbox, hub, console, tool dev, worker).
- Code theo [roadmap](docs/roadmap.md) đã viết xong. Bản 0.7.0 chạy trên Mac ngày 2026-12-24: 187 test Python qua; 443 test Rust qua. Console đã mở thử trên trình duyệt trong app Claude.
- **Chưa chạy lần nào** với tool AI thật, trên GitLab thật; `mac-test.sh` (thử cả Keychain) cũng chưa chạy.
- Việc tiếp theo: chạy `sh mac-test.sh` trên Mac rồi sửa những gì hỏng.

## Bắt đầu trên Mac

Cần Python 3.9 trở lên, git, Xcode Command Line Tools, [Rust](https://rustup.rs) và mạng (lần đầu tải thư viện từ crates.io).

1. Clone từ GitHub thì bỏ qua bước này. Bản zip không có `.git`, nên tạo git để xem được mình đã sửa gì:

   ```sh
   cd ai-sdlc
   git init -b main && git add -A && git commit -m "Import from zip"
   ```

2. Chạy toàn bộ test. Script ghi `mac-test.log` và thêm một mục thử `aisdlc-vault` vào Keychain:

   ```sh
   sh mac-test.sh
   ```

3. Cài vào một project thử. Thư mục phải có sẵn; chưa có git thì thêm `--git-init`:

   ```sh
   ./install.sh ~/duong-dan/project all
   ```

4. Thử một worker với tool AI thật. Tool phải đăng nhập sẵn, và lệnh này tốn phí:

   ```sh
   sh tools-test.sh claude     # hoặc codex, grok; "fake" là script giả, không tốn phí
   ```

Mang bản sửa về máy Windows: commit trên Mac, chạy `git format-patch <commit đầu tiên>`, rồi `git am *.patch` trong repo gốc.

## Đã làm

| Phần | Nội dung | Đọc thêm |
|---|---|---|
| Cài đặt | Một lệnh cho cả cài mới và nâng cấp trên macOS, Linux, Windows; tự nối guard và MCP | [install.md](docs/install.md) |
| Quy trình | Workflow, skill, 6 subagent review, gate có bằng chứng, harness cho 4 công cụ AI | [harness.md](docs/harness.md), [code-review.md](docs/code-review.md) |
| Tự học | Ghi lỗi lặp lại, người duyệt thành bài học, dùng lại ở phiên sau | [learning.md](docs/learning.md) |
| Bảo mật | Vault, guard chặn lệnh cấm, sandbox Docker, audit log có chuỗi hash | [security.md](docs/security.md), [zero trust](docs/design/ai-sdlc-zero-trust.md) |
| Tool dev | `env`, `http`, `mock`, `db`, `logs`, `bench`, `mail`, `fault`, `trace`, `profile`, `research`, `issue`, `code`, `changelog`, `sbom`, `test-report`, `json`, `kit`, `wait`, `fake` | [tools.md](docs/tools.md) mục 7 |
| Worker | Leader, spec-writer, planner, worker; chạy trên máy, trong container hoặc trong job CI; người duyệt spec, task và MR | [tools.md](docs/tools.md) mục 8, [thiết kế](docs/design/ai-sdlc-workers.md) |
| Console | Trang web local: audit, bài học, kho tri thức, bảng việc, công cụ, dịch vụ, cấu hình, worker, task, câu hỏi, báo cáo, ngân sách, log | [tools.md](docs/tools.md) mục 6 |

Code của worker và hub đã qua ba lượt review bảo mật; mọi phát hiện đã sửa hoặc ghi thành giới hạn trong tài liệu.

## Chưa kiểm trên hệ thật

- Mac: code mới qua kiểm tra kiểu cho cả Apple Silicon và Intel.
- Windows: engine Python và `install.ps1` đã chạy; `aisdlc.exe` chưa build lần nào.
- Claude Code, Codex, Copilot, Grok Build: cờ lệnh, hook, MCP viết theo tài liệu của từng hãng.
- Worker trong container thật, job trên GitLab thật, console trên trình duyệt thật.
- `aisdlc env install` với một bản runtime tải thật; `logs collect` qua SSH tới máy thật.

Danh sách đầy đủ từng việc: [roadmap mục 13](docs/roadmap.md#13-việc-còn-lại-kiểm-lại-toàn-bộ-2026-12-23).

## Chờ chủ dự án quyết

| Việc | Đang để tạm |
|---|---|
| Tên và email tác giả commit | Email là địa chỉ giả; nên sửa trước khi đẩy lên GitLab |
| Thời gian tối đa của một task | 480 phút |
| License bị chặn khi kiểm dependency | GPL-2.0, GPL-3.0, AGPL-3.0, SSPL-1.0 |
| Tag `v0.5.0` | Chưa gắn; nên chờ test trên Mac qua |

## Đã quyết, không bàn lại

Bảng đầy đủ ở [roadmap mục 12](docs/roadmap.md#12-quyết-định). Những điều hay bị hỏi lại nhất:

- **Tool của ai-sdlc tự viết và chạy trên máy (C9).** Cần code thì viết bằng Rust. Không dùng lại tool hay mã nguồn mở của bên khác, không dùng dịch vụ bên ngoài, dữ liệu nằm ở máy. Ngoại lệ đã chốt: crate cho SQLite, mã hóa, TLS (RS1) và engine `sdlc.py` giữ Python (RS2). Thêm ngoại lệ thì hỏi owner trước. Phần có từ trước mà chưa theo C9 thì không lấy làm mẫu cho tool mới.
- **Mọi tool phải có giao diện (C10).** Người dùng được trên trang `aisdlc console`, không chỉ bằng lệnh.
- **Bước cuối của mọi thay đổi là cập nhật phần cài đặt và nâng cấp (C11).** Trước khi báo xong, kiểm và sửa: `VERSION` cùng `rust/Cargo.toml` và `rust/Cargo.lock` (cùng một số), `CHANGELOG.md`, `.ai-sdlc/distribution.json`, `scripts/sdlc_install.py` (cài, `upgrade`, gỡ), câu hỏi trong `scripts/sdlc_wizard.py`, `docs/install.md`, `docs/tools.md`, rồi chạy test cài đặt. `upgrade` phải đưa được thay đổi tới máy đã cài.
- Tool mới viết bằng Rust. Crate ngoài chỉ dùng cho SQLite, mã hóa và TLS; phần khác tự viết.
- `sdlc.py` giữ Python và chỉ dùng thư viện chuẩn.
- Lưu trữ bằng SQLite. Kho tri thức là Markdown trong git, sửa trên nhánh.
- Cài thẳng vào repo của project; để context ngoài repo (`--linked`) là tùy chọn.
- AI không tự duyệt, không tự merge, không tự mở MR. Worker chỉ đẩy nhánh tính năng.
- Không làm MySQL, Oracle và named pipe. Không commit `rust/vendor/`.
- Làm trên một nhánh `main`. Remote `origin` là [NgocThanhLuong/ai-sdlc](https://github.com/NgocThanhLuong/ai-sdlc) trên GitHub.

## Cách làm việc

- Trả lời và viết tài liệu bằng tiếng Việt tự nhiên, câu ngắn, giữ thuật ngữ tiếng Anh. Code, commit và log bằng tiếng Anh.
- Nói việc bằng tên, không ném mã trần như "R-22". Nhắc tới MR thì kèm link.
- Chỉ báo điều đã chạy thật. Test hỏng hoặc bước bỏ qua thì nói rõ.
- Chọn cách ít code nhất mà vẫn đúng. Logic có rẽ nhánh thì kèm một test.
- Mỗi commit một mục đích. Đổi hành vi thì sửa tài liệu và [CHANGELOG.md](CHANGELOG.md) trong cùng thay đổi.
- File mới ở gốc repo hoặc trong `templates/` phải khai trong `.ai-sdlc/distribution.json`, nếu không test cài đặt báo lỗi.
- Không sửa tay `generated/`: sửa nguồn trong `.ai-sdlc/` rồi chạy `python3 scripts/sdlc.py generate`.

**Khi làm trên Windows:**

- Build và test Rust chỉ trong Docker, bằng `rust/dev.sh`.
- Không tự build `aisdlc.exe`, không chạy code đụng tới kho mật khẩu của Windows hoặc tiến trình khác.
- Báo người dùng trước khi chạy `rust/pg-test.sh`, vì script này sinh khóa TLS để test.

Không đưa mật khẩu, token hay khóa vào chat, code, tài liệu hoặc commit. Nhập bằng `aisdlc vault set`.

## Lệnh kiểm tra

| Việc | Trên Mac hoặc Linux có Rust | Trên Windows, qua Docker |
|---|---|---|
| Test Python | `python3 -m unittest discover -s tests` | Chạy trong container `python:3.9-bookworm`; chạy thẳng trên máy mất khoảng 25 phút |
| Test Rust | `cd rust && cargo test --no-fail-fast` | `sh rust/dev.sh test` |
| Lint Rust | `cd rust && cargo clippy --all-targets -- -D warnings` | `sh rust/dev.sh clippy --all-targets -- -D warnings` |
| Kiểm tra kiểu macOS, Windows | | `sh rust/mac-check.sh` |
| Luồng worker trọn vẹn, AI giả | `sh tools-test.sh fake` | `sh rust/verify.sh worker` |
| Định nghĩa quy trình | `python3 scripts/sdlc.py check-definitions` | `python scripts/sdlc.py check-definitions` |

## Lỗi dễ gặp lại

- **Mất quyền chạy của file `.sh`.** Git trên máy Windows này đặt `core.filemode=false`, nên `git reset` làm mất quyền đã stage. Sửa bằng `git update-index --chmod=+x <file>`. Nén zip bằng công cụ của Windows cũng làm mất quyền; hãy nén từ Linux hoặc Mac.
- **Python tên gì.** macOS và Linux gọi `python3`, Windows gọi `python`. `.claude/settings.json` dùng chung chỉ ghi được một tên, nên team dùng cả hai hệ có thể thấy `status` báo hook không chạy.
- **Test ghi vào stdin của `aisdlc`.** Lệnh bị từ chối có thể thoát trước khi đọc, nên bỏ qua lỗi ghi và kiểm kết quả lệnh.
- **Dữ liệu worker gửi lên là dữ liệu lạ.** Mọi lệnh git đọc dữ liệu đó phải có giới hạn dung lượng, bộ nhớ và thời gian, xem `git_limited` trong `rust/src/agents/launcher.rs`.
- **Test MCP của Rust cần biến `AISDLC_REPO`** trỏ tới gốc repo; thiếu biến thì test tự bỏ qua mà không báo hỏng.
