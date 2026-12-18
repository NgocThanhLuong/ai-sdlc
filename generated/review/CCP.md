# CCP — C và C++: bộ nhớ, undefined behavior và build

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: stack c-cpp; mọi diff có stack này.

**Đầu vào bất kỳ có thể làm đọc/ghi ngoài vùng nhớ hoặc rơi vào undefined behavior?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| CCP-01 | critical | Tràn bộ đệm (CWE-787, CWE-125) | memcpy/strcpy/sprintf/gets, chỉ số từ đầu vào, quên byte kết thúc | Kiểm độ dài trước; snprintf, span, vector::at | CC01 |
| CCP-02 | critical | Dùng sau khi giải phóng (CWE-416) | Con trỏ, iterator, reference còn giữ sau free/erase/realloc | Sở hữu rõ ràng, smart pointer, ASan | CC01 |
| CCP-03 | critical | Giải phóng hai lần hoặc sai cặp | free với new, delete với new[], hai chủ sở hữu | RAII; một chủ sở hữu | CC01 |
| CCP-04 | critical | Tràn số khi tính kích thước (CWE-190) | malloc(n * size), cộng độ dài từ header file | Kiểm tràn, calloc, __builtin_mul_overflow | CC02 |
| CCP-07 | critical | Format string từ dữ liệu ngoài (CWE-134) | printf(s) | printf("%s", s); -Wformat-security | CC02 |
| CCP-05 | high | Tràn số nguyên có dấu là UB | Compiler bỏ cả phép kiểm tra viết sau đó | Kiểm trước khi tính | CC01 |
| CCP-06 | high | So sánh signed và unsigned | int âm so với size_t, vòng lặp giảm bằng size_t | Thống nhất kiểu, std::ssize, std::cmp_less | CC01 |
| CCP-08 | high | Đọc biến chưa khởi tạo | Field struct, nhánh không gán, padding gửi ra ngoài | Khởi tạo khi khai báo; MSan | CC01 |
| CCP-09 | high | Không kiểm kết quả malloc, read, write | Đọc/ghi ngắn, EINTR, NULL | Kiểm mọi giá trị trả về | CC01 |
| CCP-10 | high | Rò tài nguyên trên nhánh lỗi | Thiếu free/close/unlock khi return sớm | RAII; goto cleanup thống nhất trong C | CC01 |
| CCP-11 | high | Vi phạm strict aliasing hoặc alignment | Ép char* sang struct* rồi đọc | memcpy hoặc std::bit_cast | CC01 |
| CCP-12 | high | Trả tham chiếu/con trỏ/string_view tới biến cục bộ | Dangling sau khi hàm kết thúc hoặc từ temporary | Trả giá trị; chủ sở hữu sống lâu hơn view | CC01 |
| CCP-13 | high | Vô hiệu iterator | push_back/erase khi đang giữ iterator hoặc reference | Dùng iterator trả về, reserve, erase_if | CC01 |
| CCP-14 | high | Thiếu Rule of 0/3/5 hoặc destructor ảo | Class giữ con trỏ thô được copy; delete qua base | unique_ptr, =delete, virtual destructor | CC01 |
| CCP-16 | high | Data race và memory order tùy tiện | volatile thay atomic, relaxed không lý do | std::atomic mặc định, mutex, TSan | CC03 |
| CCP-17 | high | Bắt tham chiếu trong lambda chạy sau | [&] đưa vào thread, callback | Bắt giá trị hoặc quản lý vòng đời | CC03 |
| CCP-18 | high | Signal handler gọi hàm không an toàn | printf, malloc, khóa trong handler | Chỉ đặt sig_atomic_t hoặc ghi pipe | CC03 |
| CCP-21 | high | Parse dữ liệu nhị phân không kiểm endian và biên | fread thẳng vào struct | Đọc từng trường có kiểm độ dài | CC02 |
| CCP-22 | high | Không chạy sanitizer hoặc fuzz | Parser, codec mới chỉ có test thường | ASan+UBSan, TSan trong CI; fuzz target | CC04 |
| CCP-24 | high | Thiếu cờ tăng cứng | Không có PIE, RELRO, stack protector, FORTIFY_SOURCE | Bật cho bản phát hành | CC05 |
| CCP-15 | medium | shared_ptr tạo vòng | Hai object giữ nhau | weak_ptr | CC01 |
| CCP-19 | medium | Exception thoát khỏi destructor hoặc qua biên C | std::terminate | noexcept, bắt tại biên | CC01 |
| CCP-20 | medium | Macro có tác dụng phụ | Tham số tính nhiều lần, thiếu ngoặc | Hàm inline/constexpr | CC01 |
| CCP-23 | medium | Cảnh báo biên dịch bị tắt | Thiếu -Wall -Wextra, pragma ignore | Bật và xử lý; -Werror trong CI | CC05 |
| CCP-25 | medium | Phá ABI | Đổi layout struct, hàm ảo, inline trong header công khai | Tăng soname, PIMPL | CC05 |
| CCP-26 | medium | Giả định nền tảng | sizeof(long), char có dấu, đường dẫn, endian | Kiểu cố định stdint, static_assert | CC05 |
