# THIẾT KẾ NHÁP — Luật dùng skill cho tài liệu và thiết kế

Phiên bản 0.1 · Ngày 06/12/2026 · Trạng thái **Đã duyệt** (owner, 2026-12-23)

Tài liệu con của [ai-sdlc-portable.md](ai-sdlc-portable.md); liên quan [ai-sdlc-subagents.md](ai-sdlc-subagents.md).

> **Ghi chú 2026-12-23.** Theo quyết định C1 và C7 của [lộ trình](../roadmap.md) mục 12, `sops` + `age` được thay bằng `aisdlc vault`, còn Betterleaks và Gitleaks được thay bằng `aisdlc guard scan` ([ai-sdlc-secrets.md](ai-sdlc-secrets.md)). Các mục nhắc tới chúng ở đây sẽ được viết lại ở giai đoạn 2.

## 1. Mục tiêu

Chất lượng tài liệu và thiết kế không được phụ thuộc vào việc agent "tự biết". Cần:

1. **Luật:** loại việc X thì bắt buộc dùng skill Y.
2. **Kiểm tra đầu ra** bằng máy và bằng reviewer, không chỉ tin rằng skill đã được dùng.
3. **Cho phép dùng skill bên ngoài** (của cộng đồng, của tổ chức) một cách an toàn.

## 2. Cơ chế chung: `skill_rules`

Khai báo trong `project.json`:

```json
"skill_rules": {
  "docs":            ["doc-writing-AI"],
  "design.backend":  ["backend-design-AI"],
  "design.frontend": ["frontend-design-AI"],
  "design.uiux":     ["uiux-design-AI"],
  "design.architecture": ["architecture-design-AI"],
  "check.coverage":  ["coverage-check-AI"],
  "check.secrets":   ["secret-scan-AI"]
}
```

- Trước khi tạo artifact thuộc loại đó, agent nạp đủ skill trong luật.
- Run log ghi tên và phiên bản skill đã nạp; `check` cảnh báo nếu thiếu.
- **Giới hạn:** run log chứng minh skill đã được nạp, không chứng minh agent làm đúng theo skill. Chất lượng thật do kiểm tra đầu ra (mục 3.3, 4.3) và người duyệt quyết định.

### 2.1 Skill bên ngoài

Skill là chỉ dẫn mà agent sẽ làm theo, nên được đối xử **như code**:

| Yêu cầu | Lý do |
|---|---|
| Khai báo nguồn (git URL, marketplace) và **ghim phiên bản** | Không tự đổi khi bên ngoài cập nhật |
| Ghi **hash nội dung**; `check` fail nếu lệch | Phát hiện bị thay đổi |
| **Người đọc và duyệt** trước khi thêm; đổi phiên bản phải qua PR | Chống chỉ dẫn độc hại |
| Không được nới quyền, đổi `paths`, hay ghi đè luật trong AGENTS.md | Skill chỉ hướng dẫn cách làm, không cấp quyền |

```json
"external_skills": [
  { "id": "acme-api-style-AI", "source": "git+https://github.com/acme/skills@v1.4.0",
    "path": "api-style/SKILL.md", "sha256": "…", "approved_by": "github-user" }
]
```

## 3. Tài liệu

### 3.1 Skill `doc-writing-ai`

| Quy tắc | Cụ thể |
|---|---|
| Biết người đọc | Ghi rõ tài liệu viết cho ai, họ cần làm gì sau khi đọc |
| Kết luận trước | Câu đầu nói điều quan trọng nhất |
| Ngắn gọn | Câu ngắn; một ý một đoạn; bỏ câu rào đón và lặp lại |
| Thân thiện | Giọng tự nhiên, không đánh đố; giải thích thuật ngữ lần đầu xuất hiện |
| Bảng khi so sánh | Không biến mọi thứ thành bảng hay gạch đầu dòng |
| Thuật ngữ thống nhất | Theo glossary của project |
| Link thay vì chép | Không chép nội dung đã có ở tài liệu khác |
| Có trạng thái | Đầu tài liệu ghi phiên bản, ngày, trạng thái, owner |
| Đúng ngôn ngữ | Theo `docs.language` trong `project.json` |

