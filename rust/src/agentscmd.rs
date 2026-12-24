//! `aisdlc agents`: the command line of the worker hub. Anything that decides (approve a plan, unblock,
//! answer a person's question, stop, record that a merge happened) refuses to run while `AISDLC_TOKEN` is set,
//! that is, from inside a worker's session: those are a person's acts.
use crate::agents::{launcher, Config, Fleet};
use crate::devcmd::{has, root_of, take};
use crate::json::Json;
use crate::sqlite::{Error, Result};
use crate::util::visible;
use crate::vault::fail;
use std::process::ExitCode;

fn human(what: &str) -> Result<String> {
    if std::env::var("AISDLC_TOKEN").is_ok_and(|t| !t.is_empty()) {
        return fail(format!("'{what}' is a person's decision: it is refused inside a worker's session"));
    }
    Ok(std::env::var("AISDLC_ACTOR").or_else(|_| std::env::var("USERNAME")).or_else(|_| std::env::var("USER")).unwrap_or_else(|_| "human".into()))
}

fn int(s: &str, what: &str) -> Result<i64> {
    s.parse().map_err(|_| Error(format!("{what} must be a number")))
}

/// Gives a spec or plan task to its tool and says how that went.
fn started(f: &Fleet, id: &str, who: &str) -> String {
    match f.start(id, who) {
        Ok(t) => format!("{id} is assigned to {} ({})", t.tool, t.role),
        Err(why) => format!("{id} waits for the leader: {why}"),
    }
}

