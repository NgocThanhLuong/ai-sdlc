//! JSON, YAML and CSV.
use super::{need, opt, Args, Kind::*, Tool};
use crate::json::Json;
use std::path::Path;

fn json(args: &Args, name: &str) -> Result<Json, String> {
    Json::parse(args.get(name)).map_err(|e| format!("'{name}' is not valid JSON: {e}"))
}

fn format(_: &Path, a: &Args) -> Result<String, String> {
    let value = json(a, "json")?;
    Ok(if a.flag("compact") { value.to_string() } else { value.pretty() } + "\n")
}

fn query(_: &Path, a: &Args) -> Result<String, String> {
    let value = json(a, "json")?;
    let found = crate::utiltools::json_get(&value, a.get("path")).ok_or_else(|| format!("nothing at {}", a.get("path")))?;
    Ok(found.pretty() + "\n")
}

fn compare(_: &Path, a: &Args) -> Result<String, String> {
    Ok(super::lines_or(crate::utiltools::json_diff(&json(a, "a")?, &json(a, "b")?), "hai JSON giống nhau"))
}

fn yaml_to_json(_: &Path, a: &Args) -> Result<String, String> {
    Ok(crate::yaml::parse(a.get("yaml"))?.pretty() + "\n")
}

/// Rows of a CSV text: quotes, doubled quotes and newlines inside quotes.
pub(crate) fn csv(text: &str, comma: char) -> Result<Vec<Vec<String>>, String> {
    let (mut rows, mut row, mut cell, mut quoted) = (Vec::new(), Vec::new(), String::new(), false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    cell.push('"');
                    chars.next();
                }
                '"' => quoted = false,
                c => cell.push(c),
            }
        } else if c == '"' && cell.is_empty() {
            quoted = true;
        } else if c == comma {
            row.push(std::mem::take(&mut cell));
        } else if c == '\n' {
            row.push(std::mem::take(&mut cell));
            rows.push(std::mem::take(&mut row));
        } else if c != '\r' {
            cell.push(c);
        }
    }
    if quoted {
        return Err("a quoted value is not closed".into());
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    Ok(rows)
}

fn comma(a: &Args) -> char {
    match a.get("separator") {
        "chấm phẩy (;)" => ';',
        "tab" => '\t',
        _ => ',',
    }
}

fn csv_to_json(_: &Path, a: &Args) -> Result<String, String> {
    let rows = csv(a.get("csv"), comma(a))?;
    let Some((head, body)) = rows.split_first() else { return Err("the CSV is empty".into()) };
    let items = body.iter().map(|r| Json::Obj(head.iter().enumerate().map(|(i, h)| (h.clone(), r.get(i).map_or(Json::Null, |v| v.as_str().into()))).collect())).collect();
    Ok(Json::Arr(items).pretty() + "\n")
}

