//! Console pages of the worker hub (docs/design/ai-sdlc-workers.md section 6): Workers, Tasks, Questions,
//! Reports, Budget. What a person decides here (approve a plan, unblock, merge, stop) asks for the PIN again;
//! answering a question and changing a priority need only the session.
use super::*;
use crate::agents::{Config, Fleet};

fn status_class(s: &str) -> &'static str {
    match s {
        "Blocked" | "Failed" => "deny",
        _ => "",
    }
}

fn pin_form(action: &str, csrf: &str, fields: &[(&str, &str)], label: &str, danger: bool) -> String {
    let hidden: String = fields.iter().map(|(k, v)| format!("<input type=\"hidden\" name=\"{}\" value=\"{}\">", escape(k), escape(v))).collect();
    format!(
        "<form method=\"post\" action=\"{action}\"><input type=\"hidden\" name=\"csrf\" value=\"{}\">{hidden}<input type=\"password\" name=\"pin\" placeholder=\"PIN\" required><button{}>{}</button></form>",
        escape(csrf),
        if danger { " class=\"danger\"" } else { "" },
        escape(label)
    )
}

fn when(ts: i64) -> String {
    if ts <= 0 {
        "-".into()
    } else {
        crate::clock::format_utc(ts, 0).replace('T', " ").trim_end_matches(".000Z").to_string()
    }
}

impl App {
    fn fleet(&self) -> Result<Fleet, String> {
        Fleet::open(&self.root, Config::load(&self.root)?)
    }

    pub(super) fn workers_page(&self, s: &Session) -> Response {
        let f = match self.fleet() {
            Ok(f) => f,
            Err(e) => return page(500, "Lỗi", Some(s), "console", &format!("<p>{}</p>", escape(&e))),
        };
        let mut rows = String::new();
        for a in f.agents().unwrap_or_default() {
            let t = |i: usize| escape(a[i].as_str().unwrap_or(""));
            let id = a[0].as_str().unwrap_or("");
            let hold = match a[6].as_str() {
                _ if id.starts_with("leader") => String::new(),
                Some("pause") => pin_form("/agents/wrun", &s.csrf, &[("id", id)], "Cho chạy", false),
                Some("stop") => String::new(),
                _ => pin_form("/agents/wpause", &s.csrf, &[("id", id)], "Tạm dừng", false),
            };
            let stop = if id.starts_with("leader") || a[6].as_str() == Some("stop") { String::new() } else { format!("{hold}{}", pin_form("/agents/stop", &s.csrf, &[("id", id)], "Dừng", true)) };
            rows.push_str(&format!("<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{} / {}</td><td>{}</td><td>{}</td><td>{}</td></tr>", t(0), t(1), t(2), t(3), t(4), t(5), t(6), when(a[7].as_i64().unwrap_or(0)), a[8].as_i64().unwrap_or(0), stop));
        }
        let stopped = f.stopped().unwrap_or(false);
        let pause = if f.paused().unwrap_or(false) {
            format!("<p class=\"error\">Đang tạm dừng: worker đang chạy làm nốt task, không task mới nào bắt đầu.</p>{}", pin_form("/agents/unpause", &s.csrf, &[], "Bỏ tạm dừng", false))
        } else {
            pin_form("/agents/pause", &s.csrf, &[], "Tạm dừng (không kill)", false)
        };
        let all = if stopped {
            format!("<p class=\"error\">Đã dừng tất cả: không worker nào được nhận task.</p>{}", pin_form("/agents/resume", &s.csrf, &[], "Chạy tiếp", false))
        } else {
            pin_form("/agents/stopall", &s.csrf, &[], "Dừng tất cả", true)
        };
        let table = if rows.is_empty() { ui::empty("Chưa có worker nào", "Worker hiện ở đây khi bạn chạy <code>aisdlc agents run</code> trong thư mục project.") } else { format!("<table><tr><th>Mã</th><th>Vai</th><th>Tool</th><th>Model</th><th>Task</th><th>Trạng thái / lệnh</th><th>Heartbeat</th><th>Lượt</th><th></th></tr>{rows}</table><p class=\"hint\">Lệnh dừng có hiệu lực ở vòng kiểm tra kế tiếp của <code>aisdlc agents run</code> (mỗi giây).</p>") };
        let body = format!("<div class=\"actions\">{all}{pause}</div>{table}");
        page(200, "Worker", Some(s), "console", &body)
    }

