# LLM — Tính năng dùng LLM và sinh nội dung

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: khi diff chạm tới; impact: external.

**Model trả sai, trả rác hoặc bị dẫn dụ thì hệ thống có chặn được không?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| LLM-01 | critical | Prompt injection dẫn tới hành động | Nội dung web, file, người dùng được đưa vào prompt của agent có tool | Tách dữ liệu khỏi chỉ thị, tool quyền tối thiểu, người duyệt hành động nhạy cảm | G05.02 |
| LLM-02 | critical | Thực thi trực tiếp đầu ra của model | Output đi vào shell, SQL, eval, đường dẫn file, HTML | Schema chặt, allowlist, escape | G05.02 |
| LLM-03 | high | Không validate đầu ra có cấu trúc | json.loads rồi dùng ngay; thiếu trường, sai kiểu, bọc markdown | Kiểm schema, thử lại có giới hạn, lỗi rõ | G02.01 |
| LLM-04 | high | Không xử lý bị cắt hoặc từ chối | Bỏ qua stop reason/finish reason, nội dung rỗng | Kiểm lý do dừng trước khi dùng | G02.01 |
| LLM-05 | high | Không có trần token, số vòng và chi phí | Agent loop, retry, context phình | Giới hạn vòng, token, tiền theo job | G09.03 |
| LLM-06 | high | Gửi dữ liệu nhạy cảm vào prompt | Secret, PII, nội dung tenant khác | Lọc và tối thiểu hóa dữ liệu | G05.01 |
| LLM-08 | high | Đổi prompt không có đánh giá | Sửa prompt, model mà không so trước/sau | Bộ mẫu cố định và tiêu chí chấm | G04.01 |
| LLM-09 | high | Coi nội dung model là sự thật | Tin, số liệu, trích dẫn không kiểm nguồn | Bắt buộc nguồn, bước kiểm chứng, người duyệt | G02.01 |
| LLM-12 | high | Vi phạm quyền hình ảnh, giọng nói, bản quyền | Dùng mặt/giọng người thật, tài sản không rõ license | Kiểm consent và license trước khi sinh/đăng | G02.01 |
| LLM-07 | medium | Tên model và tham số rải rác trong code | Gắn cứng nhiều nơi, không rõ bản nào đã dùng | Cấu hình tập trung, lưu model và version prompt cùng kết quả | G11.02 |
| LLM-10 | medium | Cache sai khóa | Khóa thiếu model, prompt version, tham số, seed | Đưa đủ thành phần vào khóa | G02.01 |
| LLM-11 | medium | Fallback model khác năng lực | Model dự phòng không hỗ trợ JSON, ảnh, độ dài context | Kiểm capability trước khi chọn | G09.01 |