pub fn agents_cmd(args: &[&str]) -> Result<ExitCode> {
    let mut a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let root = root_of(&mut a)?;
    let usage = "usage: aisdlc agents init | spec new REQ TEXT|--file F [--tool T] [--model M] | spec show REQ | spec approve REQ --rev COMMIT [--tool T] [--model M] | plan import FILE | task list|show ID|approve ID|reject ID REASON|priority ID N|unblock ID|assign ID ROLE TOOL [MODEL] | tick | run [--exe PATH] | serve --listen ADDR --cert F --key F --client-ca F | runner-token [--days N] | work --hub URL --tool T --token-file F [--env NAME]... [--log F] | stop | resume | pause | unpause | agent stop|pause|run ID | questions | answer ID TEXT | reports [N] | push REQ [--remote R] | merged REQ | evidence add --task T --check C --result pass|fail --commit SHA";
    if a.is_empty() {
        return fail(usage);
    }
    let sub = a.remove(0);
    let fleet = || -> Result<Fleet> { Fleet::open(&root, Config::load(&root).map_err(Error)?).map_err(Error) };
    let e = |r: std::result::Result<(), String>| r.map_err(Error);
    match (sub.as_str(), a.first().map(String::as_str)) {
        ("init", _) => {
            fleet()?;
            println!("agents database ready in {}", root.join(".ai-sdlc/agents.db").display());
        }
        ("plan", Some("import")) => {
            let file = a.get(1).ok_or_else(|| Error(usage.into()))?;
            let text = std::fs::read_to_string(file).map_err(|x| Error(format!("cannot read {file}: {x}")))?;
            let ids = fleet()?.plan_import(&Json::parse(&text).map_err(Error)?, &human("plan import")?).map_err(Error)?;
            println!("{} tasks imported as Draft: {}\nA person approves each one (aisdlc agents task approve ID, or the console).", ids.len(), ids.join(", "));
        }
        ("spec", Some(act)) if ["new", "show", "approve"].contains(&act) => {
            let (act, f) = (act.to_string(), fleet()?);
            let tool = take(&mut a, "--tool")?.or_else(|| f.cfg.tools.first().cloned()).unwrap_or_default();
            let model = take(&mut a, "--model")?.unwrap_or_default();
            let (file, rev) = (take(&mut a, "--file")?, take(&mut a, "--rev")?);
            let req = a.get(1).ok_or_else(|| Error(usage.into()))?;
            if act == "show" {
                let t = f.tasks().map_err(Error)?.into_iter().rfind(|t| t.req == *req && t.kind == "spec" && !t.commit_sha.is_empty()).ok_or_else(|| Error(format!("no spec was handed in for {req}")))?;
                println!("# {} ({}) at {}\n\n{}", t.id, t.status, t.commit_sha, visible(&f.spec_at(&t.commit_sha, req).unwrap_or_default()));
                return Ok(ExitCode::SUCCESS);
            }
            let who = human(&format!("spec {act}"))?;
            let id = if act == "new" {
                let request = match file {
                    Some(p) => std::fs::read_to_string(&p).map_err(|x| Error(format!("cannot read {p}: {x}")))?,
                    None => a[2..].join(" "),
                };
                f.spec_new(req, &request, &tool, &model, &who)
            } else {
                f.spec_approve_rev(req, &rev.ok_or_else(|| Error(usage.into()))?, &tool, &model, &who)
            };
            println!("{}", started(&f, &id.map_err(Error)?, &who));
        }
        ("task", Some("list")) => {
            for t in fleet()?.tasks().map_err(Error)? {
                println!("{:12} {:20} {:9} p{} {} {}", t.id, t.status, t.kind, t.priority, t.tool, visible(&t.title));
            }
        }
        ("task", Some("show")) => {
            let id = a.get(1).ok_or_else(|| Error(usage.into()))?;
            let f = fleet()?;
            println!("{}", f.task(id).map_err(Error)?.to_json().pretty());
            for (ts, what, detail) in f.history(id).map_err(Error)? {
                println!("{} {what} {}", crate::clock::format_utc(ts, 0), visible(&detail));
            }
        }
        ("task", Some("approve")) => {
            let who = human("task approve")?;
            let (f, id) = (fleet()?, a.get(1).ok_or_else(|| Error(usage.into()))?);
            e(f.task_approve(id, &who))?;
            println!("approved");
            if let Some(plan) = f.plan_after(id) {
                println!("{}", started(&f, &plan, &who));
            }
        }
        ("task", Some("reject")) => {
            let who = human("task reject")?;
            let (f, id) = (fleet()?, a.get(1).ok_or_else(|| Error(usage.into()))?);
            e(f.send_back(id, &a[2..].join(" "), &who))?;
            println!("{}", started(&f, id, &who));
        }
        ("task", Some("priority")) => {
            let who = human("task priority")?;
            e(fleet()?.task_priority(a.get(1).ok_or_else(|| Error(usage.into()))?, int(a.get(2).ok_or_else(|| Error(usage.into()))?, "priority")?, &who))?;
        }
        ("task", Some("unblock")) => {
            let who = human("task unblock")?;
            e(fleet()?.unblock(a.get(1).ok_or_else(|| Error(usage.into()))?, &who))?;
            println!("back to Ready");
        }
        ("task", Some("assign")) => {
            let who = human("task assign")?;
            let (id, role, tool) = (a.get(1), a.get(2), a.get(3));
            let (Some(id), Some(role), Some(tool)) = (id, role, tool) else { return fail(usage) };
            let t = fleet()?.task_assign(&who, id, role, tool, a.get(4).map_or("", String::as_str)).map_err(Error)?;
            println!("{} is {} for {} on {}", t.id, t.status, t.role, t.tool);
        }
        ("tick", _) => {
            let t = fleet()?.tick().map_err(Error)?;
            println!("expired leases: {:?}; questions escalated: {}; reports: {:?}", t.expired, t.escalated, t.reports);
        }
        ("run", _) => {
            let exe = take(&mut a, "--exe")?.map(std::path::PathBuf::from).unwrap_or_else(|| std::env::current_exe().unwrap_or_default());
            human("run")?;
            let mut s = launcher::Supervisor::new(fleet()?, exe);
            println!("supervising {} (Ctrl+C to stop; stop all with 'aisdlc agents stop')", root.display());
            s.run_forever().map_err(Error)?;
        }
        ("serve", _) => {
            let (Some(listen), Some(cert), Some(key), Some(client_ca)) = (take(&mut a, "--listen")?, take(&mut a, "--cert")?, take(&mut a, "--key")?, take(&mut a, "--client-ca")?) else {
                return fail("usage: aisdlc agents serve --listen ADDR:PORT --cert FILE --key FILE --client-ca FILE");
            };
            human("serve")?;
            serve_hub(&root, &listen, [&cert, &key, &client_ca].map(std::path::Path::new))?;
        }
        ("runner-token", _) => {
            human("runner-token")?;
            let days = take(&mut a, "--days")?.map_or(Ok(30), |d| int(&d, "--days"))?;
            if !(1..=366).contains(&days) {
                return fail("--days is from 1 to 366");
            }
            let key = crate::cmd::hub_key(&crate::vault::home()?)?;
            println!("{}", crate::engine::issue(&key, &crate::engine::Claims { sub: "ci-runner".into(), role: "runner".into(), task: "*".into(), paths: vec![], exp: crate::util::now_secs() + days * 86_400 }));
        }
        ("work", _) => {
            let (Some(hub), Some(tool), Some(file)) = (take(&mut a, "--hub")?, take(&mut a, "--tool")?, take(&mut a, "--token-file")?) else {
                return fail("usage: aisdlc agents work --hub https://HUB:PORT --tool TOOL --token-file FILE [--env NAME]... [--log FILE]");
            };
            let runner_token = std::fs::read_to_string(&file).map_err(|x| Error(format!("cannot read {file}: {x}")))?.trim().to_string();
            // this token opens every task: the AI tool, which runs as the same user, must not find it
            std::fs::remove_file(&file).map_err(|x| Error(format!("cannot delete {file}, and the AI tool could read it: {x}")))?;
            let w = crate::agents::job::Work { hub, tool, runner_token, env: crate::devcmd::take_all(&mut a, "--env")?, log: take(&mut a, "--log")?.unwrap_or_else(|| "aisdlc-worker.log".into()).into() };
            let log = std::path::absolute(&w.log).map_err(|x| Error(x.to_string()))?;
            match crate::agents::job::work(&crate::agents::job::Work { log, ..w }, &std::env::current_exe().map_err(|x| Error(x.to_string()))?).map_err(Error)? {
                None => println!("nothing to do"),
                Some(true) => {}
                Some(false) => return Ok(ExitCode::FAILURE),
            }
        }
        ("stop", _) | ("resume", _) => {
            let who = human(&sub)?;
            e(fleet()?.set_stopped(sub == "stop", &who))?;
            println!("{}", if sub == "stop" { "stopped: running workers end at the next supervisor round and nothing starts" } else { "resumed" });
        }
        ("pause", _) | ("unpause", _) => {
            let who = human(&sub)?;
            e(fleet()?.set_paused(sub == "pause", &who))?;
            println!("{}", if sub == "pause" { "paused: running workers finish their task, nothing new starts" } else { "unpaused" });
        }
        ("agent", Some(act)) if ["stop", "pause", "run"].contains(&act) => {
            let who = human(&format!("agent {act}"))?;
            e(fleet()?.agent_control(a.get(1).ok_or_else(|| Error(usage.into()))?, act, &who))?;
            println!("{}", match act {
                "stop" => "stopped: the worker ends at the next supervisor round",
                "pause" => "paused: the worker keeps its lease and process but changes no file and hands in nothing",
                _ => "running again",
            });
        }
        ("questions", _) => {
            for q in fleet()?.human_open_questions().map_err(Error)? {
                println!("#{} [{}] on {}: {}", q.id, q.level, q.task, visible(&q.text));
            }
        }
        ("answer", _) => {
            let who = human("answer")?;
            let (Some(id), Some(text)) = (a.first(), a.get(1)) else { return fail(usage) };
            e(fleet()?.human_answer(int(id, "the question id")?, text, &who))?;
            println!("answered");
        }
        ("reports", _) => {
            let n = a.first().map_or(Ok(3), |n| int(n, "N"))? as usize;
            for r in fleet()?.reports(n).map_err(Error)?.iter().rev() {
                println!("--- {} {} by {} ---\n{}", r.day, r.kind, r.author, visible(&r.body));
            }
        }
        ("push", _) => {
            let who = human("push")?;
            let remote = take(&mut a, "--remote")?.unwrap_or_else(|| "origin".into());
            let req = a.first().ok_or_else(|| Error(usage.into()))?;
            let f = fleet()?;
            f.ready_to_push(req).map_err(Error)?;
            let msg = launcher::push_feature(&root, req, &remote).map_err(Error)?;
            f.mark_pushed(req).map_err(Error)?;
            f.audit(&who, "branch.push", req, true, &remote);
            println!("{msg}");
        }
        ("merged", _) => {
            let who = human("merged")?;
            println!("{} tasks Done", fleet()?.merge_done(a.first().ok_or_else(|| Error(usage.into()))?, &who).map_err(Error)?);
        }
        ("evidence", Some("add")) => {
            // the sandbox runner records evidence through `run --sandbox --task`; a worker may not
            human("evidence add")?;
            let force = has(&mut a, "--force");
            let _ = force;
            let (task, check, result, commit) = (take(&mut a, "--task")?, take(&mut a, "--check")?, take(&mut a, "--result")?, take(&mut a, "--commit")?);
            let (Some(task), Some(check), Some(result), Some(commit)) = (task, check, result, commit) else { return fail(usage) };
            e(fleet()?.evidence_add(&task, &check, &result, &commit, "recorded by hand"))?;
        }
        _ => return fail(usage),
    }
    Ok(ExitCode::SUCCESS)
}

