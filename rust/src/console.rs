//! `aisdlc console` and `aisdlc kb serve`: a local web page for the person (docs/design/ai-sdlc-workers.md
//! section 6, ai-sdlc-zero-trust.md sections 1 and 2). Loopback only, no JavaScript, one session cookie
//! (`HttpOnly`, `SameSite=Strict`) that ends after 8 hours without use, a CSRF token in every form, and the
//! PIN asked again for every sensitive action. Every decision goes to the audit log.
use crate::hooks;
use crate::hub::{data_dir, Hub};
use crate::identity;
use crate::json::Json;
use crate::kbgit;
use crate::md::{escape, render};
use crate::util::{ct_eq, random_hex};
use crate::web::{url_encode, Request, Response};
use crate::{audit, detect};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const SESSION_SECS: i64 = 8 * 3600;
const MAX_FAILURES: usize = 5;
const LOCKOUT_SECS: i64 = 300;
const MAX_PAGE: u64 = 200_000;
const CSS: &str = include_str!("console.css");

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Console,
    Kb,
}

#[derive(Clone)]
struct Session {
    user: String,
    csrf: String,
    last: i64,
}

#[derive(Default)]
struct State {
    sessions: HashMap<String, Session>,
    /// Times of recent wrong PINs, for the lockout.
    failures: Vec<i64>,
}

pub struct App {
    pub root: PathBuf,
    pub home: PathBuf,
    pub mode: Mode,
    pub port: u16,
    clock: Box<dyn Fn() -> i64 + Send + Sync>,
    state: Mutex<State>,
    /// The program the tool pages run: this one.
    pub exe: PathBuf,
    services: Mutex<Vec<tool_pages::Service>>,
}

impl App {
    pub fn new(root: PathBuf, home: PathBuf, mode: Mode, port: u16) -> App {
        App::with_clock(root, home, mode, port, Box::new(crate::util::now_secs))
    }

    pub fn with_clock(root: PathBuf, home: PathBuf, mode: Mode, port: u16, clock: Box<dyn Fn() -> i64 + Send + Sync>) -> App {
        App { root, home, mode, port, clock, state: Mutex::new(State::default()), exe: std::env::current_exe().unwrap_or_else(|_| "aisdlc".into()), services: Mutex::new(Vec::new()) }
    }

