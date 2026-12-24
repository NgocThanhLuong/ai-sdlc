//! Questions between workers (docs/design/ai-sdlc-workers.md section 3). A question is a row with an asker,
//! a receiver, a deadline and a level (peer, leader, human). Nobody answers in the dark: an answer must cite
//! its sources, an unanswered question climbs one level per missed deadline, and a thread that goes back
//! and forth more than `max_turns` times goes to the leader. An answer is data: it changes no scope.
use super::Fleet;
use crate::sqlite::Value;

#[derive(Debug, Clone, PartialEq)]
pub struct Question {
    pub id: i64,
    pub thread: i64,
    pub turn: i64,
    pub task: String,
    pub from: String,
    pub to: String,
    pub level: String,
    pub text: String,
    pub refs: String,
    pub answer: String,
    pub answer_refs: String,
    pub answered_by: String,
    pub status: String,
    pub deadline: i64,
}

struct NewQuestion<'a> {
    thread: i64,
    turn: i64,
    task: &'a str,
    from: &'a str,
    to: &'a str,
    level: &'a str,
    text: &'a str,
    refs: &'a str,
    deadline: i64,
}

const COLS: &str = "id, thread, turn, task, from_agent, to_agent, level, text, refs, answer, answer_refs, answered_by, status, deadline";

fn question_of(r: &[Value]) -> Question {
    let s = |i: usize| r[i].as_str().unwrap_or("").to_string();
    let n = |i: usize| r[i].as_i64().unwrap_or(0);
    Question { id: n(0), thread: n(1), turn: n(2), task: s(3), from: s(4), to: s(5), level: s(6), text: s(7), refs: s(8), answer: s(9), answer_refs: s(10), answered_by: s(11), status: s(12), deadline: n(13) }
}

impl Fleet {
    #[cfg(test)]
    pub fn human_question_for_test(&self, task: &str, text: &str) {
        self.human_question(task, "hub", text, self.now()).unwrap();
    }

    pub fn question(&self, id: i64) -> Result<Question, String> {
        self.q(&format!("SELECT {COLS} FROM question WHERE id = ?1"), &[id.into()])?.first().map(|r| question_of(r)).ok_or_else(|| format!("no question {id}"))
    }

    fn insert_question(&self, n: NewQuestion) -> Result<i64, String> {
        let NewQuestion { thread, turn, task, from, to, level, text, refs, deadline } = n;
        self.x(
            "INSERT INTO question (thread, turn, task, from_agent, to_agent, level, text, refs, status, deadline, created) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,'open',?9,?10)",
            &[thread.into(), turn.into(), task.into(), from.into(), to.into(), level.into(), text.into(), refs.into(), deadline.into(), self.now().into()],
        )?;
        let id = self.db.last_insert_rowid();
        if thread == 0 {
            self.x("UPDATE question SET thread = id WHERE id = ?1", &[id.into()])?;
        }
        Ok(id)
    }

    /// A question for a person, raised by the hub or the leader.
    pub(crate) fn human_question(&self, task: &str, from: &str, text: &str, now: i64) -> Result<i64, String> {
        self.insert_question(NewQuestion { thread: 0, turn: 1, task, from, to: "human", level: "human", text, refs: "", deadline: now + self.cfg.question_deadline })
    }

    /// `to` is `leader`, `planner` (answered by the leader, who plans), `human`, `task:<id>` (whoever works on that task) or `agent:<id>`.
    pub fn ask(&self, agent: &str, task: &str, to: &str, text: &str, refs: &[String], in_reply_to: Option<i64>) -> Result<i64, String> {
        self.tx(|f| {
            let fail = |why: String| f.deny(agent, "question.ask", task, why);
            if text.trim().is_empty() || text.len() > 2000 || refs.len() > 20 || refs.iter().any(|r| r.len() > 200) {
                return fail("a question has text (at most 2000 characters) and at most 20 refs".into());
            }
            let t = f.task(task).ok();
            if task != "*" && !t.as_ref().is_some_and(|t| t.assignee == agent && t.status == "Claimed") {
                return fail(format!("{agent} does not hold task '{task}': only the worker of a task asks about it"));
            }
            let (mut level, mut target) = match to {
                "leader" | "planner" => ("leader".to_string(), "leader".to_string()),
                "human" => ("human".to_string(), "human".to_string()),
                x if x.starts_with("task:") => match f.task(&x[5..]) {
                    Ok(o) if o.status == "Claimed" && !o.assignee.is_empty() && o.assignee != agent => ("peer".into(), o.assignee),
                    Ok(o) => ("leader".into(), format!("leader (nobody works on '{}': it is {})", o.id, o.status)),
                    Err(e) => return fail(e),
                },
                x if x.starts_with("agent:") && x.len() > 6 => ("peer".into(), x[6..].to_string()),
                other => return fail(format!("cannot route a question to '{other}': leader, planner, human, task:<id> or agent:<id>")),
            };
            if level == "leader" {
                target = "leader".into();
            }
            let (mut thread, mut turn) = (0, 1);
            if let Some(prev) = in_reply_to {
                let p = f.question(prev)?;
                if p.status != "answered" {
                    return fail(format!("question {prev} is not answered yet"));
                }
                (thread, turn) = (p.thread, p.turn + 1);
                if turn > f.cfg.max_turns && level == "peer" {
                    level = "leader".into();
                    target = "leader".into();
                    f.event(task, "question.escalated", &format!("thread {thread} passed {} turns", f.cfg.max_turns));
                }
            }
            let now = f.now();
            let joined = refs.join("\n");
            let id = f.insert_question(NewQuestion { thread, turn, task, from: agent, to: &target, level: &level, text, refs: &joined, deadline: now + f.cfg.question_deadline })?;
            f.audit(agent, "question.ask", task, true, &format!("to {level}"));
            Ok(id)
        })
    }

