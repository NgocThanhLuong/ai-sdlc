//! The interface of every command: one form per tool (`/tools`), long-running servers (`/services`) and the
//! configuration files of http, mock, env and db (`/files`). A tool is this binary run again with the form's
//! values as separate arguments: no shell, so nothing typed is ever interpreted. A value may not start with `-`
//! (it would read as an option). Tools that run a program, write a secret or change a file ask for the PIN.
use super::*;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(90);
const MAX_SHOWN: usize = 200_000;
const MAX_SERVICES: usize = 8;

#[derive(Clone, Copy)]
pub(super) enum Kind {
    Text,
    Area,
    Check,
    Password,
    Select(&'static [&'static str]),
}

type Field = (&'static str, &'static str, Kind);

/// `args` mini language: `word` literal; `{f}` required value; `[f]` optional value; `--x={f}` option with value,
/// left out when empty; `--x?{f}` option left out when the box is off; `{*f}` / `[*f]` words split by space;
/// `@f.ext` the text saved to a temporary file whose path is passed; `<f` the text on stdin (not in the list);
/// `<hook:f` a guard hook message built from a command.
pub(super) struct Tool {
    pub id: &'static str,
    pub group: &'static str,
    pub title: &'static str,
    pub hint: &'static str,
    pub pin: bool,
    pub fields: &'static [Field],
    pub args: &'static [&'static str],
}

macro_rules! tool {
    ($id:literal, $group:ident, $title:literal, $hint:literal, $pin:literal, [$($f:expr),*], [$($a:literal),*]) => {
        Tool { id: $id, group: $group, title: $title, hint: $hint, pin: $pin, fields: &[$($f),*], args: &[$($a),*] }
    };
}

const API: &str = "API và mock";
const SAFE: &str = "Secret và an toàn";
const DATA: &str = "Môi trường và database";
const OBSERVE: &str = "Log, mail, trace";
const MEASURE: &str = "Đo và tra cứu";
const AGENT: &str = "Cho AI worker";
const HUB: &str = "Kho tra cứu (hub)";

use Kind::{Area, Check, Password, Select, Text};


const METHODS: Kind = Select(&["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD"]);

