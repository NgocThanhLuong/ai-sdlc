# SPT — Spring transaction

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: stack java-spring; khi diff chạm tới; impact: writes.

**Khi lỗi ở bất kỳ dòng nào, phần nào đã commit?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| SPT-01 | high | @Transactional không có tác dụng | Gọi nội bộ cùng class, private/final, object không do Spring tạo | Tách bean hoặc TransactionTemplate | J03 |
| SPT-02 | high | Checked exception vẫn commit | Mặc định chỉ rollback RuntimeException và Error | rollbackFor hoặc đổi loại exception | J03 |
| SPT-03 | high | Bắt exception của bean trong rồi chạy tiếp | UnexpectedRollbackException ở cuối vì đã rollback-only | Để lỗi lan ra hoặc tách ranh giới | J03 |
| SPT-04 | high | REQUIRES_NEW làm cạn pool hoặc deadlock | Mỗi request cần hai connection; transaction trong chờ khóa của transaction ngoài | Hạn chế; pool đủ lớn; không đụng cùng dòng | J03 |
| SPT-05 | high | Gọi HTTP, LLM, upload, sleep trong transaction | Giữ connection và row lock suốt thời gian chờ | Đọc, thoát transaction, gọi, rồi ghi bằng transaction ngắn | J03 |
| SPT-06 | high | Tác dụng ngoài chạy trước commit | Gửi mail, signal workflow, publish Kafka rồi rollback | afterCommit hoặc outbox | J03 |
| SPT-07 | high | Transaction không theo sang thread khác | @Async, parallelStream, CompletableFuture bên trong method | Mỗi tác vụ transaction riêng, có bù trừ | J03 |
| SPT-10 | high | Thiếu timeout transaction | Khóa giữ vô hạn khi truy vấn treo | timeout, lock_timeout, statement_timeout | J03 |
| SPT-12 | high | Retry đặt sai phía của transaction | @Retryable nằm trong transaction đã rollback-only | Retry bọc ngoài, mỗi lần một transaction mới | J03 |
| SPT-08 | medium | readOnly=true nhưng có ghi | Flush bị tắt nên mất thay đổi, hoặc lỗi từ replica | Bỏ readOnly hoặc tách method | J03 |
| SPT-09 | medium | Transaction bao cả request hoặc cả batch | @Transactional ở controller, vòng lặp hàng nghìn bản ghi | Chia lô, checkpoint | J03 |
| SPT-11 | medium | Nhiều TransactionManager dùng nhầm | Không chỉ định manager khi có hai datasource hoặc JPA + Kafka | Chỉ rõ tên manager | J03 |
| SPT-13 | medium | Isolation mặc định bị coi là serializable | Kiểm tồn kho rồi trừ ở read committed | Khóa bi quan, @Version hoặc UPDATE có điều kiện | J03 |
| SPT-14 | medium | Test @Transactional che lỗi | Rollback cuối test nên không flush/commit, constraint và AFTER_COMMIT không chạy | Test commit thật cho luồng quan trọng | G04.02 |
