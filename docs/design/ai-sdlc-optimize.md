# THIẾT KẾ NHÁP — Tối ưu context, token, output và quan sát prompt

Phiên bản 0.1 · Ngày 06/12/2026 · Trạng thái **Đã duyệt** (owner, 2026-12-23)

Tài liệu con của [ai-sdlc-portable.md](ai-sdlc-portable.md). Chạy ở **bước 5 khi cài đặt**, ngay trước `doctor` ([ai-sdlc-install.md](ai-sdlc-install.md) mục 5.6) và chạy lại được bất cứ lúc nào bằng `ai-sdlc optimize`.

## 1. Mục tiêu

| Nhóm | Mục tiêu |
|---|---|
| Context | Agent chỉ nạp thứ cần cho việc đang làm |
| Token | Bớt token cho output lệnh, đọc lại file, model đắt ở vai rẻ |
| Output | Kết quả của agent ngắn, đúng khuôn, máy đọc được |
| Quan sát | Xem được prompt, token, chi phí, tool call theo từng run, vai, bước SDD |

## 2. Nguyên tắc

| # | Nguyên tắc |
|---|---|
| O1 | Làm tối ưu có sẵn trong ai-sdlc trước; công cụ ngoài là tùy chọn |
| O2 | **Không làm mất bằng chứng.** Chỉ nén phần agent đọc; evidence luôn giữ output đầy đủ kèm hash; output của lệnh lỗi luôn hiện đủ thông báo lỗi. Nén quá tay khiến agent chạy lại lệnh và tốn token hơn |
| O3 | Công cụ ngoài phải có license mã nguồn mở, đã được đọc, ghim phiên bản. ai-sdlc chỉ phát hiện và hỏi; **không tự cài toàn cục, không chạy `curl \| sh`**, và tắt telemetry của chính công cụ đó |
| O4 | Đo trước và sau. Con số tiết kiệm do nhà phát triển công cụ công bố chỉ để tham khảo |
| O5 | Prompt chứa code và có thể chứa credential. Khi telemetry bật, nội dung prompt được ghi mặc định (OQ3) nhưng **luôn qua bước che credential ở collector**, chỉ lưu ở hệ thống tự host, có thời hạn lưu. Thiếu bước che thì không ghi nội dung |

## 3. Bước tối ưu cuối khi cài đặt

```mermaid
flowchart LR
    A["Đo trước"] --> B["Áp tối ưu có sẵn"]
    B --> C["Đề xuất công cụ ngoài (hỏi)"]
    C --> D["Bật quan sát (tùy chọn)"]
    D --> E["Đo lại, ghi báo cáo"]
```

1. **Đo trước.** Ước lượng token (số ký tự / 4, chỉ là xấp xỉ) của chỉ dẫn luôn được nạp cho từng tool (AGENTS.md, rule, steering…); đếm MCP server khai trong project; tìm thư mục lớn, sinh ra hoặc phụ thuộc chưa bị loại khỏi context.
2. **Áp tối ưu có sẵn** (mục 4–6). Mọi file thay đổi đều theo loại managed / managed block của tài liệu cài đặt.
3. **Đề xuất công cụ ngoài** (mục 7): phát hiện công cụ đã có trên máy, hỏi có dùng không, chỉ ghi cấu hình khi người dùng đồng ý.
4. **Bật quan sát** (mục 8): hướng dẫn và kiểm tra; không tự bật telemetry cấp người dùng.
5. **Đo lại**, ghi `.ai-sdlc/reports/optimize.md`: số liệu trước/sau, việc đã làm, việc đề xuất.

`doctor` cảnh báo khi chỉ dẫn luôn nạp vượt ngân sách hoặc có thư mục lớn chưa bị loại.

## 4. Tối ưu context (có sẵn)

