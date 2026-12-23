# THIẾT KẾ NHÁP — Cài đặt AI SDLC vào một project

Phiên bản 0.2 · Ngày 06/12/2026 · Trạng thái **Draft — chưa được duyệt**

Owner: chưa gán. Tài liệu con của [ai-sdlc-portable.md](ai-sdlc-portable.md), chi tiết hóa mục 10 (trải nghiệm sử dụng) và giai đoạn 1–2 của lộ trình.

> Tài liệu này kế thừa các quyết định đã chốt Q1–Q9 và PORT-01..10 của tài liệu cha. Quyết định riêng của phần cài đặt (I1–I6, đã chốt) nằm ở mục 14.

## 1. Mục tiêu

1. Một lệnh `ai-sdlc init` đưa một project bất kỳ (mới hoặc đã có code) vào quy trình AI SDLC.
2. Không đoán bừa: những gì không phát hiện chắc chắn được thì để trống và hỏi người, không điền giá trị giả.
3. Không phá file sẵn có của project: chỉ thêm khối được quản lý, không ghi đè nội dung của người dùng.
4. Chạy lại an toàn: `init` chạy nhiều lần cho cùng kết quả, chỉ bổ sung phần còn thiếu.
5. Gỡ được: `uninstall` trả project về trạng thái cũ nhưng giữ lịch sử spec, bản duyệt, evidence.
6. **Biết chắc đã cài thành công:** cuối `init` có báo cáo trạng thái của **từng** thành phần; phần bắt buộc phải Pass, phần tùy chọn Pass hoặc Skipped kèm lý do (mục 5.7).

## 2. Điều kiện cần

| Thành phần | Yêu cầu |
|---|---|
| Python | Bản ổn định mới nhất (Q7). `uvx` có thể tự tải Python nên máy không cần cài sẵn đúng bản |
| CLI | `pipx install ai-sdlc` (PyPI) hoặc `pipx install git+https://github.com/<org>/ai-sdlc@<tag>` (Q9) |
| Git | Project phải là git repository |
| Nền tảng git | GitHub cho lớp chặn CI ở bản đầu (mục 14, I3) |
| Quyền admin repo | Chỉ cần cho bước bật branch protection (mục 9), do người làm |

CLI chỉ dùng thư viện chuẩn Python, không gọi model AI và không gửi code ra ngoài (yêu cầu 15.1 của tài liệu yêu cầu).

**Phụ thuộc tùy chọn.** Thiếu thì `init` không fail: thành phần liên quan được đánh dấu **Skipped** hoặc chạy bản dự phòng, và báo cáo cài đặt ghi rõ cách bổ sung. `init` không tự cài công cụ nào (O3).

| Công cụ | Cần cho | Thiếu thì |
|---|---|---|
| `sops` + `age` | Lưu credential mã hóa trong repo (SC1) | `secret set` báo cần cài; chưa có credential nào thì không ảnh hưởng gì khác |
| Betterleaks hoặc Gitleaks | Quét secret (CV3) | Dùng mẫu cơ bản của ai-sdlc, cảnh báo độ phủ thấp hơn |
| Công cụ coverage của stack (JaCoCo, coverage.py, c8/nyc…) | Kiểm tra coverage | Kiểm tra coverage là `NotRun`; không bao giờ Pass |
| `gh` (GitHub CLI) | Đọc branch protection, đọc PR đang mở để biết ai giữ task | Bỏ qua kiểm tra đó, cảnh báo |
| `pipx` hoặc `uv` | Cài projectmem (CQ7) | projectmem Skipped; `.ai-sdlc/memory/` vẫn hoạt động |
| codebase-memory-mcp | Code graph (CQ3) | Chỉ dùng repo map |
| Docker hoặc dịch vụ tự host | OpenTelemetry Collector và Langfuse (OQ2) | Telemetry giữ tắt |
| Tool AI thứ hai | Review chéo tool (A7, SA4) | Review cùng tool, context riêng (L2) |

## 3. Ba cách một project được cài

| Cách | Khi nào | Kết quả |
|---|---|---|
| **Greenfield** | Project mới, gần như chưa có code | Khung `.ai-sdlc/`, adapter, CI; không có bước khảo sát |
| **Brownfield** | Project đã có code | Như trên, thêm khảo sát chi tiết stack, lệnh, test, kiến trúc, nợ kỹ thuật (Q8) |
| **Nháp tự động** (PORT-10) | Hook hoặc bất kỳ lệnh CLI nào, kể cả lệnh đọc như `status` (I6), chạy trong project chưa có `.ai-sdlc/project.json` | Sinh `project.json` nháp `unconfigured`, báo người dùng, tiếp tục không chặn |

Cách thứ ba chỉ tạo đúng một file cấu hình nháp. Muốn có đủ adapter, CI và khảo sát thì vẫn phải chạy `init`.

## 4. Vòng đời trạng thái của một project

| Trạng thái | Nghĩa | Hành vi kiểm tra |
|---|---|---|
| (không có) | Chưa có `.ai-sdlc/project.json` | Hook/CLI sinh nháp theo PORT-10 |
| `unconfigured` | Có cấu hình nháp, chưa được người duyệt | Mọi kiểm tra **chỉ cảnh báo**, không chặn |
| `configured` | Cấu hình đã được người duyệt (mục 8) | Áp dụng đầy đủ: hook theo mục 6 của tài liệu cha, CI chặn |
| `upgrading` | Đang nâng phiên bản engine trên một nhánh | Như `configured`; CI dùng phiên bản đã ghim cho tới khi PR nâng cấp được merge |

Chỉ người mới chuyển được `unconfigured` → `configured`, và việc chuyển này phải qua cơ chế duyệt Q4.

## 5. Luồng `ai-sdlc init`

