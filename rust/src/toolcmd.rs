//! Command line of the issue tracker and of the small offline tools.
use std::io::IsTerminal;
use crate::codetools;
use crate::json::Json;
use crate::tracker::{parse_key, Filter, Tracker, STATUSES};
use crate::utiltools;
use std::error::Error;
use std::io::Read;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

type Out = Result<ExitCode, Box<dyn Error>>;

pub const USAGE: &str = "  tool list | help NAME | NAME [key=value ...]   the toolbox: the same tools AI agents get over MCP (key=- reads stdin)\n  issue add|list|show|set|move|comment      tracker: epics, stories, tasks, bugs (.ai-sdlc/tracker.db)\n  code outline|symbols|stats|todo           read a project without opening every file\n  changelog [--from REF]                    release notes from git commits\n  sbom [DIR] [--json]                       dependencies named by the lock files (offline)\n  test-report PATH [--save] | flaky         read JUnit reports, keep history, find flaky tests\n  json get PATH FILE | diff A B | check SCHEMA FILE   query, compare and check JSON\n  kit OP [TEXT]                             base64, url, hex, sha256, jwt, uuid, time\n  wait HOST:PORT|http://URL [--timeout S]   wait until a service is ready\n  fake FIELDS [--rows N] [--format json|csv|sql] [--table T] [--seed N]   test data";

/// Removes `--name value` from the arguments.
fn flag(args: &mut Vec<String>, name: &str) -> Result<Option<String>, String> {
    let Some(at) = args.iter().position(|a| a == name) else { return Ok(None) };
    args.remove(at);
    if at >= args.len() {
        return Err(format!("{name} needs a value"));
    }
    Ok(Some(args.remove(at)))
}

fn switch(args: &mut Vec<String>, name: &str) -> bool {
    let found = args.iter().position(|a| a == name);
    found.map(|i| args.remove(i)).is_some()
}

/// Text of a file, or of stdin for `-`.
fn input(name: &str) -> Result<String, String> {
    if name == "-" {
        let mut text = String::new();
        std::io::stdin().take(20_000_000).read_to_string(&mut text).map_err(|e| e.to_string())?;
        return Ok(text);
    }
    std::fs::read_to_string(name).map_err(|e| format!("cannot read {name}: {e}"))
}

fn who() -> String {
    std::env::var("AISDLC_ACTOR").or_else(|_| std::env::var("USER")).or_else(|_| std::env::var("USERNAME")).unwrap_or_else(|_| "owner".into())
}