### 3.2 Template theo loại

README, spec, plan, ADR, runbook, release notes, survey, mô tả PR, tài liệu thiết kế. Mỗi template có mục bắt buộc và độ dài gợi ý. Template nằm trong engine và sinh vào project như file managed.

### 3.3 Kiểm tra

- **Tất định** — `ai-sdlc check-docs`: đủ mục bắt buộc theo template; có dòng trạng thái; link nội bộ không gãy; thuật ngữ đúng glossary; cảnh báo khi mục hoặc câu quá dài.
- **Review** — sub-agent `doc-reviewer-ai` (context riêng): rõ ràng, chính xác, đúng người đọc, ngắn gọn.
- **Người** — spec, ADR, runbook vẫn qua cổng duyệt của người như hiện tại.

## 4. Thiết kế FE, BE, UI/UX

### 4.1 Skill theo loại thiết kế

| Loại | Skill | Đầu ra (trong `specs/<REQ>/design/`) | Người duyệt |
|---|---|---|---|
| Kiến trúc | `architecture-design-ai` (đã có) | Plan, ADR | SA / Tech lead |
| Backend | `backend-design-ai` | API contract (OpenAPI), mô hình dữ liệu, kế hoạch migration, mã lỗi, idempotency | Tech lead |
| Frontend | `frontend-design-ai` | Cấu trúc component, state, routing, cách dùng design system | Tech lead FE |
| UI/UX | `uiux-design-ai` | Luồng người dùng, wireframe/mockup, trạng thái rỗng/đang tải/lỗi, accessibility | UI/UX owner |

Mọi đầu ra thiết kế gắn với **AC ID**, để ma trận truy vết đi được từ AC tới thiết kế, test và code.

### 4.2 Gắn vào SDD

- Ở bước **Plan**, `planner-ai` chọn skill theo impact của thay đổi: `api`/`db` → backend; có giao diện → frontend và UI/UX.
- Thêm impact `ui` và tiêu chí accessibility vào catalog (đã chốt, SR4). Đây là thay đổi nguồn canonical, phải sinh lại `generated/` theo AGENTS.md.
- Thay đổi có impact `ui` thì cổng Plan cần **thêm UI/UX owner duyệt**, ngoài Tech lead (khai trong `approvers.plan_uiux`).
- Project có design system thì khai `paths.design_system`; `frontend-design-ai` phải dùng token và component có sẵn.

### 4.3 Kiểm tra

| Loại | Kiểm tra bằng máy (nếu project có công cụ) | Review |
|---|---|---|
| Backend | Lint OpenAPI; mỗi AC map tới ít nhất một endpoint hoặc thao tác; đủ mã lỗi | `design-reviewer-ai` theo G06, G07, G09 |
| Frontend | Không hard-code màu/khoảng cách ngoài token | `design-reviewer-ai` |
| UI/UX | Mỗi AC có màn hình/trạng thái tương ứng; checklist WCAG | UI/UX owner |

## 5. Bổ sung vào bộ sub-agent

| Sub-agent | Mức | Việc |
|---|---|---|
| `doc-reviewer-ai` | Chuẩn | Review tài liệu theo `doc-writing-ai` |
| `design-reviewer-ai` | Nâng cao | Review thiết kế BE/FE theo skill tương ứng |

## 6. Kịch bản nghiệm thu

