//! Read-only git. No external diff driver, text conversion, hook or file monitor of the repository is run,
//! and secret files are left out of every diff.
use super::{lines_or, need, opt, Args, Kind::*, Tool};
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};

const MAX_BYTES: u64 = 2_000_000;

fn git(root: &Path, args: &[&str]) -> Result<String, String> {
    let mut cmd = Command::new("git");
    cmd.args(["--no-pager", "--no-optional-locks", "-c", "core.fsmonitor=false", "-c", "core.hooksPath=/dev/null", "-c", "log.showSignature=false", "-c", "core.quotepath=false", "-c", "color.ui=false"]);
    cmd.args(args).current_dir(root).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    for (k, _) in std::env::vars() {
        if k.starts_with("GIT_") {
            cmd.env_remove(k);
        }
    }
    cmd.env("GIT_TERMINAL_PROMPT", "0");
    let mut child = cmd.spawn().map_err(|e| format!("cannot run git: {e}"))?;
    let mut out = Vec::new();
    if let Some(pipe) = child.stdout.as_mut() {
        pipe.take(MAX_BYTES).read_to_end(&mut out).map_err(|e| format!("cannot read git: {e}"))?;
    }
    if out.len() as u64 >= MAX_BYTES {
        let _ = child.kill();
        let _ = child.wait();
    } else {
        let done = child.wait_with_output().map_err(|e| format!("cannot run git: {e}"))?;
        if !done.status.success() {
            return Err(format!("git: {}", String::from_utf8_lossy(&done.stderr).trim()));
        }
    }
    Ok(String::from_utf8_lossy(&out).into_owned())
}

/// A commit, branch or tag name: never an option, never `<rev>:<file>`.
fn rev(text: &str) -> Result<&str, String> {
    let ok = !text.starts_with('-') && text.len() <= 200 && text.chars().all(|c| c.is_ascii_alphanumeric() || "._/~^@{}-".contains(c));
    ok.then_some(text).ok_or_else(|| format!("'{text}' is not a commit, branch or tag name"))
}

/// A path for git: relative, inside the project, not a secret file.
fn path(text: &str) -> Result<String, String> {
    let bad = text.starts_with('-') || text.starts_with('/') || text.starts_with(':') || text.split(['/', '\\']).any(|p| p == "..");
    if bad {
        return Err(format!("'{text}' is not a path inside the project"));
    }
    if crate::code::is_secret_file(text.rsplit('/').next().unwrap_or(text)) {
        return Err(format!("{text} may hold secrets and is not read"));
    }
    Ok(format!(":(literal){text}"))
}

/// The names that may be shown, from a `--name-only` listing.
fn open_names(list: &str) -> Vec<String> {
    list.lines().filter(|n| !n.is_empty()).filter_map(|n| path(n).ok()).take(200).collect()
}

fn status(root: &Path, _: &Args) -> Result<String, String> {
    let out = git(root, &["status", "--short", "--branch", "--untracked-files=all"])?;
    Ok(if out.lines().count() <= 1 { format!("{}(không có thay đổi nào)\n", out) } else { out })
}

fn log(root: &Path, a: &Args) -> Result<String, String> {
    let limit = format!("-{}", a.number("limit", 20, 1, 200)?);
    let mut args = vec!["log", &limit, "--date=short", "--format=%h  %cd  %an  %s"];
    let file;
    if !a.get("path").is_empty() {
        file = path(a.get("path"))?;
        args.extend(["--", &file]);
    }
    Ok(lines_or(git(root, &args)?.lines().map(str::to_string).collect(), "chưa có commit nào"))
}

fn diff(root: &Path, a: &Args) -> Result<String, String> {
    let mut range: Vec<&str> = Vec::new();
    if a.flag("staged") {
        range.push("--cached");
    }
    if !a.get("base").is_empty() {
        range.push(rev(a.get("base"))?);
    }
    let file = if a.get("path").is_empty() { None } else { Some(path(a.get("path"))?) };
    let mut list = vec!["diff", "--name-only", "--no-renames"];
    list.extend(&range);
    list.push("--");
    list.extend(file.as_deref());
    let names = open_names(&git(root, &list)?);
    if names.is_empty() {
        return Ok("không có khác biệt\n".into());
    }
    let mut show = vec!["diff", "--no-ext-diff", "--no-textconv", "--stat", "--patch"];
    show.extend(&range);
    show.push("--");
    show.extend(names.iter().map(String::as_str));
    git(root, &show)
}

