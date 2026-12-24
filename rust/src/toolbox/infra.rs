//! Docker, Compose, Kubernetes and CI files, read line by line: templates and anchors do not break the check.
use super::{lines_or, listing, opt, read, Args, Entry, Kind::*, Tool};
use std::path::Path;

/// The files to check: the one named, or every file of the project that `want` accepts.
fn files(root: &Path, named: &str, want: fn(&Entry, &str) -> bool) -> Result<Vec<(String, String)>, String> {
    if !named.is_empty() {
        let full = super::open(root, named)?;
        if full.is_file() {
            return Ok(vec![(named.to_string(), read(root, named)?)]);
        }
    }
    Ok(listing(root, named)?.into_iter().filter_map(|e| e.text().filter(|t| want(&e, t)).map(|t| (e.rel, t))).collect())
}

fn report(files: &[(String, String)], found: Vec<String>, none: &str) -> String {
    if files.is_empty() {
        return format!("{none}\n");
    }
    let names: Vec<&str> = files.iter().map(|f| f.0.as_str()).collect();
    format!("Đã xem {} file: {}\n\n{}", files.len(), names.join(", "), lines_or(found, "không thấy vấn đề quen thuộc"))
}

/// `image:tag` is pinned when it has a digest or a tag other than latest.
fn unpinned(image: &str) -> bool {
    let last = image.rsplit('/').next().unwrap_or(image);
    !image.contains('@') && !image.contains('$') && image != "scratch" && (!last.contains(':') || last.ends_with(":latest"))
}

fn docker_check(root: &Path, a: &Args) -> Result<String, String> {
    let list = files(root, a.get("path"), |e, _| e.name() == "Dockerfile" || e.name().starts_with("Dockerfile.") || e.name().ends_with(".Dockerfile"))?;
    let mut found = Vec::new();
    for (name, text) in &list {
        let mut stages: Vec<String> = Vec::new();
        let (mut user, mut health) = (None, false);
        for (i, line) in text.lines().enumerate() {
            let words: Vec<&str> = line.split_whitespace().collect();
            let Some(first) = words.first() else { continue };
            let mut say = |msg: &str| found.push(format!("{name}:{}: {msg}", i + 1));
            match first.to_uppercase().as_str() {
                "FROM" => {
                    user = None;
                    let image = words.iter().skip(1).find(|w| !w.starts_with("--")).copied().unwrap_or("");
                    if unpinned(image) && !stages.iter().any(|s| s == image) {
                        say("image không ghim phiên bản (latest)");
                    }
                    if words.len() >= 4 && words[words.len() - 2].eq_ignore_ascii_case("as") {
                        stages.push(words[words.len() - 1].to_string());
                    }
                }
                "USER" => user = words.get(1).map(|w| w.to_string()),
                "HEALTHCHECK" => health = true,
                "ADD" if !line.contains("http") && !line.contains(".tar") => say("dùng COPY thay ADD khi chỉ chép file"),
                "COPY" if words.len() >= 3 && words[words.len() - 2] == "." => say("COPY . : kiểm .dockerignore để không chép .env, .git vào image"),
                "ENV" | "ARG" if ["PASSWORD", "SECRET", "TOKEN", "API_KEY"].iter().any(|k| line.to_uppercase().contains(k)) && line.contains('=') => say("secret đặt trong ENV/ARG nằm lại trong image"),
                "RUN" => {
                    if (line.contains("curl ") || line.contains("wget ")) && (line.contains("| sh") || line.contains("| bash")) {
                        say("tải rồi chạy thẳng script từ mạng");
                    }
                    if line.contains("apt-get install") && !line.contains("--no-install-recommends") {
                        say("apt-get install thiếu --no-install-recommends");
                    }
                    if line.contains("chmod 777") || line.contains("chmod -R 777") {
                        say("chmod 777");
                    }
                }
                _ => {}
            }
        }
        if user.as_deref().is_none_or(|u| u == "root" || u == "0") {
            found.push(format!("{name}: container chạy bằng root (thêm USER)"));
        }
        if !health {
            found.push(format!("{name}: không có HEALTHCHECK (bỏ qua nếu nền tảng tự kiểm)"));
        }
    }
    Ok(report(&list, found, "không thấy Dockerfile"))
}

