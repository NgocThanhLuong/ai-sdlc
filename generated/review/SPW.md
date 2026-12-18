# SPW — Spring MVC, WebFlux và JSON

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: stack java-spring; khi diff chạm tới; impact: api.

**HTTP vào và ra có đúng hợp đồng với payload sai, lớn, chậm?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| SPW-01 | high | @Valid thiếu hoặc không lan xuống | Thiếu ở @RequestBody, object lồng, List<@Valid X>; primitive không phát hiện được field vắng | Thêm @Valid, dùng kiểu bọc + @NotNull; test payload sai | J02 |
| SPW-04 | high | Trả thẳng @Entity | Lộ cột nội bộ, lazy load khi serialize, vòng lặp hai chiều | DTO/record | G05.01 |
| SPW-05 | high | Bind form vào entity | @ModelAttribute entity cho phép gán field ngoài ý muốn | DTO riêng | G05.02 |
| SPW-08 | high | Đa hình Jackson mở | activateDefaultTyping hoặc @JsonTypeInfo theo tên class | Tên subtype cố định | G05.02 |
| SPW-11 | high | Upload/response lớn nằm hết trong heap | getBytes(), byte[] trong ResponseEntity, thiếu max-file-size | Stream, transferTo, đặt giới hạn | G08.01 |
| SPW-12 | high | Gọi blocking trong WebFlux | JDBC, RestTemplate, block(), sleep trên event loop | boundedElastic hoặc dùng MVC; BlockHound trong test | G08.01 |
| SPW-13 | high | Mono/Flux không được subscribe | Gọi repository.save() rồi bỏ kết quả | Nối vào chuỗi trả về | G02.01 |
| SPW-15 | high | SSE/async request rò | SseEmitter không timeout, không gỡ khi client ngắt | onCompletion/onTimeout/onError; heartbeat | G11.03 |
| SPW-16 | high | Filter chạy hai lần hoặc sai thứ tự | Filter là @Component lại thêm vào SecurityFilterChain | Tắt FilterRegistrationBean; OncePerRequestFilter | G05.02 |
| SPW-02 | medium | Ràng buộc trên @RequestParam/@PathVariable không chạy hoặc trả sai lỗi | Phiên bản khác nhau ném HandlerMethodValidationException hay ConstraintViolationException | Xử lý cả hai trong advice, test trả 400 | J02 |
| SPW-03 | medium | @ControllerAdvice không phủ lỗi | Lỗi từ filter/security không đi qua advice; JSON hỏng trả dạng mặc định | ProblemDetail thống nhất; AuthenticationEntryPoint, AccessDeniedHandler riêng | G07.01 |
| SPW-06 | medium | Cấu hình Jackson đổi hợp đồng | Đổi FAIL_ON_UNKNOWN_PROPERTIES, kiểu ngày, include non-null, naming; nâng Jackson 3 đổi mặc định | Contract test JSON mẫu | G07.01 |
| SPW-07 | medium | Tự new ObjectMapper | Thiếu module và cấu hình của Boot, kết quả lệch giữa các nơi | Tiêm mapper dùng chung | J01 |
| SPW-09 | medium | long 64-bit trả ra JSON cho trình duyệt | ID lớn hơn 2^53 bị làm tròn | Trả chuỗi | G07.01 |
| SPW-10 | medium | Khớp đường dẫn thay đổi | Dấu gạch chéo cuối không còn khớp từ Spring 6; pattern trùng nhau | Redirect ở proxy hoặc khai rõ; test | G07.01 |
| SPW-14 | medium | onErrorResume nuốt mọi lỗi | Trả Mono.empty() cho mọi exception | Lọc loại lỗi | G09.03 |
| SPW-17 | medium | Tin X-Forwarded-* từ bất kỳ ai | forward-headers-strategy bật khi app nhận traffic trực tiếp | Chỉ bật sau proxy biết xóa header cũ | G05.02 |
| SPW-18 | medium | Request không có correlation trong MDC | Log không nối được, MDC mất khi sang thread khác | Micrometer Observation/context propagation | G10.01 |
