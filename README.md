# AI SDLC

Nền tảng chuẩn hóa và điều phối phát triển phần mềm với AI. Thành viên AI nhận task, sử dụng context có phiên bản và thực thi process chung của team. Con người quản trị nghiệp vụ, UI/UX, kiến trúc, review và quyết định rủi ro.

## Baseline repository

- 12 quality gates chung và 6 stack profiles: Java/Spring, TypeScript/Node.js, Python/FastAPI, C#/ASP.NET Core, Go và Rust.
- PR templates cho người và review contracts cho AI từ cùng nguồn có phiên bản.
- Workflows cho Developer, Solution Architect và các execution adapters hậu tố `AI`.
- Skills, context projections, debt ledger và validation tooling.

## Kiểm tra baseline

```bash
python3 scripts/sdlc.py check-definitions
python3 scripts/sdlc.py check
python3 -m unittest discover -s tests -v
```

Canonical sources nằm tại `.ai-sdlc/`; generated views được sinh bằng `python3 scripts/sdlc.py generate`. Không sửa generated views riêng.

## CLI `ai-sdlc` cho mọi project

Gói `src/ai_sdlc/` cài AI SDLC vào một repo bất kỳ và chạy được với Claude Code, Cursor, Codex, GitHub Copilot và Kiro. Chỉ dùng thư viện chuẩn Python (3.10 trở lên). Thiết kế: [docs/design/ai-sdlc-portable.md](docs/design/ai-sdlc-portable.md); kế hoạch và kết quả: [docs/implementation-plan.md](docs/implementation-plan.md).

```bash
pipx install git+https://github.com/NgocThanhLuong/ai-sdlc   # hoặc: python -m pip install .
cd <project>
ai-sdlc init                 # hỏi người duyệt, lệnh, tool; sinh AGENTS.md, adapter, CI, CODEOWNERS
ai-sdlc hooks install        # mỗi người clone chạy một lần
ai-sdlc doctor
ai-sdlc setup-github --dry-run   # người admin: xem rồi bật required check ai-sdlc + review CODEOWNERS
```

Hook chặn sớm được sinh cho cả năm tool (Claude Code `.claude/settings.json`, Codex `.codex/hooks.json`, Cursor `.cursor/hooks.json`, Copilot `.github/hooks/ai-sdlc.json`, Kiro `.kiro/hooks/ai-sdlc.json`). Codex chỉ chạy hook khi project được tin cậy và bạn đã duyệt hook trong `/hooks`. Credential dùng sops + age (`ai-sdlc secret set`, bạn tự gõ giá trị); quét secret dùng Betterleaks hoặc Gitleaks nếu có cài, không thì dùng mẫu có sẵn.

Luồng một yêu cầu (người duyệt chạy `approve` trong terminal của mình; CLI từ chối khi chạy trong tool AI):

```bash
ai-sdlc specify "Đổi điểm lấy voucher"      # REQ-001/spec.md
ai-sdlc next REQ-001                         # tạo artifact bước tiếp và in việc cần làm
ai-sdlc approve REQ-001 specify --as <po>    # người: specify, clarify, checklist, plan, test
ai-sdlc lock-tests REQ-001 --check           # agent kiểm tra mọi AC đã có test
ai-sdlc run unit --req REQ-001               # evidence do runner ghi
ai-sdlc diff-scope REQ-001
ai-sdlc converge REQ-001                     # ma trận AC -> test đã khóa -> Pass
ai-sdlc check                                # CI chạy: ai-sdlc ci --base <sha>
```

Lệnh khác: `status`, `sync`, `upgrade`, `uninstall`, `configure`, `secret set|list`, `scan`, `coverage`, `map`, `memory` (gồm `memory import --from <tool>`), `task claim|release`, `claims`, `handoff`, `resume`, `feedback`, `optimize`, `telemetry export`, `skills`, `check-definitions`, `check-docs`, `import-kiro`. Xem `ai-sdlc --help`.

Bảo trì engine: `ai-sdlc dev bundle` sinh lại `src/ai_sdlc/engine_data/` từ `.ai-sdlc/`; test kiểm tra bản đóng gói khớp từng byte.

## Tài liệu

- [Yêu cầu nền tảng](docs/requirements-baseline.md)
- [Kiến trúc và vận hành](docs/operations.md)
- [PR Java và Spring](generated/pr/java-spring.md)
- [AI review contract Java và Spring](generated/ai/java-spring-AI.json)

Baseline được cấu hình và phê duyệt theo từng dự án. Kiểm tra cấu trúc evidence không xác thực kết quả kiểm thử; CI và review độc lập phải kiểm chứng đúng commit.