pub(super) const TOOLS: &[Tool] = &[
    tool!("http-send", API, "Gửi request", "Gửi một request và xem response. Header dạng K: V.", false, [("method", "Method", METHODS), ("url", "URL", Text), ("header", "Header", Text), ("data", "Body", Area), ("env", "Profile", Text)], ["http", "send", "{method}", "{url}", "-H={header}", "--data={data}", "--env={env}"]),
    tool!("http-run", API, "Chạy collection", "Chạy các request trong .ai-sdlc/http/<tên>.json và kiểm assert.", false, [("name", "Collection", Text), ("env", "Profile", Text), ("only", "Chỉ request", Text)], ["http", "run", "{name}", "--env={env}", "--only={only}"]),
    tool!("http-list", API, "Danh sách collection", "", false, [], ["http", "list"]),
    tool!("http-load", API, "Đo tải nhẹ", "Gửi cùng một request nhiều lần tới máy này.", true, [("method", "Method", METHODS), ("url", "URL", Text), ("n", "Số lần", Text), ("c", "Song song", Text), ("data", "Body", Area)], ["http", "load", "{method}", "{url}", "-n={n}", "-c={c}", "--data={data}"]),
    tool!("http-import", API, "Nhập từ Postman", "Dán file collection Postman v2.1.", true, [("name", "Tên mới", Text), ("json", "Nội dung JSON", Area)], ["http", "import-postman", "@json.json", "--name={name}"]),
    tool!("mock-list", API, "Danh sách mock", "Chạy mock server ở trang Dịch vụ; sửa file ở trang Cấu hình.", false, [], ["mock", "list"]),
    tool!("mock-openapi", API, "Tạo mock từ OpenAPI", "Dán file OpenAPI 3 (YAML hoặc JSON).", true, [("name", "Tên mock", Text), ("spec", "OpenAPI", Area)], ["mock", "from-openapi", "@spec.yaml", "--name={name}"]),
    tool!("vault-list", SAFE, "Danh sách secret", "Chỉ tên và quyền dùng, không bao giờ hiện giá trị.", false, [], ["vault", "list"]),
    tool!("vault-add", SAFE, "Cất secret", "Allow: lệnh được dùng secret, hoặc env:<profile>, http:<collection>, db:<tên>.", true, [("name", "Tên", Text), ("kind", "Loại", Select(&["dev", "test"])), ("env", "Biến môi trường", Text), ("allow", "Allow", Text), ("value", "Giá trị", Password)], ["vault", "set", "{name}", "--kind={kind}", "--env={env}", "--allow={allow}", "<value"]),
    tool!("vault-delete", SAFE, "Xóa secret", "", true, [("name", "Tên", Text)], ["vault", "delete", "{name}"]),
    tool!("run-secret", SAFE, "Chạy lệnh kèm secret", "Chỉ lệnh có trong Allow của secret; output bị che.", true, [("name", "Tên secret", Text), ("command", "Lệnh", Text)], ["run", "--secret", "{name}", "--", "{*command}"]),
    tool!("vault-edit", SAFE, "Sửa quyền của secret", "Đổi biến môi trường hoặc lệnh được phép; không đụng tới giá trị.", true, [("name", "Tên", Text), ("env", "Biến môi trường", Text), ("allow", "Allow", Text)], ["vault", "edit", "{name}", "--env={env}", "--allow={allow}"]),
    tool!("vault-scrub", SAFE, "Tìm secret lộ trong thư mục", "Chỉ liệt kê, không sửa. Muốn ghi đè thì chạy bằng terminal với --apply.", true, [("folder", "Thư mục", Text)], ["vault", "scrub", "{folder}"]),
    tool!("guard-hooks", SAFE, "Cài git hook chặn", "Thêm hook pre-commit và pre-push cho repo này.", true, [], ["guard", "install-git-hooks"]),
    tool!("run-sandbox", SAFE, "Chạy lệnh trong sandbox", "Container dùng một lần, không mạng. Cần Docker đang chạy; image chưa có sẽ được tải về.", true, [("image", "Image", Text), ("command", "Lệnh", Text)], ["run", "--sandbox", "--image={image}", "--", "{*command}"]),
    tool!("secrets-check", SAFE, "Kiểm danh sách secret", "", false, [("path", "File secrets.json", Text)], ["secrets", "check", "{path}"]),
    tool!("guard-try", SAFE, "Thử guard", "Guard có chặn lệnh này không? Lệnh không được chạy.", false, [("command", "Lệnh", Text)], ["guard", "tool", "<hook:command"]),
    tool!("guard-scan", SAFE, "Quét secret trong file", "", false, [("files", "File (cách nhau bằng dấu cách)", Text)], ["guard", "scan", "{*files}"]),
    tool!("env-list", DATA, "Danh sách profile", "Sửa file .env của profile ở trang Cấu hình.", false, [], ["env", "list"]),
    tool!("env-show", DATA, "Xem profile", "Secret hiện dạng secret:<tên>.", false, [("profile", "Profile", Text)], ["env", "show", "{profile}"]),
    tool!("env-check", DATA, "Kiểm phiên bản runtime", "", false, [], ["env", "check"]),
    tool!("env-render", DATA, "Ghi file .env", "Ghi giá trị thật (kể cả secret) ra file mà git bỏ qua.", true, [("profile", "Profile", Text), ("out", "File ra", Text), ("force", "Ghi đè", Check)], ["env", "render", "{profile}", "--out={out}", "--force?{force}"]),
    tool!("db-list", DATA, "Kết nối database", "Khai trong .ai-sdlc/db/connections.json.", false, [], ["db", "list"]),
    tool!("db-query", DATA, "Truy vấn (chỉ đọc)", "Một câu SELECT.", false, [("conn", "Kết nối", Text), ("sql", "SQL", Area)], ["db", "query", "{conn}", "{sql}"]),
    tool!("db-schema", DATA, "Schema", "", false, [("conn", "Kết nối", Text)], ["db", "schema", "{conn}"]),
    tool!("db-explain", DATA, "Explain", "", false, [("conn", "Kết nối", Text), ("sql", "SQL", Area)], ["db", "explain", "{conn}", "{sql}"]),
    tool!("db-diff", DATA, "So sánh hai database", "", false, [("a", "Kết nối A", Text), ("b", "Kết nối B", Text), ("loose", "Bỏ qua kiểu cột", Check)], ["db", "diff", "{a}", "{b}", "--ignore-types?{loose}"]),
    tool!("db-history", DATA, "Lịch sử truy vấn", "", false, [], ["db", "history"]),
    tool!("logs-search", OBSERVE, "Tìm log", "Lọc nhanh cũng có ở trang Log.", false, [("words", "Chữ", Text), ("container", "Container", Text), ("level", "Mức", Text), ("since", "Từ (vd 1h)", Text), ("full", "Cả stack trace", Check)], ["logs", "search", "[*words]", "--container={container}", "--level={level}", "--since={since}", "--full?{full}"]),
    tool!("logs-errors", OBSERVE, "Lỗi gộp nhóm", "", false, [("since", "Từ (vd 24h)", Text)], ["logs", "errors", "--since={since}"]),
    tool!("logs-ingest", OBSERVE, "Nạp log từ văn bản", "", false, [("container", "Tên nguồn", Text), ("text", "Log", Area)], ["logs", "ingest", "--container={container}", "@text.log"]),
    tool!("logs-trace", OBSERVE, "Log theo trace_id", "", false, [("id", "trace_id", Text)], ["logs", "trace", "{id}"]),
    tool!("logs-purge", OBSERVE, "Dọn log cũ", "Để trống là giữ 24h và 200000 dòng.", true, [("age", "Giữ trong (ví dụ 24h)", Text), ("rows", "Số dòng tối đa", Text)], ["logs", "purge", "--max-age={age}", "--max-rows={rows}"]),
    tool!("logs-stats", OBSERVE, "Thống kê log", "", false, [], ["logs", "stats"]),
    tool!("mail-list", OBSERVE, "Hộp thư giả", "Chạy máy nhận mail ở trang Dịch vụ.", false, [], ["mail", "list"]),
    tool!("mail-show", OBSERVE, "Đọc mail", "", false, [("id", "Số mail", Text)], ["mail", "show", "{id}"]),
    tool!("mail-clear", OBSERVE, "Xóa hộp thư giả", "", true, [], ["mail", "clear"]),
    tool!("trace-list", OBSERVE, "Danh sách trace", "Chạy bộ nhận OTLP ở trang Dịch vụ.", false, [("service", "Service", Text), ("errors", "Chỉ lỗi", Check)], ["trace", "list", "--service={service}", "--errors?{errors}"]),
    tool!("trace-show", OBSERVE, "Xem một trace", "", false, [("id", "trace_id", Text)], ["trace", "show", "{id}"]),
    tool!("bench", MEASURE, "Đo thời gian lệnh", "Chạy lệnh nhiều lần.", true, [("n", "Số lần", Text), ("command", "Lệnh", Text)], ["bench", "-n={n}", "--", "{*command}"]),
    tool!("profile-run", MEASURE, "Profile chương trình", "", true, [("kind", "Loại", Select(&["cprofile", "tracemalloc", "jfr"])), ("command", "Lệnh", Text)], ["profile", "run", "--kind={kind}", "--", "{*command}"]),
    tool!("profile-list", MEASURE, "Kết quả profile", "", false, [], ["profile", "list"]),
    tool!("profile-show", MEASURE, "Xem một profile", "", false, [("id", "ID", Text)], ["profile", "show", "{id}"]),
    tool!("code-index", MEASURE, "Lập chỉ mục mã", "", false, [("dirs", "Thư mục", Text), ("name", "Tên repo", Text)], ["research", "code", "index", "{*dirs}", "--name={name}"]),
    tool!("code-search", MEASURE, "Tìm trong mã", "Cần lập chỉ mục trước.", false, [("words", "Chữ", Text), ("repo", "Repo", Text)], ["research", "code", "search", "{*words}", "--repo={repo}"]),
    tool!("research-docs", MEASURE, "Tải tài liệu (cần internet)", "Ra internet: không theo quy tắc local. Lưu lên nhánh kb/research-*.", true, [("source", "URL, crate:, py: hoặc npm:", Text)], ["research", "docs", "{source}"]),
    tool!("research-deps", MEASURE, "Kiểm lỗ hổng (cần internet)", "Hỏi osv.dev: không theo quy tắc local. Bản offline: Danh sách thư viện.", true, [], ["research", "deps"]),
    tool!("code-outline", AGENT, "Khung một file", "Các hàm, lớp và số dòng.", false, [("file", "File", Text)], ["code", "outline", "{file}"]),
    tool!("code-symbols", AGENT, "Tìm hàm, lớp", "", false, [("name", "Tên", Text), ("under", "Trong thư mục", Text)], ["code", "symbols", "{name}", "--under={under}"]),
    tool!("code-stats", AGENT, "Kích thước mã", "", false, [("under", "Trong thư mục", Text)], ["code", "stats", "--under={under}"]),
    tool!("code-todo", AGENT, "TODO, FIXME", "", false, [("under", "Trong thư mục", Text)], ["code", "todo", "--under={under}"]),
    tool!("sbom", AGENT, "Danh sách thư viện", "Đọc lock file, không ra mạng.", false, [("dir", "Thư mục", Text)], ["sbom", "[dir]"]),
    tool!("test-report", AGENT, "Đọc báo cáo test", "File hoặc thư mục JUnit XML.", false, [("path", "Đường dẫn", Text), ("save", "Lưu lịch sử", Check)], ["test-report", "{path}", "--save?{save}"]),
    tool!("json-check", AGENT, "Kiểm hợp đồng JSON", "JSON Schema (tập con).", false, [("schema", "Schema", Area), ("json", "Tài liệu", Area)], ["json", "check", "@schema.json", "@json.json"]),
    tool!("wait", AGENT, "Chờ service sẵn sàng", "host:port hoặc http://, chỉ máy này.", false, [("target", "Đích", Text), ("timeout", "Số giây", Text)], ["wait", "{target}", "--timeout={timeout}"]),
    tool!("fake", AGENT, "Dữ liệu test giả", "Cột dạng tên:kiểu, vd id:id,khach:name,tien:int:1:900.", false, [("fields", "Cột", Text), ("rows", "Số dòng", Text), ("format", "Dạng", Select(&["json", "csv", "sql"])), ("table", "Bảng (cho sql)", Text), ("seed", "Seed", Text)], ["fake", "{fields}", "--rows={rows}", "--format={format}", "--table={table}", "--seed={seed}"]),
    tool!("hub-search", HUB, "Tìm bài học và tài liệu", "", false, [("kind", "Loại", Select(&["kb", "lesson"])), ("words", "Chữ", Text)], ["hub", "search", "{kind}", "{*words}"]),
    tool!("hub-index", HUB, "Dựng lại chỉ mục", "", false, [], ["hub", "index"]),
    tool!("hub-status", HUB, "Tình trạng hub", "", false, [], ["hub", "status"]),
];

