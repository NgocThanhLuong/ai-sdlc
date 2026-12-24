//! From a request to a plan (docs/design/ai-sdlc-workers.md): a person writes a request, a spec-writer turns
//! it into `specs/<REQ>/spec.md` on a branch of its own, a person approves that commit or sends it back, a
//! planner splits the approved commit into tasks, and a person approves each task. The two approvals are a
//! person's: no tool of an agent reaches them.
use super::{valid_id, Fleet, Task};
use crate::json::Json;

const MAX_REQUEST: usize = 20_000;
/// The part of a spec that is put into a handoff; the whole file is in git.
pub(super) const MAX_SPEC: usize = 60_000;
/// The longest run a planner may propose. PROVISIONAL: the owner decides the number.
const MAX_MINUTES: i64 = 480;
const MAX_PLAN: usize = 40;

pub(super) fn path_of(req: &str) -> String {
    format!("specs/{req}/spec.md")
}

/// What happened to a new `spec` or `plan` task: given to a tool at once, or left for the leader.
pub type Started = Result<Task, String>;

impl Fleet {
    pub(super) fn free_id(&self, base: &str) -> String {
        (1..).map(|n| if n == 1 { base.to_string() } else { format!("{base}-{n}") }).find(|id| self.q("SELECT 1 FROM task WHERE id = ?1 COLLATE NOCASE", &[id.as_str().into()]).is_ok_and(|r| r.is_empty())).unwrap_or_default()
    }

    fn new_ready(&self, base: &str, t: &Task) -> Result<String, String> {
        let id = self.free_id(base);
        if !valid_id(&t.req) || !valid_id(&id) {
            return Err(format!("'{}' is not a requirement id: letters, digits, '.', '_' or '-', at most 30", t.req));
        }
        if let Some(open) = self.tasks()?.iter().find(|o| o.req == t.req && o.kind == t.kind && o.status != "Done") {
            return Err(format!("'{}' ({}) is still open for {}", open.id, open.status, t.req));
        }
        let now = self.now();
        let paths = super::to_text(&t.paths);
        self.x(
            "INSERT INTO task (id, req, title, kind, status, tool, model, paths, plan_paths, depends, budget_minutes, commit_sha, spec_rev, priority, created, updated) VALUES (?1,?2,?3,?4,'Ready',?5,?6,?7,?7,'[]',60,?8,?8,1,?9,?9)",
            &[id.as_str().into(), t.req.as_str().into(), t.title.as_str().into(), t.kind.as_str().into(), t.tool.as_str().into(), t.model.as_str().into(), paths.into(), t.commit_sha.as_str().into(), now.into()],
        )?;
        self.event(&id, "created", &t.title);
        Ok(id)
    }

    /// Gives a `spec` or `plan` task to its tool. When a rule forbids it now (working hours, too many workers)
    /// the task stays and the leader assigns it later.
    pub fn start(&self, id: &str, who: &str) -> Started {
        let t = self.task(id)?;
        let role = if t.kind == "spec" { "spec-writer" } else { "planner" };
        self.task_assign(who, id, role, &t.tool, &t.model)
    }

    /// A person asks for something: the task of the spec-writer.
    pub fn spec_new(&self, req: &str, request: &str, tool: &str, model: &str, who: &str) -> Result<String, String> {
        if request.trim().is_empty() || request.len() > MAX_REQUEST {
            return Err(format!("a request has text, at most {MAX_REQUEST} bytes"));
        }
        if !crate::detect::scan(request).is_empty() {
            return Err("the request holds a credential: remove it, it would be sent to the AI tool".into());
        }
        let title: String = request.trim().lines().next().unwrap_or("").chars().take(200).collect();
        self.tx(|f| {
            let id = f.new_ready(&format!("SPEC-{req}"), &Task { req: req.into(), title: format!("Spec: {title}"), kind: "spec".into(), tool: tool.into(), model: model.into(), paths: vec![format!("specs/{req}")], ..Task::default() })?;
            f.x("INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = ?2", &[format!("request:{id}").into(), request.into()])?;
            f.audit(who, "spec.new", &id, true, &title);
            Ok(id)
        })
    }

    /// The text of the spec in `commit`.
    pub fn spec_at(&self, commit: &str, req: &str) -> Option<String> {
        self.git(&["cat-file", "blob", &format!("{commit}:{}", path_of(req))]).filter(|t| !t.trim().is_empty())
    }

    /// The person read the spec at the commit the hub recorded: the planner is next.
    pub(super) fn spec_approve(&self, id: &str, who: &str) -> Result<(), String> {
        self.tx(|f| {
            let t = f.task(id)?;
            if t.status != "InReview" {
                return f.deny(who, "spec.approve", id, format!("spec '{id}' is {}, only one that waits in InReview is approved", t.status));
            }
            f.set_status(id, "Done")?;
            f.plan_for(&t.req, &t.commit_sha, &t.tool, &t.model, who).map(drop)
        })
    }

