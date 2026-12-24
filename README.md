# AI SDLC

Nền tảng chuẩn hóa và điều phối phát triển phần mềm với AI. Thành viên AI nhận task, sử dụng context có phiên bản và thực thi process chung của team. Con người quản trị nghiệp vụ, UI/UX, kiến trúc, review và quyết định rủi ro.

## Baseline repository

- 12 quality gates chung và 8 stack profiles: Java/Spring, TypeScript/Node.js, Python/FastAPI, C#/ASP.NET Core, Go, Rust, C/C++ và Swift; tự nhận diện từ code.
- Danh mục lỗi review code chi tiết theo category, tự chọn category theo diff của mỗi lần update.
- Bước chọn công cụ tiết kiệm token khi init.
- Harness nhiều agent cho Claude Code, Codex và Copilot CLI.
- Tự rút kinh nghiệm từ lỗi lặp lại và dùng lại ở phiên sau.
- PR templates cho người và review contracts cho AI từ cùng nguồn có phiên bản.
- Workflows cho Developer, Solution Architect và các execution adapters hậu tố `AI`.
- Skills, context projections, debt ledger và validation tooling.

## Cài vào project

| Máy | Lệnh |
|---|---|
| macOS, Linux | `./install.sh <project> all` |
| Windows | `.\install.ps1 <project> all`, hoặc `python scripts\sdlc.py install <project> all` |

Project chưa có thì cài mới, đã có thì nâng cấp và bổ sung phần thiếu. Bỏ `all` để được hỏi từng phần. Trên macOS và Linux có Rust, lệnh build luôn công cụ `aisdlc`.

| Việc | Lệnh |
|---|---|
| Hỏi nên làm gì tiếp | `python3 scripts/sdlc.py tips` |
| Kiểm tra đủ hay thiếu | `python3 scripts/sdlc.py status <project>` |
| Lên bản mới và bổ sung cho đủ | Chạy lại lệnh cài ở trên |
| Gỡ, giữ dữ liệu của project | `python3 scripts/sdlc.py uninstall <project>` |

Chi tiết: [Cài đặt, nâng cấp và quản lý phiên bản](docs/install.md).

## Kiểm tra baseline

```bash
python3 scripts/sdlc.py check-definitions
python3 scripts/sdlc.py check
python3 -m unittest discover -s tests -v
```

Canonical sources nằm tại `.ai-sdlc/`; generated views được sinh bằng `python3 scripts/sdlc.py generate`. Không sửa generated views riêng.

## Tài liệu

- [Bàn giao: đang ở đâu, chạy gì trước, việc còn dở](HANDOFF.md)
- [Cài đặt, nâng cấp và quản lý phiên bản](docs/install.md)
- [Harness cho Claude, Codex, Copilot](docs/harness.md)
- [Gợi ý theo ngữ cảnh: khi nào dùng gì](docs/tips.md)
- [Tự học từ lỗi](docs/learning.md)
- [Bảo mật và giới hạn](docs/security.md)
- [Lịch sử thay đổi](CHANGELOG.md)
- [Lộ trình hoàn thiện](docs/roadmap.md)
- [Yêu cầu nền tảng](docs/requirements-baseline.md)
- [Kiến trúc và vận hành](docs/operations.md)
- [Review code sau mỗi lần update](docs/code-review.md)
- [Chọn công cụ tiết kiệm token](docs/token-options.md)
- [Prompt init cho project khác](templates/init-prompt.md)
- [PR Java và Spring](generated/pr/java-spring.md)
- [AI review contract Java và Spring](generated/ai/java-spring-AI.json)

Baseline được cấu hình và phê duyệt theo từng dự án. Kiểm tra cấu trúc evidence không xác thực kết quả kiểm thử; CI và review độc lập phải kiểm chứng đúng commit.
