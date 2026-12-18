# SPX — Spring cache, async, lịch, HTTP client và resilience

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: stack java-spring; khi diff chạm tới; impact: external.

**Tính năng gắn bằng annotation có thật sự chạy, có trần và đúng khi có nhiều instance?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| SPX-01 | high | RestClient/RestTemplate/WebClient không đặt timeout | Phụ thuộc mặc định của HTTP client bên dưới, thường rất dài hoặc vô hạn | Đặt connect, read/response và thời gian chờ lấy connection | G09.01 |
| SPX-04 | high | Khóa @Cacheable thiếu thành phần | Không có tenant, user, locale; SpEL theo tên tham số bị null | Khóa tường minh, test hai tenant | G06.01 |
| SPX-05 | high | @CacheEvict trước khi commit | Request khác nạp lại giá trị cũ giữa lúc evict và commit | Cache manager transaction-aware hoặc evict afterCommit | G06.01 |
| SPX-08 | high | Đổi class làm vỡ cache Redis | JDK serialization, bản cũ và mới chạy song song | JSON có version trong khóa; lỗi đọc coi như miss | G11.03 |
| SPX-09 | high | @Async dùng executor mặc định | Boot cấp pool có queue không giới hạn nên tải cao là phình bộ nhớ | Executor riêng, queue có trần, chính sách từ chối | G08.01 |
| SPX-10 | high | @Async void mất lỗi | Không có AsyncUncaughtExceptionHandler | Trả CompletableFuture hoặc cấu hình handler | G09.03 |
| SPX-11 | high | @Scheduled chạy trên mọi replica | Mỗi pod chạy một lần | ShedLock, leader election hoặc scheduler ngoài | G09.02 |
| SPX-13 | high | Thứ tự Retry, CircuitBreaker, TimeLimiter sai | Retry khi breaker mở, timeout bao cả chuỗi retry ngoài ý muốn | Ghi rõ thứ tự aspect và test | G09.03 |
| SPX-15 | high | fallbackMethod che sự cố | Trả dữ liệu rỗng như thành công | Đánh dấu degraded, có metric | G09.03 |
| SPX-16 | high | Khóa Redis tự viết | SETNX không TTL, xóa khóa của người khác | Token + Lua, hoặc Redisson; cân nhắc khóa DB | G09.02 |
| SPX-02 | medium | Pool HTTP mặc định quá nhỏ | Apache HttpClient giới hạn thấp trên mỗi route khiến request xếp hàng | Đặt theo concurrency, đo thời gian chờ | G08.01 |
| SPX-03 | medium | Tạo RestClient bằng builder tĩnh | Mất metric, tracing, cấu hình JSON của Boot | Tiêm RestClient.Builder | J01 |
| SPX-06 | medium | Cache không TTL, không giới hạn | ConcurrentMapCacheManager mặc định chỉ tăng | Caffeine/Redis có TTL và maximumSize | G08.01 |
| SPX-07 | medium | Cache lưu null hoặc lỗi tạm | Kết quả rỗng do sự cố bị giữ lâu | unless, TTL ngắn cho kết quả âm | G09.01 |
| SPX-12 | medium | @Scheduled chặn nhau | Pool scheduler mặc định một thread, job treo làm dừng mọi job | Tăng pool, timeout, metric lần chạy cuối | G09.03 |
| SPX-14 | medium | Circuit breaker đếm nhầm lỗi nghiệp vụ | 404/422 làm mở breaker | ignoreExceptions/recordExceptions | G09.03 |