```mermaid
flowchart TD
    A["Bước 0 - Kiểm tra trước"] --> B["Bước 1 - Nhận diện"]
    B --> C{"Có code sẵn?"}
    C -- Có --> D["Bước 2 - Khảo sát brownfield"]
    C -- Không --> E["Bước 3 - Hỏi người"]
    D --> E
    E --> F["Bước 4 - Sinh file"]
    F --> O["Bước 5 - Tối ưu, memory, quan sát (mục 5.6)"]
    O --> G["Bước 6 - doctor và báo cáo cài đặt (mục 5.5, 5.7)"]
    G -- "Có lỗi bắt buộc" --> X["Dừng: sửa rồi chạy lại init (mục 5.8)"]
    G -- "Không lỗi bắt buộc" --> H["Người duyệt cấu hình qua PR (mục 8)"]
    H --> I["configured"]
```

`doctor` chạy **sau** bước tối ưu để kiểm tra cả những gì bước đó tạo ra (map, memory, cấu hình MCP, projectmem, telemetry).

### 5.0 Kiểm tra trước

- Thư mục là git repository; nếu không thì dừng và báo.
- Working tree phải sạch; nếu không thì dừng, trừ khi người dùng truyền `--allow-dirty`. Lý do: thay đổi của `init` phải tách khỏi thay đổi đang dở.
- Tạo nhánh `ai-sdlc/init` từ nhánh hiện tại; không bao giờ ghi thẳng lên nhánh mặc định.
- Nếu đã có `.ai-sdlc/project.json`: chuyển sang chế độ sửa chữa (mục 11), không khởi tạo lại.
- Nếu phiên bản schema của instance mới hơn CLI đang chạy: dừng và yêu cầu nâng CLI.
- Nếu còn nhật ký của lần `init` trước bị dừng giữa chừng (`.ai-sdlc/.init-journal.json`): hỏi tiếp tục hay bắt đầu lại (mục 5.8).
- `--dry-run`: chỉ in kế hoạch (file sẽ tạo, sửa; câu hỏi sẽ hỏi; công cụ phát hiện được), không ghi gì.

### 5.1 Nhận diện (CLI, tất định)

**Stack → profile.** Có thể ra nhiều profile (monorepo); validator hiện tại đã hỗ trợ gộp nhiều profile.

| Dấu hiệu | Profile |
|---|---|
| `pom.xml` hoặc `build.gradle(.kts)` có phụ thuộc Spring Boot | `java-spring` |
| `package.json` + `tsconfig.json` | `typescript-node` |
| `pyproject.toml` / `requirements*.txt` có `fastapi` | `python-fastapi` |
| `*.csproj` dùng `Microsoft.NET.Sdk.Web` hoặc ASP.NET Core | `csharp-aspnet` |
| `go.mod` | `go` |
| `Cargo.toml` | `rust` |
| Không khớp profile nào | Không gán profile; chỉ áp 12 gate chung; ghi cảnh báo, không ép vào profile sai |

**Lệnh build/test.** Chỉ là gợi ý; người phải xác nhận vì đây là lệnh dùng để tạo evidence.

| Hệ build | Build | Unit test |
|---|---|---|
| Maven | `mvn -B verify` | `mvn -B test` |
| Gradle | `./gradlew build` | `./gradlew test` |
| npm / pnpm / yarn (theo lockfile) | script `build` | script `test` |
| Python (uv / poetry / pip) | chỉ khi project là package | `pytest` nếu có trong phụ thuộc hoặc cấu hình |
| .NET | `dotnet build` | `dotnet test` |
| Go | `go build ./...` | `go test ./...` |
| Rust | `cargo build` | `cargo test` |
| `Makefile` / `justfile` | Target `build`, `test` nếu có thì ưu tiên | |

Lệnh integration và security thường không phát hiện chắc chắn được → để `null` và hỏi.

**Đường dẫn.** Thư mục mã nguồn, thư mục test và mẫu tên file test (dùng cho khóa test), thư mục migration, file sinh ra, file bí mật (`.env*`). Đường dẫn migration và file bí mật được đưa vào danh sách bảo vệ.

**Công cụ AI đang dùng.** Có `CLAUDE.md` hoặc `.claude/` → Claude Code; `.cursor/` → Cursor; `.codex/` → Codex; `.github/copilot-instructions.md` hoặc `.github/prompts/` → Copilot; `.kiro/` → Kiro; `AGENTS.md` → dùng chung. Danh sách này làm giá trị mặc định cho `--tools`; người dùng có thể thêm bớt.

**Hạ tầng sẵn có.** CI đang dùng (`.github/workflows/`), `CODEOWNERS`, công cụ git hook (`pre-commit`, `husky`, `lefthook`), spec của Kiro trong `.kiro/specs/`.

**Công cụ kiểm tra sẵn có.** Plugin hoặc cấu hình coverage (JaCoCo trong `pom.xml`/`build.gradle`, `[tool.coverage]`, `c8`/`nyc` trong `package.json`, `go test -cover`), scanner secret (`.gitleaks.toml`, `.secrets.baseline`, `.betterleaks*`), formatter. Kết quả dùng làm gợi ý cho `commands`, `coverage`, `secret_scan`.

### 5.2 Khảo sát brownfield (Q8: càng chi tiết càng tốt)

Phần tất định do CLI làm; phần cần hiểu ngữ nghĩa do sub-agent `surveyor-ai` chạy trong tool người dùng đang dùng, vì CLI không gọi model.

