# APL — SwiftUI, AppKit và nền tảng Apple

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: stack swift; khi diff chạm tới.

**Giao diện, quyền hệ thống và bản đóng gói có đúng trên máy người dùng thật?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| APL-01 | critical | Chuỗi người dùng đi vào shell hoặc AppleScript | Process với "sh -c" và chuỗi ghép, osascript, NSAppleScript ghép chuỗi | Truyền mảng arguments, không qua shell; nếu buộc phải qua shell thì quote và test ký tự đặc biệt | SW03 |
| APL-02 | critical | Bí mật lưu sai chỗ | Token, mật khẩu trong UserDefaults, plist, file thường hoặc log | Keychain với kSecAttrAccessible phù hợp; không in ra log | SW03 |
| APL-03 | high | Quyền hệ thống (TCC) không được xử lý khi bị từ chối | Micro, Accessibility, Screen Recording, Automation: chỉ xử lý nhánh được cấp | Kiểm trạng thái, giải thích, mở đúng trang System Settings; chạy lại sau khi được cấp | SW03 |
| APL-04 | high | Mất quyền sau khi cập nhật | Đổi bundle ID, chữ ký hoặc file thực thi của helper giữa các bản | Giữ định danh và cách ký ổn định; thử nâng cấp từ bản trước | SW05 |
| APL-05 | high | Entitlement hoặc ngoại lệ quá rộng | Tắt sandbox, NSAllowsArbitraryLoads, disable-library-validation không có lý do | Chỉ mở đúng thứ cần; ghi lý do cho từng ngoại lệ | SW03 |
| APL-06 | high | API mới hơn deployment target | Gọi API không có #available, hoặc nhánh else trống | #available với đường lui dùng được; test trên phiên bản thấp nhất hỗ trợ | SW05 |
| APL-07 | high | Bundle ký hỏng | Ghi file vào trong .app, sửa Resources sau khi ký, sao chép làm mất chữ ký | Dữ liệu ghi vào Application Support; kiểm codesign --verify --strict sau khi build | SW05 |
| APL-08 | high | Sai chủ sở hữu trạng thái SwiftUI | @ObservedObject cho object tạo ngay trong View, @State khởi tạo từ tham số rồi mong tự cập nhật | @StateObject/@State cho nơi sở hữu, truyền xuống bằng tham số hoặc @Binding | SW02 |
| APL-09 | high | Tiến trình con bị bỏ lại hoặc treo | Process không được terminate khi thoát; Pipe đầy vì không đọc; không có timeout | Đọc cả stdout và stderr, có timeout, dọn khi app thoát hoặc bị kill | SW03 |
| APL-10 | medium | View tính lại quá nhiều | Việc nặng trong body, ForEach dùng id không ổn định, một ObservableObject lớn đổi liên tục | Tách model, id ổn định, đo bằng Instruments | SW02 |
| APL-11 | medium | URL scheme, file mở và kéo thả không được kiểm | onOpenURL thực hiện hành động ngay; đường dẫn từ ngoài dùng thẳng | Kiểm tham số, hỏi lại trước việc có hậu quả, chuẩn hóa đường dẫn | SW03 |
| APL-12 | medium | Thiếu trợ năng và bàn phím | Nút chỉ có icon không có accessibilityLabel; không dùng được bằng bàn phím hoặc VoiceOver | Thêm label, thử VoiceOver và Tab | SW01 |
| APL-13 | low | Số phiên bản không khớp | CFBundleShortVersionString và CFBundleVersion không tăng; bản cài khác commit | Tăng phiên bản mỗi lần phát hành, hiện commit trong app | SW05 |
