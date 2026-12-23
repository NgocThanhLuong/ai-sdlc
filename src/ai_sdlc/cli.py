"""Command line entry point: `ai-sdlc <command>`. Exit codes: 0 ok, 1 check failed, 2 stopped/usage error."""
import argparse
import json
import os
from pathlib import Path
import sys

from . import SCHEMA_VERSION, __version__, config
from .config import Instance
from .util import AiSdlcError, git_toplevel, read_json


def _utf8_console():
    for stream in (sys.stdout, sys.stderr):
        try:
            stream.reconfigure(encoding='utf-8', errors='replace')
        except (AttributeError, ValueError):
            pass


def _root(args):
    start = Path(getattr(args, 'root', None) or os.getcwd())
    top = git_toplevel(start)
    return (top or start).resolve()


def _instance(args):
    return Instance(_root(args))


def _cfg(instance, draft=True):
    cfg = config.load_project(instance, auto_draft=draft, notify=lambda m: print(m, file=sys.stderr))
    version = str(cfg.get('schema_version', '0'))
    if tuple(int(x) for x in version.split('.') if x.isdigit()) > tuple(int(x) for x in SCHEMA_VERSION.split('.')):
        raise AiSdlcError('Instance schema %s is newer than this CLI (%s); upgrade ai-sdlc' % (version, SCHEMA_VERSION))
    pinned = cfg.get('ai_sdlc_version')
    if pinned and pinned != __version__:
        print('ai-sdlc: warning: project pins %s, this CLI is %s' % (pinned, __version__), file=sys.stderr)
    return config.fill_defaults(cfg)


# ------------------------------------------------------------------ install & maintenance

def cmd_init(args):
    from .install import init_project
    answers = read_json(Path(args.answers), None) if args.answers else None
    if args.answers and answers is None:
        raise AiSdlcError('Cannot read answers file %s' % args.answers)
    code, _ = init_project(_root(args), interactive=not args.non_interactive and sys.stdin.isatty(),
                           answers=answers, allow_dirty=args.allow_dirty, dry_run=args.dry_run, branch=args.branch,
                           create_branch=not args.no_branch)
    return code


def cmd_sync(args):
    from .install import sync
    return sync(_root(args))


def cmd_doctor(args):
    from .doctor import doctor
    instance = _instance(args)
    return doctor(instance, _cfg(instance))


def cmd_upgrade(args):
    from .install import upgrade
    return upgrade(_root(args))


def cmd_uninstall(args):
    from .guard import require_human
    from .install import uninstall
    require_human('uninstall')
    confirm = (lambda q: input(q + ' Type PURGE to confirm: ').strip() == 'PURGE') if args.purge else None
    return uninstall(_root(args), purge=args.purge, confirm=confirm)


def cmd_setup_github(args):
    from .guard import confirm_typed, require_human
    from .github import setup_github
    require_human('setup-github')
    root = _root(args)
    if not args.dry_run:
        setup_github(root, branch=args.branch, dry_run=True)
        confirm_typed('This changes branch protection on GitHub with your own gh login.', 'PROTECT')
    setup_github(root, branch=args.branch, dry_run=args.dry_run)
    if not args.dry_run:
        print('branch protection updated; run `ai-sdlc doctor` to check it')
    return 0


def cmd_hooks(args):
    from .install import hooks_install
    return hooks_install(_root(args))


def cmd_hook(args):
    from . import hooks
    if args.name == 'pre-commit':
        return hooks.pre_commit()
    payload = hooks.read_payload()
    if args.name == 'pre-edit':
        return hooks.pre_edit(payload, tool=args.tool)
    if args.name == 'prompt':
        return hooks.prompt(payload)
    if args.name == 'session-end':
        return hooks.session_end(payload)
    return 2