| Hạng mục | CLI làm (tất định) | Sub-agent `surveyor-ai` làm |
|---|---|---|
| Stack và lệnh | Kết quả mục 5.1 | Đối chiếu với README, CI hiện có; chỉ ra lệnh còn thiếu |
| Test | Đếm file test, framework, test bị skip | Đánh giá vùng code chưa có test, chất lượng test |
| Kiến trúc | Cây thư mục, entry point, file cấu hình, phụ thuộc giữa module theo import | Module, boundary, luồng dữ liệu chính, kho dữ liệu, tích hợp ngoài; vẽ sơ đồ |
| Nợ kỹ thuật | `TODO`/`FIXME`, phụ thuộc quá cũ (nếu đọc được lockfile), file quá lớn, vùng thay đổi nhiều theo git log | Gom nhóm, loại trùng, phân biệt trade-off đã chấp nhận với nợ thật |
| Spec sẵn có | Phát hiện `.kiro/specs/` | Đề xuất `import-kiro` (Q2, phương án A) |

**Chạy test nền (tùy chọn).** `init` có thể chạy lệnh unit test một lần để ghi trạng thái ban đầu (bao nhiêu test, bao nhiêu đang fail) làm evidence `baseline`. Việc này chạy code của project nên chỉ làm khi người dùng đồng ý (mục 14, I2). Mục đích: sau này phân biệt được lỗi có sẵn với lỗi do AI gây ra.

**Kết quả khảo sát** là bản nháp, chờ người xác nhận:

```
.ai-sdlc/survey/
  stack.md           profile, phiên bản runtime, lệnh, mức độ chắc chắn của từng phát hiện
  tests.md           kiểm kê test, vùng chưa phủ, kết quả test nền nếu có
  architecture.md    module, boundary, phụ thuộc, luồng dữ liệu, sơ đồ
  debt-candidates.md danh sách nợ kỹ thuật đề xuất
```

Các mục nợ được người xác nhận mới được ghi vào `debt.json` ở trạng thái `Detected`.

### 5.3 Hỏi người

| Câu hỏi | Ghi vào | Ghi chú |
|---|---|---|
| Người duyệt từng cổng: PO, QA, Tech lead (và Release) | `approvers` | Tài khoản GitHub của người cụ thể (Q3) |
| Quyền của AI: push, tạo PR, merge, deploy | `permissions` | Mặc định tất cả `false` |
| Cách duyệt được chấp nhận | `approval.methods` | Mặc định cả `pr_review` và `signed_commit`; một trong hai là đủ (Q4) |
| Xác nhận lệnh build/test/integration/security | `commands` | Không xác nhận thì để `null` |
| Xác nhận đường dẫn mã nguồn, test, bảo vệ | `paths` | |
| Số vòng Converge tối đa | `policy.max_retry` | Mặc định 2 (Q6) |
| Tool cần adapter | `tools` | Mặc định theo mục 5.1 |
| Có chạy test nền không | — | Mục 5.2 |
| Người được giải mã credential: khóa công khai `age` của từng người | `.sops.yaml` | Mỗi người tự chạy `age-keygen`; khóa riêng ở máy họ, **không** đưa vào repo hay hội thoại. Có thể để sau; xem [ai-sdlc-secrets.md](ai-sdlc-secrets.md) |
| Xác nhận báo cáo coverage và scanner secret | `coverage`, `secret_scan` | Theo công cụ phát hiện được (mục 5.1) |

Câu hỏi của bước tối ưu (công cụ ngoài, skill ngoài, telemetry, commit map, projectmem, code graph) hỏi ở mục 5.6.

**Chế độ không tương tác** (`--non-interactive`, hoặc khi agent AI tự chạy `init`): mọi câu hỏi về người duyệt và quyền **giữ trống**, lệnh chỉ lấy giá trị phát hiện được, trạng thái giữ `unconfigured`. Agent không được tự điền người duyệt hay tự cấp quyền.

### 5.4 Sinh file

Có ba loại quyền sở hữu file:

| Loại | Ý nghĩa | Chạy lại `init` / `sync` |
|---|---|---|
| **Managed** | Toàn bộ file do ai-sdlc sinh, có dòng đầu "Generated by ai-sdlc vX — không sửa tay, chạy `ai-sdlc sync`" | Ghi đè; `check` phát hiện nếu bị sửa tay (PORT-09) |
| **Managed block** | Chỉ một khối giữa `<!-- ai-sdlc:begin -->` và `<!-- ai-sdlc:end -->` (hoặc ký hiệu comment tương ứng) trong file của người dùng | Chỉ thay khối; nội dung ngoài khối giữ nguyên |
| **Project-owned** | Tạo một lần, sau đó project sở hữu | Không bao giờ ghi đè |

