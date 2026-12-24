//! The board and issue pages (tracker.rs), and what the knowledge base needs to work like a wiki: search,
//! page history, backlinks and templates.
use super::*;
use crate::tracker::{parse_key, Filter, Issue, Tracker, KINDS, STATUSES};

const TITLES: [&str; 5] = ["Backlog", "Cần làm", "Đang làm", "Chờ review", "Xong"];

/// (id, label, page text) offered on a new knowledge page.
pub(super) const TEMPLATES: [(&str, &str, &str); 4] = [
    ("adr", "Quyết định kiến trúc (ADR)", "# ADR: <quyết định>\n\n- Trạng thái: đề xuất\n- Ngày: \n- Người quyết: \n\n## Bối cảnh\n\n## Lựa chọn đã xét\n\n## Quyết định\n\n## Hệ quả\n"),
    ("runbook", "Runbook xử lý sự cố", "# Runbook: <sự cố>\n\n## Dấu hiệu\n\n## Kiểm tra\n\n1. \n\n## Cách xử lý\n\n## Khi nào gọi người\n"),
    ("meeting", "Biên bản họp", "# Họp: <chủ đề>\n\n- Ngày: \n- Dự: \n\n## Nội dung\n\n## Quyết định\n\n## Việc cần làm\n\n- [ ] \n"),
    ("howto", "Hướng dẫn", "# Cách <làm việc gì>\n\n## Trước khi bắt đầu\n\n## Các bước\n\n1. \n\n## Kiểm kết quả\n"),
];

fn options(list: &[&str], selected: &str, blank: bool) -> String {
    let empty = if blank { "<option value=\"\">tất cả</option>".to_string() } else { String::new() };
    empty + &list.iter().map(|o| format!("<option{}>{o}</option>", if *o == selected { " selected" } else { "" })).collect::<String>()
}

fn fields(i: Option<&Issue>) -> String {
    let get = |f: fn(&Issue) -> String| i.map(f).map(|v| escape(&v)).unwrap_or_default();
    let parent = i.filter(|i| i.parent > 0).map(|i| format!("T-{}", i.parent)).unwrap_or_default();
    format!(
        "<label class=\"field\">Tiêu đề<input name=\"title\" required maxlength=\"200\" value=\"{}\"></label>\
         <label>Loại <select name=\"kind\">{}</select></label> <label>Trạng thái <select name=\"status\">{}</select></label> <label>Ưu tiên <select name=\"priority\">{}</select></label>\
         <label class=\"field\">Người làm<input name=\"assignee\" maxlength=\"40\" value=\"{}\"></label>\
         <label class=\"field\">Nhãn<input name=\"labels\" maxlength=\"200\" value=\"{}\"></label>\
         <label class=\"field\">Sprint<input name=\"sprint\" maxlength=\"40\" value=\"{}\"></label>\
         <label class=\"field\">Thuộc (vd T-1)<input name=\"parent\" maxlength=\"12\" value=\"{parent}\"></label>\
         <label class=\"field\">Mô tả<textarea name=\"body\" rows=\"8\" maxlength=\"8000\">{}</textarea></label>",
        get(|i| i.title.clone()),
        options(&KINDS, i.map_or("task", |i| &i.kind), false),
        options(&STATUSES, i.map_or("backlog", |i| &i.status), false),
        options(&["1", "2", "3", "4", "5"], &i.map_or("3".to_string(), |i| i.priority.to_string()), false),
        get(|i| i.assignee.clone()),
        get(|i| i.labels.clone()),
        get(|i| i.sprint.clone()),
        get(|i| i.body.clone()),
    )
}

impl App {
    fn problem(&self, s: &Session, why: &str) -> Response {
        page(400, "Không làm được", Some(s), "console", &format!("<p class=\"error\">{}</p><p><a href=\"/board\">Về bảng việc</a></p>", escape(why)))
    }

