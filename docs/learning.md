# Tự học từ lỗi gặp phải

Cách làm theo vòng ngoài của [Google Harness²](https://github.com/google-research/harness2): chỉ giữ bài học có dấu hiệu, việc cần làm và bằng chứng, rồi đưa vào task sau. ai-sdlc tự cài đặt lại ý tưởng này, không kèm và không gọi Harness². Bản thân Harness² là khung nghiên cứu chạy các bộ benchmark của nó trên OpenCode/Codex với Vertex AI, không phải thư viện cắm vào project.

## Vòng học

1. Lệnh build, test, lint… lỗi: ghi lại ở máy, đã che bí mật.
2. Đúng lệnh đó chạy qua: lần lỗi và lần qua là bằng chứng. Lệnh che exit code (`| tail`, `|| true`) không được tính.
3. Lỗi lặp từ 2 lần hoặc quay lại ở phiên khác: AI được hỏi một lần để viết bài học. Đỏ một lần rồi xanh là bình thường nên không hỏi.
4. Phiên sau tự nạp tối đa 10 bài học. Gặp lỗi giống, bài học liên quan hiện ngay cạnh lỗi.
5. Lỗi vẫn tái diễn 3 lần sau khi có bài học: bài học bị ngừng dùng và AI được hỏi lại.

## Dùng

| Lệnh | Tác dụng |
|---|---|
| `python3 scripts/sdlc.py learn` | Bài học đang dùng, chờ duyệt, chưa hiệu quả |
| `learn enable` / `learn disable` | Bật, tắt và thêm, gỡ hook; bài học vẫn giữ |
| `learn approve <mã>` | Duyệt bài học bị giữ lại; chỉ người, trong terminal |
| `learn retire <mã>` | Thôi dùng |
| `learn add --user "<lời sửa sai>" --cue ... --lesson ...` | Ghi tay |

| Công cụ | Mức tự động |
|---|---|
| Claude Code | Tự động hoàn toàn qua hook trong `.claude/settings.json` |
| Codex, Copilot, công cụ khác | Lỗi được ghi khi chạy qua `sdlc.py run`; AI ghi bài học theo skill `experience-learning-ai` |

## Dữ liệu

- `.ai-sdlc/lessons/`: bài học, commit được để cả nhóm dùng chung. Xem lại trong PR như mọi chỉ dẫn cho AI.
- `.ai-sdlc/learning/`: lỗi thô, chỉ ở máy, git bỏ qua, chỉ chủ sở hữu đọc được.

## Giới hạn

- Bài học là lời khuyên. Chúng không đổi luật, gate hay quyền. Bài học đòi bỏ test, nới quyền, tải code, sửa file chỉ dẫn… phải chờ người duyệt. Bộ lọc này dựa trên từ khóa nên có thể sót hoặc giữ nhầm.
- Bằng chứng cho thấy lệnh đã từ lỗi thành qua, không chứng minh nguyên nhân AI nêu là đúng.
- Đã chạy thử với Claude Code thật: ghi, nạp lại và dùng lại đều hoạt động. Chưa đo được mức cải thiện; ở ví dụ thử, phiên có và không có bài học cho kết quả như nhau.
- Mỗi lần được hỏi tốn thêm một lượt trả lời.