| File | Loại | Khi nào sinh |
|---|---|---|
| `.ai-sdlc/project.json` | Project-owned | Luôn |
| `.ai-sdlc/debt.json` | Project-owned | Luôn (brownfield: kèm mục đã xác nhận) |
| `.ai-sdlc/specs/`, `approvals/`, `locks/`, `evidence/`, `runs/`, `feedback/` | Thư mục rỗng + `.gitkeep` | Luôn |
| `.gitignore` | Managed block | Luôn: `.ai-sdlc/map/` (khi không commit map), file khóa task cục bộ trong `runs/`, log thô của projectmem, `.ai-sdlc/.init-journal.json`, file giải mã tạm |
| `.gitattributes` | Managed block | Luôn: `eol=lf` cho file managed và file sinh ra, để hash trong `manifest.json` giống nhau trên Windows, macOS, Linux |
| `.sops.yaml` | Project-owned | Khi có ít nhất một khóa công khai `age`; `.ai-sdlc/secrets.enc.yaml` chỉ tạo ở lần `secret set` đầu tiên |
| `.ai-sdlc/secrets.json` (chỉ tham chiếu, không chứa giá trị) | Project-owned | Luôn; xem [ai-sdlc-secrets.md](ai-sdlc-secrets.md) |
| Template tài liệu, skill `doc-writing-ai`, skill thiết kế, `coverage-check-ai`, `secret-scan-ai` | Managed | Luôn; xem [ai-sdlc-skill-rules.md](ai-sdlc-skill-rules.md) |
| Skill ngoài đã chọn (SR3) | Không sinh khi `init` | Chỉ liệt kê là **đề xuất** trong báo cáo; vào repo bằng PR riêng sau khi người đọc hết nội dung và ghim SHA + sha256 (mục 8.5 của tài liệu trên) |
| `.ai-sdlc/survey/*.md` | Project-owned | Brownfield |
| `.ai-sdlc/generated/` | Managed | Luôn |
| `.ai-sdlc/hooks/pre-commit` | Managed | Luôn |
| `.ai-sdlc/manifest.json` | Managed | Luôn: hash của mọi file managed để phát hiện sửa tay |
| `.cursorignore`, luật `deny` trong `.claude/settings.json`, file loại trừ của tool khác | Managed block | Bước tối ưu (mục 5.6), theo `tools` |
| `.ai-sdlc/reports/optimize.md` | Managed | Bước tối ưu: báo cáo trước/sau |
| `.ai-sdlc/map/` | Trên máy (gitignore); Managed khi `scale.commit_map: true` | Luôn; xem [ai-sdlc-codebase-cowork.md](ai-sdlc-codebase-cowork.md) |
| `.projectmem/` (file tóm tắt; log thô gitignore) | Do projectmem quản lý | Khi người dùng đồng ý cài projectmem (mục 4.6 của tài liệu trên) |
| `.ai-sdlc/memory/INDEX.md`, template `handoff.md` | Project-owned | Luôn |
| Cấu hình coverage và scanner secret (`coverage`, `secret_scan`) | Project-owned | Luôn; phát hiện công cụ sẵn có, hỏi xác nhận; xem [ai-sdlc-skill-rules.md](ai-sdlc-skill-rules.md) mục 9 |
| `AGENTS.md` | Managed block | Luôn |
| `.github/workflows/ai-sdlc.yml` | Managed | Khi dùng GitHub: `check`, test, coverage, quét secret trên diff của PR |
| `.github/workflows/ai-sdlc-scheduled.yml` | Managed | Khi dùng GitHub: quét secret toàn bộ lịch sử hằng tuần (CV4), xác minh memory và map, nhắc owner triage feedback hằng tuần (FQ2). Chỉ báo, không sửa |
| `.github/CODEOWNERS` | Managed block | Khi dùng GitHub |
| `.claude/skills/…`, khối hooks trong `.claude/settings.json` (gồm hook quét prompt SC3 và hook kết thúc phiên sinh handoff CQ6) | Managed / managed block (gộp JSON) | Tool `claude` |
| Cấu hình MCP **phạm vi project** cho server được chọn (codebase-memory-mcp, projectmem): `.mcp.json` với `mcpServers` (Claude Code và Copilot dùng chung), `.cursor/mcp.json`, `.kiro/settings/mcp.json`, khối `[mcp_servers.*]` trong `.codex/config.toml` | Managed block (gộp JSON) | Khi người dùng chọn công cụ có MCP. **Không bao giờ** ghi file cấu hình ở thư mục người dùng (C7) |
| Skills dùng chung `.agents/skills/<tên>/SKILL.md` (gồm `sdd-steps-ai` cho từng bước SDD) | Managed | Tool `codex`, hoặc `cursor`/`copilot` khi không có `claude` (Cursor và Copilot đọc cả `.claude/skills/`) |
| `.cursor/rules/ai-sdlc.mdc`, `.cursor/agents/*-ai.md`, hooks trong `.cursor/hooks.json` | Managed / gộp JSON (chỉ mục có `ai-sdlc hook`) | Tool `cursor` |
| `.codex/hooks.json` (PreToolUse, UserPromptSubmit, Stop) | Gộp JSON (chỉ mục có `ai-sdlc hook`) | Tool `codex`; Codex chỉ chạy khi project được tin cậy và người dùng duyệt hook trong `/hooks` |
| `.github/copilot-instructions.md` | Managed block | Tool `copilot` |
| `.github/hooks/ai-sdlc.json` (preToolUse, userPromptSubmitted, sessionEnd) | Managed | Tool `copilot` |
| `.github/workflows/copilot-setup-steps.yml` | Managed | Tool `copilot`: job `copilot-setup-steps` cài CLI cho cloud agent; file phải nằm ở nhánh mặc định |
| `.kiro/steering/ai-sdlc.md`, `.kiro/hooks/ai-sdlc.json` (PreToolUse, PromptSubmit, Stop) | Managed | Tool `kiro` |
| Định nghĩa sub-agent: `.claude/agents/*-ai.md`, `.cursor/agents/*-ai.md`, `.github/agents/*-ai.agent.md`, `.kiro/agents/*-ai.json`, vai dạng skill cho Codex | Managed | Theo `tools`; chi tiết ở [ai-sdlc-subagents.md](ai-sdlc-subagents.md) mục 5 |

Khi nâng cấp, `sync` xóa file mà bản cũ sinh ra nhưng bản mới không còn sinh (ví dụ `.cursor/commands/`, `.github/prompts/`). File đã bị người sửa tay thì giữ lại và báo để người tự xóa.

Với file JSON (như `.claude/settings.json`), "managed block" nghĩa là gộp một khóa riêng của ai-sdlc, giữ nguyên các khóa khác. Nếu file không parse được thì dừng và báo, không ghi đè.

**Ghi file an toàn:** mỗi file ghi ra file tạm rồi đổi tên, nên không bao giờ còn file ghi dở. Đọc và ghi luôn dùng UTF-8 và LF, kể cả trên Windows.

### 5.5 Kiểm tra cài đặt (`ai-sdlc doctor`)