/// id, title, hint, fields, args. Started and stopped by the person; they end with the console.
pub(super) const SERVERS: &[Tool] = &[
    tool!("mock", API, "Mock server", "Chạy .ai-sdlc/mock/<tên>.json.", false, [("name", "Tên mock", Text), ("port", "Cổng", Text)], ["mock", "run", "{name}", "--port={port}"]),
    tool!("record", API, "Ghi traffic thành mock", "Proxy tới hệ thật.", false, [("to", "URL hệ thật", Text), ("name", "Tên mock", Text), ("port", "Cổng", Text)], ["mock", "record", "--to={to}", "--name={name}", "--port={port}"]),
    tool!("mail", OBSERVE, "Máy nhận mail giả", "SMTP, mặc định cổng 2525.", false, [("port", "Cổng", Text)], ["mail", "run", "--port={port}"]),
    tool!("trace", OBSERVE, "Bộ nhận trace", "OTLP/HTTP, mặc định cổng 4318.", false, [("port", "Cổng", Text)], ["trace", "run", "--port={port}"]),
    tool!("fault", MEASURE, "Proxy giả lỗi mạng", "Làm chậm, từ chối, cắt kết nối.", false, [("to", "Tới host:port", Text), ("listen", "Cổng nghe", Text), ("delay", "Trễ ms", Text), ("refuse", "Từ chối %", Text), ("cut", "Cắt sau byte", Text)], ["fault", "run", "--to={to}", "--listen={listen}", "--delay={delay}", "--refuse={refuse}", "--cut-after={cut}"]),
    tool!("logs", OBSERVE, "Gom log container", "Cần Docker đang chạy.", false, [("prefix", "Tiền tố tên container", Text)], ["logs", "collect", "--prefix={prefix}"]),
];

