# UI — Giao diện và trải nghiệm

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: khi diff chạm tới.

**Người dùng thấy gì khi đang tải, rỗng, lỗi, mạng chậm hoặc dùng bàn phím?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| UI-02 | high | Bấm nhiều lần gửi nhiều lần | Nút không khóa khi đang gửi | Khóa nút, idempotency ở server | G09.02 |
| UI-03 | high | Dữ liệu cũ đè dữ liệu mới | Đổi bộ lọc nhanh, response trước về sau | AbortController hoặc kiểm tra khóa request | G02.01 |
| UI-04 | high | useEffect thiếu dependency hoặc lặp vô hạn | Tắt rule exhaustive-deps, object tạo mới mỗi render | Sửa dependency, ổn định tham chiếu | G02.01 |
| UI-08 | high | Mất dữ liệu đang nhập | Refetch hoặc lỗi gửi làm form bị reset | Giữ bản nháp, chỉ đồng bộ khi chưa sửa | G02.01 |
| UI-09 | high | Hành động không thể hoàn tác thiếu xác nhận | Xóa, publish, chạy job tốn tiền chỉ một cú bấm | Xác nhận nêu rõ đối tượng và hậu quả | G02.01 |
| UI-01 | medium | Thiếu trạng thái tải, rỗng hoặc lỗi | Chỉ vẽ khi có dữ liệu | Thiết kế đủ bốn trạng thái | G02.01 |
| UI-05 | medium | Không dọn khi unmount | Interval, listener, subscription, object URL | Trả hàm cleanup | G08.01 |
| UI-06 | medium | Key của danh sách dùng index | Danh sách thêm, xóa, sắp xếp được | Dùng ID ổn định | G02.01 |
| UI-07 | medium | State trùng lặp | Sao chép props hoặc giá trị tính được vào state | Tính khi render | G02.01 |
| UI-10 | medium | Không dùng được bằng bàn phím | div có onClick, không focus, modal không giữ focus | Dùng button, quản lý focus | G02.01 |
| UI-11 | medium | Thiếu nhãn cho trình đọc màn hình | Input không label, nút icon không tên, ảnh không alt | Thêm label, aria-label, alt | G02.01 |
| UI-12 | medium | Tương phản kém hoặc chỉ dùng màu | Trạng thái phân biệt chỉ bằng đỏ/xanh | Đạt WCAG AA, thêm chữ hoặc icon | G02.01 |
| UI-13 | medium | Vỡ bố cục | Chữ dài, màn 320px, zoom 200%, tiếng Việt có dấu | Kiểm ở các kích thước này | G02.01 |
| UI-14 | medium | Text gắn cứng hoặc lẫn ngôn ngữ | Dự án có i18n nhưng chuỗi mới viết thẳng | Dùng khóa dịch; format số/ngày theo locale | G02.01 |
| UI-15 | medium | Thông báo lỗi kỹ thuật tới người dùng | Hiện mã exception hoặc JSON | Nói điều xảy ra và bước tiếp theo | G02.01 |
| UI-16 | medium | Render hoặc bundle nặng | Danh sách dài không ảo hóa, import cả thư viện | Ảo hóa, tách bundle, đo bằng profiler | G08.01 |