`init` kết thúc bằng `doctor` (sau bước tối ưu ở mục 5.6); người dùng chạy lại bất cứ lúc nào.

| Kiểm tra | Mức |
|---|---|
| `project.json` đúng schema, không có giá trị giả | Lỗi |
| Phiên bản CLI khớp `ai_sdlc_version` đã ghim | Cảnh báo nếu lệch |
| File managed khớp `manifest.json` | Lỗi nếu bị sửa tay |
| Git hook đã cài trên máy này | Cảnh báo |
| CI workflow tồn tại và ghim đúng phiên bản | Lỗi |
| CODEOWNERS phủ `approvals/`, `locks/`, `project.json` | Lỗi |
| Người duyệt đã khai đủ cho 5 cổng | Cảnh báo khi `unconfigured`, lỗi khi `configured` |
| Branch protection: required check + yêu cầu review CODEOWNERS (đọc qua API nếu có quyền đọc) | Cảnh báo nếu không đọc được hoặc chưa bật |
| Chỉ dẫn luôn nạp vượt ngân sách token; thư mục lớn chưa bị loại khỏi context | Cảnh báo |
| Mỗi tool trong `tools` có đủ adapter và định nghĩa sub-agent | Lỗi |
| `.gitignore` và `.gitattributes` có khối của ai-sdlc | Lỗi |
| Lệnh trong `commands` tồn tại trên máy (chỉ kiểm tra có chương trình, **không chạy**) | Cảnh báo |
| Có `secrets.json` tham chiếu backend `sops` nhưng thiếu `sops`/`age` hoặc `.sops.yaml` | Lỗi khi đã có credential, cảnh báo khi chưa |
| Scanner secret khai trong `secret_scan` có trên máy | Cảnh báo; dùng mẫu dự phòng |
| `coverage.report` đã khai nhưng chưa xác định công cụ tạo báo cáo | Cảnh báo |
| Repo map có và mới so với file build, CODEOWNERS | Map trên máy: tự sinh lại; map đã commit: lỗi |
| `.ai-sdlc/memory/INDEX.md` có, nằm trong ngân sách | Lỗi nếu thiếu, cảnh báo nếu vượt |
| Công cụ ngoài được bật: có trên máy, đúng phiên bản ghim, telemetry của chính nó đã tắt | Lỗi |
| Server MCP được bật chỉ khai ở phạm vi project | Lỗi nếu ai-sdlc phát hiện khai ở phạm vi người dùng do chính nó ghi |
| projectmem bật: phiên bản ghim, khối cầu nối nằm ngoài khối managed của AGENTS.md, hook chạy chung với hook ai-sdlc | Lỗi |
| Telemetry bật và `capture_prompt_content: true` nhưng collector không có bước che credential (OPT-11) | Lỗi |
| Review chéo tool bật nhưng chỉ có một tool | Cảnh báo; dùng cùng tool, L2 |
| Skill ngoài khai trong `external_skills`: có SHA ghim và sha256 khớp | Lỗi |

### 5.6 Tối ưu và quan sát (`ai-sdlc optimize`)

Bước 5 của `init`, ngay trước `doctor`; chạy lại được bất cứ lúc nào. Chi tiết ở [ai-sdlc-optimize.md](ai-sdlc-optimize.md).

1. Đo token của chỉ dẫn luôn nạp, số MCP server, thư mục lớn chưa bị loại.
2. Áp tối ưu có sẵn: file loại khỏi context cho từng tool, ngân sách chỉ dẫn, chỉ dẫn theo component, runner tóm tắt output, formatter tự chạy.
3. Phát hiện công cụ ngoài đã có trên máy (ast-grep, ccusage, repomix…), hỏi có dùng không; không tự cài.
4. Hướng dẫn bật quan sát (OpenTelemetry → collector cục bộ → backend tự host); không tự bật telemetry cấp người dùng.
5. Sinh repo map (luôn); repo lớn thì đề xuất codebase-memory-mcp; tạo thư mục memory, template bàn giao, đề xuất projectmem ([ai-sdlc-codebase-cowork.md](ai-sdlc-codebase-cowork.md) mục 6).
6. Liệt kê 4 skill ngoài đã chọn (SR3) là đề xuất, kèm hướng dẫn đưa vào bằng PR.
7. Ghi `.ai-sdlc/reports/optimize.md` với số liệu trước/sau.

Mỗi việc ở bước này là **tùy chọn**: lỗi hoặc thiếu công cụ thì việc đó Skipped, ghi lý do, và `init` chạy tiếp.

### 5.7 Báo cáo cài đặt: thế nào là thành công

`init` kết thúc bằng `doctor` và ghi `.ai-sdlc/reports/install.md` (Managed), đồng thời in tóm tắt ra màn hình. Mỗi thành phần có một trạng thái:

| Trạng thái | Nghĩa |
|---|---|
| **Pass** | Đã cài và `doctor` kiểm tra đạt |
| **Skipped** | Tùy chọn, không cài; ghi lý do (người dùng từ chối, thiếu công cụ) và lệnh để bổ sung sau |
| **Pending human** | Cần người làm: khai người duyệt, bật branch protection, khóa `age`, bật telemetry cấp người dùng, duyệt PR cài đặt |
| **Failed** | Lỗi; ghi nguyên nhân và cách sửa |