/// What a form turns into.
#[derive(Debug, Default)]
pub(super) struct Call {
    pub args: Vec<String>,
    pub stdin: Option<String>,
    /// (argument index, file extension, content) still to be written to a temporary folder.
    pub files: Vec<(usize, &'static str, String)>,
}

pub(super) fn build(tool: &Tool, value: &dyn Fn(&str) -> String) -> Result<Call, String> {
    let label = |f: &str| tool.fields.iter().find(|x| x.0 == f).map_or(f.to_string(), |x| x.1.to_string());
    // one line, never an option
    let safe = |f: &str| -> Result<String, String> {
        let v = value(f);
        let v = v.trim();
        if v.starts_with('-') {
            return Err(format!("'{}' không được bắt đầu bằng '-'", label(f)));
        }
        if v.contains('\0') || v.len() > 100_000 {
            return Err(format!("'{}' quá dài hoặc chứa ký tự lạ", label(f)));
        }
        Ok(v.to_string())
    };
    let missing = |f: &str| format!("thiếu '{}'", label(f));
    let inner = |s: &'static str| s.trim_start_matches(['{', '[', '*']).trim_end_matches(['}', ']']);
    let mut call = Call::default();
    for part in tool.args {
        let part: &'static str = part;
        if let Some(f) = part.strip_prefix("<hook:") {
            let command = safe(f)?;
            if command.is_empty() {
                return Err(missing(f));
            }
            let hook = Json::obj([("tool_name", "Bash".into()), ("tool_input", Json::obj([("command", command.as_str().into())]))]);
            call.stdin = Some(hook.to_string());
        } else if let Some(f) = part.strip_prefix('<') {
            // exactly what was typed (a browser sends CRLF)
            call.stdin = Some(value(f).replace("\r\n", "\n"));
        } else if let Some(file) = part.strip_prefix('@') {
            let (f, ext) = file.split_once('.').unwrap_or((file, "txt"));
            let text = value(f);
            if text.trim().is_empty() {
                return Err(missing(f));
            }
            call.files.push((call.args.len(), ext, text));
            call.args.push(String::new());
        } else if let Some((flag, f)) = part.split_once("?{") {
            if value(f.trim_end_matches('}')) == "on" {
                call.args.push(flag.to_string());
            }
        } else if let Some((flag, f)) = part.split_once("={") {
            let v = safe(f.trim_end_matches('}'))?;
            if !v.is_empty() {
                call.args.extend([flag.to_string(), v]);
            }
        } else if part.starts_with("{*") || part.starts_with("[*") {
            let f = inner(part);
            let words: Vec<String> = safe(f)?.split_whitespace().map(str::to_string).collect();
            if words.iter().any(|w| w.starts_with('-')) && tool.args.iter().all(|a| *a != "--") {
                return Err(format!("'{}' không được có từ bắt đầu bằng '-'", label(f)));
            }
            if words.is_empty() && part.starts_with('{') {
                return Err(missing(f));
            }
            call.args.extend(words);
        } else if part.starts_with('{') || part.starts_with('[') {
            let f = inner(part);
            let v = safe(f)?;
            if !v.is_empty() {
                call.args.push(v);
            } else if part.starts_with('{') {
                return Err(missing(f));
            }
        } else {
            call.args.push(part.to_string());
        }
    }
    Ok(call)
}

struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Runs the binary and waits, at most `TIMEOUT`. Returns the exit code and what it printed (both streams).
fn execute(exe: &Path, root: &Path, home: &Path, mut call: Call) -> Result<(Option<i32>, String), String> {
    let temp = Temp(std::env::temp_dir().join(format!("aisdlc-ui-{}", random_hex(12))));
    for (n, (at, ext, text)) in call.files.iter().enumerate() {
        fs::create_dir_all(&temp.0).map_err(|e| e.to_string())?;
        let path = temp.0.join(format!("input{n}.{ext}"));
        fs::write(&path, text.replace("\r\n", "\n")).map_err(|e| e.to_string())?;
        call.args[*at] = path.to_string_lossy().into_owned();
    }
    let mut child = Command::new(exe)
        .args(&call.args)
        .current_dir(root)
        .env("AISDLC_HOME", home)
        .stdin(if call.stdin.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("không chạy được: {e}"))?;
    if let (Some(text), Some(mut pipe)) = (call.stdin.take(), child.stdin.take()) {
        // a command that refuses early closes the pipe: its own message is the answer
        let _ = pipe.write_all(text.as_bytes());
    }
    let read = |mut pipe: Box<dyn Read + Send>| {
        std::thread::spawn(move || {
            let mut kept = Vec::new();
            let mut chunk = [0u8; 8192];
            while let Ok(n) = pipe.read(&mut chunk) {
                if n == 0 {
                    break;
                }
                // keep reading so the child never blocks, keep only the beginning
                kept.extend_from_slice(&chunk[..n.min(MAX_SHOWN.saturating_sub(kept.len()))]);
            }
            String::from_utf8_lossy(&kept).into_owned()
        })
    };
    let out = child.stdout.take().map(|p| read(Box::new(p)));
    let err = child.stderr.take().map(|p| read(Box::new(p)));
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break status.code();
        }
        if start.elapsed() > TIMEOUT {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("quá {} giây, đã dừng", TIMEOUT.as_secs()));
        }
        std::thread::sleep(Duration::from_millis(15));
    };
    let mut text = out.and_then(|t| t.join().ok()).unwrap_or_default();
    text.push_str(&err.and_then(|t| t.join().ok()).unwrap_or_default());
    Ok((status, text))
}

pub(super) struct Service {
    id: u32,
    title: &'static str,
    command: String,
    child: Child,
    log: Arc<Mutex<String>>,
}

impl Drop for Service {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn follow(pipe: impl Read + Send + 'static, log: Arc<Mutex<String>>) {
    std::thread::spawn(move || {
        for line in BufReader::new(pipe).lines().map_while(Result::ok) {
            let mut log = log.lock().unwrap_or_else(|e| e.into_inner());
            log.push_str(&line.chars().take(500).collect::<String>());
            log.push('\n');
            if log.len() > 20_000 {
                let cut = log.len() - 15_000;
                let cut = (cut..log.len()).find(|i| log.is_char_boundary(*i)).unwrap_or(0);
                log.drain(..cut);
            }
        }
    });
}

struct Card {
    id: &'static str,
    title: &'static str,
    hint: &'static str,
    category: &'static str,
    ai: bool,
}

/// (id, title, what is in it); the ids of the toolbox groups, and two that only hold forms.
const CATEGORIES: &[(&str, &str, &str)] = &[
    ("git", "Git", "Lịch sử, khác biệt, ai sửa gì. Chỉ đọc."),
    ("files", "File và tìm kiếm", "Duyệt, tìm và đọc file trong project."),
    ("quality", "Chất lượng mã", "Chỗ nên xem khi review và khung của mã."),
    ("api", "API và mock", "Gửi request, mock server, route trong mã, OpenAPI."),
    ("database", "Database và môi trường", "Truy vấn chỉ đọc, soi SQL, profile .env."),
    ("infra", "Hạ tầng và CI/CD", "Dockerfile, Compose, Kubernetes, pipeline."),
    ("security", "Bảo mật", "Secret, guard, sandbox, mã rủi ro."),
    ("data", "Dữ liệu", "JSON, YAML, CSV, dữ liệu test giả."),
    ("text", "Văn bản và tài liệu", "So sánh, đổi kiểu, mã hóa, Markdown, ghi chú phát hành."),
    ("calc", "Thời gian, mạng, số", "Cron, phiên bản, dải mạng, cơ số."),
    ("observe", "Log, mail, trace, test", "Xem ứng dụng đã làm gì khi chạy thử."),
    ("measure", "Đo và tra cứu", "Đo thời gian, profile, chỉ mục mã, chờ service."),
    ("knowledge", "Kho tri thức", "Tìm và lập chỉ mục bài học, tài liệu."),
];

/// Toolbox tools that a form above already offers to a person; AI agents keep them over MCP.
const SHOWN_AS_A_FORM: [&str; 9] = ["log_search", "log_errors", "trace_recent", "trace_show", "mail_inbox", "mail_read", "test_flaky", "db_connections", "db_schema"];

fn category(t: &Tool) -> &'static str {
    match t.id {
        "code-outline" | "code-symbols" | "code-stats" | "code-todo" | "sbom" => "quality",
        "test-report" => "observe",
        "json-check" | "fake" => "data",
        _ => match t.group {
            API => "api",
            SAFE => "security",
            DATA => "database",
            OBSERVE => "observe",
            HUB => "knowledge",
            _ => "measure",
        },
    }
}

/// A card shows the first sentence; the page of the tool shows everything.
fn first_sentence(text: &str) -> String {
    match text.split_once(". ") {
        Some((first, _)) => format!("{first}."),
        None => text.to_string(),
    }
}