def cmd_configure(args):
    """Human: mark the configuration approved (status configured). CI verifies the PR review (install doc 8)."""
    from .guard import confirm_typed, require_human
    from .install import sync
    require_human('configure')
    instance = _instance(args)
    cfg = _cfg(instance)
    missing = [g for g in config.GATES if not cfg['approvers'].get(g)]
    if missing:
        raise AiSdlcError('Set approvers for: %s (project.json approvers) first' % ', '.join(missing))
    errors, _ = config.validate_project(dict(cfg, status='configured'))
    if errors:
        raise AiSdlcError('; '.join(errors))
    confirm_typed('Mark .ai-sdlc/project.json as configured. A repo admin/maintainer who is a listed approver must '
                  'approve the PR.', 'configured')
    cfg['status'] = 'configured'
    config.save_project(instance, cfg)
    sync(instance.root)
    print('status: configured; open the PR for review')
    return 0


def cmd_status(args):
    from . import sdd
    from .cowork import list_claims
    instance = _instance(args)
    cfg = _cfg(instance)
    print('ai-sdlc %s · project status: %s · tools: %s' % (__version__, cfg['status'], ', '.join(cfg['tools'])))
    missing = [g for g in config.GATES if not cfg['approvers'].get(g)]
    if missing:
        print('  approvers missing for: ' + ', '.join(missing))
    reqs = [args.req] if args.req else sdd.list_reqs(instance)
    if not reqs:
        print('  no specs yet: `ai-sdlc specify "<title>"`')
    for req in reqs:
        state = sdd.req_state(instance, cfg, req)
        run_state = read_json(sdd.run_state_path(instance, req), {}) or {}
        last = (run_state.get('history') or [{}])[-1].get('verdict', '—')
        print('%s · next gate: %s · converge: %s (%s/%s)' % (req, state['next_gate'] or 'all approved', last,
                                                             run_state.get('attempts', 0), cfg['policy']['max_retry']))
        print(sdd.format_state(state))
    for c in list_claims(instance):
        print('  claim %s %s by %s until %s' % (c['req'], c['task'], c['owner'], c['expires_at']))
    return 0


# ------------------------------------------------------------------ SDD

def cmd_specify(args):
    from . import sdd
    instance = _instance(args)
    _cfg(instance)
    impacts = [i.strip() for i in (args.impact or '').split(',') if i.strip()]
    req, path = sdd.specify(instance, args.title, args.id, impacts)
    print('%s: %s' % (req, path.relative_to(instance.root).as_posix()))
    return 0


def cmd_next(args):
    from . import sdd
    instance = _instance(args)
    step, path, prompt = sdd.next_step(instance, _cfg(instance), args.req)
    print('step: %s%s' % (step, ('  file: ' + path.relative_to(instance.root).as_posix()) if path else ''))
    if prompt:
        print(prompt)
    return 0 if step not in ('blocked',) else 1


def cmd_approve(args):
    from . import sdd
    from .guard import confirm_typed, require_human
    require_human('approve')
    instance = _instance(args)
    cfg = _cfg(instance, draft=False)
    state = sdd.req_state(instance, cfg, args.req)
    print(sdd.format_state(state))
    confirm_typed('Approve gate `%s` of %s as %s. You confirm you read the artifacts.' % (args.step, args.req, args.as_user),
                  args.req)
    record = sdd.approve(instance, cfg, args.req, args.step, args.as_user, note=args.note)
    print('approved %s %s by %s (%s). Commit it and open/update the PR; CI verifies your review (PORT-08).'
          % (args.req, args.step, record['approver'], record['record_sha256'][:12]))
    return 0


def cmd_lock_tests(args):
    from . import sdd
    instance = _instance(args)
    cfg = _cfg(instance)
    if args.check:
        preview = sdd.preview_lock(instance, args.req)
        for row in preview['tests']:
            print('  %-50s %-20s %s%s' % (row['path'], ', '.join(row['acs']), 'ok' if row['exists'] else 'MISSING',
                                          ' SKIP-MARKER' if row['skip_markers'] else ''))
        if preview['uncovered']:
            print('AC without test (PORT-04): ' + ', '.join(preview['uncovered']))
        bad = preview['uncovered'] or any(not r['exists'] or r['skip_markers'] for r in preview['tests']) or not preview['tests']
        return 1 if bad else 0
    from .guard import require_human
    require_human('lock-tests')
    if not args.as_user:
        raise AiSdlcError('--as <test approver> is required')
    if args.as_user.lstrip('@').lower() not in [a.lower() for a in cfg['approvers'].get('test', [])]:
        raise AiSdlcError('%s is not a test approver' % args.as_user)
    record = sdd.write_lock(instance, cfg, args.req, args.as_user.lstrip('@'))
    print('locked %d test file(s) for %s; the test gate must be (re-)approved: `ai-sdlc approve %s test --as ...`'
          % (len(record['tests']), args.req, args.req))
    return 0