| Nhóm | Thành phần | Bắt buộc |
|---|---|---|
| Lõi | `project.json` đúng schema, thư mục `.ai-sdlc/`, `manifest.json`, `.gitignore`, `.gitattributes` | Có |
| Chỉ dẫn và adapter | Khối AGENTS.md, adapter và định nghĩa sub-agent cho mỗi tool trong `tools`, skill có sẵn | Có |
| Chặn | CI workflow, workflow theo lịch, CODEOWNERS, git hook trên máy này | Có (git hook: cảnh báo) |
| Khảo sát | `survey/*.md` (brownfield) | Có với brownfield |
| Kiểm tra chất lượng | Cấu hình coverage, scanner secret | Cấu hình: có; công cụ: tùy chọn |
| Credential | `secrets.json`, `.sops.yaml` | `secrets.json`: có; `.sops.yaml`: Pending human |
| Codebase và memory | Repo map, `memory/INDEX.md`, template handoff | Có |
| Công cụ ngoài | codebase-memory-mcp, projectmem, ast-grep, ccusage, repomix, rtk-oss, Serena | Tùy chọn |
| Quan sát | Collector, Langfuse, biến môi trường của tool | Tùy chọn |
| Quyền và duyệt | Người duyệt, branch protection, PR cài đặt | Pending human |

**Cài đặt thành công** khi: không thành phần nào Failed, mọi thành phần bắt buộc là Pass (hoặc Pending human với việc chỉ người làm được), và `ai-sdlc check` PASS. Khi đó trạng thái vẫn là `unconfigured` cho tới khi PR cài đặt được duyệt (mục 8).

**Exit code:** `0` thành công; `1` có Failed; `2` dừng ở bước kiểm tra trước (mục 5.0). CI và agent dựa vào exit code, không dựa vào việc đọc chữ.

### 5.8 Dừng giữa chừng và chạy lại

- Mỗi bước ghi kết quả vào `.ai-sdlc/.init-journal.json` (gitignore). Chạy lại `init` thì bỏ qua bước đã Pass và tiếp tục từ bước dừng.
- Mọi bước đều idempotent: chạy hai lần cho cùng kết quả.
- Lỗi ở bước bắt buộc: dừng, giữ nguyên các file đã ghi trên nhánh `ai-sdlc/init`, in danh sách file đã tạo/sửa. `init` không tự xóa hay `git reset`; muốn bỏ hết thì người dùng tự bỏ nhánh.
- Lỗi ở bước tùy chọn: ghi Skipped, chạy tiếp.
- Người dùng ngắt (Ctrl+C): file đang ghi không bị hỏng (ghi file tạm rồi đổi tên); nhật ký giữ bước cuối đã xong.

## 6. Mẫu `project.json` (schema 2.0, đề xuất)

```json
{
  "schema_version": "2.0",
  "ai_sdlc_version": "0.2.0",
  "status": "unconfigured",
  "profiles": ["java-spring"],
  "components": [],
  "commands": {
    "build": "mvn -B verify",
    "unit": "mvn -B test",
    "integration": null,
    "security": null,
    "format": "mvn -B spotless:apply"
  },
  "paths": {
    "source": ["src/main/"],
    "tests": ["src/test/"],
    "test_patterns": ["**/*Test.java", "**/*IT.java"],
    "protected": ["src/main/resources/db/migration/", ".env*"],
    "generated": [".ai-sdlc/generated/"]
  },
  "approvers": {
    "specify": [],
    "clarify": [],
    "checklist": [],
    "plan": [],
    "plan_uiux": [],
    "test": [],
    "release": []
  },
  "approval": { "methods": ["pr_review", "signed_commit"] },
  "permissions": {
    "push": false,
    "create_pr": false,
    "merge": false,
    "deploy_prod": false
  },
  "policy": {
    "max_retry": 2,
    "required_human_approval": true,
    "auto_close_debt": false
  },
  "tools": ["claude", "cursor", "codex", "copilot", "kiro"],
  "ci": { "provider": "github" }
}
```

- `components` dùng cho monorepo và được hỗ trợ đầy đủ ngay từ bản đầu (I4): mỗi phần tử có `path`, `profiles`, `commands`, `paths` riêng; ví dụ `{"path": "services/order", "profiles": ["java-spring"], "commands": {"build": "mvn -B verify", "unit": "mvn -B test"}}`. Khi có `components`, khối `profiles`/`commands` ở cấp gốc chỉ áp cho phần nằm ngoài mọi component. Evidence, `diff-scope` và khóa test tính theo từng component mà thay đổi chạm vào.
- Khối `agents` (mức cách ly, ngân sách, song song, tính năng nâng cao của sub-agent) được `init` thêm với giá trị mặc định chỉ bật mức chuẩn; xem [ai-sdlc-subagents.md](ai-sdlc-subagents.md) mục 8.
- Khối `skill_rules`, `external_skills` (rỗng) và `docs` (ngôn ngữ, glossary) được `init` thêm với giá trị mặc định; xem [ai-sdlc-skill-rules.md](ai-sdlc-skill-rules.md) mục 2.
- Khối `coverage` và `secret_scan` được thêm theo công cụ phát hiện được; xem [ai-sdlc-skill-rules.md](ai-sdlc-skill-rules.md) mục 9.3.
- Khối `scale`, `memory`, `cowork` được thêm với giá trị đã chốt (map luôn bật, `commit_map: false`, `external: "projectmem"`, giữ task agent 1 giờ, người 1 ngày); xem [ai-sdlc-codebase-cowork.md](ai-sdlc-codebase-cowork.md) mục 7.
- Khối `optimize` và `telemetry` được bước tối ưu thêm. Telemetry tắt mặc định; khi bật thì ghi cả nội dung prompt đã che credential (OQ3); xem [ai-sdlc-optimize.md](ai-sdlc-optimize.md) mục 9. `commands.format` là lệnh formatter, phát hiện và xác nhận như lệnh build/test.
- Ví dụ trên là đầu ra nháp của `init` trên một project Java; `approvers` để trống cho tới khi người khai.

## 7. Git hook ở máy

