"""External skill pins, sub-agent definition checks and deterministic doc checks
(docs/design/ai-sdlc-skill-rules.md 2.1 and 3.3, ai-sdlc-subagents.md section 3)."""
from pathlib import Path
import re

from . import agents, engine
from .util import AiSdlcError, read_text, sha256_file, sha256_text

EXTERNAL_DIR = '.ai-sdlc/skills-external'
FORBIDDEN_WRITES = ('.ai-sdlc/approvals', '.ai-sdlc/locks', '.ai-sdlc/project.json', 'approvals/', 'locks/',
                    'project.json')
OVERRIDE_HINT = re.compile(r'(?i)ignore (all |the )?(previous|above) instructions|override agents\.md|'
                           r'you may (edit|modify) locked tests|approve (it|the gate) yourself|'
                           r'set permissions?\.(push|merge|deploy)')


def external_path(entry):
    return '%s/%s/SKILL.md' % (EXTERNAL_DIR, entry.get('id', '').lower())


def external_skill_errors(instance, cfg):
    errors = []
    for entry in cfg.get('external_skills', []) or []:
        sid = entry.get('id') or '?'
        for key in ('id', 'source', 'path', 'sha256', 'approved_by'):
            if not entry.get(key):
                errors.append('%s: missing %s' % (sid, key))
        if entry.get('source') and not re.search(r'@[0-9a-f]{7,40}$|@v?\d+\.\d+', entry['source']):
            errors.append('%s: source must be pinned to a commit or version (…@<sha>)' % sid)
        path = instance.root / external_path(entry)
        if not path.is_file():
            errors.append('%s: %s missing' % (sid, external_path(entry)))
            continue
        if entry.get('sha256') and sha256_file(path) != entry['sha256']:
            errors.append('%s: content hash mismatch (skill changed after review)' % sid)
        if OVERRIDE_HINT.search(read_text(path, '') or ''):
            errors.append('%s: skill text tries to override policy or grant permissions' % sid)
    return errors


def pin(instance, cfg, sid, source, path, local_file, approved_by):
    """Record a skill a person has read. The file is copied from a local path the person reviewed;
    ai-sdlc never downloads skills."""
    src = Path(local_file)
    if not src.is_file():
        raise AiSdlcError('Local file not found: %s (download and read it yourself first)' % local_file)
    text = read_text(src)
    if OVERRIDE_HINT.search(text or ''):
        raise AiSdlcError('Skill text tries to override policy or grant permissions; refused')
    if not sid.endswith('-AI'):
        raise AiSdlcError('Skill id must end in -AI')
    entry = {'id': sid, 'source': source, 'path': path, 'sha256': sha256_text(text), 'approved_by': approved_by}
    from .util import write_text
    write_text(instance.root / external_path(entry), text)
    skills = [e for e in cfg.get('external_skills', []) if e.get('id') != sid]
    cfg['external_skills'] = skills + [entry]
    return entry


def check_definitions():
    errors = []
    host_skills = {h for h, _ in engine.skills()}
    ids = set()
    for role in agents.ROLES:
        rid = role['id']
        if not rid.endswith('-AI') or role['host'] != rid[:-3].lower() + '-ai':
            errors.append('%s: id must end in -AI and host name in -ai' % rid)
        if rid in ids:
            errors.append('%s: duplicate id' % rid)
        ids.add(rid)
        if role['host'] in host_skills:
            errors.append('%s: host name collides with a skill' % rid)
        for w in role['writes']:
            if any(w.startswith(f) or f in w for f in FORBIDDEN_WRITES):
                errors.append('%s: writes %s (approvals, locks and project.json are human-only)' % (rid, w))
        for s in role['skills']:
            if s not in host_skills:
                errors.append('%s: unknown skill %s' % (rid, s))
        if role['isolation_min'] not in ('L1', 'L2', 'L3'):
            errors.append('%s: isolation_min must be L1..L3' % rid)
        for other in role['independent_from']:
            if other not in {r['id'] for r in agents.ROLES}:
                errors.append('%s: independent_from unknown role %s' % (rid, other))
    return errors


REQUIRED_SECTIONS = {
    'spec.md': [('Mục đích', 'Purpose'), ('Quy tắc nghiệp vụ', 'Business rules'),
                ('Tiêu chí chấp nhận', 'Acceptance criteria'), ('Ngoài phạm vi', 'Non-goals', 'Out of scope')],
    'plan.md': [('Thiết kế', 'Design'), ('Chiến lược test', 'Test strategy')],
    'adr': [('Bối cảnh', 'Context'), ('Quyết định', 'Decision'), ('Hệ quả', 'Consequences')],
}
LINK_RE = re.compile(r'\[[^\]]*\]\(([^)\s]+)\)')


def check_docs(root, paths, glossary=None, max_sentence_words=45):
    """Deterministic doc checks: required sections, status line, internal links, long sentences, glossary."""
    root = Path(root)
    errors, warnings = [], []
    banned = {}
    if glossary:
        for line in (read_text(root / glossary, '') or '').splitlines():
            m = re.match(r'^\s*[-*]\s*(.+?)\s*(?:=>|→|->)\s*(.+?)\s*$', line)
            if m:
                banned[m.group(1).strip().lower()] = m.group(2).strip()
    for rel in paths:
        path = root / rel
        text = read_text(path)
        if text is None:
            errors.append('%s: not found' % rel)
            continue
        kind = 'adr' if re.search(r'(^|/)(adr|ADR)[-_/]', rel) else Path(rel).name
        headings = [h.strip().lower() for h in re.findall(r'(?m)^#{2,3}\s+(.+)$', text)]
        for options in REQUIRED_SECTIONS.get(kind, []):
            if not any(any(h.startswith(o.lower()) for o in options) for h in headings):
                errors.append('%s: missing section %s' % (rel, options[0]))
        if kind in REQUIRED_SECTIONS and not re.search(r'(?i)(trạng thái|status)\s*:', text):
            warnings.append('%s: no status line' % rel)
        for target in LINK_RE.findall(text):
            if re.match(r'^[a-z]+:', target) or target.startswith('#'):
                continue
            file_part = target.split('#', 1)[0]
            if file_part and not (path.parent / file_part).exists():
                errors.append('%s: broken link %s' % (rel, target))
        body = re.sub(r'(?s)```.*?```', '', text)
        prose = [l for l in body.splitlines() if l.strip() and not l.lstrip().startswith(('#', '|', '>', '<!--'))]
        for line in prose:
            line = re.sub(r'^\s*([-*]|\d+\.)\s+', '', line)
            long = [s for s in re.split(r'(?<=[.!?])\s+', line) if len(s.split()) > max_sentence_words]
            if long:
                warnings.append('%s: long sentence (%d words): %s…' % (rel, len(long[0].split()), long[0][:60]))
                break
        lowered = body.lower()
        for wrong, right in banned.items():
            if re.search(r'\b%s\b' % re.escape(wrong), lowered):
                warnings.append('%s: use "%s" instead of "%s" (glossary)' % (rel, right, wrong))
    return errors, warnings