| Kỹ thuật | Cách làm |
|---|---|
| Ngân sách chỉ dẫn | Tổng chỉ dẫn luôn nạp cho mỗi tool không vượt `optimize.instruction_budget_tokens` (mục 11, OQ1) |
| Tách chi tiết vào skill | Skill chỉ nạp phần mô tả cho tới khi cần; quy trình dài nằm trong skill, không nằm trong AGENTS.md |
| Chỉ dẫn theo component | Monorepo (I4): mỗi component có khối chỉ dẫn riêng, chỉ nạp khi làm ở component đó. Mức hỗ trợ file chỉ dẫn lồng nhau của từng tool *(cần kiểm tra)* |
| Loại file khỏi context | Build output, thư mục phụ thuộc, file sinh ra, file lớn hoặc nhị phân, `.env*`. Cursor: `.cursorignore`. Claude Code: luật `deny` cho `Read` trong `.claude/settings.json`. Copilot: content exclusion là cài đặt trên GitHub, người làm. Codex, Kiro *(cần kiểm tra)* |
| Giữ prompt cache | Nội dung sinh ra phải tất định: không có thời điểm sinh, thứ tự cố định. Phần đầu prompt ổn định thì cache trúng nhiều hơn |
| Ít MCP server | Định nghĩa tool của mỗi MCP server chiếm context; chỉ khai server project cần. `doctor` đếm và cảnh báo |
| Context pack theo vai | Handoff packet có trần kích thước (A5 trong [ai-sdlc-subagents.md](ai-sdlc-subagents.md)) |
| Khám phá bằng sub-agent | Việc đọc nhiều file giao cho sub-agent; orchestrator chỉ nhận kết luận |
| Phiên mới cho task mới | AGENTS.md hướng dẫn bắt đầu phiên mới hoặc compact khi chuyển task |

## 5. Tiết kiệm token (có sẵn)

| Kỹ thuật | Cách làm |
|---|---|
| **Runner tóm tắt output** | `ai-sdlc run` và `run-evidence` trả cho agent: lệnh, exit code, số test, danh sách test fail **kèm đầy đủ thông báo lỗi và stack trace**, đường dẫn tới log đầy đủ. Phần output thành công được lược. Evidence lưu log đầy đủ và sha256 |
| Không đọc lại file không đổi | Handoff packet ghi hash; agent được hướng dẫn không đọc lại file có hash không đổi |
| Model rẻ cho vai rẻ | Surveyor, analyzer (SA5) |
| Ngân sách lượt | `max_turns`, `max_minutes` cho từng vai |
| Sửa bằng diff | Agent sửa từng đoạn, không viết lại cả file |

## 6. Tối ưu output (có sẵn)

| Kỹ thuật | Cách làm |
|---|---|
| Kết quả có khuôn | Sub-agent trả `agent-result` JSON, không viết văn xuôi dài |
| Báo cáo cuối ngắn | Mẫu: kết quả, thay đổi, evidence, việc còn lại |
| Formatter tự chạy | Hook chạy `commands.format` của project (prettier, black, gofmt…) sau khi agent sửa file, để agent không tốn token tự căn chỉnh |
| Văn phong | Theo `doc-writing-ai`; dùng output style nếu tool hỗ trợ |

## 7. Công cụ ngoài

Kiểm tra ngày 06/12/2026 trên trang GitHub và file license của từng repo. Con số tiết kiệm token trong README chưa được kiểm chứng độc lập.

### 7.1 Nên dùng (tùy chọn, hỏi khi cài)

| Công cụ | License | Dùng cho | Điều kiện |
|---|---|---|---|
| ast-grep | MIT | Tìm kiếm theo cấu trúc mã (AST), ít nhiễu hơn grep | Chế độ `--rewrite` sửa file; chỉ cho agent dùng chế độ tìm kiếm |
| ccusage | MIT | Đọc log cục bộ để thống kê token và chi phí (Claude Code, Codex, Copilot CLI…) | Telemetry của ccusage **bật mặc định**; init đặt `DO_NOT_TRACK=1` hoặc dùng `--offline` |
| repomix | MIT | Đóng gói context cho tool không đọc file trực tiếp | Không dùng `--remote-trust-config`; file cấu hình của repomix được thực thi khi nạp; giữ secretlint bật |

### 7.2 Dùng có điều kiện

| Công cụ | License | Dùng cho | Điều kiện |
|---|---|---|---|
| rtk, **chỉ bản `rtk-oss`** | Apache-2.0 (bản đầy đủ có engine BUSL-1.1, không phải mã nguồn mở theo OSI) | Nén output lệnh shell trước khi vào context | Không thêm pipeline bên thứ ba; telemetry tắt mặc định; lệnh lỗi trả output gốc; evidence vẫn lấy từ runner ai-sdlc |
| Serena | GPL-3.0-or-later (thư viện SolidLSP là MIT) | MCP điều hướng theo symbol qua LSP, tránh đọc cả file | Copyleft: dùng như công cụ thì được, không đóng gói vào ai-sdlc. Bản v2 có giao diện chạy code, cần xem mô hình bảo mật trước |

### 7.3 Chưa nên dùng