fn toolbox_input(f: &crate::toolbox::Field, value: &str) -> String {
    use crate::toolbox::Kind as K;
    let (name, label, v, hint) = (f.name, escape(f.label), escape(value), escape(f.example));
    let star = if f.required { " <span class=\"req\">*</span>" } else { "" };
    let must = if f.required { " required" } else { "" };
    match f.kind {
        K::Line => format!("<label class=\"field\">{label}{star}<input name=\"{name}\" value=\"{v}\" placeholder=\"{hint}\"{must}></label>"),
        K::Number => format!("<label class=\"field\">{label}{star}<input name=\"{name}\" value=\"{v}\" placeholder=\"{hint}\" inputmode=\"numeric\"{must}></label>"),
        K::Area => format!("<label class=\"field\">{label}{star}<textarea name=\"{name}\" rows=\"7\" placeholder=\"{hint}\"{must}>{v}</textarea></label>"),
        K::Flag => format!("<p><label><input type=\"checkbox\" name=\"{name}\"{}> {label}</label></p>", if v == "on" { " checked" } else { "" }),
        K::Choice(options) => {
            let blank = if f.required { "" } else { "<option value=\"\">(mặc định)</option>" };
            let o: String = options.iter().map(|o| format!("<option{}>{}</option>", if value == *o { " selected" } else { "" }, escape(o))).collect();
            format!("<label class=\"field\">{label}{star}<select name=\"{name}\">{blank}{o}</select></label>")
        }
    }
}

fn inputs(fields: &[Field], value: &dyn Fn(&str) -> String, example: &dyn Fn(&str) -> &'static str) -> String {
    fields
        .iter()
        .map(|(name, label, kind)| {
            let v = escape(&value(name));
            let hint = escape(example(name));
            match kind {
                Text => format!("<label class=\"field\">{label}<input name=\"{name}\" value=\"{v}\" placeholder=\"{hint}\"></label>"),
                Area => format!("<label class=\"field\">{label}<textarea name=\"{name}\" rows=\"6\" placeholder=\"{hint}\">{v}</textarea></label>"),
                Check => format!("<label><input type=\"checkbox\" name=\"{name}\"{}> {label}</label>", if v == "on" { " checked" } else { "" }),
                Password => format!("<label class=\"field\">{label}<input type=\"password\" name=\"{name}\" autocomplete=\"off\"></label>"),
                Select(options) => {
                    let o: String = options.iter().map(|o| format!("<option{}>{o}</option>", if v == *o { " selected" } else { "" })).collect();
                    format!("<label class=\"field\">{label}<select name=\"{name}\">{o}</select></label>")
                }
            }
        })
        .collect()
}

const FOLDER_HELP: [(&str, &str); 4] = [
    ("http", "Bộ request API để chạy lại và kiểm kết quả (công cụ Chạy collection)."),
    ("mock", "Trả lời giả cho API chưa có (trang Dịch vụ → Mock server)."),
    ("env", "Biến môi trường theo profile local, dev, stg (công cụ Xem profile, Ghi file .env)."),
    ("db", "Khai kết nối database trong connections.json (công cụ Truy vấn, Schema)."),
];

/// Shown dimmed in the editor of an empty file.
const SAMPLES: [(&str, &str); 4] = [
    ("http/", "{\"requests\":[{\"name\":\"ping\",\"url\":\"http://127.0.0.1:8090/ok\",\"assert\":[{\"status\":200}]}]}"),
    ("mock/", "{\"mocks\":[{\"path\":\"/ok\",\"response\":{\"body\":{\"status\":\"fine\"}}}]}"),
    ("env/", "PORT=8080\nAPI_URL=http://127.0.0.1:8090"),
    ("db/", "{\"dev\":{\"kind\":\"sqlite\",\"path\":\"app.db\",\"env\":\"dev\",\"mcp\":true}}"),
];

const FOLDERS: [(&str, &[&str]); 4] = [("http", &["json"]), ("mock", &["json"]), ("env", &["env", "json"]), ("db", &["json"])];

/// `folder/name.ext` of a configuration file the console may edit.
fn config_path(raw: &str) -> Result<(&str, &str), String> {
    let (folder, name) = raw.split_once('/').ok_or("dùng dạng thư_mục/tên")?;
    let exts = FOLDERS.iter().find(|(f, _)| *f == folder).ok_or("chỉ sửa được http, mock, env, db")?.1;
    let ok = name.len() <= 60 && !name.starts_with('.') && name.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c)) && name.rsplit_once('.').is_some_and(|(stem, e)| !stem.is_empty() && exts.contains(&e));
    if ok {
        Ok((folder, name))
    } else {
        Err(format!("tên file phải gồm chữ, số, . _ - và có đuôi {}", exts.join(" hoặc ")))
    }
}

impl App {
    fn hidden_csrf(s: &Session) -> String {
        format!("<input type=\"hidden\" name=\"csrf\" value=\"{}\">", escape(&s.csrf))
    }

    /// Forms of the CLI and tools of the toolbox, without the toolbox tools that only repeat a form.
    fn cards() -> Vec<Card> {
        let forms = TOOLS.iter().map(|t| Card { id: t.id, title: t.title, hint: help::form(t.id).map_or(t.hint, |h| h.1), category: category(t), ai: false });
        let toolbox = crate::toolbox::GROUPS.iter().flat_map(|g| g.tools.iter().filter(|t| !SHOWN_AS_A_FORM.contains(&t.name)).map(move |t| Card { id: t.name, title: t.title, hint: t.help, category: g.id, ai: true }));
        toolbox.chain(forms).collect()
    }

    pub(super) fn catalog_size(&self) -> usize {
        Self::cards().len()
    }

    /// (id, title, how many tools) of every category of the catalog that holds any.
    pub(super) fn group_sizes(&self) -> Vec<(&'static str, &'static str, usize)> {
        let cards = Self::cards();
        CATEGORIES.iter().map(|(id, title, _)| (*id, *title, cards.iter().filter(|c| c.category == *id).count())).filter(|g| g.2 > 0).collect()
    }

