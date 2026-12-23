# THIẾT KẾ NHÁP — AI SDLC dùng được cho mọi project và mọi tool AI

Phiên bản 0.2 · Ngày 06/12/2026 · Trạng thái **Draft — đã chốt Q1–Q9 và PORT-01..10, toàn văn chưa được duyệt**

Owner: chưa gán. Nguồn: tổng hợp từ trao đổi thiết kế; các quyết định ở mục 12 và 13 do người dùng chốt ngày 06/12/2026.

> Tài liệu này là đề xuất. Theo AGENTS.md, nội dung còn draft thì chưa được dùng làm căn cứ triển khai. Quyết định đã chốt nằm ở mục 12 (thiết kế) và mục 13 (kịch bản nghiệm thu).

## 1. Bối cảnh và mục tiêu

**Vấn đề.** "Vibe coding" là vòng: prompt → AI viết code → nhìn có vẻ chạy → xong. Với phần mềm chạy lâu dài, code lệch dần khỏi yêu cầu, phải sửa đi sửa lại, và không ai kiểm soát được AI đã làm gì.

**Mục tiêu.**
1. Thay vibe coding bằng quy trình có spec trước, test khóa trước, và bằng chứng do máy kiểm tra.
2. Mỗi khi bắt đầu một project bất kỳ, áp dụng được bộ chuẩn này bằng một lệnh, không phải copy tay.
3. Chạy được với cả năm tool đang dùng: **Claude Code, Cursor, Codex, GitHub Copilot, Kiro**.

**Ngoài phạm vi của bản thiết kế này:** Hub trung tâm nhiều project, connector tới ticket/telemetry, agent tự chạy theo lịch (xem mục 15.2 của [tài liệu yêu cầu](../requirements-baseline.md)).

### 1.1 Hiện trạng công cụ và định vị

Danh sách theo hiểu biết tới khoảng giữa năm 2026; mảng này thay đổi nhanh, cần kiểm tra lại ở giai đoạn 0 (mục 11).

| Nhóm | Ví dụ | Mạnh ở đâu | Quan hệ với ai-sdlc |
|---|---|---|---|
| Spec-driven | GitHub Spec Kit, Kiro, OpenSpec, BMAD-METHOD, Agent OS | Viết spec → plan → tasks trước khi code | Nguồn tham khảo cho 9 bước SDD (mục 3); Kiro là một trong năm tool cần adapter (mục 8, 9) |
| Quản lý task | Taskmaster AI | Tách PRD thành task có thứ tự phụ thuộc | Tham khảo cho bước 5 Tasks và work order (M2) |
| Harness/rules | Claude Code (skills, hooks, subagents), Cursor rules, GitHub Copilot, Cline/Roo memory bank, AGENTS.md | Đưa quy ước và context vào agent | Tầng 4 adapter (mục 6, 8); AGENTS.md là kênh hướng dẫn chung |
| Thư viện skill | obra/superpowers | Chuỗi brainstorm → plan → TDD → review | Tham khảo cho bước 7–8 (test trước, implement) và skills trong engine |
| Agent tự chạy | OpenHands, SWE-agent, Codex, Devin | Tự thực thi task trong sandbox | Phải chịu lớp chặn CI + CODEOWNERS (mục 6, 7); Codex là một trong năm tool |
| Điều phối | LangGraph, CrewAI, AutoGen, MCP | Nhiều agent, state, kết nối tool | MCP là kênh chung tùy chọn (mục 8); framework điều phối liên quan tới Hub và run state (M7), ngoài phạm vi starter |
| Cải tiến harness | Google Harness² (nghiên cứu, không phải sản phẩm chính thức) | Tự đề xuất và thử chỉnh sửa prompt, skill, sub-agent… mà không đổi model | Đề xuất cải tiến từ phản ánh của người dùng; ai-sdlc chấm bằng golden task ([ai-sdlc-feedback.md](ai-sdlc-feedback.md) mục 6) |

**Khoảng trống chung:** phần lớn công cụ lo nửa đầu (spec, plan, sinh code). Rất ít công cụ lo nửa sau: bằng chứng kiểm chứng được, giới hạn phạm vi, review độc lập, truy vết tới release.