| Công cụ | Lý do |
|---|---|
| lean-ctx | Repo kiểm tra được là bản fork 0 sao; bản gốc chưa kiểm tra |
| trs | MIT, nhưng README kể một lỗi viết lại lệnh từng biến lệnh dọn dẹp thành `rm -rf /*`; cài bằng `curl \| sh`; ít người dùng |
| token-optimizer | PolyForm Noncommercial: không phải mã nguồn mở |
| claudectx | Rất ít người dùng; gọi Anthropic API, cài cron, ví dụ đưa API key lên dòng lệnh |
| JFrog Boost | Chưa xác minh license; telemetry và tự cập nhật bật mặc định; phải chấp nhận điều khoản |
| Context7 | Client MIT nhưng backend là dịch vụ đóng, cần API key; tài liệu do cộng đồng đóng góp, không đảm bảo an toàn; thêm token chứ không bớt |

## 8. Quan sát và trực quan hóa prompt

### 8.1 Telemetry có sẵn của từng tool

| Tool | Khả năng | Ghi chú |
|---|---|---|
| Claude Code | OpenTelemetry: metrics (token, chi phí, phiên…), events (`user_prompt`, `tool_result`, `api_request`…), traces (beta). Bật bằng `CLAUDE_CODE_ENABLE_TELEMETRY=1` và exporter OTLP | Nội dung prompt **bị che mặc định**; `OTEL_LOG_USER_PROMPTS=1` mới ghi. `.claude/settings.json` của repo không bật được telemetry, nên do người dùng hoặc tổ chức bật |
| GitHub Copilot | OpenTelemetry (traces, metrics, events) do admin cấu hình | Mặc định không ghi prompt, response, tham số tool |
| Codex | *(cần kiểm tra)* | |
| Cursor | *(cần kiểm tra)* | |
| Kiro | Chưa thấy hỗ trợ xuất OpenTelemetry *(cần kiểm tra)* | |

**Lớp chung cho mọi tool:** `ai-sdlc telemetry export` chuyển run log (`runs/*.json`) thành span OpenTelemetry và gửi tới collector cục bộ (CLI dùng HTTP của thư viện chuẩn). Nhờ vậy tool không có telemetry (Cursor, Kiro) vẫn có số liệu ở mức ai-sdlc: bước, vai, cổng, evidence, thời gian. Token của các tool này lấy từ log cục bộ qua ccusage nếu có.

### 8.2 Đường đi của dữ liệu

```mermaid
flowchart LR
    T1["Claude Code / Copilot (OTLP)"] --> C["OTel Collector cục bộ (che credential)"]
    T2["ai-sdlc telemetry export (run log)"] --> C
    C --> B["Backend tự host"]
    B --> V["Dashboard: prompt, token, chi phí, trace"]
```

- Orchestrator đặt `OTEL_RESOURCE_ATTRIBUTES` (ví dụ `ai_sdlc.run_id`, `ai_sdlc.req_id`, `ai_sdlc.role`) khi mở phiên L2, để nối telemetry của tool với run của ai-sdlc.
- Collector che credential trước khi lưu. Cơ chế chắc chắn hơn vẫn là không bật ghi nội dung ở chính tool (ví dụ các biến `OTEL_LOG_*` của Claude Code).

### 8.3 Backend

| Backend | License | Ghi chú | Đề xuất |
|---|---|---|---|
| **Langfuse** | MIT, trừ thư mục `ee/` có license riêng | Tự host, nhận OTLP; xem trace, phiên, chi phí, prompt | **Mặc định đề xuất.** Đặt `TELEMETRY_ENABLED=false` (Langfuse tự gửi telemetry mặc định); không dùng tính năng `ee/` |
| Opik | Apache-2.0 | Tự host (Docker, Helm), hỗ trợ OpenTelemetry | Thay thế; telemetry của chính Opik chưa xác minh |
| Jaeger + Grafana | Apache-2.0 / AGPL-3.0 | Trace và dashboard tổng quát | Khi đã có sẵn hạ tầng này. Grafana AGPL: dùng nội bộ thì được; sửa rồi cung cấp như dịch vụ thì phải công bố mã |
| Phoenix | Elastic License 2.0 | Không phải mã nguồn mở theo OSI | Chưa nên |
| Helicone | Apache-2.0 | Là gateway nằm trên đường gửi request tới model; nhiều dịch vụ | Chưa nên làm mặc định |

### 8.4 Dashboard gợi ý

- Token và chi phí theo run, vai, bước SDD, tool, model; tỷ lệ trúng cache.
- Số tool call, số lỗi, số lần chạy lại lệnh.
- Thời gian chờ ở từng cổng duyệt; số vòng Converge.
- Prompt theo phiên (đã che credential); có mặc định khi telemetry bật (OQ3).
- Tác động của tối ưu: so sánh trước/sau.

### 8.5 Riêng tư

