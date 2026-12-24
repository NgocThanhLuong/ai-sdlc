//! Routes in the code, OpenAPI files, HTTP status codes.
use super::{is_source, lines_or, listing, need, opt, read, short, Args, Kind::*, Tool};
use crate::json::Json;
use std::collections::BTreeMap;
use std::path::Path;

/// The first quoted string of a piece of text.
fn quoted(text: &str) -> Option<&str> {
    let start = text.find(['"', '\'', '`'])?;
    let q = text[start..].chars().next()?;
    let rest = &text[start + 1..];
    rest.find(q).map(|end| &rest[..end])
}

/// `(method, path)` when a line declares an HTTP route.
fn route(line: &str, ext: &str) -> Option<(String, String)> {
    let t = line.trim();
    // Spring, NestJS, JAX-RS
    for (mark, method) in [("@GetMapping", "GET"), ("@PostMapping", "POST"), ("@PutMapping", "PUT"), ("@DeleteMapping", "DELETE"), ("@PatchMapping", "PATCH"), ("@RequestMapping", "ANY"), ("@Get(", "GET"), ("@Post(", "POST"), ("@Put(", "PUT"), ("@Delete(", "DELETE"), ("@Patch(", "PATCH"), ("@Path(", "ANY"), ("[HttpGet", "GET"), ("[HttpPost", "POST"), ("[HttpPut", "PUT"), ("[HttpDelete", "DELETE"), ("[Route", "ANY")] {
        if let Some(rest) = t.strip_prefix(mark) {
            if rest.starts_with(|c: char| c.is_alphabetic()) {
                continue;
            }
            return Some((method.into(), quoted(rest).unwrap_or("/").to_string()));
        }
    }
    // Express, Koa, FastAPI, Flask, gin, chi, net/http, minimal APIs
    let receivers = ["app.", "router.", "r.", "e.", "api.", "bp.", "blueprint.", "group.", "mux.", "server.", "@app.", "@router.", "@bp.", "@api.", "http."];
    for receiver in receivers {
        for (i, _) in t.match_indices(receiver) {
            if t[..i].ends_with(|c: char| c.is_alphanumeric() || c == '_' || c == '@' && !receiver.starts_with('@')) {
                continue;
            }
            let rest = &t[i + receiver.len()..];
            let Some((call, args)) = rest.split_once('(') else { continue };
            let method = match call {
                "get" | "GET" | "Get" | "MapGet" => "GET",
                "post" | "POST" | "Post" | "MapPost" => "POST",
                "put" | "PUT" | "Put" | "MapPut" => "PUT",
                "delete" | "DELETE" | "Delete" | "MapDelete" => "DELETE",
                "patch" | "PATCH" | "Patch" | "MapPatch" => "PATCH",
                "route" | "HandleFunc" | "Handle" | "all" | "Any" | "api_route" => "ANY",
                _ => continue,
            };
            let args = args.trim_start();
            if !args.starts_with(['"', '\'', '`']) {
                continue;
            }
            let path = quoted(args)?;
            if !path.starts_with('/') && ext != "py" {
                continue;
            }
            let method = match args.split_once("methods=[").and_then(|(_, m)| quoted(m)) {
                Some(m) => m.to_string(),
                None => method.to_string(),
            };
            return Some((method, path.to_string()));
        }
    }
    None
}

fn routes(root: &Path, a: &Args) -> Result<String, String> {
    let mut found = Vec::new();
    for e in listing(root, a.get("under"))?.into_iter().filter(|e| is_source(e.ext())) {
        let Some(text) = e.text() else { continue };
        for (i, line) in text.lines().enumerate() {
            if let Some((method, path)) = route(line, e.ext()) {
                found.push(format!("{method:<7} {path:<40} {}:{}", e.rel, i + 1));
            }
        }
        if found.len() >= 500 {
            break;
        }
    }
    Ok(lines_or(found, "không thấy route nào"))
}

/// An OpenAPI document from a file of the project.
fn spec(root: &Path, file: &str) -> Result<Json, String> {
    let text = read(root, file)?;
    let doc = if text.trim_start().starts_with('{') { Json::parse(&text)? } else { crate::yaml::parse(&text).map_err(|e| format!("{file}: {e}"))? };
    if doc.get("paths").is_none() {
        return Err(format!("{file} has no 'paths': not an OpenAPI document"));
    }
    Ok(doc)
}

#[derive(Default)]
struct Operation {
    summary: String,
    required: Vec<String>,
    optional: Vec<String>,
    codes: Vec<String>,
    body_required: bool,
}

