"""`init`, `sync`, `hooks install`, `upgrade`, `uninstall` (docs/design/ai-sdlc-install.md)."""
import os
from pathlib import Path
import re
import shutil
import stat

from . import SCHEMA_VERSION, __version__, config, engine, render
from .config import INSTANCE_DIRS, Instance
from .detect import detect
from .util import (AiSdlcError, current_branch, git, git_out, is_git_repo, now_iso, read_json, read_text,
                   replace_block, working_tree_dirty, write_json, write_text)

STEPS = ('preflight', 'detect', 'survey', 'questions', 'generate', 'optimize', 'doctor')


class Prompter:
    """Interactive questions; non-interactive mode or an answers file never invents people or permissions."""

    def __init__(self, interactive, answers=None, out=print):
        self.interactive = interactive
        self.answers = answers or {}
        self.out = out

    def ask(self, key, question, default=''):
        if key in self.answers:
            return self.answers[key]
        if not self.interactive:
            return default
        shown = (' [%s]' % default) if default not in ('', None) else ''
        try:
            value = input('%s%s: ' % (question, shown)).strip()
        except EOFError:
            return default
        return value if value else default

    def yes(self, key, question, default=False):
        if key in self.answers:
            return bool(self.answers[key])
        if not self.interactive:
            return default
        value = self.ask(key, question + (' (Y/n)' if default else ' (y/N)'), '')
        if not value:
            return default
        return value.lower() in ('y', 'yes', 'c', 'co', 'có')


class Journal:
    def __init__(self, instance):
        self.instance = instance
        self.data = read_json(instance.journal_file, None) or {'started_at': now_iso(), 'steps': {}}

    def done(self, step):
        return self.data['steps'].get(step, {}).get('status') == 'done'

    def mark(self, step, status='done', detail=None):
        self.data['steps'][step] = {'status': status, 'at': now_iso(), 'detail': detail}
        write_json(self.instance.journal_file, self.data)

    def clear(self):
        if self.instance.journal_file.exists():
            self.instance.journal_file.unlink()


def preflight(root, allow_dirty=False, branch='ai-sdlc/init', create_branch=True, dry_run=False):
    root = Path(root)
    if not is_git_repo(root):
        _stop('Not a git repository: %s' % root)
    instance = Instance(root)
    if instance.exists():
        cfg = read_json(instance.project_file, {})
        version = str(cfg.get('schema_version', '0'))
        if _ver(version) > _ver(SCHEMA_VERSION):
            _stop('Instance schema %s is newer than this CLI (%s); upgrade ai-sdlc' % (version, SCHEMA_VERSION))
    if working_tree_dirty(root) and not allow_dirty and not dry_run:
        dirty = [l for l in git_out(root, 'status', '--porcelain').splitlines()
                 if not l[3:].startswith('.ai-sdlc/.init-journal')]
        if dirty:
            _stop('Working tree has uncommitted changes; commit or stash them, or pass --allow-dirty')
    created = False
    if create_branch and not dry_run and git_out(root, 'rev-parse', '--verify', 'HEAD'):
        here = current_branch(root)
        if here != branch:
            exists = git(root, 'rev-parse', '--verify', '--quiet', branch).returncode == 0
            result = git(root, 'checkout', branch) if exists else git(root, 'checkout', '-b', branch)
            if result.returncode != 0:
                _stop('Cannot switch to branch %s: %s' % (branch, result.stderr.strip()))
            created = not exists
    return {'repair': instance.exists(), 'branch_created': created}


class PreflightStop(AiSdlcError):
    pass


def _stop(message):
    raise PreflightStop(message)


def _ver(value):
    return tuple(int(x) for x in str(value).split('.') if x.isdigit())


def parse_list(value):
    if isinstance(value, list):
        return [v.strip().lstrip('@') for v in value if str(v).strip()]
    return [v.strip().lstrip('@') for v in str(value or '').replace(';', ',').split(',') if v.strip()]


