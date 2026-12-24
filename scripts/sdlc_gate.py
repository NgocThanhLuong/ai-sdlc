"""ai-sdlc gate: evidence that expires when the code changes.

`gate run` runs the declared checks and records a receipt with the fingerprint of the worktree.
`gate stamp-review` records that a review looked at that exact fingerprint.
`gate` (status) fails when a check failed, the code changed since, or the review is stale.
The fingerprint is a git tree hash of the worktree content, computed in a temporary index and a
temporary object store: the repository is only read. It is local proof of freshness, CI reruns the checks.
"""
import datetime
import hashlib
import json
import os
import shutil
import subprocess
import tempfile
from pathlib import Path

STATE = '.ai-sdlc/state'
RECEIPT = STATE + '/gate.json'
EXCLUDED = ('.ai-sdlc/state', '.ai-sdlc/runs', '.ai-sdlc/learning', '.ai-sdlc/backup')
DEFAULT_REQUIRED = ['unit']


class GateError(ValueError):
    pass


def _git_env(**extra):
    # The system config stays: line endings must be normalised exactly as a commit would (core.autocrlf).
    env = {k: v for k, v in os.environ.items() if k not in ('GIT_DIR', 'GIT_WORK_TREE', 'GIT_INDEX_FILE')}
    env.update(GIT_OPTIONAL_LOCKS='0', GIT_TERMINAL_PROMPT='0', **extra)
    return env


def _run(repo, *args, env=None):
    return subprocess.run(['git', *args], cwd=str(repo), env=env or _git_env(), check=True,
                          capture_output=True).stdout


def repo_of(core, root):
    """The repository the checks look at: the project itself, or the one a linked context points to."""
    linked = (core.read_json(Path(root) / '.ai-sdlc/project.json').get('linked') or {}).get('repo')
    return (Path(root) / linked).resolve() if linked else Path(root).resolve()


def fingerprint(repo):
    """Git tree hash of the worktree: tracked edits, untracked files, deletions, renames. Ignored files do not count."""
    repo = Path(repo)
    try:
        top = _run(repo, 'rev-parse', '--show-toplevel').decode('utf-8', 'replace').strip()
        if Path(top).resolve() != repo.resolve():
            raise GateError('%s không phải thư mục gốc của git repository (gốc là %s)' % (repo, top))
        hidden = [e[2:] for e in _run(repo, 'ls-files', '-v', '-z').decode('utf-8', 'surrogateescape').split('\0')
                  if e and (e[0].islower() or e[0] == 'S')]
        if hidden:
            raise GateError('file đánh dấu assume-unchanged hoặc skip-worktree che sửa đổi khỏi gate: '
                            + ', '.join(hidden[:5]))
        real_index = (repo / _run(repo, 'rev-parse', '--git-path', 'index').decode().strip()).resolve()
        real_objects = (repo / _run(repo, 'rev-parse', '--git-path', 'objects').decode().strip()).resolve()
        has_head = subprocess.run(['git', 'rev-parse', '--verify', '-q', 'HEAD'], cwd=str(repo), env=_git_env(),
                                  capture_output=True).returncode == 0
        for attempt in ('copy', 'head'):
            with tempfile.TemporaryDirectory() as tmp:
                (Path(tmp) / 'objects').mkdir()
                env = _git_env(GIT_INDEX_FILE=str(Path(tmp) / 'index'), GIT_OBJECT_DIRECTORY=str(Path(tmp) / 'objects'),
                               GIT_ALTERNATE_OBJECT_DIRECTORIES=str(real_objects))
                try:
                    if attempt == 'copy' and real_index.is_file():
                        shutil.copy2(str(real_index), str(Path(tmp) / 'index'))  # keep its time: git rereads files as new as the index
                    elif has_head:
                        _run(repo, 'read-tree', 'HEAD', env=env)
                    _run(repo, 'add', '-A', '--', '.', env=env)
                    _run(repo, 'rm', '--cached', '-r', '-q', '--ignore-unmatch', '--', *EXCLUDED, env=env)
                    return _run(repo, 'write-tree', env=env).decode().strip()
                except subprocess.CalledProcessError:
                    continue
        raise GateError('git write-tree thất bại')
    except (subprocess.CalledProcessError, OSError) as exc:
        raise GateError('git không chạy được trong %s, không tính được fingerprint: %s' % (repo, exc))


def _now():
    return datetime.datetime.now(datetime.timezone.utc).isoformat()


def _config(core, root):
    gate = core.read_json(Path(root) / '.ai-sdlc/project.json').get('gate') or {}
    return {'required': list(gate.get('required') or DEFAULT_REQUIRED), 'review': gate.get('review', True)}


def _load(root):
    path = Path(root) / RECEIPT
    try:
        data = json.loads(path.read_text(encoding='utf-8'))
    except (OSError, ValueError):
        return {}
    return data if isinstance(data, dict) else {}


def _save(install, root, data):
    path = install.target_path(root, RECEIPT)
    install.store(install.target_path(root, STATE + '/.gitignore'), b'*\n')
    install.store(path, (json.dumps(data, ensure_ascii=False, indent=2) + '\n').encode('utf-8'), private=True)


