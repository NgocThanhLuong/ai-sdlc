# Review code sau mỗi lần update

Danh mục lỗi nằm ở [.ai-sdlc/review-checks.json](../.ai-sdlc/review-checks.json), bản đọc được ở [generated/review/index.md](../generated/review/index.md). Mỗi lỗi có mã cố định, mức độ, dấu hiệu nhận biết, cách xử lý và tiêu chí gate liên quan.

## Cách dùng

```bash
python3 scripts/sdlc.py review-plan --summary
```

Lệnh so `HEAD` với working tree (kể cả file mới chưa track) và chọn category liên quan. Trước khi mở PR:

```bash
python3 scripts/sdlc.py review-plan --base main --head HEAD --summary
```

| Tùy chọn | Tác dụng |
|---|---|
| bỏ `--summary` | In luôn toàn bộ checklist của các category được chọn |
| `--min-severity high` | Chỉ lấy critical và high |
| `--add K8S SPS` | Thêm category mà mẫu không bắt được |
| `--coverage` | In khung JSON `review_coverage` cho báo cáo |
| `--repo <path>` | Xem diff của repo khác bằng danh mục ở đây |

## Nhóm category

| Nhóm | Category |
|---|---|
| Luôn soi | REQ, COR, ERR, DES, MNT, SEC, PRV, TST, OBS, AIC, DOC |
| Theo nội dung thay đổi | API, EVT, WFL, CNC, DAT, MIG, PER, RES, CFG, DEP, UI, LLM, FIL |
| Java/Spring | JVL, JVC, SPC, SPW, SPS, SPT, SPD, SPM, SPX, SPO, SPQ |
| JavaScript/TypeScript | JSL, NOD, RCT |
| Python | PYL, PYF, PYD |
| Go, C/C++, C#, Rust | GOL, CCP, NET, RST |
| Swift (macOS, iOS) | SWF, APL |
| Hạ tầng và triển khai | DKR, K8S, IAC, NWK, CIC, DPL, DBO, SHL |

## Luật của báo cáo

- Category luôn soi và category `always` của profile đã chọn không được `N/A`.
- Mỗi impact đã khai phải có ít nhất một category liên quan được `Reviewed`.
- Mọi dòng coverage cần `notes`: đã xem gì, hoặc vì sao không áp dụng.
- Finding cần mã lỗi (hoặc `OTHER`), vị trí, tóm tắt và tình huống gây hỏng cụ thể.
- Hạ mức so với danh mục cần `severity_reason`. Critical/high còn mở thì báo cáo không hợp lệ; medium/low còn mở cần `disposition`.

## Thêm hoặc sửa lỗi

Nên sửa ở repo ai-sdlc, phát hành bản mới rồi `upgrade` các project. Sửa thẳng trong project vẫn được, nhưng `status` báo file đã sửa tay và mỗi lần nâng cấp phải chọn giữ hay thay. Sau khi sửa `review-checks.json`, chạy `generate` rồi `check-definitions` và `check`. Không dùng lại mã đã xóa, không đổi nghĩa của mã cũ. Lỗi lọt ra production hoặc finding `OTHER` lặp lại là ứng viên để thêm vào danh mục.

## Giới hạn

Việc chọn category dựa trên mẫu đường dẫn và nội dung nên có thể sót hoặc thừa. Validator kiểm cấu trúc, không chứng minh reviewer đã đọc code. Danh mục đang ở trạng thái `proposed` cho tới khi project duyệt.