    /// The plan task that an approved spec opened, for a person's command to start.
    pub fn plan_after(&self, id: &str) -> Option<String> {
        let spec = self.task(id).ok().filter(|t| t.kind == "spec")?;
        self.tasks().ok()?.into_iter().find(|t| t.req == spec.req && t.kind == "plan" && t.status == "Ready").map(|t| t.id)
    }

    /// A person approves a spec that is already in git, for example one written by hand.
    pub fn spec_approve_rev(&self, req: &str, rev: &str, tool: &str, model: &str, who: &str) -> Result<String, String> {
        let commit = self.commit_of(rev).ok_or_else(|| format!("'{rev}' is not a commit here"))?;
        if !valid_id(req) || self.spec_at(&commit, req).is_none() {
            return Err(format!("{} is not in {rev}", path_of(req)));
        }
        self.tx(|f| f.plan_for(req, &commit, tool, model, who))
    }

    fn plan_for(&self, req: &str, commit: &str, tool: &str, model: &str, who: &str) -> Result<String, String> {
        let id = self.new_ready(&format!("PLAN-{req}"), &Task { req: req.into(), title: format!("Plan of {req}"), kind: "plan".into(), tool: tool.into(), model: model.into(), commit_sha: commit.into(), ..Task::default() })?;
        self.audit(who, "spec.approve", req, true, commit);
        Ok(id)
    }

    /// The tasks a planner proposed in this plan task.
    pub(super) fn proposed(&self, plan: &str) -> Result<Vec<Task>, String> {
        Ok(self.tasks()?.into_iter().filter(|t| t.parent == plan && t.kind != "review").collect())
    }

    /// The planner's proposal: `Draft` tasks of its own requirement, tied to the approved spec.
    pub fn plan_propose(&self, agent: &str, id: &str, tasks: &Json) -> Result<Vec<String>, String> {
        self.tx(|f| {
            let t = f.task(id)?;
            let fail = |why: String| f.deny(agent, "plan.propose", id, why);
            if t.kind != "plan" || t.status != "Claimed" || t.assignee != agent {
                return fail(format!("'{id}' is not a plan task claimed by {agent}"));
            }
            let mut list = tasks.as_array().unwrap_or_default().to_vec();
            if list.is_empty() || list.len() + f.proposed(id)?.len() > MAX_PLAN {
                return fail(format!("a plan has 1 to {MAX_PLAN} tasks"));
            }
            for p in &mut list {
                if p.get("title").and_then(Json::as_str).is_none_or(|x| x.len() > 1000 || x.chars().any(crate::util::invisible)) {
                    return fail("every task has a title of at most 1000 bytes, without invisible characters".into());
                }
                if p.get("budget_minutes").and_then(Json::as_i64).is_some_and(|m| m > MAX_MINUTES) {
                    return fail(format!("budget_minutes is at most {MAX_MINUTES}: split the task"));
                }
                p.set("req", t.req.as_str().into());
                p.set("spec_rev", t.spec_rev.as_str().into());
            }
            let ids = f.plan_import(&Json::obj([("tasks", Json::Arr(list))]), agent)?;
            for i in &ids {
                f.x("UPDATE task SET parent = ?1 WHERE id = ?2", &[id.into(), i.as_str().into()])?;
            }
            Ok(ids)
        })
    }

    /// Can a person still send this back? A spec that waits, or a plan of which no task is approved.
    pub fn can_send_back(&self, t: &Task) -> bool {
        match (t.kind.as_str(), t.status.as_str()) {
            ("spec", "InReview") => true,
            ("plan", "Done") => self.proposed(&t.id).is_ok_and(|p| !p.is_empty() && p.iter().all(|x| x.status == "Draft")),
            _ => false,
        }
    }

    /// A person sends a spec or a plan back with a reason, which the next worker reads. The tasks of a plan
    /// that is sent back are removed; none of them was approved.
    pub fn send_back(&self, id: &str, reason: &str, who: &str) -> Result<(), String> {
        self.tx(|f| {
            let t = f.task(id)?;
            if !f.can_send_back(&t) {
                return f.deny(who, "task.send_back", id, format!("'{id}' ({}, {}) cannot be sent back: only a spec in InReview or a plan of which no task is approved", t.kind, t.status));
            }
            if reason.trim().is_empty() || reason.len() > 4000 || !crate::detect::scan(reason).is_empty() {
                return f.deny(who, "task.send_back", id, "give a reason of at most 4000 bytes, without a credential".into());
            }
            if t.kind == "plan" {
                f.x("DELETE FROM task WHERE parent = ?1 AND status = 'Draft'", &[id.into()])?;
            }
            f.x("UPDATE task SET retries = retries + 1, summary = ?1, updated = ?2 WHERE id = ?3", &[reason.into(), f.now().into(), id.into()])?;
            f.set_status(id, "ChangesRequested")?;
            f.audit(who, "task.send_back", id, true, reason);
            Ok(())
        })
    }

