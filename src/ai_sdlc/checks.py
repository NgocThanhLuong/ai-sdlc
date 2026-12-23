"""`ai-sdlc check` (local) and `ai-sdlc ci` (server gate). CI is the real enforcement layer (design section 6)."""
import json
from pathlib import Path
import re

from . import config, coverage, engine, feedback, github, memory, render, repomap, scan, sdd, skills
from .detect import SOURCE_EXT
from .evidence import list_evidence, validate_record
from .secrets import validate_secrets, load as load_secrets
from .survey import TEST_HINT
from .util import changed_files, default_base, git, git_out, matches_any, read_json, read_text

ERROR, WARN = 'error', 'warn'
NON_SOURCE_PREFIX = ('.ai-sdlc/', '.github/', 'docs/', '.claude/', '.cursor/', '.kiro/', '.agents/', '.codex/',
                     '.vscode/', 'generated/')


class Report:
    def __init__(self, configured, ci):
        self.items, self.configured, self.ci = [], configured, ci

    def add(self, level, area, message, hard=False):
        """Until configured, everything except `hard` problems is a warning (PORT-10)."""
        if level == ERROR and not self.configured and not hard:
            level = WARN
        self.items.append((level, area, message))

    @property
    def errors(self):
        return [i for i in self.items if i[0] == ERROR]

    def format(self, title):
        lines = [title]
        for level, area, message in self.items:
            lines.append('  %-5s [%s] %s' % ('FAIL' if level == ERROR else 'warn', area, message))
        lines.append('Result: %s (%d error, %d warning)%s' % (
            'FAIL' if self.errors else 'PASS', len(self.errors), len(self.items) - len(self.errors),
            '' if self.configured else ' — project status is unconfigured: checks only warn until approved'))
        return '\n'.join(lines)


def is_source(path, cfg):
    if path.startswith(NON_SOURCE_PREFIX) or Path(path).suffix not in SOURCE_EXT:
        return False
    source_paths = cfg.get('paths', {}).get('source') or []
    return matches_any(path, source_paths) if source_paths else True


def is_test(path, cfg):
    patterns = cfg.get('paths', {}).get('test_patterns') or []
    return bool(TEST_HINT.search(path)) or matches_any(path, patterns + (cfg.get('paths', {}).get('tests') or []))


def owning_reqs(instance, path):
    out = []
    for req in sdd.list_reqs(instance):
        patterns, _ = sdd.scope_patterns(instance, req)
        tests = list(sdd.parse_tests(read_text(sdd.spec_dir(instance, req) / 'tests.md', '')))
        if matches_any(path, patterns + tests):
            out.append(req)
    return out


def source_change_findings(instance, cfg, files):
    """M1 / PORT-01: source changes need an owning REQ whose gates allow coding."""
    problems = []
    policy = cfg.get('policy', {}).get('unscoped_source_changes', 'fail')
    states = {}
    for path in files:
        if not is_source(path, cfg):
            continue
        reqs = owning_reqs(instance, path)
        if not reqs:
            problems.append((ERROR if policy == 'fail' else WARN, 'no REQ task scope covers %s (M1)' % path))
            continue
        ok = False
        for req in reqs:
            state = states.setdefault(req, sdd.req_state(instance, cfg, req))
            listed_test = path in sdd.parse_tests(read_text(sdd.spec_dir(instance, req) / 'tests.md', ''))
            if state['all_approved'] or (listed_test and state['gates_satisfied_before'].get('test')):
                ok = True
        if not ok:
            req = reqs[0]
            problems.append((ERROR, '%s changed but %s gate `%s` is not approved (PORT-01)'
                             % (path, req, states[req]['next_gate'])))
    return problems