**Định vị:** không viết lại Spec Kit hay Kiro. ai-sdlc là **lớp governance/evidence** cắm được vào bất kỳ harness nào: cổng duyệt, khóa test, evidence do runner ghi, ma trận converge, gates G01–G12.

## 2. Nguyên tắc thiết kế

| # | Nguyên tắc | Hệ quả |
|---|---|---|
| P1 | Ý định phải viết rõ và có phiên bản | Spec có ID, revision, trạng thái; AI không tự điền chỗ còn mơ hồ |
| P2 | Phạm vi phải bị giới hạn | Mỗi task khai báo đường dẫn được phép sửa; sửa ngoài phạm vi thì fail |
| P3 | Xác minh do máy làm, không do AI tự khai | Evidence do runner ghi; báo cáo của AI chỉ được tham chiếu tới evidence |
| P4 | Người quyết định ở các cổng | AI dừng ở cổng duyệt; AI không bao giờ tự ghi bản duyệt |
| P5 | Việc chặn không phụ thuộc vào tool AI | Lớp chặn cuối là git và CI, chung cho mọi tool |
| P6 | Một nguồn, nhiều bản sinh ra | Hướng dẫn cho từng tool được sinh từ một định nghĩa; không sửa tay bản sinh ra |

## 3. Quy trình Spec-Driven Development (SDD)

### 3.1 Chín bước

Có một **Constitution** áp cho mọi bước. Trong repo, Constitution tương ứng với `catalog.json` (G01–G12), AGENTS.md và policy trong `project.json`.

| # | Bước | AI làm gì | Cổng duyệt | Artifact |
|---|---|---|---|---|
| 1 | Specify | Viết spec: tính năng phải làm gì, tiêu chí nghiệm thu | PO | `spec.md` |
| 2 | Clarify | Hỏi lại những chỗ còn mơ hồ | PO trả lời | `clarify.md` |
| 3 | Checklist | Soát xem spec đã đủ và rõ chưa | QA | `checklist.md` |
| 4 | Plan | Lên kế hoạch: cách làm, công nghệ | Tech lead | `plan.md` |
| 5 | Tasks | Chia thành việc nhỏ, mỗi việc có phạm vi đường dẫn | — | `tasks.md` |
| 6 | Analyze | Đối chiếu spec, plan, tasks để tìm chỗ lệch | — | báo cáo analyze |
| 7 | Test | Viết test từ spec, mỗi test gắn AC ID | QA duyệt rồi **khóa** | file test + `locks/` |
| 8 | Implement | Viết code tới khi test xanh | — | code + evidence |
| 9 | Converge | So code với spec; còn thiếu thì quay lại bước 8 | — | ma trận truy vết |

### 3.2 Quy tắc cốt lõi

1. Test viết trước code. Sau khi QA duyệt, test bị khóa: AI chỉ được sửa code, không được sửa test để cho qua.
2. Bước sau không bắt đầu khi bước trước chưa được duyệt.
3. Converge là vòng lặp Implement → so với spec → Implement lại, cho tới khi hội tụ.
4. Mỗi bước tạo ra một artifact để truy vết.

### 3.3 Năm điểm sửa so với bản ý tưởng gốc

**S1. Checklist đưa lên ngay sau Clarify (đã chốt, Q1).** Bản gốc đặt Checklist sau Plan, nên nếu Checklist phát hiện thiếu sót thì Plan đã duyệt có thể sai. Thứ tự mới ở mục 3.1 soát spec trước khi lập Plan. Ngoài ra vẫn giữ luật: spec có revision mới thì mọi bản duyệt phía sau mất hiệu lực và phải duyệt lại (KNOW-08, PORT-03).

**S2. Khóa test phải có cơ chế thật và lối thoát hợp lệ.**
- Khi QA duyệt, ghi hash của từng file test, người duyệt, revision của spec vào `locks/`. Hook ở máy **chỉ cảnh báo** khi file test đã khóa bị sửa; **CI fail** nếu hash đổi mà chưa có QA duyệt lại (đã chốt, PORT-02).
- Lối thoát: test sai thật thì AI trả về `Blocked`, QA mở khóa, tạo revision mới và duyệt lại.
- Chặn các kiểu lách: đánh dấu skip, mock che logic thật, code nhận ra đang chạy test để trả kết quả đúng.

