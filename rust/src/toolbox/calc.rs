//! Time, cron, versions, networks, numbers.
use super::{lines_or, need, opt, Args, Kind::*, Tool};
use crate::clock::format_utc;
use crate::util::now_secs;
use std::path::Path;

/// Seconds since 1970 from seconds, milliseconds, a date or `2026-12-24T09:30:00Z`.
fn instant(text: &str) -> Result<i64, String> {
    let t = text.trim();
    if t.is_empty() || t == "now" {
        return Ok(now_secs());
    }
    let secs = match t.parse::<i64>() {
        Ok(n) if n.unsigned_abs() > 100_000_000_000 => n / 1000,
        Ok(n) => n,
        Err(_) => crate::utiltools::kit("time", t).and_then(|s| s.trim().parse().map_err(|_| format!("'{t}' is not a time")))?,
    };
    // the years 1 to 9999 are inside this
    if secs.unsigned_abs() > 253_000_000_000 {
        return Err("the time is out of range".into());
    }
    Ok(secs)
}

fn convert(_: &Path, a: &Args) -> Result<String, String> {
    let secs = instant(a.get("time"))?;
    let weekday = ["Thứ Năm", "Thứ Sáu", "Thứ Bảy", "Chủ nhật", "Thứ Hai", "Thứ Ba", "Thứ Tư"][secs.div_euclid(86_400).rem_euclid(7) as usize];
    Ok(format!("epoch giây   {secs}\nepoch ms     {}\nUTC          {}\nViệt Nam     {} (UTC+7)\nthứ (UTC)    {weekday}\n", secs * 1000, format_utc(secs, 0), format_utc(secs + 7 * 3600, 0).trim_end_matches('Z')))
}

fn between(_: &Path, a: &Args) -> Result<String, String> {
    let diff = instant(a.get("to"))? - instant(a.get("from"))?;
    let s = diff.unsigned_abs();
    Ok(format!("{}{} ngày {} giờ {} phút {} giây\n= {s} giây = {:.2} giờ = {:.2} ngày\n", if diff < 0 { "âm: " } else { "" }, s / 86_400, s / 3600 % 24, s / 60 % 60, s % 60, s as f64 / 3600.0, s as f64 / 86_400.0))
}

/// The values one cron field allows.
fn cron_field(text: &str, min: u32, max: u32) -> Result<Vec<u32>, String> {
    let mut out = Vec::new();
    for part in text.split(',') {
        let (range, step) = part.split_once('/').map_or((part, "1"), |(r, s)| (r, s));
        let step: u32 = step.parse().ok().filter(|s| *s > 0).ok_or_else(|| format!("bad step in '{part}'"))?;
        let (from, to) = match range {
            "*" => (min, max),
            r => {
                let (a, b) = r.split_once('-').map_or((r, if part.contains('/') { "" } else { r }), |(a, b)| (a, b));
                let n = |v: &str| v.parse::<u32>().ok().filter(|v| (min..=max).contains(v)).ok_or_else(|| format!("'{v}' is not from {min} to {max}"));
                (n(a)?, if b.is_empty() { max } else { n(b)? })
            }
        };
        if from > to {
            return Err(format!("'{range}' runs backwards"));
        }
        out.extend((from..=to).step_by(step as usize));
    }
    out.sort_unstable();
    out.dedup();
    Ok(out)
}

/// The next runs after `after`, in UTC.
fn cron_times(expr: &str, after: i64, count: usize) -> Result<Vec<i64>, String> {
    let f: Vec<&str> = expr.split_whitespace().collect();
    if f.len() != 5 {
        return Err("give five fields: minute hour day month weekday".into());
    }
    let minutes = cron_field(f[0], 0, 59)?;
    let hours = cron_field(f[1], 0, 23)?;
    let days = cron_field(f[2], 1, 31)?;
    let months = cron_field(f[3], 1, 12)?;
    let weekdays: Vec<u32> = cron_field(f[4], 0, 7)?.into_iter().map(|d| d % 7).collect();
    let mut out = Vec::new();
    let first = after.div_euclid(86_400);
    for day in first..first + 366 * 5 {
        let date = crate::clock::date_of_days(day);
        let (month, mday): (u32, u32) = (date[5..7].parse().unwrap_or(0), date[8..10].parse().unwrap_or(0));
        // 1970-01-01 was a Thursday; in cron Sunday is 0
        let weekday = (day + 4).rem_euclid(7) as u32;
        // as cron does: when both are limited, either one is enough
        let day_ok = match (f[2] == "*", f[4] == "*") {
            (false, false) => days.contains(&mday) || weekdays.contains(&weekday),
            _ => days.contains(&mday) && weekdays.contains(&weekday),
        };
        if !months.contains(&month) || !day_ok {
            continue;
        }
        for &h in &hours {
            for &m in &minutes {
                let t = day * 86_400 + i64::from(h) * 3600 + i64::from(m) * 60;
                if t > after {
                    out.push(t);
                    if out.len() == count {
                        return Ok(out);
                    }
                }
            }
        }
    }
    Ok(out)
}

