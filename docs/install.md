# Cài đặt, nâng cấp và quản lý phiên bản

Cần Python 3.9 trở lên và git. `<AI_SDLC>` là thư mục clone của repo ai-sdlc. Các lệnh không tự commit, push hay cài phần mềm.

## Cài vào project

```bash
python3 <AI_SDLC>/scripts/sdlc.py init <project>
```

Lệnh hỏi stack, các mục tiết kiệm token, rồi hỏi xác nhận trước khi ghi. Project chưa có git thì thêm `--git-init`.

| Tùy chọn | Tác dụng |
|---|---|
| `--dry-run` | Dựng và kiểm tra thử, in danh sách thay đổi, không ghi |
| `--profiles java-spring,typescript-node` | Chọn stack sẵn; `none` để trống |
| `--token-options recommended` | Chọn sẵn mục tiết kiệm token; `none` hoặc danh sách id |
| `--no-ci` | Không cài GitHub workflow |
| `--yes` | Không hỏi gì |
| `--on-conflict stop\|keep\|replace` | Xử lý file đã có hoặc đã sửa tay; mặc định `stop` |

Sau khi cài, dán prompt trong [init-prompt.md](../templates/init-prompt.md) vào phiên AI để điền phần cần hiểu nghiệp vụ. Người phụ trách tự đổi `status` sang `configured`.

## Nâng cấp

```bash
python3 <AI_SDLC>/scripts/sdlc.py upgrade <project> --dry-run
```

```bash
python3 <AI_SDLC>/scripts/sdlc.py upgrade <project>
```

Lệnh in phần CHANGELOG giữa hai phiên bản. Chạy từ chính project thì phải chỉ nguồn:

```bash
python3 scripts/sdlc.py upgrade --source <đường dẫn hoặc URL> --ref v0.2.0
```

`--ref` nhận tag, nhánh hoặc commit, và chạy đúng bộ cài của phiên bản đó. `--source` là URL nghĩa là tải và chạy code từ đó, nên chỉ dùng nguồn bạn tin. Muốn hạ phiên bản thì thêm `--allow-downgrade`; bản 0.1.0 chưa có bộ cài nên không hạ về được.

## Kiểm tra phiên bản

| Lệnh | Kết quả |
|---|---|
| `python3 scripts/sdlc.py version` | Phiên bản và commit nguồn đang cài; ở repo nguồn thì kèm danh sách tag |
| `python3 scripts/sdlc.py status` | File bị sửa tay, bị thiếu, cấu hình lỗi. Exit 1 nếu có file sai, 2 nếu không đọc được cấu hình |

## File nào thuộc về ai

| Loại | File | Khi nâng cấp |
|---|---|---|
| ai-sdlc quản lý | catalog, workflows, danh mục lỗi review, token-options, skills, schema, docs, `scripts/sdlc*.py`, workflow CI | Thay bằng bản mới nếu bạn chưa sửa |
| Khối quản lý | Phần giữa `ai-sdlc:begin` và `ai-sdlc:end` trong `AGENTS.md`, `CLAUDE.md`, `.gitattributes` | Chỉ thay trong khối |
| Của project | `project.json`, `context.json`, `debt.json`, `survey/`, `reports/` | Không ghi đè |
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

Lệnh gỡ cài đặt, git hook, CODEOWNERS, branch protection, adapter riêng cho Cursor/Copilot/Kiro và `doctor` mới ở mức [thiết kế nháp](design/ai-sdlc-install.md).