pub fn run(command: &str, rest: &[&str]) -> Out {
    let mut a: Vec<String> = rest.iter().map(|s| s.to_string()).collect();
    let root = match flag(&mut a, "--root")? {
        Some(r) => PathBuf::from(r),
        None => std::env::current_dir()?,
    };
    if command == "issue" {
        return issue(&root, a);
    }
    let done = |text: String| -> Out {
        print!("{text}{}", if text.ends_with('\n') { "" } else { "\n" });
        Ok(ExitCode::SUCCESS)
    };
    let unusual = || -> Out {
        eprintln!("usage:\n{USAGE}");
        Ok(ExitCode::from(2))
    };
    match command {
        "code" => {
            let under = flag(&mut a, "--under")?.unwrap_or_default();
            let limit = flag(&mut a, "--limit")?.and_then(|x| x.parse().ok()).unwrap_or(100);
            match a.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
                ["outline", file] => done(codetools::outline(&root, file)?),
                ["symbols", name] => done(codetools::find_symbol(&root, name, &under, limit)?),
                ["stats"] => done(codetools::stats(&root, &under)?),
                ["todo"] => done(codetools::todos(&root, &under, limit)?),
                _ => unusual(),
            }
        }
        "changelog" => {
            let from = flag(&mut a, "--from")?.unwrap_or_default();
            done(codetools::changelog(&root, &from)?)
        }
        "sbom" => {
            let json = switch(&mut a, "--json");
            done(codetools::sbom(&root, a.first().map_or("", String::as_str), json)?)
        }
        "test-report" => {
            let save = switch(&mut a, "--save");
            match a.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
                ["flaky"] => done(utiltools::flaky(&root)?),
                [path] => {
                    let (text, failed) = utiltools::test_report(&root, &root.join(path), save)?;
                    print!("{text}");
                    Ok(ExitCode::from(u8::from(failed)))
                }
                _ => unusual(),
            }
        }
        "json" => {
            let parse = |name: &str| -> Result<Json, String> { Json::parse(&input(name)?).map_err(|e| format!("{name} is not JSON: {e}")) };
            let report = |lines: Vec<String>, ok: &str| -> Out {
                if lines.is_empty() {
                    println!("{ok}");
                    return Ok(ExitCode::SUCCESS);
                }
                println!("{}", lines.join("\n"));
                Ok(ExitCode::from(1))
            };
            match a.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
                ["get", path, file] => done(utiltools::json_get(&parse(file)?, path).ok_or("nothing at that path")?.pretty()),
                ["diff", x, y] => report(utiltools::json_diff(&parse(x)?, &parse(y)?), "no difference"),
                ["check", schema, file] => report(utiltools::json_check(&parse(file)?, &parse(schema)?), "the document matches the schema"),
                _ => unusual(),
            }
        }
        "kit" => match a.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
            [op] => done(utiltools::kit(op, "")?),
            [op, text @ ..] => done(utiltools::kit(op, &if text == ["-"] { input("-")? } else { text.join(" ") })?),
            _ => unusual(),
        },
        "wait" => {
            let secs = flag(&mut a, "--timeout")?.and_then(|x| x.parse().ok()).unwrap_or(30u64).min(600);
            let remote = switch(&mut a, "--allow-remote");
            let [target] = a.as_slice() else { return unusual() };
            match utiltools::wait_for(target, Duration::from_secs(secs), remote) {
                Ok(text) => done(text),
                Err(why) => {
                    eprintln!("{why}");
                    Ok(ExitCode::from(1))
                }
            }
        }
        "fake" => {
            let rows = flag(&mut a, "--rows")?.and_then(|x| x.parse().ok()).unwrap_or(10);
            let format = flag(&mut a, "--format")?.unwrap_or_else(|| "json".into());
            let table = flag(&mut a, "--table")?.unwrap_or_default();
            let seed = flag(&mut a, "--seed")?.and_then(|x| x.parse().ok()).unwrap_or(1);
            let [fields] = a.as_slice() else { return unusual() };
            done(utiltools::fake(fields, rows, &format, &table, seed)?)
        }
        _ => unusual(),
    }
}

