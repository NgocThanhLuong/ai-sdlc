# JVL — Java: ngôn ngữ và thư viện chuẩn

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: stack java-spring; mọi diff có stack này.

**Kiểu, so sánh, collection và stream của Java có hoạt động đúng như người viết nghĩ?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| JVL-01 | high | So Integer/Long/String bằng == | Đúng với -128..127 nhờ cache, sai ngoài khoảng đó; String chỉ đúng khi intern | equals/Objects.equals hoặc kiểu nguyên thủy | G02.01 |
| JVL-02 | high | NPE khi unbox | Long/Boolean null từ map, DB, JSON gán vào kiểu nguyên thủy; toán tử ba ngôi trộn Integer và int | Giữ kiểu bọc và kiểm null ở biên | G02.01 |
| JVL-03 | high | Ghi đè equals mà không hashCode | Object làm khóa HashMap hoặc phần tử HashSet | Ghi đè cả hai, hoặc dùng record | G02.01 |
| JVL-04 | high | Khóa HashMap bị đổi sau khi đưa vào | equals/hashCode dựa trên field khả biến | Khóa bất biến | G02.01 |
| JVL-06 | high | BigDecimal.divide không chỉ định làm tròn | Thương vô hạn ném ArithmeticException | Truyền scale và RoundingMode | G02.01 |
| JVL-07 | high | Phép nhân int tràn trước khi gán vào long | long x = a * b * 1000 với a, b là int | Ép long ngay toán hạng đầu hoặc Math.multiplyExact | G02.01 |
| JVL-08 | high | Collectors.toMap gặp khóa trùng hoặc giá trị null | Ném IllegalStateException hoặc NPE với dữ liệu thật | Thêm hàm gộp; lọc null | G02.01 |
| JVL-12 | high | Trả ra collection nội bộ | Getter trả list gốc, caller sửa được trạng thái | Copy phòng vệ hoặc List.copyOf | G06.01 |
| JVL-14 | high | SimpleDateFormat hoặc formatter khả biến dùng chung | static SimpleDateFormat giữa nhiều thread | DateTimeFormatter | G06.01 |
| JVL-15 | high | LocalDateTime cho mốc thời gian tuyệt đối | Lưu thời điểm mà không có zone; LocalDateTime.now() trên server khác múi giờ | Instant/OffsetDateTime, tiêm Clock | G02.01 |
| JVL-22 | high | InterruptedException bị nuốt | catch rồi bỏ qua, thread không dừng được | Thread.currentThread().interrupt() rồi thoát hoặc ném tiếp | G02.01 |
| JVL-05 | medium | BigDecimal so bằng equals hoặc tạo từ double | 2.0 khác 2.00; new BigDecimal(0.1) | compareTo; new BigDecimal(String) hoặc valueOf | G02.01 |
| JVL-09 | medium | Stream có tác dụng phụ hoặc dùng lại | peek/map sửa trạng thái ngoài, gọi terminal hai lần | Vòng lặp thường hoặc collector | G02.01 |
| JVL-10 | medium | parallelStream trong server | Dùng chung ForkJoinPool.commonPool, có I/O bên trong | Executor riêng có trần | G08.01 |
| JVL-11 | medium | Nhầm danh sách bất biến | List.of, toList(), Arrays.asList bị add/remove; List.of không nhận null | Bọc new ArrayList khi cần sửa | G02.01 |
| JVL-13 | medium | Optional dùng sai | get() không kiểm, orElse(gọi hàm tốn kém) luôn được tính, Optional làm field | orElseThrow, orElseGet; chỉ dùng làm kiểu trả về | G02.01 |
| JVL-16 | medium | Pattern YYYY thay vì yyyy, hh thay vì HH | Sai năm ở tuần cuối năm, sai giờ chiều | yyyy/uuuu và HH; test 30/12 | G02.01 |
| JVL-17 | medium | Phụ thuộc locale/charset mặc định | toLowerCase(), String.format, getBytes() không tham số | Locale.ROOT, StandardCharsets.UTF_8 | G02.01 |
| JVL-18 | medium | switch trên sealed/enum có default che thiếu nhánh | Thêm subtype mà compiler không báo | Bỏ default khi switch vét cạn | G02.01 |
| JVL-19 | medium | record chứa mảng hoặc list khả biến | equals của mảng so tham chiếu; list sửa được từ ngoài | Copy trong compact constructor | G02.01 |
| JVL-20 | medium | Raw type và unchecked cast bị suppress | @SuppressWarnings ở cả class | Generic đúng, thu hẹp phạm vi suppress | G03.01 |
| JVL-21 | medium | Lombok @Data/@Builder che vấn đề | @Data trên entity, @Builder bỏ giá trị mặc định khi thiếu @Builder.Default, toString lộ secret | Chỉ dùng annotation cần; ToString.Exclude | G03.01 |