    fn now(&self) -> i64 {
        (self.clock)()
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn audit(&self, who: &str, action: &str, target: &str, allow: bool, detail: &str) {
        hooks::log(&self.home, &format!("console:{who}"), action, target, allow, detail);
    }

    pub fn handle(&self, req: &Request) -> Response {
        let mut r = self.route(req);
        for (k, v) in [
            ("Content-Security-Policy", "default-src 'none'; style-src 'self'; form-action 'self'; frame-ancestors 'none'; base-uri 'none'"),
            ("X-Content-Type-Options", "nosniff"),
            // not "no-referrer": a browser then sends "Origin: null" with every form and the origin check refuses it
            ("Referrer-Policy", "same-origin"),
            ("Cache-Control", "no-store"),
            ("X-Frame-Options", "DENY"),
        ] {
            r.headers.push((k.into(), v.into()));
        }
        r
    }

    fn host_ok(&self, req: &Request) -> bool {
        let want = [format!("127.0.0.1:{}", self.port), format!("localhost:{}", self.port)];
        req.header("host").is_some_and(|h| want.iter().any(|w| w == h))
    }

    /// Same-origin check for forms: a page of another site cannot make the browser post here.
    fn origin_ok(&self, req: &Request) -> bool {
        match (req.header("origin"), req.header("host")) {
            (Some(o), Some(h)) => o == format!("http://{h}"),
            _ => false,
        }
    }

    fn session(&self, req: &Request) -> Option<(String, Session)> {
        let token = req.cookie("aisdlc_session")?.to_string();
        let now = self.now();
        let mut st = self.state();
        let s = st.sessions.get_mut(&token)?;
        if now - s.last > SESSION_SECS {
            st.sessions.remove(&token);
            return None;
        }
        s.last = now;
        Some((token, s.clone()))
    }

    fn locked_out(&self) -> bool {
        let now = self.now();
        let mut st = self.state();
        st.failures.retain(|t| now - t < LOCKOUT_SECS);
        st.failures.len() >= MAX_FAILURES
    }

    fn failed_pin(&self) {
        let now = self.now();
        self.state().failures.push(now);
    }

    fn route(&self, req: &Request) -> Response {
        if !self.host_ok(req) {
            return page(421, "Sai địa chỉ", None, "", "<p>Chỉ mở trang này bằng <code>127.0.0.1</code> hoặc <code>localhost</code> với đúng cổng.</p>");
        }
        match (req.method.as_str(), req.path.as_str()) {
            ("GET", "/app.css") => return Response::new(200, "text/css; charset=utf-8", CSS),
            ("GET", "/login") => return self.login_form(""),
            ("POST", "/login") => return self.login(req),
            _ => {}
        }
        let Some((token, s)) = self.session(req) else { return Response::redirect("/login") };
        if req.method == "POST" {
            let form = req.form();
            if !self.origin_ok(req) || !Request::param(&form, "csrf").is_some_and(|c| ct_eq(c.as_bytes(), s.csrf.as_bytes())) {
                self.audit(&s.user, "post", &req.path, false, "bad origin or csrf token");
                return page(403, "Bị từ chối", Some(&s), "", "<p>Yêu cầu không hợp lệ (nguồn gốc hoặc mã CSRF sai). Quay lại và thử lại từ trang này.</p>");
            }
            return self.post(req, &form, &token, &s);
        }
        if req.method != "GET" {
            return page(405, "Không hỗ trợ", Some(&s), "", "<p>Chỉ GET và POST.</p>");
        }
        self.get(req, &s)
    }

    // --- login ---------------------------------------------------------------------------------

    fn login_form(&self, error: &str) -> Response {
        let note = if error.is_empty() { String::new() } else { format!("<p class=\"error\">{}</p>", escape(error)) };
        let body = format!(
            "{note}<form method=\"post\" action=\"/login\"><label>PIN hoặc passphrase <input type=\"password\" name=\"pin\" autocomplete=\"current-password\" autofocus></label> <button>Đăng nhập</button></form>\
             <p class=\"hint\">Chưa có? Chạy <code>aisdlc identity init</code> trong terminal.</p>"
        );
        page(200, "Đăng nhập", None, "", &body)
    }

    fn login(&self, req: &Request) -> Response {
        if !self.origin_ok(req) {
            return page(403, "Bị từ chối", None, "", "<p>Yêu cầu không hợp lệ (nguồn gốc sai).</p>");
        }
        if self.locked_out() {
            self.audit("-", "login", "console", false, "locked out after wrong PINs");
            return page(429, "Tạm khóa", None, "", "<p>Quá nhiều lần sai. Đợi 5 phút rồi thử lại.</p>");
        }
        let form = req.form();
        let pin = Request::param(&form, "pin").unwrap_or("");
        match identity::verify(&self.home, pin) {
            Ok(Some(name)) => {
                let token = random_hex(32);
                let csrf = random_hex(16);
                let now = self.now();
                {
                    let mut st = self.state();
                    st.failures.clear();
                    st.sessions.retain(|_, s| now - s.last <= SESSION_SECS);
                    st.sessions.insert(token.clone(), Session { user: name.clone(), csrf, last: now });
                }
                self.audit(&name, "login", "console", true, "");
                Response::redirect("/").header("Set-Cookie", &format!("aisdlc_session={token}; HttpOnly; SameSite=Strict; Path=/; Max-Age={SESSION_SECS}"))
            }
            Ok(None) => {
                self.failed_pin();
                self.audit("-", "login", "console", false, "wrong PIN");
                self.login_form("PIN sai.")
            }
            Err(e) => self.login_form(&e.to_string()),
        }
    }

    // --- GET -----------------------------------------------------------------------------------

    fn get(&self, req: &Request, s: &Session) -> Response {
        let q = |k: &str| Request::param(&req.query, k).unwrap_or("");
        match (self.mode, req.path.as_str()) {
            (Mode::Console, "/") => self.overview(s),
            (Mode::Kb, "/") => Response::redirect("/kb"),
            (Mode::Console, "/audit") => self.audit_page(s),
            (Mode::Console, "/logs") => self.logs_page(s, &req.query),
            (Mode::Console, "/lessons") => self.lessons_page(s),
            (Mode::Console, "/workers") => self.workers_page(s),
            (Mode::Console, "/tasks") => self.tasks_page(s),
            (Mode::Console, "/questions") => self.questions_page(s),
            (Mode::Console, "/reports") => self.reports_page(s),
            (Mode::Console, "/budget") => self.budget_page(s),
            (Mode::Console, "/board") => self.board_page(s, &req.query),
            (Mode::Console, "/issue") => self.issue_page(s, q("id")),
            (Mode::Console, "/issue/new") => self.issue_new(s),
            (Mode::Console, "/tools") => self.tools_page(s),
            (Mode::Console, "/tools/run") => self.tool_page(s, q("t")),
            (Mode::Console, "/services") => self.services_page(s, ""),
            (Mode::Console, "/files") => self.files_page(s),
            (Mode::Console, "/files/edit") => self.file_edit(s, &req.query),
            (_, "/kb") => self.kb_index(s, q("q")),
            (_, "/kb/page") => self.kb_page(s, q("path")),
            (_, "/kb/edit") => self.kb_edit_form(s, q("path"), false),
            (_, "/kb/new") => self.kb_edit_form_from(s, q("template")),
            (_, "/kb/proposal") => self.kb_proposal(s, q("path")),
            _ => page(404, "Không có trang", Some(s), "", "<p>Không có trang này.</p>"),
        }
    }

    fn nav(&self) -> &'static str {
        match self.mode {
            Mode::Console => "console",
            Mode::Kb => "kb",
        }
    }

