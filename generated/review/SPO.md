# SPO — Spring Boot khi vận hành

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: stack java-spring; khi diff chạm tới; impact: operations.

**Probe, shutdown, metric và cấu hình của app có khớp nền tảng chạy nó?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| SPO-01 | high | Actuator lộ dữ liệu | env, configprops, heapdump, loggers mở qua HTTP công khai | Chỉ health/prometheus, cổng quản trị riêng | G05.01 |
| SPO-02 | high | Liveness kiểm DB hoặc dịch vụ ngoài | DB chậm làm mọi pod bị restart cùng lúc | Liveness chỉ kiểm nội tại; phụ thuộc đặt ở readiness | G11.03 |
| SPO-04 | high | Graceful shutdown không khớp thời gian | timeout-per-shutdown-phase dài hơn terminationGracePeriod; bản Boot trước 3.4 phải tự bật | Căn hai giá trị, test tắt khi có request | G11.03 |
| SPO-05 | high | Java không phải PID 1 hoặc không nhận SIGTERM | ENTRYPOINT dạng shell không có exec | Dạng exec hoặc exec java | G11.03 |
| SPO-07 | high | Tag Micrometer cardinality cao | URI chưa template, user ID, message lỗi làm tag | Tag hữu hạn, MeterFilter chặn | G10.02 |
| SPO-03 | medium | Probe không tách nhóm | Dùng /actuator/health chung, mail/redis phụ làm app bị coi là chết | health groups liveness/readiness | G11.03 |
| SPO-06 | medium | Khởi động chậm bị giết | Không startupProbe, initialDelay đoán mò | startupProbe, đo thời gian khởi động | G11.03 |
| SPO-08 | medium | Gauge mất giá trị | Micrometer giữ weak reference tới object | Giữ tham chiếu mạnh | G10.02 |
| SPO-09 | medium | Tomcat thread, Hikari, concurrency không cân | 200 thread chờ 10 connection, timeout dây chuyền | Tính cùng nhau, đặt connection-timeout ngắn | G08.01 |
| SPO-10 | medium | Logback chặn hoặc mất log | Appender mạng đồng bộ, AsyncAppender âm thầm bỏ log | Ghi stdout, để agent thu | G10.01 |
| SPO-11 | medium | Image build cả JDK và sai layer | Fat jar một layer, đổi một dòng phải đẩy lại toàn bộ | JRE, layered jar hoặc buildpack | G11.01 |
| SPO-12 | medium | Múi giờ và locale tùy container | Cron @Scheduled không khai zone | Khai zone rõ ràng; dùng UTC | G11.03 |