def errors(core, root):
    """Reasons the gate is not satisfied; empty when it is."""
    cfg, found = _config(core, root), []
    known = core.project_commands(root)
    for check in cfg['required']:
        if not any(n == check or n.startswith(check + '.') for n in known):
            found.append('Chưa khai lệnh "%s" trong project.json commands (gate yêu cầu)' % check)
    try:
        now = fingerprint(repo_of(core, root))
    except GateError as exc:
        return found + [str(exc)]
    data = _load(root)
    run = data.get('run') or {}
    if not run:
        found.append('Chưa có bằng chứng chạy check: chạy `sdlc.py gate run`')
    else:
        if run.get('result') != 'PASS':
            found.append('Lần chạy check gần nhất không PASS')
        if run.get('fingerprint') != now:
            found.append('Code đã đổi sau lần chạy check (bằng chứng hết hạn): chạy lại `gate run`')
        for check in cfg['required']:
            if (run.get('checks') or {}).get(check, {}).get('result') != 'PASS':
                found.append('Thiếu kết quả PASS cho "%s"' % check)
    if cfg['review']:
        review = data.get('review') or {}
        if not review:
            found.append('Chưa có review cho bản code này: review rồi chạy `gate stamp-review`')
        elif review.get('fingerprint') != now:
            found.append('Review đã cũ so với code hiện tại: review lại rồi `gate stamp-review`')
    return found


def run_checks(core, root, names=None):
    """Run the required checks (or the given ones), record the receipt. Returns the exit code."""
    install = core.installer()
    cfg = _config(core, root)
    names = names or cfg['required']
    known = core.project_commands(root)
    repo = repo_of(core, root)
    receipt = {'at': _now(), 'checks': {}, 'result': 'PASS'}
    before = fingerprint(repo)
    receipt['fingerprint'] = before
    for name in names:
        commands = [known[n] for n in known if n == name or n.startswith(name + '.')]
        if not commands:
            print('BLOCKED: chưa khai lệnh "%s" trong project.json commands' % name)
            receipt['checks'][name] = {'result': 'BLOCKED', 'commands': []}
            receipt['result'] = 'FAIL'
            continue
        entry = {'result': 'PASS', 'commands': []}
        for command in commands:
            print('== %s: %s ==' % (name, core.plain(command)), flush=True)
            code = core.run_compact(root, command, 15, name, cwd=repo)
            entry['commands'].append({'command': command, 'exit_code': code})
            if code:
                entry['result'] = 'FAIL'
                receipt['result'] = 'FAIL'
        receipt['checks'][name] = entry
    if fingerprint(repo) != before:
        print('BLOCKED: code đổi trong lúc chạy check; chạy lại trên cây ổn định')
        receipt['result'] = 'FAIL'
    data = _load(root)
    data['run'] = receipt
    _save(install, root, data)
    print('Kết quả: %s (ghi ở %s, git bỏ qua)' % (receipt['result'], RECEIPT))
    return 0 if receipt['result'] == 'PASS' else 1


def stamp_review(core, root, report=None, summary=None):
    """Record that a review covered the current code. This is not an attestation by an independent reviewer."""
    install = core.installer()
    entry = {'at': _now(), 'fingerprint': fingerprint(repo_of(core, root))}
    if report:
        raw = Path(report).read_bytes()
        try:
            parsed = json.loads(raw.decode('utf-8'))
        except ValueError:
            raise GateError('Báo cáo review không phải JSON: %s' % report)
        if not isinstance(parsed, dict):
            raise GateError('Báo cáo review phải là một object JSON')
        entry['report_sha256'] = hashlib.sha256(raw).hexdigest()
        entry['report'] = Path(report).name
    elif summary and len(summary.strip()) >= 15:
        entry['summary'] = summary.strip()
    else:
        raise GateError('Cần --report <file JSON> hoặc --summary "<tóm tắt review, từ 15 ký tự>"')
    data = _load(root)
    data['review'] = entry
    _save(install, root, data)
    print('Đã ghi review cho fingerprint %s. Đây không phải xác nhận của reviewer độc lập.' % entry['fingerprint'][:12])
    return 0


def main(core, args):
    action = getattr(args, 'gate_action', None) or 'status'
    if action == 'run':
        return run_checks(core, args.root, args.checks.split(',') if args.checks else None)
    if action == 'stamp-review':
        return stamp_review(core, args.root, args.report, args.summary)
    found = errors(core, args.root)
    for text in found:
        print('FAIL: ' + core.plain(text))
    if not found:
        print('PASS: check đã chạy trên đúng bản code hiện tại' + (', review còn hiệu lực' if _config(core, args.root)['review'] else ''))
    return 1 if found else 0


def add_parser(sub):
    gate = sub.add_parser('gate', help='Evidence of checks and review, expires when the code changes')
    inner = gate.add_subparsers(dest='gate_action')
    run = inner.add_parser('run', help='Run the required checks and record a receipt')
    run.add_argument('--checks', help='Comma separated names, default: gate.required of project.json (unit)')
    stamp = inner.add_parser('stamp-review', help='Record that a review covered the current code')
    stamp.add_argument('--report', type=Path)
    stamp.add_argument('--summary')
    inner.add_parser('status', help='Check the evidence against the current code (default)')
