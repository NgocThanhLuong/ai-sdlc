# Chạy hoàn toàn local (không gọi mạng)

Bộ công cụ của repo này (`scripts/sdlc*.py`) chạy offline hoàn toàn. Tài liệu này ghi lại kết quả kiểm tra và cơ chế bảo vệ đã có, đối chiếu với code hiện hành.

## Kiểm tra đã thực hiện

Ngày kiểm tra: 2026-12-21, trên bản working tree của `main`.

| Hạng mục | Kết quả |
|---|---|
| HTTP client trong code Python | Không có — không import `requests`/`httpx`/`urllib.request` để gọi mạng |
| Dependency ngoài | Không có — `scripts/sdlc*.py` chỉ dùng thư viện chuẩn Python, không có lockfile package |
| Lệnh hệ thống script gọi | Chỉ `git` và command khai trong `project.json` (`run`) |
| Harness kèm repo | Script local, không gọi mạng; có test giữ điều này (`tests/test_harness.py`) |
| CI template | `templates/ci-github.yml`: chỉ `permissions: contents: read`, action ghim theo SHA, `persist-credentials: false` |

Xem thêm [Bảo mật và giới hạn](security.md) — tài liệu chuẩn của repo, mô tả mô hình tin cậy và giới hạn đã biết.

## Cơ chế đã có sẵn, không cần thêm cấu hình

- **Log và backup không commit**: installer tự đặt `.gitignore` chứa `*` ngay trong `.ai-sdlc/runs/`, `.ai-sdlc/backup/` và thư mục lessons, và tạo thư mục ở chế độ `0700` ([sdlc.py](../scripts/sdlc.py), [sdlc_install.py](../scripts/sdlc_install.py), [sdlc_learn.py](../scripts/sdlc_learn.py)).
- **`.env` và file nhạy cảm** đã nằm trong `.gitignore` gốc của repo.
- **Generated views** (`generated/`) được commit có chủ đích: CI dùng `sdlc.py check` để đối chiếu chúng với nguồn đã duyệt. Không ignore thư mục này.

## Khi cài vào project khác

`project.json` của repo ai-sdlc ở trạng thái `example-unconfigured` — cấu hình ví dụ, không phải cấu hình cho project nhận cài. Project cài mới nhận bản trống từ `templates/project.json`. Muốn project cài chạy lệnh build/test local, khai command trong `.ai-sdlc/project.json` của chính project đó rồi dùng `python3 scripts/sdlc.py run <tên>`. Tests của engine chạy bằng:

```bash
python3 -m unittest discover -s tests -v
python3 scripts/sdlc.py check
```

## Việc người dùng nên làm (theo security.md)

- Không cho phép sẵn `python3 scripts/sdlc.py *` cho agent; chỉ cho các lệnh đọc.
- Bật branch protection và CODEOWNERS cho `.ai-sdlc/`, `scripts/sdlc*.py`, `.github/workflows/`.
- Xem lại diff sau mỗi lần `upgrade` trước khi commit.
