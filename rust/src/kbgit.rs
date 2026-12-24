//! Put a knowledge base page on its own branch with plumbing commands only: the working tree, the index
//! and the current branch are never touched, and nothing is ever written to a main branch. One edit is
//! one new branch `kb/<page>` with one commit on top of the commit HEAD points to.
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn git(dir: &Path, args: &[&str], envs: &[(&str, String)], stdin: Option<&[u8]>) -> Result<String, String> {
    let mut cmd = Command::new("git");
    cmd.args(args).current_dir(dir).stdout(Stdio::piped()).stderr(Stdio::piped());
    for (k, _) in std::env::vars() {
        if k.starts_with("GIT_") {
            cmd.env_remove(k);
        }
    }
    cmd.env("GIT_OPTIONAL_LOCKS", "0").env("GIT_TERMINAL_PROMPT", "0");
    for (k, v) in envs {
        cmd.env(k, v);
    }
    cmd.stdin(if stdin.is_some() { Stdio::piped() } else { Stdio::null() });
    let mut child = cmd.spawn().map_err(|e| format!("cannot run git: {e}"))?;
    if let (Some(data), Some(mut pipe)) = (stdin, child.stdin.take()) {
        use std::io::Write;
        let _ = pipe.write_all(data);
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

/// `kb/` followed by the page name with every character outside `[a-z0-9]` turned into `-`.
pub fn branch_base(page: &str) -> String {
    let slug: String = page.trim_end_matches(".md").to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let slug = slug.split('-').filter(|s| !s.is_empty()).collect::<Vec<_>>().join("-");
    format!("kb/{}", if slug.is_empty() { "page" } else { &slug[..slug.len().min(60)] })
}

pub struct Committed {
    pub branch: String,
    pub commit: String,
}

/// Commit `content` as `path_in_repo` (relative to the repository root) on a new branch under `kb/`.
/// `dir` is any folder inside the repository. `author` is the person's name and e-mail.
pub fn commit_file(dir: &Path, path_in_repo: &str, content: &[u8], page: &str, message: &str, author: (&str, &str)) -> Result<Committed, String> {
    let top = PathBuf::from(git(dir, &["rev-parse", "--show-toplevel"], &[], None).map_err(|_| "the knowledge base is not in a git repository, so edits cannot get a branch".to_string())?);
    let base = git(&top, &["rev-parse", "--verify", "-q", "HEAD"], &[], None).map_err(|_| "the repository has no commit yet".to_string())?;
    let blob = git(&top, &["hash-object", "-w", "--stdin"], &[], Some(content))?;
    if let Ok(old) = git(&top, &["rev-parse", "-q", "--verify", &format!("{base}:{path_in_repo}")], &[], None) {
        if old == blob {
            return Err("nothing changed".into());
        }
    }
    let tmp = std::env::temp_dir().join(format!("aisdlc-kbidx-{}-{}", std::process::id(), crate::util::random_hex(6)));
    let index = [("GIT_INDEX_FILE", tmp.to_string_lossy().into_owned())];
    let result = (|| {
        git(&top, &["read-tree", &base], &index, None)?;
        git(&top, &["update-index", "--add", "--cacheinfo", &format!("100644,{blob},{path_in_repo}")], &index, None)?;
        let tree = git(&top, &["write-tree"], &index, None)?;
        let identity = [
            ("GIT_AUTHOR_NAME", author.0.to_string()),
            ("GIT_AUTHOR_EMAIL", author.1.to_string()),
            ("GIT_COMMITTER_NAME", author.0.to_string()),
            ("GIT_COMMITTER_EMAIL", author.1.to_string()),
        ];
        let commit = git(&top, &["commit-tree", &tree, "-p", &base, "-m", message], &identity, None)?;
        let root = branch_base(page);
        for n in 0..50 {
            let name = if n == 0 { root.clone() } else { format!("{root}-{}", n + 1) };
            git(&top, &["check-ref-format", "--branch", &name], &[], None)?;
            // an empty old value means "the branch must not exist yet": the update is atomic
            match git(&top, &["update-ref", &format!("refs/heads/{name}"), &commit, ""], &[], None) {
                Ok(_) => return Ok(Committed { branch: name, commit }),
                Err(_) if git(&top, &["rev-parse", "-q", "--verify", &format!("refs/heads/{name}")], &[], None).is_ok() => continue,
                Err(e) => return Err(e),
            }
        }
        Err("too many branches with this name".to_string())
    })();
    let _ = std::fs::remove_file(&tmp);
    result
}

/// Short hash and date of the last commit that changed `path_in_repo`, if the file is tracked.
pub fn last_commit(dir: &Path, path_in_repo: &str) -> Option<String> {
    let out = git(dir, &["log", "-1", "--format=%h %cs", "--", path_in_repo], &[], None).ok()?;
    (!out.is_empty()).then_some(out)
}

/// The last commits that changed `path_in_repo`: short hash, date, author, subject.
pub fn history(dir: &Path, path_in_repo: &str, limit: usize) -> Vec<String> {
    let out = git(dir, &["log", &format!("-{limit}"), "--format=%h · %cs · %an · %s", "--", path_in_repo], &[], None).unwrap_or_default();
    out.lines().map(str::to_string).collect()
}

pub fn repo_path(dir: &Path, file: &Path) -> Option<String> {
    let top = PathBuf::from(git(dir, &["rev-parse", "--show-toplevel"], &[], None).ok()?).canonicalize().ok()?;
    // the file (or its folders) may not exist yet: resolve the deepest folder that does, then add the rest
    let mut tail = Vec::new();
    let mut cur = file.to_path_buf();
    let base = loop {
        if let Ok(c) = cur.canonicalize() {
            break c;
        }
        tail.push(cur.file_name()?.to_os_string());
        cur = cur.parent()?.to_path_buf();
    };
    let full = tail.iter().rev().fold(base, |acc, part| acc.join(part));
    Some(full.strip_prefix(top).ok()?.to_string_lossy().replace('\\', "/"))
}

pub fn identity(dir: &Path) -> (String, String) {
    let name = git(dir, &["config", "user.name"], &[], None).ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "ai-sdlc".into());
    let mail = git(dir, &["config", "user.email"], &[], None).ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "ai-sdlc@localhost".into());
    (name, mail)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("aisdlc-kbgit-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        let g = |a: &[&str]| git(&p, a, &[], None).unwrap();
        g(&["init", "-q", "-b", "main"]);
        std::fs::create_dir_all(p.join(".ai-sdlc/kb")).unwrap();
        std::fs::write(p.join(".ai-sdlc/kb/a.md"), "# A\none\n").unwrap();
        g(&["add", "-A"]);
        let id = [("GIT_AUTHOR_NAME", "t".to_string()), ("GIT_AUTHOR_EMAIL", "t@e.test".into()), ("GIT_COMMITTER_NAME", "t".into()), ("GIT_COMMITTER_EMAIL", "t@e.test".into())];
        git(&p, &["commit", "-q", "-m", "init"], &id, None).unwrap();
        p
    }

    #[test]
    fn branch_names_are_safe() {
        assert_eq!(branch_base("design/Payments Outbox.md"), "kb/design-payments-outbox");
        assert_eq!(branch_base("../..//x.md"), "kb/x");
        assert_eq!(branch_base("...md"), "kb/page");
        assert!(branch_base(&"a".repeat(200)).len() <= 63);
    }

    #[test]
    fn an_edit_is_one_branch_one_commit_and_nothing_else_moves() {
        let p = repo("edit");
        let head = git(&p, &["rev-parse", "HEAD"], &[], None).unwrap();
        let status = git(&p, &["status", "--porcelain"], &[], None).unwrap();
        let done = commit_file(&p, ".ai-sdlc/kb/a.md", b"# A\ntwo\n", "a.md", "kb: edit a.md", ("Lương", "l@e.test")).unwrap();
        assert_eq!(done.branch, "kb/a");
        assert_eq!(git(&p, &["rev-parse", "HEAD"], &[], None).unwrap(), head, "HEAD stays");
        assert_eq!(git(&p, &["rev-parse", "main"], &[], None).unwrap(), head, "main stays");
        assert_eq!(git(&p, &["status", "--porcelain"], &[], None).unwrap(), status, "working tree and index stay");
        assert_eq!(std::fs::read_to_string(p.join(".ai-sdlc/kb/a.md")).unwrap(), "# A\none\n");
        assert_eq!(git(&p, &["rev-list", "--count", &format!("{head}..kb/a")], &[], None).unwrap(), "1");
        assert_eq!(git(&p, &["show", "kb/a:.ai-sdlc/kb/a.md"], &[], None).unwrap(), "# A\ntwo");
        assert_eq!(git(&p, &["diff", "--name-only", &head, "kb/a"], &[], None).unwrap(), ".ai-sdlc/kb/a.md");
        assert_eq!(git(&p, &["log", "-1", "--format=%an <%ae>", "kb/a"], &[], None).unwrap(), "Lương <l@e.test>");
    }

    #[test]
    fn a_second_edit_gets_its_own_branch_and_no_change_is_refused() {
        let p = repo("again");
        let one = commit_file(&p, ".ai-sdlc/kb/a.md", b"x\n", "a.md", "m", ("t", "t@e.test")).unwrap();
        let two = commit_file(&p, ".ai-sdlc/kb/a.md", b"y\n", "a.md", "m", ("t", "t@e.test")).unwrap();
        assert_eq!((one.branch.as_str(), two.branch.as_str()), ("kb/a", "kb/a-2"));
        assert_eq!(commit_file(&p, ".ai-sdlc/kb/a.md", b"# A\none\n", "a.md", "m", ("t", "t@e.test")).err().as_deref(), Some("nothing changed"));
        let new = commit_file(&p, ".ai-sdlc/kb/new/b.md", b"# B\n", "new/b.md", "m", ("t", "t@e.test")).unwrap();
        assert_eq!(new.branch, "kb/new-b");
    }

    #[test]
    fn not_a_repository_or_no_commit_is_an_error() {
        let dir = std::env::temp_dir().join(format!("aisdlc-kbgit-none-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(commit_file(&dir, "a.md", b"x", "a.md", "m", ("t", "t@e.test")).err().unwrap().contains("not in a git repository"));
        let empty = std::env::temp_dir().join(format!("aisdlc-kbgit-empty-{}", std::process::id()));
        std::fs::create_dir_all(&empty).unwrap();
        git(&empty, &["init", "-q"], &[], None).unwrap();
        assert!(commit_file(&empty, "a.md", b"x", "a.md", "m", ("t", "t@e.test")).err().unwrap().contains("no commit"));
    }

    #[test]
    fn last_commit_and_repo_path() {
        let p = repo("last");
        assert!(last_commit(&p, ".ai-sdlc/kb/a.md").is_some());
        assert!(last_commit(&p, ".ai-sdlc/kb/none.md").is_none());
        assert_eq!(repo_path(&p, &p.join(".ai-sdlc/kb/a.md")).as_deref(), Some(".ai-sdlc/kb/a.md"));
        assert_eq!(repo_path(&p, &p.join(".ai-sdlc/kb/new/deep/b.md")).as_deref(), Some(".ai-sdlc/kb/new/deep/b.md"), "folders that do not exist yet");
    }
}
