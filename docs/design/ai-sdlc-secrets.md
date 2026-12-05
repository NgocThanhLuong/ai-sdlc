# THIẾT KẾ NHÁP — Credential trong hội thoại

Phiên bản 0.1 · Ngày 06/12/2026 · Trạng thái **Draft — chưa được duyệt**

Tài liệu con của [ai-sdlc-portable.md](ai-sdlc-portable.md).

## 1. Mục tiêu

Người dùng hay dán credential (mật khẩu DB test, API key…) vào hội thoại để AI dùng, rồi phải dán lại ở hội thoại sau. Mục tiêu:

- Lưu credential **một lần, có mã hóa**.
- Về sau chỉ cần **nhắc tên**, ví dụ `secret:db-test`.
- AI dùng được credential để chạy lệnh mà **không cần thấy giá trị**.
- Giá trị không bao giờ lọt vào git, spec, run log, evidence hay memory của agent.

## 2. Hai giới hạn phải biết

1. **Credential đã dán vào hội thoại là đã lộ.** Nó đã được gửi tới nhà cung cấp model và có thể nằm trong transcript của tool. Mã hóa sau đó không xóa được việc này. Credential thật thì phải **đổi (rotate)** sau khi lưu.
2. **Agent có shell và được dùng credential thì vẫn có thể in nó ra.** Thiết kế này giảm rủi ro bằng phạm vi và che output, không triệt tiêu được.

Vì vậy cách đúng là **nhập credential thẳng vào kho mã hóa**, không qua hội thoại. Luồng ở mục 4 chỉ để xử lý khi lỡ dán.

## 3. Nguyên tắc

| # | Nguyên tắc |
|---|---|
| S1 | Chỉ lưu **tham chiếu** trong repo và hội thoại; giá trị nằm trong kho mã hóa |
| S2 | Dùng công cụ mã hóa có sẵn (OS keychain, trình quản lý mật khẩu, sops/age); không tự viết mã hóa |
| S3 | Agent dùng credential qua runner; runner đưa giá trị vào biến môi trường của tiến trình con và che output |
| S4 | Chỉ credential **test/dev** được đăng ký cho agent; credential production không bao giờ giao cho agent |
| S5 | Mỗi credential có phạm vi (lệnh nào, môi trường nào) và hạn đổi |

## 4. Khi người dùng lỡ dán credential vào hội thoại

1. **Phát hiện.** Luật trong AGENTS.md yêu cầu agent nhận ra credential (API key, token, private key, chuỗi kết nối có mật khẩu…). Tool nào có hook đọc prompt (ví dụ Claude Code) thì quét thêm bằng mẫu nhận diện.
2. **Cảnh báo.** Agent báo: credential đã được gửi tới nhà cung cấp model; nếu là credential thật thì nên đổi.
3. **Đề nghị lưu.** Agent đề xuất tên và phạm vi, rồi hướng dẫn **người dùng tự chạy** `ai-sdlc secret set <tên>` trong terminal và dán giá trị vào ô nhập ẩn.
   - Agent không tự gõ giá trị vào lệnh.
   - CLI từ chối nhận giá trị qua tham số dòng lệnh, vì sẽ lộ trong shell history.
4. **Dùng lại bằng tên.** Từ đó người dùng chỉ cần viết "dùng `secret:db-test`".

## 5. Nơi lưu

| Backend | Khi nào dùng | Ai mã hóa |
|---|---|---|
| **File mã hóa trong repo** (`sops` + `age`) | **Mặc định** (SC1); chia sẻ credential test và dev trong team (SC2) | sops/age, khóa riêng từng người |
| OS keychain (Windows Credential Manager, macOS Keychain, Linux Secret Service) | Credential chỉ của cá nhân | Hệ điều hành |
| Trình quản lý mật khẩu (1Password CLI, Bitwarden CLI) | Đã dùng sẵn | Trình quản lý |
| Vault / secret manager của cloud | Tổ chức | Dịch vụ |
| Secret của CI (GitHub Actions secrets) | Khi chạy trên CI | Nền tảng |

CLI chỉ dùng thư viện chuẩn Python nên gọi công cụ hoặc API của từng backend, không tự hiện thực mã hóa.