- Hook nằm trong `.ai-sdlc/hooks/` (có trong git) nhưng **không tự kích hoạt**: mỗi người clone repo chạy `ai-sdlc hooks install` một lần.
- Nếu project đã dùng `pre-commit`, `husky` hoặc `lefthook`: thêm một mục vào cấu hình của công cụ đó, không thay `core.hooksPath`.
- Nếu không có công cụ nào: đặt `core.hooksPath` trỏ tới `.ai-sdlc/hooks/` (cấu hình cục bộ của clone đó).
- Hook là script Python gọi `ai-sdlc`, không phụ thuộc bash, nên chạy được trên Windows.
- Hook pre-commit làm: `check` nhanh, quét secret trên phần staged, cảnh báo sửa test đã khóa. Hook của projectmem (nếu bật) được ghép vào cùng chuỗi, không ghi đè.
- Hook chỉ giúp phát hiện sớm. Lớp chặn thật là CI (PORT-02: hook chỉ cảnh báo khi sửa test đã khóa; CI mới fail).

## 8. Duyệt cấu hình lần đầu (bootstrap)

Vấn đề: CODEOWNERS được tạo bởi chính PR cài đặt, nên lần đầu chưa có ai trong CODEOWNERS để review.

1. `init` commit các file lên nhánh `ai-sdlc/init` (nếu người dùng đồng ý) và hướng dẫn mở PR.
2. Người dùng khai `approvers` trong PR đó.
3. PR đầu tiên phải được review bởi **người có quyền maintainer/admin trên repo**, và người đó phải có tên trong danh sách người duyệt vừa khai. CI kiểm tra điều này cho PR có thay đổi `status` thành `configured`.
4. Sau khi merge, trạng thái là `configured`; từ đó mọi thay đổi `project.json`, `approvals/`, `locks/` đi theo cơ chế Q4 bình thường.

Agent AI không được tự đổi `status` thành `configured`. CI fail nếu thay đổi đó không có bằng chứng duyệt hợp lệ.

## 9. Bật branch protection (người làm)

CI chỉ là lớp chặn thật khi nhánh mặc định yêu cầu check `ai-sdlc` phải pass và yêu cầu review từ CODEOWNERS. Đây là thiết lập bảo mật của repo:

- `init` và `doctor` **chỉ in hướng dẫn** và kiểm tra (đọc) trạng thái nếu có quyền.
- Lệnh tiện ích `ai-sdlc setup-github` dùng `gh` (đăng nhập của chính người chạy) để bật required check `ai-sdlc` và review CODEOWNERS. Lệnh giữ cấu hình protection sẵn có (check khác, số review cao hơn, giới hạn push), xem trước bằng `--dry-run`, và đòi gõ `PROTECT` để xác nhận. Lệnh từ chối khi chạy trong phiên AI, khi không có terminal, hoặc khi người chạy không có quyền admin/maintain.

## 10. Agent trên cloud

Copilot coding agent, Cursor background agents và Codex cloud chạy trong môi trường riêng, nên cần cài CLI trong môi trường đó để agent tự chạy `check`, `run-evidence` trước khi mở PR:

| Agent | Cách cài CLI trong môi trường |
|---|---|
| Copilot coding agent | `.github/workflows/copilot-setup-steps.yml` *(cần kiểm tra)* |
| Cursor background agents | Cấu hình môi trường của Cursor *(cần kiểm tra)* |
| Codex cloud | Script thiết lập môi trường của Codex *(cần kiểm tra)* |

Dù agent có tự chạy hay không, CI vẫn chặn khi PR được mở.

## 11. Chạy lại, sửa chữa, nâng cấp, gỡ bỏ

| Lệnh | Việc làm | Ai chạy |
|---|---|---|
| `init` (lần 2+) | Chế độ sửa chữa: chỉ tạo phần còn thiếu, hiện diff, không ghi đè file project-owned hay cấu hình đã duyệt | Người hoặc agent |
| `sync` | Sinh lại mọi file managed và managed block từ engine + `project.json` (ví dụ sau khi thêm tool vào `tools`) | Người hoặc agent |
| `doctor` | Kiểm tra cài đặt (mục 5.5) | Người hoặc agent |
| `upgrade` | Trên nhánh mới: hiện thay đổi của bản engine mới, chạy migration schema instance, `sync`, `check`, đổi `ai_sdlc_version`; hoàn tất qua PR | Người hoặc agent, merge theo Q4 |
| `uninstall` | Gỡ file managed và managed block (kể cả khối trong `.gitignore`, `.gitattributes`, cấu hình MCP phạm vi project), gỡ hook; hỏi có gỡ projectmem không (dữ liệu `.projectmem/` giữ lại); **giữ** `.ai-sdlc/memory/`, `.sops.yaml`, `secrets.enc.yaml` và `specs/`, `approvals/`, `locks/`, `evidence/`, `runs/`, `debt.json` làm lịch sử. `--purge` mới xóa hết, có hỏi xác nhận | Chỉ người |

**Ghim phiên bản:** CI luôn cài đúng `ai_sdlc_version` trong `project.json`. CLI ở máy khác phiên bản thì cảnh báo. CLI cũ hơn schema của instance thì từ chối chạy.

## 12. An toàn và riêng tư

- CLI không gửi code hay dữ liệu project ra ngoài. Phần khảo sát bằng agent chạy trong tool người dùng chọn, theo chính sách dữ liệu của tool đó.
- Không đọc nội dung file bí mật (`.env*`, khóa, chứng chỉ); chỉ ghi đường dẫn vào danh sách bảo vệ.
- Không bao giờ ghi bí mật vào `project.json` hay file sinh ra.
- Không tự cấp quyền cho AI: mọi quyền mặc định `false`.
- Không tự cài công cụ, không chạy `curl | sh`, không ghi cấu hình ở thư mục người dùng (O3, C7).
- Không tạo, đọc hay nhận khóa riêng `age`; mỗi người tự tạo trên máy mình.
- Không bật telemetry cấp người dùng; chỉ in hướng dẫn.

