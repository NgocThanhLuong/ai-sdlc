"""`ai-sdlc coverage` (skill coverage-check-ai): read Cobertura, JaCoCo, LCOV and Go cover profiles,
compute changed-line coverage and the total drop versus the baseline. No report means NotRun, never Pass."""
from pathlib import Path
import re
import xml.etree.ElementTree as ET

from .util import diff_added_lines, diff_added_text, now_iso, read_json, read_text, write_json

PRAGMAS = re.compile(r'pragma:\s*no\s*cover|istanbul\s+ignore|c8\s+ignore|coverage:\s*ignore|'
                     r'@[A-Za-z.]*Generated\b|nocover|LCOV_EXCL|tarpaulin_include|ExcludeFromCodeCoverage')
CONFIG_FILES = ('.coveragerc', 'setup.cfg', 'pyproject.toml', '.nycrc', '.nycrc.json', '.c8rc', '.c8rc.json',
                'jest.config.js', 'jest.config.ts', 'vitest.config.ts', 'pom.xml', 'build.gradle', 'build.gradle.kts',
                'codecov.yml', 'coverlet.runsettings')


def detect_format(path, text):
    name = Path(path).name.lower()
    if name.endswith('.info') or text.startswith(('TN:', 'SF:')):
        return 'lcov'
    if text.startswith('mode:'):
        return 'go'
    if '<report' in text[:2000] and 'jacoco' in (text[:2000].lower() + name):
        return 'jacoco'
    if '<coverage' in text[:2000]:
        return 'cobertura'
    if '<report' in text[:2000]:
        return 'jacoco'
    return None


def parse(path, fmt=None):
    """Return {file: {line: hits}} with paths as written in the report."""
    text = read_text(path)
    if text is None:
        return None, None
    fmt = fmt or detect_format(path, text)
    lines = {}
    if fmt == 'lcov':
        current = None
        for line in text.splitlines():
            if line.startswith('SF:'):
                current = line[3:].strip().replace('\\', '/')
                lines.setdefault(current, {})
            elif line.startswith('DA:') and current:
                parts = line[3:].split(',')
                lines[current][int(parts[0])] = max(lines[current].get(int(parts[0]), 0), int(float(parts[1])))
    elif fmt == 'go':
        for line in text.splitlines()[1:]:
            m = re.match(r'^(.+):(\d+)\.\d+,(\d+)\.\d+ \d+ (\d+)$', line.strip())
            if not m:
                continue
            name, start, end, count = m.group(1), int(m.group(2)), int(m.group(3)), int(m.group(4))
            file_lines = lines.setdefault(name, {})
            for n in range(start, end + 1):
                file_lines[n] = max(file_lines.get(n, 0), count)
    elif fmt == 'cobertura':
        root = ET.fromstring(text)
        sources = [s.text.strip().replace('\\', '/') for s in root.iter('source') if s.text and s.text.strip()]
        for cls in root.iter('class'):
            name = cls.get('filename', '').replace('\\', '/')
            file_lines = lines.setdefault(name, {})
            for ln in cls.iter('line'):
                n, hits = int(ln.get('number', 0)), int(float(ln.get('hits', 0)))
                file_lines[n] = max(file_lines.get(n, 0), hits)
        if sources:
            lines = {('%s|%s' % ('||'.join(sources), k)): v for k, v in lines.items()}
    elif fmt == 'jacoco':
        root = ET.fromstring(re.sub(r'<!DOCTYPE[^>]*>', '', text))
        for pkg in root.iter('package'):
            pname = pkg.get('name', '')
            for sf in pkg.iter('sourcefile'):
                name = (pname + '/' if pname else '') + sf.get('name', '')
                file_lines = lines.setdefault(name, {})
                for ln in sf.iter('line'):
                    n = int(ln.get('nr', 0))
                    covered = int(ln.get('ci', 0))
                    missed = int(ln.get('mi', 0))
                    if covered or missed:
                        file_lines[n] = covered
    else:
        return None, fmt
    return lines, fmt


def _resolve(report_paths, repo_files):
    """Map report file names to repo-relative paths by longest suffix match."""
    mapping = {}
    by_name = {}
    for f in repo_files:
        by_name.setdefault(Path(f).name, []).append(f)
    for raw in report_paths:
        candidates = raw.split('|')[-1:] if '|' not in raw else [raw.split('|')[-1]]
        name = candidates[0].lstrip('./')
        best, best_len = None, -1
        for f in by_name.get(Path(name).name, []):
            a, b = f.split('/'), name.split('/')
            k = 0
            while k < min(len(a), len(b)) and a[-1 - k] == b[-1 - k]:
                k += 1
            if k > best_len:
                best, best_len = f, k
        if best:
            mapping[raw] = best
    return mapping


def totals(lines):
    coverable = sum(len(v) for v in lines.values())
    covered = sum(1 for v in lines.values() for h in v.values() if h > 0)
    return covered, coverable