- Telemetry tắt mặc định; bật ở bước tối ưu khi người dùng đồng ý.
- Khi telemetry bật, ghi cả metrics, events và **nội dung prompt đã che credential** (OQ3). Project tắt ghi nội dung bằng `capture_prompt_content: false`.
- Che credential ở collector là **bắt buộc**: `doctor` fail nếu `capture_prompt_content` bật mà collector không có bước che. Quét theo [ai-sdlc-secrets.md](ai-sdlc-secrets.md) mục 8.
- Che credential dựa trên mẫu nên không bắt được mọi thứ. Code nội bộ và dữ liệu nghiệp vụ trong prompt **không bị che**, và cả team dự án xem được (OQ5). Project có dữ liệu khách hàng thật nên tắt ghi nội dung.
- Đổi `capture_prompt_content`, `viewers` hay `retention_days` là thay đổi policy, phải duyệt theo Q4.
- Claude Code: repo không bật được telemetry, nên `init` chỉ in hướng dẫn đặt `CLAUDE_CODE_ENABLE_TELEMETRY=1` và `OTEL_LOG_USER_PROMPTS=1` cho người dùng tự làm.
- Chỉ gửi tới backend tự host, lưu 30 ngày rồi xóa (OQ4).

## 9. Cấu hình trong `project.json`

```json
{
  "optimize": {
    "instruction_budget_tokens": 2000,
    "summarize_command_output": true,
    "external_tools": { "ast-grep": false, "ccusage": false, "repomix": false, "rtk-oss": false, "serena": false }
  },
  "telemetry": {
    "enabled": false,
    "otlp_endpoint": "http://localhost:4318",
    "backend": "langfuse",
    "capture_prompt_content": true,
    "retention_days": 30,
    "viewers": "team"
  }
}
```

`commands.format` (lệnh formatter của project) được `init` phát hiện và hỏi xác nhận như các lệnh build/test.

## 10. Kịch bản nghiệm thu

| ID | Kịch bản | Kỳ vọng |
|---|---|---|
| OPT-01 | Chỉ dẫn luôn nạp vượt ngân sách | `doctor` cảnh báo; `optimize` đề xuất chuyển phần chi tiết vào skill |
| OPT-02 | Test fail 3/200 | Agent nhận tóm tắt có đủ thông báo lỗi của 3 test; evidence giữ log đầy đủ, hash khớp |
| OPT-03 | Công cụ nén làm mất dòng lỗi | Evidence vẫn lấy từ runner; agent có đường dẫn tới log đầy đủ |
| OPT-04 | Công cụ ngoài chỉ có cách cài `curl \| sh` | ai-sdlc không chạy; chỉ in hướng dẫn |
| OPT-05 | Bật ccusage | Telemetry của ccusage bị tắt |
| OPT-06 | PR đổi `capture_prompt_content`, `viewers` hoặc `retention_days` chưa được duyệt | CI fail |
| OPT-07 | Prompt chứa credential khi ghi nội dung đang bật | Collector che trước khi lưu |
| OPT-08 | Khối sinh ra chứa thời điểm sinh | `check` fail (giữ prompt cache) |
| OPT-09 | Máy không có công cụ ngoài nào | `optimize` vẫn áp phần có sẵn và ghi báo cáo |
| OPT-10 | Cursor và Kiro không có telemetry | Dashboard vẫn có số liệu ở mức ai-sdlc từ run log |
| OPT-11 | `capture_prompt_content` bật nhưng collector không có bước che credential | `doctor` fail; không gửi nội dung prompt |
| OPT-12 | Người ngoài team dự án mở dashboard | Backend từ chối |
| OPT-13 | Dữ liệu telemetry quá 30 ngày | Bị xóa theo `retention_days` |

## 11. Quyết định đã chốt

Người dùng chốt ngày 06/12/2026.

| # | Câu hỏi | Quyết định |
|---|---|---|
| OQ1 | Ngân sách chỉ dẫn luôn nạp cho mỗi tool | 2.000 token; vượt thì `doctor` cảnh báo |
| OQ2 | Backend quan sát mặc định | Langfuse tự host, tắt telemetry riêng của Langfuse, không dùng `ee/` |
| OQ3 | Có ghi nội dung prompt không | **Có, mặc định** khi telemetry bật; luôn che credential ở collector; project tắt được |
| OQ4 | Thời hạn lưu telemetry | 30 ngày |
| OQ5 | Ai được xem dashboard | Cả team dự án (`viewers: "team"`); giá trị khác: `owner`, `approvers` |
| OQ6 | Có dùng `rtk-oss` và Serena không | Tùy chọn, mặc định tắt; `init` phát hiện và hỏi |
