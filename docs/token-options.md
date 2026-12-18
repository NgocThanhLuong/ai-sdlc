# Chọn công cụ tiết kiệm token khi init

```bash
python3 scripts/sdlc.py token-options
```

Trong terminal, lệnh hiện danh sách để chọn bằng số hoặc id. Khi AI chạy (không có terminal tương tác), lệnh chỉ in danh sách; AI phải hỏi người dùng rồi mới ghi lựa chọn:

```bash
python3 scripts/sdlc.py token-options --select ignore-context,compact-output
```

`--select recommended` chọn các mục đề xuất, `--select all` chọn tất cả, `--select none` bỏ chọn tất cả. Chạy lại lúc nào cũng được; kết quả thay thế lựa chọn cũ.

| Lệnh ghi vào | Nội dung |
|---|---|
| `.ai-sdlc/project.json` | `optimize.token_options`, tăng `revision` khi lựa chọn đổi |
| `AGENTS.md` | Khối `ai-sdlc-options`: hướng dẫn của đúng các mục đã chọn |
| `.claude/settings.json` | Luật `permissions.deny` khi chọn `ignore-context`; giữ nguyên luật của người dùng |
| `.cursorignore` | Khi project dùng Cursor và chọn `ignore-context` |

Công cụ ngoài không được chọn sẵn và không bao giờ được tự cài; lệnh chỉ báo tình trạng trên máy, license và việc người dùng cần làm. Danh sách lấy từ [thiết kế tối ưu](design/ai-sdlc-optimize.md). Chưa đo mức tiết kiệm thực tế trên project nào.

## Rút gọn output lệnh

```bash
python3 scripts/sdlc.py run unit
```

Tên lệnh lấy từ `commands` trong `project.json`: `unit` chạy mọi thành phần của `unit`, `unit.backend` chạy một thành phần. Dạng `run -- <lệnh>` chỉ nhận đúng lệnh đã khai, trừ khi bạn tự chạy trong terminal. Lý do: nếu nhận mọi lệnh, `run` sẽ thành đường vòng qua quyền của agent.

Log đầy đủ nằm ở `.ai-sdlc/runs/` (không commit) kèm sha256. Lệnh thành công chỉ in vài dòng cuối; lệnh lỗi in các dòng lỗi và 80 dòng cuối. Exit code giữ nguyên. Log có thể chứa dữ liệu mà lệnh in ra, nên không đưa thẳng vào PR.
