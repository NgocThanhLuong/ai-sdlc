//! Level 3: a worker is a CI job (docs/design/ai-sdlc-workers.md section 7). The job asks the hub for a task
//! over mutual TLS and gets the commits it needs, a handoff and a token for that one task; it hands its
//! commits in as a pack. It never holds a credential of the git server, and what it sends is checked here
//! before it touches the repository: only the task's own branch, forward only, only the task's paths, no
//! credential. Tests and evidence stay on the hub (`task_test`).
use super::{check_change, launcher, Fleet, Task, DEP_OK, MAX_PAUSE};
use crate::engine::{self, Claims};
use crate::json::Json;
use crate::web::{Request, Response};
use launcher::{git, git_io, git_limited};
use std::path::Path;
use std::time::{Duration, Instant};

const MAX_COMMITS: usize = 200;
/// What the files of one hand-in may hold once unpacked: a small pack can expand to a very large file.
const MAX_UNPACKED: u64 = 50_000_000;
/// A listing or a diff of one hand-in, and the time all of its checks may take: a few KB of nested folders or
/// of deltas would otherwise fill the hub's memory. The job waits 120 seconds for the answer.
const MAX_OUT: u64 = 120_000_000;
const MAX_TIME: Duration = Duration::from_secs(100);
/// git's own limit for one allocation, so for one unpacked object.
const MAX_ALLOC: &str = "100m";
/// The same while git lists the files of a commit: it keeps the whole list in memory before it writes one line.
/// Enough for about 350,000 changed files, or 100,000 files in one folder.
const MAX_LIST: &str = "4m";

fn is_hash(s: &str) -> bool {
    [40, 64].contains(&s.len()) && s.chars().all(|c| c.is_ascii_hexdigit())
}

/// `POST /runner/*`. The caller has checked the client certificate and the signature of the token.
pub fn handle(root: &Path, key: &[u8], token: &str, claims: &Claims, req: &Request) -> Response {
    let plain = |status: u16, text: &str| Response::new(status, "text/plain; charset=utf-8", text);
    let fleet = match super::Config::load(root).and_then(|c| Fleet::open(root, c)) {
        Ok(f) => f,
        Err(_) => return plain(500, "server error"),
    };
    let body = || std::str::from_utf8(&req.body).ok().and_then(|t| Json::parse(t).ok()).unwrap_or(Json::Null);
    let result = match req.path.as_str() {
        "/runner/claim" => {
            let ask = engine::Request { perm: "runner.claim", task: "*", path: None };
            if let crate::rules::Decision::Deny(why) = engine::decide(key, Some(token), fleet.now(), &ask) {
                fleet.audit(&claims.sub, "runner.claim", "*", false, &why);
                return plain(403, &why);
            }
            return match fleet.runner_claim(key, &claims.sub, body().get("tool").and_then(Json::as_str).unwrap_or("")) {
                Ok(Some(work)) => Response::new(200, "application/octet-stream", work),
                Ok(None) => plain(204, ""),
                Err(e) => plain(409, &e),
            };
        }
        "/runner/push" => fleet.receive(&claims.sub, &claims.task, req.header("x-aisdlc-head").unwrap_or(""), &req.body),
        "/runner/beat" => fleet.runner_beat(&claims.sub, &claims.task).map(str::to_string),
        "/runner/done" => fleet.runner_done(&claims.sub, &claims.task, &body()),
        _ => return plain(404, "not found"),
    };
    match result {
        Ok(text) => plain(200, &text),
        Err(why) => {
            fleet.audit(&claims.sub, req.path.trim_start_matches('/'), &claims.task, false, &why);
            plain(409, &why)
        }
    }
}