def cmd_run(args):
    from .evidence import run_command
    instance = _instance(args)
    cfg = _cfg(instance)
    command = None
    extra = list(getattr(args, 'command_tail', None) or [])
    key = args.key
    if extra:
        command = ' '.join(_quote(x) for x in extra)
        if key and key not in cfg['commands']:
            raise AiSdlcError('Unknown command key %r' % key)
    elif not key:
        raise AiSdlcError('Give a command key (unit, integration, build, security, format) or `-- <command>`')
    record = run_command(instance, cfg, key, command=command, label=args.label, req=args.req,
                         secret_names=args.secret or ())
    return 0 if record['status'] == 'Pass' else 1


def _quote(arg):
    import subprocess
    return subprocess.list2cmdline([arg]) if os.name == 'nt' else __import__('shlex').quote(arg)


def cmd_evidence(args):
    from .evidence import list_evidence, validate_record, verify_raw
    instance = _instance(args)
    records = list_evidence(instance)
    if args.action == 'show':
        rec = next((r for r in records if r['id'] == args.id), None)
        if not rec:
            raise AiSdlcError('No evidence %s' % args.id)
        print(json.dumps({k: v for k, v in rec.items() if k != 'junit'}, ensure_ascii=False, indent=2))
        return 0
    bad = 0
    for r in records[-args.limit:] if args.action == 'list' else records:
        errors = validate_record(r)
        raw = verify_raw(instance, r)
        bad += bool(errors) or raw is False
        print('%s  %-4s exit=%-3s %-12s %s%s' % (r['id'], r['status'], r['exit_code'], r.get('command_key') or '-',
                                                r.get('started_at'), '' if not errors and raw is not False else
                                                '  INVALID: ' + '; '.join(errors + (['raw log hash mismatch'] if raw is False else []))))
    return 1 if bad else 0


def cmd_diff_scope(args):
    from . import sdd
    instance = _instance(args)
    _cfg(instance)
    result = sdd.diff_scope(instance, args.req, base=args.base)
    print('%s scope: %s' % (args.req, ', '.join(result['patterns']) or '(none)'))
    for f in result['outside']:
        print('  OUT  ' + f)
    if result['no_tasks']:
        print('  tasks.md declares no tasks with Scope')
    records = [f for f in result['inside'] if f.startswith('.ai-sdlc/')]
    print('diff-scope: %s (%d code/test inside, %d ai-sdlc records, %d outside)' % (
        'PASS' if result['ok'] else 'FAIL', len(result['inside']) - len(records), len(records),
        len(result['outside'])))
    return 0 if result['ok'] else 1


def cmd_converge(args):
    from . import sdd
    instance = _instance(args)
    cfg = _cfg(instance)
    result = sdd.converge(instance, cfg, args.req, record_attempt=not args.no_record, base=args.base)
    print(sdd.format_converge(result))
    if result['verdict'] == 'Blocked':
        from . import feedback
        feedback.add(instance, 'Converge Blocked for %s: %s' % (args.req, '; '.join(result['problems'])[:300]),
                     category='process-violation' if any('locked' in p for p in result['problems']) else 'wrong-output',
                     source='system', req=args.req, severity='medium')
    return 0 if result['verdict'] == 'ReadyForHumanReview' else 1


def cmd_check(args):
    from .checks import check
    instance = _instance(args)
    cfg = _cfg(instance)
    rep = check(instance, cfg, ci=args.ci, base=args.base, quick=args.quick)
    print(rep.format('ai-sdlc check%s' % (' --ci' if args.ci else '')))
    return 1 if rep.errors else 0


def cmd_ci(args):
    from .checks import ci
    instance = _instance(args)
    cfg = _cfg(instance, draft=True)
    rep = ci(instance, cfg, base=args.base, rerun=args.rerun)
    print(rep.format('ai-sdlc ci'))
    return 1 if rep.errors else 0