    pub(super) fn tools_page(&self, s: &Session, query: &str) -> Response {
        let want = query.trim().to_lowercase();
        let cards: Vec<Card> = Self::cards().into_iter().filter(|c| want.is_empty() || format!("{} {} {}", c.id, c.title, c.hint).to_lowercase().contains(&want)).collect();
        let mut chips = String::new();
        let mut body = String::new();
        for (at, (id, title, about)) in CATEGORIES.iter().enumerate() {
            let tint = at % 8 + 1;
            let items: String = cards
                .iter()
                .filter(|c| c.category == *id)
                .map(|c| {
                    let badge = if c.ai { "<span class=\"badge\">AI</span>" } else { "" };
                    format!("<a class=\"card tool\" href=\"/tools/run?t={}\">{}<span><b>{}</b>{badge}<span class=\"hint\">{}</span></span></a>", c.id, ui::tile(id, tint), escape(c.title), escape(&first_sentence(c.hint)))
                })
                .collect();
            if items.is_empty() {
                continue;
            }
            let count = cards.iter().filter(|c| c.category == *id).count();
            chips.push_str(&format!("<a href=\"#{id}\">{}<span><b>{title}</b><small>{count} công cụ</small></span></a>", ui::tile(id, tint)));
            body.push_str(&format!("<header class=\"group\" id=\"{id}\">{}<div><h2>{title}</h2><p>{about}</p></div></header><div class=\"grid\">{items}</div>", ui::tile(id, tint)));
        }
        if body.is_empty() {
            body = ui::empty("Không có công cụ nào khớp", "Thử một từ ngắn hơn, ví dụ git, json, docker.");
        }
        let body = format!(
            "<form method=\"get\" action=\"/tools\" class=\"search\"><input name=\"q\" value=\"{}\" placeholder=\"Tìm công cụ: git, api, docker, cron…\" maxlength=\"60\"><button>Tìm</button></form><p class=\"hint\">{} công cụ. Nhãn <span class=\"badge\">AI</span>: AI agent cũng gọi được qua MCP.</p><nav class=\"cats\">{chips}</nav>{body}",
            escape(query),
            cards.len()
        );
        page(200, "Công cụ", Some(s), "console", &body)
    }

    fn crumbs(category: &str, title: &str) -> String {
        let group = CATEGORIES.iter().find(|c| c.0 == category).map_or("", |c| c.1);
        format!("<p class=\"crumbs\"><a href=\"/tools\">Công cụ</a> / <a href=\"/tools#{category}\">{group}</a> / {}</p>", escape(title))
    }

    fn tool_form(&self, s: &Session, t: &Tool, value: &dyn Fn(&str) -> String, result: &str) -> Response {
        let pin = if t.pin { "<label class=\"field\">PIN <span class=\"req\">*</span><input type=\"password\" name=\"pin\" required></label>" } else { "" };
        let found = help::form(t.id);
        let example = |name: &str| found.and_then(|h| h.2.iter().find(|e| e.0 == name)).map_or("", |e| e.1);
        let fill = if found.is_some_and(|h| !h.2.is_empty()) { format!("<a class=\"button ghost\" href=\"/tools/run?t={}&amp;example=1\">Điền ví dụ</a>", t.id) } else { String::new() };
        let locked = if t.pin { "<p class=\"hint\">Công cụ này ghi file, chạy lệnh hoặc ra mạng nên hỏi lại PIN.</p>" } else { "" };
        let body = format!(
            "{}<div class=\"panel\">{}{locked}</div><div class=\"panel\"><form method=\"post\" action=\"/tools/run\">{}<input type=\"hidden\" name=\"tool\" value=\"{}\">{}{pin}<div class=\"actions\"><button>Chạy</button>{fill}</div></form></div>{result}",
            Self::crumbs(category(t), t.title),
            escape(found.map_or(t.hint, |h| h.1)),
            Self::hidden_csrf(s),
            t.id,
            inputs(t.fields, value, &example)
        );
        page(200, t.title, Some(s), "console", &body)
    }

    fn toolbox_form(&self, s: &Session, t: &crate::toolbox::Tool, value: &dyn Fn(&str) -> String, result: &str) -> Response {
        let group = crate::toolbox::group_of(t.name).map_or("", |g| g.id);
        let fill = if t.fields.iter().any(|f| !f.example.is_empty()) { format!("<a class=\"button ghost\" href=\"/tools/run?t={}&amp;example=1\">Điền ví dụ</a>", t.name) } else { String::new() };
        let fields: String = t.fields.iter().map(|f| toolbox_input(f, &value(f.name))).collect();
        let body = format!(
            "{}<div class=\"panel\"><p>{}</p><p class=\"hint\">AI agent gọi công cụ này qua MCP với tên <code>{}</code>; trong terminal: <code>aisdlc tool {}</code>. Chỉ đọc trong project, không sửa gì.</p></div><div class=\"panel\"><form method=\"post\" action=\"/tools/run\">{}<input type=\"hidden\" name=\"tool\" value=\"{}\">{fields}<div class=\"actions\"><button>Chạy</button>{fill}</div></form></div>{result}",
            Self::crumbs(group, t.title),
            escape(t.help),
            t.name,
            t.name,
            Self::hidden_csrf(s),
            t.name
        );
        page(200, t.title, Some(s), "console", &body)
    }

    pub(super) fn tool_page(&self, s: &Session, id: &str, example: bool) -> Response {
        if let Some(t) = TOOLS.iter().find(|t| t.id == id) {
            let values = |name: &str| help::form(t.id).filter(|_| example).and_then(|h| h.2.iter().find(|e| e.0 == name)).map_or(String::new(), |e| e.1.to_string());
            return self.tool_form(s, t, &values, "");
        }
        if let Some(t) = crate::toolbox::find(id) {
            let values = |name: &str| t.fields.iter().find(|f| example && f.name == name).map_or(String::new(), |f| f.example.to_string());
            return self.toolbox_form(s, t, &values, "");
        }
        page(404, "Không có công cụ", Some(s), "console", "<p>Không có công cụ này.</p>")
    }

    fn toolbox_run(&self, s: &Session, t: &crate::toolbox::Tool, form: &[(String, String)]) -> Response {
        let f = |k: &str| Request::param(form, k).unwrap_or("").to_string();
        let given: Vec<(String, String)> = t.fields.iter().filter_map(|field| Some((field.name.to_string(), f(field.name))).filter(|(_, v)| !v.is_empty())).collect();
        let outcome = crate::toolbox::run(&self.root, t.name, &given);
        self.audit(&s.user, "tool.run", t.name, outcome.is_ok(), "");
        let html = match outcome {
            Ok(text) => format!("<h2>Kết quả</h2><pre class=\"output\">{}</pre>", escape(&text)),
            Err(e) => format!("<h2 class=\"error\">Không chạy được</h2><pre class=\"output\">{}</pre>", escape(&e)),
        };
        self.toolbox_form(s, t, &f, &html)
    }