    pub(super) fn tasks_page(&self, s: &Session) -> Response {
        let f = match self.fleet() {
            Ok(f) => f,
            Err(e) => return page(500, "Lỗi", Some(s), "console", &format!("<p>{}</p>", escape(&e))),
        };
        let mut rows = String::new();
        let mut reqs: Vec<String> = Vec::new();
        for t in f.tasks().unwrap_or_default() {
            if t.status == "ReadyForHumanReview" && !reqs.contains(&t.req) {
                reqs.push(t.req.clone());
            }
            let actions = match t.status.as_str() {
                "Draft" => format!("<p class=\"hint\">Chạy tối đa {} phút</p>{}", t.budget_minutes, pin_form("/tasks/approve", &s.csrf, &[("id", &t.id), ("seen", &f.seen(&t))], "Duyệt plan", false)),
                "InReview" if t.kind == "spec" => {
                    // the plain text, every line of it: the next worker reads this, not a rendered page
                    let spec = f.spec_at(&t.commit_sha, &t.req).unwrap_or_default();
                    format!("<details><summary>Đọc spec</summary><pre class=\"wrap\">{}</pre></details>{}", escape(&spec), pin_form("/tasks/approve", &s.csrf, &[("id", &t.id), ("seen", &f.seen(&t))], "Duyệt spec", false))
                }
                "Blocked" => pin_form("/tasks/unblock", &s.csrf, &[("id", &t.id)], "Đưa về Ready", false),
                _ => String::new(),
            };
            let back = if f.can_send_back(&t) {
                format!("<form method=\"post\" action=\"/tasks/reject\"><input type=\"hidden\" name=\"csrf\" value=\"{}\"><input type=\"hidden\" name=\"id\" value=\"{}\"><textarea name=\"reason\" rows=\"2\" placeholder=\"Cần sửa gì\" required></textarea><input type=\"password\" name=\"pin\" placeholder=\"PIN\" required><button>Trả lại</button></form>", escape(&s.csrf), escape(&t.id))
            } else {
                String::new()
            };
            let prio = format!("<form method=\"post\" action=\"/tasks/priority\"><input type=\"hidden\" name=\"csrf\" value=\"{}\"><input type=\"hidden\" name=\"id\" value=\"{}\"><input name=\"priority\" size=\"2\" value=\"{}\"><button>Đổi</button></form>", escape(&s.csrf), escape(&t.id), t.priority);
            let evidence = f.evidence(&t.id).unwrap_or_default();
            let ev = evidence.iter().map(|e| format!("{} {} {}", escape(&e.check), escape(&e.result), escape(&e.commit.chars().take(8).collect::<String>()))).collect::<Vec<_>>().join("<br>");
            rows.push_str(&format!(
                "<tr class=\"{}\"><td>{}<br><span class=\"hint\">{} · {}</span></td><td><span class=\"tag\">{}</span></td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{ev}</td><td>{prio}{actions}{back}</td></tr>",
                status_class(&t.status),
                escape(&t.id),
                escape(&t.req),
                escape(&t.kind),
                escape(&t.status),
                escape(&t.title),
                escape(&t.paths.join(", ")),
                escape(&t.depends.join(", ")),
                escape(&format!("{} {}", t.role, t.tool)),
                escape(&t.branch)
            ));
        }
        let merge: String = reqs.iter().map(|r| format!("<p>Yêu cầu <code>{}</code>: nhánh đã push, chờ người merge. {}</p>", escape(r), pin_form("/tasks/merged", &s.csrf, &[("req", r)], "Đã merge MR", false))).collect();
        let table = if rows.is_empty() { ui::empty("Chưa có task nào", "Mở một việc ở <a href=\"/board\">Bảng việc</a> rồi bấm Tạo task nháp để giao cho AI.") } else { format!("<table><tr><th>Mã</th><th>Trạng thái</th><th>Tên</th><th>Phạm vi</th><th>Phụ thuộc</th><th>Vai và tool</th><th>Nhánh</th><th>Evidence</th><th></th></tr>{rows}</table>") };
        let body = format!("{merge}{table}");
        page(200, "Task", Some(s), "console", &body)
    }

