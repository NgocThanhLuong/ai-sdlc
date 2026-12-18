# SPM — Spring Kafka, RabbitMQ và tích hợp message

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: stack java-spring; khi diff chạm tới; impact: events.

**Message trùng, hỏng, chậm hoặc rebalance thì kết quả còn đúng?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| SPM-01 | high | Listener không idempotent | At-least-once giao lại sau rebalance hoặc restart | Bảng inbox với unique message ID trong cùng transaction | G09.02 |
| SPM-02 | high | Kết quả gửi Kafka bị bỏ qua | kafkaTemplate.send() không kiểm future | Chờ hoặc xử lý lỗi; outbox | G07.02 |
| SPM-03 | high | Poison pill kẹt partition | Lỗi deserialize lặp mãi vì xảy ra trước listener | ErrorHandlingDeserializer và DeadLetterPublishingRecoverer | G09.03 |
| SPM-04 | high | Dựa vào error handler mặc định | DefaultErrorHandler thử lại nhanh rồi chỉ log và bỏ qua record | Cấu hình backoff, phân loại lỗi, DLT có người xử lý | G09.03 |
| SPM-05 | high | Xử lý lâu hơn max.poll.interval.ms | Bị đá khỏi group, rebalance và xử lý lại liên tục | Giảm max.poll.records, tách việc dài sang workflow | G07.02 |
| SPM-06 | high | Ack thủ công sai chỗ | acknowledge() trước khi commit DB, hoặc quên | Ack sau commit | G07.02 |
| SPM-07 | high | Chuyển việc sang @Async trong listener | Offset commit khi việc chưa xong, mất message khi sập | Xử lý đồng bộ hoặc quản lý offset theo lô | G07.02 |
| SPM-09 | high | JsonDeserializer tin mọi package | trusted.packages đặt dấu sao, dùng type header từ ngoài | Chỉ định kiểu đích | G05.02 |
| SPM-12 | high | RabbitMQ requeue vô hạn | Exception mặc định requeue ngay, quay vòng | defaultRequeueRejected=false, DLX, retry có trần | G09.03 |
| SPM-08 | medium | Khóa message không đúng để giữ thứ tự | Key null hoặc đổi số partition | Key theo aggregate | G07.02 |
| SPM-10 | medium | acks/idempotence bị hạ | acks=1, replication factor 1, min.insync.replicas 1 | acks=all, idempotence, RF 3 cho dữ liệu quan trọng | G07.02 |
| SPM-11 | medium | auto.offset.reset không chủ đích | latest bỏ message khi group mới; earliest xử lý lại toàn bộ | Chọn theo nghiệp vụ, ghi rõ | G07.02 |
| SPM-13 | medium | prefetch và concurrency để mặc định | Một consumer ôm nhiều message chậm | Đặt theo thời gian xử lý | G08.01 |
| SPM-14 | medium | Không truyền trace và không đo lag | Mất liên kết giữa producer và consumer | Bật observation; cảnh báo lag, DLT | G10.02 |
