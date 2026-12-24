#!/usr/bin/env python3
"""Offline definitions, projections and evidence-format validation. No AI execution."""
import os
import sys
if __name__ == '__main__' and sys.path and os.path.realpath(sys.path[0] or '.') == os.path.dirname(os.path.realpath(__file__)):
    del sys.path[0]  # a project file such as scripts/json.py must not replace the standard library
import argparse
import datetime
import hashlib
import importlib.util
import json
from pathlib import Path
import re
import shlex
import shutil
import subprocess
import time

DEFAULT_ROOT = Path(__file__).resolve().parents[1]
SOURCE_NAMES = ('catalog', 'workflows', 'project', 'context', 'review-checks')
SEVERITIES = ('critical', 'high', 'medium', 'low')
# Documentation and generated views describe code; they must not trigger code categories.
PLAN_IGNORED = re.compile(r'(?i)(^generated/|^\.ai-sdlc/|^\.claude/(skills|agents)/|^\.agents/skills/|^\.codex/|^\.github/(agents|skills|references)/|^vendor/harness/|^scripts/sdlc(_install|_learn|_backup|_gate|_wire|_tips)?\.py$|\.(md|mdx|rst|adoc|svg|png|jpe?g|gif|webp|pdf|csv)$)')
PLAN_PATH_ONLY = re.compile(r'(?i)((^|/)\.env(\.(?!example$)[^/]*)?$|\.lock$|package-lock\.json$|go\.sum$)')
PLAN_MAX_BYTES = 1000000


def read_json(path):
    return json.loads(Path(path).read_text(encoding='utf-8'))


WINDOWS_RESERVED = re.compile(r'(?i)CON|PRN|AUX|NUL|COM[0-9]|LPT[0-9]')


def has_terminal(stream=None):
    """A person types the answers. stdin alone is not enough: on Windows the NUL device that
    subprocess.DEVNULL opens also says isatty(), so an agent or a CI job would be asked questions."""
    return (stream or sys.stdin).isatty() and sys.stdout.isatty()


def load_sources(root):
    return {name: read_json(Path(root) / '.ai-sdlc' / (name + '.json'))
            for name in SOURCE_NAMES}


def content_hash(value):
    raw = json.dumps(value, ensure_ascii=False, sort_keys=True, separators=(',', ':'))
    return hashlib.sha256(raw.encode('utf-8')).hexdigest()


def definition_errors(sources):
    errors = []
    catalog = sources['catalog']
    if catalog.get('schema_version') != '1.0':
        errors.append('Unsupported catalog schema_version')
    impacts = set(catalog.get('impact_types', []))
    common = catalog.get('common', [])
    profiles = catalog.get('profiles', [])
    all_ids = set()
    for c in common + [c for p in profiles for c in p.get('criteria', [])]:
        cid = c.get('id')
        if not isinstance(cid, str) or not cid or cid in all_ids:
            errors.append('Invalid/duplicate criterion id: ' + str(cid))
        all_ids.add(cid)
        if c.get('gate') not in {'G%02d' % i for i in range(1, 13)}:
            errors.append('Unknown gate for ' + str(cid))
        if c.get('when') not in impacts | {'always'}:
            errors.append('Unknown applicability for ' + str(cid))
        for key in ('title', 'requirement'):
            if not isinstance(c.get(key), str) or not c[key].strip():
                errors.append('Missing %s for %s' % (key, cid))
        if c.get('evidence_required') is not True:
            errors.append('Evidence obligation must be explicit for ' + str(cid))
    if {c.get('gate') for c in common} != {'G%02d' % i for i in range(1, 13)}:
        errors.append('Common catalog must cover all 12 gates')
    seen_profiles = set()
    for p in profiles:
        pid = p.get('id')
        if not isinstance(pid, str) or not re.fullmatch(r'[a-z0-9]+(?:-[a-z0-9]+)*', pid):
            errors.append('Unsafe/invalid profile id: ' + str(pid))
        if pid in seen_profiles:
            errors.append('Duplicate profile: ' + str(pid))
        seen_profiles.add(pid)
        if not p.get('criteria'):
            errors.append('Empty profile: ' + str(pid))
    workflows = sources['workflows'].get('workflows', [])
    workflow_ids = [w.get('id') for w in workflows]
    if len(workflow_ids) != len(set(workflow_ids)):
        errors.append('Duplicate workflow id')
    for workflow in workflows:
        wid = workflow.get('id', '')
        actor = workflow.get('actor')
        if actor not in ('ai', 'human'):
            errors.append('Invalid actor: ' + str(wid))
        if actor == 'ai' and not wid.endswith('-AI'):
            errors.append('AI workflow requires -AI suffix: ' + str(wid))
        if actor == 'human' and wid.endswith('-AI'):
            errors.append('Human workflow must not use -AI suffix: ' + str(wid))
        steps = workflow.get('steps', [])
        step_ids = [step.get('id') for step in steps]
        if not steps or len(step_ids) != len(set(step_ids)):
            errors.append('Empty/duplicate workflow steps: ' + str(wid))
        graph = {}
        for step in steps:
            deps = step.get('depends_on')
            if not isinstance(deps, list):
                errors.append('depends_on must be a list: ' + str(wid))
                deps = []
            if any(dep not in step_ids for dep in deps):
                errors.append('Missing dependency in ' + str(wid))
            if not step.get('output'):
                errors.append('Step output missing in ' + str(wid))
            if step.get('calls') and step['calls'] not in workflow_ids:
                errors.append('Unknown child workflow: ' + str(wid))
            graph[step.get('id')] = deps
        visiting, visited = set(), set()

        def visit(node):
            if node in visiting:
                return False
            if node in visited or node not in graph:
                return True
            visiting.add(node)
            if any(not visit(dep) for dep in graph[node]):
                return False
            visiting.remove(node)
            visited.add(node)
            return True

        if any(not visit(node) for node in graph):
            errors.append('Workflow cycle: ' + str(wid))
    context = sources['context']
    rules = context.get('rules', [])
    rule_ids = [rule.get('id') for rule in rules]
    if len(rule_ids) != len(set(rule_ids)):
        errors.append('Duplicate context rule IDs')
    for ac in context.get('acceptance', []):
        if ac.get('rule') not in rule_ids:
            errors.append('Unknown AC rule reference: ' + str(ac.get('id')))
    if context.get('status') == 'approved' and (
            not context.get('approval') or context.get('unknowns')):
        errors.append('Approved context needs approval and resolved unknowns')
    skill_ids = set()
    for skill in sources['workflows'].get('skills', []):
        sid = skill.get('id')
        host = skill.get('host_name', '')
        if not isinstance(sid, str) or not sid.endswith('-AI') or sid in skill_ids:
            errors.append('Invalid/duplicate AI skill ID')
        skill_ids.add(sid)
        if not re.fullmatch(r'[a-z0-9]+(?:-[a-z0-9]+)*-ai', host):
            errors.append('Skill host_name requires lowercase -ai suffix')
        if skill.get('relative_path') != '.ai-sdlc/skills/' + host + '/SKILL.md':
            errors.append('Skill path must match safe host name')
    errors += review_check_errors(sources)
    return errors


