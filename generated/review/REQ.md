# REQ — Yêu cầu và phạm vi thay đổi

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: mọi lần update.

**Diff có làm đúng và đủ điều được yêu cầu, không hơn không kém?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| REQ-01 | high | AC không có code tương ứng | Đi từng AC trong spec, không chỉ ra được dòng code hiện thực nó | Bổ sung phần thiếu hoặc ghi rõ AC nào để lại task khác | G01.02 |
| REQ-02 | high | Hành vi trái với business rule đã duyệt | So điều kiện, trạng thái, công thức trong code với rule có ID; khác nhau dù chỉ ở biên | Sửa code theo rule; nếu rule sai thì sửa spec và duyệt lại trước | G01.02 |
| REQ-03 | high | Tự bịa rule chưa được duyệt | Code xử lý tình huống spec không nhắc tới hoặc đang ghi là unknown | Dừng ở Blocked, hỏi owner, ghi quyết định vào spec | G01.01 |
| REQ-07 | high | Bugfix chỉ chữa triệu chứng | Thêm null check, try/catch hoặc giá trị mặc định mà không giải thích vì sao dữ liệu sai xuất hiện | Tìm và sửa nơi sinh ra trạng thái sai; thêm regression test | G02.01 |
| REQ-08 | high | Sửa một chỗ, sót các chỗ cùng lỗi | Tìm cùng pattern ở nơi khác trong repo: hàm song sinh, nhánh khác, client khác | Sửa hết hoặc ghi debt có danh sách vị trí | G02.01 |
| REQ-09 | high | Đổi hành vi dùng chung mà không kiểm tra nơi gọi | Hàm, hằng số, schema dùng chung bị đổi; chưa tìm hết caller | Liệt kê caller, kiểm tra từng nơi, thêm test cho nơi rủi ro | G02.01 |
| REQ-04 | medium | Review theo spec đã cũ | Revision của spec/ADR trong PR khác revision hiện hành | Đọc lại diff theo đúng revision mới | G01.01 |
| REQ-05 | medium | Trộn refactor vào feature hoặc bugfix | Có nhóm file đổi tên, format, di chuyển không phục vụ mục tiêu PR | Tách PR riêng | G03.02 |
| REQ-06 | medium | Diff quá lớn để review thật | Nhiều mục tiêu độc lập trong một PR, hoặc reviewer không thể giải thích từng nhóm file | Tách theo mục tiêu; phần sinh tự động để commit riêng | G03.02 |
| REQ-10 | medium | Thay đổi hành vi không được nêu trong mô tả PR | Giá trị mặc định, thứ tự, text, timeout đổi mà mô tả im lặng | Nêu rõ trước/sau hoặc hoàn tác | G01.02 |
| REQ-11 | medium | File không liên quan lọt vào PR | File IDE, output build, data mẫu, log, file tạm | Gỡ khỏi PR và thêm ignore nếu cần | G03.02 |
| REQ-12 | medium | Feature làm dở nhưng người dùng thấy được | Nút, route, option đã lộ ra nhưng phía sau chưa có hoặc trả stub | Ẩn sau flag hoặc hoàn thiện | G01.02 |
