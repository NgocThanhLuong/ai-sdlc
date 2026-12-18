# NOD — Node.js phía server

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: stack typescript-node; khi diff chạm tới.

**Một request xấu hoặc một lỗi lạ có làm sập hay treo cả process?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| NOD-01 | high | Chặn event loop | fs.*Sync, JSON lớn, crypto sync, regex nặng trong request | API async, worker_threads, giới hạn body | G08.01 |
| NOD-02 | high | Lỗi async trong Express không tới error handler | Express 4 không bắt promise bị reject; Express 5 mới tự chuyển | next(err) hoặc wrapper | T03 |
| NOD-03 | high | unhandledRejection/uncaughtException rồi chạy tiếp | Process ở trạng thái không xác định | Log, đóng server, thoát để supervisor khởi động lại | T03 |
| NOD-04 | high | Stream không xử lý error và backpressure | pipe() không chuyển lỗi, write() trả false bị bỏ qua | stream/promises pipeline | T03 |
| NOD-05 | high | child_process với chuỗi lệnh | exec với dữ liệu người dùng | execFile/spawn dạng mảng, không shell | G05.02 |
| NOD-06 | high | Server fetch/render theo URL người dùng | SSRF qua redirect | Allowlist, chặn IP nội bộ | G05.02 |
| NOD-08 | high | Không đóng khi SIGTERM | Kết nối keep-alive giữ process, việc dở bị cắt | server.close, đóng pool, có hạn chót | G11.03 |
| NOD-10 | high | State trong bộ nhớ khi chạy cluster/nhiều pod | Session, rate limit, lock trong Map | Store chung | G06.01 |
| NOD-12 | high | ValidationPipe thiếu whitelist | Field lạ đi thẳng vào DB; DTO không có decorator | whitelist, forbidNonWhitelisted, transform có chủ đích | T01 |
| NOD-13 | high | Prisma/TypeORM dùng sai | Query ngoài client của transaction, synchronize bật ở production, N+1 | Dùng tx client; tắt synchronize | G06.01 |
| NOD-07 | medium | Thiếu giới hạn body, header bảo mật | Không đặt limit, thiếu CSP/nosniff | Đặt limit và header | G05.02 |
| NOD-09 | medium | Rò listener hoặc timer | MaxListenersExceededWarning, setInterval không clear | Gỡ khi xong; AbortSignal | G08.01 |
| NOD-11 | medium | NestJS scope và vòng phụ thuộc | Scope.REQUEST lan cả cây, forwardRef khắp nơi | Singleton, tách module | T02 |
| NOD-14 | medium | Lẫn ESM và CommonJS | Chạy được trong bundler nhưng hỏng khi chạy Node | Thống nhất type/exports, test bản build | T05 |
