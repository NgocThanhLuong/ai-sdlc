"""Module-level repo map (docs/design/ai-sdlc-codebase-cowork.md section 3.2)."""
from collections import Counter
from itertools import combinations
import json
from pathlib import Path
import re

from .detect import MANIFESTS, SOURCE_EXT, _files
from .survey import TEST_HINT
from .util import estimate_tokens, git_out, read_json, read_text, sha256_text, write_json, write_text

ENTRY_RE = re.compile(r'@SpringBootApplication|if __name__ == .__main__.|func main\(\)|fn main\(\)|'
                      r'FastAPI\(|createServer\(|express\(\)|static void Main\(|@RestController|@Controller|'
                      r'APIRouter\(|router\.(get|post|put|delete)\(|app\.(get|post|put|delete)\(')


def input_files(root, files=None):
    files = files if files is not None else _files(root)
    names = [f for f in files if Path(f).name in MANIFESTS or Path(f).suffix == '.csproj'
             or Path(f).name in ('settings.gradle', 'settings.gradle.kts', 'CODEOWNERS')]
    return sorted(names)


def inputs_hash(root, files=None):
    parts = []
    for rel in input_files(root, files):
        parts.append(rel + '\n' + (read_text(Path(root) / rel, '') or ''))
    return sha256_text('\n'.join(parts))


def modules(root, files):
    """Build modules as directories that contain a build manifest, with declared names."""
    result = {}
    for f in files:
        p = Path(f)
        if p.name in MANIFESTS or p.suffix == '.csproj':
            d = p.parent.as_posix()
            d = '' if d == '.' else d
            name = d or '(root)'
            text = read_text(Path(root) / f, '') or ''
            if p.name == 'package.json':
                try:
                    name = json.loads(text).get('name') or name
                except json.JSONDecodeError:
                    pass
            elif p.name == 'pom.xml':
                m = re.search(r'<artifactId>([^<]+)</artifactId>', re.sub(r'(?s)<parent>.*?</parent>', '', text))
                name = m.group(1) if m else name
            elif p.name == 'go.mod':
                m = re.search(r'(?m)^module\s+(\S+)', text)
                name = m.group(1) if m else name
            elif p.name == 'Cargo.toml':
                m = re.search(r'(?m)^name\s*=\s*"([^"]+)"', text)
                name = m.group(1) if m else name
            result.setdefault(d, {'name': name, 'manifests': [], 'deps': set()})
            result[d]['manifests'].append(p.name)
    names = {m['name']: d for d, m in result.items()}
    for d, m in result.items():
        base = (d + '/') if d else ''
        text = ''.join(read_text(Path(root) / (base + n), '') or '' for n in m['manifests'])
        for other_name, other_dir in names.items():
            if other_dir == d or other_name == '(root)':
                continue
            if re.search(r'[<"\s]%s[<"\s:@/]' % re.escape(other_name), text):
                m['deps'].add(other_name)
    return result


def owners_for(root, rel_dir):
    text = ''
    for p in ('.github/CODEOWNERS', 'CODEOWNERS', 'docs/CODEOWNERS'):
        text = read_text(Path(root) / p, '') or ''
        if text:
            break
    owners = []
    for line in text.splitlines():
        line = line.split('#', 1)[0].strip()
        if not line:
            continue
        parts = line.split()
        pattern = parts[0].strip('/')
        if pattern in ('*', '') or rel_dir.startswith(pattern) or pattern.startswith(rel_dir or '\0'):
            owners = parts[1:]
    return owners


def hotspots(root, days, limit=10):
    log = git_out(root, 'log', '--since=%d.days' % days, '--name-only', '--pretty=format:@@')
    churn, pairs = Counter(), Counter()
    for commit in log.split('@@'):
        names = sorted({n.strip() for n in commit.splitlines() if n.strip() and Path(n.strip()).suffix in SOURCE_EXT})
        churn.update(names)
        if 1 < len(names) <= 20:
            pairs.update(combinations(names, 2))
    return churn.most_common(limit), [p for p, n in pairs.most_common(limit) if n > 1]


