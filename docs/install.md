# Cài đặt, nâng cấp và quản lý phiên bản

Cần Python 3.9 trở lên và git. `<AI_SDLC>` là thư mục clone của repo ai-sdlc. Các lệnh không tự commit, push hay cài phần mềm.

## Cài vào project

```bash
<AI_SDLC>/install.sh
```

Trên Windows dùng `install.ps1`. Lệnh hỏi cài vào thư mục nào, rồi một câu chính:

1. **Đầy đủ**: cài tất cả. Nhấn Enter là chọn mục này.
2. **Gọn**: chỉ cho công cụ AI tìm thấy trên máy.
3. **Tự chọn**: hỏi từng phần, có giải thích.

Ở mọi câu hỏi, **nhấn Enter là chọn đầy đủ**. Gõ sai thì được hỏi lại. Trước khi ghi có bảng tóm tắt để xác nhận; bấm Ctrl+C lúc nào cũng dừng được mà chưa ghi gì.

### Không hỏi gì

```bash
<AI_SDLC>/install.sh <project> all
```

```bash
<AI_SDLC>/install.sh <project> default
```

Không cần AI. Ngôn ngữ, công cụ AI và lệnh build/test được đọc từ file trong project. Gặp file trùng thì dừng trước khi ghi. Tùy chọn khác thêm ở cuối, ví dụ `--git-init`.

### Làm sao biết đã đủ

Cuối lệnh cài, và mỗi lần chạy `python3 scripts/sdlc.py status`, có bảng kiểm tra từng phần:

| Dấu | Nghĩa |
|---|---|
| `✓` | Đủ |
| `–` | Chưa cài vì không chọn; dòng kết quả có lệnh để bổ sung |
| `✗` | Bị thiếu, bị sửa tay hoặc lỗi |

Dòng cuối là một trong ba kết luận: **ĐỦ**, **ĐÚNG NHƯ ĐÃ CHỌN** hoặc **CHƯA ỔN**. Bổ sung mọi phần còn thiếu:

```bash
python3 <AI_SDLC>/scripts/sdlc.py upgrade <project> --preset all
```

Phần mềm ngoài (ast-grep, ccusage…) không bắt buộc và không được tự cài; lệnh in sẵn câu lệnh để bạn chạy.

### Hai gói

| | `default` | `all` |
|---|---|---|
| Khung SDLC: gate, stack, workflow, skill, danh mục lỗi review, CI, tài liệu, prompt | Có | Có |
| Tự học từ lỗi ([chi tiết](learning.md)) | Bật | Bật |
| Công cụ AI ([chi tiết](harness.md)) | Phát hiện được; không thấy thì Claude | Claude, Codex, Copilot |
| Harness | Bộ tạo harness | Thêm 15 nhóm dựng sẵn cho Copilot |
| Tiết kiệm token có sẵn | 5 mục đề xuất | Cả 6 mục |
| Hướng dẫn dùng công cụ ngoài | Không | Cả 7 công cụ; bạn tự cài |

`all` đầy đủ nhất nhưng không phải nhẹ nhất: nhiều file hơn, và một số công cụ ngoài thêm token ở mỗi lượt. Nội dung chính xác của bản đang có: `python3 <AI_SDLC>/scripts/sdlc.py presets`.

### Tùy chọn

| Tùy chọn | Tác dụng |
|---|---|
| `--dry-run` | Dựng và kiểm tra thử, in danh sách thay đổi, không ghi |
| `--profiles java-spring,typescript-node` | Chọn stack sẵn; `none` để trống |
| `--token-options recommended` | Chọn sẵn mục tiết kiệm token; `none` hoặc danh sách id |
| `--preset default\|all` | Chọn sẵn gói; dùng được cho cả `init` và `upgrade` (`full` là tên khác của `all`) |
| `--providers claude,codex,copilot` | Công cụ AI; `auto` hoặc `all` |
| `--harness none\|core\|all` | Mức harness |
| `--learning on\|off` | Tự học và hook của Claude Code |
| `--no-ci` | Không cài GitHub workflow |
| `--yes` | Không hỏi gì |
| `--on-conflict stop\|keep\|replace` | Xử lý file đã có hoặc đã sửa tay; mặc định `stop` |

Sau khi cài còn hai việc của người: xác nhận lệnh trong `project.json` và viết rule nghiệp vụ vào `context.json`. Có thể tự viết, hoặc nhờ AI theo [init-prompt.md](../templates/init-prompt.md). Người phụ trách tự đổi `status` sang `configured`.

## Nâng cấp

```bash
python3 <AI_SDLC>/scripts/sdlc.py upgrade <project> --dry-run
```

```bash
python3 <AI_SDLC>/scripts/sdlc.py upgrade <project>
```

Lệnh in phần CHANGELOG giữa hai phiên bản. Chạy từ chính project thì phải chỉ nguồn:

```bash
python3 scripts/sdlc.py upgrade --source <đường dẫn hoặc URL> --ref v0.4.0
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
