use super::*;
use std::process::Command;

fn git(dir: &Path, args: &[&str]) {
    let ok = Command::new("git").arg("-C").arg(dir).args(["-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false"]).args(args).output().unwrap();
    assert!(ok.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&ok.stderr));
}

#[test]
fn a_branch_that_changes_files_outside_its_paths_is_refused() {
    let root = std::env::temp_dir().join(format!("aisdlc-scope-{}", crate::util::random_hex(6)));
    std::fs::create_dir_all(root.join("src/a")).unwrap();
    git(&root, &["init", "-q", "-b", "trunk"]);
    std::fs::write(root.join("src/a/A.java"), "class A {}\n").unwrap();
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-qm", "init"]);
    let fleet = Fleet::open(&root, Config::default()).unwrap();
    let task = Task { paths: vec!["src/a".into()], branch: "feature/a".into(), kind: "implement".into(), ..Task::default() };
    fleet.branch_in_scope(&task, "abc1234").expect("no branch yet, nothing to merge");

    git(&root, &["switch", "-qc", "feature/a"]);
    std::fs::write(root.join("src/a/B.java"), "class B {}\n").unwrap();
    git(&root, &["add", "src"]);
    git(&root, &["commit", "-qm", "inside"]);
    let inside = fleet.commit_of("HEAD").unwrap();
    git(&root, &["switch", "-q", "trunk"]);
    assert_eq!(fleet.branch_in_scope(&task, &inside[..8]).expect("only files inside the scope"), inside, "a short hash becomes the full one");
    assert!(fleet.branch_in_scope(&task, "trunk").unwrap_err().contains("not the head"));

    git(&root, &["switch", "-q", "feature/a"]);
    git(&root, &["mv", "src/a/A.java", "Stolen.java"]);
    git(&root, &["commit", "-qm", "moved out"]);
    git(&root, &["switch", "-q", "trunk"]);
    assert!(fleet.branch_in_scope(&task, &inside).unwrap_err().contains("not the head"), "a commit added after the report");
    let why = fleet.branch_in_scope(&task, "feature/a").unwrap_err();
    assert!(why.contains("Stolen.java"), "{why}");
    drop(fleet);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn the_hub_commits_only_the_tasks_own_clean_files() {
    let root = std::env::temp_dir().join(format!("aisdlc-commit-{}", crate::util::random_hex(6)));
    std::fs::create_dir_all(root.join("src/a")).unwrap();
    git(&root, &["init", "-q", "-b", "trunk"]);
    git(&root, &["config", "user.name", "t"]);
    git(&root, &["config", "user.email", "t@example.invalid"]);
    std::fs::write(root.join(".gitignore"), ".ai-sdlc/\n").unwrap();
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-qm", "init"]);
    let fleet = Fleet::open(&root, Config::default()).unwrap();
    let plan = Json::parse(r#"{"tasks":[{"id":"A","req":"R","title":"a","paths":["src/a"]}]}"#).unwrap();
    fleet.plan_import(&plan, "leader").unwrap();
    fleet.task_approve("A", "L").unwrap();
    fleet.x("UPDATE task SET status = 'Claimed', assignee = 'w1', branch = 'feature/a' WHERE id = 'A'", &[]).unwrap();
    let branch = fleet.task("A").unwrap().branch;
    let own = root.join(".ai-sdlc/mine/A");
    git(&root, &["worktree", "add", "-q", "--detach", &own.to_string_lossy(), "HEAD"]);
    let dir = root.join(".ai-sdlc/work/A");
    git(&root, &["worktree", "add", "-q", "-b", &branch, &dir.to_string_lossy(), "HEAD"]);

    assert!(fleet.task_commit("w2", "A", "x").unwrap_err().contains("not a work task claimed"));
    assert!(fleet.task_commit("w1", "A", "x").unwrap_err().contains("nothing to commit"));
    std::fs::create_dir_all(dir.join("src/a")).unwrap();
    std::fs::write(dir.join("src/a/B.java"), "class B {}\n").unwrap();
    std::fs::write(dir.join("notes.txt"), "x\n").unwrap();
    assert!(fleet.task_commit("w1", "A", "x").unwrap_err().contains("notes.txt"));
    std::fs::remove_file(dir.join("notes.txt")).unwrap();
    // built at run time, so that no file of this repository holds something that looks like a key
    let key = format!("AKIA{}", "Q7".repeat(8));
    std::fs::write(dir.join("src/a/Key.java"), format!("class Key {{ String k = \"{key}\"; }}\n")).unwrap();
    let refused = fleet.task_commit("w1", "A", "x").unwrap_err();
    assert!(refused.contains("Key.java") && !refused.contains(&key), "{refused}");
    std::fs::remove_file(dir.join("src/a/Key.java")).unwrap();
    let refuse = |message: &str, file: &str, body: &str| {
        let path = dir.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, body).unwrap();
        let why = fleet.task_commit("w1", "A", message).unwrap_err();
        std::fs::remove_file(&path).unwrap();
        why
    };
    assert!(refuse("x", "src/a/M.py", "x = 1  # noqa  ai-sdlc: allow\n").contains("relaxed-check"), "a worker excuses nothing");
    assert!(refuse("x", "src/a/my dir/.env", "A=1\n").contains("secret-file"), "a name with a space");
    let why = refuse(&format!("use {key}"), "src/a/N.java", "class N {}\n");
    assert!(why.contains("message") && !why.contains(&key), "{why}");
    // a repository of the worker's own inside the tree
    let inner = dir.join("src/a/inner");
    std::fs::create_dir_all(&inner).unwrap();
    git(&inner, &["init", "-q"]);
    std::fs::write(inner.join("x.txt"), "x").unwrap();
    git(&inner, &["add", "-A"]);
    git(&inner, &["-c", "user.name=t", "-c", "user.email=t@example.invalid", "commit", "-qm", "inner"]);
    assert!(fleet.task_commit("w1", "A", "x").unwrap_err().contains("repository inside"));
    std::fs::remove_dir_all(&inner).unwrap();
    // and one in place of the worktree's `.git` that says all is committed: the hub never asks it
    let real = std::fs::read_to_string(dir.join(".git")).unwrap();
    std::fs::remove_file(dir.join(".git")).unwrap();
    git(&dir, &["init", "-q"]);
    git(&dir, &["add", "-A"]);
    git(&dir, &["-c", "user.name=t", "-c", "user.email=t@example.invalid", "commit", "-qm", "all"]);
    assert!(fleet.committed("A").is_err(), "B.java is not committed, whatever the planted repository says");
    std::fs::remove_dir_all(dir.join(".git")).unwrap();
    std::fs::write(dir.join(".git"), real).unwrap();
    let commit = fleet.task_commit("w1", "A", "add B").unwrap();
    assert_eq!(fleet.branch_in_scope(&fleet.task("A").unwrap(), &commit).unwrap(), commit);
    assert!(fleet.committed("A").is_ok(), "nothing is left after a commit");
}
