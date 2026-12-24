# OpenAPI viết trước, code viết sau

Hợp đồng API là một file (`openapi.yaml`) nằm trong git, được duyệt trước khi có code. Người dùng API, người viết test và AI cùng đọc một nguồn.

## Quy trình

1. Viết hoặc sửa `openapi.yaml` trên một nhánh. Mỗi endpoint có: mô tả một câu, tham số, schema request, **mọi** response (kể cả 400, 401, 403, 404, 409, 5xx), ví dụ.
2. Người duyệt hợp đồng (owner API và một người dùng API). Đổi không tương thích (xóa trường, đổi kiểu, thêm trường bắt buộc) cần quyết định riêng và ghi ADR ([adr.md](adr.md)).
3. Viết test hợp đồng từ file này (mỗi response trong file có một test) trước khi viết code.
4. Viết code cho đến khi test hợp đồng pass.
5. CI so file với code: endpoint có trong code mà không có trong file, hoặc ngược lại, thì fail.

## Checklist cho một endpoint

- [ ] Tên và đường dẫn theo quy ước của service (số nhiều, không có động từ trong đường dẫn)
- [ ] Mọi trường có kiểu, giới hạn (độ dài, khoảng giá trị) và mô tả
- [ ] Lỗi có định dạng chung (mã lỗi, thông điệp, `trace_id`), không lộ chi tiết nội bộ
- [ ] Phân quyền ghi rõ (ai gọi được; kiểm tra quyền trên từng đối tượng, không chỉ trên endpoint)
- [ ] Phân trang và sắp xếp cho danh sách; có giới hạn trên của kích thước trang
- [ ] Idempotency cho thao tác ghi có thể bị gọi lại
- [ ] Ví dụ request và response chạy được với `aisdlc mock from-openapi` (đọc cả `.yaml` và `.json`)

`aisdlc mock from-openapi` đọc file này để dựng mock, và `aisdlc http` chạy collection kiểm thử lên mock hoặc môi trường thật.
