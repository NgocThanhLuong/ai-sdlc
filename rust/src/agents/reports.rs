//! Scheduler and reports (docs/design/ai-sdlc-workers.md section 5). `tick` is the heartbeat of the hub: it
//! gives tasks back when a worker died, moves unanswered questions up, and posts the day plan, the hourly
//! report and the day report from the hub's own data, so a report exists even when the leader is down.
//! Reports are rows in the hub database, never commits.
use super::Fleet;

#[derive(Debug, Default, PartialEq)]
pub struct Tick {
    pub expired: Vec<String>,
    pub escalated: usize,
    pub reports: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub id: i64,
    pub kind: String,
    pub author: String,
    pub day: String,
    pub ts: i64,
    pub body: String,
}

impl Fleet {
    /// A task whose lease ran out goes back to `Ready`; its branch stays, so the next worker continues from it.
    pub(crate) fn expire_leases(&self) -> Result<Vec<String>, String> {
        let now = self.now();
        let rows = self.q("SELECT id, assignee FROM task WHERE status = 'Claimed' AND lease_expires < ?1", &[now.into()])?;
        let mut out = Vec::new();
        for r in rows {
            let (id, who) = (r[0].as_str().unwrap_or("").to_string(), r[1].as_str().unwrap_or("").to_string());
            self.x("UPDATE task SET status = 'Ready', assignee = '', lease_expires = 0, updated = ?1 WHERE id = ?2", &[now.into(), id.as_str().into()])?;
            self.x("UPDATE agent SET task = '', status = 'lost' WHERE id = ?1", &[who.as_str().into()])?;
            self.x("UPDATE run SET status = 'crash', ended = ?1 WHERE task = ?2 AND status = 'running'", &[now.into(), id.as_str().into()])?;
            self.event(&id, "lease.expired", &who);
            self.audit("hub", "lease.expired", &id, true, &who);
            out.push(id);
        }
        Ok(out)
    }

    pub fn tick(&self) -> Result<Tick, String> {
        let mut t = Tick::default();
        self.tx(|f| {
            t.expired = f.expire_leases()?;
            t.escalated = f.escalate_questions()?;
            Ok(())
        })?;
        let now = self.now();
        let s = &self.cfg.schedule;
        let day = s.date(now);
        let seen = |kind: &str, extra: &str| -> Result<bool, String> { Ok(self.q(&format!("SELECT count(*) FROM report WHERE kind = ?1 AND day = ?2 {extra}"), &[kind.into(), day.as_str().into()])?[0][0].as_i64().unwrap_or(0) > 0) };
        if s.day_started(now) && !s.day_over(now) && !seen("plan", "")? {
            self.report_insert("plan", "hub", &self.plan_body()?, 0)?;
            t.reports.push("plan".into());
        }
        let slot = s.slot(now);
        if s.is_working(now) && !seen("hourly", &format!("AND slot = {slot}"))? {
            self.report_insert("hourly", "hub", &self.summary("Hourly report")?, slot)?;
            t.reports.push("hourly".into());
        }
        if s.day_over(now) && !seen("daily", "")? {
            self.report_insert("daily", "hub", &self.summary("Day report")?, 0)?;
            t.reports.push("daily".into());
        }
        Ok(t)
    }

    fn report_insert(&self, kind: &str, author: &str, body: &str, slot: i64) -> Result<i64, String> {
        let now = self.now();
        self.x("INSERT INTO report (kind, author, day, slot, body, ts) VALUES (?1,?2,?3,?4,?5,?6)", &[kind.into(), author.into(), self.cfg.schedule.date(now).into(), slot.into(), body.chars().take(20_000).collect::<String>().into(), now.into()])?;
        self.audit(author, "report.post", kind, true, "");
        Ok(self.db.last_insert_rowid())
    }

