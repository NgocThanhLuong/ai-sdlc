# Gợi ý theo ngữ cảnh

Không cần nhớ skill và lệnh. AI SDLC nhìn tình trạng project và câu bạn gõ rồi gợi ý; bạn quyết định có làm hay không.

| Lệnh | Tác dụng |
|---|---|
| `python3 scripts/sdlc.py tips` | Nên làm gì tiếp, tối đa 3 gợi ý (`--max 9` để xem nhiều hơn) |
| `tips --all` | Mọi tình huống và skill tương ứng |
| `tips off` / `tips on` | Tắt, bật gợi ý trong Claude Code |
| `tips --json` | Cho chương trình khác đọc |

## Khi nào có gợi ý

| Tình trạng | Gợi ý |
|---|---|
| Code đã sửa, chưa review bản hiện tại | Skill `code-review-ai`, kèm mục nên soi thêm |
| Code đổi sau lần test đạt gần nhất | `gate run` |
| Có commit chưa đẩy lên | Skill `pr-handoff-ai` |
| Đổi thư viện, máy có `aisdlc` | `aisdlc research deps` |
| Code có ngôn ngữ chưa khai | `profiles auto` |
| Chưa khai lệnh build, test hoặc quy tắc nghiệp vụ | Câu để nhờ AI soạn |
| Một lệnh lỗi từ 3 lần, bài học chờ duyệt | Tìm nguyên nhân gốc, `learn` |
| Tự học tắt; có `aisdlc` mà guard tắt | Lệnh bật |

## Ở từng công cụ AI

| Công cụ | Cách hiện |
|---|---|
| Claude Code | Tối đa 2 gợi ý lúc mở phiên, mỗi gợi ý một lần mỗi ngày. Câu bạn gõ khớp một skill thì hiện tên skill đó, một lần mỗi phiên |
| Codex, Copilot, Grok Build | `AGENTS.md` nhắc AI chạy `tips` sau khi sửa code và chuyển lại nhiều nhất một gợi ý |

## Giới hạn

- Trong Claude Code, gợi ý đi cùng hook tự học: tắt tự học (`learn disable`) thì không còn gợi ý tự động, lệnh `tips` vẫn chạy.
- Câu bạn gõ chỉ được so với mẫu ngay trên máy, không lưu và không gửi đi đâu. So bằng từ khóa nên có thể sót hoặc đoán nhầm.
- Gợi ý chỉ hiện cho bạn, không ra lệnh cho AI, và không tự chạy gì.
- Hook dùng trường `systemMessage` của Claude Code. Chưa kiểm cách hiển thị trên từng phiên bản Claude Code; Codex, Copilot và Grok Build chưa chạy thử thật.