def check(instance, cfg, ci=False, base=None, quick=False, report_only=False):
    configured = config.is_configured(cfg)
    rep = Report(configured, ci)
    errors, warnings = config.validate_project(cfg, engine.profiles())
    for e in errors:
        rep.add(ERROR, 'config', e, hard=True)
    for w in warnings:
        rep.add(WARN, 'config', w)
    if errors:
        return rep
    for e in render.manifest_errors(instance, cfg):
        rep.add(ERROR, 'generated', e)
    for e in render.stale_errors(instance, cfg):
        rep.add(ERROR if ci else WARN, 'generated', e)
    s_errors, s_warnings = validate_secrets(load_secrets(instance))
    for e in s_errors:
        rep.add(ERROR, 'secrets', e, hard=any(k in e for k in ('not allowed', 'kind must')))
    for w in s_warnings:
        rep.add(WARN, 'secrets', w)
    for e in skills.check_definitions():
        rep.add(ERROR, 'agents', e)
    for e in skills.external_skill_errors(instance, cfg):
        rep.add(ERROR, 'skills', e)
    locked_level = cfg.get('policy', {}).get('locked_tests_ci' if ci else 'locked_tests_local', 'fail' if ci else 'warn')
    for req in sdd.list_reqs(instance):
        state = sdd.req_state(instance, cfg, req)
        for gate in state['gates']:
            status, detail, _ = state['status'][gate]
            if status in ('tampered', 'unauthorized', 'broken-chain'):
                rep.add(ERROR, req, 'approval %s %s: %s' % (gate, status, detail))
            elif status == 'stale' and not state['satisfied'][gate]:
                rep.add(WARN, req, 'approval %s is stale: %s (re-approval needed)' % (gate, detail))
        if instance.path('locks', req + '.json').is_file():
            for p in sdd.lock_problems(instance, req):
                rep.add(ERROR if locked_level == 'fail' else WARN, req, p + ' (PORT-02: QA must re-approve the test gate)',
                        hard=ci and locked_level == 'fail' and configured)
    for record in list_evidence(instance):
        for e in validate_record(record):
            rep.add(ERROR, 'evidence', e + ' (PORT-05)')
    for item in feedback.items(instance):
        for e in feedback.validate(item):
            rep.add(ERROR, 'feedback', e)
    if quick:
        return rep
    for mid, problems in memory.verify(instance, cfg, write=False):
        rep.add(WARN, 'memory', '%s: %s' % (mid, '; '.join(problems)))
    if ci:
        base = base or default_base(instance.root)
        result = scan.scan(instance.root, cfg, 'diff', base)
    else:
        result = scan.scan(instance.root, cfg, 'diff', None)
    for f in result['secrets']:
        rep.add(ERROR if ci else WARN, 'secret-scan', '%s:%s %s fp=%s (SEC-07)' % (f['path'], f['line'], f['rule'], f['fingerprint']),
                hard=ci)
    if cfg.get('secret_scan', {}).get('pii', 'warn') != 'off':
        for f in result['pii']:
            rep.add(ERROR if cfg['secret_scan'].get('pii') == 'fail' else WARN, 'pii', '%s:%s %s' % (f['path'], f['line'], f['rule']))
    for note in result['notes']:
        rep.add(WARN, 'secret-scan', note)
    cov_cfg = cfg.get('coverage', {})
    if cov_cfg.get('report') and (instance.root / cov_cfg['report']).is_file():
        cov = coverage.evaluate(instance.root, cfg, base=base if ci else None)
        if cov['status'] == 'Fail':
            rep.add(ERROR, 'coverage', cov['detail'])
        for f in cov.get('findings', []):
            rep.add(WARN, 'coverage', '%s in %s needs human review' % (f['kind'], f['path']))
    elif cov_cfg.get('report'):
        rep.add(WARN, 'coverage', 'NotRun: %s not found' % cov_cfg['report'])
    state = repomap.status(instance.root, cfg)
    if state != 'fresh':
        if cfg.get('scale', {}).get('commit_map'):
            rep.add(ERROR if ci else WARN, 'map', 'committed repo map is %s; run `ai-sdlc map`' % state)
        elif not ci:
            repomap.build(instance.root, cfg)
    files = changed_files(instance.root, base if ci else None)
    for level, msg in source_change_findings(instance, cfg, files):
        rep.add(level, 'scope', msg)
    if ci:
        for level, msg in authority_findings(instance, cfg, base):
            rep.add(level, 'authority', msg, hard=True)
    bundle = engine.check_bundle()
    for e in bundle:
        rep.add(ERROR, 'engine', e)
    return rep


def _base_config(root, base):
    text = git_out(root, 'show', '%s:.ai-sdlc/project.json' % base) if base else ''
    try:
        return json.loads(text) if text else None
    except json.JSONDecodeError:
        return None


def _signed_ok(root, base, paths, approver, cfg_base):
    signers = [s.lower() for s in (cfg_base.get('approval', {}).get('signers', {}) or {}).get(approver, [])]
    if not signers:
        return False
    out = git_out(root, 'log', '--format=%H%x09%G?%x09%GF%x09%GS%x09%ae', '%s..HEAD' % base, '--', *paths)
    if not out:
        return False
    for line in out.splitlines():
        parts = (line.split('\t') + [''] * 5)[:5]
        _, status, fpr, signer, email = parts
        if status != 'G':
            return False
        if not any(s in (fpr.lower(), signer.lower(), email.lower()) or s in signer.lower() for s in signers):
            return False
    return True