    /// A worker that has nothing to do until the answer comes gives its place back: the task is `Ready` again,
    /// is not assigned while the question is open, and the next worker reads the answer in its handoff.
    pub fn wait_for_answer(&self, agent: &str, task: &str, question: i64) -> Result<(), String> {
        self.tx(|f| {
            let t = f.task(task)?;
            if t.status != "Claimed" || t.assignee != agent {
                return f.deny(agent, "task.wait", task, format!("{agent} does not hold task '{task}'"));
            }
            f.x("UPDATE task SET status = 'Ready', assignee = '', lease_expires = 0, updated = ?1 WHERE id = ?2", &[f.now().into(), task.into()])?;
            f.x("UPDATE agent SET task = '', status = 'idle' WHERE id = ?1", &[agent.into()])?;
            f.x("INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = ?2", &[format!("waiting:{task}").into(), question.to_string().into()])?;
            f.event(task, "released", &format!("waits for the answer to question {question}"));
            f.audit(agent, "task.wait", task, true, &question.to_string());
            Ok(())
        })
    }

    /// The worktree is removed when the task starts again, so only committed work survives a wait.
    pub fn committed(&self, task: &str) -> Result<(), String> {
        let id = self.task(task)?.id;
        if !self.root.join(".ai-sdlc/work").join(&id).exists() {
            return Ok(());
        }
        match self.worktree_git(&id, None, &["status", "--porcelain", "--ignore-submodules=all"]) {
            Ok(changes) if changes.is_empty() => Ok(()),
            _ => Err("commit your work first: the worktree is made again when the task starts again".into()),
        }
    }

    /// The question a task gave its worker back for, while it is still open.
    pub fn waits_for(&self, task: &str) -> Result<Option<i64>, String> {
        let rows = self.q("SELECT value FROM meta WHERE key = ?1", &[format!("waiting:{task}").into()])?;
        let Some(id) = rows.first().and_then(|r| r[0].as_str()).and_then(|v| v.parse::<i64>().ok()) else { return Ok(None) };
        Ok((self.question(id)?.status == "open").then_some(id))
    }

    /// Answered questions about a task, newest last, for the handoff of the next worker.
    pub fn answered_about(&self, task: &str) -> Result<Vec<Question>, String> {
        let mut rows: Vec<Question> = self.q(&format!("SELECT {COLS} FROM question WHERE task = ?1 AND status = 'answered' ORDER BY id DESC LIMIT 10"), &[task.into()])?.iter().map(|r| question_of(r)).collect();
        rows.reverse();
        Ok(rows)
    }

    /// `agent` answers as itself; `role` is its token role (the leader answers every question of level leader).
    pub fn answer(&self, agent: &str, role: &str, id: i64, text: &str, refs: &[String]) -> Result<(), String> {
        self.tx(|f| {
            let q = f.question(id)?;
            let fail = |why: String| f.deny(agent, "question.answer", &id.to_string(), why);
            if q.status != "open" {
                return fail(format!("question {id} is {}", q.status));
            }
            let mine = (q.level == "peer" && q.to == agent) || (q.level == "leader" && role == "leader");
            if !mine {
                return fail(format!("question {id} is not addressed to {agent}"));
            }
            if refs.iter().all(|r| r.trim().is_empty()) {
                return fail("an answer cites its sources (a spec revision, file:line or an evidence id), not memory".into());
            }
            if text.trim().is_empty() || text.len() > 4000 {
                return fail("an answer has text (at most 4000 characters)".into());
            }
            f.x("UPDATE question SET answer = ?1, answer_refs = ?2, answered_by = ?3, status = 'answered', answered = ?4 WHERE id = ?5", &[text.into(), refs.join("\n").into(), agent.into(), f.now().into(), id.into()])?;
            f.audit(agent, "question.answer", &id.to_string(), true, "");
            Ok(())
        })
    }