# ------------------------------------------------------------------ credentials, scans, coverage

def cmd_secret(args):
    from . import secrets
    instance = _instance(args)
    _cfg(instance)
    if args.action == 'set':
        if args.value is not None:
            raise AiSdlcError('Values are never accepted as arguments (SEC-02); you will be prompted')
        secrets.set_secret(instance, args.name, args.kind, args.env, args.allow, args.owner, backend=args.backend,
                           value_reader=(lambda: '') if args.backend == 'env' else None)
        print('stored reference %s (%s); value is encrypted in %s' % (args.name, args.kind, secrets.ENC_FILE)
              if args.backend == 'sops' else 'registered %s (read from $%s at run time)' % (args.name, args.env))
        return 0
    for row in secrets.list_secrets(instance):
        print('  %-20s %-5s %-5s %-20s rotate_by %s  %s' % row)
    return 0


def cmd_scan(args):
    from .scan import format_scan, scan
    instance = _instance(args)
    cfg = _cfg(instance)
    mode = 'staged' if args.staged else 'all' if args.all else 'history' if args.history else 'diff'
    result = scan(instance.root, cfg, mode, args.base)
    print(format_scan(result))
    if args.report_only:
        return 0
    return 1 if result['secrets'] or (cfg['secret_scan'].get('pii') == 'fail' and result['pii']) else 0


def cmd_coverage(args):
    from .coverage import evaluate, format_result, save_baseline
    instance = _instance(args)
    cfg = _cfg(instance)
    result = evaluate(instance.root, cfg, report=args.report, fmt=args.format, base=args.base)
    print(format_result(result))
    if args.save_baseline and result.get('total') is not None:
        save_baseline(instance.root, result)
        print('baseline saved: %.2f%%' % result['total'])
    return 0 if result['status'] in ('Pass', 'NeedsReview') else 1


def cmd_map(args):
    from . import repomap
    instance = _instance(args)
    cfg = _cfg(instance)
    if args.check:
        state = repomap.status(instance.root, cfg)
        print('repo map: %s' % state)
        return 0 if state == 'fresh' or args.report_only else 1
    data = repomap.build(instance.root, cfg)
    print('repo map: %d component(s) -> .ai-sdlc/map/' % len(data['components']))
    return 0


# ------------------------------------------------------------------ memory, cowork, feedback

def cmd_memory(args):
    from . import memory
    instance = _instance(args)
    cfg = _cfg(instance)
    if args.action == 'propose':
        body = Path(args.body_file).read_text(encoding='utf-8') if args.body_file else (args.body or '')
        refs = [r.strip() for r in (args.refs or '').split(',') if r.strip()]
        from .guard import agent_environment
        path, meta = memory.propose(instance, cfg, args.summary, args.type, body, args.scope or 'project', refs,
                                    args.source, args.by or agent_environment() or 'human')
        print('proposed %s: %s (status proposed; a person approves it in the PR)' % (meta['id'], path.name))
        return 0
    if args.action == 'import':
        from .guard import require_human
        require_human('memory import')  # personal memory may hold private notes; a person runs and reviews it
        found = memory.import_candidates(args.source_tool, args.path, instance.root)
        report = memory.import_memory(instance, cfg, args.source_tool, found, dry_run=args.dry_run)
        for source, mid, summary in report['proposed']:
            print('  %s %s: %s' % ('would propose' if args.dry_run else 'proposed ' + mid, source, summary))
        for source, why in report['skipped']:
            print('  skipped %s: %s' % (source, why))
        print('memory import: %d proposed, %d skipped (status proposed; approve in the PR)' % (
            len(report['proposed']), len(report['skipped'])))
        return 0
    if args.action == 'list':
        for _, meta, _ in memory.records(instance):
            print('  %s %-9s %-10s %s' % (meta.get('id'), meta.get('status'), meta.get('type'), meta.get('summary')))
        return 0
    if args.action == 'verify':
        findings = memory.verify(instance, cfg, write=not args.report_only)
        for mid, problems in findings:
            print('  %s: %s' % (mid, '; '.join(problems)))
        print('memory verify: %d finding(s)' % len(findings))
        return 0 if args.report_only or not findings else 1
    count = memory.build_index(instance)
    print('INDEX.md: %d active memories' % count)
    return 0


