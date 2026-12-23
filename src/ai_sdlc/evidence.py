"""`ai-sdlc run`: evidence written by the runner, never by the agent (M4, PORT-05)."""
import os
from pathlib import Path
import re
import secrets as _random
import subprocess
import sys
import time
import xml.etree.ElementTree as ET

from .util import (AiSdlcError, current_branch, git, git_out, head_commit, now_iso, read_json, read_text,
                   sha256_text, write_json, write_text)

# Paths that do not count as "source state": ai-sdlc's own records and generated reports.
STATE_EXCLUDE = ('.ai-sdlc/evidence/', '.ai-sdlc/runs/', '.ai-sdlc/reports/', '.ai-sdlc/approvals/',
                 '.ai-sdlc/specs/', '.ai-sdlc/locks/', '.ai-sdlc/debt.json',
                 '.ai-sdlc/memory/', '.ai-sdlc/feedback/', '.ai-sdlc/map/', '.ai-sdlc/survey/',
                 '.ai-sdlc/.init-journal.json', '.ai-sdlc/tmp/', '.projectmem/')
JUNIT_GLOBS = ('**/surefire-reports/*.xml', '**/failsafe-reports/*.xml', '**/test-results/**/*.xml',
               '**/junit*.xml', '**/TEST-*.xml', '**/test-reports/*.xml', '**/pytest*.xml', '**/*.junit.xml')
SKIP_SCAN = {'.git', 'node_modules', '.venv', 'venv', '__pycache__', '.ai-sdlc'}
FAIL_HINT = re.compile(r'(?i)\b(error|fail(ed|ure)?|exception|traceback|panic|assert)')
SUMMARY_TAIL = 40
SUMMARY_MAX_LINES = 120


def source_state(root):
    """Hash of the content of every tracked or untracked (not ignored) file, excluding ai-sdlc records.
    Evidence is valid only for the exact source state it ran on (commit-independent, so committing the
    evidence file itself does not invalidate it)."""
    root = Path(root)
    names = [n for n in git_out(root, 'ls-files', '-co', '--exclude-standard', '-z').split('\0') if n]
    names = sorted(n for n in names if not n.startswith(STATE_EXCLUDE) and (root / n).is_file())
    if not names:
        return sha256_text('')
    proc = subprocess.run(['git', 'hash-object', '--stdin-paths'], cwd=str(root), input='\n'.join(names) + '\n',
                          capture_output=True, text=True, encoding='utf-8')
    if proc.returncode != 0:
        raise AiSdlcError('git hash-object failed: ' + proc.stderr.strip())
    blobs = proc.stdout.split()
    return sha256_text('\n'.join('%s %s' % pair for pair in zip(names, blobs)))


def new_run_id():
    return 'RUN-%s-%s' % (time.strftime('%Y%m%dT%H%M%S', time.gmtime()), _random.token_hex(3))


def summarize(text, redact=()):
    """Short, redacted summary: lines that look like failures plus the tail."""
    text = redact_text(text, redact)
    lines = text.splitlines()
    picked, seen = [], set()
    for i, line in enumerate(lines):
        if FAIL_HINT.search(line) and i not in seen:
            picked.append(i)
            seen.add(i)
    tail = list(range(max(0, len(lines) - SUMMARY_TAIL), len(lines)))
    order = sorted(set(picked[:SUMMARY_MAX_LINES - SUMMARY_TAIL]) | set(tail))
    out, prev = [], -2
    for i in order:
        if i != prev + 1 and out:
            out.append('…')
        out.append(lines[i][:400])
        prev = i
    return '\n'.join(out)


def redact_text(text, values):
    for name, value in values:
        if value and len(value) >= 4:
            text = text.replace(value, '***secret:%s***' % name)
    return text


def _junit_candidates(root, since):
    root = Path(root)
    found = []
    for pattern in JUNIT_GLOBS:
        for path in root.glob(pattern):
            if any(part in SKIP_SCAN for part in path.relative_to(root).parts[:-1]):
                continue
            try:
                if path.is_file() and path.stat().st_mtime >= since - 1:
                    found.append(path)
            except OSError:
                continue
    return sorted(set(found))


def parse_junit(paths, root):
    """Return (totals, cases) from JUnit XML files. cases: [{name, classname, file, status}]."""
    totals = {'tests': 0, 'failures': 0, 'errors': 0, 'skipped': 0}
    cases = []
    for path in paths:
        try:
            tree = ET.parse(str(path))
        except (ET.ParseError, OSError):
            continue
        for case in tree.getroot().iter('testcase'):
            status = 'passed'
            if case.find('failure') is not None:
                status = 'failed'
            elif case.find('error') is not None:
                status = 'error'
            elif case.find('skipped') is not None:
                status = 'skipped'
            totals['tests'] += 1
            key = {'failed': 'failures', 'error': 'errors', 'skipped': 'skipped'}.get(status)
            if key:
                totals[key] += 1
            cases.append({'name': case.get('name', ''), 'classname': case.get('classname', ''),
                          'file': case.get('file', ''), 'status': status})
    files = [Path(p).resolve().relative_to(Path(root).resolve()).as_posix() for p in paths]
    return totals, cases, files


def _agent_name():
    from .guard import agent_environment
    return agent_environment()