impl Fleet {
    /// One line of JSON that describes the work, then a git pack with the commits it needs. `None`: nothing to do.
    pub fn runner_claim(&self, key: &[u8], runner: &str, tool: &str) -> Result<Option<Vec<u8>>, String> {
        if !self.cfg.ci_runner {
            return Err("this hub starts its workers itself: set agents.runner to \"ci\" in project.json".into());
        }
        if self.stopped()? || self.paused()? || !self.cfg.schedule.is_working(self.now()) || self.over_budget()? {
            return Ok(None);
        }
        let Some(t) = self.tasks()?.into_iter().find(|t| t.status == "Assigned" && t.tool == tool) else { return Ok(None) };
        let agent = format!("{}-{}-{}", t.role, t.id.to_lowercase(), crate::util::random_hex(4));
        self.register_agent(&agent, &t.role, &t.tool, &t.model)?;
        self.task_claim(&agent, &t.role, &t.tool, &t.id)?;
        self.audit(runner, "runner.claim", &t.id, true, &agent);
        self.work_for(key, &t, &agent).map(Some).inspect_err(|e| {
            let _ = self.release(&agent, &t.id, &format!("could not be handed out: {e}"));
        })
    }

    // ponytail: the whole history every time; let the job say what it has once a clone is worth caching
    fn work_for(&self, key: &[u8], t: &Task, agent: &str) -> Result<Vec<u8>, String> {
        launcher::drop_worktree(&self.root, &t.id);
        let head = self.commit_of("HEAD").ok_or("the project has no commit")?;
        let branch = format!("refs/heads/{}", t.branch);
        let start = match self.commit_of(if t.reads_only() && !t.commit_sha.is_empty() { &t.commit_sha } else { &branch }) {
            Some(at) => at,
            None if t.reads_only() => return Err(format!("the commit of '{}' is not here", t.id)),
            None => {
                // the branch starts here, so that a hand-in can only go forward from it
                git(&self.root, &["update-ref", &branch, &head, ""])?;
                head.clone()
            }
        };
        let mut refs: Vec<(String, Json)> = Vec::new();
        for o in self.tasks()?.iter().filter(|o| o.req == t.req && !o.reads_only() && !o.branch.is_empty()) {
            if let Some(at) = self.commit_of(&format!("refs/heads/{}", o.branch)) {
                refs.push((o.branch.clone(), at.as_str().into()));
            }
        }
        let mut wanted = vec![head.clone(), start.clone()];
        wanted.extend(refs.iter().filter_map(|(_, at)| at.as_str().map(str::to_string)));
        wanted.extend(Some(&t.spec_rev).filter(|r| is_hash(r)).and_then(|r| self.commit_of(r)));
        let pack = git_io(&self.root, &[], &["pack-objects", "--revs", "--stdout", "-q"], (wanted.join("\n") + "\n").as_bytes())?;
        let limit = t.budget_minutes.max(1) * 60;
        let token = engine::issue(key, &Claims { sub: agent.into(), role: t.role.clone(), task: t.id.clone(), paths: t.paths.clone(), exp: self.now() + limit + MAX_PAUSE + 300 });
        let command = launcher::commands(&self.root).into_iter().find(|(tool, _)| *tool == t.tool).map(|(_, c)| c).filter(|c| !c.is_empty()).ok_or_else(|| format!("no command for tool '{}': set agents.commands.{} in project.json", t.tool, t.tool))?;
        let text = |s: &str| Json::from(s);
        let work = Json::obj([
            ("task", text(&t.id)),
            ("role", text(&t.role)),
            ("model", text(&t.model)),
            ("agent", text(agent)),
            ("token", text(&token)),
            ("branch", text(if t.reads_only() { "" } else { &t.branch })),
            ("start", text(&start)),
            ("head", text(&head)),
            ("refs", Json::Obj(refs)),
            ("handoff", text(&self.full_handoff(t)?)),
            ("command", Json::Arr(command.iter().map(|c| text(c)).collect())),
            ("seconds", limit.into()),
        ]);
        self.run_start(&t.id, agent, "work", t.budget_minutes)?;
        let mut out = work.to_string().into_bytes();
        out.push(b'\n');
        out.extend(pack);
        Ok(out)
    }