fn operations(doc: &Json) -> BTreeMap<String, Operation> {
    let mut out = BTreeMap::new();
    let Some(Json::Obj(paths)) = doc.get("paths") else { return out };
    for (path, item) in paths {
        let Json::Obj(members) = item else { continue };
        for (method, op) in members {
            if !["get", "put", "post", "delete", "patch", "head", "options"].contains(&method.as_str()) {
                continue;
            }
            let mut o = Operation { summary: op.get("summary").and_then(Json::as_str).unwrap_or("").to_string(), ..Default::default() };
            for list in [item.get("parameters"), op.get("parameters")].into_iter().flatten() {
                for p in list.as_array().unwrap_or(&[]) {
                    let name = p.get("name").or_else(|| p.get("$ref")).and_then(Json::as_str).unwrap_or("?");
                    let place = p.get("in").and_then(Json::as_str).unwrap_or("ref");
                    let key = format!("{name} ({place})");
                    if p.get("required").and_then(Json::as_bool) == Some(true) { o.required.push(key) } else { o.optional.push(key) }
                }
            }
            o.body_required = op.get("requestBody").and_then(|b| b.get("required")).and_then(Json::as_bool) == Some(true);
            if let Some(Json::Obj(codes)) = op.get("responses") {
                o.codes = codes.iter().map(|(c, _)| c.clone()).collect();
            }
            out.insert(format!("{} {path}", method.to_uppercase()), o);
        }
    }
    out
}

fn openapi_list(root: &Path, a: &Args) -> Result<String, String> {
    let ops = operations(&spec(root, a.get("path"))?);
    let lines: Vec<String> = ops
        .iter()
        .map(|(key, o)| {
            let need = if o.required.is_empty() { String::new() } else { format!("\n    bắt buộc: {}", o.required.join(", ")) };
            format!("{key}  {}{need}\n    trả về: {}", o.summary, o.codes.join(", "))
        })
        .collect();
    Ok(format!("{} thao tác\n{}", ops.len(), lines_or(lines, "")))
}

/// What a client of the old document would notice in the new one.
fn openapi_diff(root: &Path, a: &Args) -> Result<String, String> {
    let (old, new) = (operations(&spec(root, a.get("old"))?), operations(&spec(root, a.get("new"))?));
    let (mut breaking, mut added) = (Vec::new(), Vec::new());
    for (key, o) in &old {
        let Some(n) = new.get(key) else {
            breaking.push(format!("  đã bỏ {key}"));
            continue;
        };
        for p in n.required.iter().filter(|p| !o.required.contains(p)) {
            breaking.push(format!("  {key}: tham số {p} giờ bắt buộc"));
        }
        for p in o.required.iter().chain(&o.optional).filter(|p| !n.required.contains(p) && !n.optional.contains(p)) {
            breaking.push(format!("  {key}: đã bỏ tham số {p}"));
        }
        if n.body_required && !o.body_required {
            breaking.push(format!("  {key}: giờ bắt buộc có body"));
        }
        for c in o.codes.iter().filter(|c| c.starts_with('2') && !n.codes.contains(c)) {
            breaking.push(format!("  {key}: không còn trả {c}"));
        }
    }
    for key in new.keys().filter(|k| !old.contains_key(*k)) {
        added.push(format!("  mới: {key}"));
    }
    Ok(format!("Thay đổi có thể làm hỏng client:\n{}\nThêm mới:\n{}", lines_or(breaking, "  (không thấy)"), lines_or(added, "  (không có)")))
}

const STATUS: &[(u16, &str, &str)] = &[
    (100, "Continue", "Máy chủ đã nhận header, gửi tiếp body."),
    (101, "Switching Protocols", "Đổi giao thức, ví dụ sang WebSocket."),
    (200, "OK", "Thành công."),
    (201, "Created", "Đã tạo tài nguyên mới; thường kèm header Location."),
    (202, "Accepted", "Đã nhận, xử lý sau."),
    (204, "No Content", "Thành công, không có body."),
    (206, "Partial Content", "Trả một phần theo header Range."),
    (301, "Moved Permanently", "Đổi địa chỉ vĩnh viễn; client và máy tìm kiếm nhớ."),
    (302, "Found", "Chuyển tạm thời; nhiều client đổi POST thành GET."),
    (303, "See Other", "Xem kết quả ở địa chỉ khác bằng GET."),
    (304, "Not Modified", "Bản trong cache còn dùng được."),
    (307, "Temporary Redirect", "Chuyển tạm thời, giữ nguyên method và body."),
    (308, "Permanent Redirect", "Chuyển vĩnh viễn, giữ nguyên method và body."),
    (400, "Bad Request", "Request sai cú pháp hoặc dữ liệu không hợp lệ."),
    (401, "Unauthorized", "Chưa đăng nhập hoặc token sai."),
    (403, "Forbidden", "Đã biết là ai nhưng không có quyền."),
    (404, "Not Found", "Không có tài nguyên."),
    (405, "Method Not Allowed", "Đường dẫn đúng nhưng method không được hỗ trợ."),
    (406, "Not Acceptable", "Không trả được định dạng client yêu cầu."),
    (408, "Request Timeout", "Client gửi quá chậm."),
    (409, "Conflict", "Trùng hoặc đụng phiên bản, ví dụ tạo cái đã có."),
    (410, "Gone", "Đã xóa hẳn."),
    (412, "Precondition Failed", "Điều kiện If-Match không đúng."),
    (413, "Content Too Large", "Body quá lớn."),
    (415, "Unsupported Media Type", "Content-Type không được nhận."),
    (422, "Unprocessable Content", "Đúng cú pháp nhưng sai nghiệp vụ."),
    (423, "Locked", "Tài nguyên đang bị khóa."),
    (425, "Too Early", "Không xử lý request có thể bị phát lại."),
    (428, "Precondition Required", "Phải gửi If-Match."),
    (429, "Too Many Requests", "Gửi quá nhiều; xem Retry-After."),
    (431, "Request Header Fields Too Large", "Header quá lớn, hay gặp khi cookie phình."),
    (451, "Unavailable For Legal Reasons", "Bị chặn vì lý do pháp lý."),
    (499, "Client Closed Request", "Mã riêng của nginx: client ngắt trước khi có trả lời."),
    (500, "Internal Server Error", "Lỗi trong máy chủ; xem log."),
    (501, "Not Implemented", "Máy chủ không hỗ trợ chức năng này."),
    (502, "Bad Gateway", "Proxy nhận trả lời hỏng từ service phía sau."),
    (503, "Service Unavailable", "Đang quá tải hoặc bảo trì."),
    (504, "Gateway Timeout", "Proxy chờ service phía sau quá lâu."),
    (511, "Network Authentication Required", "Cần đăng nhập mạng trước (wifi công cộng)."),
];