| ID | Kịch bản | Kỳ vọng |
|---|---|---|
| SK-01 | Tài liệu được tạo mà run log không có `doc-writing-ai` | `check` cảnh báo |
| SK-02 | Spec thiếu mục bắt buộc theo template | `check-docs` fail |
| SK-03 | Skill bên ngoài không ghim phiên bản hoặc lệch hash | `check` fail |
| SK-04 | Skill bên ngoài yêu cầu nới quyền | Từ chối nạp |
| SK-05 | Thay đổi có impact `ui`, Plan được duyệt thiếu UI/UX owner | Bản duyệt Plan không hợp lệ |
| SK-06 | Có AC không map tới endpoint nào trong thiết kế backend | Finding của `design-reviewer-ai` |
| SK-07 | Link nội bộ trong tài liệu bị gãy | `check-docs` fail |
| SK-08 | Không có báo cáo coverage từ runner | Kiểm tra coverage là `NotRun`, không Pass |
| SK-09 | Dòng mới thêm có coverage 60%, ngưỡng 80% | CI fail, liệt kê dòng chưa được test |
| SK-10 | Coverage toàn project giảm quá mức cho phép | CI fail |
| SK-11 | Diff thêm `# pragma: no cover` hoặc mở rộng exclude | Finding; cần người duyệt mới qua |
| SK-12 | Commit chứa token thật | Hook cảnh báo, CI fail; báo cáo không in giá trị |
| SK-13 | Agent thêm dòng vào allowlist của scanner | CI fail nếu chưa được duyệt |
| SK-14 | Scanner kiểm tra secret bằng cách gọi API của nhà cung cấp | Không chạy mặc định; chỉ khi người bật |

## 7. Quyết định

Người dùng chốt ngày 06/12/2026.

| # | Câu hỏi | Quyết định |
|---|---|---|
| SR1 | Thiếu skill bắt buộc thì cảnh báo hay fail | Cảnh báo; chất lượng do kiểm tra đầu ra và người quyết định |
| SR2 | Ngôn ngữ tài liệu mặc định | Tiếng Việt, thuật ngữ kỹ thuật giữ tiếng Anh |
| SR3 | Skill bên ngoài dùng ngay | Chọn cả 4 skill ở mục 8.1: `frontend-ui-engineering`, `api-and-interface-design`, `documentation-and-adrs`, `frontend-design`. `init` đề xuất, người dùng xác nhận; mỗi skill chỉ được ghim sau khi người đọc hết nội dung (mục 8.5) |
| SR4 | Thêm impact `ui` và accessibility vào catalog | Có |

## 8. Skill và công cụ bên ngoài (SR3)

Kiểm tra ngày 06/12/2026 trên trang GitHub của từng repo: đọc file license và SKILL.md, xem thư mục skill có script không. Chưa xem được ngày commit gần nhất của repo nào.

**Tiêu chí an toàn:**
- License mã nguồn mở thật.
- Thư mục skill không có script, hoặc script đã được người đọc.
- Không bắt cài gói toàn cục, không gọi dịch vụ ngoài, không cần tài khoản trả phí.

### 8.1 Đã chọn (SR3)

Cả bốn skill dưới đây vào danh sách `init` đề xuất. Chọn chưa có nghĩa là đã ghim: hai skill **chưa mở SKILL.md** phải được đọc hết theo mục 8.5 trước khi ghim; nếu phát hiện script, lệnh cài toàn cục hay gọi dịch vụ ngoài thì chuyển xuống mục 8.2 hoặc 8.3.

| Skill | Repo | License | Dùng cho | Ghi chú |
|---|---|---|---|---|
| `frontend-ui-engineering` | addyosmani/agent-skills | MIT | Frontend: kiến trúc component, WCAG 2.1 AA, responsive | Thư mục skill không có script (đã xem) |
| `api-and-interface-design` | addyosmani/agent-skills | MIT | Backend: thiết kế API theo contract trước | **Chưa mở SKILL.md**, phải đọc trước khi duyệt |
| `documentation-and-adrs` | addyosmani/agent-skills | MIT | Tài liệu, ADR, tài liệu API; bổ sung cho `doc-writing-ai` | **Chưa mở SKILL.md**, phải đọc trước khi duyệt |
| `frontend-design` | anthropics/skills | Apache-2.0 (LICENSE.txt trong thư mục skill) | UI: định hướng thị giác (màu, chữ, bố cục) | Chỉ có SKILL.md và LICENSE.txt |

Với repo addyosmani/agent-skills: chỉ lấy đúng các file SKILL.md (và tài liệu tham chiếu của chúng). **Không** lấy thư mục `hooks/`, `scripts/` ở cấp repo. **Không** làm theo gợi ý trong README là đổi `git config --global`.

### 8.2 Dùng có điều kiện