    /// The commits of a worker in a CI job. They are unpacked in a folder of their own, checked there, and only
    /// then written into the repository.
    pub fn receive(&self, agent: &str, id: &str, new: &str, pack: &[u8]) -> Result<String, String> {
        let t = self.held(agent, id)?;
        self.may_write(agent)?;
        let _one = self.busy(agent)?;
        if !is_hash(new) {
            return Err("X-Aisdlc-Head is not a commit".into());
        }
        let branch = format!("refs/heads/{}", t.branch);
        let old = self.commit_of(&branch).ok_or("the branch of the task is gone")?;
        if new == old {
            return Ok(old);
        }
        let until = Some(Instant::now() + MAX_TIME);
        let objects = git(&self.root, &["rev-parse", "--path-format=absolute", "--git-path", "objects"])?;
        let apart = self.root.join(".ai-sdlc/runs").join(&t.id).join(format!("in-{}", crate::util::random_hex(8)));
        std::fs::create_dir_all(apart.join("pack")).map_err(|e| e.to_string())?;
        let unpack = ["index-pack", "--stdin", "--fix-thin", "--strict", "--threads=1"];
        let env = [("GIT_OBJECT_DIRECTORY", apart.as_path()), ("GIT_ALTERNATE_OBJECT_DIRECTORIES", Path::new(&objects)), ("GIT_ALLOC_LIMIT", Path::new(MAX_ALLOC))];
        let checked = git_limited(&self.root, &env, &unpack, pack, MAX_OUT, until)
            .and_then(|_| self.check_commits(&t, &env, &old, new, until))
            // only what was checked: the pack can hold objects that no commit reaches
            .and_then(|()| git_limited(&self.root, &env, &["pack-objects", "--revs", "--stdout", "-q"], format!("{new}\n^{old}\n").as_bytes(), MAX_OUT, until));
        let _ = std::fs::remove_dir_all(&apart);
        git_io(&self.root, &[], &unpack, &checked?)?;
        self.tx(|f| {
            // the checks took a while: the task may have been reported, released or stopped meanwhile
            f.held(agent, id)?;
            f.may_write(agent)?;
            git(&f.root, &["update-ref", "-m", "aisdlc runner", &branch, new, &old]).map(drop)
        })?;
        self.audit(agent, "runner.push", id, true, new);
        Ok(new.to_string())
    }