fn issue(root: &std::path::Path, mut a: Vec<String>) -> Out {
    if !root.join(".ai-sdlc").is_dir() {
        return Err(format!("{} has no .ai-sdlc folder: run from the project, or pass --root", root.display()).into());
    }
    let tracker = Tracker::open(root)?;
    let actor = who();
    let json = switch(&mut a, "--json");
    let mut fields = Vec::new();
    for name in crate::tracker::FIELDS {
        if let Some(v) = flag(&mut a, &format!("--{name}"))? {
            fields.push((name, v));
        }
    }
    let given: Vec<(&str, &str)> = fields.iter().map(|(n, v)| (*n, v.as_str())).collect();
    let show = |num: i64| -> Result<(), String> {
        let i = tracker.get(num)?;
        println!("{}  [{}] {} P{}  {}\nassignee: {}  labels: {}  sprint: {}  parent: {}\n\n{}", i.key(), i.status, i.kind, i.priority, i.title, i.assignee, i.labels, i.sprint, if i.parent > 0 { format!("T-{}", i.parent) } else { String::new() }, i.body);
        for [ts, by, text] in tracker.comments(num)? {
            println!("--- {ts} {by}\n{text}");
        }
        Ok(())
    };
    // "done" is a person's decision, like a lesson approval: a script or an AI's shell has no terminal
    let person_only = |num: i64, changes: &[(&str, &str)]| -> Result<i64, String> {
        let status = changes.iter().find(|(k, _)| *k == "status").map(|(_, v)| *v);
        let closing = status == Some("done") || (status.is_some() && num > 0 && tracker.get(num)?.status == "done");
        if closing && !std::io::stdin().is_terminal() {
            return Err("only a person sets or reopens done: use the board on 'aisdlc console' or a terminal".into());
        }
        Ok(num)
    };
    match a.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["add"] => {
            person_only(0, &given)?;
            println!("T-{}", tracker.create(&given, &actor)?)
        }
        ["list"] => {
            let get = |k: &str| fields.iter().find(|(n, _)| *n == k).map(|(_, v)| v.clone());
            let found = tracker.list(&Filter { status: get("status"), kind: get("kind"), assignee: get("assignee"), sprint: get("sprint"), text: None })?;
            if json {
                println!("{}", Json::Arr(found.iter().map(|i| i.to_json()).collect()));
            } else {
                for i in &found {
                    println!("{:<6} {:<8} {:<6} P{}  {:<12} {}", i.key(), i.status, i.kind, i.priority, i.assignee, i.title);
                }
                println!("{} issue(s)", found.len());
            }
        }
        ["show", key] => {
            let num = parse_key(key)?;
            if json {
                println!("{}", tracker.get(num)?.to_json());
            } else {
                show(num)?;
            }
        }
        ["set", key] if !given.is_empty() => println!("{} field(s) changed", tracker.update(person_only(parse_key(key)?, &given)?, &given, &actor)?),
        ["move", key, status] => {
            let changes = [("status", *status)];
            println!("{} field(s) changed", tracker.update(person_only(parse_key(key)?, &changes)?, &changes, &actor)?)
        }
        ["comment", key, text @ ..] if !text.is_empty() => {
            tracker.comment(parse_key(key)?, &text.join(" "), &actor)?;
            println!("comment added");
        }
        _ => {
            eprintln!("usage: aisdlc issue add --title T [--kind task|story|bug|epic] [--priority 1-5] [--assignee A] [--labels L] [--sprint S] [--parent T-1] [--body B] | list [--status {}] | show KEY | set KEY --field value | move KEY STATUS | comment KEY TEXT", STATUSES.join("|"));
            return Ok(ExitCode::from(2));
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// `aisdlc tool`: the toolbox from the command line, in the current folder.
pub fn tool_cmd(args: &[&str]) -> Out {
    use crate::toolbox;
    match args {
        [] | ["list"] => {
            for g in toolbox::GROUPS {
                println!("{} ({}): {}", g.title, g.id, g.help);
                for t in g.tools {
                    println!("  {:<22} {}", t.name, t.about);
                }
            }
        }
        ["help", name] => {
            let t = toolbox::find(name).ok_or_else(|| format!("there is no tool '{name}'"))?;
            println!("{}: {}\n{}\n", t.name, t.title, t.help);
            for f in t.fields {
                println!("  {}{}  {}{}", f.name, if f.required { " (required)" } else { "" }, f.label, if f.example.is_empty() { String::new() } else { format!("; e.g. {}", f.example.replace('\n', "\\n")) });
            }
        }
        [name, rest @ ..] => {
            let mut given = Vec::new();
            for pair in rest {
                let (key, value) = pair.split_once('=').ok_or_else(|| format!("'{pair}' is not key=value"))?;
                let value = if value == "-" {
                    let mut text = String::new();
                    std::io::stdin().take(1_000_000).read_to_string(&mut text)?;
                    text
                } else {
                    value.to_string()
                };
                given.push((key.to_string(), value));
            }
            match toolbox::run(&std::env::current_dir()?, name, &given) {
                Ok(text) => print!("{text}"),
                Err(e) => return Err(e.into()),
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}
