# NET — C# và ASP.NET Core

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: stack csharp-aspnet; mọi diff có stack này.

**Lifetime, async và EF Core có được dùng đúng không?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| NET-01 | high | Singleton giữ scoped service | DbContext nằm trong singleton/hosted service | IServiceScopeFactory | C01 |
| NET-02 | high | Chặn async bằng .Result/.Wait() | Deadlock hoặc cạn thread pool | await xuyên suốt | C03 |
| NET-03 | high | async void | Exception làm sập process | Trả Task | C03 |
| NET-05 | high | new HttpClient mỗi lần gọi | Cạn socket | IHttpClientFactory | C03 |
| NET-06 | high | DbContext dùng song song | Task.WhenAll trên cùng context | Mỗi tác vụ một context | C04 |
| NET-09 | high | Thiếu kiểm ModelState khi không có [ApiController] | Payload sai vẫn vào xử lý | Thêm ApiController hoặc kiểm rõ | C02 |
| NET-04 | medium | Không truyền CancellationToken | I/O vẫn chạy khi client đã ngắt | Nhận và truyền token | C03 |
| NET-07 | medium | Truy vấn chạy trên client | AsEnumerable/ToList sớm, lọc sau | Giữ IQueryable tới khi lọc xong | C04 |
| NET-08 | medium | Theo dõi thừa hoặc cập nhật nhầm | Đọc chỉ xem nhưng có tracking, Update() cả entity | AsNoTracking, cập nhật trường cần đổi | C04 |
| NET-10 | medium | IDisposable không dispose | Stream, DbCommand, CTS | using/await using | C01 |
| NET-11 | medium | Cảnh báo nullable bị dập | Dấu ! tràn lan, pragma disable | Xử lý null thật | C05 |
