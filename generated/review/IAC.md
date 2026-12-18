# IAC — Terraform, cloud và IAM

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: khi diff chạm tới; impact: operations.

**Plan này sẽ xóa, mở hoặc tính tiền thứ gì?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| IAC-01 | critical | Plan xóa hoặc thay thế tài nguyên có dữ liệu | forces replacement trên DB, bucket, đĩa | prevent_destroy, moved block, snapshot trước | G12.02 |
| IAC-03 | critical | Tài nguyên mở ra Internet | 0.0.0.0/0 tới SSH, DB, Redis; bucket công khai | Mạng riêng, bastion/SSM, chặn public access | G05.02 |
| IAC-02 | high | IAM dùng dấu sao | Action hoặc Resource là dấu sao, trust policy cho mọi principal | Quyền tối thiểu, có điều kiện | G05.02 |
| IAC-04 | high | Secret trong state hoặc tfvars | State chứa giá trị rõ kể cả khi đánh dấu sensitive | State mã hóa, hạn chế đọc, lấy từ secret manager | G05.01 |
| IAC-05 | high | State cục bộ hoặc không khóa | Hai người apply cùng lúc | Remote backend có lock và versioning | G11.03 |
| IAC-06 | high | Apply không theo plan đã review | Apply trực tiếp từ máy cá nhân | Lưu file plan, CI apply đúng plan đó | G12.02 |
| IAC-08 | high | count theo danh sách | Bỏ phần tử giữa làm tạo lại các phần tử sau | for_each với khóa ổn định | G11.03 |
| IAC-10 | high | Không mã hóa hoặc không audit | Đĩa, bucket, snapshot, log truy cập tắt | Bật KMS, log, retention | G05.02 |
| IAC-11 | high | DB managed thiếu bảo vệ | Không multi-AZ, backup 0 ngày, deletion protection tắt | Bật theo RPO/RTO | G06.01 |
| IAC-14 | high | CI dùng access key dài hạn | Key tĩnh trong secret | OIDC với role giới hạn theo repo/nhánh | G05.02 |
| IAC-07 | medium | Provider/module không ghim | Thiếu .terraform.lock.hcl, module theo nhánh | Ghim version hoặc SHA | G11.01 |
| IAC-09 | medium | Drift không được xử lý | Sửa tay trên console, ignore_changes rộng | Plan định kỳ, import hoặc hoàn tác | G11.03 |
| IAC-12 | medium | Chi phí không được ước tính | NAT, egress, GPU, instance lớn, không autoscale về 0 | Ước tính, budget alert, tag owner | G08.01 |
| IAC-13 | medium | Môi trường dùng chung state/tài khoản | dev apply có thể đụng prod | Tách state và tài khoản | G11.03 |
| IAC-15 | medium | Vượt quota hoặc hết IP | Subnet nhỏ, hạn mức service | Kiểm quota trước khi scale | G08.01 |