    fn overview(&self, s: &Session) -> Response {
        let mut rows = String::new();
        if let Ok(hub) = Hub::open(&self.root) {
            let _ = hub.refresh();
            rows.push_str(&format!(
                "<tr><td>Bài học</td><td>{}</td></tr><tr><td>Trang kho tri thức</td><td>{}</td></tr><tr><td>Lỗi đã ghi</td><td>{}</td></tr>",
                hub.count("lesson").unwrap_or(0),
                hub.count("kb").unwrap_or(0),
                hub.incidents().unwrap_or(0)
            ));
        }
        let chain = self.chain_status();
        let body = format!(
            "<h2>Tổng quan</h2><table>{rows}<tr><td>Chuỗi audit</td><td>{}</td></tr></table>\
             <h3>Dừng khẩn cấp</h3><p>Thu hồi mọi token đã cấp (khóa ký đổi ngay). Worker dừng sau khi có hub (M9).</p>\
             <form method=\"post\" action=\"/stop\"><input type=\"hidden\" name=\"csrf\" value=\"{}\"><label>PIN <input type=\"password\" name=\"pin\"></label> <button class=\"danger\">Thu hồi token</button></form>\
             <p class=\"hint\">Worker, task, câu hỏi, báo cáo, ngân sách: xem các trang ở thanh trên.</p>",
            chain.0,
            escape(&s.csrf)
        );
        page(200, "Tổng quan", Some(s), self.nav(), &body)
    }

    /// (html, intact?) for the audit chain of the home folder.
    fn chain_status(&self) -> (String, bool) {
        let path = self.home.join("audit.db");
        if !path.is_file() {
            return ("chưa có dòng nào".into(), true);
        }
        match crate::sqlite::Db::open(&path).and_then(|db| Ok((audit::verify(&db)?, audit::count(&db)?))) {
            Ok((None, n)) => (format!("<span class=\"ok\">nguyên vẹn ({n} dòng)</span>"), true),
            Ok((Some(id), _)) => (format!("<span class=\"error\">ĐỨT tại dòng {id}</span>"), false),
            Err(e) => (format!("<span class=\"error\">không kiểm được: {}</span>", escape(&e.to_string())), false),
        }
    }

    fn audit_page(&self, s: &Session) -> Response {
        let (status, _) = self.chain_status();
        let mut rows = String::new();
        if let Ok(db) = crate::sqlite::Db::open(&self.home.join("audit.db")) {
            if let Ok(found) = db.query("SELECT id, ts, actor, action, target, decision, detail FROM audit ORDER BY id DESC LIMIT 200", &[]) {
                for r in found {
                    let t = |i: usize| escape(r[i].as_str().unwrap_or(""));
                    let id = r[0].as_i64().unwrap_or(0);
                    rows.push_str(&format!("<tr class=\"{}\"><td>{id}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>", t(5), t(1), t(2), t(3), t(4), t(5), t(6)));
                }
            }
        }
        let body = format!("<h2>Audit</h2><p>Chuỗi hash: {status}</p><table><tr><th>#</th><th>Giờ (UTC)</th><th>Ai</th><th>Việc</th><th>Đối tượng</th><th>Kết quả</th><th>Chi tiết</th></tr>{rows}</table><p class=\"hint\">200 dòng mới nhất.</p>");
        page(200, "Audit", Some(s), self.nav(), &body)
    }

