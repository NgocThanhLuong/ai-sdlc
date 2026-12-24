//! `aisdlc`: the ai-sdlc tools in one binary. Design: docs/roadmap.md section 11.
mod agents;
mod agentscmd;
mod audit;
mod bench;
mod clock;
mod cmd;
mod code;
mod codetools;
mod console;
mod dbtool;
mod deps;
mod detect;
mod devcmd;
mod devenv;
mod engine;
mod fault;
mod guard;
mod hooks;
mod httpc;
mod httptool;
mod identity;
mod hub;
mod json;
mod kbgit;
mod licenses;
mod mail;
mod logs;
mod mcp;
mod mock;
mod mockrec;
mod md;
mod pg;
mod profile;
mod research;
mod rules;
mod runner;
mod sandbox;
mod scrub;
mod secretref;
mod secrets;
mod shell;
mod sqlite;
mod tls;
mod toolbox;
mod toolcmd;
mod tracker;
mod trace;
mod tty;
mod util;
mod utiltools;
mod vault;
mod web;
mod yaml;

use std::path::PathBuf;
use std::process::ExitCode;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn usage() {
    println!("aisdlc {VERSION}\n\nUsage: aisdlc <command>\n\nCommands:\n  version            print the version\n  audit verify <db>  check the audit chain of a state database\n  audit append <db> <actor> <action> <target> <decision> [detail]\n  vault set|list|edit|delete|reveal|scrub   local secret store (values never on the command line)\n  guard prompt [--format claude|grok]       hook: stop pasted credentials, save them in the vault\n  run --secret NAME -- COMMAND ARGS         run an allowed command with a secret, output masked\n  run --sandbox [--image I] [--deps \"CMD\"] -- COMMAND   run in a throwaway container, no network in the test phase\n  guard tool|git|scan|install-git-hooks     block forbidden actions (tool hook, git hooks, secrets and disabled tests)\n  token issue|check                         identity tokens and permission decisions (policy engine)\n  secrets check <secrets.json>              check the committed list of secret names\n  hub status|index|search <lesson|kb> <words> [--root DIR]   the project's state.db and search index\n  mcp [--root DIR] [--http PORT | --connect URL]  MCP server on stdio for Claude Code, Codex, Copilot, Grok Build\n  hub stop                                  void every issued token (the signing key is replaced)\n  agents init|plan|task|tick|run|serve|stop|questions|answer|reports|push|merged   the leader and worker agents hub\n  env list|show|render|check|install       profiles in .ai-sdlc/env, secret:<name> from the vault, runtime versions\n  http run|send|import-postman|list        API collections in .ai-sdlc/http (assertions, exit code for CI)\n  research code index|search|repos         full-text index of source across repos (docs and deps need TLS: not yet)\n  db list|query|schema|explain|history     SQLite and PostgreSQL client, read-only by default, secret:<name> passwords\n  logs collect|ingest|search|tail|errors|trace|purge|stats   central dev logs from docker or files, SQLite, trace_id\n  mock run|record|from-openapi|list        mock HTTP server: match, scenarios, forward, request log, /__mock/ admin; record real traffic into a mock\n  mail run|list|show|wait|clear            fake SMTP inbox: keep every mail a service sends, wait for one in a test\n  fault run --to HOST:PORT                 TCP proxy that delays, refuses, black-holes or cuts connections, to test retry and timeout\n  trace run|list|show                      OTLP receiver (JSON, protobuf) and waterfall of one trace_id\n  bench [-n N] -- COMMAND ARGS             run a command N times, wall-time statistics\n  profile run --kind cprofile|tracemalloc|jfr -- CMD | list | show ID   profile with the runtime's own profiler, result kept per commit\n  identity init [--name N]                  register the person (PIN or passphrase) for the console\n  console [--root DIR] [--port N]           local web page: audit, lessons, knowledge base\n  kb serve [--root DIR] [--port N]          local web page for the knowledge base only\n{}", toolcmd::USAGE);
}

fn open_state(path: &str) -> Result<sqlite::Db, sqlite::Error> {
    let db = sqlite::Db::open(&PathBuf::from(path))?;
    db.exec_batch(audit::SCHEMA)?;
    Ok(db)
}

fn run(args: &[String]) -> Result<ExitCode, Box<dyn std::error::Error>> {
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        [] | ["help" | "--help" | "-h"] => usage(),
        ["version" | "--version"] => println!("{VERSION}"),
        ["audit", "verify", db] => {
            let db = open_state(db)?;
            match audit::verify(&db)? {
                None => println!("audit chain OK ({} rows)", audit::count(&db)?),
                Some(id) => {
                    eprintln!("audit chain BROKEN at row {id}");
                    return Ok(ExitCode::from(1));
                }
            }
        }
        ["audit", "append", db, actor, action, target, decision, rest @ ..] => {
            let id = audit::append(&open_state(db)?, actor, action, target, decision, rest.first().copied().unwrap_or(""))?;
            println!("{id}");
        }
        ["vault", rest @ ..] => return Ok(cmd::vault_cmd(rest)?),
        ["guard", rest @ ..] => return Ok(cmd::guard_cmd(rest)?),
        ["run", rest @ ..] => return Ok(cmd::run_cmd(rest)?),
        ["secrets", rest @ ..] => return Ok(cmd::secrets_cmd(rest)?),
        ["token", rest @ ..] => return Ok(cmd::token_cmd(rest)?),
        ["hub", rest @ ..] => return Ok(cmd::hub_cmd(rest)?),
        ["mcp", rest @ ..] => return Ok(cmd::mcp_cmd(rest)?),
        ["agents", rest @ ..] => return Ok(agentscmd::agents_cmd(rest)?),
        ["env", rest @ ..] => return Ok(devcmd::env_cmd(rest)?),
        ["http", rest @ ..] => return Ok(devcmd::http_cmd(rest)?),
        ["research", rest @ ..] => return Ok(devcmd::research_cmd(rest)?),
        ["db", rest @ ..] => return Ok(devcmd::db_cmd(rest)?),
        ["logs", rest @ ..] => return Ok(devcmd::logs_cmd(rest)?),
        ["mock", rest @ ..] => return Ok(devcmd::mock_cmd(rest)?),
        ["mail", rest @ ..] => return Ok(devcmd::mail_cmd(rest)?),
        ["fault", rest @ ..] => return Ok(devcmd::fault_cmd(rest)?),
        ["trace", rest @ ..] => return Ok(devcmd::trace_cmd(rest)?),
        ["tool", rest @ ..] => return Ok(toolcmd::tool_cmd(rest)?),
        ["bench", rest @ ..] => return Ok(devcmd::bench_cmd(rest)?),
        ["profile", rest @ ..] => return Ok(devcmd::profile_cmd(rest)?),
        ["identity", rest @ ..] => return Ok(cmd::identity_cmd(rest)?),
        ["console", rest @ ..] => return Ok(cmd::serve_cmd(rest, console::Mode::Console)?),
        ["kb", "serve", rest @ ..] => return Ok(cmd::serve_cmd(rest, console::Mode::Kb)?),
        [c @ ("issue" | "code" | "changelog" | "sbom" | "test-report" | "json" | "kit" | "wait" | "fake"), rest @ ..] => return toolcmd::run(c, rest),
        _ => {
            usage();
            return Ok(ExitCode::from(2));
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("aisdlc: {e}");
            ExitCode::from(2)
        }
    }
}