def ask_questions(cfg, det, prompter, repair):
    """Fill approvers, permissions, commands, tools; repair mode keeps values a human already set."""
    for gate, label in (('specify', 'PO duyệt Specify'), ('clarify', 'PO duyệt Clarify'),
                        ('checklist', 'QA duyệt Checklist'), ('plan', 'Tech lead duyệt Plan'),
                        ('plan_uiux', 'UI/UX owner (Plan khi có impact ui)'), ('test', 'QA duyệt và khóa Test'),
                        ('release', 'Release')):
        if repair and cfg['approvers'].get(gate):
            continue
        cfg['approvers'][gate] = parse_list(prompter.ask('approvers.' + gate,
                                                         '%s — tài khoản GitHub, cách nhau bởi dấu phẩy' % label, ''))
    if not repair:
        for perm in ('push', 'create_pr', 'merge', 'deploy_prod'):
            if perm == 'deploy_prod':
                cfg['permissions'][perm] = False
                continue
            cfg['permissions'][perm] = prompter.yes('permissions.' + perm, 'Cho AI quyền %s?' % perm, False)
    for key in ('build', 'unit', 'integration', 'security', 'format'):
        if repair and cfg['commands'].get(key):
            continue
        detected = det.get('commands', {}).get(key)
        answer = prompter.ask('commands.' + key, 'Lệnh %s (Enter = giữ, "-" = để trống)' % key, detected or '')
        cfg['commands'][key] = None if answer in ('-', '', None) else answer
    tools = prompter.ask('tools', 'Tool AI dùng (claude,cursor,codex,copilot,kiro)',
                         ','.join(cfg.get('tools') or det.get('tools') or config.TOOLS))
    cfg['tools'] = [t for t in parse_list(tools) if t in config.TOOLS] or list(config.TOOLS)
    retry = prompter.ask('policy.max_retry', 'Số vòng Converge tối đa', str(cfg['policy'].get('max_retry', 2)))
    try:
        cfg['policy']['max_retry'] = max(0, int(retry))
    except ValueError:
        pass
    keys = parse_list(prompter.ask('age_public_keys', 'Khóa công khai age của người được giải mã credential '
                                   '(mỗi người tự chạy age-keygen; Enter để sau)', ''))
    return {'age_public_keys': keys, 'baseline': prompter.yes('baseline_tests', 'Chạy test nền một lần (chạy code của project)?', False),
            'commit': prompter.yes('commit', 'Commit các file lên nhánh cài đặt?', False)}


def ensure_dirs(instance):
    for name in INSTANCE_DIRS:
        d = instance.path(name)
        d.mkdir(parents=True, exist_ok=True)
        keep = d / '.gitkeep'
        if not any(d.iterdir()):
            write_text(keep, '')


AGE_RECIPIENT = re.compile(r'^age1[0-9a-z]{58,}$')  # X25519 (62 chars) and post-quantum age1pq1... (age 1.4)


def write_sops_config(instance, keys):
    if not keys:
        return False
    if any(k.upper().startswith('AGE-SECRET-KEY') for k in keys):
        raise AiSdlcError('That is an age SECRET key. Give only public keys (age1...); keep the secret key private '
                          'and treat the pasted one as exposed.')
    bad = [k for k in keys if not AGE_RECIPIENT.match(k)]
    if bad:
        raise AiSdlcError('Not an age public key: %s' % ', '.join(k[:12] + '…' for k in bad))
    path = instance.root / '.sops.yaml'
    if path.exists():
        return False
    # [/\\] so the rule matches on Windows too, where sops sees backslash paths.
    write_text(path, 'creation_rules:\n  - path_regex: \\.ai-sdlc[/\\\\]secrets\\.enc\\.yaml$\n    age: >-\n      %s\n'
               % ',\n      '.join(keys))
    return True


