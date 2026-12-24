# Kế hoạch khôi phục: <tên service>

Điền một lần, soát lại mỗi quý và sau mỗi thay đổi lớn về dữ liệu. Một kế hoạch chưa từng thử khôi phục thì chưa phải kế hoạch: ghi ngày thử gần nhất.

| Mục | Nội dung |
|---|---|
| Dữ liệu quan trọng | <bảng, topic, file, bucket> |
| Sao lưu | <cách, tần suất, nơi lưu, ai giữ khóa> |
| Giữ bao lâu | <số ngày> |
| RPO (mất tối đa bao nhiêu dữ liệu) | <ví dụ: 15 phút> |
| RTO (dừng tối đa bao lâu) | <ví dụ: 1 giờ> |
| Lần thử khôi phục gần nhất | <yyyy-mm-dd, kết quả, người làm> |

## Các tình huống

| Tình huống | Cách khôi phục | Kiểm tra sau khi xong |
|---|---|---|
| Release lỗi, code cần quay lại | Rollback theo [runbook.md](runbook.md) mục 4 | Health, smoke test |
| Migration lỗi giữa chừng | <migration có đảo được không? cách đảo, hoặc khôi phục từ bản sao lưu trước migration> | Schema đúng phiên bản; số dòng các bảng chính |
| Mất hoặc hỏng dữ liệu | <khôi phục từ bản sao lưu gần nhất, rồi phát lại thay đổi nếu có> | So số dòng và tổng kiểm với nguồn |
| Mất cả môi trường | <dựng lại từ code và cấu hình trong git, rồi khôi phục dữ liệu> | Smoke test đầy đủ |

## Trước mỗi migration không đảo được

1. Sao lưu và kiểm tra bản sao lưu đọc được.
2. Ghi vào release note: cách quay lại và thời gian ước tính.
3. Có người duyệt cho bước này; AI không tự chạy migration lên môi trường thật.