    fn check_commits(&self, t: &Task, env: &[(&str, &Path)], old: &str, new: &str, until: Option<Instant>) -> Result<(), String> {
        let run = |args: &[&str], input: &[u8]| {
            let safe = ["-c", "core.quotePath=false", "-c", "core.hooksPath=/dev/null"];
            git_limited(&self.root, env, &[&safe, args].concat(), input, MAX_OUT, until).map(|o| String::from_utf8_lossy(&o).into_owned())
        };
        let git = |args: &[&str]| run(args, &[]);
        git(&["merge-base", "--is-ancestor", old, new]).map_err(|_| "the hub has other commits on this branch: only commits on top of it are taken".to_string())?;
        // an integrator merges the reviewed work of the requirement; everybody else has its own paths
        let paths = if t.kind == "integrate" { self.tasks()?.into_iter().filter(|p| p.req == t.req && !p.reads_only() && DEP_OK.contains(&p.status.as_str())).flat_map(|p| p.paths).collect() } else { t.paths.clone() };
        // every commit by itself: what one adds and the next removes would still be in the history
        let list = git(&["rev-list", "--reverse", "--parents", new, "--not", "--branches"])?;
        if list.lines().count() > MAX_COMMITS {
            return Err(format!("more than {MAX_COMMITS} new commits"));
        }
        let mut unpacked = 0;
        for line in list.lines() {
            let mut ids = line.split(' ');
            let (Some(commit), Some(parent)) = (ids.next(), ids.next()) else { return Err("a commit without a parent is not taken".into()) };
            let small = [env, &[("GIT_ALLOC_LIMIT", Path::new(MAX_LIST))]].concat();
            let raw = git_limited(&self.root, &small, &["diff-tree", "-r", "--no-renames", parent, commit], &[], MAX_OUT, until)
                .map_err(|e| if e.contains("attempting to allocate") { format!("commit {} changes too many files to check", &commit[..10]) } else { e })?;
            let raw = String::from_utf8_lossy(&raw);
            let blobs: String = raw.lines().filter_map(|l| l.split(' ').nth(3)).filter(|b| b.chars().any(|c| c != '0')).map(|b| format!("{b}\n")).collect();
            let sizes = run(&["cat-file", "--batch-check=%(objectsize)"], blobs.as_bytes())?;
            unpacked += sizes.lines().filter_map(|s| s.parse::<u64>().ok()).sum::<u64>();
            if unpacked > MAX_UNPACKED {
                return Err(format!("the commits up to {} hold more than {} MB", &commit[..10], MAX_UNPACKED / 1_000_000));
            }
            check_change(&git, parent, commit, &paths).map_err(|e| format!("commit {}: {e}", &commit[..10]))?;
            // the whole object: names, addresses and any header, not only the message
            if !crate::detect::scan(&git(&["cat-file", "commit", commit])?).is_empty() {
                return Err(format!("the message or a header of commit {} holds a credential", &commit[..10]));
            }
        }
        // and the result: a merge can bring in another branch, or old files again, without one commit that shows it
        check_change(&git, old, new, &paths).map(drop)
    }

