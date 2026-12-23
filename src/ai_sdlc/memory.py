"""Project memory (docs/design/ai-sdlc-codebase-cowork.md section 4): agents propose, people approve via PR."""
from datetime import timedelta
from pathlib import Path
import re

from . import templates
from .scan import scan_text
from .util import (AiSdlcError, estimate_tokens, head_commit, parse_date, read_text, replace_block, today,
                   write_text)

TYPES = ('fact', 'convention', 'gotcha', 'command', 'pointer')
STATUSES = ('proposed', 'active', 'stale', 'retired')
INDEX_BUDGET = 1500
FIELDS = ('id', 'type', 'scope', 'summary', 'refs', 'source', 'created_by', 'approved_by', 'verified_at',
          'review_by', 'status')


def folder(instance):
    return instance.path('memory')


def parse(text):
    if not text or not text.startswith('---\n'):
        return None, text or ''
    end = text.find('\n---', 4)
    if end == -1:
        return None, text
    meta = {}
    for line in text[4:end].splitlines():
        m = re.match(r'^([a-z_]+):\s*(.*?)\s*(#.*)?$', line)
        if not m:
            continue
        key, value = m.group(1), m.group(2)
        if value.startswith('[') and value.endswith(']'):
            value = [v.strip().strip('"\'') for v in value[1:-1].split(',') if v.strip()]
        elif value in ('null', '~', ''):
            value = None
        else:
            value = value.strip('"\'')
        meta[key] = value
    return meta, text[end + 4:].lstrip('\n')


def render_record(meta, body):
    lines = ['---']
    for key in FIELDS:
        value = meta.get(key)
        if isinstance(value, list):
            value = '[%s]' % ', '.join(value)
        lines.append('%s: %s' % (key, 'null' if value in (None, '') else value))
    lines.append('---')
    return '\n'.join(lines) + '\n\n' + (body.strip() + '\n' if body else '')


def slugify(text):
    import unicodedata
    plain = unicodedata.normalize('NFKD', text.replace('đ', 'd').replace('Đ', 'D'))
    plain = ''.join(ch for ch in plain if not unicodedata.combining(ch))
    return re.sub(r'[^a-z0-9]+', '-', plain.lower()).strip('-')[:40] or 'memory'


def records(instance):
    result = []
    d = folder(instance)
    if not d.is_dir():
        return result
    for path in sorted(d.glob('MEM-*.md')):
        meta, body = parse(read_text(path, ''))
        if meta:
            result.append((path, meta, body))
    return result


def next_id(instance):
    numbers = [int(re.sub(r'\D', '', m.get('id', '0')) or 0) for _, m, _ in records(instance)]
    return 'MEM-%04d' % ((max(numbers) + 1) if numbers else 1)


def propose(instance, cfg, summary, mtype, body='', scope='project', refs=(), source=None, created_by=None):
    if mtype not in TYPES:
        raise AiSdlcError('type must be one of ' + ', '.join(TYPES))
    if not summary or len(summary) > 200:
        raise AiSdlcError('summary is required (max 200 characters)')
    text = summary + '\n' + (body or '')
    hits = [f for f in scan_text('memory', text.splitlines(), pii=False) if f['severity'] == 'secret']
    if hits:
        raise AiSdlcError('Memory text looks like it contains a credential (%s); remove it' % hits[0]['rule'])
    missing = [r for r in refs if not (instance.root / r).exists()]
    if missing:
        raise AiSdlcError('refs not found: ' + ', '.join(missing))
    mid = next_id(instance)
    slug = slugify(summary)
    review_days = cfg.get('memory', {}).get('review_days', 90)
    meta = {'id': mid, 'type': mtype, 'scope': scope, 'summary': summary.replace('\n', ' '), 'refs': list(refs),
            'source': source, 'created_by': created_by, 'approved_by': None, 'verified_at': head_commit(instance.root)[:12] or None,
            'review_by': (today() + timedelta(days=review_days)).isoformat(), 'status': 'proposed'}
    path = folder(instance) / ('%s-%s.md' % (mid, slug))
    write_text(path, render_record(meta, body))
    return path, meta


def verify(instance, cfg, write=True):
    """Mark entries stale when refs disappear or review_by passed. Returns findings."""
    findings = []
    for path, meta, body in records(instance):
        problems = []
        for key in ('id', 'type', 'summary', 'status'):
            if not meta.get(key):
                problems.append('missing ' + key)
        if meta.get('type') not in TYPES:
            problems.append('unknown type %s' % meta.get('type'))
        if meta.get('status') not in STATUSES:
            problems.append('unknown status %s' % meta.get('status'))
        if meta.get('status') == 'active' and not meta.get('approved_by'):
            problems.append('active without approved_by')
        refs = meta.get('refs') or []
        refs = refs if isinstance(refs, list) else [refs]
        gone = [r for r in refs if not (instance.root / r).exists()]
        due = parse_date(meta.get('review_by'))
        stale_reason = None
        if gone:
            stale_reason = 'refs gone: ' + ', '.join(gone)
        elif due and today() > due:
            stale_reason = 'review_by %s passed' % due
        secrets = [f for f in scan_text(path.name, (meta.get('summary', '') + '\n' + body).splitlines(), pii=False)
                   if f['severity'] == 'secret']
        if secrets:
            problems.append('possible credential (%s)' % secrets[0]['rule'])
        if stale_reason and meta.get('status') == 'active':
            if write:
                meta['status'] = 'stale'
                write_text(path, render_record(meta, body))
            problems.append('stale: ' + stale_reason)
        if problems:
            findings.append((meta.get('id', path.name), problems))
    return findings


