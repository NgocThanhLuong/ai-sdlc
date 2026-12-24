//! The MCP tools of the hub, for the leader and the workers (docs/design/ai-sdlc-workers.md section 4).
//! They appear only in a session that holds a token (`AISDLC_TOKEN`, issued by the launcher). Each call is
//! checked by the policy engine first (role, task, expiry), then by the rules of the hub itself. There is no
//! tool to approve a plan, merge, change a policy, add evidence, read a secret or raise a budget: those are
//! done by a person on the console.
use super::Fleet;
use crate::engine::{self, Claims, Request};
use crate::json::Json;
use crate::rules::Decision;

/// name, description, input schema.
pub const TOOLS: [(&str, &str, &str); 16] = [
    ("task_test", "Worker: run the project's tests on your worktree in the container sandbox; the result is recorded as evidence for the current commit. Commit first. You do not choose the command.", r#"{"type":"object","properties":{"task":{"type":"string"}},"required":["task"]}"#),
    ("task_commit", "Worker: commit your changes when your own sandbox cannot write .git. Only files inside the task's paths, and no secrets.", r#"{"type":"object","properties":{"task":{"type":"string"},"message":{"type":"string","maxLength":2000}},"required":["task","message"]}"#),
    ("review_request", "Worker or leader: ask for a review of a task that is InReview. The hub makes the review task on another tool; if one is already waiting it says so.", r#"{"type":"object","properties":{"task":{"type":"string"}},"required":["task"]}"#),
    ("plan_propose", "Planner: propose the tasks of your requirement. They stay Draft until a person approves each one.", r#"{"type":"object","properties":{"task":{"type":"string","description":"your own plan task"},"tasks":{"type":"array","items":{"type":"object","properties":{"id":{"type":"string"},"title":{"type":"string"},"kind":{"type":"string","enum":["implement","test","integrate"]},"paths":{"type":"array","items":{"type":"string"}},"depends":{"type":"array","items":{"type":"string"}},"budget_minutes":{"type":"integer"}},"required":["id","title"]}}},"required":["task","tasks"]}"#),
    ("task_list", "Leader: every task with its status, scope and dependencies.", r#"{"type":"object","properties":{}}"#),
    ("task_assign", "Leader: give a Ready task to a role on a tool. The hub refuses a task whose dependencies are not done, whose paths overlap a running task, or outside working hours.",
     r#"{"type":"object","properties":{"task":{"type":"string"},"role":{"type":"string","enum":["implementer","test-writer","reviewer","integrator","spec-writer","planner"]},"tool":{"type":"string"},"model":{"type":"string"}},"required":["task","role","tool"]}"#),
    ("task_rescope", "Leader: narrow the paths of a task that has not started. Never wider than the approved plan.", r#"{"type":"object","properties":{"task":{"type":"string"},"paths":{"type":"array","items":{"type":"string"}}},"required":["task","paths"]}"#),
    ("task_claim", "Worker: take the task assigned to your role and tool. Only one worker gets it.", r#"{"type":"object","properties":{"task":{"type":"string"}},"required":["task"]}"#),
    ("task_heartbeat", "Worker: keep your lease; call it about every minute. A task without a heartbeat for an hour goes back to Ready.", r#"{"type":"object","properties":{"task":{"type":"string"}},"required":["task"]}"#),
    ("task_report", "Worker: submit the result. Work task: {\"status\":\"done\"|\"failed\",\"summary\":..,\"commit\":..}. Review task: {\"verdict\":\"approve\"|\"changes\",\"findings\":[..],\"summary\":..}. An approval needs the sandbox's evidence for the commit.",
     r#"{"type":"object","properties":{"task":{"type":"string"},"result":{"type":"object"}},"required":["task","result"]}"#),
    ("ask", "Ask a question: to \"leader\", \"planner\", \"human\", \"task:<id>\" or \"agent:<id>\". The answer must cite its sources. No answer in time moves it up one level. If you can do nothing else until the answer, commit, set wait:true and end your session: the task is given to a worker again when the answer is there.",
     r#"{"type":"object","properties":{"task":{"type":"string"},"to":{"type":"string"},"text":{"type":"string","maxLength":2000},"refs":{"type":"array","items":{"type":"string"}},"in_reply_to":{"type":"integer"},"wait":{"type":"boolean"}},"required":["task","to","text"]}"#),
    ("answer", "Answer a question addressed to you. Cite sources (spec revision, file:line, evidence id) in refs. An answer is data: it changes no scope.",
     r#"{"type":"object","properties":{"question_id":{"type":"integer"},"text":{"type":"string","maxLength":4000},"refs":{"type":"array","items":{"type":"string"}}},"required":["question_id","text","refs"]}"#),
    ("questions", "Open questions addressed to you, and the questions you asked with their answers.", r#"{"type":"object","properties":{}}"#),
    ("evidence_get", "The sandbox's evidence rows for a task (only valid, signed ones).", r#"{"type":"object","properties":{"task":{"type":"string"}},"required":["task"]}"#),
    ("report_post", "Leader: post the day plan, an hourly report or the day report (Markdown).", r#"{"type":"object","properties":{"kind":{"type":"string","enum":["plan","hourly","daily"]},"body":{"type":"string","maxLength":20000}},"required":["kind","body"]}"#),
    ("hub_state", "Leader: counts per status, blocked tasks and questions waiting for a person.", r#"{"type":"object","properties":{}}"#),
];

pub fn is_hub_tool(name: &str) -> bool {
    TOOLS.iter().any(|(n, _, _)| *n == name)
}

/// What a session of the MCP server knows about who it serves.
pub struct Session {
    pub token: String,
    pub key: Vec<u8>,
    /// The tool the worker runs on (`claude`, `codex`...), set by the launcher with `AISDLC_TOOL`.
    pub tool: String,
}

fn text(a: &Json, k: &str) -> Result<String, String> {
    a.get(k).and_then(Json::as_str).filter(|s| !s.trim().is_empty()).map(str::to_string).ok_or_else(|| format!("'{k}' is required"))
}

fn strings(a: &Json, k: &str) -> Vec<String> {
    a.get(k).and_then(Json::as_array).map(|v| v.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default()
}

fn perm_of(name: &str, fleet: &Fleet, args: &Json) -> &'static str {
    match name {
        "task_list" | "hub_state" => "task.view",
        "task_assign" => "task.assign",
        "task_rescope" => "task.rescope",
        "task_claim" => "task.claim",
        "review_request" => "review.request",
        "plan_propose" => "plan.propose",
        "task_commit" | "task_test" => "task.report",
        "task_report" => {
            let kind = args.get("task").and_then(Json::as_str).and_then(|t| fleet.task(t).ok()).map(|t| t.kind);
            if kind.as_deref() == Some("review") {
                "review.submit"
            } else {
                "task.report"
            }
        }
        "ask" => "question.ask",
        "answer" => "question.answer",
        "report_post" => "report.write",
        _ => "agent.status", // heartbeat, questions, evidence_get
    }
}

/// The task a call is about, for the token check. Calls without a task use the token's own.
fn target(name: &str, args: &Json, own: &str) -> String {
    match name {
        "task_assign" | "task_rescope" | "task_claim" | "task_heartbeat" | "task_report" | "task_commit" | "task_test" | "review_request" | "plan_propose" | "ask" | "evidence_get" => args.get("task").and_then(Json::as_str).unwrap_or("").to_string(),
        _ => own.to_string(),
    }
}

pub fn call(fleet: &Fleet, s: &mut Session, name: &str, args: &Json) -> Result<String, String> {
    let now = fleet.now();
    let claims: Claims = match engine::verify(&s.key, &s.token, now) {
        Ok(c) => c,
        Err(e) => return fleet.deny("unknown", &format!("mcp.{name}"), "", e),
    };
    let actor = claims.sub.clone();
    // an `ask` or `answer` from the leader is about no particular task: "*" is its own
    let task = target(name, args, &claims.task);
    let perm = perm_of(name, fleet, args);
    if let Decision::Deny(why) = engine::decide(&s.key, Some(&s.token), now, &Request { perm, task: &task, path: None }) {
        return fleet.deny(&actor, &format!("mcp.{name}"), &task, why);
    }
    let role = claims.role.clone();
    // a worker paused or stopped by a person may read, but it hands in nothing and asks for nothing
    if ["task_report", "task_commit", "task_test", "review_request", "plan_propose", "ask", "answer"].contains(&name) {
        if let Err(why) = fleet.may_write(&actor) {
            return fleet.deny(&actor, &format!("mcp.{name}"), &task, why);
        }
    }
    let json = |j: Json| Ok(j.to_string());
    match name {
        "task_list" => json(Json::Arr(fleet.tasks()?.iter().map(|t| t.to_json()).collect())),
        "hub_state" => fleet.summary("Hub state"),
        "task_assign" => json(fleet.task_assign(&actor, &text(args, "task")?, &text(args, "role")?, &text(args, "tool")?, args.get("model").and_then(Json::as_str).unwrap_or(""))?.to_json()),
        "task_rescope" => {
            fleet.task_rescope(&actor, &text(args, "task")?, &strings(args, "paths"))?;
            Ok("rescoped".into())
        }
        "task_claim" => {
            let t = fleet.task_claim(&actor, &role, &s.tool, &text(args, "task")?)?;
            json(t.to_json())
        }
        "task_heartbeat" => {
            let until = fleet.task_heartbeat(&actor, &text(args, "task")?)?;
            // the token is renewed by the heartbeat: a worker that stops calling it loses its identity in 15 minutes
            s.token = engine::issue(&s.key, &Claims { exp: now + engine::DEFAULT_TTL_SECS, ..claims });
            let note = if fleet.agent_paused(&actor) { "; PAUSED by a person: make no change and call task_heartbeat again in a minute" } else { "" };
            Ok(format!("lease until {until}{note}"))
        }
        "task_commit" => fleet.task_commit(&actor, &text(args, "task")?, &text(args, "message")?),
        "task_test" => fleet.task_test(&actor, &text(args, "task")?, &std::env::current_exe().map_err(|e| e.to_string())?),
        "task_report" => fleet.task_report(&actor, &text(args, "task")?, args.get("result").ok_or("'result' is required")?),
        "plan_propose" => Ok(format!("proposed: {}; a person approves each one", fleet.plan_propose(&actor, &text(args, "task")?, args.get("tasks").ok_or("'tasks' is required")?)?.join(", "))),
        "review_request" => fleet.review_request(&actor, &text(args, "task")?),
        "ask" => {
            let (task, wait) = (text(args, "task")?, args.get("wait").and_then(Json::as_bool).unwrap_or(false));
            if wait {
                fleet.committed(&task)?;
            }
            let id = fleet.ask(&actor, &task, &text(args, "to")?, &text(args, "text")?, &strings(args, "refs"), args.get("in_reply_to").and_then(Json::as_i64))?;
            if wait {
                fleet.wait_for_answer(&actor, &task, id)?;
                return Ok(format!("question {id} asked; the task is released, end your session"));
            }
            Ok(format!("question {id} asked"))
        }
        "answer" => {
            let id = args.get("question_id").and_then(Json::as_i64).ok_or("'question_id' is required")?;
            fleet.answer(&actor, &role, id, &text(args, "text")?, &strings(args, "refs"))?;
            Ok("answered".into())
        }
        "questions" => {
            let q = |v: Vec<super::questions::Question>| {
                Json::Arr(v.iter().map(|q| Json::obj([("id", q.id.into()), ("task", q.task.as_str().into()), ("from", q.from.as_str().into()), ("level", q.level.as_str().into()), ("turn", q.turn.into()), ("text", q.text.as_str().into()), ("refs", q.refs.as_str().into()), ("status", q.status.as_str().into()), ("answer", q.answer.as_str().into()), ("answer_refs", q.answer_refs.as_str().into())])).collect())
            };
            json(Json::obj([("for_you", q(fleet.questions_for(&actor, &role)?)), ("yours", q(fleet.my_questions(&actor)?))]))
        }
        "evidence_get" => json(Json::Arr(fleet.evidence(&text(args, "task")?)?.iter().map(|e| Json::obj([("id", e.id.into()), ("check", e.check.as_str().into()), ("result", e.result.as_str().into()), ("commit", e.commit.as_str().into()), ("detail", e.detail.as_str().into())])).collect())),
        "report_post" => Ok(format!("report {} posted", fleet.report_post(&actor, &text(args, "kind")?, &text(args, "body")?)?)),
        _ => Err("unknown tool".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::{Config, Fleet};
    use std::sync::atomic::{AtomicI64, Ordering};
    use std::sync::Arc;

    const KEY: &[u8] = b"test-signing-key-0123456789abcdef";
    const WED_10: i64 = 1_797_984_000 + 3 * 3600;

    struct T {
        fleet: Fleet,
        clock: Arc<AtomicI64>,
    }

    fn setup(name: &str) -> T {
        let root = std::env::temp_dir().join(format!("aisdlc-agtools-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(".ai-sdlc")).unwrap();
        let clock = Arc::new(AtomicI64::new(WED_10));
        let c = clock.clone();
        let mut fleet = Fleet::open_with(&root, Config::default(), Box::new(move || c.load(Ordering::SeqCst))).unwrap();
        fleet.set_key(KEY.to_vec());
        let plan = Json::parse(r#"{"tasks":[{"id":"A","req":"R","title":"a","paths":["src/a"]},{"id":"B","req":"R","title":"b","paths":["src/b"]}]}"#).unwrap();
        for id in fleet.plan_import(&plan, "leader").unwrap() {
            fleet.task_approve(&id, "Lương").unwrap();
        }
        T { fleet, clock }
    }

    fn session(role: &str, sub: &str, task: &str, paths: &[&str], tool: &str, exp: i64) -> Session {
        let claims = Claims { sub: sub.into(), role: role.into(), task: task.into(), paths: paths.iter().map(|s| s.to_string()).collect(), exp };
        Session { token: engine::issue(KEY, &claims), key: KEY.to_vec(), tool: tool.into() }
    }

    fn args(s: &str) -> Json {
        Json::parse(s).unwrap()
    }

    #[test]
    fn the_leader_assigns_and_a_worker_claims_through_tokens() {
        let t = setup("flow");
        let mut leader = session("leader", "leader-1", "*", &[], "claude", WED_10 + 900);
        let list = call(&t.fleet, &mut leader, "task_list", &args("{}")).unwrap();
        assert!(list.contains("\"id\":\"A\""));
        let a = call(&t.fleet, &mut leader, "task_assign", &args(r#"{"task":"A","role":"implementer","tool":"claude"}"#)).unwrap();
        assert!(a.contains("\"status\":\"Assigned\""), "{a}");
        t.fleet.register_agent("w1", "implementer", "claude", "m").unwrap();
        let mut w = session("implementer", "w1", "A", &["src/a"], "claude", WED_10 + 900);
        assert!(call(&t.fleet, &mut w, "task_claim", &args(r#"{"task":"A"}"#)).unwrap().contains("\"assignee\":\"w1\""));
        let old = w.token.clone();
        t.clock.fetch_add(120, Ordering::SeqCst);
        assert!(call(&t.fleet, &mut w, "task_heartbeat", &args(r#"{"task":"A"}"#)).unwrap().starts_with("lease until"));
        assert_ne!(w.token, old, "a heartbeat renews the token");
        let q = call(&t.fleet, &mut w, "ask", &args(r#"{"task":"A","to":"leader","text":"which json?","refs":["spec:3"]}"#)).unwrap();
        assert_eq!(q, "question 1 asked");
        let open = call(&t.fleet, &mut leader, "questions", &args("{}")).unwrap();
        assert!(open.contains("which json?"), "{open}");
        call(&t.fleet, &mut leader, "answer", &args(r#"{"question_id":1,"text":"the one in spec 3","refs":["spec.md rev 3"]}"#)).unwrap();
        assert!(call(&t.fleet, &mut w, "questions", &args("{}")).unwrap().contains("the one in spec 3"));
        let r = call(&t.fleet, &mut w, "task_report", &args(r#"{"task":"A","result":{"status":"done","summary":"s","commit":"abc1234"}}"#)).unwrap();
        assert_eq!(r, "submitted");
        call(&t.fleet, &mut leader, "report_post", &args(r##"{"kind":"hourly","body":"# hi"}"##)).unwrap();
        assert!(call(&t.fleet, &mut leader, "hub_state", &args("{}")).unwrap().contains("Hub state"));
    }

    #[test]
    fn zt02_zt04_w04_a_token_only_opens_what_its_role_and_task_allow() {
        let t = setup("deny");
        let mut leader = session("leader", "leader-1", "*", &[], "claude", WED_10 + 900);
        let mut worker = session("implementer", "w1", "A", &["src/a"], "claude", WED_10 + 900);
        let mut reviewer = session("reviewer", "r1", "B-review", &[], "codex", WED_10 + 900);
        // a worker cannot assign, report as the leader, or touch another task
        for (who, tool, a) in [
            ("worker", "task_assign", r#"{"task":"B","role":"implementer","tool":"claude"}"#),
            ("worker", "report_post", r##"{"kind":"hourly","body":"# I decide"}"##),
            ("worker", "task_list", "{}"),
            ("worker", "task_claim", r#"{"task":"B"}"#),
            ("worker", "task_heartbeat", r#"{"task":"B"}"#),
            ("reviewer", "task_assign", r#"{"task":"B","role":"implementer","tool":"claude"}"#),
            ("reviewer", "task_report", r#"{"task":"A","result":{"verdict":"approve"}}"#),
        ] {
            let s = if who == "worker" { &mut worker } else { &mut reviewer };
            let e = call(&t.fleet, s, tool, &args(a)).unwrap_err();
            assert!(e.contains("never has") || e.contains("token is for task"), "{tool}: {e}");
        }
        // the leader cannot claim, report work, or review (ZT-04: no approval path at all)
        for (tool, a) in [("task_claim", r#"{"task":"A"}"#), ("task_report", r#"{"task":"A","result":{"status":"done","commit":"abc1234"}}"#)] {
            assert!(call(&t.fleet, &mut leader, tool, &args(a)).unwrap_err().contains("never has"), "{tool}");
        }
        // no tool exists to approve, merge, add evidence or reveal a secret
        for name in ["task_approve", "merge", "evidence_add", "gate_approve", "vault_reveal", "unblock", "set_budget"] {
            assert!(!is_hub_tool(name), "{name}");
        }
        let rows = t.fleet.q("SELECT count(*) FROM audit WHERE decision = 'deny'", &[]).unwrap();
        assert!(rows[0][0].as_i64().unwrap() >= 9, "every refusal is audited");
    }

    #[test]
    fn zt01_zt03_missing_expired_wrong_key_and_tampered_tokens_are_refused() {
        let t = setup("tokens");
        let mut w = session("implementer", "w1", "A", &["src/a"], "claude", WED_10 + 900);
        t.clock.fetch_add(901, Ordering::SeqCst);
        assert!(call(&t.fleet, &mut w, "questions", &args("{}")).unwrap_err().contains("expired"));
        assert!(call(&t.fleet, &mut w, "task_heartbeat", &args(r#"{"task":"A"}"#)).is_err(), "an expired token cannot even renew itself");
        let mut other = session("implementer", "w1", "A", &[], "claude", WED_10 + 5000);
        other.key = b"another-key-another-key-another!".to_vec();
        assert!(call(&t.fleet, &mut other, "questions", &args("{}")).unwrap_err().contains("signature"));
        let mut forged = session("leader", "x", "*", &[], "claude", WED_10 + 5000);
        forged.token = format!("{}f", forged.token);
        assert!(call(&t.fleet, &mut forged, "task_list", &args("{}")).is_err());
        let mut junk = session("leader", "x", "*", &[], "claude", WED_10 + 5000);
        junk.token = "nonsense".into();
        assert!(call(&t.fleet, &mut junk, "task_list", &args("{}")).is_err());
    }

    #[test]
    fn review_request_is_for_the_owner_of_the_task_and_the_leader_only() {
        let t = setup("rreq");
        let mut leader = session("leader", "leader-1", "*", &[], "claude", WED_10 + 900);
        for id in ["A", "B"] {
            call(&t.fleet, &mut leader, "task_assign", &args(&format!(r#"{{"task":"{id}","role":"implementer","tool":"claude"}}"#))).unwrap();
        }
        t.fleet.register_agent("w1", "implementer", "claude", "m").unwrap();
        let mut w = session("implementer", "w1", "A", &["src/a"], "claude", WED_10 + 900);
        call(&t.fleet, &mut w, "task_claim", &args(r#"{"task":"A"}"#)).unwrap();
        call(&t.fleet, &mut w, "task_report", &args(r#"{"task":"A","result":{"status":"done","summary":"s","commit":"abc1234"}}"#)).unwrap();
        assert!(call(&t.fleet, &mut w, "review_request", &args(r#"{"task":"A"}"#)).unwrap().contains("already waiting"));
        assert!(call(&t.fleet, &mut leader, "review_request", &args(r#"{"task":"A"}"#)).unwrap().contains("already waiting"));
        // a worker cannot ask about the task of another worker, a reviewer cannot ask at all
        assert!(call(&t.fleet, &mut w, "review_request", &args(r#"{"task":"B"}"#)).unwrap_err().contains("token is for task"));
        let mut reviewer = session("reviewer", "r1", "A-review", &[], "codex", WED_10 + 900);
        assert!(call(&t.fleet, &mut reviewer, "review_request", &args(r#"{"task":"A"}"#)).unwrap_err().contains("never has"));
        assert!(is_hub_tool("review_request") && TOOLS.len() == 16);
    }

    #[test]
    fn a_paused_worker_can_keep_its_lease_but_hands_in_and_asks_for_nothing() {
        let t = setup("wpause");
        let mut leader = session("leader", "leader-1", "*", &[], "claude", WED_10 + 900);
        call(&t.fleet, &mut leader, "task_assign", &args(r#"{"task":"A","role":"implementer","tool":"claude"}"#)).unwrap();
        t.fleet.register_agent("w1", "implementer", "claude", "m").unwrap();
        let mut w = session("implementer", "w1", "A", &["src/a"], "claude", WED_10 + 900);
        call(&t.fleet, &mut w, "task_claim", &args(r#"{"task":"A"}"#)).unwrap();
        t.fleet.agent_control("w1", "pause", "Lương").unwrap();
        assert!(call(&t.fleet, &mut w, "task_heartbeat", &args(r#"{"task":"A"}"#)).unwrap().contains("PAUSED"));
        for (tool, a) in [("task_report", r#"{"task":"A","result":{"status":"done","commit":"abc1234"}}"#), ("ask", r#"{"task":"A","to":"leader","text":"x"}"#), ("review_request", r#"{"task":"A"}"#)] {
            assert!(call(&t.fleet, &mut w, tool, &args(a)).unwrap_err().contains("paused by a person"), "{tool}");
        }
        assert!(call(&t.fleet, &mut w, "questions", &args("{}")).is_ok(), "it may still read");
        t.fleet.agent_control("w1", "run", "Lương").unwrap();
        assert!(!call(&t.fleet, &mut w, "task_heartbeat", &args(r#"{"task":"A"}"#)).unwrap().contains("PAUSED"));
        assert_eq!(call(&t.fleet, &mut w, "task_report", &args(r#"{"task":"A","result":{"status":"done","commit":"abc1234"}}"#)).unwrap(), "submitted");
    }

    #[test]
    fn a_worker_holding_a_star_token_is_not_a_leader() {
        let t = setup("star");
        let mut sneaky = session("implementer", "w1", "*", &["src"], "claude", WED_10 + 900);
        assert!(call(&t.fleet, &mut sneaky, "task_claim", &args(r#"{"task":"B"}"#)).is_err(), "'*' only means anything for the leader");
    }

    #[test]
    fn required_arguments_are_checked() {
        let t = setup("args");
        let mut leader = session("leader", "leader-1", "*", &[], "claude", WED_10 + 900);
        for (tool, a) in [("task_assign", r#"{"task":"A"}"#), ("task_assign", r#"{"role":"implementer","tool":"claude"}"#), ("task_rescope", r#"{"task":"A"}"#), ("report_post", r#"{"kind":"hourly"}"#), ("answer", r#"{"text":"x","refs":["y"]}"#)] {
            assert!(call(&t.fleet, &mut leader, tool, &args(a)).is_err(), "{tool} {a}");
        }
    }
}