    /// An answer typed by a person on the console.
    pub fn human_answer(&self, id: i64, text: &str, who: &str) -> Result<(), String> {
        self.tx(|f| {
            let q = f.question(id)?;
            if q.status != "open" || q.level != "human" {
                return f.deny(who, "question.answer", &id.to_string(), format!("question {id} is {} at level {}: only an open question for a person is answered here", q.status, q.level));
            }
            if text.trim().is_empty() || text.len() > 4000 {
                return f.deny(who, "question.answer", &id.to_string(), "an answer has text (at most 4000 characters)".into());
            }
            f.x("UPDATE question SET answer = ?1, answered_by = ?2, status = 'answered', answered = ?3 WHERE id = ?4", &[text.into(), who.into(), f.now().into(), id.into()])?;
            f.audit(who, "question.answer", &id.to_string(), true, "human");
            Ok(())
        })
    }

    /// Open questions for this agent (peers), or for the leader.
    pub fn questions_for(&self, agent: &str, role: &str) -> Result<Vec<Question>, String> {
        let rows = if role == "leader" {
            self.q(&format!("SELECT {COLS} FROM question WHERE status = 'open' AND level = 'leader' ORDER BY id"), &[])?
        } else {
            self.q(&format!("SELECT {COLS} FROM question WHERE status = 'open' AND level = 'peer' AND to_agent = ?1 ORDER BY id"), &[agent.into()])?
        };
        Ok(rows.iter().map(|r| question_of(r)).collect())
    }

    /// Answers to questions this agent asked and has not read yet is just "answered and from me": the whole thread.
    pub fn my_questions(&self, agent: &str) -> Result<Vec<Question>, String> {
        Ok(self.q(&format!("SELECT {COLS} FROM question WHERE from_agent = ?1 ORDER BY id DESC LIMIT 50"), &[agent.into()])?.iter().map(|r| question_of(r)).collect())
    }

    pub fn human_open_questions(&self) -> Result<Vec<Question>, String> {
        Ok(self.q(&format!("SELECT {COLS} FROM question WHERE level = 'human' AND status = 'open' ORDER BY id"), &[])?.iter().map(|r| question_of(r)).collect())
    }

    pub fn thread(&self, thread: i64) -> Result<Vec<Question>, String> {
        Ok(self.q(&format!("SELECT {COLS} FROM question WHERE thread = ?1 ORDER BY id"), &[thread.into()])?.iter().map(|r| question_of(r)).collect())
    }

    /// One missed deadline moves a question one level up. Past the leader, the asker's task is `Blocked`.
    pub(crate) fn escalate_questions(&self) -> Result<usize, String> {
        let now = self.now();
        let mut moved = 0;
        let late: Vec<Question> = self.q(&format!("SELECT {COLS} FROM question WHERE status = 'open' AND deadline < ?1 AND level != 'human'"), &[now.into()])?.iter().map(|r| question_of(r)).collect();
        for q in late {
            let (level, to) = if q.level == "peer" { ("leader", "leader") } else { ("human", "human") };
            self.x("UPDATE question SET level = ?1, to_agent = ?2, deadline = ?3 WHERE id = ?4", &[level.into(), to.into(), (now + self.cfg.question_deadline).into(), q.id.into()])?;
            self.event(&q.task, "question.escalated", &format!("{} to {level}", q.id));
            self.audit("hub", "question.escalate", &q.id.to_string(), true, level);
            if level == "human" {
                if let Ok(t) = self.task(&q.task) {
                    if ["Assigned", "Claimed", "ChangesRequested"].contains(&t.status.as_str()) || (t.status == "Ready" && self.waits_for(&t.id)? == Some(q.id)) {
                        self.x("UPDATE task SET assignee = '', lease_expires = 0 WHERE id = ?1", &[t.id.as_str().into()])?;
                        self.x("UPDATE agent SET task = '', status = 'idle' WHERE id = ?1", &[t.assignee.as_str().into()])?;
                        self.x("UPDATE task SET status = 'Blocked', updated = ?1 WHERE id = ?2", &[now.into(), t.id.as_str().into()])?;
                        self.event(&t.id, "status", "Blocked (nobody answered)");
                    }
                }
            }
            moved += 1;
        }
        Ok(moved)
    }
}
