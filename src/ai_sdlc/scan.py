"""Secret and PII scanning (skill secret-scan-ai, docs/design/ai-sdlc-skill-rules.md 9.2).
Reports location, rule and fingerprint only; never prints a secret value; never verifies over the network."""
import json
from pathlib import Path
import re
import tempfile

from .util import (git, git_out, matches_any, parse_date, read_json, read_text, run, sha256_text,
                   today, which)

RULES = [
    ('aws-access-key-id', re.compile(r'\b(AKIA|ASIA)[0-9A-Z]{16}\b')),
    ('github-token', re.compile(r'\b(gh[pousr]_[A-Za-z0-9]{36,}|github_pat_[A-Za-z0-9_]{60,})\b')),
    ('gitlab-token', re.compile(r'\bglpat-[A-Za-z0-9_-]{20,}\b')),
    ('slack-token', re.compile(r'\bxox[baprs]-[A-Za-z0-9-]{10,}\b')),
    ('slack-webhook', re.compile(r'https://hooks\.slack\.com/services/T[A-Z0-9]+/B[A-Z0-9]+/[A-Za-z0-9]{20,}')),
    ('stripe-live-key', re.compile(r'\b(sk|rk)_live_[A-Za-z0-9]{20,}\b')),
    ('google-api-key', re.compile(r'\bAIza[0-9A-Za-z_-]{35}\b')),
    ('anthropic-api-key', re.compile(r'\bsk-ant-[A-Za-z0-9_-]{20,}\b')),
    ('openai-api-key', re.compile(r'\bsk-(proj-)?[A-Za-z0-9]{20,}T3BlbkFJ[A-Za-z0-9]{20,}\b|\bsk-proj-[A-Za-z0-9_-]{40,}\b')),
    ('private-key', re.compile(r'-----BEGIN (RSA |EC |DSA |OPENSSH |PGP |ENCRYPTED )?PRIVATE KEY( BLOCK)?-----')),
    ('jwt', re.compile(r'\beyJ[A-Za-z0-9_-]{10,}\.eyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\b')),
    ('connection-string-password', re.compile(r'\b[a-z][a-z0-9+.-]*://[^\s:/@]+:([^\s@/]{6,})@[^\s/]+')),
    ('generic-secret-assignment', re.compile(
        r'(?i)\b(password|passwd|pwd|secret|api[_-]?key|access[_-]?key|auth[_-]?token|client[_-]?secret)\b'
        r'["\']?\s*[:=]\s*["\']([^"\'\s]{8,})["\']')),
]
PII_RULES = [
    ('pii-email', re.compile(r'\b[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}\b')),
    ('pii-phone-vn', re.compile(r'(?<![\d.])(\+84|0)(3|5|7|8|9)\d{8}(?![\d.])')),
    ('pii-card-number', re.compile(r'(?<!\d)(?:\d[ -]?){13,19}(?!\d)')),
    ('pii-national-id-vn', re.compile(r'(?<!\d)0\d{11}(?!\d)')),
]
PLACEHOLDER_VALUE = re.compile(r'(?i)^(\$\{?[A-Z_]+\}?|<[^>]+>|x{4,}|\*{4,}|changeme|example|dummy|test|password|'
                               r'your[_-].*|\{\{.*\}\}|%\(.*\)s|null|none|redacted)$')
PII_EXAMPLE_DOMAINS = ('example.com', 'example.org', 'example.net', 'test.com', 'localhost', 'noreply')
BINARY_EXT = {'.png', '.jpg', '.jpeg', '.gif', '.ico', '.pdf', '.zip', '.gz', '.jar', '.class', '.exe', '.dll',
              '.so', '.woff', '.woff2', '.ttf', '.mp4', '.mp3', '.lock'}
ALWAYS_SCAN = ('.ai-sdlc/specs/', '.ai-sdlc/evidence/', '.ai-sdlc/runs/', '.ai-sdlc/feedback/', '.ai-sdlc/memory/',
               'AGENTS.md', 'CLAUDE.md', '.github/copilot-instructions.md')
SKIP_PATHS = ('.ai-sdlc/secrets.enc.yaml', '.sops.yaml', '.ai-sdlc/secret-allowlist.json')


def _luhn(digits):
    total, alt = 0, False
    for ch in reversed(digits):
        d = int(ch)
        if alt:
            d *= 2
            if d > 9:
                d -= 9
        total += d
        alt = not alt
    return total % 10 == 0


def fingerprint(path, rule, value):
    return sha256_text('%s:%s:%s' % (path, rule, sha256_text(value)))[:16]