def init_project(root, interactive=True, answers=None, allow_dirty=False, dry_run=False, branch='ai-sdlc/init',
                 create_branch=True, out=print, run_baseline=None):
    """Run the whole init flow. Returns (exit_code, report)."""
    from . import doctor, optimize
    root = Path(root).resolve()
    instance = Instance(root)
    prompter = Prompter(interactive, answers, out)
    try:
        pre = preflight(root, allow_dirty=allow_dirty, branch=branch, create_branch=create_branch, dry_run=dry_run)
    except PreflightStop as exc:
        out('STOP: ' + str(exc))
        return 2, None
    journal = None if dry_run else Journal(instance)
    det = detect(root)
    if dry_run:
        cfg = config.fill_defaults(instance.load()) if instance.exists() else config.default_project(det)
        specs = render.render(cfg, instance)
        out('Dry run: no files will be written.')
        out('Mode: %s; profiles: %s; components: %d; tools: %s' % (
            'repair' if pre['repair'] else ('brownfield' if det['has_code'] else 'greenfield'),
            ', '.join(cfg['profiles']) or 'none', len(cfg['components']), ', '.join(cfg['tools'])))
        for path, action in render.apply(instance, specs, dry_run=True):
            out('  %-17s %s' % (action, path))
        out('Questions: approvers for 5 gates + release + UI/UX, AI permissions, commands, tools, max_retry, '
            'age public keys, baseline test run, commit.')
        return 0, None
    if journal.data['steps'] and not prompter.yes('resume', 'Tiếp tục lần init trước bị dừng?', True):
        journal.clear()
        journal = Journal(instance)
    journal.mark('preflight')
    journal.mark('detect', detail={'profiles': det['profiles'], 'components': len(det['components'])})
    if det['has_code'] and not journal.done('survey'):
        from .survey import survey
        stats = survey(root, det, instance.path('survey'))
        journal.mark('survey', detail=stats)
    if pre['repair']:
        cfg = config.fill_defaults(instance.load())
        if cfg.get('schema_version') != SCHEMA_VERSION:
            out('STOP: project.json schema %s; run `ai-sdlc upgrade`' % cfg.get('schema_version'))
            return 2, None
    else:
        cfg = config.default_project(det)
    extra = ask_questions(cfg, det, prompter, pre['repair'])
    journal.mark('questions')
    instance.dir.mkdir(parents=True, exist_ok=True)
    if not pre['repair'] or not instance.exists():
        config.save_project(instance, cfg)
    else:
        config.save_project(instance, cfg)
    ensure_dirs(instance)
    actions = render.apply(instance, render.render(cfg, instance))
    write_sops_config(instance, extra['age_public_keys'])
    journal.mark('generate', detail={'files': len(actions)})
    if extra['baseline'] and (run_baseline is None or run_baseline):
        from .evidence import run_command
        if cfg['commands'].get('unit'):
            run_command(instance, cfg, 'unit', label='baseline')
    opt = optimize.run(instance, cfg, prompter, det)
    journal.mark('optimize', detail=opt.get('summary'))
    report = doctor.install_report(instance, cfg, det, actions, opt)
    journal.mark('doctor', detail={'failed': report['failed']})
    doctor.write_install_report(instance, report)
    out(doctor.format_report(report))
    if report['failed'] == 0:
        journal.clear()
        if extra['commit']:
            git(root, 'add', '-A')
            git(root, 'commit', '-m', 'chore: install ai-sdlc %s' % __version__)
    return (1 if report['failed'] else 0), report


def sync(root, out=print):
    instance = Instance(root)
    cfg = config.load_project(instance, notify=out)
    cfg = config.fill_defaults(cfg)
    ensure_dirs(instance)
    actions = render.apply(instance, render.render(cfg, instance))
    changed = [a for a in actions if a[1] not in ('unchanged', 'kept')]
    for path, action in changed:
        out('%-17s %s' % (action, path))
    out('sync: %d files changed' % len(changed))
    return 0