fn show(root: &Path, a: &Args) -> Result<String, String> {
    let name = rev(a.or("commit", "HEAD"))?;
    let commit = git(root, &["rev-parse", "--verify", "--quiet", &format!("{name}^{{commit}}")]).map_err(|_| format!("there is no commit '{name}'"))?;
    let commit = commit.trim();
    let head = git(root, &["show", "--no-patch", "--format=commit %H%nauthor %an%ndate   %ci%n%n%B", commit])?;
    let names = open_names(&git(root, &["diff-tree", "--no-commit-id", "--name-only", "--no-renames", "-r", "--root", commit])?);
    if names.is_empty() {
        return Ok(head);
    }
    let mut args = vec!["show", "--format=", "--no-ext-diff", "--no-textconv", "--stat", "--patch", commit, "--"];
    args.extend(names.iter().map(String::as_str));
    Ok(head + &git(root, &args)?)
}

fn blame(root: &Path, a: &Args) -> Result<String, String> {
    let file = a.get("path");
    super::open(root, file)?;
    path(file)?;
    let start = a.number("start", 1, 1, 1_000_000)?;
    let range = format!("{start},+{}", a.number("lines", 80, 1, 500)?);
    git(root, &["blame", "--no-textconv", "--date=short", "-L", &range, "--", file])
}

fn branches(root: &Path, _: &Args) -> Result<String, String> {
    let out = git(root, &["for-each-ref", "--sort=-committerdate", "--format=%(HEAD) %(refname:short)  %(committerdate:short)  %(authorname)  %(subject)", "refs/heads", "refs/remotes"])?;
    Ok(lines_or(out.lines().take(100).map(str::to_string).collect(), "chưa có nhánh nào"))
}

fn hotspots(root: &Path, a: &Args) -> Result<String, String> {
    let limit = format!("-{}", a.number("commits", 200, 10, 2000)?);
    let out = git(root, &["log", &limit, "--name-only", "--format=", "--no-renames"])?;
    let mut count: std::collections::BTreeMap<&str, usize> = Default::default();
    for name in out.lines().filter(|l| !l.is_empty()) {
        *count.entry(name).or_default() += 1;
    }
    let mut top: Vec<(&str, usize)> = count.into_iter().collect();
    top.sort_by_key(|(name, n)| (std::cmp::Reverse(*n), *name));
    Ok(lines_or(top.iter().take(30).map(|(name, n)| format!("{n:>5} lần  {name}")).collect(), "chưa có commit nào"))
}

pub const TOOLS: &[Tool] = &[
    Tool { name: "git_status", title: "Trạng thái repo", help: "Đang ở nhánh nào, file nào đã sửa, file nào chưa được git theo dõi. Ký hiệu đầu dòng: M là sửa, A là thêm, D là xóa, ?? là file mới.", about: "Branch, staged, unstaged and untracked files of the project repository (read only).", fields: &[], run: status },
    Tool { name: "git_log", title: "Lịch sử commit", help: "Các commit mới nhất: mã, ngày, người viết, tiêu đề. Điền đường dẫn để chỉ xem commit đụng tới file đó.", about: "Recent commits, optionally of one path.", fields: &[opt("path", "Chỉ của file hoặc thư mục", "src/main.rs", Line), opt("limit", "Số commit (1-200)", "20", Number)], run: log },
    Tool { name: "git_diff", title: "Xem thay đổi", help: "Khác biệt chưa commit, hoặc so với một nhánh, tag, commit. File chứa secret bị bỏ ra. Dòng bắt đầu bằng + là thêm, - là xóa.", about: "Diff of the working tree, or of the index with staged, or against base. Secret files are left out.", fields: &[opt("base", "So với nhánh, tag hoặc commit", "main", Line), opt("path", "Chỉ của file hoặc thư mục", "src", Line), opt("staged", "Chỉ phần đã git add", "", Flag)], run: diff },
    Tool { name: "git_show", title: "Xem một commit", help: "Người viết, ngày, lời nhắn và nội dung thay đổi của một commit. Để trống là commit mới nhất.", about: "One commit: message and patch. Secret files are left out.", fields: &[opt("commit", "Commit, nhánh hoặc tag", "HEAD", Line)], run: show },
    Tool { name: "git_blame", title: "Ai sửa dòng nào", help: "Với từng dòng của file: commit nào, ai, ngày nào sửa lần cuối. Dùng khi cần biết vì sao một đoạn mã như vậy.", about: "Who last changed each line of a file.", fields: &[need("path", "File", "src/main.rs", Line), opt("start", "Từ dòng", "1", Number), opt("lines", "Số dòng (1-500)", "80", Number)], run: blame },
    Tool { name: "git_branches", title: "Danh sách nhánh", help: "Nhánh trên máy và nhánh đã lấy về từ remote, nhánh mới nhất ở trên. Dấu * là nhánh đang đứng.", about: "Local and remote-tracking branches, newest first.", fields: &[], run: branches },
    Tool { name: "git_hotspots", title: "File hay bị sửa", help: "File bị đụng nhiều nhất trong các commit gần đây. Đây thường là chỗ dễ lỗi và nên có test kỹ.", about: "Files changed most often in the last commits.", fields: &[opt("commits", "Xét bao nhiêu commit (10-2000)", "200", Number)], run: hotspots },
];