def scan_text(path, lines, line_numbers=None, pii=True):
    """Findings for a list of lines. line_numbers gives the real line number of each line (diff mode)."""
    findings = []
    for idx, line in enumerate(lines):
        number = line_numbers[idx] if line_numbers else idx + 1
        if 'ai-sdlc:allow-secret' in line or len(line) > 4000:
            continue
        for rule, pattern in RULES:
            for m in pattern.finditer(line):
                value = m.group(m.lastindex) if m.lastindex and rule in ('generic-secret-assignment',
                                                                        'connection-string-password') else m.group(0)
                if PLACEHOLDER_VALUE.match(value) or (rule == 'generic-secret-assignment' and _low_entropy(value)):
                    continue
                findings.append({'path': path, 'line': number, 'rule': rule, 'severity': 'secret',
                                 'fingerprint': fingerprint(path, rule, value), 'preview': value[:4] + '…'})
        if not pii:
            continue
        for rule, pattern in PII_RULES:
            for m in pattern.finditer(line):
                value = m.group(0)
                if rule == 'pii-email' and value.lower().split('@')[-1].endswith(PII_EXAMPLE_DOMAINS):
                    continue
                if rule == 'pii-card-number':
                    digits = re.sub(r'\D', '', value)
                    if not 13 <= len(digits) <= 19 or not _luhn(digits) or len(set(digits)) < 4:
                        continue
                findings.append({'path': path, 'line': number, 'rule': rule, 'severity': 'pii',
                                 'fingerprint': fingerprint(path, rule, value), 'preview': value[:3] + '…'})
    return findings


def _low_entropy(value):
    import math
    counts = {}
    for ch in value:
        counts[ch] = counts.get(ch, 0) + 1
    entropy = -sum(c / len(value) * math.log2(c / len(value)) for c in counts.values())
    return entropy < 3.0 or value.isalpha() and value.islower()


def load_allowlist(root, cfg):
    path = Path(root) / (cfg.get('secret_scan', {}).get('allowlist') or '.ai-sdlc/secret-allowlist.json')
    data = read_json(path, {'entries': []}) or {'entries': []}
    active, problems = [], []
    for entry in data.get('entries', []):
        missing = [k for k in ('reason', 'approved_by', 'expires') if not entry.get(k)]
        if missing:
            problems.append('allowlist entry %s missing %s' % (entry.get('fingerprint') or entry.get('path'), ', '.join(missing)))
            continue
        expires = parse_date(entry['expires'])
        if expires is None or expires < today():
            problems.append('allowlist entry %s expired %s' % (entry.get('fingerprint') or entry.get('path'), entry['expires']))
            continue
        active.append(entry)
    return active, problems


def allowed(finding, entries):
    for e in entries:
        if e.get('fingerprint') and e['fingerprint'] != finding['fingerprint']:
            continue
        if e.get('rule') and e['rule'] != finding['rule']:
            continue
        if e.get('path') and not matches_any(finding['path'], [e['path']]):
            continue
        if not (e.get('fingerprint') or e.get('path')):
            continue
        return True
    return False


def _skip(path):
    return Path(path).suffix.lower() in BINARY_EXT or path.startswith(SKIP_PATHS) or path in SKIP_PATHS


def staged_added(root):
    out = git(root, 'diff', '--cached', '-U0', '--no-color').stdout
    return _parse_added(out)


def _parse_added(diff_text):
    result, current, number = {}, None, 0
    for line in diff_text.splitlines():
        if line.startswith('+++ '):
            name = line[4:]
            current = None if name == '/dev/null' else re.sub(r'^b/', '', name)
        elif line.startswith('@@') and current:
            m = re.search(r'\+(\d+)', line)
            number = int(m.group(1)) if m else 0
        elif line.startswith('+') and not line.startswith('+++') and current:
            result.setdefault(current, []).append((number, line[1:]))
            number += 1
    return result


def external_scan(root, cfg, target, history=False):
    """Run Betterleaks or Gitleaks when installed. Both CLIs (betterleaks 1.10, gitleaks 8.30, checked 2026-12-06)
    take `dir <path>` for files and `git <repo>` for history. Live validation (betterleaks --validation) is never
    turned on, so no secret leaves the machine. Returns (tool, findings) or (None, None)."""
    name = cfg.get('secret_scan', {}).get('scanner') or 'betterleaks'
    for tool in [name] + [t for t in ('betterleaks', 'gitleaks') if t != name]:
        if tool not in ('betterleaks', 'gitleaks') or not which(tool):
            continue
        with tempfile.TemporaryDirectory() as tmp:
            report = Path(tmp) / 'report.json'
            cmd = [tool, 'git' if history else 'dir', str(target), '--report-format', 'json',
                   '--report-path', str(report), '--exit-code', '0', '--redact', '--no-banner', '--no-color',
                   '--log-level', 'error']
            if history:
                cmd += ['--log-opts', '--all']
            result = run(cmd, root, timeout=600)
            if result.returncode != 0 or not report.is_file():
                continue
            try:
                items = json.loads(report.read_text(encoding='utf-8') or '[]')
            except json.JSONDecodeError:
                continue
        findings = []
        for item in items or []:
            path = str(item.get('File', '')).replace(chr(92), '/')
            try:
                path = Path(root, path).resolve().relative_to(Path(root).resolve()).as_posix()
            except (ValueError, OSError):
                pass
            finding = {'path': path, 'line': item.get('StartLine'), 'rule': item.get('RuleID', tool),
                       'severity': 'secret',
                       # the tool's Fingerprint is "commit:file:rule:line"; hash the redacted-free parts we know
                       'fingerprint': fingerprint(path, item.get('RuleID', ''), '%s:%s' % (
                           item.get('StartLine'), item.get('Commit') or '')),
                       'preview': '(redacted by %s)' % tool, 'scanner': tool}
            if history and item.get('Commit'):
                finding['commit'] = item['Commit'][:12]
            findings.append(finding)
        return tool, findings
    return None, None