    /// Keeps the lease and tells the job what a person wants: run, pause or stop.
    pub fn runner_beat(&self, agent: &str, id: &str) -> Result<&'static str, String> {
        let desired = self.q("SELECT desired FROM agent WHERE id = ?1", &[agent.into()])?.first().and_then(|r| r[0].as_str().map(str::to_string)).ok_or("unknown agent")?;
        if desired == "stop" || self.stopped()? {
            return Ok("stop");
        }
        if self.task(id)?.assignee == agent {
            self.task_heartbeat(agent, id)?;
        }
        Ok(if desired == "pause" { "pause" } else { "run" })
    }

    /// The process of the worker ended (`end` is `exit`, `error`, `timeout` or `stop`). A task it did not report goes back.
    pub fn runner_done(&self, agent: &str, id: &str, body: &Json) -> Result<String, String> {
        let end = body.get("end").and_then(Json::as_str).unwrap_or("error");
        let t = self.task(id)?;
        let held = t.status == "Claimed" && t.assignee == agent;
        if let Some(run) = self.q("SELECT id FROM run WHERE task = ?1 AND agent = ?2 AND status = 'running'", &[id.into(), agent.into()])?.first().and_then(|r| r[0].as_i64()) {
            self.run_end(run, if held && end == "timeout" { "timeout" } else if held && end != "exit" { "crash" } else { "ok" })?;
            // once for each run: a worker that repeats this must not spend the budget of the day
            if let Some(Json::Num(usd)) = body.get("usd").filter(|n| matches!(n, Json::Num(x) if (0.0..10_000.0).contains(x))) {
                self.charge(agent, *usd)?;
            }
        }
        // after a second timeout the hub has already blocked the task; otherwise it goes back to Ready
        self.release(agent, id, &format!("the CI job ended ({}) without a report", end.chars().take(20).collect::<String>()))?;
        Ok(if held { "released" } else { "reported" }.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::Config;
    use std::path::PathBuf;

    fn g(dir: &Path, args: &[&str]) -> String {
        git(dir, &[&["-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false"], args].concat()).unwrap()
    }

    fn put(dir: &Path, file: &str, body: &str) {
        let p = dir.join(file);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, body).unwrap();
    }

    fn commit(dir: &Path, file: &str, body: &str) -> String {
        put(dir, file, body);
        g(dir, &["add", "-A"]);
        g(dir, &["commit", "-qm", "work"]);
        g(dir, &["rev-parse", "HEAD"])
    }

    fn setup(name: &str) -> (PathBuf, Fleet) {
        let root = std::env::temp_dir().join(format!("aisdlc-runner-{name}-{}", crate::util::random_hex(6)));
        std::fs::create_dir_all(root.join("hub")).unwrap();
        let hub = root.join("hub");
        put(&hub, ".gitignore", ".ai-sdlc/\n");
        put(&hub, "src/a/A.java", "class A {}\n");
        g(&hub, &["init", "-q", "-b", "trunk"]);
        g(&hub, &["add", "-A"]);
        g(&hub, &["commit", "-qm", "init"]);
        let mut cfg = Config { ci_runner: true, ..Config::default() };
        (cfg.schedule.workdays, cfg.schedule.start, cfg.schedule.end) = ([true; 7], 0, 86_399);
        let f = Fleet::open(&hub, cfg).unwrap();
        let plan = Json::parse(r#"{"tasks":[{"id":"A","req":"R","title":"a","paths":["src/a"]}]}"#).unwrap();
        f.plan_import(&plan, "L").unwrap();
        f.task_approve("A", "L").unwrap();
        (root, f)
    }

    /// What `agents work` does with the answer: a repository of its own on the start commit.
    fn job(root: &Path, answer: &[u8]) -> (PathBuf, Json) {
        let cut = answer.iter().position(|b| *b == b'\n').unwrap();
        let work = Json::parse(std::str::from_utf8(&answer[..cut]).unwrap()).unwrap();
        let dir = root.join(format!("job-{}", crate::util::random_hex(4)));
        std::fs::create_dir_all(&dir).unwrap();
        g(&dir, &["init", "-q"]);
        git_io(&dir, &[], &["index-pack", "--stdin"], &answer[cut + 1..]).unwrap();
        g(&dir, &["checkout", "-q", "-b", "w", work.get("start").unwrap().as_str().unwrap()]);
        (dir, work)
    }

    fn pack(dir: &Path, start: &str, new: &str) -> Vec<u8> {
        git_io(dir, &[], &["pack-objects", "--revs", "--stdout", "--thin", "-q"], format!("{new}\n^{start}\n").as_bytes()).unwrap()
    }

    #[test]
    fn a_job_gets_one_task_and_hands_in_commits_that_are_checked_first() {
        let (root, f) = setup("push");
        assert!(f.runner_claim(b"k", "ci", "claude").unwrap().is_none(), "nothing is assigned");
        f.task_assign("leader", "A", "implementer", "claude", "").unwrap();
        assert!(f.runner_claim(b"k", "ci", "codex").unwrap().is_none(), "another tool's task");
        let answer = f.runner_claim(b"k", "ci", "claude").unwrap().unwrap();
        assert!(f.runner_claim(b"k", "ci", "claude").unwrap().is_none(), "one job, one task");
        let (dir, work) = job(&root, &answer);
        let get = |k: &str| work.get(k).unwrap().as_str().unwrap().to_string();
        let (agent, start) = (get("agent"), get("start"));
        let claims = engine::verify(b"k", &get("token"), f.now()).unwrap();
        assert_eq!((claims.sub.as_str(), claims.task.as_str(), claims.paths.clone()), (agent.as_str(), "A", vec!["src/a".to_string()]));
        assert!(get("handoff").contains("src/a"));

        let send = |new: &str| f.receive(&agent, "A", new, &pack(&dir, &start, new));
        let good = commit(&dir, "src/a/B.java", "class B {}\n");
        assert!(f.receive("other", "A", &good, &pack(&dir, &start, &good)).unwrap_err().contains("not a work task"));
        assert!(f.receive(&agent, "A", "HEAD", &[]).is_err() && f.receive(&agent, "A", &good, b"junk").is_err());
        assert_eq!(send(&good).unwrap(), good);
        assert_eq!(f.commit_of("refs/heads/feature/r-a").unwrap(), good);
        assert_eq!(send(&good).unwrap(), good, "handing in twice changes nothing");

        let refused = |file: &str, body: &str, why: &str| {
            let bad = commit(&dir, file, body);
            // gone again in the next commit, still in the history
            g(&dir, &["rm", "-q", file]);
            g(&dir, &["commit", "-qm", "undo"]);
            let e = send(&g(&dir, &["rev-parse", "HEAD"])).unwrap_err();
            assert!(e.contains(why), "{file}: {e}");
            assert!(f.commit_of(&bad).is_none(), "a refused commit never enters the repository");
            g(&dir, &["reset", "-q", "--hard", &good]);
        };
        refused("ci.yml", "x: 1\n", "outside the task's paths");
        refused("src/a/K.java", &format!("String k = \"AKIA{}\";\n", "Q7".repeat(8)), "problems");
        refused("src/a/big.txt", &"0".repeat(60_000_000), "more than 50 MB");
        refused("src/a/huge.txt", &"0".repeat(110_000_000), "attempting to allocate");
        let named = format!("src/a/AKIA{}.txt", "Q7".repeat(8));
        refused(&named, "x\n", "file name holds a credential");

        // ten levels of ten folders each: a few KB that list ten billion files
        let tree = |entries: String| String::from_utf8(git_io(&dir, &[], &["mktree"], entries.as_bytes()).unwrap()).unwrap().trim().to_string();
        let blob = g(&dir, &["rev-parse", "HEAD:src/a/A.java"]);
        let mut level = tree((0..10).map(|i| format!("100644 blob {blob}\tf{i}\n")).collect());
        for _ in 0..9 {
            level = tree((0..10).map(|i| format!("040000 tree {level}\td{i}\n")).collect());
        }
        let a = tree(format!("040000 tree {level}\tb\n"));
        let src = tree(format!("040000 tree {a}\ta\n"));
        let top = tree(format!("100644 blob {}\t.gitignore\n040000 tree {src}\tsrc\n", g(&dir, &["rev-parse", "HEAD:.gitignore"])));
        let bomb = g(&dir, &["commit-tree", &top, "-p", &good, "-m", "bomb"]);
        let e = send(&bomb).unwrap_err();
        assert!(e.contains("too many files"), "{e}");
        assert!(f.commit_of(&bomb).is_none());

        // a merge whose first parent is older than the branch: the diff to that parent looks clean, the result is not
        let older = g(&dir, &["commit-tree", &format!("{start}^{{tree}}"), "-p", &start, "-m", "older"]);
        let put_back = g(&dir, &["commit-tree", &format!("{start}^{{tree}}"), "-p", &start, "-p", &good, "-m", "swapped"]);
        assert!(f.commit_of(&older).is_none());
        assert_eq!(send(&put_back).unwrap_or_default(), put_back, "inside the paths: allowed, and checked as a whole");
        g(&f.root, &["update-ref", "refs/heads/feature/r-a", &good]);
        g(&f.root, &["branch", "person", &start]);
        let elsewhere = {
            let t = tree(format!("100644 blob {blob}\tci.yml\n"));
            let c = g(&dir, &["commit-tree", &t, "-p", &good, "-m", "another branch of the hub"]);
            git_io(&f.root, &[], &["index-pack", "--stdin", "--fix-thin"], &pack(&dir, &start, &c)).unwrap();
            g(&f.root, &["update-ref", "refs/heads/person", &c]);
            c
        };
        assert!(send(&elsewhere).unwrap_err().contains("outside the task's paths"), "a commit the hub already has on another branch");

        // rewriting what the hub has is not going forward
        g(&dir, &["reset", "-q", "--hard", &start]);
        let other = commit(&dir, "src/a/C.java", "class C {}\n");
        assert!(send(&other).unwrap_err().contains("on top of it"));
        g(&dir, &["checkout", "-q", "--orphan", "fresh"]);
        let orphan = commit(&dir, "src/a/D.java", "class D {}\n");
        g(&dir, &["checkout", "-q", "-B", "w", &good]);
        g(&dir, &["merge", "-q", "--allow-unrelated-histories", "-s", "ours", "-m", "m", &orphan]);
        assert!(send(&g(&dir, &["rev-parse", "HEAD"])).unwrap_err().contains("without a parent"));

        assert_eq!(f.runner_beat(&agent, "A").unwrap(), "run");
        let done = Json::obj([("status", "done".into()), ("commit", good.as_str().into())]);
        f.task_report(&agent, "A", &done).unwrap();
        assert_eq!(f.runner_done(&agent, "A", &Json::obj([("end", "exit".into()), ("usd", Json::Num(0.5))])).unwrap(), "reported");
        assert_eq!(f.spent_today().unwrap(), 50);
        f.runner_done(&agent, "A", &Json::obj([("usd", Json::Num(9000.0))])).unwrap();
        assert_eq!(f.spent_today().unwrap(), 50, "one run is charged once");

        // the review: the reported commit, read only
        f.x("UPDATE task SET tool = 'codex' WHERE id = 'A-review'", &[]).unwrap();
        let (dir, work) = job(&root, &f.runner_claim(b"k", "ci", "codex").unwrap().unwrap());
        assert_eq!((work.get("start").unwrap().as_str().unwrap(), work.get("branch").unwrap().as_str().unwrap()), (good.as_str(), ""));
        assert!(dir.join("src/a/B.java").exists());
        let reviewer = work.get("agent").unwrap().as_str().unwrap();
        assert!(f.receive(reviewer, "A-review", &good, &[]).is_err(), "a reviewer hands in no commit");
        assert_eq!(f.runner_done(reviewer, "A-review", &Json::Null).unwrap(), "released");
        assert_eq!(f.task("A-review").unwrap().status, "Ready");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_stop_a_pause_and_a_dead_job_are_seen() {
        let (root, f) = setup("beat");
        f.task_assign("leader", "A", "implementer", "claude", "").unwrap();
        f.set_paused(true, "L").unwrap();
        assert!(f.runner_claim(b"k", "ci", "claude").unwrap().is_none());
        f.set_paused(false, "L").unwrap();
        let (dir, work) = job(&root, &f.runner_claim(b"k", "ci", "claude").unwrap().unwrap());
        let agent = work.get("agent").unwrap().as_str().unwrap();
        f.agent_control(agent, "pause", "L").unwrap();
        assert_eq!(f.runner_beat(agent, "A").unwrap(), "pause");
        let new = commit(&dir, "src/a/B.java", "class B {}\n");
        assert!(f.receive(agent, "A", &new, &pack(&dir, work.get("start").unwrap().as_str().unwrap(), &new)).unwrap_err().contains("paused"));
        f.agent_control(agent, "stop", "L").unwrap();
        assert_eq!(f.runner_beat(agent, "A").unwrap(), "stop");
        assert!(f.receive(agent, "A", &new, &pack(&dir, work.get("start").unwrap().as_str().unwrap(), &new)).unwrap_err().contains("stopped"), "a job that ignores the stop");
        let one = f.busy(agent).unwrap();
        assert!(f.busy(agent).is_err() && f.busy("other").is_ok());
        drop(one);
        assert!(f.busy(agent).is_ok());
        assert_eq!(f.runner_done(agent, "A", &Json::obj([("end", "stop".into())])).unwrap(), "released");
        assert_eq!(f.task("A").unwrap().status, "Ready");
        let mut local = f;
        local.cfg.ci_runner = false;
        assert!(local.runner_claim(b"k", "ci", "claude").unwrap_err().contains("agents.runner"));
        std::fs::remove_dir_all(root).unwrap();
    }
}
