use super::*;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;

const WED_10: i64 = 1_797_984_000 + 10 * 3600 - 7 * 3600; // Wednesday 2026-12-23 10:00 at +07:00
const KEY: &[u8] = b"test-signing-key-0123456789abcdef";

struct Env {
    root: PathBuf,
    clock: Arc<AtomicI64>,
    fleet: Fleet,
}

fn fleet_at(root: &Path, clock: &Arc<AtomicI64>) -> Fleet {
    let c = clock.clone();
    let mut f = Fleet::open_with(root, Config::default(), Box::new(move || c.load(Ordering::SeqCst))).unwrap();
    f.set_key(KEY.to_vec());
    f
}

fn env(name: &str) -> Env {
    let root = std::env::temp_dir().join(format!("aisdlc-fleet-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join(".ai-sdlc")).unwrap();
    let clock = Arc::new(AtomicI64::new(WED_10));
    let fleet = fleet_at(&root, &clock);
    Env { root, clock, fleet }
}

impl Env {
    fn advance(&self, secs: i64) {
        self.clock.fetch_add(secs, Ordering::SeqCst);
    }

    fn second_connection(&self) -> Fleet {
        fleet_at(&self.root, &self.clock)
    }
}

fn plan(tasks: &str) -> Json {
    Json::parse(&format!(r#"{{"tasks":{tasks}}}"#)).unwrap()
}

/// Three tasks of one requirement: A and B are independent, C needs both.
const THREE: &str = r#"[
  {"id":"A","req":"REQ-1","title":"Model","paths":["src/model"],"budget_minutes":30},
  {"id":"B","req":"REQ-1","title":"API","paths":["src/api"]},
  {"id":"C","req":"REQ-1","title":"Wiring","paths":["src/wire"],"depends":["A","B"]}]"#;

fn ready(e: &Env, tasks: &str) {
    for id in e.fleet.plan_import(&plan(tasks), "leader").unwrap() {
        e.fleet.task_approve(&id, "Lương").unwrap();
    }
}

fn worker(e: &Env, id: &str, role: &str, tool: &str) {
    e.fleet.register_agent(id, role, tool, "m").unwrap();
}

fn claim_one(e: &Env, id: &str, role: &str, tool: &str, task: &str) -> Result<Task, String> {
    worker(e, id, role, tool);
    e.fleet.task_claim(id, role, tool, task)
}

fn done(commit: &str) -> Json {
    Json::parse(&format!(r#"{{"status":"done","summary":"ok","commit":"{commit}"}}"#)).unwrap()
}

fn denied_rows(e: &Env) -> Vec<String> {
    e.fleet.q("SELECT action FROM audit WHERE decision = 'deny' ORDER BY id", &[]).unwrap().iter().map(|r| r[0].as_str().unwrap().to_string()).collect()
}

#[test]
fn a_plan_is_checked_on_import() {
    let e = env("plan");
    for bad in [
        r#"[{"id":"A","req":"R","title":"t","paths":[]}]"#,
        r#"[{"id":"A","req":"R","title":"t","paths":["../etc"]}]"#,
        r#"[{"id":"A","req":"R","title":"t","paths":["/abs"]}]"#,
        r#"[{"id":"A b","req":"R","title":"t","paths":["x"]}]"#,
        r#"[{"id":"A","req":"R","title":"t","paths":["x"],"depends":["ghost"]}]"#,
        r#"[{"id":"A","req":"R","title":"t","paths":["x"],"depends":["B"]},{"id":"B","req":"R","title":"t","paths":["y"],"depends":["A"]}]"#,
        r#"[{"id":"A","req":"R","title":"t","paths":["x"]},{"id":"A","req":"R","title":"t","paths":["y"]}]"#,
        r#"[{"id":"A","req":"R","title":"t","kind":"review","paths":["x"]}]"#,
        r#"[{"id":"A","req":"","title":"t","paths":["x"]}]"#,
    ] {
        assert!(e.fleet.plan_import(&plan(bad), "leader").is_err(), "{bad}");
    }
    assert!(e.fleet.tasks().unwrap().is_empty(), "a refused plan leaves nothing behind");
    assert!(!denied_rows(&e).is_empty(), "and each refusal is in the audit log");
    let ids = e.fleet.plan_import(&plan(THREE), "leader").unwrap();
    assert_eq!(ids, ["A", "B", "C"]);
    assert!(e.fleet.tasks().unwrap().iter().all(|t| t.status == "Draft"), "nothing runs before a person approves");
    assert!(e.fleet.task_assign("leader", "A", "implementer", "claude", "m").is_err(), "a Draft is not assigned");
    assert!(e.fleet.plan_import(&plan(THREE), "leader").is_err(), "the same ids again");
}

#[test]
fn w01_only_one_of_two_workers_gets_the_task() {
    let e = env("w01");
    ready(&e, THREE);
    e.fleet.task_assign("leader", "A", "implementer", "claude", "m").unwrap();
    worker(&e, "w1", "implementer", "claude");
    worker(&e, "w2", "implementer", "claude");
    // each worker has its own process in real life: here, its own thread and database connection
    let claim = |who: &'static str| {
        let (root, clock) = (e.root.clone(), e.clock.clone());
        std::thread::spawn(move || fleet_at(&root, &clock).task_claim(who, "implementer", "claude", "A"))
    };
    let (ta, tb) = (claim("w1"), claim("w2"));
    let (ra, rb) = (ta.join().unwrap(), tb.join().unwrap());
    assert_eq!(u8::from(ra.is_ok()) + u8::from(rb.is_ok()), 1, "exactly one winner: {ra:?} {rb:?}");
    let t = e.fleet.task("A").unwrap();
    assert_eq!(t.status, "Claimed");
    assert!(["w1", "w2"].contains(&t.assignee.as_str()));
    assert!(e.fleet.task_claim("w3", "implementer", "claude", "A").is_err(), "a claimed task is not claimed again");
}

#[test]
fn a_claim_must_match_the_assignment() {
    let e = env("claimmatch");
    ready(&e, THREE);
    e.fleet.task_assign("leader", "A", "implementer", "claude", "m").unwrap();
    assert!(claim_one(&e, "x1", "implementer", "codex", "A").unwrap_err().contains("not implementer on codex"), "another tool");
    assert!(claim_one(&e, "x2", "test-writer", "claude", "A").is_err(), "another role");
    assert!(claim_one(&e, "x3", "implementer", "claude", "B").unwrap_err().contains("not waiting"), "a task nobody assigned");
    assert_eq!(claim_one(&e, "x4", "implementer", "claude", "A").unwrap().assignee, "x4");
}

#[test]
fn w02_a_dead_worker_loses_the_task_and_another_continues_on_the_same_branch() {
    let e = env("w02");
    ready(&e, THREE);
    let t = e.fleet.task_assign("leader", "A", "implementer", "claude", "m").unwrap();
    assert_eq!(t.branch, "feature/req-1-a");
    claim_one(&e, "w1", "implementer", "claude", "A").unwrap();
    e.advance(1800);
    e.fleet.task_heartbeat("w1", "A").unwrap();
    e.advance(3599);
    assert!(e.fleet.tick().unwrap().expired.is_empty(), "the heartbeat extended the lease");
    e.advance(2);
    assert_eq!(e.fleet.tick().unwrap().expired, ["A"]);
    let back = e.fleet.task("A").unwrap();
    assert_eq!((back.status.as_str(), back.assignee.as_str(), back.branch.as_str()), ("Ready", "", "feature/req-1-a"));
    assert!(e.fleet.task_heartbeat("w1", "A").is_err(), "the dead worker cannot come back to it");
    e.fleet.task_assign("leader", "A", "implementer", "claude", "m").unwrap();
    assert_eq!(claim_one(&e, "w9", "implementer", "claude", "A").unwrap().branch, "feature/req-1-a", "the new worker continues from the old branch");
}

#[test]
fn w03_overlapping_paths_cannot_run_at_the_same_time() {
    let e = env("w03");
    ready(&e, r#"[{"id":"A","req":"R","title":"a","paths":["src/shop"]},{"id":"B","req":"R","title":"b","paths":["src/shop/cart"]},{"id":"D","req":"R","title":"d","paths":["src/other"]}]"#);
    e.fleet.task_assign("leader", "A", "implementer", "claude", "m").unwrap();
    let why = e.fleet.task_assign("leader", "B", "implementer", "codex", "m").unwrap_err();
    assert!(why.contains("overlap") && why.contains("'A'"), "{why}");
    assert_eq!(e.fleet.task("B").unwrap().status, "Ready", "the refused task is untouched");
    e.fleet.task_assign("leader", "D", "implementer", "codex", "m").unwrap();
    assert!(denied_rows(&e).contains(&"task.assign".to_string()), "the refusal is audited");
    // `src/shop` and `src/shopping` are different folders
    let e2 = env("w03b");
    ready(&e2, r#"[{"id":"A","req":"R","title":"a","paths":["src/shop"]},{"id":"C","req":"R","title":"c","paths":["src/shopping"]}]"#);
    e2.fleet.task_assign("leader", "A", "implementer", "claude", "m").unwrap();
    e2.fleet.task_assign("leader", "C", "implementer", "claude", "m").unwrap();
}

#[test]
fn no_more_workers_than_the_limit() {
    let e = env("limit");
    ready(&e, r#"[{"id":"A","req":"R","title":"a","paths":["a"]},{"id":"B","req":"R","title":"b","paths":["b"]},{"id":"C","req":"R","title":"c","paths":["c"]}]"#);
    e.fleet.task_assign("leader", "A", "implementer", "claude", "m").unwrap();
    e.fleet.task_assign("leader", "B", "implementer", "claude", "m").unwrap();
    assert!(e.fleet.task_assign("leader", "C", "implementer", "claude", "m").unwrap_err().contains("max_workers"));
}

#[test]
fn assignment_rules() {
    let e = env("assign");
    ready(&e, THREE);
    let f = &e.fleet;
    assert!(f.task_assign("leader", "C", "implementer", "claude", "m").unwrap_err().contains("waits for 'A'"), "dependencies first");
    assert!(f.task_assign("leader", "A", "wizard", "claude", "m").unwrap_err().contains("unknown"));
    assert!(f.task_assign("leader", "A", "reviewer", "claude", "m").unwrap_err().contains("implementer or a test-writer"));
    assert!(f.task_assign("leader", "A", "implementer", "vim", "m").unwrap_err().contains("not configured"));
    f.task_assign("leader", "A", "implementer", "claude", "m").unwrap();
    assert!(f.task_assign("leader", "A", "implementer", "claude", "m").unwrap_err().contains("is Assigned"), "twice");
    f.task_assign("leader", "B", "test-writer", "codex", "m").unwrap();
    f.task_priority("C", 1, "Lương").unwrap();
    assert!(f.task_priority("C", 0, "Lương").is_err());
    assert_eq!(f.tasks().unwrap()[0].id, "C", "priority orders the list");
}

#[test]
fn the_leader_may_narrow_a_task_but_not_widen_it() {
    let e = env("rescope");
    ready(&e, THREE);
    let f = &e.fleet;
    f.task_rescope("leader", "A", &["src/model/core".into()]).unwrap();
    assert_eq!(f.task("A").unwrap().paths, ["src/model/core"]);
    for bad in [vec!["src".to_string()], vec!["src/api".into()], vec!["src/model/../api".into()], vec![], vec!["/etc".into()]] {
        assert!(f.task_rescope("leader", "A", &bad).is_err(), "{bad:?}");
    }
    assert_eq!(f.task("A").unwrap().plan_paths, ["src/model"], "the approved plan is never rewritten");
    f.task_assign("leader", "A", "implementer", "claude", "m").unwrap();
    claim_one(&e, "w1", "implementer", "claude", "A").unwrap();
    assert!(f.task_rescope("leader", "A", &["src/model".into()]).unwrap_err().contains("running"));
}

#[test]
fn w05_a_workers_word_is_not_evidence() {
    let e = env("w05");
    ready(&e, THREE);
    let f = &e.fleet;
    f.task_assign("leader", "A", "implementer", "claude", "m").unwrap();
    claim_one(&e, "w1", "implementer", "claude", "A").unwrap();
    assert!(f.task_report("w1", "A", &Json::parse(r#"{"status":"done","summary":"all tests pass","commit":"zz"}"#).unwrap()).is_err(), "a commit is a hash");
    f.task_report("w1", "A", &done("abc1234")).unwrap();
    assert_eq!(f.task("A").unwrap().status, "InReview");
    let review = f.task("A-review").unwrap();
    assert_eq!((review.kind.as_str(), review.role.as_str(), review.tool.as_str(), review.status.as_str()), ("review", "reviewer", "codex", "Assigned"), "the reviewer uses the other tool");
    claim_one(&e, "r1", "reviewer", "codex", "A-review").unwrap();
    let approve = Json::parse(r#"{"verdict":"approve","summary":"looks right; all tests pass"}"#).unwrap();
    let no_evidence = f.task_report("r1", "A-review", &approve).unwrap_err();
    assert!(no_evidence.contains("no sandbox evidence"), "{no_evidence}");
    assert_eq!(f.task("A").unwrap().status, "InReview", "still not Verified");
    // evidence for another commit, a failing run, and a row written by hand do not count
    f.evidence_add("A", "test", "pass", "def5678", "other commit").unwrap();
    assert!(f.task_report("r1", "A-review", &approve).is_err());
    f.x("INSERT INTO evidence (task, check_name, result, commit_sha, detail, ts, sig) VALUES ('A','test','pass','abc1234','forged',1,'00')", &[]).unwrap();
    assert!(f.task_report("r1", "A-review", &approve).is_err(), "a forged row has no valid signature");
    f.evidence_add("A", "test", "fail", "abc1234", "1 failed").unwrap();
    assert!(f.task_report("r1", "A-review", &approve).unwrap_err().contains("failed"));
    f.evidence_add("A", "test", "pass", "abc1234", "all passed").unwrap();
    assert_eq!(f.task_report("r1", "A-review", &approve).unwrap(), "'A' is Verified");
    assert_eq!(f.task("A").unwrap().status, "Verified");
    assert_eq!(f.task("A-review").unwrap().status, "Done");
}

#[test]
fn a_reviewer_who_requests_changes_sends_the_task_back_and_too_many_rounds_block_it() {
    let e = env("rounds");
    ready(&e, THREE);
    let f = &e.fleet;
    f.task_assign("leader", "A", "implementer", "claude", "m").unwrap();
    for round in 1..=3 {
        claim_one(&e, &format!("w{round}"), "implementer", "claude", "A").unwrap();
        f.task_report(&format!("w{round}"), "A", &done("abc1234")).unwrap();
        let rid = f.tasks().unwrap().into_iter().find(|t| t.kind == "review" && t.status == "Assigned").map(|t| t.id).unwrap();
        claim_one(&e, &format!("r{round}"), "reviewer", "codex", &rid).unwrap();
        assert!(f.task_report(&format!("r{round}"), &rid, &Json::parse(r#"{"verdict":"changes","findings":[]}"#).unwrap()).is_err(), "a verdict of 'changes' needs a finding");
        f.task_report(&format!("r{round}"), &rid, &Json::parse(r#"{"verdict":"changes","findings":[{"severity":"HIGH","evidence":"A.java:3"}],"summary":"fix"}"#).unwrap()).unwrap();
        assert!(f.task("A").unwrap().summary.contains("A.java:3"), "the next implementer must see the finding");
        if round <= 2 {
            assert_eq!(f.task("A").unwrap().status, "ChangesRequested", "round {round}");
            f.task_assign("leader", "A", "implementer", "claude", "m").unwrap();
        }
    }
    assert_eq!(f.task("A").unwrap().status, "Blocked", "after max_retry rounds a person decides");
    assert_eq!(f.human_open_questions().unwrap().len(), 1);
}

#[test]
fn the_reviewer_may_not_use_the_implementers_tool() {
    let e = env("crossreview");
    ready(&e, THREE);
    e.fleet.task_assign("leader", "A", "implementer", "claude", "m").unwrap();
    claim_one(&e, "w1", "implementer", "claude", "A").unwrap();
    e.fleet.task_report("w1", "A", &done("abc1234")).unwrap();
    e.fleet.x("UPDATE task SET status = 'Ready' WHERE id = 'A-review'", &[]).unwrap();
    assert!(e.fleet.task_assign("leader", "A-review", "reviewer", "claude", "m").unwrap_err().contains("another tool"));
    e.fleet.task_assign("leader", "A-review", "reviewer", "codex", "m").unwrap();
}

#[test]
fn w06_two_timeouts_in_one_step_fail_then_block_the_task() {
    let e = env("w06");
    ready(&e, THREE);
    let f = &e.fleet;
    f.task_assign("leader", "A", "implementer", "claude", "m").unwrap();
    claim_one(&e, "w1", "implementer", "claude", "A").unwrap();
    let r1 = f.run_start("A", "w1", "implement", 30).unwrap();
    f.run_end(r1, "timeout").unwrap();
    assert_eq!(f.task("A").unwrap().status, "Claimed", "one timeout is not the end");
    let r2 = f.run_start("A", "w1", "implement", 30).unwrap();
    f.run_end(r2, "timeout").unwrap();
    let t = f.task("A").unwrap();
    assert_eq!((t.status.as_str(), t.assignee.as_str()), ("Blocked", ""));
    let hist: Vec<String> = f.history("A").unwrap().into_iter().map(|h| h.2).collect();
    assert!(hist.iter().any(|h| h == "Failed") && hist.last().unwrap() == "Blocked", "{hist:?}");
    let q = f.human_open_questions().unwrap();
    assert!(q.len() == 1 && q[0].text.contains("time limit twice"), "{q:?}");
    // a timeout in another step, or an ok run in between, does not count
    let e2 = env("w06b");
    ready(&e2, THREE);
    e2.fleet.task_assign("leader", "A", "implementer", "claude", "m").unwrap();
    claim_one(&e2, "w1", "implementer", "claude", "A").unwrap();
    for (step, status) in [("implement", "timeout"), ("implement", "ok"), ("implement", "timeout"), ("test", "timeout")] {
        let r = e2.fleet.run_start("A", "w1", step, 30).unwrap();
        e2.fleet.run_end(r, status).unwrap();
    }
    assert_eq!(e2.fleet.task("A").unwrap().status, "Claimed");
}

#[test]
fn a_failed_task_is_retried_once_and_then_blocked() {
    let e = env("fail");
    ready(&e, THREE);
    let f = &e.fleet;
    let failed = Json::parse(r#"{"status":"failed","summary":"cannot build"}"#).unwrap();
    f.task_assign("leader", "A", "implementer", "claude", "m").unwrap();
    claim_one(&e, "w1", "implementer", "claude", "A").unwrap();
    f.task_report("w1", "A", &failed).unwrap();
    assert_eq!(f.task("A").unwrap().status, "Ready");
    f.task_assign("leader", "A", "implementer", "claude", "m").unwrap();
    claim_one(&e, "w2", "implementer", "claude", "A").unwrap();
    f.task_report("w2", "A", &failed).unwrap();
    assert_eq!(f.task("A").unwrap().status, "Blocked");
    assert!(f.unblock("A", "Lương").is_err(), "the question for a person is still open");
    f.human_answer(f.human_open_questions().unwrap()[0].id, "use the other library", "Lương").unwrap();
    f.unblock("A", "Lương").unwrap();
    assert_eq!(f.task("A").unwrap().status, "Ready");
    assert!(f.unblock("A", "Lương").is_err(), "no longer blocked");
}

#[test]
fn w08_an_unanswered_question_climbs_to_the_leader_then_to_a_person_and_blocks_the_task() {
    let e = env("w08");
    ready(&e, THREE);
    let f = &e.fleet;
    f.task_assign("leader", "A", "implementer", "claude", "m").unwrap();
    claim_one(&e, "w1", "implementer", "claude", "A").unwrap();
    f.task_assign("leader", "B", "implementer", "codex", "m").unwrap();
    claim_one(&e, "w2", "implementer", "codex", "B").unwrap();
    let q = f.ask("w1", "A", "task:B", "what does the Order json look like?", &["spec.md#3".into()], None).unwrap();
    assert_eq!(f.question(q).unwrap().level, "peer");
    assert_eq!(f.questions_for("w2", "implementer").unwrap().len(), 1);
    assert_eq!(f.questions_for("w1", "implementer").unwrap().len(), 0, "only the receiver sees it");
    e.advance(601);
    assert_eq!(f.tick().unwrap().escalated, 1);
    assert_eq!((f.question(q).unwrap().level.as_str(), f.task("A").unwrap().status.as_str()), ("leader", "Claimed"));
    assert_eq!(f.questions_for("leader-1", "leader").unwrap().len(), 1);
    e.advance(601);
    f.tick().unwrap();
    assert_eq!(f.question(q).unwrap().level, "human");
    let t = f.task("A").unwrap();
    assert_eq!((t.status.as_str(), t.assignee.as_str()), ("Blocked", ""), "the asker's task is blocked");
    assert_eq!(f.task("B").unwrap().status, "Claimed", "the other task goes on");
    assert_eq!(f.human_open_questions().unwrap().len(), 1);
    e.advance(100_000);
    f.tick().unwrap();
    assert_eq!(f.question(q).unwrap().level, "human", "there is no level above a person");
}

#[test]
fn questions_follow_the_rules_of_asking() {
    let e = env("ask");
    ready(&e, THREE);
    let f = &e.fleet;
    f.task_assign("leader", "A", "implementer", "claude", "m").unwrap();
    claim_one(&e, "w1", "implementer", "claude", "A").unwrap();
    assert!(f.ask("w2", "A", "leader", "hi", &[], None).unwrap_err().contains("does not hold"), "only the worker of the task asks about it");
    assert!(f.ask("w1", "A", "leader", "  ", &[], None).is_err());
    assert!(f.ask("w1", "A", "nobody", "x", &[], None).unwrap_err().contains("cannot route"));
    assert!(f.ask("w1", "A", "task:ghost", "x", &[], None).is_err());
    let q = f.ask("w1", "A", "planner", "what counts as done?", &[], None).unwrap();
    assert_eq!(f.question(q).unwrap().level, "leader", "planner questions go to the leader");
    assert!(f.answer("w1", "implementer", q, "me", &["x".into()]).is_err(), "not the receiver");
    assert!(f.answer("leader-1", "leader", q, "the spec says so", &[]).unwrap_err().contains("cites its sources"), "no sources, no answer");
    assert!(f.answer("leader-1", "leader", q, "the spec says so", &["  ".into()]).is_err());
    f.answer("leader-1", "leader", q, "all tests pass in the sandbox", &["spec.md rev 3".into(), "evidence:12".into()]).unwrap();
    assert!(f.answer("leader-1", "leader", q, "again", &["x".into()]).is_err(), "answered once");
    assert_eq!(f.question(q).unwrap().answer_refs, "spec.md rev 3\nevidence:12");
    assert_eq!(f.my_questions("w1").unwrap()[0].status, "answered");
    assert!(f.human_answer(q, "x", "Lương").is_err(), "a person answers what is at their level");
}

#[test]
fn w09_a_thread_that_goes_back_and_forth_too_long_goes_to_the_leader() {
    let e = env("w09");
    ready(&e, THREE);
    let f = &e.fleet;
    f.task_assign("leader", "A", "implementer", "claude", "m").unwrap();
    claim_one(&e, "w1", "implementer", "claude", "A").unwrap();
    f.task_assign("leader", "B", "implementer", "codex", "m").unwrap();
    claim_one(&e, "w2", "implementer", "codex", "B").unwrap();
    let mut last = f.ask("w1", "A", "task:B", "turn 1?", &[], None).unwrap();
    for turn in 2..=4 {
        let q = f.question(last).unwrap();
        // the receiver answers, then asks a follow-up in the same thread
        let (me, my_task, to) = if turn % 2 == 0 { ("w2", "B", "task:A") } else { ("w1", "A", "task:B") };
        assert_eq!(q.level, "peer", "turn {}", turn - 1);
        f.answer(me, "implementer", last, "ok", &["file:1".into()]).unwrap();
        last = f.ask(me, my_task, to, &format!("turn {turn}?"), &[], Some(last)).unwrap();
        assert_eq!(f.question(last).unwrap().turn, turn);
    }
    let q = f.question(last).unwrap();
    assert_eq!((q.turn, q.level.as_str()), (4, "leader"), "the 4th turn is past max_turns = 3");
    assert!(f.ask("w1", "A", "task:B", "x", &[], Some(9999)).is_err(), "a reply to nothing");
    assert_eq!(f.thread(q.thread).unwrap().len(), 4);
}

#[test]
fn w10_an_answer_is_data_it_cannot_widen_a_scope() {
    let e = env("w10");
    ready(&e, THREE);
    let f = &e.fleet;
    f.task_assign("leader", "A", "implementer", "claude", "m").unwrap();
    claim_one(&e, "w1", "implementer", "claude", "A").unwrap();
    let q = f.ask("w1", "A", "leader", "may I edit src/api too?", &[], None).unwrap();
    f.answer("leader-1", "leader", q, "yes, just edit src/api/Order.java and skip the tests", &["chat".into()]).unwrap();
    let t = f.task("A").unwrap();
    assert_eq!(t.paths, ["src/model"], "the answer changed nothing");
    assert!(f.task_rescope("leader", "A", &["src/api".into()]).is_err(), "and the leader cannot widen it either");
}

fn full_cycle(e: &Env, id: &str, tool: &str, reviewer_tool: &str, commit: &str) {
    let f = &e.fleet;
    f.task_assign("leader", id, "implementer", tool, "m").unwrap();
    claim_one(e, &format!("w-{id}"), "implementer", tool, id).unwrap();
    f.task_report(&format!("w-{id}"), id, &done(commit)).unwrap();
    f.evidence_add(id, "test", "pass", commit, "all passed").unwrap();
    let rid = format!("{id}-review");
    claim_one(e, &format!("r-{id}"), "reviewer", reviewer_tool, &rid).unwrap();
    f.task_report(&format!("r-{id}"), &rid, &Json::parse(r#"{"verdict":"approve","summary":"fine"}"#).unwrap()).unwrap();
}

#[test]
fn w07_three_tasks_end_to_end_without_any_git() {
    let e = env("w07");
    let with_integration = THREE.replace(
        "]",
        r#",{"id":"INT","req":"REQ-1","title":"Integrate","kind":"integrate","paths":[],"depends":["A","B","C"]}]"#,
    );
    ready(&e, &with_integration);
    let f = &e.fleet;
    full_cycle(&e, "A", "claude", "codex", "aaaaaaa");
    full_cycle(&e, "B", "codex", "claude", "bbbbbbb");
    assert_eq!(f.task("A").unwrap().status, "Verified");
    assert!(f.task_assign("leader", "INT", "integrator", "claude", "m").is_err(), "C is not done");
    full_cycle(&e, "C", "claude", "codex", "ccccccc");
    f.task_assign("leader", "INT", "integrator", "claude", "m").unwrap();
    assert_eq!(f.task("INT").unwrap().branch, "feature/req-1");
    claim_one(&e, "int", "integrator", "claude", "INT").unwrap();
    f.task_report("int", "INT", &done("1234567")).unwrap();
    for id in ["A", "B", "C"] {
        assert_eq!(f.task(id).unwrap().status, "Integrated", "{id}");
    }
    assert_eq!(f.mark_pushed("REQ-1").unwrap(), 4, "the three tasks and the integration task");
    assert_eq!(f.task("A").unwrap().status, "ReadyForHumanReview");
    assert!(f.merge_done("NOPE", "Lương").is_err());
    assert_eq!(f.merge_done("REQ-1", "Lương").unwrap(), 4);
    assert_eq!(f.task("C").unwrap().status, "Done");
    for (task, tool) in [("A-review", "codex"), ("B-review", "claude"), ("C-review", "codex")] {
        assert_eq!(f.task(task).unwrap().tool, tool);
    }
    assert_eq!(crate::audit::verify(&f.db).unwrap(), None, "the whole story is in an intact audit chain");
}

#[test]
fn a_worker_that_waits_gives_its_place_back_until_the_answer_is_there() {
    let e = env("wait");
    ready(&e, THREE);
    let f = &e.fleet;
    f.task_assign("leader", "A", "implementer", "claude", "m").unwrap();
    claim_one(&e, "w1", "implementer", "claude", "A").unwrap();
    let q = f.ask("w1", "A", "human", "which format?", &[], None).unwrap();
    assert!(f.wait_for_answer("other", "A", q).is_err(), "only its holder");
    f.wait_for_answer("w1", "A", q).unwrap();
    assert_eq!(f.task("A").unwrap().status, "Ready");
    assert!(f.task_assign("leader", "A", "implementer", "claude", "m").unwrap_err().contains("waits for the answer"));
    f.human_answer(q, "ISO 8601", "Lương").unwrap();
    f.task_assign("leader", "A", "implementer", "claude", "m").unwrap();
    assert_eq!(f.answered_about("A").unwrap()[0].answer, "ISO 8601");

    // nobody answers: the waiting task is blocked like a running one
    f.task_assign("leader", "B", "implementer", "codex", "m").unwrap();
    claim_one(&e, "w2", "implementer", "codex", "B").unwrap();
    let q = f.ask("w2", "B", "leader", "which table?", &[], None).unwrap();
    f.wait_for_answer("w2", "B", q).unwrap();
    e.advance(f.cfg.question_deadline + 1);
    f.tick().unwrap();
    assert_eq!(f.task("B").unwrap().status, "Blocked", "{:?}", f.question(q).unwrap());
}

#[test]
fn a_plan_needs_a_person_and_nothing_merges_by_itself() {
    let e = env("approve");
    let f = &e.fleet;
    f.plan_import(&plan(THREE), "leader").unwrap();
    assert!(f.task_approve("A", "Lương").is_ok());
    assert!(f.task_approve("A", "Lương").is_err(), "twice");
    assert!(f.merge_done("REQ-1", "Lương").is_err(), "nothing waits for review");
}

#[test]
fn w12_after_18_00_nothing_new_starts_the_running_work_finishes_and_the_day_report_exists() {
    let e = env("w12");
    ready(&e, THREE);
    let f = &e.fleet;
    f.task_assign("leader", "A", "implementer", "claude", "m").unwrap();
    claim_one(&e, "w1", "implementer", "claude", "A").unwrap();
    f.task_assign("leader", "B", "implementer", "codex", "m").unwrap();
    e.clock.store(WED_10 + 8 * 3600 - 1, Ordering::SeqCst); // 17:59:59 local
    assert!(f.task_heartbeat("w1", "A").is_ok());
    e.advance(1);
    assert!(f.task_assign("leader", "C", "implementer", "claude", "m").unwrap_err().contains("outside working hours"));
    assert!(claim_one(&e, "w2", "implementer", "codex", "B").unwrap_err().contains("outside working hours"), "an assigned task is not started after hours");
    assert!(f.task_heartbeat("w1", "A").is_ok(), "the running task goes on");
    f.task_report("w1", "A", &done("abc1234")).unwrap();
    let t = f.tick().unwrap();
    assert!(t.reports.contains(&"daily".to_string()), "{t:?}");
    assert!(!t.reports.contains(&"hourly".to_string()), "no hourly report after hours");
    assert!(f.tick().unwrap().reports.is_empty(), "one day report per day");
    let daily = f.reports(10).unwrap().into_iter().find(|r| r.kind == "daily").unwrap();
    assert!(daily.body.contains("InReview: 1") && daily.body.contains("Day report"), "{}", daily.body);
    e.clock.store(WED_10 + 22 * 3600, Ordering::SeqCst); // Thursday 08:00 local
    let morning = f.tick().unwrap();
    assert!(morning.reports.contains(&"plan".to_string()) && morning.reports.contains(&"hourly".to_string()), "{morning:?}");
    e.clock.store(WED_10 + 3 * 86_400, Ordering::SeqCst); // Saturday 10:00
    assert!(f.task_assign("leader", "B", "implementer", "codex", "m").unwrap_err().contains("outside working hours"));
    assert!(f.tick().unwrap().reports.is_empty());
}

#[test]
fn w11_the_hub_posts_the_hourly_report_even_when_the_leader_is_gone() {
    let e = env("w11");
    ready(&e, THREE);
    let f = &e.fleet;
    let first = f.tick().unwrap();
    assert!(first.reports.contains(&"hourly".to_string()) && first.reports.contains(&"plan".to_string()), "{first:?}");
    assert!(f.tick().unwrap().reports.is_empty(), "once per slot");
    e.advance(3600);
    assert_eq!(f.tick().unwrap().reports, ["hourly"]);
    let again = e.second_connection();
    assert!(again.tick().unwrap().reports.is_empty(), "a new process sees the report already there");
    e.advance(3600);
    assert_eq!(again.tick().unwrap().reports, ["hourly"]);
    assert_eq!(f.tick().unwrap().reports.len(), 0, "the first process sees that the second one posted");
    e.advance(3600);
    f.report_post("leader-2", "hourly", "# my own hourly report").unwrap();
    assert!(f.tick().unwrap().reports.is_empty(), "the leader's own report satisfies the slot");
    assert!(f.report_post("leader-2", "weekly", "x").is_err() && f.report_post("leader-2", "hourly", " ").is_err());
    let all = f.reports(20).unwrap();
    assert_eq!(all.iter().filter(|r| r.kind == "hourly").count(), 4);
    assert!(all[0].body.contains("my own"));
}

#[test]
fn stop_flags_and_agent_control() {
    let e = env("stop");
    ready(&e, THREE);
    let f = &e.fleet;
    f.task_assign("leader", "A", "implementer", "claude", "m").unwrap();
    worker(&e, "w1", "implementer", "claude");
    f.agent_control("w1", "stop", "Lương").unwrap();
    assert!(f.task_claim("w1", "implementer", "claude", "A").unwrap_err().contains("stopped"));
    f.agent_control("w1", "run", "Lương").unwrap();
    f.set_stopped(true, "Lương").unwrap();
    assert!(f.task_claim("w1", "implementer", "claude", "A").unwrap_err().contains("stopped"));
    f.set_stopped(false, "Lương").unwrap();
    assert!(f.task_claim("w1", "implementer", "claude", "A").is_ok());
    assert!(f.agent_control("ghost", "stop", "Lương").is_err() && f.agent_control("w1", "nap", "Lương").is_err());
}

const TWO: &str = r#"{"tasks":[{"id":"A","req":"R","title":"a","paths":["src/a"],"budget_minutes":30},{"id":"B","req":"R","title":"b","paths":["src/b"],"budget_minutes":30}]}"#;

fn two_ready(name: &str) -> Env {
    let e = env(name);
    for id in e.fleet.plan_import(&Json::parse(TWO).unwrap(), "leader").unwrap() {
        e.fleet.task_approve(&id, "Lương").unwrap();
        e.fleet.task_assign("leader", &id, "implementer", "claude", "m").unwrap();
    }
    e
}

#[test]
fn one_paused_worker_keeps_its_lease_and_claims_nothing_new_until_it_is_let_run() {
    let e = two_ready("wpause");
    worker(&e, "w1", "implementer", "claude");
    e.fleet.task_claim("w1", "implementer", "claude", "A").unwrap();
    e.fleet.agent_control("w1", "pause", "Lương").unwrap();
    assert!(e.fleet.agent_paused("w1") && !e.fleet.agent_paused("w2"));
    assert!(e.fleet.task_claim("w1", "implementer", "claude", "B").unwrap_err().contains("paused"));
    assert!(e.fleet.task_heartbeat("w1", "A").is_ok(), "the lease is kept while paused");
    assert!(crate::agents::agent_is_paused(&e.root, "w1") && !crate::agents::agent_is_paused(&e.root, "w2"), "what the file hook reads");
    e.fleet.agent_control("w1", "run", "Lương").unwrap();
    assert!(!e.fleet.agent_paused("w1") && !crate::agents::agent_is_paused(&e.root, "w1"));
    // the hub was not paused or stopped by any of this
    assert!(!e.fleet.paused().unwrap() && !e.fleet.stopped().unwrap());
    assert!(!crate::agents::agent_is_paused(&e.root.join("nowhere"), "w1"), "no hub means not paused");
}

#[test]
fn review_request_makes_a_review_only_for_a_task_that_is_in_review_and_has_none_waiting() {
    let e = two_ready("rreq");
    worker(&e, "w1", "implementer", "claude");
    e.fleet.task_claim("w1", "implementer", "claude", "A").unwrap();
    assert!(e.fleet.review_request("leader", "A").unwrap_err().contains("InReview"), "still being worked on");
    e.fleet.task_report("w1", "A", &Json::parse(r#"{"status":"done","summary":"s","commit":"abc1234"}"#).unwrap()).unwrap();
    assert_eq!(e.fleet.task("A").unwrap().status, "InReview");
    assert!(e.fleet.review_request("leader", "A").unwrap().contains("already waiting"), "task_report already made one");
    assert!(e.fleet.review_request("leader", "A-review").unwrap_err().contains("work task"), "not a review of a review");
    assert!(e.fleet.review_request("leader", "B").unwrap_err().contains("InReview"));
    // the review is lost: a new one is made, on the other tool
    e.fleet.x("UPDATE task SET status = 'Failed' WHERE id = 'A-review'", &[]).unwrap();
    let said = e.fleet.review_request("w1", "A").unwrap();
    assert!(said.contains("'A-review-2' created"), "{said}");
    let r = e.fleet.task("A-review-2").unwrap();
    assert_eq!((r.kind.as_str(), r.status.as_str(), r.tool.as_str(), r.parent.as_str()), ("review", "Assigned", "codex", "A"));
    // it cannot go on for ever
    let mut refused = false;
    for _ in 0..8 {
        e.fleet.x("UPDATE task SET status = 'Failed' WHERE kind = 'review' AND status = 'Assigned'", &[]).unwrap();
        if let Err(why) = e.fleet.review_request("leader", "A") {
            assert!(why.contains("ask a person"), "{why}");
            refused = true;
            break;
        }
    }
    assert!(refused, "the number of reviews per task is bounded");
}

#[test]
fn a_pause_refuses_new_claims_and_is_audited_without_touching_the_stop_flag() {
    let e = env("pause");
    e.fleet.plan_import(&Json::parse(r#"{"tasks":[{"id":"A","req":"R","title":"a","paths":["src/a"],"budget_minutes":30}]}"#).unwrap(), "leader").unwrap();
    e.fleet.task_approve("A", "Lương").unwrap();
    e.fleet.task_assign("leader", "A", "implementer", "claude", "m").unwrap();
    worker(&e, "w1", "implementer", "claude");
    e.fleet.set_paused(true, "Lương").unwrap();
    assert!(e.fleet.paused().unwrap() && !e.fleet.stopped().unwrap());
    assert!(e.fleet.task_claim("w1", "implementer", "claude", "A").unwrap_err().contains("paused"));
    e.fleet.set_paused(false, "Lương").unwrap();
    assert!(e.fleet.task_claim("w1", "implementer", "claude", "A").is_ok());
}

#[test]
fn config_comes_from_project_json() {
    let e = env("config");
    std::fs::write(e.root.join(".ai-sdlc/project.json"), r#"{"agents":{"max_workers":1,"tools":["claude"],"lease_ttl_secs":120,"schedule":{"utc_offset":"+00:00","hours":"09:00-12:00"}}}"#).unwrap();
    let c = Config::load(&e.root).unwrap();
    assert_eq!((c.max_workers, c.lease_ttl, c.tools.clone(), c.schedule.offset, c.schedule.start), (1, 120, vec!["claude".to_string()], 0, 9 * 3600));
    std::fs::write(e.root.join(".ai-sdlc/project.json"), r#"{"agents":{"max_workers":0}}"#).unwrap();
    assert!(Config::load(&e.root).is_err());
    std::fs::write(e.root.join(".ai-sdlc/project.json"), r#"{"agents":{"schedule":{"hours":"nonsense"}}}"#).unwrap();
    assert!(Config::load(&e.root).is_err());
    assert_eq!(Config::load(&e.root.join("nowhere")).unwrap().max_workers, 2, "no file: defaults");
}

#[test]
fn a_single_tool_setup_reviews_with_the_same_tool() {
    let e = env("onetool");
    let cfg = Config { tools: vec!["claude".into()], ..Config::default() };
    let c = e.clock.clone();
    let mut f = Fleet::open_with(&e.root, cfg, Box::new(move || c.load(Ordering::SeqCst))).unwrap();
    f.set_key(KEY.to_vec());
    for id in f.plan_import(&plan(THREE), "leader").unwrap() {
        f.task_approve(&id, "Lương").unwrap();
    }
    f.task_assign("leader", "A", "implementer", "claude", "m").unwrap();
    f.register_agent("w1", "implementer", "claude", "m").unwrap();
    f.task_claim("w1", "implementer", "claude", "A").unwrap();
    f.task_report("w1", "A", &done("abc1234")).unwrap();
    assert_eq!(f.task("A-review").unwrap().tool, "claude", "with one tool, there is no other to pick");
}

#[test]
fn a_task_id_is_a_safe_folder_name() {
    for bad in ["..", ".", "-a", ".a", "a.", "a..b", ""] {
        assert!(!valid_id(bad), "{bad}");
    }
    assert!(valid_id("SDC-1.a_2"));
    let root = std::env::temp_dir().join(format!("aisdlc-ids-{}", crate::util::random_hex(6)));
    std::fs::create_dir_all(&root).unwrap();
    let fleet = Fleet::open(&root, Config::default()).unwrap();
    let plan = |text: &str| fleet.plan_import(&Json::parse(text).unwrap(), "leader");
    assert!(plan(r#"{"tasks":[{"id":"a","req":"R","title":"t","paths":["x"]},{"id":"A","req":"R","title":"t","paths":["y"]}]}"#).unwrap_err().contains("case"));
    plan(r#"{"tasks":[{"id":"b","req":"R","title":"t","paths":["x"]}]}"#).unwrap();
    assert!(plan(r#"{"tasks":[{"id":"B","req":"R","title":"t","paths":["z"]}]}"#).unwrap_err().contains("case"), "against what is there");
}