/// Line checks shared by Compose and Kubernetes.
fn container_line(line: &str) -> Option<&'static str> {
    let t = line.trim().trim_start_matches("- ");
    let (key, value) = t.split_once(':')?;
    let value = value.trim().trim_matches(['"', '\'']);
    Some(match (key, value) {
        ("image", v) if !v.is_empty() && !v.contains("{{") && unpinned(v) => "image không ghim phiên bản",
        ("privileged", "true") => "privileged: container có gần như toàn quyền máy chủ",
        ("network_mode", "host") | ("hostNetwork", "true") => "dùng mạng của máy chủ",
        ("hostPID", "true") | ("pid", "host") => "thấy được tiến trình của máy chủ",
        ("allowPrivilegeEscalation", "true") => "cho phép leo thang quyền",
        ("runAsUser", "0") => "chạy bằng root",
        ("user", "root") => "chạy bằng root",
        ("type", "LoadBalancer") => "mở ra ngoài cụm: kiểm có cần không",
        _ => return None,
    })
}

fn compose_check(root: &Path, a: &Args) -> Result<String, String> {
    let list = files(root, a.get("path"), |e, _| matches!(e.ext(), "yml" | "yaml") && (e.name().starts_with("docker-compose") || e.name().starts_with("compose")))?;
    let mut found = Vec::new();
    for (name, text) in &list {
        for (i, line) in text.lines().enumerate() {
            let mut say = |msg: &str| found.push(format!("{name}:{}: {msg}", i + 1));
            if let Some(msg) = container_line(line) {
                say(msg);
            }
            if line.contains("/var/run/docker.sock") {
                say("gắn docker.sock: container điều khiển được cả máy");
            }
            let t = line.trim().trim_start_matches("- ").trim_matches(['"', '\'']);
            // "5432:5432" listens on every address; "127.0.0.1:5432:5432" does not
            if t.split(':').count() == 2 && ["5432", "3306", "6379", "27017", "9200", "5672"].iter().any(|p| t.ends_with(&format!(":{p}"))) {
                say("cổng database mở ra mọi địa chỉ (thêm 127.0.0.1:)");
            }
            let upper = t.to_uppercase();
            if (upper.contains("PASSWORD") || upper.contains("SECRET") || upper.contains("TOKEN")) && !t.contains("${") && t.split_once([':', '=']).is_some_and(|(_, v)| !v.trim().is_empty() && !v.trim().starts_with('/')) {
                say("mật khẩu viết thẳng trong file (dùng ${BIẾN} hoặc secrets)");
            }
        }
        if !text.contains("restart:") {
            found.push(format!("{name}: không service nào có restart"));
        }
        if !text.contains("healthcheck:") {
            found.push(format!("{name}: không service nào có healthcheck"));
        }
    }
    Ok(report(&list, found, "không thấy file compose"))
}

fn k8s_check(root: &Path, a: &Args) -> Result<String, String> {
    let list = files(root, a.get("path"), |e, t| matches!(e.ext(), "yml" | "yaml") && t.lines().any(|l| l.starts_with("apiVersion:")) && t.lines().any(|l| l.starts_with("kind:")))?;
    let mut found = Vec::new();
    for (name, text) in &list {
        let mut first = 1;
        for doc in text.split("\n---") {
            let kind = doc.lines().find_map(|l| l.strip_prefix("kind:")).map_or("", str::trim);
            for (i, line) in doc.lines().enumerate() {
                if let Some(msg) = container_line(line) {
                    found.push(format!("{name}:{}: {msg}", first + i));
                }
            }
            if ["Deployment", "StatefulSet", "DaemonSet", "Job", "CronJob", "Pod"].contains(&kind) {
                let mut missing = Vec::new();
                for (needle, what) in [("limits:", "resources.limits"), ("requests:", "resources.requests"), ("runAsNonRoot: true", "runAsNonRoot"), ("readOnlyRootFilesystem: true", "readOnlyRootFilesystem")] {
                    if !doc.contains(needle) {
                        missing.push(what);
                    }
                }
                if matches!(kind, "Deployment" | "StatefulSet") {
                    for (needle, what) in [("readinessProbe:", "readinessProbe"), ("livenessProbe:", "livenessProbe")] {
                        if !doc.contains(needle) {
                            missing.push(what);
                        }
                    }
                    if doc.lines().any(|l| l.trim() == "replicas: 1") {
                        found.push(format!("{name} ({kind}): chỉ 1 replica, triển khai hoặc lỗi node là gián đoạn"));
                    }
                }
                if !missing.is_empty() {
                    found.push(format!("{name} ({kind}): thiếu {}", missing.join(", ")));
                }
            }
            first += doc.matches('\n').count() + 1;
        }
    }
    Ok(report(&list, found, "không thấy manifest Kubernetes"))
}