    pub(super) fn tool_run(&self, s: &Session, form: &[(String, String)]) -> Response {
        let f = |k: &str| Request::param(form, k).unwrap_or("").to_string();
        let Some(t) = TOOLS.iter().find(|t| t.id == f("tool")) else {
            return match crate::toolbox::find(&f("tool")) {
                Some(t) => self.toolbox_run(s, t, form),
                None => page(404, "Không có công cụ", Some(s), "console", "<p>Không có công cụ này.</p>"),
            };
        };
        if t.pin {
            if let Err(r) = self.pin_ok(s, form, "tool.run", t.id) {
                return r;
            }
        }
        let result = build(t, &f).and_then(|call| execute(&self.exe, &self.root, &self.home, call));
        let html = match result {
            Ok((code, text)) => {
                self.audit(&s.user, "tool.run", t.id, code == Some(0), "");
                let (class, state) = match code {
                    Some(0) => ("ok", "Xong".to_string()),
                    Some(n) => ("error", format!("Mã thoát {n}")),
                    None => ("error", "Bị ngắt".to_string()),
                };
                format!("<h3 class=\"{class}\">{state}</h3><pre class=\"output\">{}</pre>", escape(&text))
            }
            Err(e) => {
                self.audit(&s.user, "tool.run", t.id, false, &e);
                format!("<p class=\"error\">{}</p>", escape(&e))
            }
        };
        self.tool_form(s, t, &f, &html)
    }

    // --- services --------------------------------------------------------------------------------

    pub(super) fn services_page(&self, s: &Session, note: &str, example: &str) -> Response {
        let csrf = Self::hidden_csrf(s);
        let mut running = String::new();
        for service in self.services.lock().unwrap_or_else(|e| e.into_inner()).iter_mut() {
            let state = match service.child.try_wait() {
                Ok(None) => "<span class=\"ok\">đang chạy</span>".to_string(),
                _ => "<span class=\"error\">đã dừng</span>".to_string(),
            };
            let log = service.log.lock().unwrap_or_else(|e| e.into_inner()).clone();
            running.push_str(&format!(
                "<div class=\"card\"><b>{}</b> {state} <code>{}</code><pre>{}</pre><form method=\"post\" action=\"/services/stop\">{csrf}<input type=\"hidden\" name=\"id\" value=\"{}\"><button class=\"danger\">Dừng và bỏ</button></form></div>",
                service.title,
                escape(&service.command),
                escape(&log),
                service.id
            ));
        }
        if running.is_empty() {
            running = ui::empty("Chưa chạy dịch vụ nào", "Chọn một mục ở phần Khởi động bên dưới.");
        }
        let start: String = SERVERS
            .iter()
            .map(|t| {
                let found = help::form(t.id);
                let sample = |name: &str| found.and_then(|h| h.2.iter().find(|e| e.0 == name)).map_or("", |e| e.1);
                let values = |name: &str| if example == t.id { sample(name).to_string() } else { String::new() };
                format!(
                    "<div class=\"card\" id=\"{id}\"><b>{}</b><p class=\"hint\">{}</p><form method=\"post\" action=\"/services/start\">{csrf}<input type=\"hidden\" name=\"tool\" value=\"{id}\">{}<div class=\"actions\"><button>Chạy</button><a class=\"button ghost\" href=\"/services?example={id}#{id}\">Điền ví dụ</a></div></form></div>",
                    escape(t.title),
                    escape(found.map_or(t.hint, |h| h.1)),
                    inputs(t.fields, &values, &sample),
                    id = t.id
                )
            })
            .collect();
        let note = if note.is_empty() { String::new() } else { format!("<p class=\"error\">{}</p>", escape(note)) };
        let body = format!("{note}<h2>Đang chạy</h2>{running}<p><a href=\"/services\">Tải lại</a></p><h2>Khởi động</h2><div class=\"grid\">{start}</div><p class=\"hint\">Chỉ nghe ở 127.0.0.1. Dịch vụ dừng khi console dừng.</p>");
        page(200, "Dịch vụ", Some(s), "console", &body)
    }

    pub(super) fn service_start(&self, s: &Session, form: &[(String, String)]) -> Response {
        let f = |k: &str| Request::param(form, k).unwrap_or("").to_string();
        let Some(t) = SERVERS.iter().find(|t| t.id == f("tool")) else { return self.services_page(s, "không có dịch vụ này", "") };
        let started = build(t, &f).and_then(|call| {
            let mut list = self.services.lock().unwrap_or_else(|e| e.into_inner());
            if list.len() >= MAX_SERVICES {
                return Err(format!("đã có {MAX_SERVICES} dịch vụ: dừng bớt"));
            }
            let mut child = Command::new(&self.exe)
                .args(&call.args)
                .current_dir(&self.root)
                .env("AISDLC_HOME", &self.home)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .map_err(|e| e.to_string())?;
            let log = Arc::new(Mutex::new(String::new()));
            child.stdout.take().into_iter().for_each(|p| follow(p, log.clone()));
            child.stderr.take().into_iter().for_each(|p| follow(p, log.clone()));
            let id = list.iter().map(|x| x.id).max().unwrap_or(0) + 1;
            list.push(Service { id, title: t.title, command: format!("aisdlc {}", call.args.join(" ")), child, log });
            Ok(())
        });
        match started {
            Ok(()) => {
                self.audit(&s.user, "service.start", t.id, true, "");
                // give it a moment to print its address or its error
                std::thread::sleep(Duration::from_millis(400));
                Response::redirect("/services")
            }
            Err(e) => {
                self.audit(&s.user, "service.start", t.id, false, &e);
                self.services_page(s, &e, "")
            }
        }
    }

    pub(super) fn service_stop(&self, s: &Session, id: &str) -> Response {
        let id: u32 = id.parse().unwrap_or(0);
        self.services.lock().unwrap_or_else(|e| e.into_inner()).retain(|x| x.id != id);
        self.audit(&s.user, "service.stop", &id.to_string(), true, "");
        Response::redirect("/services")
    }

    // --- configuration files ---------------------------------------------------------------------