def build(root, cfg, out_dir=None):
    root = Path(root)
    files = _files(root)
    mods = modules(root, files)
    source = [f for f in files if Path(f).suffix in SOURCE_EXT]
    days = cfg.get('scale', {}).get('hotspot_days', 90)
    churn, pairs = hotspots(root, days)
    debt = (read_json(root / '.ai-sdlc' / 'debt.json', {}) or {}).get('items', [])
    budget = cfg.get('scale', {}).get('map_budget_tokens', 1500)
    components = cfg.get('components') or [{'path': '', 'profiles': cfg.get('profiles', [])}]
    data = {'inputs_hash': inputs_hash(root, files), 'components': []}
    rendered = {}
    for comp in components:
        cpath = comp['path'].strip('/')
        prefix = (cpath + '/') if cpath else ''
        cfiles = [f for f in source if f.startswith(prefix)]
        cmods = {d: m for d, m in mods.items() if d.startswith(cpath)} if cpath else mods
        entries = [f for f in cfiles if not TEST_HINT.search(f) and ENTRY_RE.search(read_text(root / f, '') or '')][:15]
        tests = sorted({str(Path(f).parent.as_posix()) for f in cfiles if TEST_HINT.search(f)})[:10]
        comp_data = {
            'path': cpath or '.', 'profiles': comp.get('profiles', []),
            'modules': [{'dir': d or '.', 'name': m['name'], 'depends_on': sorted(m['deps'])} for d, m in sorted(cmods.items())],
            'entry_points': entries, 'test_dirs': tests, 'owners': owners_for(root, cpath),
            'hotspots': [{'file': f, 'changes': n} for f, n in churn if f.startswith(prefix)],
            'co_change': [list(p) for p in pairs if p[0].startswith(prefix)],
            'debt': [{'id': d.get('id'), 'title': d.get('title'), 'status': d.get('status')} for d in debt][:10],
            'source_files': len(cfiles),
        }
        data['components'].append(comp_data)
        lines = ['# Repo map: %s' % (cpath or 'project'), '',
                 '> Sinh bởi `ai-sdlc map` (tất định). Đi theo thứ tự: map → code graph (nếu có) → mở đúng file.', '',
                 '- Profile: %s' % (', '.join(comp_data['profiles']) or 'không rõ'),
                 '- File mã nguồn: %d' % comp_data['source_files'],
                 '- Người sở hữu: %s' % (' '.join(comp_data['owners']) or 'chưa khai'), '',
                 '## Module', '', '| Thư mục | Tên | Phụ thuộc |', '|---|---|---|']
        lines += ['| `%s` | %s | %s |' % (m['dir'], m['name'], ', '.join(m['depends_on']) or '—') for m in comp_data['modules']]
        sections = [('Điểm vào', ['- `%s`' % f for f in entries]),
                    ('Thư mục test', ['- `%s`' % t for t in tests]),
                    ('Điểm nóng (%d ngày)' % days, ['- `%s`: %d lần' % (h['file'], h['changes']) for h in comp_data['hotspots']]),
                    ('Hay đổi cùng nhau', ['- `%s` + `%s`' % tuple(p) for p in comp_data['co_change']]),
                    ('Nợ kỹ thuật đã biết', ['- %s: %s (%s)' % (d['id'], d['title'], d['status']) for d in comp_data['debt']])]
        for title, items in sections:
            lines += ['', '## ' + title, ''] + (items or ['- (không có)'])
        text = '\n'.join(lines) + '\n'
        while estimate_tokens(text) > budget and len(lines) > 20:
            lines = lines[:-1]
            text = '\n'.join(lines + ['', '_(rút gọn để nằm trong ngân sách token)_']) + '\n'
        rendered[(cpath or 'project').replace('/', '__') + '.md'] = text
    out = Path(out_dir or root / '.ai-sdlc' / 'map')
    if out.exists():
        for old in out.glob('*.md'):
            if old.name not in rendered:
                old.unlink()
    for name, text in rendered.items():
        write_text(out / name, text)
    write_json(out / 'map.json', data)
    return data


def status(root, cfg):
    """'missing', 'stale' or 'fresh'."""
    data = read_json(Path(root) / '.ai-sdlc' / 'map' / 'map.json', None)
    if not data:
        return 'missing'
    return 'fresh' if data.get('inputs_hash') == inputs_hash(root) else 'stale'


def ensure_fresh(root, cfg):
    """Local maps regenerate automatically; committed maps must be regenerated explicitly (check fails)."""
    state = status(root, cfg)
    if state != 'fresh' and not cfg.get('scale', {}).get('commit_map'):
        build(root, cfg)
        return 'rebuilt'
    return state
