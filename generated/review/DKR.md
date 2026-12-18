# DKR — Docker image và Compose

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: khi diff chạm tới; impact: operations.

**Image có nhỏ, lặp lại được, không chứa bí mật và dừng đúng cách?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| DKR-01 | critical | Secret nằm trong layer | COPY .env, ARG/ENV chứa token, xóa ở layer sau vẫn còn | RUN --mount=type=secret; xoay key đã lộ | G05.01 |
| DKR-02 | high | Container chạy root hoặc privileged | Thiếu USER, privileged, mount docker.sock, network host | User riêng, cap_drop ALL, read_only | G05.02 |
| DKR-03 | high | PID 1 không nhận tín hiệu | ENTRYPOINT dạng shell, script không exec | Dạng exec, exec "$@", init: true | G11.03 |
| DKR-07 | high | Thiếu .dockerignore | .git, .env, node_modules, data lọt vào context | Thêm và kiểm nội dung image | G05.01 |
| DKR-09 | high | Tải binary không kiểm checksum | Tải script rồi chạy thẳng bằng shell | Ghim phiên bản và kiểm sha256 | G11.01 |
| DKR-10 | high | depends_on chỉ chờ start | DB chưa sẵn sàng | condition: service_healthy và app tự retry | G11.03 |
| DKR-12 | high | Dữ liệu không nằm trên volume | Mất khi recreate; hoặc volume ẩn danh | Named volume, có backup | G06.01 |
| DKR-13 | high | Port DB/quản trị mở ra mọi interface | 5432:5432 bỏ qua firewall host | 127.0.0.1:5432 hoặc chỉ mạng nội bộ | G05.02 |
| DKR-18 | high | GPU khai báo sai | Thiếu reservation, driver/CUDA không khớp, hai container tranh GPU | Khai device, kiểm phiên bản, giới hạn job | G11.03 |
| DKR-04 | medium | Image nền trôi | latest hoặc tag không digest | Ghim phiên bản và digest, có lịch cập nhật | G11.01 |
| DKR-05 | medium | Không multi-stage | Compiler, JDK, cache, source nằm trong image chạy | Tách build/runtime | G11.01 |
| DKR-06 | medium | Thứ tự layer làm hỏng cache | COPY toàn bộ source trước khi cài dependency | Copy lockfile trước | G11.01 |
| DKR-08 | medium | apt/pip/npm không ghim và không dọn | Build lại ra bản khác, image phình | Lockfile, --no-install-recommends, dọn cache cùng layer | G11.01 |
| DKR-11 | medium | Healthcheck thiếu hoặc sai | Gọi công cụ không có trong image; kiểm port thay vì sẵn sàng | Kiểm endpoint readiness | G11.03 |
| DKR-14 | medium | Không giới hạn CPU/RAM/log | Log json-file phình đầy đĩa | mem_limit, max-size/max-file | G08.01 |
| DKR-15 | medium | restart policy che vòng sập | always khiến lỗi cấu hình lặp mãi | on-failure có trần, cảnh báo | G11.03 |
| DKR-16 | medium | compose dev và prod lệch | Biến, volume source, port debug lọt vào prod | docker compose config trong CI cho mọi tổ hợp | G11.02 |
| DKR-17 | medium | Sai kiến trúc CPU | Build trên arm64 chạy amd64, native lib thiếu | buildx đa nền, test trên đúng nền | G11.01 |