def hooks_install(root, out=print):
    root = Path(root)
    instance = Instance(root)
    hook = instance.path('hooks', 'pre-commit')
    if not hook.exists():
        out('No .ai-sdlc/hooks/pre-commit; run `ai-sdlc sync` first')
        return 1
    mode = os.stat(hook).st_mode
    os.chmod(hook, mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)
    manager = detect(root)['hook_manager']
    line = 'python .ai-sdlc/hooks/pre-commit'
    if manager == 'pre-commit':
        path = root / '.pre-commit-config.yaml'
        text = read_text(path, '')
        block = ('# ai-sdlc:begin\n  - repo: local\n    hooks:\n      - id: ai-sdlc\n        name: ai-sdlc\n'
                 '        entry: python .ai-sdlc/hooks/pre-commit\n        language: system\n'
                 '        pass_filenames: false\n# ai-sdlc:end\n')
        if 'id: ai-sdlc' not in text:
            if 'repos:' not in text:
                text = 'repos:\n' + text
            write_text(path, text.rstrip('\n') + '\n' + block)
        out('Added ai-sdlc to .pre-commit-config.yaml (run `pre-commit install` if not yet done)')
    elif manager == 'husky':
        path = root / '.husky' / 'pre-commit'
        text = read_text(path, '#!/usr/bin/env sh\n')
        write_text(path, replace_block(text, path, line))
        out('Added ai-sdlc to .husky/pre-commit')
    elif manager == 'lefthook':
        name = 'lefthook.yml' if (root / 'lefthook.yml').exists() else 'lefthook.yaml'
        path = root / name
        text = read_text(path, '')
        if 'ai-sdlc' not in text:
            if 'pre-commit:' not in text:
                text += '\npre-commit:\n  commands:\n'
            text = text.replace('pre-commit:\n  commands:\n',
                                'pre-commit:\n  commands:\n    ai-sdlc:\n      run: %s\n' % line, 1)
            write_text(path, text)
        out('Added ai-sdlc to %s' % name)
    else:
        git(root, 'config', '--local', 'core.hooksPath', '.ai-sdlc/hooks', check=True)
        out('Set core.hooksPath=.ai-sdlc/hooks for this clone')
    return 0


def hooks_installed(root):
    root = Path(root)
    if git_out(root, 'config', '--get', 'core.hooksPath') == '.ai-sdlc/hooks':
        return True
    for path in ('.pre-commit-config.yaml', '.husky/pre-commit', 'lefthook.yml', 'lefthook.yaml'):
        if 'ai-sdlc' in (read_text(root / path, '') or ''):
            return True
    return False


def upgrade(root, out=print):
    """Migrate an instance to the current schema and engine version, then sync."""
    instance = Instance(root)
    if not instance.exists():
        out('No instance; run `ai-sdlc init`')
        return 1
    cfg = instance.load()
    old = cfg.get('schema_version')
    if old == '1.0':
        new = config.default_project(detect(root))
        for key in ('commands', 'policy'):
            for k, v in (cfg.get(key) or {}).items():
                if v is not None:
                    new[key][k] = v
        perms = cfg.get('permissions', {})
        for k in ('push', 'create_pr', 'merge', 'deploy_prod'):
            if isinstance(perms.get(k), bool):
                new['permissions'][k] = perms[k]
        cfg = new
        out('Migrated project.json schema 1.0 -> %s (status unconfigured; approvers must be set)' % SCHEMA_VERSION)
    cfg = config.fill_defaults(cfg)
    cfg['schema_version'] = SCHEMA_VERSION
    previous = cfg.get('ai_sdlc_version')
    cfg['ai_sdlc_version'] = __version__
    config.save_project(instance, cfg)
    sync(root, out=out)
    out('upgrade: engine %s -> %s; open a PR for review' % (previous, __version__))
    return 0


KEEP_ON_UNINSTALL = ('specs', 'approvals', 'locks', 'evidence', 'runs', 'feedback', 'memory', 'debt.json',
                     'secrets.json', 'secrets.enc.yaml', 'survey')


def uninstall(root, purge=False, confirm=None, out=print):
    instance = Instance(root)
    removed = render.unapply(instance)
    for path in removed:
        out('removed %s' % path)
    if git_out(root, 'config', '--get', 'core.hooksPath') == '.ai-sdlc/hooks':
        git(root, 'config', '--local', '--unset', 'core.hooksPath')
        out('unset core.hooksPath')
    if purge:
        if confirm is None or not confirm('Delete ALL of .ai-sdlc including specs, approvals and evidence?'):
            out('purge cancelled')
            return 1
        shutil.rmtree(instance.dir, ignore_errors=True)
        out('purged .ai-sdlc/')
    else:
        for child in list(instance.dir.iterdir()) if instance.dir.exists() else []:
            if child.name in KEEP_ON_UNINSTALL or child.name == 'project.json':
                continue
            if child.is_dir():
                shutil.rmtree(child, ignore_errors=True)
            else:
                child.unlink()
        out('kept specs, approvals, locks, evidence, runs, feedback, memory, debt and secrets as history')
    return 0
