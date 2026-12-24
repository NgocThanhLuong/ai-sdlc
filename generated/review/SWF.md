# SWF — Swift: ngôn ngữ, đồng thời và bộ nhớ

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: stack swift; mọi diff có stack này.

**Optional, lỗi, Task và vòng đời object có đúng khi mọi thứ không như mong đợi?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| SWF-01 | high | Force unwrap trên dữ liệu ngoài | !, try!, as!, .first!, mảng[i] với dữ liệu từ file, mạng, JSON, UserDefaults, tiến trình con | guard let/if let, ném lỗi có nghĩa; chỉ dùng ! khi bất biến được chứng minh ngay tại chỗ | SW01 |
| SWF-02 | high | Nuốt lỗi bằng try? | try? rồi đi tiếp như thành công, catch rỗng, chỉ print | do/catch và báo người dùng hoặc trả lỗi; try? chỉ khi thất bại thật sự không quan trọng, có ghi lý do | SW01 |
| SWF-03 | high | Đổi trạng thái UI ngoài main thread | @Published/@State gán trong Task.detached, completion handler, DispatchQueue.global | @MainActor cho model của View, MainActor.run hoặc DispatchQueue.main | SW02 |
| SWF-04 | high | Chặn main thread | waitUntilExit, readDataToEndOfFile, Data(contentsOf:), semaphore.wait, sleep trong code chạy trên MainActor | Đưa ra Task.detached hoặc hàm async; View chỉ nhận kết quả | SW02 |
| SWF-05 | high | Data race | var dùng chung giữa nhiều Task/thread, @unchecked Sendable, nonisolated(unsafe) không có khóa | actor, khóa rõ ràng hoặc giá trị bất biến; bật strict concurrency, chạy Thread Sanitizer | SW02 |
| SWF-06 | high | Continuation gọi sai số lần | withCheckedContinuation có nhánh không resume, hoặc resume hai lần (timeout và kết quả cùng đến) | Mỗi đường đi resume đúng một lần; có cờ bảo vệ và test cho timeout | SW02 |
| SWF-07 | medium | Retain cycle | closure lưu lại, Timer, NotificationCenter, Combine sink giữ self mạnh | [weak self], hủy Timer/observer khi thôi dùng; kiểm bằng Memory Graph | SW02 |
| SWF-08 | medium | Task không bị hủy | Task { } chạy tiếp sau khi View đóng hoặc yêu cầu mới tới; vòng lặp không xem Task.isCancelled | Giữ Task để cancel, dùng .task(id:), kiểm Task.checkCancellation trong vòng lặp | SW02 |
| SWF-09 | medium | Trạng thái đổi sau await | Đọc biến, await, rồi ghi dựa trên giá trị cũ (actor reentrancy) | Đọc lại sau await hoặc tính xong rồi ghi một lần | SW02 |
| SWF-10 | medium | So sánh và cắt chuỗi sai đơn vị | count, prefix, NSRange với emoji hoặc chữ có dấu; trộn String.Index và UTF-16 | Dùng String.Index, NSRange(range, in:); test với tiếng Việt và emoji | SW01 |
| SWF-11 | medium | Ngày và số theo locale | DateFormatter không đặt locale en_US_POSIX khi đọc dữ liệu máy; String(format:) cho dữ liệu trao đổi | ISO8601DateFormatter hoặc locale cố định cho dữ liệu; locale người dùng chỉ để hiển thị | SW01 |
| SWF-12 | medium | Codable vỡ khi dữ liệu cũ hoặc thiếu | Thêm trường bắt buộc vào struct đã lưu; enum gặp giá trị lạ | Giá trị mặc định, decodeIfPresent, trường hợp unknown; test đọc dữ liệu phiên bản trước | SW01 |
| SWF-13 | medium | Logic nằm trong View | Tính toán, gọi mạng, chạy tiến trình trong body hoặc onAppear nên không test được | Tách ra kiểu thường, View chỉ hiển thị; test kiểu đó | SW04 |
| SWF-14 | low | Kiểu tham chiếu không cần thiết | class cho dữ liệu thuần; không đánh dấu final | struct hoặc final class | SW02 |
