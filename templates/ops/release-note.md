# Release note: <tên service> <phiên bản>

Ngày: <yyyy-mm-dd> · Ticket: <mã> · Người duyệt: <tên>

## Thay đổi

| Repo | Thay đổi | Commit hoặc MR |
|---|---|---|
| <repo> | <một dòng: người dùng thấy gì khác> | <link> |

## Thứ tự triển khai

1. <bước, ví dụ: chạy migration `0042`>
2. <bước, ví dụ: triển khai service A>
3. <bước>

Thứ tự này quan trọng khi service mới cần schema mới hoặc cấu hình mới: ghi rõ cái nào phải lên trước.

## Cấu hình và dữ liệu cần chuẩn bị

| Khóa hoặc bảng | Giá trị | Ghi chú |
|---|---|---|
| <khóa cấu hình> | <giá trị hoặc nơi lấy> | <khi nào cần> |

## Kiểm tra sau triển khai

Xem [post-release-checklist.md](post-release-checklist.md). Ghi kết quả từng mục.

## Giới hạn đã biết

- <việc chưa làm hoặc hành vi cần chú ý>

## Rollback

- Code: <cách quay lại phiên bản trước>
- Dữ liệu: <migration có đảo được không; nếu không, cách khôi phục> (xem [recovery.md](recovery.md))