    /// The leader writes a report; the hub only checks the kind.
    pub fn report_post(&self, author: &str, kind: &str, body: &str) -> Result<i64, String> {
        if !["plan", "hourly", "daily"].contains(&kind) {
            return self.deny(author, "report.post", kind, format!("kind '{kind}' is not plan, hourly or daily"));
        }
        if body.trim().is_empty() {
            return self.deny(author, "report.post", kind, "a report has a body".into());
        }
        let slot = if kind == "hourly" { self.cfg.schedule.slot(self.now()) } else { 0 };
        self.report_insert(kind, author, body, slot)
    }

    pub fn reports(&self, limit: usize) -> Result<Vec<Report>, String> {
        Ok(self.q("SELECT id, kind, author, day, ts, body FROM report ORDER BY id DESC LIMIT ?1", &[(limit as i64).into()])?.iter().map(|r| Report { id: r[0].as_i64().unwrap_or(0), kind: r[1].as_str().unwrap_or("").into(), author: r[2].as_str().unwrap_or("").into(), day: r[3].as_str().unwrap_or("").into(), ts: r[4].as_i64().unwrap_or(0), body: r[5].as_str().unwrap_or("").into() }).collect())
    }

    fn plan_body(&self) -> Result<String, String> {
        let ready: Vec<_> = self.tasks()?.into_iter().filter(|t| t.status == "Ready" || t.status == "ChangesRequested").collect();
        let mut out = format!("# Day plan {}\n\nTasks ready to assign, most urgent first:\n", self.cfg.schedule.date(self.now()));
        if ready.is_empty() {
            out.push_str("\n- none\n");
        }
        for t in ready {
            out.push_str(&format!("- [{}] {} (priority {}, {}, paths: {})\n", t.id, t.title, t.priority, t.status, t.paths.join(", ")));
        }
        Ok(out)
    }

    /// Task counts, what is blocked, who waits for a person, and the time spent: from the data, not from a model.
    pub fn summary(&self, title: &str) -> Result<String, String> {
        let tasks = self.tasks()?;
        let mut out = format!("# {title} {}\n\n", crate::clock::format_utc(self.now(), 0));
        for status in ["Draft", "Ready", "Assigned", "Claimed", "InReview", "ChangesRequested", "Verified", "Integrated", "ReadyForHumanReview", "Done", "Blocked", "Failed"] {
            let n = tasks.iter().filter(|t| t.status == status && t.kind != "review").count();
            if n > 0 {
                out.push_str(&format!("- {status}: {n}\n"));
            }
        }
        let doing: Vec<_> = tasks.iter().filter(|t| t.status == "Claimed").collect();
        if !doing.is_empty() {
            out.push_str("\nIn progress:\n");
            for t in doing {
                out.push_str(&format!("- {} by {} ({}): {}\n", t.id, t.assignee, t.tool, t.title));
            }
        }
        let blocked: Vec<_> = tasks.iter().filter(|t| t.status == "Blocked").collect();
        if !blocked.is_empty() {
            out.push_str("\nBlocked:\n");
            for t in blocked {
                out.push_str(&format!("- {}: {}\n", t.id, t.title));
            }
        }
        for t in tasks.iter().filter(|t| t.kind == "spec" && t.status == "InReview") {
            out.push_str(&format!("\nWaiting for a person to read the spec: {}\n", t.id));
        }
        let asks = self.human_open_questions()?;
        if !asks.is_empty() {
            out.push_str(&format!("\nWaiting for a person ({}):\n", asks.len()));
            for q in asks {
                out.push_str(&format!("- #{} on {}: {}\n", q.id, q.task, q.text.chars().take(120).collect::<String>()));
            }
        }
        let minutes = self.q("SELECT coalesce(sum(CASE WHEN ended > 0 THEN ended - started ELSE ?1 - started END), 0) FROM run", &[self.now().into()])?[0][0].as_i64().unwrap_or(0) / 60;
        out.push_str(&format!("\nWorker minutes so far: {minutes}\n"));
        Ok(out)
    }
}