def review_check_errors(sources):
    errors = []
    data = sources['review-checks']
    catalog = sources['catalog']
    if data.get('schema_version') != '1.0':
        errors.append('Unsupported review-checks schema_version')
    if set(data.get('severities', {})) != set(SEVERITIES):
        errors.append('Review severities must be ' + '/'.join(SEVERITIES))
    profiles = {p.get('id') for p in catalog.get('profiles', [])}
    criteria = {c.get('id'): None for c in catalog.get('common', [])}
    for p in catalog.get('profiles', []):
        criteria.update({c.get('id'): p.get('id') for c in p.get('criteria', [])})
    files = data.get('profile_files', {})
    if set(files) != profiles:
        errors.append('profile_files must cover every profile')
    patterns = [('profile_files ' + str(k), v) for k, v in files.items()]
    categories = {}
    for cat in data.get('categories', []):
        cid = cat.get('id')
        if not isinstance(cid, str) or not re.fullmatch(r'[A-Z][A-Z0-9]{2}|UI', cid) or cid in categories:
            errors.append('Invalid/duplicate review category: ' + str(cid))
        if isinstance(cid, str) and WINDOWS_RESERVED.fullmatch(cid):
            errors.append('Review category %s names generated/review/%s.md, a reserved device name on Windows'
                          % (cid, cid))
        categories[cid] = cat
        for key in ('title', 'question'):
            if not isinstance(cat.get(key), str) or not cat[key].strip():
                errors.append('Missing %s for review category %s' % (key, cid))
        if cat.get('profile') is not None and cat['profile'] not in profiles:
            errors.append('Unknown profile for review category ' + str(cid))
        if set(cat.get('impacts', [])) - set(catalog.get('impact_types', [])):
            errors.append('Unknown impact for review category ' + str(cid))
        if not (cat.get('always') and not cat.get('profile')) and not (
                cat.get('paths') or cat.get('content')):
            errors.append('Review category needs a trigger: ' + str(cid))
        patterns += [(cid, p) for p in cat.get('paths', []) + cat.get('content', [])]
    for owner, pattern in patterns:
        try:
            re.compile(pattern)
        except (re.error, TypeError):
            errors.append('Invalid trigger pattern for ' + str(owner))
    covered = {impact for cat in categories.values() for impact in cat.get('impacts', [])}
    if set(catalog.get('impact_types', [])) - covered - {'integration'}:
        errors.append('Impact without review category')
    seen, used = set(), set()
    for check in data.get('checks', []):
        kid, cid = check.get('id'), check.get('category')
        if cid not in categories or not re.fullmatch(re.escape(str(cid)) + r'-\d{2,3}', str(kid)) or kid in seen:
            errors.append('Invalid/duplicate review check: ' + str(kid))
            continue
        seen.add(kid)
        used.add(cid)
        if check.get('severity') not in SEVERITIES:
            errors.append('Unknown severity for ' + kid)
        if check.get('criterion') not in criteria:
            errors.append('Unknown criterion for ' + kid)
        elif criteria[check['criterion']] not in (None, categories[cid].get('profile')):
            errors.append('Criterion belongs to another profile: ' + kid)
        for key in ('title', 'look_for', 'action'):
            if not isinstance(check.get(key), str) or not check[key].strip():
                errors.append('Missing %s for %s' % (key, kid))
    errors += ['Review category without checks: ' + str(cid) for cid in sorted(set(categories) - used, key=str)]
    return errors


def skill_file_errors(root, sources):
    errors = []
    for skill in sources['workflows'].get('skills', []):
        path = Path(root) / skill['relative_path']
        if not path.is_file():
            errors.append('Missing skill file: ' + skill['id'])
            continue
        body = path.read_text(encoding='utf-8')
        if not body.startswith('---\n') or '\nname: ' + skill['host_name'] + '\n' not in body:
            errors.append('Skill frontmatter mismatch: ' + skill['id'])
    return errors


def selected_criteria(sources, profile_ids):
    by_id = {p['id']: p for p in sources['catalog']['profiles']}
    if not profile_ids or len(set(profile_ids)) != len(profile_ids):
        raise ValueError('Choose one or more unique profiles')
    result = list(sources['catalog']['common'])
    for pid in profile_ids:
        if pid not in by_id:
            raise ValueError('Unknown profile: ' + pid)
        result.extend(by_id[pid]['criteria'])
    return result


def plain(text):
    """Drop terminal escapes and control/bidi characters from text we did not write."""
    text = re.sub(r'\x1b(\[[0-?]*[ -/]*[@-~]|\][^\x07\x1b]*(\x07|\x1b\\)|.)', '', str(text))
    return re.sub('[\x00-\x08\x0b-\x1f\x7f-\x9f\u202a-\u202e\u2066-\u2069]', '?', text)


def table_cell(text):
    return plain(text).replace('|', '\\|').replace('\n', '<br>')


def check_rows(checks):
    rows = ['| ID | Mức | Lỗi | Dấu hiệu | Xử lý | Gate |', '|---|---|---|---|---|---|']
    for c in checks:
        rows.append('| %s | %s | %s | %s | %s | %s |' % (
            c['id'], c['severity'], table_cell(c['title']), table_cell(c['look_for']),
            table_cell(c['action']), c['criterion']))
    return rows


def applies_when(cat):
    parts = []
    if cat['profile']:
        parts.append('stack ' + cat['profile'])
    if cat['always']:
        parts.append('mọi lần update' if not cat['profile'] else 'mọi diff có stack này')
    else:
        parts.append('khi diff chạm tới')
    if cat['impacts']:
        parts.append('impact: ' + ', '.join(cat['impacts']))
    return '; '.join(parts)


def review_files(sources, sha):
    data = sources['review-checks']
    files = {}
    index = ['# Danh mục lỗi khi review code', '',
             'Generated from canonical sources. Source hash: `' + sha + '`.',
             'Policy status: ' + data['status'] + '.', '',
             'Chọn category cho một lần update: `python3 scripts/sdlc.py review-plan`.', '',
             '## Mức độ', '']
    index += ['- **%s**: %s' % (s, data['severities'][s]) for s in SEVERITIES]
    index += ['', '## Category', '', '| ID | Category | Áp dụng | Số lỗi |', '|---|---|---|---|']
    for cat in data['categories']:
        checks = [c for c in data['checks'] if c['category'] == cat['id']]
        checks.sort(key=lambda c: SEVERITIES.index(c['severity']))
        index.append('| [%s](%s.md) | %s | %s | %d |' % (
            cat['id'], cat['id'], table_cell(cat['title']), applies_when(cat), len(checks)))
        body = ['# %s — %s' % (cat['id'], cat['title']), '',
                'Generated; sửa `.ai-sdlc/review-checks.json`. Áp dụng: ' + applies_when(cat) + '.', '',
                '**' + cat['question'] + '**', ''] + check_rows(checks) + ['']
        files['review/' + cat['id'] + '.md'] = '\n'.join(body)
    index += ['', 'Tổng: %d lỗi trong %d category.' % (len(data['checks']), len(data['categories'])), '']
    files['review/index.md'] = '\n'.join(index)
    return files