**S3. Converge không được để AI tự chấm.**
- Ma trận **AC → test đã khóa → Pass trên đúng commit**, do máy kiểm tra.
- Giới hạn số vòng theo `max_retry` trong `project.json`; quá số vòng thì `Blocked` (đã chốt, Q6).
- Reviewer độc lập xác nhận kết quả cuối: cùng model, chạy trong context riêng (đã chốt, Q5).

**S4. Mọi quy tắc đã chốt phải có test.** Ma trận ở S3 phải chặn ngay tại cổng 7 nếu có AC chưa được test nào phủ (xem ví dụ ở mục 3.4).

**S5. Quy tắc về đồng thời và idempotency cần test tích hợp với hạ tầng thật.** Unit test với mock không chứng minh được giao dịch hay chống trừ hai lần.

### 3.4 Ví dụ: "đổi điểm lấy voucher"

- **Specify:** khách dùng điểm để đổi voucher.
- **Clarify:** PO trả lời: không hoàn điểm, mỗi người đổi 1 lần, voucher dùng trong 30 ngày.
- **Checklist:** bổ sung ca "tài khoản bị khóa" vào spec trước khi lập Plan.
- **Plan:** trừ điểm và cấp mã trong cùng giao dịch; bấm 2 lần chỉ trừ 1 lần; PostgreSQL.
- **Test (bản gốc):** thiếu điểm thì báo thiếu 100; bấm 2 lần chỉ trừ 1 lần; hết voucher thì không trừ điểm.

**Lỗ hổng mà ma trận AC → test phải bắt được:** bốn quy tắc chưa có test nào là mỗi người chỉ đổi 1 lần, voucher hết hạn sau 30 ngày, không hoàn điểm, và tài khoản bị khóa thì không được đổi. Nếu không có ma trận, "3/3 xanh" sẽ được báo là xong. Test "bấm 2 lần" phải chạy với PostgreSQL thật và request đồng thời (S5).

## 4. Tám cơ chế chống vibe

| # | Cơ chế | Mô tả | Liên quan |
|---|---|---|---|
| M1 | Không có spec duyệt thì không code | Context còn `draft` hoặc còn `unknowns` thì chặn sửa mã nguồn; AI trả `Blocked` kèm câu hỏi | P1, P4 |
| M2 | Work order | Mỗi task có ID, AC, profiles, impacts, đường dẫn được phép sửa, ngân sách retry. Lệnh `diff-scope` so `git diff` với phạm vi | P2 |
| M3 | Test trước, người duyệt test | Test sinh từ AC, review test trước khi code; log red→green là evidence | Bước 7 |
| M4 | Evidence do runner ghi | `run-evidence` chạy lệnh trong `project.json`, ghi commit, exit code, số test, hash output. Báo cáo chỉ tham chiếu evidence ID | P3 |
| M5 | Tác giả không tự review | Reviewer cùng model nhưng chạy trong context riêng, chỉ nhận diff, AI contract và evidence; chấm G01–G12. Thiết kế sub-agent: [ai-sdlc-subagents.md](ai-sdlc-subagents.md) | P4 |
| M6 | Chặn bằng hook thay vì lời dặn | Chặn sửa `generated/`, migration cũ, `.env`; cảnh báo khi sửa test đã khóa (CI mới chặn, PORT-02). Không cho kết thúc `ReadyForHumanReview` khi `check` chưa pass | P5 |
| M7 | Workflow run có trạng thái | Run ID, bước hiện tại, revision input, output, checkpoint; chạy tiếp được khi bị ngắt | Truy vết |
| M8 | Đo chính workflow | Bộ golden tasks đo rework, lỗi lọt, thời gian review; quyền tự chủ tăng theo mức L0→L4 dựa trên số liệu | GOV-08 |

## 5. Tách repo thành engine và instance