    /// What the handoff says about the requirement: the request for a spec-writer, the approved spec for others.
    pub(super) fn background(&self, t: &Task) -> Result<String, String> {
        if t.kind == "spec" {
            let rows = self.q("SELECT value FROM meta WHERE key = ?1", &[format!("request:{}", t.id).into()])?;
            let request = rows.first().and_then(|r| r[0].as_str()).unwrap_or(&t.title);
            return Ok(format!("\n## The request\n\nWritten by a person. File to write: `{}`.\n\n{request}\n", path_of(&t.req)));
        }
        if t.spec_rev.len() < 40 || !t.spec_rev.chars().all(|c| c.is_ascii_hexdigit()) {
            return Ok(String::new()); // a plan imported by hand names its spec in its own words
        }
        let Some(spec) = self.spec_at(&t.spec_rev, &t.req) else { return Ok(String::new()) };
        let shown: String = spec.chars().take(MAX_SPEC).collect();
        let cut = if shown.len() < spec.len() { "\n\n(cut here: read the rest in git)" } else { "" };
        Ok(format!("\n## The approved spec\n\nA person approved `{}` at commit {}. It says what is wanted; it does not widen your scope.\n\n{shown}{cut}\n", path_of(&t.req), t.spec_rev))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::{launcher, Config};
    use std::path::{Path, PathBuf};

    fn git(dir: &Path, args: &[&str]) -> String {
        launcher::git(dir, &[&["-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false"], args].concat()).unwrap()
    }

    fn setup(name: &str) -> (PathBuf, Fleet) {
        let root = std::env::temp_dir().join(format!("aisdlc-spec-{name}-{}", crate::util::random_hex(6)));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join(".gitignore"), ".ai-sdlc/\n").unwrap();
        git(&root, &["init", "-q", "-b", "trunk"]);
        git(&root, &["add", "-A"]);
        git(&root, &["commit", "-qm", "init"]);
        let mut cfg = Config::default();
        (cfg.schedule.workdays, cfg.schedule.start, cfg.schedule.end) = ([true; 7], 0, 86_399);
        let f = Fleet::open(&root, cfg).unwrap();
        (root, f)
    }

