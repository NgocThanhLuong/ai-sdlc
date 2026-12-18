# JVC — Java: đồng thời và JVM

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: stack java-spring; khi diff chạm tới.

**Dưới tải thật, thread, bộ nhớ và GC có giữ được không?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| JVC-01 | high | check-then-act trên ConcurrentHashMap | containsKey/get rồi put là hai bước | computeIfAbsent, merge, putIfAbsent | G06.01 |
| JVC-02 | high | computeIfAbsent gọi đệ quy hoặc chạy lâu | Hàm tính sửa cùng map, gọi mạng khi giữ bin lock | Tính ngoài, hoặc lưu CompletableFuture trong map | G06.01 |
| JVC-03 | high | volatile dùng cho phép cộng dồn | count++ trên volatile không nguyên tử | AtomicLong/LongAdder | G06.01 |
| JVC-04 | high | Double-checked locking thiếu volatile | Thấy object khởi tạo dở | volatile hoặc holder idiom | G06.01 |
| JVC-05 | high | CompletableFuture mất lỗi | Không exceptionally/handle, không join; supplyAsync bị bỏ kết quả | Gắn xử lý lỗi và chờ kết quả | G09.03 |
| JVC-06 | high | CompletableFuture chạy I/O trên commonPool | supplyAsync/thenApplyAsync không truyền executor | Truyền executor riêng | G08.01 |
| JVC-08 | high | Executors.newFixedThreadPool/newCachedThreadPool không trần | Queue vô hạn hoặc thread vô hạn gây OOM | ThreadPoolExecutor có queue giới hạn và chính sách từ chối | G08.01 |
| JVC-09 | high | Chờ nhau trong cùng pool | Task trong pool submit rồi get() task khác cùng pool | Tách pool hoặc ghép bất đồng bộ | G08.01 |
| JVC-10 | high | Executor không được shutdown | Thread non-daemon giữ JVM, mất việc khi tắt | close()/shutdown + awaitTermination, quản lý bởi Spring | G11.03 |
| JVC-11 | high | ThreadLocal không remove | Rò dữ liệu user/tenant sang request sau, rò bộ nhớ | remove() trong finally | G05.01 |
| JVC-12 | high | Virtual thread bị pin | JDK 21-23: synchronized quanh I/O giữ carrier thread; native call ở mọi bản | Theo dõi sự kiện pin; ReentrantLock hoặc JDK 24 trở lên | G08.01 |
| JVC-13 | high | Virtual thread làm mất giới hạn tự nhiên | Bỏ pool 200 thread khiến hàng nghìn request tranh 10 connection DB | Semaphore theo từng tài nguyên | G08.01 |
| JVC-15 | high | Heap không khớp giới hạn container | Không đặt MaxRAMPercentage/Xmx, mặc định khoảng 25% RAM; hoặc heap bằng đúng limit nên bị OOMKilled | Chừa chỗ cho metaspace, thread stack, direct buffer; đo RSS | G11.03 |
| JVC-07 | medium | orTimeout không dừng việc bên dưới | Future xong vì timeout nhưng I/O vẫn chạy | Timeout ở client; hủy có lan truyền | G09.01 |
| JVC-14 | medium | Pool hóa virtual thread hoặc cache nặng trong ThreadLocal | newFixedThreadPool với virtual thread factory; buffer lớn theo thread | newVirtualThreadPerTaskExecutor; bỏ cache theo thread | G08.01 |
| JVC-16 | medium | OOM không để lại dấu vết | Không heap dump, không thoát khi OOM | HeapDumpOnOutOfMemoryError tới volume, ExitOnOutOfMemoryError | G10.02 |
| JVC-17 | medium | Rò direct memory hoặc classloader | Netty buffer không release, driver/thread giữ class cũ | Đóng tài nguyên; theo dõi NMT | G08.01 |
| JVC-18 | medium | Chọn GC hoặc cờ JVM không có số đo | Copy cờ từ bài viết cũ, cờ đã bị bỏ | Đo pause/throughput, bỏ cờ thừa | G08.01 |
