# RCT — React và frontend build

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: stack typescript-node; khi diff chạm tới.

**State, effect và dữ liệu server có đồng bộ đúng khi người dùng thao tác nhanh?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| RCT-01 | high | useEffect thiếu dependency hoặc lặp vô hạn | Tắt exhaustive-deps, object/hàm tạo mới mỗi render | Đưa vào trong effect, ổn định tham chiếu | G02.01 |
| RCT-03 | high | Race khi fetch trong effect | Đổi ID nhanh, response cũ ghi đè | Cờ ignore/AbortController hoặc thư viện query | G02.01 |
| RCT-05 | high | Stale closure | setInterval, handler socket giữ state cũ | Functional update hoặc ref | G02.01 |
| RCT-06 | high | Sửa trực tiếp state | push/sort trên mảng state | Tạo bản mới | G02.01 |
| RCT-09 | high | Optimistic update không hoàn tác | Server lỗi mà UI vẫn báo xong | Rollback và báo lỗi | G02.01 |
| RCT-13 | high | Biến VITE_/NEXT_PUBLIC_ chứa bí mật | Giá trị nằm trong bundle | Gọi qua server | G05.01 |
| RCT-14 | high | Server action/route handler Next không kiểm quyền | Coi như hàm nội bộ nhưng gọi được từ ngoài | Xác thực và validate trong từng action | G05.02 |
| RCT-02 | medium | Dùng effect để tính giá trị dẫn xuất | setState trong effect từ props | Tính khi render | T02 |
| RCT-04 | medium | Effect không cleanup | StrictMode chạy hai lần lộ ra subscription/timer đôi | Trả cleanup; không tắt StrictMode để né | G08.01 |
| RCT-07 | medium | key sai | Index hoặc random làm mất focus, giữ nhầm state | ID ổn định | G02.01 |
| RCT-08 | medium | Input chuyển giữa controlled và uncontrolled | value undefined rồi có giá trị | Giá trị khởi đầu rõ ràng | G02.01 |
| RCT-10 | medium | Cache query không invalidate hoặc khóa thiếu tham số | Sau mutation danh sách vẫn cũ | Khóa đủ tham số, invalidate đúng phạm vi | G08.01 |
| RCT-11 | medium | Render thừa trên danh sách lớn | Context giá trị mới mỗi render, hàm inline vào item memo | Profiler trước, rồi tách context/ảo hóa | G08.01 |
| RCT-12 | medium | Thiếu error boundary | Một component lỗi làm trắng trang | Boundary theo vùng | G09.03 |
| RCT-15 | medium | Lệch hydration | Date.now, window, random khi render server | Chuyển vào effect hoặc truyền từ server | G02.01 |
| RCT-16 | medium | Test theo chi tiết hiện thực | Kiểm state nội bộ, class CSS, bỏ qua act warning | Testing Library theo role/text, findBy | T04 |