fn cron(_: &Path, a: &Args) -> Result<String, String> {
    let times = cron_times(a.get("expression"), now_secs(), a.number("count", 8, 1, 50)?)?;
    let lines = times.iter().map(|t| format!("  {} UTC   ({} giờ Việt Nam)", &format_utc(*t, 0)[..16].replace('T', " "), &format_utc(t + 7 * 3600, 0)[..16].replace('T', " "))).collect();
    Ok(format!("Các lần chạy tiếp theo:\n{}", lines_or(lines, "  không bao giờ chạy (ngày không tồn tại?)")))
}

/// `major.minor.patch[-pre]`
fn semver(text: &str) -> Result<([u64; 3], String), String> {
    let t = text.trim().trim_start_matches('v').split('+').next().unwrap_or("");
    let (core, pre) = t.split_once('-').map_or((t, ""), |(c, p)| (c, p));
    let n: Vec<u64> = core.split('.').map(|p| p.parse().ok()).collect::<Option<_>>().ok_or_else(|| format!("'{text}' is not a version like 1.2.3"))?;
    if n.len() != 3 {
        return Err(format!("'{text}' needs three numbers like 1.2.3"));
    }
    Ok(([n[0], n[1], n[2]], pre.to_string()))
}

fn pre_order(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering::*;
    match (a.is_empty(), b.is_empty()) {
        (true, true) => Equal,
        // a release is after its pre-releases
        (true, false) => Greater,
        (false, true) => Less,
        _ => {
            let key = |s: &str| s.split('.').map(|p| p.parse::<u64>().map_or((1, 0, p.to_string()), |n| (0, n, String::new()))).collect::<Vec<_>>();
            key(a).cmp(&key(b))
        }
    }
}

fn version(_: &Path, a: &Args) -> Result<String, String> {
    let (n, pre) = semver(a.get("version"))?;
    let mut out = format!("Bản kế tiếp: patch {}.{}.{}, minor {}.{}.0, major {}.0.0\n", n[0], n[1], n[2].saturating_add(u64::from(pre.is_empty())), n[0], n[1].saturating_add(1), n[0].saturating_add(1));
    if !a.get("other").is_empty() {
        let (m, other) = semver(a.get("other"))?;
        let order = match n.cmp(&m).then_with(|| pre_order(&pre, &other)) {
            std::cmp::Ordering::Less => "cũ hơn",
            std::cmp::Ordering::Equal => "bằng",
            std::cmp::Ordering::Greater => "mới hơn",
        };
        out.push_str(&format!("{} {order} {}\n", a.get("version"), a.get("other")));
    }
    Ok(out)
}

fn cidr(_: &Path, a: &Args) -> Result<String, String> {
    let (ip, bits) = a.get("cidr").trim().split_once('/').ok_or("give an IPv4 range like 10.0.1.0/24")?;
    let ip: std::net::Ipv4Addr = ip.parse().map_err(|_| "not an IPv4 address")?;
    let bits: u32 = bits.parse().ok().filter(|b| *b <= 32).ok_or("the prefix must be from 0 to 32")?;
    let mask = if bits == 0 { 0 } else { u32::MAX << (32 - bits) };
    let net = u32::from(ip) & mask;
    let last = net | !mask;
    let show = |v: u32| std::net::Ipv4Addr::from(v).to_string();
    let hosts = match bits {
        32 => 1,
        31 => 2,
        _ => (1u64 << (32 - bits)) - 2,
    };
    let mut out = format!("mạng        {}/{bits}\nmặt nạ      {}\ntừ          {}\nđến         {}\nsố máy dùng {hosts}\nriêng tư    {}\n", show(net), show(mask), show(net), show(last), if ip.is_private() || ip.is_loopback() { "có" } else { "không" });
    let other = a.get("contains").trim();
    if !other.is_empty() {
        let o: std::net::Ipv4Addr = other.parse().map_err(|_| "'contains' is not an IPv4 address")?;
        out.push_str(&format!("{other} {} trong dải này\n", if u32::from(o) & mask == net { "NẰM" } else { "KHÔNG nằm" }));
    }
    Ok(out)
}

fn number(_: &Path, a: &Args) -> Result<String, String> {
    let t = a.get("number").trim().replace('_', "").to_lowercase();
    let (digits, radix) = match t.get(..2) {
        Some("0x") => (&t[2..], 16),
        Some("0b") => (&t[2..], 2),
        Some("0o") => (&t[2..], 8),
        _ => (t.as_str(), 10),
    };
    let n = u128::from_str_radix(digits, radix).map_err(|_| "give a whole number, like 255, 0xff, 0b1010 or 0o755")?;
    let bytes = [("kiB", 1024u128), ("MiB", 1024 * 1024), ("GiB", 1024 * 1024 * 1024)].iter().filter(|(_, d)| n >= *d).map(|(u, d)| format!("{:.2} {u}", n as f64 / *d as f64)).collect::<Vec<_>>();
    Ok(format!("thập phân   {n}\nthập lục    0x{n:x}\nbát phân    0o{n:o}\nnhị phân    0b{n:b}\n{}", if bytes.is_empty() { String::new() } else { format!("nếu là byte {}\n", bytes.join(" = ")) }))
}

