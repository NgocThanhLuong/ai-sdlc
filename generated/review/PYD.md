# PYD — Python: dữ liệu, test và đóng gói

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: stack python-fastapi; khi diff chạm tới.

**ORM, môi trường và test có chạy giống hệt trên máy khác?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| PYD-01 | high | Session SQLAlchemy không rollback | Lỗi flush rồi dùng tiếp session | Context manager begin() | G06.01 |
| PYD-02 | high | Lazy load trong async | MissingGreenlet, N+1 | selectinload/joinedload | G08.01 |
| PYD-06 | high | Torch giữ bộ nhớ | Thiếu inference_mode, giữ tensor trong list, model cũ chưa xóa | inference_mode, chuyển CPU, giải phóng | G08.01 |
| PYD-07 | high | Patch sai chỗ | Patch nơi định nghĩa, code vẫn gọi thật | Patch nơi sử dụng; autospec | P04 |
| PYD-08 | high | MagicMock nhận mọi thứ | Thuộc tính gõ sai vẫn xanh, coroutine không await | spec/autospec, AsyncMock, assert_awaited | P04 |
| PYD-10 | high | Test async không thực sự chạy | Thiếu plugin/marker, coroutine bị bỏ qua kèm cảnh báo | Cấu hình asyncio_mode, coi warning là lỗi | G04.03 |
| PYD-11 | high | Không khóa dependency | Khoảng phiên bản mở, cài lại ra kết quả khác | uv.lock/hash, cài frozen | P05 |
| PYD-03 | medium | expire_on_commit gây query ẩn | Truy cập field sau commit | Đặt rõ; trả DTO | G06.01 |
| PYD-04 | medium | Alembic autogenerate không đọc lại | Đổi tên thành drop + add, bỏ sót index/enum | Sửa tay và chạy lên/xuống | G06.02 |
| PYD-05 | medium | pandas/numpy dùng sai | apply từng dòng, SettingWithCopy, dtype object, NaN đổi int thành float | Vector hóa, khai dtype | G08.01 |
| PYD-09 | medium | Fixture scope rộng giữ state | session scope khả biến | function scope hoặc reset | P04 |
| PYD-12 | medium | requires-python và cú pháp không khớp | Dùng cú pháp mới hơn bản tối thiểu | CI chạy bản thấp nhất hỗ trợ | P05 |
| PYD-13 | medium | File dữ liệu không vào package | Chạy được từ source nhưng lỗi khi cài wheel | Khai package-data, test từ wheel | P05 |