    pub(super) fn questions_page(&self, s: &Session) -> Response {
        let f = match self.fleet() {
            Ok(f) => f,
            Err(e) => return page(500, "Lỗi", Some(s), "console", &format!("<p>{}</p>", escape(&e))),
        };
        let mut out = String::new();
        let open = f.human_open_questions().unwrap_or_default();
        if open.is_empty() {
            out.push_str(&ui::empty("Không có câu hỏi nào đang chờ", "Khi worker không tự quyết được, câu hỏi hiện ở đây."));
        }
        for q in open {
            let mut thread = String::new();
            for t in f.thread(q.thread).unwrap_or_default().iter().filter(|t| t.id != q.id) {
                thread.push_str(&format!("<li>#{} {} → {}: {}{}</li>", t.id, escape(&t.from), escape(&t.to), escape(&t.text), if t.answer.is_empty() { String::new() } else { format!("<br><em>trả lời ({}): {}</em>", escape(&t.answered_by), escape(&t.answer)) }));
            }
            out.push_str(&format!(
                "<div class=\"card\"><p><strong>#{}</strong> về task <code>{}</code>, từ {}</p><p>{}</p><p class=\"hint\">refs: {}</p>{}<form method=\"post\" action=\"/questions/answer\"><input type=\"hidden\" name=\"csrf\" value=\"{}\"><input type=\"hidden\" name=\"id\" value=\"{}\"><textarea name=\"text\" rows=\"3\" required></textarea><button>Trả lời</button></form></div>",
                q.id,
                escape(&q.task),
                escape(&q.from),
                escape(&q.text),
                escape(&q.refs.replace('\n', ", ")),
                if thread.is_empty() { String::new() } else { format!("<ul>{thread}</ul>") },
                escape(&s.csrf),
                q.id
            ));
        }
        out.push_str("<p class=\"hint\">Trả lời xong thì vào trang Task, đưa task <code>Blocked</code> về <code>Ready</code> (hỏi PIN).</p>");
        page(200, "Câu hỏi", Some(s), "console", &out)
    }

    pub(super) fn reports_page(&self, s: &Session) -> Response {
        let f = match self.fleet() {
            Ok(f) => f,
            Err(e) => return page(500, "Lỗi", Some(s), "console", &format!("<p>{}</p>", escape(&e))),
        };
        let mut out = String::from("<p class=\"hint\">Lưu trong database của hub, không nằm trong git.</p>");
        let reports = f.reports(30).unwrap_or_default();
        if reports.is_empty() {
            out.push_str(&ui::empty("Chưa có báo cáo", "Leader viết báo cáo khi các worker đang chạy."));
        }
        for r in reports {
            out.push_str(&format!("<div class=\"card\"><p class=\"hint\">{} · {} · {} · {}</p><article>{}</article></div>", escape(&r.day), escape(&r.kind), escape(&r.author), when(r.ts), render(&r.body)));
        }
        page(200, "Báo cáo", Some(s), "console", &out)
    }