fn http_status(_: &Path, a: &Args) -> Result<String, String> {
    let want = a.get("code").trim().to_lowercase();
    let found: Vec<String> = STATUS
        .iter()
        .filter(|(code, name, _)| code.to_string().starts_with(&want) || name.to_lowercase().contains(&want))
        .map(|(code, name, note)| format!("{code} {name}: {note}"))
        .collect();
    Ok(lines_or(found, "không có mã này trong bảng"))
}

fn controllers(root: &Path, a: &Args) -> Result<String, String> {
    let mut found = Vec::new();
    for e in listing(root, a.get("under"))?.into_iter().filter(|e| matches!(e.ext(), "java" | "kt")) {
        let Some(text) = e.text() else { continue };
        for (i, line) in text.lines().enumerate() {
            let t = line.trim();
            if ["@RestController", "@Controller", "@Service", "@Repository", "@Component", "@Configuration", "@Entity", "@Scheduled", "@KafkaListener", "@RabbitListener", "@EventListener", "@Transactional", "@FeignClient"].iter().any(|m| t.strip_prefix(m).is_some_and(|r| !r.starts_with(|c: char| c.is_alphanumeric()))) {
                found.push(format!("{}:{}: {}", e.rel, i + 1, short(t)));
            }
        }
        if found.len() >= 400 {
            break;
        }
    }
    Ok(lines_or(found, "không thấy annotation Spring nào"))
}

pub const TOOLS: &[Tool] = &[
    Tool { name: "api_routes", title: "Route trong mã", help: "Quét mã tìm khai báo endpoint: Spring, JAX-RS, NestJS, Express, FastAPI, Flask, Go, ASP.NET. Cho biết method, đường dẫn và file:dòng.", about: "HTTP routes declared in the source (Spring, JAX-RS, NestJS, Express, FastAPI, Flask, Go, ASP.NET), with file and line.", fields: &[opt("under", "Thư mục", "src", Line)], run: routes },
    Tool { name: "api_spring_beans", title: "Thành phần Spring", help: "Danh sách controller, service, repository, listener, job theo lịch và chỗ dùng @Transactional trong mã Java hoặc Kotlin.", about: "Spring stereotypes, listeners, scheduled jobs and @Transactional places in Java and Kotlin sources.", fields: &[opt("under", "Thư mục", "src/main/java", Line)], run: controllers },
    Tool { name: "openapi_list", title: "Đọc file OpenAPI", help: "Liệt kê thao tác, tham số bắt buộc và mã trả về của một file OpenAPI (YAML hoặc JSON).", about: "Operations, required parameters and response codes of an OpenAPI file.", fields: &[need("path", "File OpenAPI", "docs/openapi.yaml", Line)], run: openapi_list },
    Tool { name: "openapi_diff", title: "So hai bản OpenAPI", help: "Tìm thay đổi có thể làm hỏng client cũ: bỏ endpoint, thêm tham số bắt buộc, bỏ mã 2xx. Nên chạy trước khi đổi API.", about: "Breaking and new changes between two OpenAPI files.", fields: &[need("old", "File bản cũ", "docs/openapi-v1.yaml", Line), need("new", "File bản mới", "docs/openapi.yaml", Line)], run: openapi_diff },
    Tool { name: "http_status", title: "Tra mã trạng thái HTTP", help: "Gõ số (429) hoặc một phần tên (timeout). Gõ 4 để xem mọi mã 4xx.", about: "Meaning of an HTTP status code.", fields: &[need("code", "Mã hoặc tên", "429", Line)], run: http_status },
];
