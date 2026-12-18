# SPC — Spring Core và Boot

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: stack java-spring; mọi diff có stack này.

**Bean nào được tạo, khi nào, với cấu hình nào, có đúng ở mọi profile?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| SPC-01 | high | State theo request nằm trong singleton | Field của @Service/@Component/@RestController bị ghi khi xử lý | Biến cục bộ hoặc truyền tham số | G06.01 |
| SPC-02 | high | Prototype/request scope tiêm vào singleton | Chỉ lấy một instance duy nhất lúc khởi tạo | ObjectProvider hoặc scoped proxy | J01 |
| SPC-04 | high | Vòng phụ thuộc được né bằng @Lazy | allow-circular-references hoặc @Lazy mới xuất hiện | Tách trách nhiệm | G03.03 |
| SPC-05 | high | new trực tiếp class cần proxy | new Service() làm mất @Transactional, @Async, @Cacheable, injection | Lấy bean từ container | J01 |
| SPC-06 | high | Annotation AOP mất tác dụng | Gọi nội bộ this.method(), method private/final, class final của Kotlin | Tách bean, kotlin-spring plugin | J01 |
| SPC-07 | high | @Configuration lite mode tạo hai bean | @Bean trong @Component hoặc proxyBeanMethods=false gọi lẫn nhau | Truyền bean qua tham số method | J01 |
| SPC-10 | high | Cấu hình không validate | @ConfigurationProperties thiếu @Validated và ràng buộc | Validate lúc khởi động, dùng Duration/DataSize | G11.02 |
| SPC-12 | high | Profile không tạo đúng bean ở production | @Profile("!prod"), @ConditionalOnProperty thiếu matchIfMissing | Test khởi động context với đúng profile | G11.02 |
| SPC-14 | high | Việc nặng hoặc gọi ngoài trong @PostConstruct/constructor | Dịch vụ ngoài chậm làm app không lên | ApplicationReadyEvent, có timeout và retry | G11.03 |
| SPC-16 | high | @EventListener tưởng là bất đồng bộ | Listener lỗi làm hỏng luồng phát sự kiện | @TransactionalEventListener hoặc @Async có chủ đích | J03 |
| SPC-17 | high | @TransactionalEventListener không chạy hoặc không ghi được | Phát sự kiện ngoài transaction; ghi DB ở AFTER_COMMIT không mở transaction mới | REQUIRES_NEW; outbox nếu không được phép mất | J03 |
| SPC-19 | high | Nâng Boot major thiếu bước chuyển | Boot 4: Jackson 3 đổi package sang tools.jackson, starter tách nhỏ, API deprecated ở bản 3 bị gỡ | Theo migration guide, test tích hợp toàn bộ | G11.01 |
| SPC-03 | medium | Field injection | @Autowired trên field, không final, khó test | Constructor injection | J01 |
| SPC-08 | medium | Nhiều bean cùng kiểu chọn theo may rủi | Trùng tên tham số, @Primary mới làm đổi nơi khác | @Qualifier tường minh | J01 |
| SPC-09 | medium | Component scan quá rộng hoặc hẹp | Class main đổi package, bean test lọt vào app | Kiểm @SpringBootApplication và package | J01 |
| SPC-11 | medium | @Value rải rác, mặc định im lặng | @Value với giá trị rỗng sau dấu hai chấm | Gom vào @ConfigurationProperties | G11.02 |
| SPC-13 | medium | Nhầm thứ tự ưu tiên property | application-x.yml, env, config import đè nhau; list bị thay cả khối chứ không gộp | Kiểm giá trị hiệu lực qua /actuator/env nội bộ | G11.02 |
| SPC-15 | medium | @PreDestroy/SmartLifecycle thiếu hoặc sai thứ tự | Consumer còn nhận việc khi DB đã đóng | Đặt phase; dừng nguồn việc trước | G11.03 |
| SPC-18 | medium | Ghi đè phiên bản do Boot BOM quản lý | Khai version riêng cho Jackson, Hibernate, Netty, Spring | Theo BOM; nếu đè thì ghi lý do | G11.01 |
| SPC-20 | medium | Log sai cách | Nối chuỗi trong log.debug, log.error(e.getMessage()) mất stack trace | log.error("ngữ cảnh {}", id, e) | G10.01 |