    pub(super) fn budget_page(&self, s: &Session) -> Response {
        let f = match self.fleet() {
            Ok(f) => f,
            Err(e) => return page(500, "Lỗi", Some(s), "console", &format!("<p>{}</p>", escape(&e))),
        };
        let now = f.now();
        let rows = f
            .q("SELECT task, count(*), sum(CASE WHEN ended > 0 THEN ended - started ELSE ?1 - started END), sum(CASE WHEN status = 'timeout' THEN 1 ELSE 0 END) FROM run GROUP BY task ORDER BY task", &[now.into()])
            .unwrap_or_default();
        let mut body = String::from("<table><tr><th>Task</th><th>Số lượt chạy</th><th>Phút</th><th>Quá giờ</th><th>Giới hạn (phút)</th></tr>");
        for r in rows {
            let id = r[0].as_str().unwrap_or("");
            let limit = f.task(id).map(|t| t.budget_minutes).unwrap_or(0);
            body.push_str(&format!("<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>", escape(id), r[1].as_i64().unwrap_or(0), r[2].as_i64().unwrap_or(0) / 60, r[3].as_i64().unwrap_or(0), limit));
        }
        if body.ends_with("</th></tr>") {
            body = ui::empty("Chưa có lượt chạy nào", "Cột Giới hạn (phút) lấy từ <code>budget_minutes</code> của mỗi task.");
        } else {
            body.push_str("</table>");
        }
        body.push_str("<p class=\"hint\">Chi phí tiền (token) chưa được thu: cần tool AI báo lại. Giới hạn đặt trong plan (<code>budget_minutes</code>).</p>");
        page(200, "Ngân sách", Some(s), "console", &body)
    }

    /// POST handlers. `Some(response)` when the route is one of these.
    pub(super) fn agents_post(&self, req: &Request, form: &[(String, String)], s: &Session) -> Option<Response> {
        let f = |k: &str| Request::param(form, k).unwrap_or("");
        let route = req.path.as_str();
        let sensitive = ["/agents/stop", "/agents/stopall", "/agents/resume", "/agents/pause", "/agents/unpause", "/agents/wpause", "/agents/wrun", "/tasks/approve", "/tasks/reject", "/tasks/unblock", "/tasks/merged"];
        if !(sensitive.contains(&route) || ["/tasks/priority", "/questions/answer"].contains(&route)) {
            return None;
        }
        if sensitive.contains(&route) {
            if let Err(r) = self.pin_ok(s, form, &format!("agents{route}"), f("id")) {
                return Some(r);
            }
        }
        let fleet = match self.fleet() {
            Ok(x) => x,
            Err(e) => return Some(page(500, "Lỗi", Some(s), "console", &format!("<p>{}</p>", escape(&e)))),
        };
        let user = s.user.as_str();
        let (result, back) = match route {
            "/agents/stop" => (fleet.agent_control(f("id"), "stop", user), "/workers"),
            "/agents/stopall" => (fleet.set_stopped(true, user), "/workers"),
            "/agents/resume" => (fleet.set_stopped(false, user), "/workers"),
            "/agents/wpause" => (fleet.agent_control(f("id"), "pause", user), "/workers"),
            "/agents/wrun" => (fleet.agent_control(f("id"), "run", user), "/workers"),
            "/agents/pause" => (fleet.set_paused(true, user), "/workers"),
            "/agents/unpause" => (fleet.set_paused(false, user), "/workers"),
            "/tasks/approve" => {
                let done = fleet.task_approve_seen(f("id"), f("seen"), user);
                if let (Ok(()), Some(plan)) = (&done, fleet.plan_after(f("id"))) {
                    let _ = fleet.start(&plan, user); // refused outside working hours: the leader assigns it later
                }
                (done, "/tasks")
            }
            "/tasks/reject" => {
                let done = fleet.send_back(f("id"), f("reason"), user);
                if done.is_ok() {
                    let _ = fleet.start(f("id"), user);
                }
                (done, "/tasks")
            }
            "/tasks/unblock" => (fleet.unblock(f("id"), user), "/tasks"),
            "/tasks/merged" => (fleet.merge_done(f("req"), user).map(|_| ()), "/tasks"),
            "/tasks/priority" => (f("priority").parse::<i64>().map_err(|_| "priority is a number from 1 to 9".to_string()).and_then(|p| fleet.task_priority(f("id"), p, user)), "/tasks"),
            _ => (f("id").parse::<i64>().map_err(|_| "bad question id".to_string()).and_then(|id| fleet.human_answer(id, f("text"), user)), "/questions"),
        };
        Some(match result {
            Ok(()) => Response::redirect(back),
            Err(e) => page(400, "Không làm được", Some(s), "console", &format!("<p>{}</p>", escape(&e))),
        })
    }
}