def run_command(instance, cfg, key=None, command=None, label=None, req=None, secret_names=(), out=print,
                stream=True, timeout=None):
    """Run a configured command (by key) or an explicit command and write an evidence record."""
    root = instance.root
    if command is None:
        command = (cfg.get('commands') or {}).get(key)
        if not command:
            raise AiSdlcError('No command configured for %r in project.json commands' % key)
    env = dict(os.environ)
    injected = []
    if secret_names:
        from .secrets import resolve_for_run
        for name, var, value in resolve_for_run(instance, secret_names, command):
            env[var] = value
            injected.append((name, value))
    commit = head_commit(root)
    state = source_state(root)
    run_id = new_run_id()
    started = time.time()
    started_iso = now_iso()
    shell_cmd = command if isinstance(command, str) else subprocess.list2cmdline(command)
    proc = subprocess.Popen(shell_cmd, cwd=str(root), shell=True, env=env, stdout=subprocess.PIPE,
                            stderr=subprocess.STDOUT)
    chunks = []
    try:
        for raw in iter(proc.stdout.readline, b''):
            chunks.append(raw)
            if stream:
                line = redact_text(raw.decode('utf-8', 'replace'), injected).replace(chr(13) + chr(10), chr(10))
                sys.stdout.write(line)
                sys.stdout.flush()
        proc.wait(timeout=timeout)
    except subprocess.TimeoutExpired:
        proc.kill()
        proc.wait()
    finally:
        if proc.stdout:
            proc.stdout.close()
    finished = time.time()
    output = redact_text(b''.join(chunks).decode('utf-8', 'replace'), injected).replace(chr(13) + chr(10), chr(10))
    totals, cases, junit_files = parse_junit(_junit_candidates(root, started), root)
    status = 'Pass' if proc.returncode == 0 else 'Fail'
    if totals['tests'] and (totals['failures'] or totals['errors']) and status == 'Pass':
        status = 'Fail'
    raw_rel = '.ai-sdlc/evidence/raw/%s.log' % run_id
    write_text(root / raw_rel, output)
    record = {
        'schema_version': '1.0',
        'id': run_id,
        'command_key': key,
        'command': shell_cmd,
        'label': label,
        'req': req,
        'started_at': started_iso,
        'finished_at': now_iso(),
        'duration_s': round(finished - started, 2),
        'exit_code': proc.returncode,
        'status': status,
        'commit': commit,
        'branch': current_branch(root),
        'source_state': state,
        'source_state_after': source_state(root),
        'output_sha256': sha256_text(output),
        'output_lines': output.count('\n'),
        'output_log': raw_rel,
        'summary': summarize(output) if cfg.get('optimize', {}).get('summarize_command_output', True) else output[-4000:],
        'junit': {'totals': totals, 'files': junit_files, 'cases': cases[:5000]} if junit_files else None,
        'secrets_injected': [n for n, _ in injected],
        'runner': {'python': sys.version.split()[0], 'platform': sys.platform, 'agent': _agent_name()},
    }
    write_json(instance.path('evidence', run_id + '.json'), record)
    if record['source_state_after'] != state:
        out('ai-sdlc: warning: source files changed while the command ran; this evidence will not match the '
            'current state')
    out('ai-sdlc: evidence %s — %s (exit %s)%s' % (run_id, status, proc.returncode,
                                                   ', %d tests, %d failed' % (totals['tests'], totals['failures'] + totals['errors'])
                                                   if totals['tests'] else ''))
    return record


def list_evidence(instance):
    folder = instance.path('evidence')
    records = []
    if folder.is_dir():
        for path in folder.glob('RUN-*.json'):
            data = read_json(path, None)
            if isinstance(data, dict) and data.get('id'):
                records.append(data)
    return sorted(records, key=lambda r: (r.get('started_at') or '', r['id']))


def validate_record(record):
    errors = []
    for key in ('id', 'command', 'started_at', 'exit_code', 'status', 'commit', 'source_state', 'output_sha256'):
        if key not in record:
            errors.append('%s: missing %s' % (record.get('id', '?'), key))
    if record.get('status') == 'Pass' and record.get('exit_code') != 0:
        errors.append('%s: status Pass with non-zero exit code' % record.get('id'))
    if record.get('status') not in ('Pass', 'Fail'):
        errors.append('%s: status must be Pass or Fail' % record.get('id'))
    junit = record.get('junit') or {}
    totals = junit.get('totals') or {}
    if record.get('status') == 'Pass' and (totals.get('failures') or totals.get('errors')):
        errors.append('%s: status Pass with failing tests' % record.get('id'))
    return errors


def verify_raw(instance, record):
    """True/False when the raw log is present on this machine, None when it is not."""
    text = read_text(instance.root / record.get('output_log', ''), None) if record.get('output_log') else None
    if text is None:
        return None
    return sha256_text(text) == record.get('output_sha256')


def latest_pass(instance, key, state, after=None):
    """Latest Pass evidence for a command key whose source state equals `state`."""
    for record in reversed(list_evidence(instance)):
        if record.get('command_key') != key or record.get('status') != 'Pass':
            continue
        if validate_record(record):
            continue
        if record.get('source_state') != state or record.get('source_state_after', state) != state:
            continue
        if after and (record.get('started_at') or '') < after:
            continue
        return record
    return None