def build_index(instance):
    lines = []
    for path, meta, _ in records(instance):
        if meta.get('status') != 'active':
            continue
        lines.append('- [%s](%s) %s · %s · %s' % (meta['id'], path.name, meta.get('type'), meta.get('scope') or 'project',
                                                 meta.get('summary')))
    body = '\n'.join(lines) or '- (chưa có memory active)'
    while estimate_tokens(body) > INDEX_BUDGET and lines:
        lines.pop()
        body = '\n'.join(lines + ['- … (rút gọn theo ngân sách; xem thư mục memory/)'])
    index = folder(instance) / 'INDEX.md'
    current = read_text(index) or templates.MEMORY_INDEX
    write_text(index, replace_block(current, index, body))
    return len(lines)


def context_for(instance, scope=None, limit=10):
    """Active memories relevant to a scope (for resume)."""
    out = []
    for path, meta, body in records(instance):
        if meta.get('status') != 'active':
            continue
        if scope and meta.get('scope') not in (None, 'project', scope):
            continue
        out.append(meta)
    return out[:limit]


# --- memory import (user-run): personal tool memory -> proposals that a person approves in the PR ---

IMPORT_TYPES = {'feedback': 'convention', 'project': 'fact', 'reference': 'pointer', 'convention': 'convention',
                'fact': 'fact', 'gotcha': 'gotcha', 'command': 'command', 'pointer': 'pointer'}
PERSONAL_TYPES = ('user',)


def claude_memory_dir(root, home=None):
    """Claude Code keeps personal memory per project under ~/.claude/projects/<slug>/memory/."""
    home = Path(home or Path.home())
    slug = re.sub(r'[^A-Za-z0-9]', '-', str(Path(root).resolve()))
    return home / '.claude' / 'projects' / slug / 'memory'


def import_candidates(tool, path=None, root=None, home=None):
    """Entries found in a personal memory folder or file. Returns [(source_name, meta, body)].
    Claude memory files (frontmatter name/description/type) map to one entry each; other Markdown files map
    each top-level bullet to one entry."""
    if path:
        base = Path(path)
    elif tool == 'claude':
        base = claude_memory_dir(root, home)
    else:
        raise AiSdlcError('--path is required for %s (point it at the memory file or folder you want to import)'
                          % tool)
    if not base.exists():
        raise AiSdlcError('Memory not found: %s' % base)
    files = sorted(base.glob('*.md')) if base.is_dir() else [base]
    found = []
    for file in files:
        if file.name.upper() in ('MEMORY.MD', 'INDEX.MD'):
            continue
        text = read_text(file, '') or ''
        meta, body = parse(text)
        if meta and (meta.get('description') or meta.get('summary')):
            head = text[:text.find('\n---', 4)] if text.startswith('---') else ''
            nested = re.search(r'(?m)^\s+type:\s*([A-Za-z]+)', head)  # metadata:\n  type: feedback
            mtype = meta.get('type') or (nested.group(1) if nested else 'fact')
            found.append((file.name, {'summary': meta.get('description') or meta.get('summary'), 'type': mtype},
                          body))
            continue
        for line in (body or text).splitlines():
            m = re.match(r'^[-*]\s+(.+)$', line)
            if m and len(m.group(1).strip()) > 8:
                found.append((file.name, {'summary': m.group(1).strip(), 'type': 'fact'}, ''))
    return found


def _type_of(meta, text):
    return (meta.get('type') or 'fact').strip().lower()


def import_memory(instance, cfg, tool, candidates, dry_run=False):
    """Create `proposed` records. Skips personal entries, credentials, PII and duplicates; returns a report."""
    existing = {(m.get('summary') or '').strip().lower() for _, m, _ in records(instance)}
    report = {'proposed': [], 'skipped': []}
    for source, meta, body in candidates:
        summary = re.sub(r'\s+', ' ', meta.get('summary') or '').strip()[:200]
        raw_type = _type_of(meta, body)
        if raw_type in PERSONAL_TYPES:
            report['skipped'].append((source, 'personal (about the user, not the project)'))
            continue
        lines = (summary + '\n' + (body or '')).splitlines()
        hits = scan_text(source, lines, pii=True)
        secrets = [h for h in hits if h['severity'] == 'secret']
        if secrets:
            report['skipped'].append((source, 'looks like a credential (%s)' % secrets[0]['rule']))
            continue
        if hits:
            report['skipped'].append((source, 'contains personal data (%s)' % hits[0]['rule']))
            continue
        if not summary or summary.lower() in existing:
            report['skipped'].append((source, 'empty or already in project memory'))
            continue
        mtype = IMPORT_TYPES.get(raw_type, 'fact')
        if dry_run:
            report['proposed'].append((source, None, summary))
        else:
            path, new = propose(instance, cfg, summary, mtype, body or '', 'project', (),
                                'personal-memory:%s/%s' % (tool, source), 'import:%s' % tool)
            report['proposed'].append((source, new['id'], summary))
        existing.add(summary.lower())
    return report