Hiện repo trộn hai lớp: `catalog.json` thuộc engine, còn `project.json`, `context.json`, `debt.json` thuộc instance.

| Lớp | Nội dung | Vị trí |
|---|---|---|
| **Engine** (dùng chung, có phiên bản) | CLI, catalog gốc G01–G12 và profile, định nghĩa workflow, skills, schemas, bộ sinh adapter, mẫu CI | Repo `ai-sdlc`, cài một lần trên máy |
| **Instance** (riêng từng project) | Cấu hình, spec, bản duyệt, khóa test, evidence, sổ nợ, bản sinh ra | `.ai-sdlc/` trong project, commit cùng code |

Mỗi project ghi rõ phiên bản engine (`"ai_sdlc_version": "0.2.0"`). Nâng cấp engine phải có chủ đích, không tự động.

**Cấu trúc engine (đề xuất):**

```
ai-sdlc/
  engine/        catalog.json, workflows.json, skills/, schemas/
  cli/           gói ai_sdlc (từ scripts/sdlc.py hiện tại)
  adapters/      bộ sinh cho claude, cursor, codex, copilot, kiro
  templates/     CI workflow, CODEOWNERS, đoạn AGENTS.md
```

**Cấu trúc instance trong một project (đề xuất):**

```
<project>/
  AGENTS.md                      phần ai-sdlc được sinh ra
  .ai-sdlc/
    project.json                 phiên bản engine, profiles, lệnh, owner, quyền
    specs/<REQ-ID>/              spec.md, clarify.md, plan.md, checklist.md, tasks.md
    approvals/<REQ-ID>/<step>.json
    locks/<REQ-ID>.json
    evidence/<run-id>.json
    runs/<run-id>.json
    debt.json
    generated/
  .github/workflows/ai-sdlc.yml
  .github/CODEOWNERS
```

## 6. Kiến trúc bốn tầng

| Tầng | Thành phần | Chạy được với |
|---|---|---|
| 1. Dữ liệu | `.ai-sdlc/` trong project | Mọi tool (file trong git) |
| 2. CLI `ai-sdlc` | Phát hành trên PyPI và cài được trực tiếp từ git (`pipx`/`uvx`); chỉ dùng thư viện chuẩn Python, nhắm phiên bản Python ổn định mới nhất (Q7, Q9). Lệnh: `init`, `status`, `approve`, `lock-tests`, `run-evidence`, `diff-scope`, `check`, `converge` | Mọi tool có quyền chạy shell |
| 3. Chặn | Git pre-commit hook (máy) + check bắt buộc trên CI (server) + CODEOWNERS | Mọi tool |
| 4. Adapter | Hướng dẫn agent theo quy trình; không có quyền chặn | Từng tool |

**CI là lớp chặn chính.** Copilot coding agent, Cursor background agents và Codex cloud tự code và mở PR trên cloud, không đi qua máy cá nhân, nên git hook ở máy không bảo vệ được. Hook ở máy chỉ giúp phát hiện sớm.

## 7. Quyền duyệt: AI không được tự duyệt

Agent nào có quyền chạy shell cũng chạy được `ai-sdlc approve` hoặc tự sửa file khóa. Ở máy cá nhân không có cách chặn tuyệt đối. Vì vậy:

- `approve` ở máy chỉ là tiện ích ghi lại bản duyệt.
- **Ai được duyệt (Q3):** người duyệt của từng cổng được cấu hình trong `project.json` và phải là người cụ thể, không phải agent hay tài khoản bot.
- **Quyền duyệt thật nằm ở server (Q4):** CI chấp nhận một bản duyệt khi có **một trong hai** bằng chứng:
  - thay đổi trong `approvals/` hoặc `locks/` đi qua PR được người duyệt đã cấu hình review, có CODEOWNERS bảo vệ; hoặc
  - commit ghi bản duyệt được ký bằng khóa của người duyệt đã cấu hình và được nền tảng git xác minh.

  Đúng với GOV-07.
- Với cách ký commit, khóa ký của người duyệt không được để agent truy cập được (ví dụ khóa phần cứng hoặc có passphrase); nếu agent dùng được khóa này thì nó có thể tự duyệt.
- MCP server (nếu có) **không bao giờ** có công cụ `approve` hay `unlock`.