    /// The collected logs, read only: filters come from the query string, everything shown is escaped.
    fn logs_page(&self, s: &Session, query: &[(String, String)]) -> Response {
        let q = |k: &str| Request::param(query, k).unwrap_or("").trim();
        let some = |k: &str| Some(q(k).to_string()).filter(|v| !v.is_empty());
        let field = |name: &str, label: &str| format!("<label>{label} <input name=\"{name}\" value=\"{}\"></label> ", escape(q(name)));
        let mut body = format!(
            "<h2>Log</h2><form method=\"get\" action=\"/logs\">{}{}{}{}<button>Lọc</button></form>",
            field("q", "Chữ"),
            field("container", "Container"),
            field("level", "Mức"),
            field("trace", "trace_id")
        );
        if !self.root.join(".ai-sdlc/logs.db").is_file() {
            body.push_str("<p>Chưa có log: chạy <code>aisdlc logs collect</code>.</p>");
            return page(200, "Log", Some(s), self.nav(), &body);
        }
        let filter = crate::logs::Query { text: q("q").split_whitespace().map(str::to_string).collect(), container: some("container"), level: some("level"), trace: some("trace"), limit: 200, ..Default::default() };
        let found = crate::logs::Store::open(&self.root).and_then(|store| Ok((store.errors(&crate::logs::ago(86_400))?, store.search(&filter)?)));
        match found {
            Ok((errors, rows)) => {
                let groups: String = errors.iter().take(10).map(|e| format!("<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>", e.count, escape(&e.containers), escape(&e.last), escape(&e.example))).collect();
                let lines: String = rows
                    .iter()
                    .map(|r| {
                        let e = &r.entry;
                        let trace = if e.trace_id.is_empty() { String::new() } else { format!("<a href=\"/logs?trace={}\">{}</a>", crate::web::url_encode(&e.trace_id), escape(&e.trace_id)) };
                        format!("<tr class=\"{}\"><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{trace}</td></tr>", escape(&e.level), escape(&e.ts), escape(&e.container), escape(&e.level), escape(&e.message))
                    })
                    .collect();
                body.push_str(&format!("<h3>Lỗi gộp trong 24 giờ</h3><table><tr><th>Lần</th><th>Container</th><th>Mới nhất</th><th>Ví dụ</th></tr>{groups}</table>"));
                body.push_str(&format!("<h3>Dòng mới nhất</h3><table><tr><th>Giờ (UTC)</th><th>Container</th><th>Mức</th><th>Nội dung</th><th>trace_id</th></tr>{lines}</table><p class=\"hint\">Tối đa 200 dòng.</p>"));
            }
            Err(e) => body.push_str(&format!("<p class=\"error\">{}</p>", escape(&e.to_string()))),
        }
        page(200, "Log", Some(s), self.nav(), &body)
    }

    // --- lessons -------------------------------------------------------------------------------

