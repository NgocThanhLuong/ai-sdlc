//! The overview page: headline numbers, three small charts drawn as inline SVG (no script, no inline style)
//! and what was touched last. Every figure is read from the project; looking creates nothing.
use super::*;
use crate::tracker::{Filter, Issue, Tracker, STATUSES};
use ui::{icon, tile, BANNER_END};

const DAYS: i64 = 14;
const STATUS_NAMES: [&str; 5] = ["Backlog", "Cần làm", "Đang làm", "Chờ review", "Xong"];

/// Width of a bar as a percentage of the longest one; a value that exists is never invisible.
fn share(n: usize, max: usize) -> usize {
    match n {
        0 => 0,
        _ => (n * 100 / max.max(1)).max(3),
    }
}

/// Horizontal bars of one measure: the label links, the value stands at the end, the title is the tooltip.
fn bars(rows: &[(String, String, usize)], unit: &str) -> String {
    let max = rows.iter().map(|r| r.2).max().unwrap_or(0);
    let rows: String = rows
        .iter()
        .map(|(label, href, n)| {
            let w = share(*n, max);
            let fill = if w == 0 { String::new() } else { format!("<rect class=\"fill\" width=\"{w}%\" height=\"10\" rx=\"4\"/><rect class=\"fill\" width=\"4\" height=\"10\"/>") };
            format!("<a class=\"bar-row\" href=\"{href}\" title=\"{label}: {n} {unit}\"><span>{label}</span><svg width=\"100%\" height=\"10\" aria-hidden=\"true\"><rect class=\"track\" width=\"100%\" height=\"10\" rx=\"4\"/>{fill}</svg><b>{n}</b></a>")
        })
        .collect();
    format!("<div class=\"bars\">{rows}</div>")
}

/// One column a day, oldest first; only the highest day and today carry their number.
fn columns(days: &[(String, usize)]) -> String {
    const H: usize = 96;
    let max = days.iter().map(|d| d.1).max().unwrap_or(0);
    let peak = days.iter().position(|d| d.1 == max && max > 0);
    let cols: String = days
        .iter()
        .enumerate()
        .map(|(i, (day, n))| {
            let h = if *n == 0 { 0 } else { (n * H / max.max(1)).max(3) };
            let fill = if h == 0 {
                format!("<rect class=\"track\" x=\"0\" y=\"{}\" width=\"16\" height=\"2\"/>", H - 2)
            } else {
                format!("<rect class=\"fill\" x=\"0\" y=\"{}\" width=\"16\" height=\"{h}\" rx=\"4\"/><rect class=\"fill\" x=\"0\" y=\"{}\" width=\"16\" height=\"{}\"/>", H - h, H - h.min(4), h.min(4))
            };
            let label = if *n > 0 && (Some(i) == peak || i + 1 == days.len()) { n.to_string() } else { String::new() };
            format!("<div class=\"col\" title=\"{day}: {n} thao tác\"><em>{label}</em><svg width=\"16\" height=\"{H}\" aria-hidden=\"true\">{fill}</svg><span>{}</span></div>", day.get(8..10).unwrap_or(day))
        })
        .collect();
    format!("<div class=\"cols\">{cols}</div>")
}

fn card(title: &str, note: &str, body: &str) -> String {
    format!("<section class=\"panel chart\"><header><h2>{title}</h2><p>{note}</p></header>{body}</section>")
}

impl App {
    /// Actions written to the audit log on each of the last `DAYS` days, oldest first.
    fn activity(&self) -> Vec<(String, usize)> {
        let mut days: Vec<(String, usize)> = (0..DAYS).rev().map(|back| (crate::logs::ago(back * 86_400).chars().take(10).collect(), 0)).collect();
        let path = self.home.join("audit.db");
        if !path.is_file() {
            return days;
        }
        let rows = crate::sqlite::Db::open(&path).and_then(|db| db.query("SELECT substr(ts,1,10), COUNT(*) FROM audit GROUP BY 1 ORDER BY 1 DESC LIMIT 40", &[]));
        for row in rows.unwrap_or_default() {
            let (day, n) = (row[0].as_str().unwrap_or(""), row[1].as_i64().unwrap_or(0));
            if let Some(slot) = days.iter_mut().find(|d| d.0 == day) {
                slot.1 = n.max(0) as usize;
            }
        }
        days
    }

