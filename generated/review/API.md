# API — Hợp đồng API

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: khi diff chạm tới; impact: api.

**Client đang chạy có bị hỏng sau thay đổi này không?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| API-01 | high | Breaking change với client cũ | Xóa/đổi tên field, đổi kiểu, thêm field bắt buộc, siết validation | Thêm mới trước, deprecate, xóa sau khi client đã chuyển | G07.01 |
| API-02 | high | Đổi ý nghĩa field nhưng giữ tên | Cùng tên nhưng khác đơn vị, múi giờ, tập giá trị | Field mới hoặc phiên bản mới | G07.01 |
| API-05 | high | Đầu vào không được validate ở server | Thiếu độ dài, khoảng, định dạng, số phần tử | Validate tại boundary và trả lỗi từng trường | G05.02 |
| API-06 | high | Danh sách không giới hạn | Không phân trang, hoặc page size do client quyết không trần | Phân trang, giới hạn tối đa | G08.01 |
| API-08 | high | POST bị gọi lại tạo bản ghi trùng | Client retry hoặc bấm đúp | Idempotency key hoặc unique constraint | G09.02 |
| API-09 | high | Ghi đè mất cập nhật | PUT/PATCH không có version/ETag khi nhiều người sửa | Optimistic lock, trả 409/412 | G06.01 |
| API-03 | medium | Sai mã HTTP | 200 cho lỗi, 500 cho lỗi client, 404/403/409/422 dùng lẫn | Theo bảng mã lỗi chung | G07.01 |
| API-04 | medium | Cấu trúc lỗi không thống nhất | Mỗi endpoint một dạng body lỗi | Dùng chung một error contract có code máy đọc được | G07.01 |
| API-07 | medium | Phân trang không ổn định | Không có thứ tự cố định, offset trên dữ liệu đang đổi | Cursor hoặc sort theo khóa duy nhất | G07.01 |
| API-10 | medium | PATCH không phân biệt null và vắng mặt | Trường không gửi bị xóa về null | Quy định rõ semantics và test cả hai | G07.01 |
| API-11 | medium | GET có tác dụng phụ | GET tạo, sửa dữ liệu hoặc kích hoạt job | Chuyển sang POST | G07.01 |
| API-12 | medium | Enum mới làm client cũ vỡ | Trả giá trị mới mà client parse chặt | Thông báo, cho client xử lý giá trị lạ | G07.01 |
| API-13 | medium | Thao tác dài chạy trong request | Request chờ vài chục giây, proxy timeout | Trả 202 và endpoint theo dõi | G07.01 |
| API-14 | medium | Header cache sai | Dữ liệu riêng tư bị cache chung hoặc dữ liệu cũ bị giữ | Cache-Control đúng, Vary theo xác thực | G07.01 |