def evaluate(root, cfg, report=None, fmt=None, base=None, repo_files=None):
    root = Path(root)
    cov_cfg = cfg.get('coverage', {})
    report = report or cov_cfg.get('report')
    fmt = fmt or cov_cfg.get('format')
    result = {'status': 'NotRun', 'report': report, 'format': fmt, 'generated_at': now_iso(), 'files': [],
              'findings': []}
    if not report or not (root / report).is_file():
        result['detail'] = 'no coverage report (%s); run the coverage command first' % (report or 'coverage.report not set')
        return result
    lines, fmt = parse(root / report, fmt)
    if lines is None:
        result['detail'] = 'unrecognised coverage format'
        return result
    result['format'] = fmt
    from .util import tracked_files
    repo_files = repo_files if repo_files is not None else tracked_files(root)
    mapping = _resolve(lines.keys(), repo_files)
    by_repo = {}
    for raw, data in lines.items():
        target = mapping.get(raw)
        if target:
            merged = by_repo.setdefault(target, {})
            for n, h in data.items():
                merged[n] = max(merged.get(n, 0), h)
    covered, coverable = totals(by_repo or lines)
    total_pct = round(100.0 * covered / coverable, 2) if coverable else None
    added = diff_added_lines(root, base)
    d_cov = d_all = 0
    for path, numbers in sorted(added.items()):
        data = by_repo.get(path)
        if not data:
            continue
        relevant = sorted(n for n in numbers if n in data)
        missed = [n for n in relevant if data[n] <= 0]
        d_all += len(relevant)
        d_cov += len(relevant) - len(missed)
        if relevant:
            result['files'].append({'path': path, 'changed_coverable': len(relevant), 'missed_lines': missed[:200]})
    diff_pct = round(100.0 * d_cov / d_all, 2) if d_all else None
    for path, texts in diff_added_text(root, base).items():
        for t in texts:
            if PRAGMAS.search(t):
                result['findings'].append({'path': path, 'kind': 'coverage-exclusion-added', 'text': t.strip()[:160]})
        if Path(path).name in CONFIG_FILES and any(re.search(r'(?i)exclude|omit|ignore|skip', t) for t in texts):
            result['findings'].append({'path': path, 'kind': 'coverage-config-exclusion-changed',
                                       'text': 'exclude/omit settings changed; needs human review (policy)'})
    baseline = cov_cfg.get('baseline')
    if baseline is None:
        baseline = (read_json(root / '.ai-sdlc' / 'reports' / 'coverage-baseline.json', {}) or {}).get('total')
    drop = round(baseline - total_pct, 2) if (baseline is not None and total_pct is not None) else None
    diff_min = cov_cfg.get('diff_min', 80)
    max_drop = cov_cfg.get('max_drop', 0.5)
    problems = []
    if diff_pct is not None and diff_pct < diff_min:
        problems.append('changed-line coverage %.2f%% < %s%%' % (diff_pct, diff_min))
    if drop is not None and drop > max_drop:
        problems.append('total coverage dropped %.2f points (max %s)' % (drop, max_drop))
    result.update({'total': total_pct, 'covered': covered, 'coverable': coverable, 'diff': diff_pct,
                   'diff_covered': d_cov, 'diff_coverable': d_all, 'baseline': baseline, 'drop': drop,
                   'diff_min': diff_min, 'max_drop': max_drop, 'problems': problems,
                   'unmapped_files': len(lines) - len(mapping)})
    result['status'] = 'Fail' if problems else 'Pass'
    if result['findings'] and result['status'] == 'Pass':
        result['status'] = 'NeedsReview'
    result['detail'] = '; '.join(problems) or ('changed lines: %s%%, total: %s%%' % (diff_pct, total_pct))
    return result


def save_baseline(root, result):
    write_json(Path(root) / '.ai-sdlc' / 'reports' / 'coverage-baseline.json',
               {'total': result.get('total'), 'generated_at': result.get('generated_at'), 'report': result.get('report')})


def format_result(r):
    lines = ['Coverage: %s — %s' % (r['status'], r.get('detail', ''))]
    if r.get('total') is not None:
        lines.append('  total %.2f%% (%d/%d), baseline %s, drop %s' % (r['total'], r['covered'], r['coverable'],
                                                                     r.get('baseline'), r.get('drop')))
    if r.get('diff') is not None:
        lines.append('  changed lines %.2f%% (%d/%d), minimum %s%%' % (r['diff'], r['diff_covered'], r['diff_coverable'],
                                                                     r['diff_min']))
    for f in r.get('files', []):
        if f['missed_lines']:
            lines.append('  uncovered %s: %s' % (f['path'], ', '.join(map(str, f['missed_lines'][:30]))))
    for f in r.get('findings', []):
        lines.append('  review %s: %s (%s)' % (f['kind'], f['path'], f['text']))
    return '\n'.join(lines)