    /// (when, who, what, on what, allowed?) of the newest audit rows.
    fn latest(&self) -> Vec<[String; 5]> {
        let path = self.home.join("audit.db");
        if !path.is_file() {
            return Vec::new();
        }
        let rows = crate::sqlite::Db::open(&path).and_then(|db| db.query("SELECT ts, actor, action, target, decision FROM audit ORDER BY id DESC LIMIT 6", &[]));
        rows.unwrap_or_default().iter().map(|r| [0, 1, 2, 3, 4].map(|i| r[i].as_str().unwrap_or("").to_string())).collect()
    }

    pub(super) fn overview(&self, s: &Session) -> Response {
        let (mut lessons, mut pages, mut incidents) = (0, 0, 0);
        if let Ok(hub) = Hub::open(&self.root) {
            let _ = hub.refresh();
            (lessons, pages, incidents) = (hub.count("lesson").unwrap_or(0), hub.count("kb").unwrap_or(0), hub.incidents().unwrap_or(0));
        }
        // read only when there is a board already: looking at this page creates nothing
        let issues: Vec<Issue> = if data_dir(&self.root).join("tracker.db").is_file() {
            Tracker::open(&self.root).and_then(|t| t.list(&Filter::default())).unwrap_or_default()
        } else {
            Vec::new()
        };
        let mut open: Vec<&Issue> = issues.iter().filter(|i| i.status != "done").collect();
        open.sort_by_key(|i| (i.priority, i.num));

        let stat = |href: &str, tint: usize, ico: &str, n: String, label: &str| format!("<a class=\"stat\" href=\"{href}\">{}<span><b>{n}</b><small>{label}</small></span></a>", tile(ico, tint));
        let stats = [
            stat("/board", 1, "board", open.len().to_string(), "việc đang mở"),
            stat("/tools", 5, "tools", self.catalog_size().to_string(), "công cụ trên web"),
            stat("/tools", 2, "worker", crate::mcp::tool_count().to_string(), "tool cho AI (MCP)"),
            stat("/kb", 3, "book", pages.to_string(), "trang tri thức"),
            stat("/lessons", 4, "lesson", lessons.to_string(), "bài học"),
            stat("/lessons", 6, "warning", incidents.to_string(), "lỗi đã ghi"),
        ]
        .concat();

        let by_status: Vec<(String, String, usize)> = STATUSES.iter().zip(STATUS_NAMES).map(|(id, name)| (name.to_string(), "/board".to_string(), issues.iter().filter(|i| i.status == *id).count())).collect();
        let by_group: Vec<(String, String, usize)> = self.group_sizes().into_iter().map(|(id, name, n)| (name.to_string(), format!("/tools#{id}"), n)).collect();
        let status_chart = if issues.is_empty() {
            ui::empty("Chưa có việc nào", "Ghi việc đầu tiên ở <a href=\"/issue/new\">Việc mới</a>.")
        } else {
            bars(&by_status, "việc")
        };
        let charts = card("Việc theo trạng thái", "Đếm trên bảng việc của project", &status_chart)
            + &card("Hoạt động 14 ngày", "Số dòng audit mỗi ngày (giờ UTC), tính cả máy", &columns(&self.activity()));
        let groups = card("Công cụ theo nhóm", "Bấm một nhóm để mở", &bars(&by_group, "công cụ"));

        let next: String = open
            .iter()
            .take(5)
            .map(|i| format!("<li><a href=\"/issue?id={key}\">{key}</a><span class=\"pill p{p}\">P{p}</span><span class=\"grow\">{}</span></li>", escape(&i.title), key = i.key(), p = i.priority))
            .collect();
        let next = if next.is_empty() { ui::empty("Không còn việc nào mở", "Mọi thứ trên bảng đã xong.") } else { format!("<ul class=\"feed\">{next}</ul>") };
        let done: String = self
            .latest()
            .iter()
            .map(|[ts, who, action, target, decision]| {
                let dot = if decision == "allow" { "ok" } else { "no" };
                format!("<li><i class=\"dot {dot}\" title=\"{}\"></i><span class=\"grow\"><b>{}</b> {}<small>{}</small></span><time>{}</time></li>", escape(decision), escape(action), escape(target), escape(who), escape(ts.get(11..16).unwrap_or("")))
            })
            .collect();
        let done = if done.is_empty() { ui::empty("Chưa có hoạt động", "Mỗi thao tác sẽ hiện ở đây.") } else { format!("<ul class=\"feed\">{done}</ul>") };
        let lists = card("Việc nên làm tiếp", "Việc đang mở, gấp nhất ở trên", &next) + &card("Vừa diễn ra", "Sáu dòng audit mới nhất, giờ UTC", &done);

        let quick = |href: &str, tint: usize, ico: &str, title: &str, what: &str| format!("<a class=\"card quick\" href=\"{href}\">{}<b>{title}</b><span class=\"hint\">{what}</span></a>", tile(ico, tint));
        let start = [
            quick("/issue/new", 1, "plus", "Ghi một việc mới", "Lỗi cần sửa, tính năng cần làm; sau đó có thể giao cho AI."),
            quick("/tools", 5, "tools", "Mở kho công cụ", "Git, API, database, hạ tầng, bảo mật, dữ liệu…"),
            quick("/services", 2, "service", "Bật mock hoặc mail giả", "Thử ứng dụng khi chưa có hệ thật."),
            quick("/kb/new", 3, "book", "Viết trang tri thức", "Quyết định kiến trúc, runbook, biên bản, hướng dẫn."),
        ]
        .concat();

        let project = self.root.file_name().map_or_else(|| self.root.display().to_string(), |n| n.to_string_lossy().into_owned());
        let (chain, intact) = self.chain_status();
        let body = format!(
            "<section class=\"hero\"><div><p class=\"eyebrow\">Project đang mở</p><h2>{}</h2><code>{}</code></div><div class=\"health {}\">{}<span><small>Chuỗi audit</small>{chain}</span></div></section>\
             {BANNER_END}<div class=\"stats\">{stats}</div><div class=\"pair\">{charts}</div><div class=\"pair\">{lists}</div><div class=\"wide\">{groups}</div><h2>Bắt đầu từ đâu</h2><div class=\"grid\">{start}</div>\
             <section class=\"panel danger-zone\">{}<div><h2>Dừng khẩn cấp</h2><p>Thu hồi mọi token đã cấp cho AI (khóa ký đổi ngay), dùng khi nghi worker làm sai hoặc token bị lộ. Không xóa dữ liệu nào; muốn chạy lại thì cấp token mới.</p></div>\
             <form method=\"post\" action=\"/stop\"><input type=\"hidden\" name=\"csrf\" value=\"{}\"><input type=\"password\" name=\"pin\" placeholder=\"PIN\" aria-label=\"PIN\"><button class=\"danger\">Thu hồi token</button></form></section>",
            escape(&project),
            escape(&self.root.display().to_string()),
            if intact { "good" } else { "bad" },
            icon(if intact { "audit" } else { "warning" }),
            icon("warning"),
            escape(&s.csrf)
        );
        page(200, "Tổng quan", Some(s), self.nav(), &body)
    }
}

#[test]
fn a_bar_that_stands_for_something_is_visible_and_the_longest_fills_the_row() {
    assert_eq!((share(0, 10), share(1, 1000), share(10, 10), share(5, 10)), (0, 3, 100, 50));
}