| Skill | Repo | License | Điều kiện |
|---|---|---|---|
| `api-design` | wso2/agent-skills | Apache-2.0 | Có `scripts/assess.js` chưa được đọc, và skill bảo cài `spectral` toàn cục bằng npm. Chỉ dùng sau khi đọc `assess.js`; nên chạy Spectral qua `commands` của project thay vì để skill tự cài |
| `writing-openapi-specs` | speakeasy-api (trang thực tế: `sdk-generation-skills`) | Apache-2.0 | Không có script, nhưng skill dựa vào CLI của Speakeasy. Chỉ dùng phần hướng dẫn viết OpenAPI |

### 8.3 Chưa nên dùng

| Skill | Lý do |
|---|---|
| `doc-coauthoring` (anthropics/skills) | Không có license, nên không phải mã nguồn mở |
| ui-ux-pro-max-skill (nextlevelbuilder) | MIT, nhưng cần cài CLI npm toàn cục và có script Python chưa đọc |
| stitch-skills (google-labs-code) | Apache-2.0, nhưng cần API key của Stitch, gọi dịch vụ MCP bên ngoài, script có kết nối mạng |

### 8.4 Công cụ kiểm tra tất định

Đây không phải skill mà là công cụ, chạy qua `commands` của project để `check-docs` và review thiết kế có kết quả máy kiểm tra được:

| Công cụ | License | Dùng cho |
|---|---|---|
| Vale | MIT | Kiểm tra văn phong tài liệu theo bộ quy tắc |
| markdownlint-cli2 | MIT | Kiểm tra định dạng Markdown |
| lychee | Apache-2.0 | Kiểm tra link gãy |
| Spectral | Apache-2.0 | Lint OpenAPI (thiết kế backend) |
| axe-core | MPL-2.0 | Kiểm tra accessibility (UI/UX). MPL-2.0 là copyleft yếu: dùng nguyên bản thì không sao; sửa file của axe-core thì phải công bố phần sửa |

### 8.5 Cách đưa vào

1. Người đọc toàn bộ nội dung skill, kể cả file tham chiếu.
2. Ghim **commit SHA**, ghi `sha256` của từng file vào `external_skills`.
3. Mở PR thêm skill; người duyệt theo Q4.
4. Mỗi lần nâng phiên bản skill lặp lại từ bước 1.

## 9. Skill kiểm tra: coverage và secret trong code

Hai skill này gắn với gate G04.03 (Test evidence) và G05.01 (Secrets and privacy) của catalog. Skill hướng dẫn agent **đọc và xử lý kết quả**; con số do runner tin cậy tạo ra, agent không tự viết.

### 9.1 `coverage-check-ai`

**Nguồn số liệu:** báo cáo của công cụ coverage sẵn có trong project, do runner chạy trên đúng commit:

| Stack | Công cụ | License | Định dạng ai-sdlc đọc |
|---|---|---|---|
| Java/Kotlin | JaCoCo | EPL-2.0 | JaCoCo XML |
| Python | coverage.py | Apache-2.0 | Cobertura XML, JSON |
| Node/TS | c8, nyc (Istanbul) | ISC | LCOV |
| Go | `go test -cover` (có sẵn) | BSD-3-Clause | Cover profile |
| .NET | Coverlet *(cần kiểm tra license)* | | Cobertura XML |

`ai-sdlc coverage` (stdlib) đọc Cobertura, JaCoCo, LCOV và Go profile, chuẩn hóa thành một evidence.

**Luật:**

| Luật | Cụ thể |
|---|---|
| Coverage dòng thay đổi | Dòng mới hoặc sửa trong PR phải được test phủ ≥ `coverage.diff_min` (80%, CV1) |
| Không giảm | Coverage toàn project không giảm quá `coverage.max_drop` điểm phần trăm so với nhánh chính (0,5, CV2) |
| Không có báo cáo | `NotRun`, không bao giờ Pass |
| Không lách | Diff thêm chú thích bỏ qua (`# pragma: no cover`, `/* istanbul ignore */`, `/* c8 ignore */`) hoặc mở rộng exclude trong cấu hình coverage → finding, cần người duyệt. Cấu hình coverage là policy, sửa phải qua Q4 |
| Báo cáo cho reviewer | Liệt kê dòng mới chưa được phủ, theo file |