    pub(super) fn files_page(&self, s: &Session) -> Response {
        let mut body = String::new();
        for (folder, exts) in FOLDERS {
            let mut names: Vec<String> = fs::read_dir(data_dir(&self.root).join(folder))
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| config_path(&format!("{folder}/{n}")).is_ok())
                .collect();
            names.sort();
            let list: String = names.iter().map(|n| format!("<li><a href=\"/files/edit?path={folder}/{}\">{}</a></li>", url_encode(n), escape(n))).collect();
            let about = FOLDER_HELP.iter().find(|f| f.0 == folder).map_or("", |f| f.1);
            let list = if list.is_empty() { "<li class=\"hint\">chưa có file nào</li>".to_string() } else { list };
            body.push_str(&format!(
                "<h2>.ai-sdlc/{folder}</h2><p class=\"group-note\">{about}</p><ul>{list}</ul><form method=\"get\" action=\"/files/edit\"><input type=\"hidden\" name=\"folder\" value=\"{folder}\"><label>File mới <input name=\"name\" placeholder=\"ten.{}\"></label> <button>Tạo</button></form>",
                exts[0]
            ));
        }
        page(200, "Cấu hình", Some(s), "console", &body)
    }

    fn file_form(&self, s: &Session, path: &str, text: &str, note: &str) -> Response {
        let body = format!(
            "{note}<p><code>.ai-sdlc/{0}</code> · <a href=\"/files\">Danh sách</a></p><form method=\"post\" action=\"/files/save\">{1}<input type=\"hidden\" name=\"path\" value=\"{0}\"><textarea name=\"content\" rows=\"24\" placeholder=\"{3}\">{2}</textarea><label>PIN <input type=\"password\" name=\"pin\" required></label> <button>Lưu</button></form><p class=\"hint\">Không ghi mật khẩu vào đây: cất vào vault rồi viết <code>secret:&lt;tên&gt;</code>.</p>",
            escape(path),
            Self::hidden_csrf(s),
            escape(text),
            escape(SAMPLES.iter().find(|s| path.starts_with(s.0)).map_or("", |s| s.1))
        );
        page(200, "Sửa cấu hình", Some(s), "console", &body)
    }

    pub(super) fn file_edit(&self, s: &Session, query: &[(String, String)]) -> Response {
        let q = |k: &str| Request::param(query, k).unwrap_or("");
        let path = if q("path").is_empty() { format!("{}/{}", q("folder"), q("name").trim()) } else { q("path").to_string() };
        match config_path(&path) {
            Ok((folder, name)) => {
                let file = data_dir(&self.root).join(folder).join(name);
                let regular = fs::symlink_metadata(&file).is_ok_and(|m| m.is_file() && m.len() <= MAX_PAGE);
                let text = if regular { fs::read_to_string(&file).unwrap_or_default() } else { String::new() };
                self.file_form(s, &path, &text, "")
            }
            Err(e) => page(400, "Sai tên file", Some(s), "console", &format!("<p>{}</p>", escape(&e))),
        }
    }

    pub(super) fn file_save(&self, s: &Session, form: &[(String, String)]) -> Response {
        let f = |k: &str| Request::param(form, k).unwrap_or("");
        let path = f("path");
        if let Err(r) = self.pin_ok(s, form, "config.save", path) {
            return r;
        }
        let text = f("content").replace("\r\n", "\n");
        let saved = config_path(path).and_then(|(folder, name)| {
            if text.len() as u64 > MAX_PAGE {
                return Err("file tối đa 200 KB".into());
            }
            if !detect::scan(&text).is_empty() {
                return Err("nội dung có vẻ chứa mật khẩu hoặc token: cất vào vault và viết secret:<tên>".into());
            }
            if name.ends_with(".json") {
                Json::parse(&text).map_err(|e| format!("JSON sai: {e}"))?;
            }
            let dir = data_dir(&self.root).join(folder);
            fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let file = dir.join(name);
            if fs::symlink_metadata(&file).is_ok_and(|m| !m.is_file()) {
                return Err("đây không phải file thường".into());
            }
            fs::write(&file, &text).map_err(|e| e.to_string())
        });
        match saved {
            Ok(()) => {
                self.audit(&s.user, "config.save", path, true, "");
                self.file_form(s, path, &text, "<p class=\"ok\">Đã lưu.</p>")
            }
            Err(e) => {
                self.audit(&s.user, "config.save", path, false, &e);
                self.file_form(s, path, &text, &format!("<p class=\"error\">{}</p>", escape(&e)))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(id: &str) -> &'static Tool {
        TOOLS.iter().find(|t| t.id == id).unwrap()
    }

    fn call(id: &str, fields: &[(&str, &str)]) -> Result<Call, String> {
        build(tool(id), &|k| fields.iter().find(|(n, _)| *n == k).map_or(String::new(), |(_, v)| v.to_string()))
    }

    #[test]
    fn a_form_becomes_separate_arguments() {
        let c = call("http-send", &[("method", "GET"), ("url", "http://x/a b;rm"), ("env", "local")]).unwrap();
        assert_eq!(c.args, ["http", "send", "GET", "http://x/a b;rm", "--env", "local"]);
        let c = call("run-secret", &[("name", "s"), ("command", "git log -1")]).unwrap();
        assert_eq!(c.args, ["run", "--secret", "s", "--", "git", "log", "-1"], "after -- options belong to the command");
        let c = call("vault-add", &[("name", "n"), ("kind", "dev"), ("env", "T"), ("allow", "env:x"), ("value", "-abc")]).unwrap();
        assert_eq!(c.stdin.as_deref(), Some("-abc"), "a secret goes on stdin, never in the arguments");
        assert!(!c.args.iter().any(|a| a.contains("abc")));
        let c = call("json-check", &[("schema", "1"), ("json", "2")]).unwrap();
        assert_eq!((c.files.len(), c.args.len()), (2, 4));
    }

    #[test]
    fn values_cannot_become_options() {
        assert!(call("db-query", &[("conn", "a"), ("sql", "--write")]).unwrap_err().contains("'-'"));
        assert!(call("guard-scan", &[("files", "a --diff")]).is_err());
        assert!(call("env-show", &[]).unwrap_err().contains("thiếu"));
        assert!(call("env-render", &[("profile", "l"), ("force", "--force")]).unwrap().args.iter().all(|a| a != "--force"), "a box is on or off");
    }

    #[test]
    fn every_form_uses_only_its_own_fields_and_ids_are_unique() {
        let mut ids = Vec::new();
        for t in TOOLS.iter().chain(SERVERS) {
            assert!(!ids.contains(&(t.group, t.id)), "{}", t.id);
            ids.push((t.group, t.id));
            build(t, &|k| {
                assert!(t.fields.iter().any(|f| f.0 == k), "{}: unknown field {k}", t.id);
                "x".into()
            })
            .unwrap_or_else(|e| panic!("{}: {e}", t.id));
        }
    }

    #[test]
    fn only_configuration_files_can_be_edited() {
        for ok in ["http/api.json", "env/local.env", "db/connections.json"] {
            assert!(config_path(ok).is_ok(), "{ok}");
        }
        for bad in ["kb/a.md", "http/../project.json", "http/a.sh", "env/.env", "policy/policy.json", "http/a/b.json", "mock/.json"] {
            assert!(config_path(bad).is_err(), "{bad}");
        }
    }
}