/// The MCP server that workers in containers reach. Only they can: the client certificate is required.
#[cfg(feature = "tls")]
fn serve_hub(root: &std::path::Path, listen: &str, [cert, key, client_ca]: [&std::path::Path; 3]) -> Result<()> {
    let config = crate::tls::acceptor(cert, key, client_ca).map_err(Error)?;
    let home = crate::vault::home()?;
    crate::cmd::hub_key(&home)?; // fail now, not on the first request, when the key is unreadable
    let handler = crate::mcp::worker_handler(root.to_path_buf(), home);
    let listener = std::net::TcpListener::bind(listen).map_err(|e| Error(format!("cannot listen on {listen}: {e}")))?;
    println!("hub for {} on https://{listen}/mcp (client certificate required; Ctrl+C to stop)", root.display());
    crate::web::serve_tls(listener, config, handler, Default::default());
    Ok(())
}

#[cfg(not(feature = "tls"))]
fn serve_hub(_: &std::path::Path, _: &str, _: [&std::path::Path; 3]) -> Result<()> {
    fail("this aisdlc was built without TLS")
}

/// What `run --sandbox --task ID` tests: the commit at the head of the task's branch, checked out from the
/// hub's repository into a fresh folder. The worker's worktree is not read, so it cannot change what is tested
/// while the tests run, and ignored or uncommitted files are not in the run.
pub fn pin_task(hub_root: &std::path::Path, task: &str, work_root: &std::path::Path) -> Result<(std::path::PathBuf, String)> {
    let fleet = Fleet::open(hub_root, Config::load(hub_root).map_err(Error)?).map_err(Error)?;
    let branch = fleet.task(task).map_err(Error)?.branch;
    let dir = work_root.join(format!("pin-{}", crate::util::random_hex(8)));
    std::fs::create_dir_all(&dir).map_err(|e| Error(format!("cannot create {}: {e}", dir.display())))?;
    let index = work_root.join(format!("pin-{}.index", crate::util::random_hex(8)));
    let top = std::process::Command::new("git").args(["rev-parse", "--show-toplevel"]).current_dir(hub_root).output().ok().filter(|o| o.status.success()).map(|o| std::path::PathBuf::from(String::from_utf8_lossy(&o.stdout).trim())).unwrap_or_else(|| hub_root.to_path_buf());
    let git = |args: &[&str]| -> Result<String> {
        let o = std::process::Command::new("git").arg("-C").arg(&top).args(["-c", "core.fsmonitor=false", "-c", "core.hooksPath=/dev/null"]).args(args).env("GIT_INDEX_FILE", &index).output().map_err(|e| Error(format!("cannot run git: {e}")))?;
        if o.status.success() {
            Ok(String::from_utf8_lossy(&o.stdout).trim().to_string())
        } else {
            fail(format!("cannot check out {branch}: {}", String::from_utf8_lossy(&o.stderr).trim()))
        }
    };
    let checked_out = (|| -> Result<String> {
        let commit = git(&["rev-parse", "--verify", &format!("refs/heads/{branch}^{{commit}}")])?;
        git(&["read-tree", &commit])?;
        git(&["checkout-index", "-a", "-f", &format!("--prefix={}/", dir.display())])?;
        Ok(commit)
    })();
    let _ = std::fs::remove_file(&index);
    match checked_out {
        Ok(commit) => Ok((dir, commit)),
        Err(e) => {
            let _ = std::fs::remove_dir_all(&dir);
            Err(e)
        }
    }
}

