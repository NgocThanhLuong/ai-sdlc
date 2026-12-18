# Harness cho nhiều công cụ AI

Harness là bộ agent và skill để một nhóm agent phối hợp làm việc. Bản sao được ghim commit và kèm sẵn trong ai-sdlc, nên cài đặt không cần mạng hay AI.

| Công cụ | Nguồn | Giấy phép | Cài vào | Gọi bằng |
|---|---|---|---|---|
| Claude Code | [revfactory/harness](https://github.com/revfactory/harness) (Harness v2) | Apache-2.0 | `.claude/skills/harness`, `harness-evolve` | `/harness`, `/harness-evolve` |
| OpenAI Codex | [revfactory/codex-harness](https://github.com/revfactory/codex-harness) | Apache-2.0 | `.agents/skills/harness`, `.codex/agents/`, `.codex/config.toml` | `$harness` |
| GitHub Copilot CLI | [drvoss/harness-100-copilot](https://github.com/drvoss/harness-100-copilot) | Apache-2.0 | `.github/skills/`, `.github/agents/`, `.github/references/` | `harness-generator`, hoặc tên nhóm như `code-reviewer` |

Skill của ai-sdlc có ở `.claude/skills/` cho Claude và `.agents/skills/` cho Codex, Copilot.

## Chọn

```bash
python3 <AI_SDLC>/scripts/sdlc.py init <project> --providers claude,codex --harness core
```

| `--harness` | Nội dung |
|---|---|
| `none` | Không cài harness |
| `core` | Bộ tạo harness của từng công cụ đã chọn |
| `all` | Thêm 15 nhóm dựng sẵn cho Copilot (73 agent, 43 skill). Repo gốc đặt tên 100 nhưng hiện mới có 15 |

Đổi sau này bằng `upgrade <project> --providers all --harness all`. Bỏ bớt cũng bằng lệnh này; chỉ file chưa sửa mới bị gỡ.

## Khác với bản gốc

Danh sách đầy đủ và sha256 từng file nằm ở `.ai-sdlc/licenses/PROVENANCE.json`. Hai thay đổi đáng chú ý ở bản Copilot:

- Hai nhóm cùng có `pipeline-reviewer.md` với nội dung khác nhau; chép như hướng dẫn gốc sẽ mất một bản. Bản của `data-pipeline` được đổi tên.
- Đường dẫn `agents/…` trong skill được sửa thành `.github/agents/…`, việc mà hướng dẫn gốc yêu cầu người dùng tự làm.

## Cần biết

- Agent và skill do harness tạo ra vẫn phải theo `AGENTS.md`, gate và quyền của project.
- Script của codex-harness cần Python 3.11 trở lên. `.codex/config.toml` có sẵn được giữ nguyên và lệnh cài in phần nên thêm.
- Copilot CLI cũng đọc `.agents/skills` và `.claude/skills`, nên khi cài nhiều công cụ nó có thể thấy skill `harness` của công cụ khác. Với Copilot hãy dùng `harness-generator`.
- Tài liệu của hai bản revfactory viết bằng tiếng Hàn; chúng yêu cầu AI tạo kết quả theo ngôn ngữ của bạn.
- Đã kiểm: Claude Code thật nhận đủ skill; cấu trúc và mọi đường dẫn của ba bộ. Chưa chạy thử với Codex và Copilot thật.

## Cập nhật bản ghim (người bảo trì)

Tải nguồn ở commit mới, đọc phần thay đổi, sửa commit trong `tools/vendor_harness.py`, rồi chạy công cụ đó và toàn bộ test.
