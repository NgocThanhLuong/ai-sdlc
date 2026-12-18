# K8S — Kubernetes và Helm

Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: khi diff chạm tới; impact: operations.

**Pod bị giết, node bị drain, bản mới lỗi thì dịch vụ có còn chạy?**

| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |
|---|---|---|---|---|---|
| K8S-01 | high | Thiếu requests/limits hoặc đặt sai | Không request nên lịch sai và bị đuổi trước; limit RAM sát heap; limit CPU gây throttle | Đặt theo số đo; RAM request gần limit | G08.01 |
| K8S-02 | high | Liveness gây restart dây chuyền | Kiểm DB, timeout 1 giây, ngưỡng thấp | Chỉ kiểm nội tại; startupProbe cho app chậm | G11.03 |
| K8S-03 | high | Thiếu readiness | Traffic vào khi app chưa sẵn sàng | readinessProbe kiểm thứ bắt buộc | G11.03 |
| K8S-04 | high | Rớt request khi rollout | Pod nhận SIGTERM trước khi endpoint được gỡ | preStop chờ ngắn, graceful shutdown, grace period đủ | G11.03 |
| K8S-05 | high | Một replica hoặc dồn một node | Không PDB, không topologySpread | Từ 2 replica, PDB, phân tán zone | G11.03 |
| K8S-07 | high | securityContext lỏng | root, privileged, hostPath, hostNetwork, thiếu seccomp | runAsNonRoot, drop ALL, readOnlyRootFilesystem | G05.02 |
| K8S-08 | high | RBAC quá quyền | verbs/resources dấu sao, cluster-admin cho app | Role theo namespace, tối thiểu | G05.02 |
| K8S-10 | high | Secret commit dạng base64 | base64 không phải mã hóa; nằm trong values.yaml | External Secrets, SOPS, Vault | G05.01 |
| K8S-11 | high | Không có NetworkPolicy | Mọi pod gọi được DB | Mặc định chặn, mở từng luồng | G05.02 |
| K8S-13 | high | HPA không hoạt động hoặc dao động | Thiếu request, đo CPU cho việc chờ I/O, scale quá pool DB | Metric đúng, stabilization, trần theo DB | G11.03 |
| K8S-14 | high | Migration chạy trong initContainer mọi pod | Nhiều pod tranh nhau, rollback kẹt | Job/hook riêng, có khóa | G06.03 |
| K8S-15 | high | CronJob chồng hoặc bỏ lượt | concurrencyPolicy mặc định Allow; thiếu startingDeadlineSeconds, timeZone | Forbid, deadline, job idempotent | G09.02 |
| K8S-17 | high | Tag image khả biến | latest với IfNotPresent nên các node chạy bản khác nhau | Tag bất biến hoặc digest | G12.02 |
| K8S-18 | high | StatefulSet/PVC xử lý ẩu | reclaimPolicy Delete, đổi storageClass, RWO với nhiều node | Retain, snapshot, thử khôi phục | G06.01 |
| K8S-06 | medium | PDB chặn drain vĩnh viễn | minAvailable bằng số replica | maxUnavailable: 1 | G11.03 |
| K8S-09 | medium | Token service account tự gắn | Pod không gọi API server vẫn có token | automountServiceAccountToken: false | G05.02 |
| K8S-12 | medium | Đổi ConfigMap nhưng pod không nhận | Env không tự cập nhật, subPath không cập nhật | Checksum annotation để rollout | G11.02 |
| K8S-16 | medium | Job không có trần | Thiếu activeDeadlineSeconds, backoffLimit, ttl | Đặt cả ba | G11.03 |
| K8S-19 | medium | Helm template không được render kiểm tra | Giá trị thiếu, thụt lề sai, selector bất biến bị đổi | helm template + kubeconform, diff trước khi áp dụng | G12.02 |
| K8S-20 | medium | Ingress giới hạn mặc định | Body size, timeout SSE/WebSocket, sticky session | Đặt annotation theo luồng | G11.03 |