def cmd_task(args):
    from . import cowork
    from .guard import agent_environment
    instance = _instance(args)
    cfg = _cfg(instance)
    if args.action == 'claim':
        tool = agent_environment()
        record, overlap = cowork.claim(instance, cfg, args.req, args.task, args.by, is_agent=bool(args.agent or tool),
                                       tool=tool)
        print('claimed %s %s for %s until %s' % (args.req, args.task, record['owner'], record['expires_at']))
        for o in overlap:
            print('  warning: overlapping scope with ' + o)
        if cfg['cowork'].get('draft_pr_as_claim'):
            print('  team claim: open a draft PR whose title contains %s %s' % (args.req, args.task))
        return 0
    ok = cowork.release(instance, args.req, args.task, args.by)
    print('released' if ok else 'no claim')
    return 0


def cmd_claims(args):
    from . import cowork
    instance = _instance(args)
    for c in cowork.list_claims(instance, include_expired=True):
        print('  %s %s %-15s until %s%s  scope: %s' % (c['req'], c['task'], c['owner'], c['expires_at'],
                                                     ' (expired)' if c['expired'] else '', ', '.join(c['scope'])))
    remote = cowork.remote_claims(instance)
    if remote is None:
        print('  (open PRs not read: `gh` unavailable or not signed in)')
    for pr in remote or []:
        print('  PR #%s %s%s by %s: %s' % (pr['number'], 'draft ' if pr['draft'] else '', ' '.join(pr['ids']),
                                          pr['author'], pr['title']))
    return 0


def cmd_handoff(args):
    from .cowork import handoff
    instance = _instance(args)
    path = handoff(instance, _cfg(instance), args.req, args.reason)
    print(path.relative_to(instance.root).as_posix())
    return 0


def cmd_resume(args):
    from .cowork import resume
    instance = _instance(args)
    print(resume(instance, _cfg(instance), args.req))
    return 0


def cmd_feedback(args):
    from . import feedback
    instance = _instance(args)
    _cfg(instance)
    if args.action == 'add':
        rec = feedback.add(instance, args.summary, args.category, args.source, args.quote, args.req, args.run,
                           args.severity, args.scope)
        print('recorded %s' % rec['id'])
        return 0
    if args.action == 'list':
        for item in feedback.items(instance):
            if args.status and item.get('status') != args.status:
                continue
            print('  %s %-9s %-8s %-25s %s' % (item['id'], item['status'], item['severity'], item['category'], item['summary']))
        return 0
    if args.action == 'promote':
        rec = next((i for i in feedback.items(instance) if i['id'] == args.id), None)
        if not rec:
            raise AiSdlcError('No feedback %s' % args.id)
        print(feedback.promote_draft(rec))
        print('\n(Draft only. Review it and send it yourself; ai-sdlc does not send anything.)')
        return 0
    rec = feedback.update(instance, args.id, status=args.status, reviewed_by=args.reviewed_by,
                          fix_refs=args.fix or (), regression_refs=args.regression or (), reason=args.reason,
                          review_on=args.review_on)
    print('%s -> %s' % (rec['id'], rec['status']))
    return 0


# ------------------------------------------------------------------ optimize, telemetry, skills, kiro, dev

def cmd_optimize(args):
    from .detect import detect
    from .install import Prompter
    from .optimize import run
    instance = _instance(args)
    cfg = _cfg(instance)
    result = run(instance, cfg, Prompter(sys.stdin.isatty() and not args.non_interactive), detect(instance.root))
    for group, comp, status, detail in result['items']:
        print('  %-14s %-28s %s' % (status, comp, detail))
    print('report: .ai-sdlc/reports/optimize.md')
    return 1 if result['summary']['failed'] else 0


def cmd_telemetry(args):
    from .telemetry import export
    instance = _instance(args)
    count, payload = export(instance, _cfg(instance), dry_run=args.dry_run)
    if args.dry_run:
        print(json.dumps(payload, indent=2)[:4000])
    print('telemetry: %d event(s) %s' % (count, 'prepared' if args.dry_run else 'sent'))
    return 0


