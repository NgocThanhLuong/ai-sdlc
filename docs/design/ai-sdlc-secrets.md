# THIẾT KẾ NHÁP — Credential trong hội thoại

Phiên bản 0.2 · Ngày 2026-12-23 · Trạng thái **Đã duyệt** (owner, 2026-12-23)

Tài liệu con của [ai-sdlc-portable.md](ai-sdlc-portable.md). Bản 0.2 theo quyết định của owner ngày 2026-12-23: kho secret là tool Rust riêng của ai-sdlc (`aisdlc vault`, lưu SQLite), thay cho `sops` + `age`; secret lỡ dán vào hội thoại được tự lưu vào kho này. Nguyên tắc bảo mật chung ở [ai-sdlc-zero-trust.md](ai-sdlc-zero-trust.md).

## Trạng thái cài đặt (2026-12-23, `rust/`)

Đã có và có test (Linux, trong Docker): `vault set|list|edit|delete|reveal|scrub`, mã hóa từng giá trị bằng XChaCha20-Poly1305 (tên secret là associated data nên đổi chỗ hai dòng bị phát hiện), khóa dữ liệu bọc bằng passphrase qua Argon2id, `guard prompt` (định dạng `claude` và `grok`), `run --secret` (đúng từng lệnh trong `allowed_commands`, che output, hạn đổi), `secrets check`, audit log chuỗi hash. SEC-02..06 và SEC-08..11 có test.

| Chưa xong | Ghi chú |
|---|---|
| Windows DPAPI, nhập ẩn trên console Windows | Biên dịch được (`cargo check --target x86_64-pc-windows-msvc`), **chưa chạy** vì máy dev chưa có MSVC Build Tools |
| Keychain (macOS), Secret Service (Linux) | Hiện dùng passphrase qua biến `AISDLC_VAULT_PASSPHRASE` |
| `reveal` hỏi PIN hoặc Windows Hello | Hiện bắt người gõ lại tên secret trên console; script và agent không có console nên thất bại (SEC-11) |
| Truy cập vault qua named pipe/Unix socket | Làm cùng hub (M6); hiện CLI mở thẳng file |
| Nối hook `guard prompt` vào Claude Code và Grok Build | Installer, M5. Định dạng trả lời của Grok Build chưa thử trên máy thật **(cần kiểm tra)** |
| `guard scan` (SEC-07), so với giá trị trong vault | M3 |
| Che output chỉ khớp nguyên giá trị | Giá trị bị mã hóa lại (base64…) trong output thì không che được |
| Bộ nhận diện bỏ sót mật khẩu thuần chữ thường dưới `password = ` | Cố ý, để tránh chặn nhầm prompt bình thường |

## 1. Mục tiêu

Người dùng hay dán credential (mật khẩu DB test, API key…) vào hội thoại để AI dùng, rồi phải dán lại ở hội thoại sau. Mục tiêu:

- Lưu credential **một lần, có mã hóa**, trong kho local `aisdlc vault`.
- Về sau chỉ cần **nhắc tên**, ví dụ `secret:db-test`.
- AI dùng được credential để chạy lệnh mà **không thấy giá trị**.
- Giá trị không bao giờ lọt vào git, spec, run log, evidence, kho tri thức hay memory của agent.

## 2. Ba giới hạn phải biết

1. **Prompt bị chặn vẫn có thể nằm trên đĩa.** Hook chặn prompt (Claude Code `UserPromptSubmit`, Grok Build `beforeSubmitPrompt`) ngăn prompt tới model. Nhưng tài liệu Claude Code ghi rõ prompt vẫn có thể nằm trong transcript và lịch sử prompt ở máy: "A blocking hook isn't a way to keep a secret off disk" (code.claude.com/docs/en/hooks, đọc 2026-12-23). Vì vậy cần bước dọn ở mục 4.
2. **Tool không có hook chặn prompt thì secret đã tới model.** Khi đó credential thật phải đổi (rotate).
3. **Agent có shell và được dùng credential vẫn có thể in nó ra.** Phạm vi lệnh và việc che output giảm rủi ro, không triệt tiêu được.

Cách tốt nhất vẫn là nhập thẳng vào kho: `aisdlc vault set <tên>`.