def projection_files(sources):
    errors = definition_errors(sources)
    if errors:
        raise ValueError('\n'.join(errors))
    sha = content_hash(sources)
    files = {}
    for profile in sources['catalog']['profiles']:
        pid = profile['id']
        criteria = selected_criteria(sources, [pid])
        ai = {'schema_version': '1.0', 'source_hash': sha,
              'source_revision': sources['catalog']['revision'], 'profile': pid,
              'policy_status': sources['catalog']['status'],
              'statuses': ['Pass', 'Fail', 'NotRun', 'N/A'],
              'instructions': ['Read spec/ADR at exact revision before review.',
                               'N/A requires reason and inapplicability.',
                               'Pass needs evidence references at expected commit.',
                               'Do not invent tool output or human approval.',
                               'This contract does not run tests or authorize merge.'],
              'criteria': criteria}
        files['ai/' + pid + '-AI.json'] = json.dumps(ai, ensure_ascii=False, indent=2) + '\n'
        lines = ['# PR Checklist — ' + profile['title'], '',
                 'Generated from canonical sources. Source hash: `' + sha + '`.',
                 'Policy status: proposed. Configure and approve project policy before live use.', '',
                 '## Change and evidence', '',
                 '- Type / ticket / incident:', '- Requirement/AC IDs + spec revision:',
                 '- Exact commit + context revision:', '- Before / expected / after:',
                 '- Root cause + reproduction, for bugfix:', '- Impact surfaces:',
                 '- Design/ADR refs + architecture reviewer when needed:',
                 '- Test/check commands, counts and evidence refs:',
                 '- Docs/debt updates:', '- Rollout/recovery + monitor owner:', '',
                 '## Common and stack criteria', '',
                 'Pass needs evidence; NotRun is blocking for applicable criteria.',
                 'For N/A write reason. Always criteria cannot be N/A.', '',
                 '| ID | Gate / criterion | Review obligation | When | Status | Evidence / reason |',
                 '|---|---|---|---|---|---|']
        for c in criteria:
            lines.append('| %s | %s | %s | %s | | |' % (
                c['id'], table_cell(c['gate'] + ' — ' + c['title']),
                table_cell(c['requirement']), c['when']))
        lines += ['', '## Code review', '',
                  '- Review plan (base..head) + category đã soi / N/A kèm lý do:',
                  '- Finding theo mức critical/high/medium/low, mỗi finding có mã lỗi và file:dòng:',
                  '- Danh mục lỗi: `generated/review/index.md`', '',
                  '## Reviewer confirmation', '',
                  '- Independent reviewer / review commit:',
                  '- Blocking findings resolved:', '- Exceptions link / approver / expiry:',
                  '- AI handoff status + run ID + residual risks:',
                  '- Merge approval follows platform policy; this form does not grant approval.', '']
        files['pr/' + pid + '.md'] = '\n'.join(lines)
    context = sources['context']
    ai_context = {'source_hash': sha, 'context': context,
                  'ready_for_implementation': context.get('status') == 'approved'
                  and not context.get('unknowns') and bool(context.get('approval'))}
    files['context/context-AI.json'] = json.dumps(ai_context, ensure_ascii=False, indent=2) + '\n'
    human = ['# ' + context['title'], '', 'Source hash: `' + sha + '`.',
             'Status: ' + context['status'] + '; revision: ' + context['revision'], '',
             '## Purpose', '', context['purpose'], '', '## Business rules', '']
    human += ['- ' + r['id'] + ': ' + r['text'] for r in context['rules']]
    human += ['', '## Acceptance', '']
    human += ['- ' + ac['id'] + ': ' + ac['expected'] for ac in context['acceptance']]
    human += ['', '## Unknowns — resolve before implementation', '']
    human += ['- ' + item for item in context['unknowns']]
    human += ['', 'Unknown or missing rules are never filled in automatically.', '']
    files['context/overview.md'] = '\n'.join(human)
    files.update(review_files(sources, sha))
    files['manifest.json'] = json.dumps({'source_hash': sha,
        'files': {path: hashlib.sha256(body.encode()).hexdigest()
                  for path, body in sorted(files.items())}}, indent=2) + '\n'
    return files


def generate(root):
    files = projection_files(load_sources(root))
    for rel, body in files.items():
        write_text(root, 'generated/' + rel, body)
    return len(files)


def check_projections(root):
    errors = []
    expected = projection_files(load_sources(root))
    generated = Path(root) / 'generated'
    for rel, body in expected.items():
        path = generated / rel
        if not path.is_file() or path.read_text(encoding='utf-8') != body:
            errors.append('Stale/missing/edited projection: ' + rel)
    if generated.exists():
        for path in generated.rglob('*'):
            if path.name == '.DS_Store':
                continue
            if path.is_file() and path.relative_to(generated).as_posix() not in expected:
                errors.append('Unexpected generated file: ' + str(path.relative_to(generated)))
    return errors