def cmd_skills(args):
    from . import skills
    instance = _instance(args)
    cfg = _cfg(instance)
    if args.action == 'pin':
        from .guard import require_human
        require_human('skills pin')
        entry = skills.pin(instance, cfg, args.id, args.source, args.path, args.file, args.approved_by)
        config.save_project(instance, cfg)
        print('pinned %s sha256 %s' % (entry['id'], entry['sha256'][:12]))
        return 0
    errors = skills.external_skill_errors(instance, cfg)
    for e in errors:
        print('  FAIL ' + e)
    print('external skills: %s' % ('FAIL' if errors else 'PASS'))
    return 1 if errors else 0


def cmd_check_definitions(args):
    from .skills import check_definitions
    errors = check_definitions()
    for e in errors:
        print('  FAIL ' + e)
    print('check-definitions: %s' % ('FAIL' if errors else 'PASS'))
    return 1 if errors else 0


def cmd_check_docs(args):
    from .skills import check_docs
    instance = _instance(args)
    cfg = _cfg(instance)
    paths = args.paths
    if not paths:
        paths = [p.relative_to(instance.root).as_posix() for p in instance.path('specs').rglob('*.md')] \
            if instance.path('specs').is_dir() else []
    errors, warnings = check_docs(instance.root, paths, cfg.get('docs', {}).get('glossary'))
    for e in errors:
        print('  FAIL ' + e)
    for w in warnings:
        print('  warn ' + w)
    print('check-docs: %s (%d files)' % ('FAIL' if errors else 'PASS', len(paths)))
    return 1 if errors else 0


def cmd_import_kiro(args):
    from .kiro import import_spec
    instance = _instance(args)
    _cfg(instance)
    req, written = import_spec(instance, args.name, args.id)
    print('%s: imported %s as drafts' % (req, ', '.join(written)))
    return 0


def cmd_dev(args):
    from . import engine
    if args.action == 'bundle':
        count = engine.bundle()
        print('engine bundle: %d files -> %s' % (count, engine.BUNDLE_DIR))
        return 0
    errors = engine.check_bundle()
    for e in errors:
        print('  FAIL ' + e)
    print('engine bundle: %s' % ('FAIL' if errors else 'PASS'))
    return 1 if errors else 0


def cmd_version(args):
    print('ai-sdlc %s (instance schema %s)' % (__version__, SCHEMA_VERSION))
    return 0


# ------------------------------------------------------------------ parser

