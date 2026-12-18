# DPL — Chiến lược triển khai, phát hành và phục hồi

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: khi diff chạm tới; impact: release.

**Nếu bản này hỏng lúc chạy thật, ai biết, biết sau bao lâu, và lùi thế nào?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| DPL-01 | high | Bản cũ và mới không chạy chung được | Đổi API, event, cache, schema cùng lúc trong rolling update | Tương thích N-1 hai chiều, chia nhiều bước | G12.02 |
| DPL-02 | high | Thứ tự deploy không ghi rõ | Consumer, producer, DB, frontend phụ thuộc nhau | Viết thứ tự và điều kiện chuyển bước | G12.02 |
| DPL-03 | high | Rollback không khả thi | Migration đã xóa cột, dữ liệu mới bản cũ không đọc được | Thử rollback ở staging; nếu không được thì ghi forward-fix | G12.02 |
| DPL-04 | high | Rollout không có tiêu chí dừng | Canary chạy nhưng không ai so error rate, latency | Ngưỡng tự động dừng và người theo dõi | G12.02 |
| DPL-06 | high | Cấu hình/secret môi trường đích chưa có | App mới cần biến mới nhưng prod chưa đặt | Checklist cấu hình, validate trước rollout | G11.02 |
| DPL-07 | high | Không truy được bản đang chạy | Không biết digest, commit, phiên bản config | Gắn nhãn version, endpoint info, release record | G12.02 |
| DPL-10 | high | Job/workflow dài bị cắt khi deploy | Worker tắt giữa render, batch | Drain, checkpoint, versioning | G09.02 |
| DPL-05 | medium | Thay đổi rủi ro không có công tắc tắt | Phải deploy lại để tắt | Feature flag, có ngày gỡ | G12.02 |
| DPL-08 | medium | Staging khác production | Khác version DB, kích thước dữ liệu, số replica, TLS | Liệt kê khác biệt và rủi ro còn lại | G12.02 |
| DPL-09 | medium | Không smoke test sau deploy | Coi pod Ready là xong | Kiểm luồng chính, không gây tác dụng thật | G12.02 |
| DPL-11 | medium | Cold start/cache trống sau deploy | Tải dồn vào DB khi mọi pod khởi động | Rollout từ từ, warm-up | G08.01 |
| DPL-12 | medium | Deploy cùng nhiều thay đổi độc lập | Khó biết cái nào gây lỗi | Tách phát hành | G12.02 |
| DPL-13 | medium | Không ai được báo | Support, team phụ thuộc không biết thay đổi | Release note và kênh thông báo | G12.01 |
