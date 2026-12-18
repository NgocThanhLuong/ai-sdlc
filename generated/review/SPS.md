# SPS — Spring Security

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: stack java-spring; khi diff chạm tới.

**Một request không có quyền có thật sự bị chặn ở mọi đường?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| SPS-01 | critical | permitAll hoặc matcher quá rộng | requestMatchers("/api/**").permitAll(), thiếu anyRequest() | Kết thúc bằng anyRequest().authenticated() hoặc denyAll | G05.02 |
| SPS-02 | critical | Quy tắc rộng đứng trước quy tắc hẹp | Matcher đầu tiên khớp sẽ thắng | Cụ thể trước; test từng route với từng vai trò | G05.02 |
| SPS-05 | critical | @PreAuthorize không có hiệu lực | Thiếu @EnableMethodSecurity, gọi nội bộ this, đặt trên method private | Bật và viết test bị từ chối | G05.02 |
| SPS-07 | critical | Chỉ kiểm vai trò, không kiểm chủ sở hữu | USER nào cũng đọc được đơn của USER khác | Điều kiện owner/tenant trong query hoặc biểu thức | G05.02 |
| SPS-03 | high | web.ignoring() cho endpoint động | Bỏ toàn bộ filter, mất cả security header | Dùng permitAll, chỉ ignore tài nguyên tĩnh | G05.02 |
| SPS-04 | high | Nhiều SecurityFilterChain chồng hoặc hở | Thiếu securityMatcher/@Order, route mới không thuộc chain nào | Chain cuối bao tất cả; test route lạ | G05.02 |
| SPS-06 | high | Nhầm hasRole và hasAuthority | hasRole tự thêm tiền tố ROLE_; claim JWT không có tiền tố | Thống nhất mapping trong converter | G05.02 |
| SPS-08 | high | Tắt CSRF khi vẫn dùng cookie/session | csrf.disable() copy từ ví dụ REST | Chỉ tắt khi token nằm ở header Authorization | G05.02 |
| SPS-09 | high | JWT thiếu kiểm aud | Resource server mặc định kiểm chữ ký, thời hạn, issuer; audience phải tự cấu hình | Khai audiences hoặc validator riêng | G05.02 |
| SPS-10 | high | Mật khẩu mã hóa sai | NoOpPasswordEncoder, SHA không salt, so chuỗi bằng equals | DelegatingPasswordEncoder, matches() | G05.02 |
| SPS-12 | high | CORS cấu hình ngoài security | Preflight bị 401, hoặc allowedOriginPatterns dấu sao kèm credentials | http.cors với CorsConfigurationSource, allowlist | G05.02 |
| SPS-13 | high | SecurityContext mất hoặc rò qua thread | @Async, CompletableFuture không có principal hoặc giữ principal cũ | DelegatingSecurityContextExecutor; truyền user ID tường minh | G05.02 |
| SPS-14 | high | Actuator, Swagger, H2 console lộ | exposure include dấu sao kèm permitAll | Cổng quản trị nội bộ, yêu cầu vai trò | G05.02 |
| SPS-15 | high | SpEL từ đầu vào người dùng | parseExpression(request...) | Không parse dữ liệu ngoài; SimpleEvaluationContext | G05.02 |
| SPS-11 | medium | Session fixation hoặc session không thu hồi | Tắt sessionFixation, logout không xóa session/refresh token | Giữ mặc định, thu hồi khi đổi mật khẩu | G05.02 |
| SPS-16 | medium | Thông báo đăng nhập làm lộ tài khoản tồn tại | Lỗi hoặc thời gian phản hồi khác nhau | Cùng thông báo và cùng chi phí tính | G05.02 |
| SPS-17 | medium | Test tắt security | addFilters=false, @WithMockUser ADMIN ở mọi test | Test 401, 403 và đúng quyền | G04.01 |