    pub(super) fn board_page(&self, s: &Session, query: &[(String, String)]) -> Response {
        let q = |k: &str| Request::param(query, k).unwrap_or("").trim().to_string();
        let some = |k: &str| Some(q(k)).filter(|v| !v.is_empty());
        let found = Tracker::open(&self.root).and_then(|t| t.list(&Filter { kind: some("kind"), assignee: some("assignee"), sprint: some("sprint"), text: some("q"), status: None }));
        let issues = match found {
            Ok(i) => i,
            Err(e) => return self.problem(s, &e),
        };
        let filter = format!(
            "<form method=\"get\" action=\"/board\" class=\"filters\"><label>Chữ <input name=\"q\" value=\"{}\"></label> <label>Loại <select name=\"kind\">{}</select></label> <label>Người làm <input name=\"assignee\" value=\"{}\"></label> <label>Sprint <input name=\"sprint\" value=\"{}\"></label> <button>Lọc</button> <a class=\"button\" href=\"/issue/new\">Việc mới</a></form>",
            escape(&q("q")),
            options(&KINDS, &q("kind"), true),
            escape(&q("assignee")),
            escape(&q("sprint"))
        );
        let columns: String = STATUSES
            .iter()
            .enumerate()
            .map(|(at, status)| {
                let cards: String = issues
                    .iter()
                    .filter(|i| i.status == *status)
                    .map(|i| {
                        let go = |to: usize, label: &str| {
                            format!("<form method=\"post\" action=\"/issue/move\"><input type=\"hidden\" name=\"csrf\" value=\"{}\"><input type=\"hidden\" name=\"id\" value=\"{}\"><input type=\"hidden\" name=\"status\" value=\"{}\"><button title=\"{}\">{label}</button></form>", escape(&s.csrf), i.key(), STATUSES[to], TITLES[to])
                        };
                        let back = if at > 0 { go(at - 1, "◀") } else { String::new() };
                        let next = if at + 1 < STATUSES.len() { go(at + 1, "▶") } else { String::new() };
                        let who = match i.assignee.chars().next() {
                            Some(first) => format!("<span class=\"avatar\" title=\"{0}\">{1}</span><span class=\"hint\">{0}</span>", escape(&i.assignee), escape(&first.to_uppercase().to_string())),
                            None => "<span class=\"hint\">chưa ai nhận</span>".to_string(),
                        };
                        format!(
                            "<div class=\"card p{p}\"><div class=\"meta\"><a href=\"/issue?id={key}\">{key}</a><span class=\"tag\">{}</span><span class=\"pill p{p}\">P{p}</span></div><p>{}</p><div class=\"moves\">{who}<span class=\"grow\"></span>{back}{next}</div></div>",
                            escape(&i.kind),
                            escape(&i.title),
                            key = i.key(),
                            p = i.priority
                        )
                    })
                    .collect();
                let count = issues.iter().filter(|i| i.status == *status).count();
                format!("<section class=\"s-{status}\"><h3><i class=\"dot\"></i>{}<span class=\"count\">{count}</span></h3>{cards}</section>", TITLES[at])
            })
            .collect();
        page(200, "Bảng việc", Some(s), "console", &format!("{filter}<div class=\"board\">{columns}</div>"))
    }

    pub(super) fn issue_new(&self, s: &Session) -> Response {
        let body = format!("<form method=\"post\" action=\"/issue/save\"><input type=\"hidden\" name=\"csrf\" value=\"{}\">{}<button>Tạo</button></form>", escape(&s.csrf), fields(None));
        page(200, "Việc mới", Some(s), "console", &body)
    }

    pub(super) fn issue_page(&self, s: &Session, key: &str) -> Response {
        let loaded = parse_key(key).and_then(|n| {
            let t = Tracker::open(&self.root)?;
            Ok((t.get(n)?, t.comments(n)?, t.history(n)?, t.list(&Filter::default())?))
        });
        let (issue, comments, history, all) = match loaded {
            Ok(x) => x,
            Err(e) => return self.problem(s, &e),
        };
        let csrf = format!("<input type=\"hidden\" name=\"csrf\" value=\"{}\"><input type=\"hidden\" name=\"id\" value=\"{}\">", escape(&s.csrf), issue.key());
        let children: String = all.iter().filter(|c| c.parent == issue.num).map(|c| format!("<li><a href=\"/issue?id={0}\">{0}</a> [{1}] {2}</li>", c.key(), escape(&c.status), escape(&c.title))).collect();
        let children = if children.is_empty() { String::new() } else { format!("<h3>Việc con</h3><ul>{children}</ul>") };
        let talk: String = comments.iter().map(|[ts, who, text]| format!("<div class=\"card\"><span class=\"hint\">{} · {}</span><pre class=\"wrap\">{}</pre></div>", escape(who), escape(ts), escape(text))).collect();
        let log: String = history.iter().map(|[ts, who, field, old, new]| format!("<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>", escape(ts), escape(who), escape(field), escape(old), escape(new))).collect();
        let body = format!(
            "<p><a href=\"/board\">Bảng việc</a></p><form method=\"post\" action=\"/issue/save\">{csrf}{}<button>Lưu</button></form>{children}\
             <h3>Trao đổi</h3>{talk}<form method=\"post\" action=\"/issue/comment\">{csrf}<textarea name=\"text\" rows=\"3\" maxlength=\"8000\" required></textarea><button>Gửi</button></form>\
             <h3>Giao cho AI worker</h3><p class=\"hint\">Tạo task nháp cho worker; bạn duyệt nó ở trang Task AI trước khi chạy.</p>\
             <form method=\"post\" action=\"/issue/agent\">{csrf}<label class=\"field\">Thư mục được sửa (cách nhau bằng dấu cách)<input name=\"paths\" required></label><label class=\"field\">Tối đa phút<input name=\"minutes\" value=\"60\"></label><label>PIN <input type=\"password\" name=\"pin\" required></label> <button>Tạo task nháp</button></form>\
             <h3>Lịch sử</h3><table><tr><th>Giờ (UTC)</th><th>Ai</th><th>Trường</th><th>Cũ</th><th>Mới</th></tr>{log}</table>",
            fields(Some(&issue))
        );
        page(200, &format!("{} {}", issue.key(), issue.title), Some(s), "console", &body)
    }