def build_parser():
    p = argparse.ArgumentParser(prog='ai-sdlc', description='Portable AI SDLC: SDD with human gates for any AI coding tool.')
    p.add_argument('--root', help='project directory (default: git top level of the current directory)')
    sub = p.add_subparsers(dest='command', metavar='<command>')

    def add(name, func, help_text, aliases=()):
        sp = sub.add_parser(name, help=help_text, aliases=list(aliases))
        sp.set_defaults(func=func)
        return sp

    sp = add('init', cmd_init, 'install or repair ai-sdlc in this repository')
    sp.add_argument('--non-interactive', action='store_true')
    sp.add_argument('--answers', help='JSON file with answers (never invents approvers or permissions)')
    sp.add_argument('--allow-dirty', action='store_true')
    sp.add_argument('--dry-run', action='store_true')
    sp.add_argument('--branch', default='ai-sdlc/init')
    sp.add_argument('--no-branch', action='store_true', help='stay on the current branch')
    add('sync', cmd_sync, 'regenerate managed files from project.json and the engine')
    add('doctor', cmd_doctor, 'check the installation')
    add('upgrade', cmd_upgrade, 'migrate the instance to this CLI version')
    sp = add('uninstall', cmd_uninstall, 'remove generated files (human only)')
    sp.add_argument('--purge', action='store_true')
    sp = add('setup-github', cmd_setup_github, 'turn on branch protection with gh (repository admin, human only)')
    sp.add_argument('--branch')
    sp.add_argument('--dry-run', action='store_true')
    sp = add('hooks', cmd_hooks, 'install the git pre-commit hook for this clone')
    sp.add_argument('action', choices=['install'])
    sp = add('hook', cmd_hook, 'hook entry point used by git and AI tools')
    sp.add_argument('name', choices=['pre-commit', 'pre-edit', 'prompt', 'session-end'])
    sp.add_argument('--tool', default='claude')
    add('configure', cmd_configure, 'mark the configuration approved (human only)')
    sp = add('status', cmd_status, 'project and requirement status')
    sp.add_argument('req', nargs='?')

    sp = add('specify', cmd_specify, 'start a requirement (creates specs/<REQ>/spec.md)')
    sp.add_argument('title')
    sp.add_argument('--id')
    sp.add_argument('--impact', help='comma-separated impact types from the catalog')
    sp = add('next', cmd_next, 'create the next SDD artifact and print what to do')
    sp.add_argument('req')
    sp = add('approve', cmd_approve, 'record a human gate approval (human only)')
    sp.add_argument('req')
    sp.add_argument('step', choices=['specify', 'clarify', 'checklist', 'plan', 'plan_uiux', 'test'])
    sp.add_argument('--as', dest='as_user', required=True, help='your account as listed in project.json approvers')
    sp.add_argument('--note')
    sp = add('lock-tests', cmd_lock_tests, 'preview (--check) or write the test lock (human only)')
    sp.add_argument('req')
    sp.add_argument('--check', action='store_true')
    sp.add_argument('--as', dest='as_user')
    sp = add('run', cmd_run, 'run a project command and record evidence', aliases=['run-evidence'])
    sp.add_argument('key', nargs='?')
    sp.add_argument('--secret', action='append', help='credential name to inject (repeatable)')
    sp.add_argument('--req')
    sp.add_argument('--label')
    sp = add('evidence', cmd_evidence, 'list, show or verify evidence records')
    sp.add_argument('action', choices=['list', 'show', 'verify'])
    sp.add_argument('id', nargs='?')
    sp.add_argument('--limit', type=int, default=20)
    sp = add('diff-scope', cmd_diff_scope, 'compare changed files with the task scopes of a requirement')
    sp.add_argument('req')
    sp.add_argument('--base')
    sp = add('converge', cmd_converge, 'AC -> locked test -> Pass evidence matrix')
    sp.add_argument('req')
    sp.add_argument('--base')
    sp.add_argument('--no-record', action='store_true', help='do not count this as a converge attempt')
    sp = add('check', cmd_check, 'policy checks (local; --ci for the server gate rules)')
    sp.add_argument('--ci', action='store_true')
    sp.add_argument('--base')
    sp.add_argument('--quick', action='store_true')
    sp = add('ci', cmd_ci, 'CI gate: check --ci, approval authority and converge for touched requirements')
    sp.add_argument('--base')
    sp.add_argument('--rerun', action='store_true', help='re-run ci.rerun commands to produce fresh evidence')

    sp = add('secret', cmd_secret, 'credential references (values are typed at a hidden prompt)')
    sp.add_argument('action', choices=['set', 'list'])
    sp.add_argument('name', nargs='?')
    sp.add_argument('--kind', choices=['test', 'dev', 'prod'], default='test')
    sp.add_argument('--env', help='environment variable name for the command')
    sp.add_argument('--allow', action='append', help='command allowed to receive it (repeatable)')
    sp.add_argument('--owner')
    sp.add_argument('--backend', choices=['sops', 'env'], default='sops')
    sp.add_argument('--value', help=argparse.SUPPRESS)
    sp = add('scan', cmd_scan, 'secret and PII scan (no network verification)')
    sp.add_argument('--staged', action='store_true')
    sp.add_argument('--all', action='store_true')
    sp.add_argument('--history', action='store_true')
    sp.add_argument('--base')
    sp.add_argument('--report-only', action='store_true')
    sp = add('coverage', cmd_coverage, 'changed-line and total coverage from an existing report')
    sp.add_argument('--report')
    sp.add_argument('--format', choices=['cobertura', 'jacoco', 'lcov', 'go'])
    sp.add_argument('--base')
    sp.add_argument('--save-baseline', action='store_true')
    sp = add('map', cmd_map, 'build or check the repo map')
    sp.add_argument('--check', action='store_true')
    sp.add_argument('--report-only', action='store_true')

    sp = add('memory', cmd_memory, 'project memory: propose, list, verify, index')
    sp.add_argument('action', choices=['propose', 'list', 'verify', 'index', 'import'])
    sp.add_argument('--from', dest='source_tool', default='claude',
                    choices=['claude', 'codex', 'cursor', 'copilot', 'kiro', 'file'])
    sp.add_argument('--path', help='memory file or folder to import (required except for --from claude)')
    sp.add_argument('--dry-run', action='store_true')
    sp.add_argument('--summary')
    sp.add_argument('--type', default='fact')
    sp.add_argument('--body')
    sp.add_argument('--body-file')
    sp.add_argument('--scope')
    sp.add_argument('--refs')
    sp.add_argument('--source')
    sp.add_argument('--by')
    sp.add_argument('--report-only', action='store_true')
    sp = add('task', cmd_task, 'claim or release a task')
    sp.add_argument('action', choices=['claim', 'release'])
    sp.add_argument('req')
    sp.add_argument('task')
    sp.add_argument('--by', required=True)
    sp.add_argument('--agent', action='store_true')
    add('claims', cmd_claims, 'local claims and open PRs')
    sp = add('handoff', cmd_handoff, 'write specs/<REQ>/handoff.md')
    sp.add_argument('req')
    sp.add_argument('--reason')
    sp = add('resume', cmd_resume, 'print a context pack to continue a requirement')
    sp.add_argument('req')
    sp = add('feedback', cmd_feedback, 'feedback ledger')
    sp.add_argument('action', choices=['add', 'list', 'update', 'promote'])
    sp.add_argument('summary_or_id', nargs='?')
    sp.add_argument('--category', default='suggestion')
    sp.add_argument('--source', default='user')
    sp.add_argument('--quote')
    sp.add_argument('--req')
    sp.add_argument('--run')
    sp.add_argument('--severity', default='medium')
    sp.add_argument('--scope', default='project')
    sp.add_argument('--status')
    sp.add_argument('--reviewed-by')
    sp.add_argument('--fix', action='append')
    sp.add_argument('--regression', action='append')
    sp.add_argument('--reason')
    sp.add_argument('--review-on')

    sp = add('optimize', cmd_optimize, 'context, memory, map and telemetry optimisation')
    sp.add_argument('--non-interactive', action='store_true')
    sp = add('telemetry', cmd_telemetry, 'export workflow events to the local OTLP collector')
    sp.add_argument('action', choices=['export'])
    sp.add_argument('--dry-run', action='store_true')
    sp = add('skills', cmd_skills, 'external skills: pin (human) or check')
    sp.add_argument('action', choices=['pin', 'check'])
    sp.add_argument('--id')
    sp.add_argument('--source')
    sp.add_argument('--path')
    sp.add_argument('--file')
    sp.add_argument('--approved-by')
    add('check-definitions', cmd_check_definitions, 'validate sub-agent definitions')
    sp = add('check-docs', cmd_check_docs, 'deterministic documentation checks')
    sp.add_argument('paths', nargs='*')
    sp = add('import-kiro', cmd_import_kiro, 'import a Kiro spec as SDD drafts')
    sp.add_argument('name')
    sp.add_argument('--id')
    sp = add('dev', cmd_dev, 'engine maintenance (source checkout only)')
    sp.add_argument('action', choices=['bundle', 'check-bundle'])
    add('version', cmd_version, 'print version')
    return p


def main(argv=None):
    _utf8_console()
    parser = build_parser()
    argv = list(sys.argv[1:] if argv is None else argv)
    tail = None
    verb = next((a for a in argv if a in ('run', 'run-evidence')), None)
    if verb and '--' in argv and argv.index('--') > argv.index(verb):
        cut = argv.index('--')
        argv, tail = argv[:cut], argv[cut + 1:]
    args = parser.parse_args(argv)
    if tail is not None:
        args.command_tail = tail
    if getattr(args, 'command', None) == 'feedback':
        args.summary = args.id = args.summary_or_id
    if not getattr(args, 'func', None):
        parser.print_help()
        return 2
    try:
        return args.func(args) or 0
    except AiSdlcError as exc:
        print('ai-sdlc: %s' % exc, file=sys.stderr)
        return 2
    except KeyboardInterrupt:
        print('ai-sdlc: interrupted', file=sys.stderr)
        return 130
