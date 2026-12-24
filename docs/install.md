# Cài đặt, nâng cấp và quản lý phiên bản

Một lệnh cho cả hai việc: project chưa có thì cài mới, project đã có thì nâng cấp và bổ sung phần thiếu. Cần Python 3.9 trở lên và git, không cần AI. `<AI_SDLC>` là thư mục clone của repo ai-sdlc. Lệnh không commit, không push.

## Cài hoặc nâng cấp

| Máy | Lệnh |
|---|---|
| macOS, Linux | `<AI_SDLC>/install.sh <project> all` |
| Windows (PowerShell) | `<AI_SDLC>\install.ps1 <project> all` |
| Windows, khi máy chặn chạy file `.ps1` | `python <AI_SDLC>\scripts\sdlc.py install <project> all` |

- `all`: đủ mọi phần, không hỏi. `default`: bản gọn, không hỏi.
- Bỏ `all` thì lệnh hỏi từng phần, có giải thích. Bỏ cả `<project>` thì lệnh hỏi thư mục trước. **Nhấn Enter là chọn mục đầy đủ**; gõ sai được hỏi lại; Ctrl+C lúc nào cũng dừng được mà chưa ghi gì.
- Chạy trong CI hay qua agent, không có `all`: project mới nhận gói `default`, project đã cài chỉ cập nhật các phần đang có.
- Gặp file bạn đã sửa thì dừng trước khi ghi. Thêm `--on-conflict keep` hoặc `replace` ([File nào thuộc về ai](#file-nào-thuộc-về-ai)).

Trên Windows mọi lệnh `python3` trong tài liệu gõ là `python`.

### Công cụ `aisdlc`

`aisdlc` là binary Rust: chặn lệnh nguy hiểm (guard), vault, MCP, hub cho worker, bảng việc, các tool dev và trang web để dùng chúng. Không có nó thì các phần khác vẫn chạy đủ.

| `--tools` | Tác dụng |
|---|---|
| `build` | Build từ `rust/` bằng `cargo install`, rồi nối guard và MCP vào công cụ AI. Lần đầu mất vài phút, tải thư viện từ crates.io. Cần [Rust](https://rustup.rs), và trên macOS cần Xcode Command Line Tools |
| `path` | Dùng bản đang có trên `PATH` |
| `skip` | Không build, không nối |

`all` trên macOS và Linux mặc định là `build`, trên Windows là `path`: file `.exe` tự build không có chữ ký, phần mềm giám sát của công ty có thể cảnh báo, nên bạn phải tự thêm `--tools build`.

`aisdlc` cùng số phiên bản với nguồn. Trên macOS và Linux có `cargo`, `upgrade` một project đang nối guard hoặc MCP mà thấy bản trên máy cũ hơn thì tự build lại (tải thư viện từ crates.io); giữ bản cũ thì thêm `--tools path`. Windows chỉ cảnh báo, bạn thêm `--tools build`. Công cụ mới dùng được trên trang `aisdlc console`, xem [tools.md](tools.md) mục 6.

Lần nâng cấp nào cũng làm mới các mục guard và MCP đã nối, giữ nguyên đường dẫn `--binary` bạn đã chọn, và gỡ chúng khỏi công cụ AI không còn dùng. Gói `all` nối thêm phần chưa có. Git hook (`pre-commit`, `pre-push`) không tự cài vì nó chặn commit vào nhánh chính; bật bằng `python3 scripts/sdlc.py guard enable --git`.

### Làm sao biết đã đủ

Cuối lệnh cài, và mỗi lần chạy `python3 scripts/sdlc.py status`, có bảng kiểm tra từng phần:

| Dấu | Nghĩa |
|---|---|
| `✓` | Đủ |
| `–` | Chưa cài vì không chọn; dòng kết quả có lệnh để bổ sung |
| `✗` | Bị thiếu, bị sửa tay hoặc lỗi |

Dòng cuối là một trong ba kết luận: **ĐỦ**, **ĐÚNG NHƯ ĐÃ CHỌN** hoặc **CHƯA ỔN**. Bổ sung mọi phần còn thiếu:

```bash
<AI_SDLC>/install.sh <project> all
```

Dòng "Công cụ aisdlc" chỉ để biết: máy không có `aisdlc` thì kết luận vẫn là ĐỦ.

Phần mềm ngoài (ast-grep, ccusage…) không bắt buộc và không được tự cài; lệnh in sẵn câu lệnh để bạn chạy.

### Hai gói

| | `default` | `all` |
|---|---|---|
| Khung SDLC: gate, stack, workflow, skill, danh mục lỗi review, CI, tài liệu, prompt | Có | Có |
| Tự học từ lỗi ([chi tiết](learning.md)) | Bật | Bật |
| Công cụ AI ([chi tiết](harness.md)) | Phát hiện được; không thấy thì Claude | Claude, Codex, Copilot, Grok Build |
| Harness | Bộ tạo harness | Thêm 15 nhóm dựng sẵn cho Copilot |
| Tiết kiệm token có sẵn | 5 mục đề xuất | Cả 6 mục |
| Hướng dẫn dùng công cụ ngoài | Không | Cả 7 công cụ; bạn tự cài |
| `aisdlc` | Lần cài đầu nối guard nếu có trên `PATH` | Build (macOS, Linux), nối guard và MCP |

`all` đầy đủ nhất nhưng không phải nhẹ nhất: nhiều file hơn, và một số công cụ ngoài thêm token ở mỗi lượt. Nội dung chính xác của bản đang có: `python3 <AI_SDLC>/scripts/sdlc.py presets`.

### Tùy chọn

| Tùy chọn | Tác dụng |
|---|---|
| `--dry-run` | Dựng và kiểm tra thử, in danh sách thay đổi, không ghi |
| `--profiles java-spring,typescript-node` | Chọn stack sẵn; `auto` (mặc định) tự nhận diện từ file build và file mã nguồn; `none` để trống |
| `--token-options recommended` | Chọn sẵn mục tiết kiệm token; `none` hoặc danh sách id |
| `--preset default\|all` | Chọn sẵn gói; dùng được cho cả `install`, `init` và `upgrade` (`full` là tên khác của `all`) |
| `--providers claude,codex,copilot,grok` | Công cụ AI; `auto` hoặc `all` |
| `--harness none\|core\|all` | Mức harness |
| `--learning on\|off` | Tự học và hook của Claude Code |
| `--no-ci` | Không cài GitHub workflow |
| `--tools build\|path\|skip` | Công cụ `aisdlc`, xem ở trên |
| `--no-guard`, `--no-mcp` | Không bật guard, không nối MCP |
| `--git-init` | Tạo git nếu thư mục chưa có |
| `--yes` | Không hỏi gì |
| `--on-conflict stop\|keep\|replace` | Xử lý file đã có hoặc đã sửa tay; mặc định `stop` |

Đổi ngôn ngữ sau khi cài: `python3 scripts/sdlc.py profiles auto` thêm ngôn ngữ mới thấy trong code; `profiles swift,go` đặt lại danh sách.

Rust cài bằng rustup nhưng `~/.cargo/bin` chưa nằm trên `PATH` thì trình cài đặt vẫn tìm thấy `cargo`. Khi hỏi từng phần, nó xin phép thêm một dòng vào file khởi động của shell (`~/.zshenv` với zsh); với `all` nó chỉ in lệnh để bạn tự chạy.

Sau khi cài còn hai việc của người: xác nhận lệnh trong `project.json` và viết rule nghiệp vụ vào `context.json`. Có thể tự viết, hoặc nhờ AI theo [init-prompt.md](../templates/init-prompt.md). Người phụ trách tự đổi `status` sang `configured`.

## Nâng cấp

Cập nhật bản clone của ai-sdlc, rồi chạy lại đúng lệnh cài. Xem trước mà không ghi: thêm `--dry-run`. Lệnh in phần CHANGELOG giữa hai phiên bản.

`install` tự chọn giữa `init` và `upgrade`; hai lệnh đó vẫn dùng riêng được. `upgrade <project>` không kèm `--preset` chỉ cập nhật các phần đang có. Chạy từ chính project thì phải chỉ nguồn:

```bash
python3 scripts/sdlc.py upgrade --source <đường dẫn hoặc URL> --ref v0.5.0
```

`--ref` nhận tag, nhánh hoặc commit, và chạy đúng bộ cài của phiên bản đó. `--source` là URL nghĩa là tải và chạy code từ đó, nên lệnh chỉ nhận URL khi bạn tự chạy trong terminal và xác nhận commit. Muốn hạ phiên bản thì thêm `--allow-downgrade`; bản 0.1.0 chưa có bộ cài nên không hạ về được.

## Gỡ cài đặt

```bash
python3 <AI_SDLC>/scripts/sdlc.py uninstall <project> --dry-run
```

```bash
python3 <AI_SDLC>/scripts/sdlc.py uninstall <project>
```

- Gỡ file do ai-sdlc quản lý, hook tự học, `generated/`, các khối trong `AGENTS.md`, `CLAUDE.md`, `.gitattributes`, `.cursorignore` và luật `deny` đã thêm.
- Giữ dữ liệu của project trong `.ai-sdlc/`: `project.json`, `context.json`, `debt.json`, khảo sát, báo cáo, log, bản sao lưu. Cài lại sau này sẽ dùng tiếp.
- File bạn đã sửa thì dừng lại hỏi; `--on-conflict keep` để lại, `replace` sao lưu rồi gỡ.
- `--purge` xóa cả `.ai-sdlc/`, không hoàn tác được với file chưa commit. Phải gõ tên thư mục project, hoặc truyền `--confirm "<tên>"`.
- Không có terminal thì cần `--yes`. Agent AI chỉ chạy khi người dùng yêu cầu gỡ.

## Kiểm tra phiên bản

| Lệnh | Kết quả |
|---|---|
| `python3 scripts/sdlc.py version` | Phiên bản và commit nguồn đang cài; ở repo nguồn thì kèm danh sách tag |
| `python3 scripts/sdlc.py status` | File bị sửa tay, bị thiếu, cấu hình lỗi. Exit 1 nếu có file sai, 2 nếu không đọc được cấu hình |

## File nào thuộc về ai

| Loại | File | Khi nâng cấp |
|---|---|---|
| ai-sdlc quản lý | harness, catalog, workflows, danh mục lỗi review, token-options, skills, schema, docs, `scripts/sdlc*.py`, workflow CI | Thay bằng bản mới nếu bạn chưa sửa |
| Khối quản lý | Phần giữa `ai-sdlc:begin` và `ai-sdlc:end` trong `AGENTS.md`, `CLAUDE.md`, `.gitattributes` | Chỉ thay trong khối |
| Của project | `project.json`, `context.json`, `debt.json`, `lessons/`, `survey/`, `reports/` | Không ghi đè |
| Sinh ra | `generated/` | Sinh lại |

Bạn đã sửa file do ai-sdlc quản lý thì lệnh dừng trước khi ghi và liệt kê từng file:

- `--on-conflict keep`: giữ bản của bạn; phần mới của file đó chưa được nhận, lần sau sẽ hỏi lại.
- `--on-conflict replace`: lưu bản của bạn vào `.ai-sdlc/backup/` (không commit), rồi thay.

Lựa chọn áp cho mọi file xung đột trong lần chạy. Trạng thái mới được dựng và kiểm tra ở thư mục tạm trước; lỗi khi đang ghi thì các file được trả về như cũ.

## Phát hành phiên bản mới của ai-sdlc

1. Sửa nguồn. File mới phải khai trong `.ai-sdlc/distribution.json` của repo nguồn: cài vào đâu, hoặc lý do không cài. Thiếu khai báo thì `check-definitions`, `init` và test đều báo lỗi.
2. Tăng `VERSION`, thêm mục cùng số ở đầu `CHANGELOG.md`. Đổi định dạng thì ghi phần "Cần làm khi nâng cấp".
3. Chạy `generate`, `check-definitions`, `check` và toàn bộ test.
4. Commit, rồi gắn tag `v<VERSION>` để project chọn được bằng `--ref`.

## Chưa có

Git hook, CODEOWNERS, branch protection, adapter riêng cho Cursor/Kiro và `doctor` mới ở mức [thiết kế nháp](design/ai-sdlc-install.md).