fn file_mode(_: &Path, a: &Args) -> Result<String, String> {
    let t = a.get("mode").trim();
    let mode = u32::from_str_radix(t, 8).ok().filter(|m| *m <= 0o7777 && t.len() >= 3).ok_or("give an octal mode like 644 or 0755")?;
    let part = |shift: u32| {
        let v = (mode >> shift) & 7;
        format!("{}{}{}", if v & 4 != 0 { 'r' } else { '-' }, if v & 2 != 0 { 'w' } else { '-' }, if v & 1 != 0 { 'x' } else { '-' })
    };
    let mut out = format!("{t} = {}{}{}\nchủ file: {}   nhóm: {}   người khác: {}\n", part(6), part(3), part(0), part(6), part(3), part(0));
    if mode & 0o002 != 0 {
        out.push_str("CẢNH BÁO: ai trên máy cũng ghi được\n");
    }
    if mode & 0o6000 != 0 {
        out.push_str("CẢNH BÁO: có setuid/setgid\n");
    }
    Ok(out)
}

fn port_check(_: &Path, a: &Args) -> Result<String, String> {
    let port: u16 = a.get("port").trim().parse().ok().filter(|p| *p > 0).ok_or("the port is from 1 to 65535")?;
    let open = std::net::TcpStream::connect_timeout(&std::net::SocketAddr::from(([127, 0, 0, 1], port)), std::time::Duration::from_millis(500)).is_ok();
    Ok(format!("cổng {port} trên máy này: {}\n", if open { "CÓ chương trình đang nghe" } else { "trống" }))
}

pub const TOOLS: &[Tool] = &[
    Tool { name: "time_convert", title: "Đổi thời gian", help: "Đổi qua lại giữa số epoch (giây hoặc mili giây) và ngày giờ. Để trống là giờ hiện tại.", about: "Convert epoch seconds or milliseconds and ISO dates (UTC).", fields: &[opt("time", "Thời điểm", "1798112096", Line)], run: convert },
    Tool { name: "time_between", title: "Khoảng cách hai thời điểm", help: "Tính còn bao lâu hoặc đã mất bao lâu giữa hai mốc. Mốc nhận cùng định dạng như công cụ đổi thời gian.", about: "The time between two instants.", fields: &[need("from", "Từ", "2026-12-01", Line), need("to", "Đến", "2026-12-24T12:00:00Z", Line)], run: between },
    Tool { name: "cron_next", title: "Đọc lịch cron", help: "Năm ô: phút giờ ngày tháng thứ. Ví dụ */15 * * * * là 15 phút một lần; 0 2 * * 1-5 là 2 giờ sáng ngày thường. Giờ tính theo UTC.", about: "The next run times of a five-field cron expression (UTC).", fields: &[need("expression", "Biểu thức cron", "0 2 * * 1-5", Line), opt("count", "Số lần (1-50)", "8", Number)], run: cron },
    Tool { name: "version_bump", title: "So và tăng phiên bản", help: "Theo semver: patch là sửa lỗi, minor là thêm tính năng, major là thay đổi làm hỏng cái cũ.", about: "Next semantic versions, and the order of two versions.", fields: &[need("version", "Phiên bản", "0.7.0", Line), opt("other", "So với", "0.8.0-rc.1", Line)], run: version },
    Tool { name: "net_cidr", title: "Tính dải mạng", help: "Từ dạng 10.0.1.0/24 ra địa chỉ đầu, cuối, số máy. Điền thêm một IP để biết có nằm trong dải không.", about: "First, last and size of an IPv4 range, and whether an address is in it.", fields: &[need("cidr", "Dải mạng", "10.0.1.0/24", Line), opt("contains", "IP cần kiểm", "10.0.1.77", Line)], run: cidr },
    Tool { name: "net_port_check", title: "Cổng nào đang bận", help: "Kiểm một cổng trên chính máy này đã có chương trình nghe chưa, trước khi bật service.", about: "Whether something listens on a port of this machine.", fields: &[need("port", "Cổng", "7788", Number)], run: port_check },
    Tool { name: "num_base", title: "Đổi cơ số", help: "Nhận số thường, 0x (thập lục), 0b (nhị phân), 0o (bát phân); trả cả bốn dạng và cỡ byte.", about: "A whole number in decimal, hex, octal and binary.", fields: &[need("number", "Số", "0xff", Line)], run: number },
    Tool { name: "file_mode", title: "Đọc quyền file", help: "Giải thích số quyền kiểu chmod, ví dụ 755 là chủ file đọc ghi chạy, người khác đọc và chạy.", about: "Explain a Unix octal file mode.", fields: &[need("mode", "Quyền (bát phân)", "755", Line)], run: file_mode },
];