    fn lesson_files(&self) -> Vec<(String, Json)> {
        let dir = data_dir(&self.root).join("lessons");
        let mut out = Vec::new();
        let Ok(entries) = fs::read_dir(&dir) else { return out };
        for e in entries.flatten() {
            let path = e.path();
            let Ok(meta) = fs::symlink_metadata(&path) else { continue };
            if !meta.is_file() || meta.len() > 20_000 || path.extension().and_then(|x| x.to_str()) != Some("json") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|x| x.to_str()).map(str::to_string) else { continue };
            if let Ok(j) = fs::read_to_string(&path).map_err(|_| ()).and_then(|t| Json::parse(&t).map_err(|_| ())) {
                if j.get("id").and_then(Json::as_str) == Some(stem.as_str()) {
                    out.push((stem, j));
                }
            }
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    fn lessons_page(&self, s: &Session) -> Response {
        let mut rows = String::new();
        let lessons = self.lesson_files();
        for status in ["needs-review", "active", "retired"] {
            for (id, j) in lessons.iter().filter(|(_, j)| j.get("status").and_then(Json::as_str) == Some(status)) {
                let get = |k: &str| escape(j.get(k).and_then(Json::as_str).unwrap_or(""));
                let evidence: Vec<String> = j.get("evidence").and_then(Json::as_array).unwrap_or(&[]).iter().map(|e| escape(e.get("type").and_then(Json::as_str).unwrap_or("?"))).collect();
                let forms = match status {
                    "needs-review" => action_form("/lessons/approve", &s.csrf, id, "Duyệt", "") + &action_form("/lessons/retire", &s.csrf, id, "Bỏ", "reason"),
                    "active" => action_form("/lessons/retire", &s.csrf, id, "Ngừng dùng", "reason"),
                    _ => String::new(),
                };
                rows.push_str(&format!(
                    "<tr><td>{}<br><span class=\"tag {status}\">{status}</span></td><td>{}</td><td>{}</td><td>{}</td><td>{forms}</td></tr>",
                    escape(id),
                    get("cue"),
                    get("lesson"),
                    evidence.join(", ")
                ));
            }
        }
        let body = format!("<h2>Bài học</h2><p>Duyệt hay ngừng một bài học cần nhập lại PIN. Thay đổi nằm trong file <code>.ai-sdlc/lessons/*.json</code>: xem <code>git diff</code> rồi commit.</p><table><tr><th>Mã</th><th>Khi</th><th>Nên</th><th>Bằng chứng</th><th></th></tr>{rows}</table>");
        page(200, "Bài học", Some(s), self.nav(), &body)
    }

    fn change_lesson(&self, id: &str, status: &str, reason: &str, who: &str) -> Result<(), String> {
        let valid = id.len() == 14 && id.starts_with("LES-") && id[4..].chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'));
        if !valid {
            return Err("bad lesson id".into());
        }
        let path = data_dir(&self.root).join("lessons").join(format!("{id}.json"));
        let meta = fs::symlink_metadata(&path).map_err(|_| "no such lesson".to_string())?;
        if !meta.is_file() || meta.len() > 20_000 {
            return Err("no such lesson".into());
        }
        let mut j = Json::parse(&fs::read_to_string(&path).map_err(|e| e.to_string())?)?;
        if j.get("id").and_then(Json::as_str) != Some(id) {
            return Err("the file name and the id differ".into());
        }
        let current = j.get("status").and_then(Json::as_str).unwrap_or("").to_string();
        match status {
            "active" if current != "needs-review" => return Err(format!("only a lesson waiting for review can be approved (this one is {current})")),
            "retired" if current == "retired" => return Err("the lesson is already retired".into()),
            "active" | "retired" => {}
            _ => return Err("bad status".into()),
        }
        if status == "active" {
            j.set("approved_by", who.into());
        } else {
            let clean: String = reason.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(200).collect();
            j.set("retired_reason", (if clean.is_empty() { "không nêu".to_string() } else { clean }).into());
        }
        j.set("status", status.into());
        fs::write(&path, j.pretty() + "\n").map_err(|e| format!("cannot write the lesson: {e}"))
    }

    // --- knowledge base ------------------------------------------------------------------------

    fn kb_dir(&self) -> PathBuf {
        data_dir(&self.root).join("kb")
    }

    fn pages(&self, folder: &Path, under: &str, out: &mut Vec<String>, depth: usize) {
        let Ok(entries) = fs::read_dir(folder) else { return };
        for e in entries.flatten() {
            let path = e.path();
            let Ok(meta) = fs::symlink_metadata(&path) else { continue };
            let name = e.file_name().to_string_lossy().into_owned();
            let rel = if under.is_empty() { name.clone() } else { format!("{under}/{name}") };
            if meta.is_dir() && depth > 1 && name != "_proposed" {
                self.pages(&path, &rel, out, depth - 1);
            } else if meta.is_file() && name.ends_with(".md") {
                out.push(rel);
            }
        }
    }

    fn kb_index(&self, s: &Session, query: &str) -> Response {
        let (mut pages, mut proposals) = (Vec::new(), Vec::new());
        self.pages(&self.kb_dir(), "", &mut pages, 6);
        self.pages(&self.kb_dir().join("_proposed"), "", &mut proposals, 6);
        pages.sort();
        proposals.sort();
        let list = |items: &[String], route: &str| -> String {
            if items.is_empty() {
                return "<p class=\"hint\">Chưa có.</p>".into();
            }
            format!("<ul>{}</ul>", items.iter().map(|p| format!("<li><a href=\"{route}?path={}\">{}</a></li>", url_encode(p), escape(p))).collect::<String>())
        };
        let body = format!(
            "<p><a class=\"button\" href=\"/kb/new\">Trang mới</a></p>{}<h3>Mọi trang</h3>{}<h3>Đề xuất chờ duyệt</h3>{}",
            self.kb_search_box(query),
            list(&pages, "/kb/page"),
            list(&proposals, "/kb/proposal")
        );
        page(200, "Kho tri thức", Some(s), self.nav(), &body)
    }

    fn read_page(&self, rel: &str, proposal: bool) -> Result<String, String> {
        let rel = crate::mcp::page_path(rel)?;
        if !proposal && rel.starts_with("_proposed/") {
            return Err("không có trang này".into());
        }
        let path = if proposal { self.kb_dir().join("_proposed").join(&rel) } else { self.kb_dir().join(&rel) };
        let meta = fs::symlink_metadata(&path).map_err(|_| "không có trang này".to_string())?;
        if !meta.is_file() || meta.len() > MAX_PAGE {
            return Err("không có trang này".into());
        }
        fs::read_to_string(&path).map_err(|_| "trang không phải văn bản".into())
    }

    fn kb_page(&self, s: &Session, path: &str) -> Response {
        match self.read_page(path, false) {
            Ok(text) => {
                let file = self.kb_dir().join(path);
                let last = kbgit::repo_path(&self.root, &file).and_then(|p| kbgit::last_commit(&self.root, &p)).map_or("chưa commit".to_string(), |c| escape(&c));
                let body = format!(
                    "<p class=\"hint\">{} · commit gần nhất: {last} · <a href=\"/kb/edit?path={}\">Sửa</a> · <a href=\"/kb\">Danh sách</a></p><article>{}</article>{}",
                    escape(path),
                    url_encode(path),
                    render(&text),
                    self.kb_extras(path)
                );
                page(200, path, Some(s), self.nav(), &body)
            }
            Err(e) => page(404, "Không có trang", Some(s), self.nav(), &format!("<p>{}</p>", escape(&e))),
        }
    }

    /// A new page, filled from one of the templates when asked.
    fn kb_edit_form_from(&self, s: &Session, template: &str) -> Response {
        let text = work_pages::TEMPLATES.iter().find(|t| t.0 == template).map_or("", |t| t.2);
        let choices: String = work_pages::TEMPLATES.iter().map(|t| format!("<a href=\"/kb/new?template={}\">{}</a> ", t.0, t.1)).collect();
        self.kb_form(s, "", true, text, &format!("<p>Mẫu: {choices}</p>"))
    }

    fn kb_edit_form(&self, s: &Session, path: &str, new: bool) -> Response {
        let text = if new { String::new() } else { self.read_page(path, false).unwrap_or_default() };
        if !new && text.is_empty() && self.read_page(path, false).is_err() {
            return page(404, "Không có trang", Some(s), self.nav(), "<p>Không có trang này.</p>");
        }
        self.kb_form(s, path, new, &text, "")
    }

    fn kb_form(&self, s: &Session, path: &str, new: bool, text: &str, above: &str) -> Response {
        let path_field = if new {
            "<label>Đường dẫn (vd. <code>design/outbox.md</code>) <input name=\"path\" required maxlength=\"200\"></label><input type=\"hidden\" name=\"new\" value=\"1\">".to_string()
        } else {
            format!("<p>Sửa <code>{0}</code></p><input type=\"hidden\" name=\"path\" value=\"{0}\">", escape(path))
        };
        let body = format!(
            "{above}<h2>{}</h2><form method=\"post\" action=\"/kb/save\"><input type=\"hidden\" name=\"csrf\" value=\"{}\">{path_field}\
             <textarea name=\"content\" rows=\"24\" maxlength=\"{MAX_PAGE}\">{}</textarea>\
             <label>Ghi chú commit <input name=\"message\" maxlength=\"100\"></label> <button>Lưu lên nhánh mới</button></form>\
             <p class=\"hint\">Lưu tạo nhánh <code>kb/&lt;trang&gt;</code> với một commit. Không có gì vào nhánh chính; người duyệt rồi merge.</p>",
            if new { "Trang mới" } else { "Sửa trang" },
            escape(&s.csrf),
            escape(text)
        );
        page(200, "Sửa", Some(s), self.nav(), &body)
    }

    fn kb_proposal(&self, s: &Session, path: &str) -> Response {
        match self.read_page(path, true) {
            Ok(text) => {
                let body = format!(
                    "<p class=\"hint\">Đề xuất <code>{0}</code> · <a href=\"/kb\">Danh sách</a></p><article>{1}</article>\
                     <form method=\"post\" action=\"/kb/accept\"><input type=\"hidden\" name=\"csrf\" value=\"{2}\"><input type=\"hidden\" name=\"path\" value=\"{0}\">\
                     <label>PIN <input type=\"password\" name=\"pin\"></label> <button>Nhận vào kho (nhánh mới)</button></form>",
                    escape(path),
                    render(&text),
                    escape(&s.csrf)
                );
                page(200, "Đề xuất", Some(s), self.nav(), &body)
            }
            Err(e) => page(404, "Không có đề xuất", Some(s), self.nav(), &format!("<p>{}</p>", escape(&e))),
        }
    }

    fn commit_page(&self, s: &Session, rel: &str, content: &str, message: &str) -> Result<kbgit::Committed, String> {
        if !detect::scan(content).is_empty() {
            return Err("nội dung giống một bí mật (token, khóa, mật khẩu); bỏ đi rồi lưu lại".into());
        }
        let file = self.kb_dir().join(rel);
        let in_repo = kbgit::repo_path(&self.root, &file).ok_or_else(|| "kho tri thức không nằm trong một git repository, nên sửa không có nhánh".to_string())?;
        let text = content.replace("\r\n", "\n");
        let text = if text.ends_with('\n') { text } else { text + "\n" };
        let (name, mail) = kbgit::identity(&self.root);
        let msg = format!("{}\n\nEdited with the ai-sdlc console by {}.", if message.trim().is_empty() { format!("kb: update {rel}") } else { format!("kb: {}", message.trim().replace('\n', " ")) }, s.user);
        kbgit::commit_file(&self.root, &in_repo, text.as_bytes(), rel, &msg, (&name, &mail))
    }

    fn committed_page(&self, s: &Session, c: &kbgit::Committed) -> Response {
        let body = format!("<h2>Đã lưu</h2><p>Nhánh <code>{}</code>, commit <code>{}</code>. Mở MR từ nhánh này; nhánh chính không đổi.</p><p><a href=\"/kb\">Về danh sách</a></p>", escape(&c.branch), escape(&c.commit[..c.commit.len().min(10)]));
        page(200, "Đã lưu", Some(s), self.nav(), &body)
    }

    // --- POST ----------------------------------------------------------------------------------

    /// The PIN typed in the same form, checked again for every sensitive action.
    fn pin_ok(&self, s: &Session, form: &[(String, String)], action: &str, target: &str) -> Result<(), Response> {
        if self.locked_out() {
            self.audit(&s.user, action, target, false, "locked out");
            return Err(page(429, "Tạm khóa", Some(s), "", "<p>Quá nhiều lần sai PIN. Đợi 5 phút.</p>"));
        }
        match identity::verify(&self.home, Request::param(form, "pin").unwrap_or("")) {
            Ok(Some(name)) if name == s.user => Ok(()),
            _ => {
                self.failed_pin();
                self.audit(&s.user, action, target, false, "PIN check failed");
                Err(page(403, "PIN sai", Some(s), "", "<p>PIN sai nên việc này chưa được làm. Quay lại và nhập lại.</p>"))
            }
        }
    }

    fn post(&self, req: &Request, form: &[(String, String)], token: &str, s: &Session) -> Response {
        let f = |k: &str| Request::param(form, k).unwrap_or("");
        let console = self.mode == Mode::Console;
        if console {
            if let Some(r) = self.agents_post(req, form, s) {
                return r;
            }
        }
        match req.path.as_str() {
            "/tools/run" if console => self.tool_run(s, form),
            "/services/start" if console => self.service_start(s, form),
            "/services/stop" if console => self.service_stop(s, f("id")),
            "/files/save" if console => self.file_save(s, form),
            "/issue/save" | "/issue/move" | "/issue/comment" | "/issue/agent" if console => self.issue_post(s, &req.path, form),
            "/logout" => {
                self.state().sessions.remove(token);
                self.audit(&s.user, "logout", "console", true, "");
                Response::redirect("/login").header("Set-Cookie", "aisdlc_session=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0")
            }
            "/lessons/approve" | "/lessons/retire" if console => {
                let status = if req.path.ends_with("approve") { "active" } else { "retired" };
                let id = f("id");
                if let Err(r) = self.pin_ok(s, form, &format!("lesson.{status}"), id) {
                    return r;
                }
                match self.change_lesson(id, status, f("reason"), &s.user) {
                    Ok(()) => {
                        self.audit(&s.user, &format!("lesson.{status}"), id, true, "");
                        Response::redirect("/lessons")
                    }
                    Err(e) => {
                        self.audit(&s.user, &format!("lesson.{status}"), id, false, &e);
                        page(400, "Không làm được", Some(s), "console", &format!("<p>{}</p>", escape(&e)))
                    }
                }
            }
            "/stop" if console => {
                if let Err(r) = self.pin_ok(s, form, "hub.stop", "tokens") {
                    return r;
                }
                match crate::cmd::rotate_hub_key(&self.home) {
                    Ok(()) => {
                        self.audit(&s.user, "hub.stop", "tokens", true, "signing key replaced; every issued token is void");
                        page(200, "Đã thu hồi", Some(s), "console", "<p>Khóa ký token đã đổi: mọi token đã cấp hết hiệu lực ngay.</p>")
                    }
                    Err(e) => page(500, "Lỗi", Some(s), "console", &format!("<p>{}</p>", escape(&e.to_string()))),
                }
            }
            "/kb/save" => {
                let new = f("new") == "1";
                let rel = match crate::mcp::page_path(f("path")) {
                    Ok(r) if !r.starts_with("_proposed/") => r,
                    _ => return page(400, "Đường dẫn sai", Some(s), self.nav(), "<p>Đường dẫn phải là file <code>.md</code> tương đối, chỉ gồm chữ, số, <code>. _ - /</code>.</p>"),
                };
                if f("content").len() as u64 > MAX_PAGE {
                    return page(413, "Quá dài", Some(s), self.nav(), "<p>Trang tối đa 200 KB.</p>");
                }
                if new && self.kb_dir().join(&rel).exists() {
                    return page(400, "Đã có", Some(s), self.nav(), "<p>Trang này đã có; hãy sửa nó.</p>");
                }
                if !new && self.read_page(&rel, false).is_err() {
                    return page(404, "Không có trang", Some(s), self.nav(), "<p>Không có trang này.</p>");
                }
                match self.commit_page(s, &rel, f("content"), f("message")) {
                    Ok(c) => {
                        self.audit(&s.user, "kb.save", &rel, true, &format!("branch {}", c.branch));
                        self.committed_page(s, &c)
                    }
                    Err(e) => {
                        self.audit(&s.user, "kb.save", &rel, false, &e);
                        page(400, "Không lưu được", Some(s), self.nav(), &format!("<p>{}</p>", escape(&e)))
                    }
                }
            }
            "/kb/accept" => {
                let rel = f("path");
                if let Err(r) = self.pin_ok(s, form, "kb.accept", rel) {
                    return r;
                }
                let text = match self.read_page(rel, true) {
                    Ok(t) => t,
                    Err(e) => return page(404, "Không có đề xuất", Some(s), self.nav(), &format!("<p>{}</p>", escape(&e))),
                };
                if self.kb_dir().join(rel).exists() {
                    return page(400, "Đã có", Some(s), self.nav(), "<p>Trang này đã có trong kho; sửa nó thay vì nhận đề xuất.</p>");
                }
                let content: String = text.lines().filter(|l| !(l.starts_with("<!-- proposed by") && l.ends_with("-->"))).collect::<Vec<_>>().join("\n");
                match self.commit_page(s, rel, &content, &format!("add {rel} (accepted proposal)")) {
                    Ok(c) => {
                        let _ = fs::remove_file(self.kb_dir().join("_proposed").join(rel));
                        self.audit(&s.user, "kb.accept", rel, true, &format!("branch {}", c.branch));
                        self.committed_page(s, &c)
                    }
                    Err(e) => {
                        self.audit(&s.user, "kb.accept", rel, false, &e);
                        page(400, "Không nhận được", Some(s), self.nav(), &format!("<p>{}</p>", escape(&e)))
                    }
                }
            }
            _ => page(404, "Không có trang", Some(s), "", "<p>Không có trang này.</p>"),
        }
    }
}

fn action_form(action: &str, csrf: &str, id: &str, label: &str, reason: &str) -> String {
    let reason_field = if reason.is_empty() { String::new() } else { "<input name=\"reason\" placeholder=\"lý do\" maxlength=\"200\">".to_string() };
    format!(
        "<form method=\"post\" action=\"{action}\"><input type=\"hidden\" name=\"csrf\" value=\"{}\"><input type=\"hidden\" name=\"id\" value=\"{}\">{reason_field}<input type=\"password\" name=\"pin\" placeholder=\"PIN\" required><button>{label}</button></form>",
        escape(csrf),
        escape(id)
    )
}

fn page(status: u16, title: &str, session: Option<&Session>, active: &str, body: &str) -> Response {
    let nav = match (session, active) {
        (None, _) => String::new(),
        (Some(s), mode) => {
            let links = if mode == "kb" { "<a href=\"/kb\">Kho tri thức</a>" } else { "<a href=\"/\">Tổng quan</a><a href=\"/board\">Bảng việc</a><a href=\"/tools\">Công cụ</a><a href=\"/services\">Dịch vụ</a><a href=\"/files\">Cấu hình</a><a href=\"/workers\">Worker</a><a href=\"/tasks\">Task AI</a><a href=\"/questions\">Câu hỏi</a><a href=\"/reports\">Báo cáo</a><a href=\"/budget\">Ngân sách</a><a href=\"/lessons\">Bài học</a><a href=\"/kb\">Kho tri thức</a><a href=\"/logs\">Log</a><a href=\"/audit\">Audit</a>" };
            format!("<nav>{links}<span class=\"who\">{}</span><form method=\"post\" action=\"/logout\"><input type=\"hidden\" name=\"csrf\" value=\"{}\"><button>Thoát</button></form></nav>", escape(&s.user), escape(&s.csrf))
        }
    };
    Response::html(
        status,
        format!("<!doctype html><html lang=\"vi\"><head><meta charset=\"utf-8\"><title>{} · ai-sdlc</title><meta name=\"viewport\" content=\"width=device-width\"><link rel=\"stylesheet\" href=\"/app.css\"></head><body><header>ai-sdlc</header>{nav}<main><h1>{}</h1>{body}</main></body></html>", escape(title), escape(title)),
    )
}

mod agent_pages;
mod tool_pages;
mod work_pages;

#[cfg(test)]
mod tests;