fn ci_check(root: &Path, a: &Args) -> Result<String, String> {
    let list = files(root, a.get("path"), |e, _| matches!(e.ext(), "yml" | "yaml") && (e.rel.starts_with(".github/workflows/") || e.name() == ".gitlab-ci.yml"))?;
    let mut found = Vec::new();
    for (name, text) in &list {
        let github = !name.ends_with(".gitlab-ci.yml");
        for (i, line) in text.lines().enumerate() {
            let mut say = |msg: &str| found.push(format!("{name}:{}: {msg}", i + 1));
            let t = line.trim().trim_start_matches("- ");
            if let Some(action) = t.strip_prefix("uses:") {
                let action = action.split('#').next().unwrap_or("").trim().trim_matches(['"', '\'']);
                let pinned = action.rsplit_once('@').is_some_and(|(_, r)| r.len() == 40 && r.chars().all(|c| c.is_ascii_hexdigit()));
                if !pinned && !action.starts_with("./") && !action.starts_with("actions/") && !action.starts_with("docker://") {
                    say("action bên thứ ba chưa ghim bằng mã commit");
                }
            }
            if t.starts_with("pull_request_target") {
                say("pull_request_target chạy với secret của repo: không checkout mã của PR ở đây");
            }
            if t.contains("${{ github.event.") && !t.starts_with("if:") {
                say("đưa dữ liệu của sự kiện thẳng vào lệnh: có thể bị chèn lệnh");
            }
            if t == "permissions: write-all" {
                say("cấp mọi quyền cho token CI");
            }
            if (t.contains("curl ") || t.contains("wget ")) && (t.contains("| sh") || t.contains("| bash")) {
                say("tải rồi chạy thẳng script từ mạng");
            }
            if let Some(image) = t.strip_prefix("image:") {
                if unpinned(image.trim().trim_matches(['"', '\''])) && !image.trim().is_empty() {
                    say("image không ghim phiên bản");
                }
            }
        }
        if github && !text.contains("permissions:") {
            found.push(format!("{name}: chưa khai permissions, token có quyền mặc định"));
        }
        if github && !text.contains("timeout-minutes:") {
            found.push(format!("{name}: không đặt timeout-minutes"));
        }
    }
    Ok(report(&list, found, "không thấy pipeline (.github/workflows hoặc .gitlab-ci.yml)"))
}

pub const TOOLS: &[Tool] = &[
    Tool { name: "docker_check", title: "Soi Dockerfile", help: "Tìm: image latest, chạy bằng root, secret trong ENV, COPY cả thư mục, tải script rồi chạy. Để trống là quét cả project.", about: "Risky settings in Dockerfiles.", fields: &[opt("path", "File hoặc thư mục", "Dockerfile", Line)], run: docker_check },
    Tool { name: "compose_check", title: "Soi Docker Compose", help: "Tìm: privileged, mạng host, docker.sock, cổng database mở ra ngoài, mật khẩu viết thẳng, thiếu healthcheck.", about: "Risky settings in Docker Compose files.", fields: &[opt("path", "File hoặc thư mục", "docker-compose.yml", Line)], run: compose_check },
    Tool { name: "k8s_check", title: "Soi Kubernetes", help: "Tìm: thiếu giới hạn tài nguyên, thiếu probe, chạy bằng root, privileged, image latest, chỉ một replica.", about: "Missing limits and probes and risky settings in Kubernetes manifests.", fields: &[opt("path", "File hoặc thư mục", "k8s", Line)], run: k8s_check },
    Tool { name: "ci_check", title: "Soi pipeline CI", help: "Đọc GitHub Actions và GitLab CI: action chưa ghim, quyền token quá rộng, dữ liệu sự kiện đưa vào lệnh, thiếu timeout.", about: "Risky settings in GitHub Actions and GitLab CI files.", fields: &[opt("path", "File hoặc thư mục", ".github/workflows", Line)], run: ci_check },
];