def git(repo, *args):
    result = subprocess.run(['git', '-C', str(repo), '-c', 'core.quotepath=false', '-c', 'core.fsmonitor=false'] + list(args),
                            stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if result.returncode:
        raise ValueError('git %s failed: %s' % (args[0], result.stderr.decode('utf-8', 'replace').strip()))
    return result.stdout.decode('utf-8', 'replace')


def resolve_commit(repo, ref):
    return git(repo, 'rev-parse', '--verify', '--end-of-options', ref + '^{commit}').strip()


def delivery_metrics(repo, since, ref='HEAD'):
    """CSV of delivery proxies per ISO week, from git history only. Not DORA numbers: git holds no incidents."""
    datetime.date.fromisoformat(since)  # ValueError before anything reaches git
    log = git(repo, 'log', '--since=' + since, '--format=%cs%x1f%P%x1f%s', '--no-color',
              resolve_commit(repo, ref), '--')
    columns = ('merges', 'hotfix_merges', 'reverts', 'fix_commits')
    weeks = {}
    for line in filter(None, log.split('\n')):
        date, parents, subject = line.split('\x1f', 2)
        year, week = datetime.date.fromisoformat(date).isocalendar()[:2]
        row = weeks.setdefault('%d-W%02d' % (year, week), dict.fromkeys(columns, 0))
        if len(parents.split()) > 1:
            row['merges'] += 1
            row['hotfix_merges'] += bool(re.search(r'(?i)hotfix[/_-]', subject))
        row['reverts'] += bool(re.match(r'(?i)revert\b', subject))
        row['fix_commits'] += bool(re.match(r'(?i)(fix|bugfix|hotfix)(\(|:|\b)', subject))
    lines = ['week,' + ','.join(columns) + ',revert_rate']
    for name, row in sorted(weeks.items()):
        rate = '%.2f' % (row['reverts'] / row['merges']) if row['merges'] else ''
        lines.append(','.join([name] + [str(row[c]) for c in columns] + [rate]))
    return '\n'.join(lines)


def collect_changes(repo, base, head=None):
    """Map changed path -> changed text (added and removed lines). Head None means working tree."""
    repo = git(repo, 'rev-parse', '--show-toplevel').strip()
    if base == 'HEAD' and not head and not git(repo, 'rev-list', '--all', '--max-count=1').strip():
        start = git(repo, 'hash-object', '-t', 'tree', '--stdin').strip()  # no commit yet: empty tree
    else:
        start = resolve_commit(repo, base)
    span = [start] + ([resolve_commit(repo, head)] if head else [])
    common = ['diff', '--no-ext-diff', '--no-textconv', '--no-renames']
    changes = {p: [] for p in git(repo, *common, '--name-only', '-z', *span, '--').split('\0') if p}
    current, in_hunk, old = None, False, None
    for line in git(repo, *common, '--no-color', '--unified=0', '--src-prefix=a/', '--dst-prefix=b/',
                    *span, '--').split('\n'):
        if line.startswith('diff --git '):
            current, in_hunk, old = None, False, None
        elif line.startswith('@@'):
            in_hunk = True
        elif not in_hunk and line.startswith('--- a/'):
            old = line[6:].rstrip('\t')
        elif not in_hunk and line.startswith('+++ '):
            current = line[6:].rstrip('\t') if line.startswith('+++ b/') else old
        elif in_hunk and current in changes and line[:1] in ('+', '-'):
            changes[current].append(line[1:])
    if not head:
        for path in git(repo, 'ls-files', '--others', '--exclude-standard', '-z').split('\0'):
            if not path:
                continue
            changes[path] = []
            target = Path(repo) / path
            if (PLAN_PATH_ONLY.search(path) or target.is_symlink() or not target.is_file()
                    or target.stat().st_size > PLAN_MAX_BYTES):
                continue
            raw = target.read_bytes()
            if b'\0' not in raw[:8000]:
                changes[path] = raw.decode('utf-8', 'replace').split('\n')
    return {p: '' if PLAN_PATH_ONLY.search(p) else '\n'.join(lines) for p, lines in changes.items()}


def review_plan(sources, changes, profiles=None, extra=()):
    """Select review categories for a change. Pattern based: it can miss, never proves N/A."""
    data = sources['review-checks']
    known = {c['id'] for c in data['categories']}
    if set(extra) - known:
        raise ValueError('Unknown review category: ' + ', '.join(sorted(set(extra) - known)))
    allowed = set(profiles or sources['project'].get('profiles') or data['profile_files'])
    if allowed - set(data['profile_files']):
        raise ValueError('Unknown profile: ' + ', '.join(sorted(allowed - set(data['profile_files']))))
    selected, skipped = [], []
    for cat in data['categories']:
        hits = []
        if cat['profile'] is None or cat['profile'] in allowed:
            scope = data['profile_files'].get(cat['profile'])
            for path, text in sorted(changes.items()):
                if PLAN_IGNORED.search(path) or (scope and not re.search(scope, path)):
                    continue
                if any(re.search(p, path) for p in cat['paths']) or any(
                        re.search(p, text, re.M) for p in cat['content']):
                    hits.append(path)
        always = cat['always'] and cat['profile'] is None
        if always or hits or cat['id'] in extra:
            selected.append({'category': cat, 'files': hits,
                             'reason': 'luôn áp dụng' if always else 'khớp diff' if hits else 'reviewer thêm'})
        else:
            skipped.append(cat)
    return selected, skipped


def render_plan(sources, changes, selected, skipped, label, summary=False, min_severity='low'):
    data = sources['review-checks']
    limit = SEVERITIES.index(min_severity)
    impacts = sorted({i for s in selected if s['files'] for i in s['category']['impacts']})
    lines = ['# Review plan', '', '- Phạm vi: ' + label, '- File thay đổi: %d' % len(changes),
             '- Category cần soi: %d / %d' % (len(selected), len(data['categories'])),
             '- Impact gợi ý (reviewer phải xác nhận): ' + (', '.join(impacts) or 'không có'), '',
             '| ID | Category | Vì sao | Số lỗi | File khớp |', '|---|---|---|---|---|']
    for item in selected:
        cat = item['category']
        shown = ', '.join('`%s`' % table_cell(f) for f in item['files'][:3])
        more = len(item['files']) - 3
        count = sum(c['category'] == cat['id'] and SEVERITIES.index(c['severity']) <= limit
                    for c in data['checks'])
        lines.append('| %s | %s | %s | %d | %s |' % (cat['id'], table_cell(cat['title']), item['reason'],
                     count, (shown + (' +%d' % more if more > 0 else '')) or '—'))
    lines += ['', 'Không khớp tự động (tự thêm bằng `--add ID` nếu liên quan): ' +
              (', '.join(c['id'] for c in skipped) or 'không có'), '',
              'Chọn theo mẫu đường dẫn và nội dung nên có thể sót. Lỗi không có trong danh mục vẫn phải báo, '
              'dùng `check_id: OTHER`.', '']
    if summary:
        lines += ['Đọc chi tiết từng category tại `generated/review/<ID>.md`.', '']
    else:
        for item in selected:
            cat = item['category']
            checks = [c for c in data['checks'] if c['category'] == cat['id']
                      and SEVERITIES.index(c['severity']) <= limit]
            checks.sort(key=lambda c: SEVERITIES.index(c['severity']))
            lines += ['## %s — %s' % (cat['id'], cat['title']), '', '**' + cat['question'] + '**', '']
            lines += check_rows(checks) + ['']
    return '\n'.join(lines)


def coverage_template(sources, selected, profiles):
    chosen = {s['category']['id'] for s in selected}
    return [{'category': c['id'], 'status': 'NotReviewed' if c['id'] in chosen else 'N/A',
             'files': next((s['files'] for s in selected if s['category']['id'] == c['id']), []),
             'notes': ''}
            for c in sources['review-checks']['categories']
            if c['profile'] is None or c['profile'] in profiles]


def coverage_errors(sources, report, profiles, impacts):
    data = sources['review-checks']
    applicable = {c['id']: c for c in data['categories'] if c['profile'] is None or c['profile'] in profiles}
    rows = report.get('review_coverage')
    if not isinstance(rows, list) or any(not isinstance(r, dict) for r in rows):
        return ['review_coverage must be a list of objects']
    errors = []
    ids = [r.get('category') for r in rows]
    if any(not isinstance(i, str) for i in ids) or len(ids) != len(set(ids)) or set(ids) != set(applicable):
        return ['Missing, duplicate or unknown review categories']
    reviewed = set()
    for row in rows:
        cid, status = row['category'], row.get('status')
        if not isinstance(row.get('notes'), str) or not row['notes'].strip():
            errors.append('Review coverage needs notes: ' + cid)
        if status == 'Reviewed':
            reviewed.add(cid)
        elif status != 'N/A':
            errors.append('Category not reviewed: ' + cid)
        elif applicable[cid]['always']:
            errors.append('Category is always required: ' + cid)
    for impact in sorted(impacts):
        owners = {c for c, cat in applicable.items() if impact in cat['impacts']}
        if owners and not owners & reviewed:
            errors.append('Impact %s needs at least one reviewed category: %s' % (impact, ', '.join(sorted(owners))))
    return errors


def finding_errors(sources, findings):
    errors = []
    checks = {c['id']: c for c in sources['review-checks']['checks']}

    def blank(finding, key):
        return not isinstance(finding.get(key), str) or not finding[key].strip()

    for number, finding in enumerate(findings, 1):
        name = 'Finding %d' % number
        severity, status, check_id = (finding.get(k) for k in ('severity', 'status', 'check_id'))
        if severity not in SEVERITIES or status not in ('open', 'resolved'):
            errors.append(name + ': invalid classification')
            continue
        if check_id != 'OTHER' and (not isinstance(check_id, str) or check_id not in checks):
            errors.append(name + ': check_id must be a known review check or OTHER')
        elif check_id in checks and SEVERITIES.index(severity) > SEVERITIES.index(
                checks[check_id]['severity']) and blank(finding, 'severity_reason'):
            errors.append(name + ': lowering severity below %s needs severity_reason' % checks[check_id]['severity'])
        for key in ('location', 'summary', 'failure_scenario'):
            if blank(finding, key):
                errors.append(name + ': missing ' + key)
        if status == 'resolved' and blank(finding, 'resolution'):
            errors.append(name + ': resolved finding needs resolution')
        if status == 'open' and severity in ('critical', 'high'):
            errors.append(name + ': unresolved blocking finding')
        elif status == 'open' and blank(finding, 'disposition'):
            errors.append(name + ': open finding needs disposition')
    return errors


def validate_review(root, report, commit, context_revision, profiles, allow_example=False):
    sources = load_sources(root)
    errors = definition_errors(sources)
    if errors:
        return errors
    required_fields = {'schema_version', 'commit', 'context_revision', 'source_hash',
                       'profiles', 'impacts', 'results', 'verification_runs', 'findings',
                       'review_coverage'}
    if required_fields - set(report):
        errors.append('Required report fields missing')
    example_allowed = allow_example and report.get('example') is True
    if report.get('schema_version') != '1.0':
        errors.append('Unsupported report schema')
    if report.get('example') and not example_allowed:
        errors.append('Example reports cannot approve live work')
    if not example_allowed:
        if sources['project'].get('status') != 'configured':
            errors.append('Project must be configured before live validation')
        ctx = sources['context']
        if ctx.get('status') != 'approved' or not ctx.get('approval') or ctx.get('unknowns'):
            errors.append('Live context must be approved with unknowns resolved')
    if not commit or report.get('commit') != commit:
        errors.append('Report commit mismatch')
    if report.get('context_revision') != context_revision or context_revision != sources['context']['revision']:
        errors.append('Context revision mismatch')
    if report.get('source_hash') != content_hash(sources):
        errors.append('Source hash mismatch')
    if report.get('profiles') != profiles:
        errors.append('Profiles must match trusted expected profiles')
    runs = report.get('verification_runs')
    if not isinstance(runs, list) or any(not isinstance(run, dict) for run in runs):
        errors.append('verification_runs must be a list of objects')
        runs = []
    kinds = set()
    for run in runs:
        kinds.add(run.get('kind'))
        if run.get('commit') != commit or not isinstance(run.get('command'), str) or not run['command'].strip():
            errors.append('Verification run needs expected commit and command')
        if run.get('status') != 'Pass' or type(run.get('exit_code')) is not int or run['exit_code'] != 0:
            errors.append('Verification run did not pass')
        if not run.get('evidence_ref'):
            errors.append('Verification run evidence missing')
        if run.get('kind') in ('unit', 'integration', 'contract'):
            counts = [run.get(k) for k in ('discovered', 'executed', 'skipped', 'failed')]
            if any(type(n) is not int or n < 0 for n in counts):
                errors.append('Invalid test counts')
            elif counts[0] < 1 or counts[1] < 1 or counts[3] != 0 or counts[0] != counts[1] + counts[2]:
                errors.append('Tests missing, failed or inconsistent')
            elif counts[2] and not run.get('skip_reason'):
                errors.append('Skipped tests need reason')
    if not {'build', 'unit'} <= kinds:
        errors.append('Backend code PR requires build and unit verification runs')
    criteria = selected_criteria(sources, profiles)
    required_ids = {c['id'] for c in criteria}
    results = report.get('results')
    if not isinstance(results, list):
        return errors + ['Results must be a list']
    if any(not isinstance(r, dict) for r in results):
        return errors + ['Each result must be an object']
    ids = [r.get('id') for r in results]
    if any(not isinstance(cid, str) for cid in ids):
        return errors + ['Result IDs must be strings']
    if len(ids) != len(set(ids)):
        errors.append('Duplicate result IDs')
    if set(ids) != required_ids:
        errors.append('Missing or unknown criterion IDs')
    impacts = report.get('impacts')
    if not isinstance(impacts, list) or any(not isinstance(i, str) for i in impacts):
        return errors + ['Impacts must be a list of strings']
    if set(impacts) - set(sources['catalog']['impact_types']):
        errors.append('Unknown impact surfaces')
    by_id = {r['id']: r for r in results}
    for c in criteria:
        result = by_id.get(c['id'])
        if result is None:
            continue
        applicable = c['when'] == 'always' or c['when'] in impacts
        status = result.get('status')
        if status not in ('Pass', 'Fail', 'NotRun', 'N/A'):
            errors.append('Invalid status: ' + c['id'])
        elif status == 'N/A':
            if applicable or not isinstance(result.get('reason'), str) or not result['reason'].strip():
                errors.append('Invalid N/A: ' + c['id'])
        elif status in ('Fail', 'NotRun'):
            errors.append('Unresolved result: ' + c['id'])
        elif status == 'Pass':
            refs = result.get('evidence_refs')
            if not isinstance(refs, list) or not refs or any(not isinstance(r, str) or not r.strip() for r in refs):
                errors.append('Evidence missing: ' + c['id'])
            if result.get('evidence_commit') != commit:
                errors.append('Evidence commit mismatch: ' + c['id'])
    findings = report.get('findings', [])
    if not isinstance(findings, list) or any(not isinstance(f, dict) for f in findings):
        errors.append('Findings must be a list of objects')
    else:
        errors += finding_errors(sources, findings)
    errors += coverage_errors(sources, report, profiles, impacts)
    return errors


def validate_debt(ledger):
    errors = []
    allowed = {'Detected', 'Triaged', 'Planned', 'Remediating', 'Verifying',
               'Reviewed', 'Closed', 'Deferred', 'AcceptedRisk', 'Blocked'}
    ids = set()
    for item in ledger.get('items', []):
        did = item.get('id')
        if not did or did in ids:
            errors.append('Invalid/duplicate debt id')
        ids.add(did)
        for key in ('title', 'owner', 'acceptance'):
            if not isinstance(item.get(key), str) or not item[key].strip():
                errors.append('Debt missing ' + key + ': ' + str(did))
        if item.get('status') not in allowed:
            errors.append('Invalid debt status: ' + str(did))
        if not item.get('source_refs'):
            errors.append('Debt source missing: ' + str(did))
        if item.get('status') == 'Closed' and (
                not item.get('closure_evidence') or not item.get('reviewed_by')):
            errors.append('Closed debt needs evidence and reviewer: ' + str(did))
        if item.get('status') in ('Deferred', 'AcceptedRisk') and (
                not item.get('reason') or not item.get('review_date')):
            errors.append('Deferred/accepted debt needs reason and review date: ' + str(did))
    return errors


OPTIONS_BEGIN = '<!-- ai-sdlc-options:begin (managed by scripts/sdlc.py token-options) -->'
OPTIONS_END = '<!-- ai-sdlc-options:end -->'


def load_token_options(root):
    return read_json(Path(root) / '.ai-sdlc/token-options.json')


def token_option_errors(data):
    errors, seen = [], set()
    if data.get('schema_version') != '1.0':
        errors.append('Unsupported token-options schema_version')
    if any(not isinstance(p, str) or not p or p.startswith(('/', '~')) or '..' in p
           for p in data.get('ignore_patterns', [])):
        errors.append('Token ignore patterns must stay inside the project')
    for option in data.get('options', []):
        oid = option.get('id')
        if not isinstance(oid, str) or not re.fullmatch(r'[a-z0-9]+(?:-[a-z0-9]+)*', oid) or oid in seen:
            errors.append('Invalid/duplicate token option: ' + str(oid))
        seen.add(oid)
        if option.get('kind') not in ('builtin', 'external'):
            errors.append('Unknown token option kind: ' + str(oid))
        for key in ('title', 'saves', 'tradeoff', 'instruction'):
            if not isinstance(option.get(key), str) or not option[key].strip():
                errors.append('Missing %s for token option %s' % (key, oid))
        if option.get('kind') == 'external' and (
                option.get('recommended') or not option.get('license') or not option.get('detect')
                or not option.get('install')):
            errors.append('External token option needs license/detect/install and is never preselected: ' + str(oid))
    return errors


def option_state(option):
    if option['kind'] == 'builtin':
        return 'có sẵn'
    return 'đã có trên máy' if any(shutil.which(name) for name in option['detect']) else 'chưa cài'


def render_token_options(data, selected=()):
    lines = []
    for number, option in enumerate(data['options'], 1):
        mark = 'x' if option['id'] in selected else ' '
        lines += ['%2d. [%s] %s — %s (%s%s%s)' % (
            number, mark, option['id'], option['title'], option_state(option),
            ', đề xuất' if option['recommended'] else '',
            ', ' + option['license'] if option['license'] else ''),
            '      Lợi: ' + option['saves'], '      Đổi lại: ' + option['tradeoff']]
    return '\n'.join(lines)


def parse_selection(data, text):
    ids = [o['id'] for o in data['options']]
    text = text.strip().lower()
    if text in ('', 'recommended'):
        return [o['id'] for o in data['options'] if o['recommended']]
    if text in ('0', 'none'):
        return []
    if text == 'all':
        return ids
    chosen = set()
    for part in re.split(r'[,\s]+', text):
        if part.isdigit() and 1 <= int(part) <= len(ids):
            chosen.add(ids[int(part) - 1])
        elif part in ids:
            chosen.add(part)
        elif part:
            raise ValueError('Unknown token option: ' + part)
    return [i for i in ids if i in chosen]


def write_text(root, name, text):
    """Write text built with LF; a file that already uses CRLF keeps CRLF."""
    install = installer()
    path = install.target_path(root, name)
    install.store(path, install.encode_like(text, path.read_bytes() if path.is_file() else None))


def known_deny_rules(data):
    """Only these rules may be removed again; project.json cannot widen the list."""
    return {'Read(./%s)' % p for p in data.get('ignore_patterns', []) + data.get('retired_ignore_patterns', [])}


def replace_block(root, name, begin, end, body):
    path = installer().target_path(root, name)
    text = path.read_text(encoding='utf-8') if path.is_file() else ''
    if text.count(begin) != text.count(end) or text.count(begin) > 1:
        raise ValueError('Damaged managed block in ' + path.name)
    block = begin + '\n' + body + '\n' + end if body else ''
    if begin in text:
        start, stop = text.index(begin), text.index(end) + len(end)
        if stop <= start:
            raise ValueError('Damaged managed block in ' + path.name)
        text = text[:start] + block + text[stop:].lstrip('\n') if not block else text[:start] + block + text[stop:]
    elif block:
        text = text.rstrip('\n') + ('\n\n' if text.strip() else '') + block + '\n'
    else:
        return False
    write_text(root, name, text)
    return True


def token_block(data, selected):
    chosen = [o['instruction'] for o in data['options'] if o['id'] in selected]
    return '\n'.join(['## Tiết kiệm token', ''] + ['- ' + text for text in chosen]) if chosen else ''


def uses_claude(root):
    try:
        return 'claude' in read_json(Path(root) / '.ai-sdlc/install.json').get('providers', ['claude'])
    except (OSError, ValueError, AttributeError, TypeError):
        return True


def apply_token_options(root, selected):
    """Record the user's choice and apply built-in options. Never installs external tools."""
    root = Path(root)
    data = load_token_options(root)
    project_path = installer().target_path(root, '.ai-sdlc/project.json')
    project = read_json(project_path)
    previous = project.get('optimize', {}).get('token_options', [])
    # Parse every file first so a malformed one stops the command before anything is written.
    settings_path = installer().target_path(root, '.claude/settings.json')
    settings = read_json(settings_path) if settings_path.is_file() else {}
    if not isinstance(settings, dict) or not isinstance(settings.get('permissions', {}), dict) or not isinstance(
            settings.get('permissions', {}).get('deny', []), list):
        raise ValueError('.claude/settings.json has an unexpected shape')
    changed = ['.ai-sdlc/project.json']
    by_id = {o['id']: o for o in data['options']}
    if replace_block(root, 'AGENTS.md', OPTIONS_BEGIN, OPTIONS_END, token_block(data, selected)):
        changed.append('AGENTS.md')
    rules = ['Read(./%s)' % p for p in data['ignore_patterns']]
    deny = settings.get('permissions', {}).get('deny', [])
    added = known_deny_rules(data) & set(project.get('optimize', {}).get('managed_deny', []))
    wanted = 'ignore-context' in selected
    claude = uses_claude(root)
    kept = [rule for rule in deny if rule not in added]
    managed = [rule for rule in rules if rule not in kept] if wanted and claude else []
    if kept + managed != deny:
        settings.setdefault('permissions', {})['deny'] = kept + managed
        write_text(root, '.claude/settings.json', json.dumps(settings, ensure_ascii=False, indent=2) + '\n')
        changed.append('.claude/settings.json')
    if (root / '.cursor').is_dir() or (root / '.cursorignore').is_file():
        if replace_block(root, '.cursorignore', '# ai-sdlc-options:begin', '# ai-sdlc-options:end',
                         '\n'.join(data['ignore_patterns']) if wanted else ''):
            changed.append('.cursorignore')
    project['optimize'] = {'token_options': selected, 'managed_deny': managed}
    if previous != selected and str(project.get('revision', '')).isdigit():
        project['revision'] = str(int(project['revision']) + 1)
    write_text(root, '.ai-sdlc/project.json', json.dumps(project, ensure_ascii=False, indent=2) + '\n')
    generate(root)
    missing = [by_id[i] for i in selected if option_state(by_id[i]) == 'chưa cài']
    return changed + ['generated/'], missing


def choose_token_options(root, select=None, stream=None):
    data = load_token_options(root)
    errors = token_option_errors(data)
    if errors:
        raise ValueError('; '.join(errors))
    current = read_json(Path(root) / '.ai-sdlc/project.json').get('optimize', {}).get('token_options')
    if select is None:
        print(render_token_options(data, current or []))
        if not has_terminal(stream):
            print('\nChưa ghi gì. Hỏi người dùng rồi chạy: token-options --select <id,id|recommended|none>')
            return 0
        select = input('\nChọn số hoặc id, cách nhau bằng dấu phẩy (Enter = đề xuất, 0 = không chọn): ')
    selected = parse_selection(data, select)
    changed, missing = apply_token_options(root, selected)
    print('Đã chọn: ' + (', '.join(selected) or 'không có'))
    print('Đã ghi: ' + ', '.join(changed))
    for option in missing:
        print('Cần người dùng tự cài %s (%s): %s' % (option['id'], option['license'], option['install']))
    return 0


RUN_ERROR = re.compile(r'(?i)\b(error|exception|fail(ed|ure|ures)?|fatal|panic|traceback|assert\w*)\b')


def project_commands(root):
    """Flatten project.json commands to {'unit': '...', 'unit.backend': '...'}."""
    found = {}
    for name, value in (read_json(Path(root) / '.ai-sdlc/project.json').get('commands') or {}).items():
        for part, text in value.items() if isinstance(value, dict) else [(None, value)]:
            if isinstance(text, str) and text.strip():
                found[name + ('.' + part if part else '')] = text
    return found


def resolve_command(root, argv, explicit, interactive):
    """Return (commands to run, label). Without a terminal only commands declared by the project run,
    so allowing this script in an agent's permissions does not allow every other command."""
    known = project_commands(root)
    if not explicit and len(argv) == 1:
        names = [n for n in known if n == argv[0] or n.startswith(argv[0] + '.')]
        if names:
            return [known[n] for n in names], argv[0]
    if not argv:
        raise ValueError('Thiếu lệnh. Đã khai trong project.json: ' + (', '.join(known) or 'chưa có'))
    if interactive or argv in [shlex.split(text) for text in known.values()]:
        return [argv], Path(argv[0]).name
    raise ValueError('Lệnh chưa khai trong project.json commands. Đã khai: %s. '
                     'Lệnh khác thì chạy trực tiếp, không qua `run`' % (', '.join(known) or 'chưa có'))


def sandbox_command(command, image=None, deps=None):
    """The `aisdlc run --sandbox` line for one command of project.json (text for a shell, or an argv).
    The Rust tool copies the worktree, runs `deps` with a network, then the command with none."""
    binary = os.environ.get('AISDLC_BIN') or shutil.which('aisdlc')
    if not binary:
        raise ValueError('Không thấy binary aisdlc (đặt AISDLC_BIN hoặc đưa vào PATH): --sandbox cần nó')
    inner = command if isinstance(command, str) else shlex.join(command)
    line = [binary, 'run', '--sandbox']
    line += ['--image', image] if image else []
    line += ['--deps', deps] if deps else []
    return line + ['--', 'sh', '-c', inner]


def run_declared(root, argv, explicit, tail=15, sandbox=None):
    """`sandbox` is None, or (image, deps) to run each command in the container of `aisdlc run --sandbox`."""
    commands, label = resolve_command(root, argv, explicit, has_terminal())
    for command in commands:
        if len(commands) > 1:
            print('$ ' + plain(command))
        if sandbox is not None:
            command = sandbox_command(command, *sandbox)
        code = run_compact(root, command, tail, label)
        if code:
            return code
    return 0


def for_cmd(command):
    """project.json is shared by the team, so its commands are written for sh. cmd.exe does not know `./gradlew`,
    `cd 'a b'` or, on most machines, `python3`."""
    for pattern, new in ((r'\./', r'\1.\\'), (r"cd '([^'%]*)'", r'\1cd "\2"'), (r'python3(?=\s)', r'\1python')):
        command = re.sub(r'(^|&& )' + pattern, new, command)
    return command


def run_compact(root, command, tail=15, label=None, cwd=None):
    """Keep the full log on disk and print a short summary. A string comes from project.json and uses the shell."""
    install = installer()
    logs = install.target_path(root, '.ai-sdlc/runs')
    logs.mkdir(parents=True, exist_ok=True, mode=0o700)
    install.store(install.target_path(root, '.ai-sdlc/runs/.gitignore'), b'*\n')
    stamp = datetime.datetime.now(datetime.timezone.utc).strftime('%Y%m%dT%H%M%S%fZ')
    log = logs / (stamp + '-' + re.sub(r'[^A-Za-z0-9_.-]', '_', label or Path(command[0]).name) + '.log')
    started = time.monotonic()
    # Logs can hold secrets printed by the command: owner only, and never through an existing link.
    with os.fdopen(os.open(str(log), os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), 'wb') as output:
        try:
            code = subprocess.call(for_cmd(command) if os.name == 'nt' and isinstance(command, str) else command,
                                   shell=isinstance(command, str), cwd=str(cwd or root), stdout=output,
                                   stderr=subprocess.STDOUT)
        except OSError as exc:
            output.write(str(exc).encode('utf-8'))
            code = 127
    raw = log.read_bytes()
    lines = plain(raw.decode('utf-8', 'replace').replace('\r\n', '\n')).split('\n')
    if lines[-1] == '':
        lines.pop()
    try:
        commit = resolve_commit(root, 'HEAD') + (' (working tree có thay đổi)' if git(root, 'status', '--porcelain') else '')
    except (ValueError, OSError):
        commit = 'không xác định'
    print('exit=%d; %.1fs; %d dòng; commit=%s' % (code, time.monotonic() - started, len(lines), commit))
    print('log=%s; sha256=%s' % (log, hashlib.sha256(raw).hexdigest()))
    if code:
        start = max(0, len(lines) - 80)
        early = [(n, text) for n, text in enumerate(lines[:start], 1) if RUN_ERROR.search(text)]
        for n, text in early[:40]:
            print('%d: %s' % (n, text[:500]))
        if len(early) > 40:
            print('... còn %d dòng lỗi khác trong log' % (len(early) - 40))
        shown = lines[start:]
    else:
        shown = lines[-tail:] if tail else []
    for text in shown:
        print(text[:500])
    if not os.environ.get('CLAUDECODE'):  # Claude Code reports the same run through its hooks
        try:
            learner().observe_run(sys.modules[__name__], root, command, code, '\n'.join(lines[-200:]))
        except (OSError, ValueError, KeyError, TypeError) as exc:
            print('ai-sdlc learn: ' + plain(exc), file=sys.stderr)
    return code


def installed_errors(root):
    """Everything an installation must satisfy; used by init, upgrade and status."""
    sources = load_sources(root)
    errors = definition_errors(sources)
    if not errors:
        errors = skill_file_errors(root, sources) + check_projections(root)
    errors += token_option_errors(load_token_options(root))
    return errors + validate_debt(read_json(Path(root) / '.ai-sdlc/debt.json'))


MODULES = {}


def load_module(name):
    if name not in MODULES:
        sys.dont_write_bytecode = True  # keep __pycache__ out of the project's scripts/
        spec = importlib.util.spec_from_file_location(name, str(Path(__file__).resolve().with_name(name + '.py')))
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        MODULES[name] = module
    return MODULES[name]


def installer():
    return load_module('sdlc_install')


def learner():
    return load_module('sdlc_learn')


def backups():
    return load_module('sdlc_backup')


def gates():
    return load_module('sdlc_gate')


def wiring():
    return load_module('sdlc_wire')


def tipster():
    return load_module('sdlc_tips')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--root', type=Path, default=DEFAULT_ROOT)
    sub = parser.add_subparsers(dest='command', required=True)
    for name in ('generate', 'check', 'check-definitions'):
        sub.add_parser(name)
    review = sub.add_parser('validate-review')
    review.add_argument('report', type=Path)
    review.add_argument('--commit', required=True)
    review.add_argument('--context-revision', required=True)
    review.add_argument('--profiles', nargs='+', required=True)
    review.add_argument('--allow-example', action='store_true', help='Demonstration only; never a CI merge gate')
    debt = sub.add_parser('validate-debt')
    debt.add_argument('ledger', type=Path)
    plan = sub.add_parser('review-plan', help='Select review categories and checks for a change')
    plan.add_argument('--base', default='HEAD', help='Compare from this commit (default: HEAD)')
    plan.add_argument('--head', help='Compare to this commit (default: working tree incl. untracked files)')
    plan.add_argument('--repo', type=Path, help='Repository to inspect (default: --root)')
    plan.add_argument('--profiles', nargs='+')
    plan.add_argument('--add', nargs='+', default=[], metavar='ID', help='Force extra categories')
    plan.add_argument('--min-severity', choices=SEVERITIES, default='low')
    plan.add_argument('--summary', action='store_true', help='List categories only')
    plan.add_argument('--coverage', action='store_true', help='Print a review_coverage JSON skeleton')
    metrics = sub.add_parser('metrics', help='Delivery proxies per week from git history (CSV)')
    metrics.add_argument('--since', required=True, help='Start date, YYYY-MM-DD')
    metrics.add_argument('--ref', default='HEAD', help='Branch or commit to read (default: HEAD)')
    tokens = sub.add_parser('token-options', help='Choose token-saving options at init')
    tokens.add_argument('--select', help='Comma separated ids, "recommended" or "none"')
    runner = sub.add_parser('run', help='Run a command declared in project.json, print a short summary')
    runner.add_argument('--tail', type=int, default=15)
    runner.add_argument('--sandbox', action='store_true', help='Run in a container with no network (aisdlc run --sandbox)')
    runner.add_argument('--image', help='Sandbox image (default: sandbox.image of project.json)')
    runner.add_argument('--deps', help='Command that downloads dependencies first, with a network')
    runner.add_argument('argv', nargs=argparse.REMAINDER, metavar='name | -- command')
    for stream in (sys.stdout, sys.stderr):  # Vietnamese text on consoles with a legacy code page
        if hasattr(stream, 'reconfigure'):
            stream.reconfigure(encoding='utf-8', errors='replace')
    install = installer()
    install.add_parsers(sub)
    learner().add_parser(sub)
    backups().add_parsers(sub)
    gates().add_parser(sub)
    wiring().add_parsers(sub)
    tipster().add_parsers(sub)
    args = parser.parse_args()
    try:
        if args.command in ('install', 'init', 'upgrade', 'uninstall', 'status', 'version', 'presets'):
            return install.main(sys.modules[__name__], args)
        if args.command == 'learn':
            return learner().main(sys.modules[__name__], args)
        if args.command in ('guard', 'mcp'):
            return wiring().main(sys.modules[__name__], args)
        if args.command in ('tips', 'profiles'):
            return tipster().main(sys.modules[__name__], args)
        if args.command == 'gate':
            return gates().main(sys.modules[__name__], args)
        if args.command in ('backup', 'restore'):
            return backups().main(sys.modules[__name__], args)
        if args.command == 'run':
            explicit = args.argv[:1] == ['--']
            return run_declared(args.root, args.argv[1:] if explicit else args.argv, explicit, max(0, args.tail),
                                (args.image, args.deps) if args.sandbox else None)
        if args.command == 'metrics':
            print(delivery_metrics(gates().repo_of(sys.modules[__name__], args.root), args.since, args.ref))
            return 0
        if args.command == 'token-options':
            return choose_token_options(args.root, args.select)
        if args.command == 'review-plan':
            sources = load_sources(args.root)
            errors = definition_errors(sources)
            if errors:
                raise ValueError('; '.join(errors))
            repo = args.repo or gates().repo_of(sys.modules[__name__], args.root)  # a linked context reviews its repo
            changes = collect_changes(repo, args.base, args.head)
            selected, skipped = review_plan(sources, changes, args.profiles, args.add)
            if args.coverage:
                profiles = args.profiles or sources['project'].get('profiles') or sorted(
                    {s['category']['profile'] for s in selected} - {None})
                print(json.dumps(coverage_template(sources, selected, profiles), ensure_ascii=False, indent=2))
            else:
                print(render_plan(sources, changes, selected, skipped,
                                  '%s..%s' % (args.base, args.head or 'working tree'), args.summary, args.min_severity))
            return 0
        if args.command == 'generate':
            print('Generated %d files' % generate(args.root))
            return 0
        if args.command == 'check':
            errors = check_projections(args.root)
        elif args.command == 'check-definitions':
            sources = load_sources(args.root)
            errors = definition_errors(sources)
            if install.is_source(args.root):
                errors += install.distribution_errors(args.root)
            if not errors:
                errors.extend(skill_file_errors(args.root, sources))
                errors.extend(token_option_errors(load_token_options(args.root)))
                errors.extend(learner().all_lesson_errors(sys.modules[__name__], args.root))
        elif args.command == 'validate-debt':
            errors = validate_debt(read_json(args.ledger))
        else:
            errors = validate_review(args.root, read_json(args.report), args.commit,
                args.context_revision, args.profiles, args.allow_example)
        for error in errors:
            print('FAIL: ' + plain(error), file=sys.stderr)
        if not errors:
            print('PASS: structure/policy checks only; evidence authenticity and behavior require trusted runners/review.')
        return 1 if errors else 0
    except KeyboardInterrupt:
        print('\nĐã dừng.', file=sys.stderr)
        return 130
    except (OSError, ValueError, TypeError, KeyError, AttributeError) as exc:
        if isinstance(exc, install.Stopped):
            print(plain(exc))
            return 1
        if isinstance(exc, install.InstallError):
            print('Không làm được: ' + plain(exc), file=sys.stderr)
            return 2
        print('FAIL: malformed input or unavailable source: ' + plain(exc), file=sys.stderr)
        return 2


if __name__ == '__main__':
    sys.exit(main())