**Bản ghi duyệt (đề xuất):** bước, REQ ID, revision spec, hash của artifact được duyệt, hash các bản duyệt phía trên, người duyệt, ngày, PR hoặc commit đã ký. Bản duyệt chỉ còn hiệu lực khi các hash còn khớp, tạo thành chuỗi: sửa spec thì mọi bản duyệt phía sau tự mất hiệu lực (S1, PORT-03).

**Bản ghi khóa test (đề xuất):** REQ ID, revision spec, danh sách file test kèm sha256, danh sách AC mà từng test phủ, người duyệt, PR.

## 8. Adapter cho năm tool

AGENTS.md là kênh hướng dẫn chung: toàn bộ luật SDD, cổng duyệt, cấm sửa test khóa nằm ở đây. Adapter chỉ thêm phần đặc thù. Mọi file adapter được sinh từ một nguồn (định nghĩa workflow và skills), không viết tay.

Bảng đã đối chiếu với tài liệu của từng tool ngày 2026-12-06 (chi tiết ở [implementation-plan.md](../implementation-plan.md), mục "Đối chiếu định dạng"). Ô ghi *(kiểm khi dùng lần đầu)* là điểm tài liệu chưa nói rõ.

| | Claude Code | Cursor | Codex | Copilot | Kiro |
|---|---|---|---|---|---|
| Luật chung | AGENTS.md | AGENTS.md + `.cursor/rules/*.mdc` | AGENTS.md | AGENTS.md + `.github/copilot-instructions.md` | `.kiro/steering/` |
| Lệnh cho các bước SDD | Skills (`.claude/skills/`) | Skills (đọc `.agents/skills/`, `.claude/skills/`); commands đã được thay bằng skills | Skills (`.agents/skills/`) | Skills (đọc `.github/skills/`, `.claude/skills/`, `.agents/skills/`); prompt files là di sản | Spec mode (để nháp) |
| Sub-agent | `.claude/agents/` | `.cursor/agents/*.md` | Vai dạng skill | `.github/agents/*.agent.md` | `.kiro/agents/` |
| Chặn sớm | Hooks chặn thật | `.cursor/hooks.json`, exit 2 chặn *(tên tool sửa file kiểm khi dùng lần đầu)* | `.codex/hooks.json`, exit 2 chặn; chỉ chạy khi project được tin cậy và hook đã duyệt | `.github/hooks/*.json`, exit 2 chặn | `.kiro/hooks/` PreToolUse *(cách nhận payload kiểm khi dùng lần đầu)* |
| Agent trên cloud | Có | Background agents | Codex cloud | Coding agent | Không |
| MCP | Có | Có | Có | Có | Có |
| Lớp chặn cuối | CI + CODEOWNERS | CI + CODEOWNERS | CI + CODEOWNERS | CI + CODEOWNERS | CI + CODEOWNERS |

Có thể thêm **MCP server** làm kênh chung cho `status`, `check`, `run-evidence` (không có `approve`/`unlock`).

## 9. Kiro và nguồn spec

Kiro có quy trình spec riêng (`requirements.md`, `design.md`, `tasks.md`), trùng với Specify → Plan → Tasks. Dùng song song sẽ có hai nguồn sự thật.

| Phương án | Cách làm | Đánh giá |
|---|---|---|
| **A. `.ai-sdlc/` là gốc (mặc định đề xuất)** | Nháp spec trong Kiro, `ai-sdlc import-kiro` đưa vào `.ai-sdlc/`, sau đó sinh lại `.kiro/specs/` thành bản chỉ đọc; `check` báo lỗi nếu bị sửa tay | Một nguồn cho cả năm tool; không sửa spec trực tiếp trong Kiro sau khi import |
| B. Spec của Kiro là gốc | `ai-sdlc` đọc `.kiro/specs/` và bổ sung bản duyệt, khóa test, evidence, converge, G01–G12 | Mượt trong Kiro, nhưng lõi bị phụ thuộc định dạng của một tool |