fn quote(value: &str, comma: char) -> String {
    // a cell that a spreadsheet would run as a formula gets a leading apostrophe
    let value = if value.starts_with(['=', '@']) { format!("'{value}") } else { value.to_string() };
    if value.contains([comma, '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value
    }
}

fn json_to_csv(_: &Path, a: &Args) -> Result<String, String> {
    let value = json(a, "json")?;
    let items = value.as_array().ok_or("give a JSON array of objects")?;
    let mut head: Vec<String> = Vec::new();
    for item in items {
        let Json::Obj(members) = item else { return Err("every item must be an object".into()) };
        for (k, _) in members {
            if !head.contains(k) {
                head.push(k.clone());
            }
        }
    }
    let comma = comma(a);
    let join = |cells: Vec<String>| cells.join(&comma.to_string()) + "\n";
    let mut out = join(head.iter().map(|h| quote(h, comma)).collect());
    for item in items {
        out.push_str(&join(head
            .iter()
            .map(|h| match item.get(h) {
                None | Some(Json::Null) => String::new(),
                Some(Json::Str(s)) => quote(s, comma),
                Some(other) => quote(&other.to_string(), comma),
            })
            .collect()));
    }
    Ok(out)
}

/// A JSON Schema that the given value satisfies: a start for a contract.
fn infer(value: &Json) -> Json {
    match value {
        Json::Null => Json::obj([("type", "null".into())]),
        Json::Bool(_) => Json::obj([("type", "boolean".into())]),
        Json::Str(_) => Json::obj([("type", "string".into())]),
        Json::Arr(items) => Json::obj([("type", "array".into()), ("items", items.first().map_or(Json::Obj(vec![]), infer))]),
        Json::Obj(members) => Json::obj([
            ("type", "object".into()),
            ("properties", Json::Obj(members.iter().map(|(k, v)| (k.clone(), infer(v))).collect())),
            ("required", Json::Arr(members.iter().map(|(k, _)| k.as_str().into()).collect())),
        ]),
        other => Json::obj([("type", if other.as_i64().is_some() { "integer" } else { "number" }.into())]),
    }
}

fn schema_of(_: &Path, a: &Args) -> Result<String, String> {
    Ok(infer(&json(a, "json")?).pretty() + "\n")
}

const SEPARATORS: super::Kind = Choice(&["dấu phẩy (,)", "chấm phẩy (;)", "tab"]);

pub const TOOLS: &[Tool] = &[
    Tool { name: "json_format", title: "Định dạng JSON", help: "Dán JSON để xuống dòng cho dễ đọc, hoặc gộp một dòng. Sai cú pháp thì báo chỗ sai.", about: "Pretty print or compact a JSON text.", fields: &[need("json", "JSON", "{\"a\":1,\"b\":[true,null]}", Area), opt("compact", "Gộp thành một dòng", "", Flag)], run: format },
    Tool { name: "json_query", title: "Lấy một giá trị trong JSON", help: "Đường dẫn dạng $.a.b[0]: $ là gốc, .tên vào một khóa, [số] lấy phần tử (đếm từ 0).", about: "The value at a path like $.a.b[0] of a JSON text.", fields: &[need("path", "Đường dẫn", "$.b[0]", Line), need("json", "JSON", "{\"a\":1,\"b\":[true,null]}", Area)], run: query },
    Tool { name: "json_compare", title: "So hai JSON", help: "Chỉ ra khóa thêm, bớt, đổi giá trị. Thứ tự khóa không tính là khác.", about: "Differences between two JSON texts.", fields: &[need("a", "JSON thứ nhất", "{\"a\":1}", Area), need("b", "JSON thứ hai", "{\"a\":2,\"c\":3}", Area)], run: compare },
    Tool { name: "json_schema_from", title: "Tạo schema từ JSON mẫu", help: "Dán một response mẫu để có JSON Schema khởi đầu, rồi dùng ở công cụ kiểm hợp đồng.", about: "A starting JSON Schema inferred from a sample JSON value.", fields: &[need("json", "JSON mẫu", "{\"id\":1,\"name\":\"An\"}", Area)], run: schema_of },
    Tool { name: "yaml_to_json", title: "YAML sang JSON", help: "Đổi YAML sang JSON để kiểm file cấu hình đọc ra đúng ý chưa. Chưa hỗ trợ anchor (&, *) và nhiều document.", about: "Convert YAML (no anchors, one document) to JSON.", fields: &[need("yaml", "YAML", "name: demo\nports:\n  - 80\n  - 443", Area)], run: yaml_to_json },
    Tool { name: "csv_to_json", title: "CSV sang JSON", help: "Dòng đầu là tên cột. Mỗi dòng sau thành một object.", about: "Convert CSV with a header line to a JSON array of objects.", fields: &[need("csv", "CSV", "id,name\n1,An\n2,Binh", Area), opt("separator", "Ngăn cách bằng", "", SEPARATORS)], run: csv_to_json },
    Tool { name: "json_to_csv", title: "JSON sang CSV", help: "Nhận một mảng object, cột là mọi khóa gặp được. Ô bắt đầu bằng = hoặc @ được thêm dấu ' để bảng tính không chạy công thức.", about: "Convert a JSON array of objects to CSV.", fields: &[need("json", "Mảng JSON", "[{\"id\":1,\"name\":\"An\"}]", Area), opt("separator", "Ngăn cách bằng", "", SEPARATORS)], run: json_to_csv },
];