def authority_findings(instance, cfg, base):
    """PORT-08 and install doc section 8: approvals, locks and policy changes need a configured human approver
    (PR review on the head commit, or commits signed by that approver). Approver lists come from the BASE."""
    root = instance.root
    if not base:
        return [(WARN, 'no base revision; approval authority not verified')]
    changed = changed_files(root, base)
    guarded = [f for f in changed if f.startswith(('.ai-sdlc/approvals/', '.ai-sdlc/locks/'))
               or f == '.ai-sdlc/project.json']
    if not guarded:
        return []
    cfg_base = _base_config(root, base)
    head_status = cfg.get('status')
    base_status = (cfg_base or {}).get('status')
    findings = []
    ctx = github.context()
    reviewers = None
    if ctx and ctx.get('pr'):
        try:
            reviewers = github.approving_reviewers(ctx)
        except github.Unavailable as exc:
            findings.append((ERROR, 'cannot read PR reviews: %s' % exc))
    elif ctx and not ctx.get('pr'):
        return [(WARN, 'push event: approvals were reviewed in their PR; branch protection must require PRs')]
    methods = set((cfg_base or cfg).get('approval', {}).get('methods', ['pr_review']))
    bootstrap = base_status != 'configured' and head_status == 'configured'
    if '.ai-sdlc/project.json' in guarded:
        if bootstrap:
            approvers = {a.lower() for key in config.APPROVER_KEYS for a in cfg.get('approvers', {}).get(key, [])}
            ok = False
            for login in (reviewers or set()) & approvers:
                try:
                    if github.permission(ctx, login) in ('admin', 'maintain'):
                        ok = True
                except github.Unavailable as exc:
                    findings.append((ERROR, str(exc)))
            if not ok:
                findings.append((ERROR, 'status -> configured needs approval by a repo admin/maintainer who is a listed '
                                        'approver (install doc section 8)'))
        elif base_status == 'configured':
            approvers = {a.lower() for key in config.APPROVER_KEYS for a in (cfg_base or {}).get('approvers', {}).get(key, [])}
            if not ((reviewers or set()) & approvers):
                findings.append((ERROR, 'project.json changed without approval by a configured approver'))
    if base_status != 'configured' and not bootstrap:
        return findings
    approvers_base = (cfg_base or cfg).get('approvers', {})
    for path in guarded:
        if path == '.ai-sdlc/project.json':
            continue
        m = re.match(r'^\.ai-sdlc/approvals/([^/]+)/([a-z_]+)\.json$', path)
        if m:
            step = m.group(2)
            record = read_json(root / path, None)
            if record is None:
                findings.append((ERROR, 'approval removed: %s' % path))
                continue
            approver = (record.get('approver') or '').lower()
            if approver not in [a.lower() for a in approvers_base.get(step, [])]:
                findings.append((ERROR, '%s: %s is not an approver for %s in the base project.json' % (path, approver, step)))
                continue
        else:
            m = re.match(r'^\.ai-sdlc/locks/([^/]+)\.json$', path)
            record = read_json(root / path, None) or {}
            approver = (record.get('approver') or '').lower()
            if approver not in [a.lower() for a in approvers_base.get('test', [])]:
                findings.append((ERROR, '%s: lock approver %s is not a test approver' % (path, approver or '?')))
                continue
        via_review = 'pr_review' in methods and reviewers is not None and approver in reviewers
        via_signed = 'signed_commit' in methods and _signed_ok(root, base, [path], approver, cfg_base or cfg)
        if not (via_review or via_signed):
            findings.append((ERROR, '%s: no approving PR review on the head commit by %s and no commit signed by them '
                                    '(PORT-08)' % (path, approver)))
    return findings


def touched_reqs(instance, cfg, files):
    reqs = set()
    for f in files:
        m = re.match(r'^\.ai-sdlc/specs/([^/]+)/', f)
        if m:
            reqs.add(m.group(1))
        elif is_source(f, cfg) or is_test(f, cfg):
            reqs.update(owning_reqs(instance, f))
    return sorted(r for r in reqs if sdd.REQ_RE.match(r) and sdd.spec_dir(instance, r).is_dir())


def ci(instance, cfg, base=None, rerun=False, out=print):
    from .evidence import run_command
    base = base if base and set(base) != {'0'} else default_base(instance.root)
    if rerun:
        for key in cfg.get('ci', {}).get('rerun', []) or []:
            if cfg.get('commands', {}).get(key):
                run_command(instance, cfg, key, label='ci', stream=False, out=out)
    rep = check(instance, cfg, ci=True, base=base)
    files = changed_files(instance.root, base) if base else []
    for req in touched_reqs(instance, cfg, files):
        state = sdd.req_state(instance, cfg, req)
        code_changed = any(is_source(f, cfg) and req in owning_reqs(instance, f) for f in files)
        if not state['all_approved']:
            continue
        result = sdd.converge(instance, cfg, req, record_attempt=False, base=base)
        if result['verdict'] != 'ReadyForHumanReview':
            rep.add(ERROR if code_changed else WARN, req, 'converge %s: %s' % (
                result['verdict'], '; '.join(result['problems'] + ['%s %s' % (r['ac'], r['detail'])
                                                                    for r in result['rows'] if r['result'] != 'Pass'])[:600]))
    return rep