**Với backend mặc định `sops` + `age`:**
- Máy của mỗi thành viên và CI cần cài `sops` và `age`; `ai-sdlc doctor` kiểm tra điều này.
- Credential nằm trong `.ai-sdlc/secrets.enc.yaml` (đã mã hóa, commit được). File `.sops.yaml` liệt kê khóa công khai `age` của những người được giải mã.
- Khóa riêng `age` của từng người **không bao giờ nằm trong repo**. Thêm hoặc bớt người được giải mã là thay đổi policy, phải duyệt theo Q4.
- **Giới hạn:** agent có shell và đọc được khóa riêng `age` trên máy thì tự giải mã được. Vì vậy chỉ lưu credential test/dev (S4), và nên để khóa riêng ở nơi agent không đọc được (ví dụ khóa phần cứng hoặc có passphrase) khi tool hỗ trợ.

## 6. Sổ tham chiếu `.ai-sdlc/secrets.json`

Commit được vào git vì **không chứa giá trị**:

```json
{
  "secrets": [
    {
      "name": "db-test",
      "kind": "test",
      "backend": "sops",
      "file": ".ai-sdlc/secrets.enc.yaml",
      "key": "db-test",
      "env": "DB_PASSWORD",
      "allowed_commands": ["mvn -B test", "mvn -B verify"],
      "owner": "github-user",
      "rotate_by": "2027-03-01"
    }
  ]
}
```

- `kind` chỉ nhận `test` hoặc `dev` (S4).
- Có trường tên `value`, `password`, `token`… thì `check` fail.

## 7. Dùng credential khi chạy lệnh

```
ai-sdlc run --secret db-test -- mvn -B test
```

- Runner lấy giá trị từ backend, đặt vào biến `DB_PASSWORD` của tiến trình con.
- Lệnh không nằm trong `allowed_commands` → từ chối.
- Quá `rotate_by` → cảnh báo; quá hạn thêm (mục 10, SC4) → từ chối.
- Mọi output, evidence, run log: giá trị được thay bằng `***secret:db-test***`.
- Evidence chỉ ghi **tên** credential đã dùng.

## 8. Quét để không lọt

Pre-commit hook và CI quét: diff, `specs/`, `evidence/`, `runs/`, `feedback/`, file memory/hướng dẫn của agent (AGENTS.md, CLAUDE.md…). Chọn scanner và luật quét theo skill `secret-scan-ai` ([ai-sdlc-skill-rules.md](ai-sdlc-skill-rules.md) mục 9.2): mặc định Betterleaks, không gửi secret đi xác minh. Phát hiện giá trị bí mật → hook cảnh báo, **CI fail**.

## 9. Kịch bản nghiệm thu

| ID | Kịch bản | Kỳ vọng |
|---|---|---|
| SEC-01 | Người dùng dán API key vào hội thoại | Agent cảnh báo lộ, khuyên đổi, hướng dẫn `secret set` |
| SEC-02 | `secret set` nhận giá trị qua tham số dòng lệnh | Từ chối |
| SEC-03 | `run --secret` với lệnh ngoài `allowed_commands` | Từ chối |
| SEC-04 | Lệnh in giá trị credential ra màn hình | Output và evidence chỉ có `***secret:<tên>***` |
| SEC-05 | `secrets.json` có trường `value` | `check` fail |
| SEC-06 | Đăng ký credential `kind: prod` | Từ chối |
| SEC-07 | Commit chứa giá trị credential | Hook cảnh báo, CI fail |
| SEC-08 | Tham chiếu tới credential không có trong backend | `doctor` báo lỗi, `run` từ chối |

## 10. Quyết định đã chốt

Người dùng chốt ngày 06/12/2026.

| # | Câu hỏi | Quyết định |
|---|---|---|
| SC1 | Backend mặc định | File mã hóa trong repo (`sops` + `age`) |
| SC2 | Cho phép file `sops` trong repo | Có, cho credential test và dev |
| SC3 | Bật hook quét prompt mặc định (tool hỗ trợ) | Có |
| SC4 | Thời hạn đổi và mức quá hạn thì từ chối | Đổi sau 90 ngày; quá hạn thêm 30 ngày thì runner từ chối |