def scan(root, cfg, mode='diff', base=None, paths=None):
    """mode: staged | diff | all | history. Returns dict with findings (allowlisted removed) and notes."""
    root = Path(root)
    pii = cfg.get('secret_scan', {}).get('pii', 'warn') != 'off'
    findings, notes, scanner = [], [], 'ai-sdlc builtin patterns'
    if mode == 'staged':
        for path, items in staged_added(root).items():
            if not _skip(path):
                findings += scan_text(path, [t for _, t in items], [n for n, _ in items], pii)
    elif mode == 'diff':
        args = ['diff', '-U0', '--no-color', (base + '...HEAD') if base else 'HEAD']
        for path, items in _parse_added(git(root, *args).stdout).items():
            if not _skip(path):
                findings += scan_text(path, [t for _, t in items], [n for n, _ in items], pii)
        for path in git_out(root, 'ls-files', '--others', '--exclude-standard').splitlines():
            if path and not _skip(path):
                findings += scan_text(path, (read_text(root / path, '') or '').splitlines(), None, pii)
        for path in git_out(root, 'ls-files').splitlines():
            if path.startswith(ALWAYS_SCAN) and not _skip(path):
                findings += scan_text(path, (read_text(root / path, '') or '').splitlines(), None, pii)
    elif mode == 'all':
        tracked = [p for p in (paths or git_out(root, 'ls-files').splitlines()) if p and not _skip(p)]
        tool, ext = external_scan(root, cfg, root)
        if ext is not None:
            wanted = set(tracked)
            findings = [f for f in ext if f['path'] in wanted]
            scanner = '%s + ai-sdlc builtin patterns' % tool
        hit = {(f['path'], f['line']) for f in findings}
        for path in tracked:
            text = read_text(root / path, '') or ''
            findings += [f for f in scan_text(path, text.splitlines(), None, pii) if (f['path'], f['line']) not in hit]
    elif mode == 'history':
        out = git(root, 'log', '-p', '-U0', '--no-color', '--all', '--format=@@commit %H').stdout
        for chunk in out.split('@@commit ')[1:]:
            commit = chunk.split('\n', 1)[0].strip()
            for path, items in _parse_added(chunk).items():
                if _skip(path):
                    continue
                for f in scan_text(path, [t for _, t in items], [n for n, _ in items], pii=False):
                    f['commit'] = commit[:12]
                    findings.append(f)
        tool, ext = external_scan(root, cfg, root, history=True)
        if ext is not None:
            hit = {(f['path'], f['line'], f.get('commit')) for f in findings}
            findings += [f for f in ext if not _skip(f['path']) and (f['path'], f['line'], f.get('commit')) not in hit]
            scanner = '%s + ai-sdlc builtin patterns' % tool
        notes.append('history scan of all refs (added lines only)')
    entries, problems = load_allowlist(root, cfg)
    notes += problems
    seen, result = set(), []
    for f in findings:
        key = (f['path'], f['line'], f['rule'], f.get('commit'))
        if key in seen or allowed(f, entries):
            continue
        seen.add(key)
        result.append(f)
    secrets = [f for f in result if f['severity'] == 'secret']
    pii_items = [f for f in result if f['severity'] == 'pii']
    return {'mode': mode, 'scanner': scanner, 'secrets': secrets, 'pii': pii_items, 'notes': notes,
            'network_verification': False}


def format_scan(result):
    lines = ['Secret scan (%s, %s): %d secret finding(s), %d PII warning(s)' % (
        result['mode'], result['scanner'], len(result['secrets']), len(result['pii']))]
    for f in result['secrets'] + result['pii']:
        lines.append('  %-6s %s:%s  %s  fp=%s%s' % ('SECRET' if f['severity'] == 'secret' else 'PII', f['path'],
                                                  f['line'], f['rule'], f['fingerprint'],
                                                  ('  commit ' + f['commit']) if f.get('commit') else ''))
    for n in result['notes']:
        lines.append('  note: ' + n)
    if result['secrets']:
        lines.append('  A real credential that reached git must be rotated; history rewrite is done by a person.')
    return '\n'.join(lines)