    pub(super) fn issue_post(&self, s: &Session, route: &str, form: &[(String, String)]) -> Response {
        let f = |k: &str| Request::param(form, k).unwrap_or("");
        let id = f("id");
        if route == "/issue/agent" {
            if let Err(r) = self.pin_ok(s, form, "issue.agent", id) {
                return r;
            }
        }
        let done = Tracker::open(&self.root).and_then(|t| -> Result<String, String> {
            let given: Vec<(&str, &str)> = crate::tracker::FIELDS.iter().filter_map(|name| Request::param(form, name).map(|v| (*name, v))).collect();
            if route == "/issue/save" && id.is_empty() {
                return Ok(format!("/issue?id=T-{}", t.create(&given, &s.user)?));
            }
            let num = parse_key(id)?;
            match route {
                "/issue/save" => {
                    t.update(num, &given, &s.user)?;
                }
                "/issue/move" => {
                    t.update(num, &[("status", f("status"))], &s.user)?;
                    return Ok("/board".into());
                }
                "/issue/comment" => t.comment(num, &f("text").replace("\r\n", "\n"), &s.user)?,
                _ => {
                    let issue = t.get(num)?;
                    let paths: Vec<Json> = f("paths").split_whitespace().map(Json::from).collect();
                    // a new id each time, so an issue can be handed out again after a task ended
                    let task = format!("{}-{}", issue.key(), random_hex(2));
                    let plan = Json::obj([(
                        "tasks",
                        Json::Arr(vec![Json::obj([
                            ("id", task.as_str().into()),
                            ("req", issue.key().as_str().into()),
                            ("title", issue.title.as_str().into()),
                            ("paths", Json::Arr(paths)),
                            ("budget_minutes", f("minutes").parse::<i64>().unwrap_or(60).into()),
                        ])]),
                    )]);
                    crate::agents::Fleet::open(&self.root, crate::agents::Config::load(&self.root)?)?.plan_import(&plan, &s.user)?;
                    t.comment(num, &format!("Đã tạo task nháp {task} cho AI worker."), &s.user)?;
                    return Ok("/tasks".into());
                }
            }
            Ok(format!("/issue?id=T-{num}"))
        });
        match done {
            Ok(to) => {
                self.audit(&s.user, &format!("issue{}", route.trim_start_matches("/issue").replace('/', ".")), id, true, "");
                Response::redirect(&to)
            }
            Err(e) => {
                self.audit(&s.user, "issue.change", id, false, &e);
                self.problem(s, &e)
            }
        }
    }

    // --- wiki ------------------------------------------------------------------------------------

    pub(super) fn kb_search_box(&self, query: &str) -> String {
        let mut out = format!("<form method=\"get\" action=\"/kb\"><label>Tìm <input name=\"q\" value=\"{}\" maxlength=\"200\"></label> <button>Tìm</button></form>", escape(query));
        if query.trim().is_empty() {
            return out;
        }
        let hits = Hub::open(&self.root).and_then(|hub| hub.search("kb", query, 30, false));
        match hits {
            Ok(hits) => {
                let list: String = hits.iter().map(|h| format!("<li><a href=\"/kb/page?path={}\">{}</a><br><span class=\"hint\">{}</span></li>", url_encode(&h.id), escape(&h.title), escape(&h.snippet))).collect();
                out.push_str(&format!("<h3>{} kết quả</h3><ul>{list}</ul>", hits.len()));
            }
            Err(e) => out.push_str(&format!("<p class=\"error\">{}</p>", escape(&e.to_string()))),
        }
        out
    }

    /// Pages that link to `path`, and the commits that changed it.
    pub(super) fn kb_extras(&self, path: &str) -> String {
        let name = path.rsplit('/').next().unwrap_or(path);
        let mut pages = Vec::new();
        self.pages(&self.kb_dir(), "", &mut pages, 6);
        pages.sort();
        let back: String = pages
            .iter()
            .filter(|p| *p != path && self.read_page(p, false).is_ok_and(|t| t.contains(&format!("]({path})")) || t.contains(&format!("/{name})")) || t.contains(&format!("]({name})"))))
            .map(|p| format!("<li><a href=\"/kb/page?path={}\">{}</a></li>", url_encode(p), escape(p)))
            .collect();
        let back = if back.is_empty() { String::new() } else { format!("<h3>Trang liên kết tới đây</h3><ul>{back}</ul>") };
        let history: String = kbgit::repo_path(&self.root, &self.kb_dir().join(path))
            .map(|p| kbgit::history(&self.root, &p, 20))
            .unwrap_or_default()
            .iter()
            .map(|line| format!("<li>{}</li>", escape(line)))
            .collect();
        let history = if history.is_empty() { String::new() } else { format!("<h3>Lịch sử</h3><ul>{history}</ul>") };
        back + &history
    }
}