## 3. Nguyên tắc

| # | Nguyên tắc |
|---|---|
| S1 | Chỉ lưu **tham chiếu** trong repo và hội thoại; giá trị nằm trong kho mã hóa |
| S2 | Không tự viết thuật toán mã hóa: dùng thư viện mã hóa đã được kiểm định (danh sách crate, quyết định RS1 của [lộ trình](../roadmap.md)) và kho khóa của hệ điều hành |
| S3 | Agent dùng credential qua runner; runner đưa giá trị vào biến môi trường của tiến trình con và che output |
| S4 | Chỉ credential **test/dev** được đăng ký cho agent; credential production không bao giờ giao cho agent |
| S5 | Mỗi credential có phạm vi (lệnh nào, môi trường nào) và hạn đổi |
| S6 | Xem giá trị cần người xác nhận ngay lúc đó (PIN, Windows Hello); agent không bao giờ xem được |

## 4. Khi người dùng lỡ dán credential vào hội thoại

**Tool có hook chặn prompt** (Claude Code, Grok Build):

1. **Phát hiện.** Hook `aisdlc guard prompt` quét prompt bằng bộ mẫu nhận diện (API key, token, private key, chuỗi kết nối có mật khẩu, JWT…).
2. **Chặn.** Có secret thì hook chặn prompt, nên prompt không tới model.
3. **Lưu.** Hook ghi giá trị vào `aisdlc vault` với tên đề xuất theo loại và ngày, ví dụ `pasted-gitlab-token-20261223-1`, `kind: dev`, chưa có lệnh nào được dùng.
4. **Báo người dùng** trong lời chặn, không lặp lại giá trị: đã lưu với tên gì; gõ lại yêu cầu và dùng `secret:<tên>`; đổi tên hay phạm vi bằng `aisdlc vault edit <tên>`.
5. **Dọn transcript.** `aisdlc vault scrub` tìm giá trị trong transcript và lịch sử prompt của tool ở máy (ví dụ `~/.claude/projects/*.jsonl`) và thay bằng `***secret:<tên>***`. Lệnh chạy thử trước, sao lưu file gốc rồi mới ghi, và chỉ chạy khi người xác nhận.

**Tool không có hook chặn prompt** (Codex, Copilot, **(cần kiểm tra)**):

1. Luật trong `AGENTS.md` yêu cầu agent nhận ra credential.
2. Agent báo: credential đã tới nhà cung cấp model; credential thật phải đổi.
3. Agent hướng dẫn người dùng tự chạy `aisdlc vault set <tên>` và dán vào ô nhập ẩn. Agent không tự gõ giá trị; CLI từ chối giá trị truyền qua tham số dòng lệnh.

## 5. Kho `aisdlc vault`

| Thuộc tính | Thiết kế |
|---|---|
| Nơi lưu | File SQLite `~/.ai-sdlc/vault.db`, ngoài mọi repo |
| Mã hóa | Mỗi giá trị mã hóa riêng (AEAD, ví dụ XChaCha20-Poly1305) bằng khóa dữ liệu; khóa dữ liệu được bọc bằng kho khóa của OS: Windows DPAPI, macOS Keychain, Linux Secret Service. Máy không có kho khóa thì dùng passphrase qua Argon2id |
| Siêu dữ liệu | Tên, `kind`, lệnh được phép, biến môi trường, hạn đổi, người tạo, lần dùng cuối: đọc được mà không cần giải mã |
| Truy cập | Qua named pipe hoặc Unix socket của tiến trình vault, theo [ai-sdlc-zero-trust.md](ai-sdlc-zero-trust.md) mục 2. Runner xin giá trị cho một lệnh cụ thể; vault kiểm lệnh rồi mới trả |
| Xem giá trị | `aisdlc vault reveal <tên>` hỏi PIN hoặc Windows Hello mỗi lần (S6) |
| Chia sẻ trong team | Chưa làm. Sau này: `vault export --to <khóa công khai của người nhận>` tạo gói mã hóa chỉ người đó mở được |
| Audit | Mọi lần đặt, dùng, xem, xóa ghi vào audit log của hub, chỉ ghi tên, không ghi giá trị |

