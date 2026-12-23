"""Credentials by reference (docs/design/ai-sdlc-secrets.md). Values never pass through arguments, output,
evidence or the agent; the CLI calls sops/age and never implements encryption itself."""
from datetime import timedelta
import getpass
import os
from pathlib import Path
import re

from .guard import agent_environment, require_human
from .util import AiSdlcError, parse_date, read_json, read_text, run, today, which, write_json

NAME_RE = re.compile(r'^[a-z0-9][a-z0-9._-]{1,62}$')
ENV_RE = re.compile(r'^[A-Z_][A-Z0-9_]*$')
KINDS = ('test', 'dev')
FORBIDDEN_FIELDS = ('value', 'password', 'secret', 'token', 'plaintext', 'api_key', 'apikey')
ROTATE_DAYS, GRACE_DAYS = 90, 30
ENC_FILE = '.ai-sdlc/secrets.enc.yaml'


def load(instance):
    return read_json(instance.secrets_file, {'secrets': []}) or {'secrets': []}


def validate_secrets(data):
    errors, warnings = [], []
    if not isinstance(data, dict) or not isinstance(data.get('secrets'), list):
        return ['secrets.json must be {"secrets": [...]}'], []
    seen = set()
    for i, entry in enumerate(data['secrets']):
        name = entry.get('name') if isinstance(entry, dict) else None
        label = name or '#%d' % i
        if not isinstance(entry, dict):
            errors.append('secrets[%d] must be an object' % i)
            continue
        bad = [k for k in entry if k.lower() in FORBIDDEN_FIELDS]
        if bad:
            errors.append('%s: field(s) %s not allowed; secrets.json holds references only (SEC-05)' % (label, ', '.join(bad)))
        if not name or not NAME_RE.match(name):
            errors.append('%s: invalid name' % label)
        elif name in seen:
            errors.append('%s: duplicate name' % name)
        seen.add(name)
        if entry.get('kind') not in KINDS:
            errors.append('%s: kind must be test or dev (prod credentials are never given to agents)' % label)
        if entry.get('backend') not in ('sops', 'env'):
            errors.append('%s: backend must be sops or env' % label)
        if not ENV_RE.match(entry.get('env') or ''):
            errors.append('%s: env must be an UPPER_CASE variable name' % label)
        if not isinstance(entry.get('allowed_commands', []), list) or not entry.get('allowed_commands'):
            errors.append('%s: allowed_commands must list the commands that may receive it' % label)
        due = parse_date(entry.get('rotate_by'))
        if due is None:
            errors.append('%s: rotate_by date missing' % label)
        elif today() > due + timedelta(days=GRACE_DAYS):
            errors.append('%s: rotation overdue since %s (more than %d days); runner refuses it' % (label, due, GRACE_DAYS))
        elif today() > due:
            warnings.append('%s: rotation due since %s' % (label, due))
    return errors, warnings


def _recipients(root):
    text = read_text(Path(root) / '.sops.yaml', '') or ''
    return sorted(set(re.findall(r'age1[0-9a-z]{58,}', text)))  # also post-quantum age1pq1... keys


def _decrypt_all(root):
    path = Path(root) / ENC_FILE
    if not path.is_file():
        return {}
    result = run(['sops', '--decrypt', '--input-type', 'yaml', '--output-type', 'json', str(path)], root)
    if result.returncode != 0:
        raise AiSdlcError('sops could not decrypt %s (is your age key available?): %s'
                          % (ENC_FILE, result.stderr.strip().splitlines()[-1:] or ''))
    import json
    data = json.loads(result.stdout or '{}')
    data.pop('sops', None)
    return data