## 10. Trải nghiệm sử dụng

Chi tiết ở các tài liệu con:

| Tài liệu | Nội dung |
|---|---|
| [ai-sdlc-install.md](ai-sdlc-install.md) | Cài đặt vào một project |
| [ai-sdlc-subagents.md](ai-sdlc-subagents.md) | Sub-agent, mức chuẩn và nâng cao |
| [ai-sdlc-secrets.md](ai-sdlc-secrets.md) | Credential trong hội thoại: lưu mã hóa, nhắc lại bằng tên |
| [ai-sdlc-feedback.md](ai-sdlc-feedback.md) | Ghi nhận phản ánh của người dùng để cải tiến |
| [ai-sdlc-skill-rules.md](ai-sdlc-skill-rules.md) | Luật dùng skill cho tài liệu, thiết kế FE/BE/UI-UX, kiểm tra coverage và secret trong code |
| [ai-sdlc-optimize.md](ai-sdlc-optimize.md) | Tối ưu context, token, output và quan sát prompt (telemetry) |
| [ai-sdlc-codebase-cowork.md](ai-sdlc-codebase-cowork.md) | Codebase lớn (repo map, code graph), memory, làm việc chung giữa người, agent và tool |

**Cài một lần:** cài CLI từ PyPI hoặc trực tiếp từ git (`pipx install ...` hoặc `uvx ...`). Với Claude Code có thể cài thêm plugin.

**Bắt đầu một project:** `ai-sdlc init --tools claude,cursor,codex,copilot,kiro`
- Nhận diện stack qua `pom.xml`, `package.json`, `pyproject.toml`, `go.mod`, `*.csproj`, `Cargo.toml`.
- Tìm lệnh build/test sẵn có; hỏi owner và quyền.
- Tạo `.ai-sdlc/`, đoạn AGENTS.md, file adapter, CI workflow, CODEOWNERS.
- **Dừng chờ người duyệt cấu hình** vì đây là policy của project.
- Project đã có code: khảo sát **càng chi tiết càng tốt** (Q8): stack và lệnh, test hiện có, kiến trúc (module, boundary, phụ thuộc, luồng dữ liệu chính) và nợ kỹ thuật ban đầu (ghi vào `debt.json` ở trạng thái `Detected`). Kết quả khảo sát là bản nháp chờ người xác nhận.

**Làm một tính năng:**
- `specify "<tính năng>"` bắt đầu chín bước SDD.
- `status` cho biết đang ở cổng nào, còn thiếu duyệt gì, AC nào chưa có test.
- `approve` ghi bản duyệt cho cổng hiện tại (quyền thật vẫn ở PR, xem mục 7).

**Project chưa có cấu hình (PORT-10):** khi hook hoặc CLI chạy trong project chưa có `.ai-sdlc/project.json`, hệ thống tự sinh một `project.json` nháp ở trạng thái `unconfigured`, báo cho người dùng biết, rồi tiếp tục bình thường. Ở trạng thái này mọi kiểm tra chỉ cảnh báo, không chặn; luật chỉ áp dụng đầy đủ sau khi người duyệt cấu hình.

## 11. Lộ trình đề xuất

| Giai đoạn | Nội dung | Kết quả kiểm chứng được |
|---|---|---|
| 0 | Kiểm tra tài liệu hiện hành của năm tool; chốt các ô *(cần kiểm tra)* ở mục 8; cập nhật bảng hiện trạng công cụ ở mục 1.1 | Bảng adapter và bảng công cụ đã xác nhận, có nguồn |
| 1 | Tách engine/instance; CLI với `init`, `status`; ghi phiên bản engine | `init` tạo được instance trên một repo mẫu |
| 2 | Git pre-commit hook, mẫu CI, CODEOWNERS | PR thiếu evidence hoặc sửa file khóa bị CI chặn |
| 3 | Workflow SDD (`Workflow-SDD` / `Workflow-SDD-AI`), bản duyệt dạng chuỗi hash, `lock-tests`, `run-evidence`, `diff-scope`, ma trận converge | Các kịch bản ở mục 13 đều fail đúng chỗ |
| 4 | Bộ sinh AGENTS.md và adapter cho năm tool | Cùng một instance sinh đủ file cho năm tool; `check` phát hiện sửa tay |
| 5 | Reviewer độc lập | Báo cáo review tách khỏi tác giả |
| 6 | MCP server (tùy chọn) | Không có công cụ duyệt/mở khóa |
| Thí điểm | Một team, một tính năng trên repo thật đã cấu hình | Số liệu rework, lỗi lọt, thời gian review |