## 6. Sổ tham chiếu `.ai-sdlc/secrets.json`

Commit được vào git vì **không chứa giá trị**:

```json
{
  "secrets": [
    {
      "name": "db-test",
      "kind": "test",
      "backend": "vault",
      "env": "DB_PASSWORD",
      "allowed_commands": ["mvn -B test", "mvn -B verify"],
      "owner": "luongtn",
      "rotate_by": "2027-03-01"
    }
  ]
}
```

- `kind` chỉ nhận `test` hoặc `dev` (S4).
- Có trường tên `value`, `password`, `token`… thì `check` fail.
- Mỗi người có vault riêng; sổ tham chiếu cho biết project cần những tên nào.

## 7. Dùng credential khi chạy lệnh

```
aisdlc run --secret db-test -- mvn -B test
```

- Runner xin giá trị từ vault, đặt vào biến `DB_PASSWORD` của tiến trình con.
- Lệnh không nằm trong `allowed_commands` → vault từ chối.
- Quá `rotate_by` → cảnh báo; quá hạn thêm 30 ngày → từ chối (SC4).
- Mọi output, evidence, run log: giá trị được thay bằng `***secret:db-test***`.
- Evidence chỉ ghi **tên** credential đã dùng.

## 8. Quét để không lọt

`aisdlc guard scan` dùng chung bộ mẫu nhận diện với mục 4. Nó chạy ở pre-commit, ở CI, và ở hook sau khi agent ghi file. Phạm vi quét: diff, `specs/`, `evidence/`, `runs/`, kho tri thức, file hướng dẫn của agent (`AGENTS.md`, `CLAUDE.md`…). Ngoài mẫu, guard còn so với giá trị thật trong vault (qua hash, không giải mã ra file). Phát hiện → hook cảnh báo, **CI fail**.

## 9. Kịch bản nghiệm thu

| ID | Kịch bản | Kỳ vọng |
|---|---|---|
| SEC-01 | Người dùng dán API key vào Codex (không có hook chặn) | Agent cảnh báo lộ, khuyên đổi, hướng dẫn `vault set` |
| SEC-02 | `vault set` nhận giá trị qua tham số dòng lệnh | Từ chối |
| SEC-03 | `run --secret` với lệnh ngoài `allowed_commands` | Từ chối |
| SEC-04 | Lệnh in giá trị credential ra màn hình | Output và evidence chỉ có `***secret:<tên>***` |
| SEC-05 | `secrets.json` có trường `value` | `check` fail |
| SEC-06 | Đăng ký credential `kind: prod` | Từ chối |
| SEC-07 | Commit chứa giá trị credential | Hook cảnh báo, CI fail |
| SEC-08 | Tham chiếu tới credential không có trong vault | `doctor` báo lỗi, `run` từ chối |
| SEC-09 | Người dùng dán GitLab token vào Claude Code | Prompt bị chặn, không tới model; token nằm trong vault; lời chặn không chứa token |
| SEC-10 | `vault scrub` sau SEC-09 | Transcript không còn token; bản gốc đã sao lưu; chạy thử không ghi gì |
| SEC-11 | Agent chạy `vault reveal` | Bị hỏi PIN hoặc Windows Hello; agent không trả lời được nên thất bại |

## 10. Quyết định đã chốt

Người dùng chốt ngày 06/12/2026, đổi SC1, SC2 và thêm SC5 ngày 2026-12-23.

| # | Câu hỏi | Quyết định |
|---|---|---|
| SC1 | Backend mặc định | Tool Rust riêng `aisdlc vault`, lưu SQLite, ngoài repo (2026-12-23; trước đó là `sops` + `age`) |
| SC2 | File secret mã hóa trong repo | Không dùng (2026-12-23). Chia sẻ trong team làm sau bằng gói mã hóa theo người nhận |
| SC3 | Bật hook quét prompt mặc định (tool hỗ trợ) | Có |
| SC4 | Thời hạn đổi và mức quá hạn thì từ chối | Đổi sau 90 ngày; quá hạn thêm 30 ngày thì runner từ chối |
| SC5 | Secret lỡ dán có tự lưu vào vault không | Có, khi tool có hook chặn prompt (2026-12-23) |