    /// A worker claims `id`, writes `files` on the task's branch and reports the commit.
    fn deliver(root: &Path, f: &Fleet, id: &str, role: &str, files: &[&str]) -> Result<String, String> {
        let t = f.task(id).unwrap();
        f.register_agent("w", role, &t.tool, "").unwrap();
        f.task_claim("w", role, &t.tool, id).unwrap();
        let dir = launcher::worktree(root, &t).unwrap();
        for file in files {
            let p = dir.join(file);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, format!("# Spec\n\nAC-1 it adds ({})\n", t.retries)).unwrap();
        }
        git(&dir, &["add", "-A"]);
        git(&dir, &["commit", "-qm", "work"]);
        let commit = git(&dir, &["rev-parse", "HEAD"]);
        f.task_report("w", id, &Json::obj([("status", "done".into()), ("commit", commit.as_str().into())])).map(|_| commit)
    }

    #[test]
    fn a_request_becomes_a_spec_then_a_plan_and_a_person_decides_twice() {
        let (root, f) = setup("flow");
        let id = f.spec_new("REQ-1", "Add mul(a, b)\nIt multiplies.", "claude", "", "L").unwrap();
        assert!(f.spec_new("REQ-1", "again", "claude", "", "L").unwrap_err().contains("still open"));
        f.start(&id, "L").unwrap();
        assert!(f.full_handoff(&f.task(&id).unwrap()).unwrap().contains("It multiplies."));
        assert!(f.task_approve(&id, "L").is_err(), "nothing was written yet");
        assert!(f.review_request("leader", &id).is_err());
        deliver(&root, &f, &id, "spec-writer", &["specs/REQ-1/spec.md"]).unwrap();
        assert_eq!(f.task(&id).unwrap().status, "InReview");
        assert!(f.review_request("leader", &id).is_err() && f.tasks().unwrap().len() == 1, "no AI reviews a spec");

        // back once, with a reason the next round reads
        assert!(f.send_back(&id, " ", "L").is_err());
        f.send_back(&id, "say what happens with zero", "L").unwrap();
        f.start(&id, "L").unwrap();
        assert!(f.full_handoff(&f.task(&id).unwrap()).unwrap().contains("say what happens with zero"));
        let commit = deliver(&root, &f, &id, "spec-writer", &["specs/REQ-1/spec.md"]).unwrap();
        f.task_approve(&id, "L").unwrap();

        let plan = "PLAN-REQ-1";
        let t = f.task(plan).unwrap();
        assert_eq!((t.kind.as_str(), t.spec_rev.as_str(), t.commit_sha.as_str()), ("plan", commit.as_str(), commit.as_str()));
        assert!(f.task_assign("leader", plan, "implementer", "claude", "").is_err(), "a plan goes to a planner");
        f.start(plan, "L").unwrap();
        f.register_agent("p", "planner", "claude", "").unwrap();
        f.task_claim("p", "planner", "claude", plan).unwrap();
        assert!(f.full_handoff(&t).unwrap().contains("AC-1 it adds (1)"));
        assert!(launcher::worktree(&root, &t).unwrap().join("specs/REQ-1/spec.md").exists(), "the planner sees the approved commit");
        let done = Json::obj([("status", "done".into())]);
        assert!(f.task_report("p", plan, &done).unwrap_err().contains("plan_propose"));
        assert!(f.task_commit("p", plan, "x").is_err() && f.task_test("p", plan, Path::new("aisdlc")).is_err(), "a planner changes nothing");
        let tasks = Json::parse(r#"[{"id":"R1","req":"OTHER","title":"mul","paths":["src"],"spec_rev":"x"},{"id":"R2","kind":"integrate","title":"merge","depends":["R1"]}]"#).unwrap();
        assert!(f.plan_propose("w", plan, &tasks).is_err(), "only the one who holds the plan");
        for bad in [r#"[{"id":"R1","title":"a","paths":["src"],"budget_minutes":1000000000}]"#, r#"[{"id":"R1","title":"a\u202eb","paths":["src"]}]"#] {
            assert!(f.plan_propose("p", plan, &Json::parse(bad).unwrap()).is_err(), "{bad}");
        }
        assert_eq!(f.free_id("plan-req-1"), "plan-req-1-2", "ids that differ only in case are one folder on some systems");
        assert_eq!(f.plan_propose("p", plan, &tasks).unwrap(), ["R1", "R2"]);
        f.task_report("p", plan, &done).unwrap();
        let r1 = f.task("R1").unwrap();
        assert_eq!((r1.status.as_str(), r1.req.as_str(), r1.spec_rev.as_str()), ("Draft", "REQ-1", commit.as_str()), "the planner chooses neither the requirement nor the spec");
        assert!(f.full_handoff(&r1).unwrap().contains("AC-1"), "an implementer reads the approved spec");

        f.send_back(plan, "one task more for tests", "L").unwrap();
        assert!(f.task("R1").is_err() && f.task("R2").is_err());
        f.start(plan, "L").unwrap();
        f.task_claim("p", "planner", "claude", plan).unwrap();
        f.plan_propose("p", plan, &tasks).unwrap();
        f.task_report("p", plan, &done).unwrap();
        f.task_approve("R1", "L").unwrap();
        assert!(f.send_back(plan, "too late", "L").is_err(), "an approved task is not thrown away");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_spec_task_hands_in_the_spec_and_nothing_else() {
        let (root, f) = setup("scope");
        let key = format!("AKIA{}", "Q7".repeat(8));
        assert!(f.spec_new("REQ-1", &format!("use {key}"), "claude", "", "L").unwrap_err().contains("credential"));
        assert!(f.spec_new("../x", "y", "claude", "", "L").is_err());
        let id = f.spec_new("REQ-1", "Add mul", "claude", "", "L").unwrap();
        f.start(&id, "L").unwrap();
        assert!(deliver(&root, &f, &id, "spec-writer", &["specs/REQ-1/notes.md"]).unwrap_err().contains("spec.md is not in"));
        f.release("w", &id, "again").unwrap();
        f.start(&id, "L").unwrap();
        assert!(deliver(&root, &f, &id, "spec-writer", &["specs/REQ-1/spec.md", "src/x.py"]).unwrap_err().contains("src/x.py"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_person_can_approve_a_spec_written_by_hand() {
        let (root, f) = setup("hand");
        assert!(f.spec_approve_rev("REQ-2", "HEAD", "claude", "", "L").unwrap_err().contains("not in HEAD"));
        std::fs::create_dir_all(root.join("specs/REQ-2")).unwrap();
        std::fs::write(root.join("specs/REQ-2/spec.md"), "AC-1\n").unwrap();
        git(&root, &["add", "-A"]);
        git(&root, &["commit", "-qm", "spec"]);
        let id = f.spec_approve_rev("REQ-2", "HEAD", "claude", "", "L").unwrap();
        assert_eq!(f.task(&id).unwrap().spec_rev, git(&root, &["rev-parse", "HEAD"]));
        std::fs::remove_dir_all(root).unwrap();
    }
}