## 13. Kịch bản nghiệm thu

| ID | Kịch bản | Kỳ vọng |
|---|---|---|
| INST-01 | `init` trong thư mục không phải git repo | Dừng, báo lỗi, không tạo file |
| INST-02 | `init` khi working tree có thay đổi dở | Dừng, trừ khi có `--allow-dirty` |
| INST-03 | `init` trên project Spring Boot dùng Maven | Profile `java-spring`, gợi ý `mvn -B verify` / `mvn -B test`, chờ người xác nhận |
| INST-04 | Project không khớp profile nào | Chỉ áp 12 gate chung, có cảnh báo, không gán profile sai |
| INST-05 | Không phát hiện được lệnh test | `commands.unit` là `null`, có cảnh báo, không bịa lệnh |
| INST-06 | `AGENTS.md` đã có nội dung của người dùng | Nội dung ngoài khối managed giữ nguyên từng byte |
| INST-07 | Chạy `init` lần hai | Không thay đổi gì nếu không thiếu gì; không ghi đè cấu hình đã duyệt |
| INST-08 | Agent AI chạy `init` không tương tác | `approvers` trống, quyền `false`, trạng thái `unconfigured` |
| INST-09 | PR đổi `status` thành `configured` không có bằng chứng duyệt hợp lệ | CI fail |
| INST-10 | Project dùng `husky` | Thêm mục vào cấu hình husky, không đổi `core.hooksPath` |
| INST-11 | `.claude/settings.json` không parse được | Dừng, báo lỗi, không ghi đè |
| INST-12 | CLI ở máy cũ hơn schema của instance | Từ chối chạy, yêu cầu nâng CLI |
| INST-13 | `uninstall` không có `--purge` | Gỡ file managed, giữ spec, bản duyệt, evidence, debt |
| INST-14 | Brownfield có `.kiro/specs/` | Đề xuất `import-kiro`; spec import vào ở trạng thái `draft` |
| INST-15 | `doctor` khi chưa bật branch protection | Cảnh báo kèm hướng dẫn; không tự bật |
| INST-16 | Chạy `ai-sdlc status` trong project chưa có cấu hình | Sinh `project.json` nháp, báo người dùng, rồi in trạng thái (I6) |
| INST-17 | Monorepo có `services/order` (Java) và `web/` (TypeScript) | Hai component, mỗi component đúng profile và lệnh riêng; PR chỉ chạm `web/` chỉ chạy lệnh của `web/` |
| INST-18 | Kết thúc `init` | Có `.ai-sdlc/reports/optimize.md` với số liệu trước/sau; không công cụ ngoài nào được cài mà chưa hỏi |
| INST-19 | Công cụ ngoài được chọn có trình cài ghi cấu hình toàn cục của agent | `init` không chạy trình cài đó; ghi cấu hình ở phạm vi project hoặc in hướng dẫn |
| INST-20 | Project Java có JaCoCo và chưa có scanner secret | `init` đề xuất `coverage.format: jacoco` và scanner Betterleaks, chờ xác nhận |
| INST-21 | Máy không có `sops`, Betterleaks, `gh`, Docker, `pipx` | `init` vẫn thành công; các thành phần liên quan Skipped kèm lệnh bổ sung; scanner dùng mẫu dự phòng |
| INST-22 | Mất mạng giữa bước tối ưu | Bước đó Skipped; báo cáo ghi lý do; exit code 0 nếu phần bắt buộc Pass |
| INST-23 | Ctrl+C ở bước 4, chạy lại `init` | Tiếp tục từ bước 4; không file nào ghi dở; bước đã xong không chạy lại |
| INST-24 | Chạy `init` trên Windows rồi `check` trên Linux CI | Hash khớp nhờ UTF-8 và LF; `check` PASS |
| INST-25 | Kết thúc `init` thành công | Có `reports/install.md`, mỗi thành phần có trạng thái; không có Failed; `check` PASS; trạng thái `unconfigured` |
| INST-26 | Thêm tool `cursor` vào `tools` rồi `sync` | Sinh adapter, sub-agent, cấu hình MCP phạm vi project cho Cursor; `doctor` Pass |
| INST-27 | `uninstall` sau khi đã bật projectmem và codebase-memory-mcp | Gỡ khối MCP phạm vi project, khối `.gitignore`; hỏi về projectmem; giữ memory và dữ liệu `.projectmem/` |
| INST-28 | `init --dry-run` | In kế hoạch đầy đủ, không ghi file nào |

## 14. Quyết định đã chốt

Người dùng chốt ngày 06/12/2026.

| # | Câu hỏi | Quyết định |
|---|---|---|
| I1 | `init` có tự commit lên nhánh cài đặt không | Hỏi trong lúc chạy; mặc định không commit, người tự commit |
| I2 | Chạy test nền khi `init` | Mặc định không; hỏi, chỉ chạy khi người dùng đồng ý |
| I3 | Hỗ trợ CI ngoài GitHub ở bản đầu | Để sau; lệnh `check --ci` vẫn dùng được với CI bất kỳ |
| I4 | Hỗ trợ monorepo ở bản đầu | **Đầy đủ ngay**: `components` với profile và lệnh build/test riêng cho từng phần (mục 5.1, 6) |
| I5 | Tên nhánh cài đặt | `ai-sdlc/init`, đổi được bằng tham số |
| I6 | PORT-10 tự sinh nháp cả khi chạy lệnh đọc như `status` | **Có**: mọi lệnh và hook chạy trong project chưa có cấu hình đều tự sinh nháp và báo người dùng |