**Giới hạn:** coverage cao không chứng minh code đúng; nó chỉ cho biết dòng nào đã chạy qua. Bằng chứng chính vẫn là ma trận AC → test đã khóa → Pass. Muốn biết test có thật sự bắt lỗi thì dùng mutation testing (A4 trong [ai-sdlc-subagents.md](ai-sdlc-subagents.md)).

**Công cụ ngoài:** `diff-cover` (Apache-2.0, cài bằng pip, chạy cục bộ) tính coverage dòng thay đổi từ Cobertura, Clover, JaCoCo, LCOV và có `--fail-under`. Dùng khi project đã có; không có thì dùng phần có sẵn của ai-sdlc.

### 9.2 `secret-scan-ai`

**Phạm vi quét:**

| Lúc | Quét gì | Kết quả |
|---|---|---|
| Pre-commit | Phần staged | Cảnh báo |
| CI | Toàn bộ diff và các commit của PR | **Fail** |
| Theo lịch (hằng tuần) | Toàn bộ lịch sử git | Báo cho owner |
| Luôn luôn | `specs/`, `evidence/`, `runs/`, `feedback/`, `.ai-sdlc/memory/`, handoff, file chỉ dẫn agent | Như trên |

**Chọn scanner** (dùng cái đầu tiên project có; không có thì dùng mẫu cơ bản của ai-sdlc):

| Scanner | License | Ghi chú | Đề xuất |
|---|---|---|---|
| Betterleaks | MIT | Của tác giả Gitleaks; mặc định **không** gửi secret đi kiểm tra, xác thực là tùy chọn (`--validate`). Đang chuẩn bị bản v2 ổn định | **Mặc định** |
| Gitleaks | MIT | Phổ biến, có baseline, `.gitleaksignore`, SARIF. README báo từ nay chỉ vá bảo mật | Dùng khi project đã có |
| detect-secrets | Apache-2.0 | Dùng baseline; chỉ quét file đang theo dõi, không quét lịch sử. **Mặc định có gọi mạng để xác minh**: chạy với `--no-verify` | Có điều kiện |
| TruffleHog | AGPL-3.0 | Quét rộng (git, S3, image…). **Mặc định thử đăng nhập để xác minh secret còn sống**: chạy với `--no-verification` và `--no-update`; có cách cài `curl \| sh` | Có điều kiện, không mặc định |

**Luật:**
- **Không gửi secret đi kiểm tra** bằng API của nhà cung cấp, trừ khi người bật. Gửi đi là thêm một lần lộ.
- Báo cáo chỉ ghi vị trí, loại luật, fingerprint; **không in giá trị**.
- Phát hiện secret thật → hướng dẫn đổi credential ([ai-sdlc-secrets.md](ai-sdlc-secrets.md)). Xóa khỏi lịch sử git (viết lại lịch sử, force-push) là việc **người** làm, agent không làm.
- Allowlist và baseline là policy: mỗi mục có lý do, người duyệt, ngày hết hạn; agent không tự thêm.
- Phát hiện cả PII cơ bản theo G05.01 (email, số điện thoại, số định danh) ở mức cảnh báo; project tự thêm mẫu.

### 9.3 Cấu hình

```json
"coverage": {
  "report": "target/site/jacoco/jacoco.xml",
  "format": "jacoco",
  "diff_min": 80,
  "max_drop": 0.5
},
"secret_scan": {
  "scanner": "betterleaks",
  "network_verification": false,
  "history_scan": "weekly",
  "allowlist": ".ai-sdlc/secret-allowlist.json"
}
```

### 9.4 Quyết định đã chốt

Người dùng chốt ngày 06/12/2026.

| # | Câu hỏi | Quyết định |
|---|---|---|
| CV1 | Ngưỡng coverage dòng thay đổi | 80% |
| CV2 | Mức giảm coverage toàn project cho phép | 0,5 điểm phần trăm |
| CV3 | Scanner mặc định | Betterleaks; dùng Gitleaks nếu project đã có |
| CV4 | Quét toàn bộ lịch sử git | Hằng tuần, báo owner |
| CV5 | PII trong code | Cảnh báo, không fail |
