# DES — Thiết kế và kiến trúc

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: mọi lần update.

**Code có nằm đúng chỗ và giữ đúng ranh giới đã thống nhất không?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| DES-01 | high | Vi phạm ADR hoặc ranh giới module | Import xuyên tầng, module gọi thẳng nội bộ module khác | Đi qua interface công khai; muốn đổi luật thì viết ADR mới | G03.03 |
| DES-02 | high | Phụ thuộc vòng | A gọi B, B gọi lại A, trực tiếp hay qua module thứ ba | Tách phần chung hoặc đảo chiều phụ thuộc | G03.03 |
| DES-04 | high | Cùng một rule được cài ở nhiều nơi | Backend, worker, UI mỗi bên tự tính, có thể lệch nhau | Một nguồn sự thật; nơi khác dùng lại hoặc có contract test chung | G03.03 |
| DES-10 | high | Ghi chéo dữ liệu thuộc module khác | Hai service cùng ghi một bảng hoặc file | Một chủ sở hữu ghi; nơi khác gọi API hoặc event | G03.03 |
| DES-12 | high | Quyết định kiến trúc lớn không có review | Thêm datastore, queue, service, framework, đổi cách xác thực | Viết ADR và nhờ architecture owner duyệt | G03.03 |
| DES-03 | medium | Business rule nằm sai tầng | Rule trong controller, UI, SQL hoặc prompt thay vì domain/service | Chuyển về một nơi sở hữu rule | G03.03 |
| DES-05 | medium | Lộ chi tiết hạ tầng ra domain | Entity DB, DTO nhà cung cấp, HTTP client xuất hiện ở domain | Ánh xạ ở adapter | G03.03 |
| DES-06 | medium | Class hoặc hàm ôm nhiều trách nhiệm | Nhiều lý do để thay đổi, danh sách dependency dài | Tách theo trách nhiệm, chỉ trong phạm vi task | G03.03 |
| DES-07 | medium | Trừu tượng thừa | Interface một hiện thực, factory, option chưa ai dùng | Bỏ đi; thêm khi có nhu cầu thật | G03.03 |
| DES-08 | medium | Bỏ qua cơ chế sẵn có | Tự viết retry, cache, client, parser trong khi repo đã có | Dùng lại thành phần hiện có | G03.03 |
| DES-09 | medium | Trạng thái toàn cục ẩn | Singleton khả biến, biến static, module-level cache | Truyền tường minh, xác định vòng đời | G03.03 |
| DES-11 | medium | Tham số boolean đổi hẳn hành vi | Lời gọi dạng f(x, true, false) | Tách hàm hoặc dùng enum | G03.03 |
| DES-13 | medium | Gắn cứng một nhà cung cấp | Tên vendor, model hoặc đặc thù API nằm trong luồng chính | Đặt sau interface/capability và policy cấu hình | G03.03 |