Mọi thay đổi sửa ở nguồn canonical rồi sinh lại `generated/`, theo AGENTS.md.

## 12. Quyết định thiết kế đã chốt

Người dùng chốt ngày 06/12/2026.

| # | Câu hỏi | Quyết định | Áp dụng ở |
|---|---|---|---|
| Q1 | Vị trí bước Checklist | Đưa lên ngay sau Clarify | Mục 3.1, S1 |
| Q2 | Nguồn spec khi dùng Kiro | Phương án A: `.ai-sdlc/` là gốc, Kiro dùng để nháp rồi import | Mục 9 |
| Q3 | Ai là người duyệt từng cổng | Cấu hình trong `project.json`, và phải là người cụ thể | Mục 7 |
| Q4 | CI xác minh danh tính người duyệt thế nào | Một trong hai là đủ: PR có CODEOWNERS review, hoặc commit được ký bởi người duyệt | Mục 7 |
| Q5 | Reviewer độc lập dùng model nào | Cùng model, context riêng | S3, M5 |
| Q6 | Số vòng Converge tối đa | Theo `max_retry` trong `project.json` | S3, PORT-07 |
| Q7 | Phiên bản Python cho CLI | Luôn dùng bản Python ổn định mới nhất | Mục 6 |
| Q8 | Mức khảo sát khi `init` trên project đã có code | Stack, lệnh, kiến trúc và nợ kỹ thuật, càng chi tiết càng tốt | Mục 10 |
| Q9 | Phân phối CLI | Cả PyPI và cài trực tiếp từ git | Mục 6, 10 |

## 13. Kịch bản nghiệm thu

Tất cả đã được người dùng chốt ngày 06/12/2026.

| ID | Kịch bản | Kỳ vọng |
|---|---|---|
| PORT-01 | Sửa mã nguồn khi spec còn `draft` | Bị chặn (hook nếu có; CI luôn chặn) |
| PORT-02 | Sửa file test đã khóa | Hook ở máy chỉ cảnh báo; CI fail nếu hash đổi mà chưa có QA duyệt lại |
| PORT-03 | Spec có revision mới sau khi các bước phía sau đã duyệt | Bản duyệt Checklist, Plan và mọi bước sau mất hiệu lực, phải duyệt lại |
| PORT-04 | Có AC chưa được test khóa nào phủ | Cổng 7 và converge fail |
| PORT-05 | Báo cáo khai Pass nhưng không có evidence do runner ghi | Validator fail |
| PORT-06 | Diff chạm file ngoài phạm vi task | `diff-scope` fail |
| PORT-07 | Converge vượt `max_retry` | Trạng thái `Blocked` |
| PORT-08 | Thay đổi `approvals/` không qua PR có người duyệt review và không có commit ký bởi người duyệt | CI fail |
| PORT-09 | Sửa tay file adapter được sinh ra | `check` phát hiện |
| PORT-10 | Project chưa có `.ai-sdlc/project.json` | Tự sinh `project.json` nháp (`unconfigured`), báo người dùng, tiếp tục không chặn; luật áp dụng đầy đủ sau khi người duyệt cấu hình |

## 14. Liên kết với tài liệu yêu cầu

- **KNOW-08:** rule thay đổi tạo revision và đánh dấu artifact phụ thuộc → chuỗi hash bản duyệt (mục 7, S1, PORT-03).
- **GOV-07:** quyền của con người được kiểm tra phía server/CI → mục 7.
- **GOV-08:** tự chủ tăng dần theo rủi ro và kết quả thí điểm → M8.
- **Mục 15.2:** Hub, connector, agent tự chạy vẫn ngoài phạm vi.
