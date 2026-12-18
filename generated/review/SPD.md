# SPD — Spring Data JPA, Hibernate, JDBC và Flyway

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: stack java-spring; khi diff chạm tới; impact: db.

**SQL thật sinh ra là gì, bao nhiêu câu, trên bao nhiêu dữ liệu?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| SPD-21 | critical | Sửa file Flyway V đã chạy rồi repair để qua | Checksum đổi, repair che drift | Migration mới | G06.02 |
| SPD-01 | high | N+1 query | Vòng lặp gọi quan hệ lazy, mapper DTO chạm collection | Fetch join, @EntityGraph, projection, batch size; đếm query trong test | G08.01 |
| SPD-02 | high | Quan hệ to-one mặc định EAGER | @ManyToOne/@OneToOne không khai fetch | LAZY, fetch khi cần | G08.01 |
| SPD-03 | high | Fetch join collection kèm phân trang | Hibernate cảnh báo HHH90003004 và phân trang trong bộ nhớ | Lấy ID theo trang rồi fetch; batch | G08.01 |
| SPD-04 | high | Fetch nhiều collection cùng lúc | MultipleBagFetchException, hoặc đổi sang Set rồi nhân tích Descartes | Tách query | G08.01 |
| SPD-05 | high | LazyInitializationException | Truy cập ngoài transaction sau khi tắt open-in-view | Fetch đủ trong service | J03 |
| SPD-07 | high | Bulk update bỏ qua persistence context | @Modifying không clear, không tăng @Version, không chạy callback | clearAutomatically/flushAutomatically; tự tăng version | J03 |
| SPD-08 | high | Thiếu @Version cho dữ liệu nhiều người sửa | Lần lưu sau đè lần trước | @Version, xử lý OptimisticLockException trả 409 | J03 |
| SPD-10 | high | cascade/orphanRemoval xóa quá tay | CascadeType.ALL trên @ManyToOne/@ManyToMany; thay cả collection | Chỉ cascade từ cha sang con thuộc sở hữu | J03 |
| SPD-12 | high | @Enumerated mặc định ORDINAL | Chèn enum ở giữa làm sai dữ liệu cũ | EnumType.STRING và check constraint | J03 |
| SPD-15 | high | findAll hoặc List không giới hạn | Bảng lớn nạp hết vào persistence context | Pageable, keyset, stream và clear theo lô | G08.01 |
| SPD-18 | high | Nối chuỗi trong @Query native, JdbcTemplate, Sort | Injection qua tên cột hoặc JpaSort.unsafe | Tham số; allowlist thuộc tính sort | G05.02 |
| SPD-19 | high | ddl-auto update/create ngoài môi trường dev | Hibernate tự sửa schema song song với Flyway | validate hoặc none | G06.02 |
| SPD-22 | high | Flyway: out-of-order hoặc baseline-on-migrate bật bừa | Bỏ sót migration hoặc coi DB lạ là hợp lệ | Giữ tắt, xử lý có chủ đích | G06.03 |
| SPD-23 | high | CREATE INDEX CONCURRENTLY trong transaction Flyway | Postgres từ chối, hoặc để lại index INVALID | Script không transaction, riêng một file; kiểm index hợp lệ | G06.03 |
| SPD-06 | medium | open-in-view để mặc định bật | Connection giữ tới khi render xong, query ẩn trong serialize | spring.jpa.open-in-view=false | G08.01 |
| SPD-09 | medium | save() thừa hoặc hiểu sai merge | save entity detached sinh SELECT và ghi đè field null | Sửa entity managed; không dựng entity từ DTO rồi save | J03 |
| SPD-11 | medium | Hai đầu quan hệ không đồng bộ | Chỉ set một phía, FK không được ghi | Method helper gán cả hai | J03 |
| SPD-13 | medium | equals/hashCode của entity | Dùng mọi field hoặc ID sinh sau khi vào Set; Lombok @Data | Business key, hoặc so ID với hashCode cố định | J03 |
| SPD-14 | medium | IDENTITY làm mất batch insert | jdbc.batch_size đặt nhưng không có tác dụng | SEQUENCE với allocationSize khớp DB | G08.01 |
| SPD-16 | medium | JDBC PostgreSQL nạp hết ResultSet | fetchSize không có tác dụng khi autocommit bật | Tắt autocommit trong transaction và đặt fetchSize | G08.01 |
| SPD-17 | medium | Page khi chỉ cần Slice | COUNT(*) chạy mỗi lần trên bảng lớn | Slice hoặc keyset | G08.01 |
| SPD-20 | medium | Pool Hikari không khớp | Tổng pool các replica vượt max_connections; maxLifetime dài hơn timeout của DB/proxy | Tính theo số replica; đặt leak-detection | G08.01 |
| SPD-24 | medium | Kiểu cột lệch với Java | timestamp không time zone với Instant, varchar ngắn, numeric thiếu scale | timestamptz; validate schema trong test | G06.01 |