def _encrypt_all(root, data):
    recipients = _recipients(root)
    if not recipients:
        raise AiSdlcError('No age public keys in .sops.yaml; each person runs `age-keygen` and adds the public key (via PR)')
    tmp_dir = Path(root) / '.ai-sdlc' / 'tmp'
    tmp_dir.mkdir(parents=True, exist_ok=True)
    tmp = tmp_dir / 'secrets.sops.tmp.yaml'
    lines = []
    for key in sorted(data):
        value = str(data[key]).replace('\\', '\\\\').replace('"', '\\"').replace('\n', '\\n')
        lines.append('%s: "%s"' % (key, value))
    fd = os.open(str(tmp), os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    try:
        with os.fdopen(fd, 'w', encoding='utf-8', newline='\n') as handle:
            handle.write('\n'.join(lines) + '\n')
        # --filename-override makes sops apply the .sops.yaml creation rule of the real target file
        # (the temp file matches no rule); recipients come from that rule (sops 3.13, checked 2026-12-06).
        result = run(['sops', '--encrypt', '--filename-override', ENC_FILE, '--input-type', 'yaml',
                      '--output-type', 'yaml', str(tmp)], root)
        if result.returncode != 0:
            raise AiSdlcError('sops encryption failed: ' + result.stderr.strip())
        out = Path(root) / ENC_FILE
        out.write_text(result.stdout, encoding='utf-8', newline='\n')
    finally:
        try:
            size = tmp.stat().st_size
            with open(tmp, 'r+b') as handle:
                handle.write(b'\0' * size)
        except OSError:
            pass
        if tmp.exists():
            tmp.unlink()


def set_secret(instance, name, kind, env_var, allowed_commands, owner, backend='sops', value_reader=None,
               environ=None, stdin=None):
    """`ai-sdlc secret set`: a person types the value at a hidden prompt; arguments never carry values."""
    if kind == 'prod' or kind not in KINDS:
        raise AiSdlcError('kind must be test or dev; prod credentials are never stored for agents (SEC-06)')
    if not NAME_RE.match(name or ''):
        raise AiSdlcError('Invalid secret name %r' % name)
    env_var = env_var or re.sub(r'[^A-Z0-9_]', '_', name.upper())
    if not ENV_RE.match(env_var):
        raise AiSdlcError('Invalid env var name %r' % env_var)
    if not allowed_commands:
        raise AiSdlcError('Give at least one --allow "<command>" that may receive the credential')
    if value_reader is None:
        require_human('secret set', environ, stdin)
        value_reader = lambda: getpass.getpass('Value for %s (hidden): ' % name)
    if backend == 'sops':
        for tool in ('sops', 'age'):
            if not which(tool):
                raise AiSdlcError('%s is not installed; install sops and age first' % tool)
        value = value_reader()
        if not value:
            raise AiSdlcError('Empty value; nothing stored')
        data = _decrypt_all(instance.root)
        data[name] = value
        _encrypt_all(instance.root, data)
        del value
    data = load(instance)
    entries = [e for e in data['secrets'] if e.get('name') != name]
    entries.append({'name': name, 'kind': kind, 'backend': backend,
                    'file': ENC_FILE if backend == 'sops' else None, 'key': name if backend == 'sops' else None,
                    'env': env_var, 'allowed_commands': list(allowed_commands), 'owner': owner,
                    'rotate_by': (today() + timedelta(days=ROTATE_DAYS)).isoformat()})
    data['secrets'] = sorted(({k: v for k, v in e.items() if v is not None} for e in entries), key=lambda e: e['name'])
    write_json(instance.secrets_file, data)
    return data


def list_secrets(instance):
    data = load(instance)
    rows = []
    for e in data['secrets']:
        due = parse_date(e.get('rotate_by'))
        state = 'ok'
        if due and today() > due + timedelta(days=GRACE_DAYS):
            state = 'refused (overdue)'
        elif due and today() > due:
            state = 'rotate now'
        rows.append((e.get('name'), e.get('kind'), e.get('backend'), e.get('env'), e.get('rotate_by'), state))
    return rows


def _command_allowed(command, allowed):
    norm = lambda c: ' '.join(str(c).split())
    return norm(command) in {norm(a) for a in allowed}


def resolve_for_run(instance, names, command):
    """Return [(name, env_var, value)] for `ai-sdlc run --secret`. Enforces allowed_commands and rotation."""
    data = load(instance)
    errors, _ = validate_secrets(data)
    by_name = {e.get('name'): e for e in data['secrets']}
    out, decrypted = [], None
    for name in names:
        entry = by_name.get(name)
        if not entry:
            raise AiSdlcError('Unknown secret %r (SEC-08); a person registers it with `ai-sdlc secret set`' % name)
        own = [e for e in errors if e.startswith(name + ':')]
        if own:
            raise AiSdlcError('Secret %s refused: %s' % (name, '; '.join(own)))
        if not _command_allowed(command, entry.get('allowed_commands', [])):
            raise AiSdlcError('Command not in allowed_commands of %s (SEC-03): %s' % (name, command))
        if entry['backend'] == 'env':
            value = os.environ.get(entry['env'])
            if not value:
                raise AiSdlcError('Secret %s expects environment variable %s to be set (e.g. by CI)' % (name, entry['env']))
        else:
            if decrypted is None:
                decrypted = _decrypt_all(instance.root)
            if entry.get('key', name) not in decrypted:
                raise AiSdlcError('Secret %s not found in %s (SEC-08)' % (name, ENC_FILE))
            value = str(decrypted[entry.get('key', name)])
        out.append((name, entry['env'], value))
    return out


def doctor_backend(instance):
    """Errors for references that the backend cannot serve (SEC-08); decrypts only when sops is usable."""
    data = load(instance)
    sops_entries = [e for e in data.get('secrets', []) if e.get('backend') == 'sops']
    if not sops_entries or not which('sops'):
        return []
    try:
        decrypted = _decrypt_all(instance.root)
    except AiSdlcError as exc:
        return [str(exc)]
    return ['Secret %s missing from %s' % (e['name'], ENC_FILE) for e in sops_entries
            if e.get('key', e['name']) not in decrypted]


def agent_session():
    return agent_environment() is not None