/// After `run --sandbox --task ID`: write the sandbox's verdict about `commit` into the hub. A worktree with
/// uncommitted changes counts as a failure: the worker would expect them to have been tested.
pub fn record_sandbox_evidence(hub_root: &std::path::Path, task: &str, commit: &str, passed: bool, detail: &str) -> Result<()> {
    let fleet = Fleet::open(hub_root, Config::load(hub_root).map_err(Error)?).map_err(Error)?;
    let id = fleet.task(task).map_err(Error)?.id;
    let (result, why) = if fleet.committed(&id).is_err() {
        ("fail", "uncommitted changes: commit first, only commits are tested")
    } else if passed {
        ("pass", detail)
    } else {
        ("fail", detail)
    };
    fleet.evidence_add(task, "test", result, commit, why).map_err(Error)?;
    eprintln!("evidence recorded: {task} test {result} on {}", &commit[..commit.len().min(10)]);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn git(dir: &std::path::Path, args: &[&str]) {
        let o = Command::new("git").args(args).current_dir(dir).env("GIT_AUTHOR_NAME", "t").env("GIT_AUTHOR_EMAIL", "t@e.test").env("GIT_COMMITTER_NAME", "t").env("GIT_COMMITTER_EMAIL", "t@e.test").output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    }

    #[test]
    fn evidence_comes_from_the_branch_head_not_from_the_workers_folder() {
        let root = std::env::temp_dir().join(format!("aisdlc-evidence-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(".ai-sdlc")).unwrap();
        std::fs::write(root.join(".gitignore"), ".ai-sdlc/\nignored.txt\n").unwrap();
        std::fs::write(root.join("a.txt"), "1").unwrap();
        git(&root, &["init", "-q"]);
        git(&root, &["add", "-A"]);
        git(&root, &["commit", "-q", "-m", "c"]);
        let f = Fleet::open(&root, Config::default()).unwrap();
        f.plan_import(&Json::parse(r#"{"tasks":[{"id":"A","req":"R","title":"t","paths":["x"]}]}"#).unwrap(), "t").unwrap();
        let out = root.join(".ai-sdlc/pins");
        assert!(pin_task(&root, "A", &out).is_err(), "no branch yet: nothing is tested");
        f.x("UPDATE task SET branch = 'feature/a' WHERE id = 'A'", &[]).unwrap();
        let branch = "feature/a";
        git(&root, &["worktree", "add", "-q", "-b", branch, ".ai-sdlc/work/A", "HEAD"]);
        let tree = root.join(".ai-sdlc/work/A");
        // what is only in the folder is not tested
        std::fs::write(tree.join("a.txt"), "2").unwrap();
        std::fs::write(tree.join("ignored.txt"), "makes it pass").unwrap();
        let (pinned, commit) = pin_task(&root, "A", &out).unwrap();
        assert_eq!(std::fs::read_to_string(pinned.join("a.txt")).unwrap(), "1");
        assert!(!pinned.join("ignored.txt").exists() && !pinned.join(".git").exists());
        record_sandbox_evidence(&root, "A", &commit, true, "all passed").unwrap();
        std::fs::write(tree.join("a.txt"), "1").unwrap();
        record_sandbox_evidence(&root, "A", &commit, true, "all passed").unwrap();
        // a repository planted in the folder is never the one the hub asks
        std::fs::remove_file(tree.join(".git")).unwrap();
        git(&tree, &["init", "-q"]);
        git(&tree, &["config", "core.hooksPath", "planted"]);
        record_sandbox_evidence(&root, "A", &commit, true, "all passed").unwrap();
        let rows = f.q("SELECT result, commit_sha FROM evidence WHERE task = 'A' ORDER BY id", &[]).unwrap();
        let got: Vec<(&str, &str)> = rows.iter().map(|r| (r[0].as_str().unwrap(), r[1].as_str().unwrap())).collect();
        assert_eq!(got[0], ("fail", commit.as_str()), "uncommitted changes");
        assert_eq!(got[1], ("pass", commit.as_str()));
        assert_eq!(got[2], ("pass", commit.as_str()), "the planted repository was not asked");
        assert!(record_sandbox_evidence(&root, "NOPE", &commit, true, "x").is_err(), "no such task");
    }
}
