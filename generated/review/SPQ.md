# SPQ — Test và build Java

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: stack java-spring; khi diff chạm tới.

**Test có chạy qua đúng proxy, DB và cấu hình như production không?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| SPQ-01 | high | H2 thay cho PostgreSQL | SQL, khóa, JSON, kiểu dữ liệu khác nhau | Testcontainers cùng major version | G04.02 |
| SPQ-05 | high | Mockito nới lỏng che sai | any() khắp nơi, lenient, verify không kiểm tham số | ArgumentCaptor, strict stubs | J04 |
| SPQ-06 | high | Test async dựa Thread.sleep | Chậm và chập chờn | Awaitility với điều kiện | J04 |
| SPQ-07 | high | Test không được chạy | Thiếu useJUnitPlatform, trộn JUnit 4/5, tên *IT không có failsafe/task riêng | Kiểm số test trong report | G04.03 |
| SPQ-09 | high | Không có test khởi động context đầy đủ | Lỗi wiring chỉ lộ khi deploy | Một test contextLoads với profile gần production | G04.02 |
| SPQ-12 | high | Xung đột phiên bản trên classpath | NoSuchMethodError, hai binding SLF4J | dependencyInsight/dependency:tree, căn theo BOM | J05 |
| SPQ-02 | medium | @SpringBootTest cho logic thuần | Chậm, nhiều context | Unit test; @WebMvcTest, @DataJpaTest | J04 |
| SPQ-03 | medium | Context test bị dựng lại nhiều lần | @MockitoBean khác nhau từng class, @DirtiesContext | Gom cấu hình chung | J04 |
| SPQ-04 | medium | @MockBean trên Boot mới | Deprecated từ 3.4, đã bị gỡ ở 4.0 | @MockitoBean | J04 |
| SPQ-08 | medium | WireMock/Testcontainers không phủ lỗi | Chỉ stub 200 | Stub timeout, 429, 500, body hỏng | G04.02 |
| SPQ-10 | medium | Gradle/Maven không ghim | Phiên bản động, SNAPSHOT, không dùng wrapper, JDK toolchain không khai | Wrapper có checksum, toolchain, dependency locking | J05 |
| SPQ-11 | medium | api và implementation lẫn lộn | Rò dependency bắc cầu, compileOnly thiếu lúc chạy | Khai đúng scope | J05 |
| SPQ-13 | medium | Không có ArchUnit/kiểm ranh giới | Luật tầng chỉ nằm trong tài liệu | Thêm test kiến trúc cho luật quan trọng | G04.01 |
