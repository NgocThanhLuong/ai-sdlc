"""Backup and restore of a project's ai-sdlc data (docs/roadmap.md section 5.3).

One .zip with a manifest (engine and schema version, sha256 of every file). Restore checks every
hash before it writes anything, refuses paths that leave the project, shows a plan with --dry-run, and
replaces a file that differs only with --replace (the old copy goes to .ai-sdlc/backup/). The vault is
never in a backup: secrets travel with `aisdlc vault export`, not with this file.
"""
import argparse
import hashlib
import json
import os
import sqlite3
import tempfile
import time
import zipfile
import zlib
from pathlib import Path, PurePosixPath

FORMAT = 1
SCHEMA = 1
MANIFEST = 'manifest.json'
# What a backup carries from .ai-sdlc/. The installer-owned files (catalog, workflows, skills...) come back with `init`.
DATA = ('project.json', 'context.json', 'debt.json', 'install.json', 'lessons', 'learning', 'memory', 'kb')
PARTS = {'lessons': ('lessons',), 'kb': ('kb',), 'memory': ('memory',)}
NEVER = ('vault.db', 'hub.key')  # never in any backup, whatever the folder
# what zipfile raises for a damaged archive: not only BadZipFile
DAMAGED = (KeyError, ValueError, OSError, EOFError, RuntimeError, NotImplementedError, zipfile.BadZipFile, zlib.error)


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def walk(base):
    base = Path(base)
    if base.is_file():
        yield base
    elif base.is_dir():
        for path in sorted(base.rglob('*')):
            if path.is_file() and not path.is_symlink():
                yield path


def selected(root, only, with_incidents, hub, user, user_home):
    """(archive name, source path) pairs. Names always use '/' so a Windows backup restores on Linux."""
    root = Path(root)
    names = DATA
    if only:
        unknown = set(only) - set(PARTS)
        if unknown:
            raise ValueError('--only knows: %s (got %s)' % (', '.join(sorted(PARTS)), ', '.join(sorted(unknown))))
        names = tuple(n for part in only for n in PARTS[part])
    found = []
    for name in names:
        for path in walk(root / '.ai-sdlc' / name):
            rel = path.relative_to(root).as_posix()
            if '/learning/incidents/' in '/' + rel and not with_incidents:
                continue
            if path.name in NEVER or '/backup/' in '/' + rel:
                continue
            found.append((rel, path))
    if hub:
        for path in walk(root / '.ai-sdlc' / 'hub'):
            if path.name not in NEVER:
                found.append((path.relative_to(root).as_posix(), path))
    if user and user_home:
        for path in walk(user_home):
            if path.name not in NEVER and path.suffix != '.db' and 'sandbox' not in path.relative_to(user_home).parts:
                found.append(('home/' + path.relative_to(user_home).as_posix(), path))
    return found


def snapshot_state(root, name='state.db'):
    """A consistent copy of a database of .ai-sdlc taken with VACUUM INTO, safe while a hook is writing."""
    source = Path(root) / '.ai-sdlc' / name
    if not source.is_file():
        return None
    with tempfile.TemporaryDirectory() as tmp:
        target = Path(tmp) / name
        conn = sqlite3.connect(str(source), timeout=15)
        try:
            conn.execute("VACUUM INTO '%s'" % str(target).replace("'", "''"))
        finally:
            conn.close()
        return target.read_bytes()


def backup(core, root, out=None, only=None, with_incidents=False, hub=False, user=False, user_home=None):
    root = Path(root).resolve()
    files = selected(root, only, with_incidents, hub, user, user_home)
    state = snapshot_state(root) if with_incidents and not only else None  # raw incidents live in state.db
    issues = None if only else snapshot_state(root, 'tracker.db')  # the issues are in no git branch
    if not files and state is None and issues is None:
        raise ValueError('Không có dữ liệu ai-sdlc để sao lưu trong %s' % root)
    out = Path(out) if out else root.parent / ('%s-ai-sdlc-backup-%s.zip' % (root.name, time.strftime('%Y%m%d-%H%M%S')))
    entries = []
    with zipfile.ZipFile(out, 'w', zipfile.ZIP_DEFLATED) as zf:
        blobs = [(name, path.read_bytes()) for name, path in files]
        if state is not None:
            blobs.append(('.ai-sdlc/state.db', state))
        if issues is not None:
            blobs.append(('.ai-sdlc/tracker.db', issues))
        for name, data in blobs:
            entries.append({'path': name, 'sha256': sha256(data), 'size': len(data)})
            zf.writestr(zipfile.ZipInfo(name, (1980, 1, 1, 0, 0, 0)), data, zipfile.ZIP_DEFLATED)
        manifest = {'format': FORMAT, 'schema': SCHEMA, 'engine': (root / 'VERSION').read_text(encoding='utf-8').strip() if (root / 'VERSION').is_file() else '',
                    'only': sorted(only) if only else [], 'with_incidents': bool(with_incidents), 'files': entries}
        zf.writestr(MANIFEST, json.dumps(manifest, ensure_ascii=False, indent=2) + '\n')
    return out, len(entries)


def safe_target(root, name, user_home):
    """The place a backup entry restores to, or an error when the name tries to leave the project."""
    pure = PurePosixPath(name)
    if pure.is_absolute() or '..' in pure.parts or '\\' in name or ':' in pure.parts[0] or not pure.parts:
        raise ValueError('Tên file không an toàn trong bản backup: %r' % name)
    if pure.parts[0] == 'home':
        if user_home is None:
            raise ValueError('Bản backup có dữ liệu cấp người dùng (home/); chạy lại với --user')
        return Path(user_home).joinpath(*pure.parts[1:])
    if pure.parts[:1] != ('.ai-sdlc',):
        raise ValueError('Bản backup chứa file ngoài .ai-sdlc/: %r' % name)
    if pure.name in NEVER:
        raise ValueError('Bản backup không được chứa %s' % pure.name)
    return Path(root).joinpath(*pure.parts)


def read_backup(path):
    """Returns (manifest, {name: bytes}) after checking the format and every hash; raises ValueError otherwise."""
    try:
        zf = zipfile.ZipFile(path)
    except DAMAGED as exc:
        raise ValueError('Không đọc được file backup: %s' % exc)
    with zf:
        try:
            manifest = json.loads(zf.read(MANIFEST).decode('utf-8'))
        except DAMAGED:
            raise ValueError('File backup không có manifest.json hợp lệ')
        if manifest.get('format') != FORMAT:
            raise ValueError('Định dạng backup %r chưa được hỗ trợ' % manifest.get('format'))
        if not isinstance(manifest.get('schema'), int) or manifest['schema'] > SCHEMA:
            raise ValueError('Backup tạo bởi schema %r mới hơn bản này (%d): nâng ai-sdlc trước' % (manifest.get('schema'), SCHEMA))
        listed = {e['path']: e for e in manifest.get('files', [])}
        stored = set(zf.namelist()) - {MANIFEST}
        if stored != set(listed):
            raise ValueError('Danh sách file trong backup khác manifest: %s' % ', '.join(sorted(stored ^ set(listed))[:5]))
        data = {}
        for name, entry in listed.items():
            try:
                blob = zf.read(name)
            except DAMAGED as exc:
                raise ValueError('Không đọc được %s trong backup: %s' % (name, exc))
            if sha256(blob) != entry['sha256'] or len(blob) != entry['size']:
                raise ValueError('File %s trong backup bị sửa (sha256 không khớp): từ chối restore' % name)
            data[name] = blob
    return manifest, data


def review_lesson(blob):
    """A lesson brought from another project waits for a person before the agent uses it."""
    try:
        lesson = json.loads(blob.decode('utf-8'))
    except (ValueError, UnicodeDecodeError):
        return blob
    if isinstance(lesson, dict) and lesson.get('status') == 'active':
        lesson['status'] = 'needs-review'
        return (json.dumps(lesson, ensure_ascii=False, indent=2) + '\n').encode('utf-8')
    return blob


def restore(core, path, root, dry_run=False, replace=False, user_home=None):
    """Plan, and unless dry_run apply. Returns a list of (action, path) with action new, same, replaced or kept."""
    root = Path(root).resolve()
    manifest, data = read_backup(path)
    carried_over = bool(manifest.get('only'))
    plan = []
    for name, blob in sorted(data.items()):
        target = safe_target(root, name, user_home)
        if carried_over and name.startswith('.ai-sdlc/lessons/'):
            blob = review_lesson(blob)
        if not target.exists():
            action = 'new'
        elif target.read_bytes() == blob:
            action = 'same'
        else:
            action = 'replaced' if replace else 'kept'
        plan.append((action, name, target, blob))
    if not dry_run:
        stamp = time.strftime('%Y%m%d-%H%M%S')
        for action, name, target, blob in plan:
            if action in ('same', 'kept'):
                continue
            if action == 'replaced':
                saved = root / '.ai-sdlc' / 'backup' / stamp / name
                saved.parent.mkdir(parents=True, exist_ok=True)
                saved.write_bytes(target.read_bytes())
            target.parent.mkdir(parents=True, exist_ok=True)
            if target.name in ('state.db', 'tracker.db'):  # leftovers of the old database would be replayed over the restored one
                for extra in ('-wal', '-shm'):
                    target.with_name(target.name + extra).unlink(missing_ok=True)
            target.write_bytes(blob)
    return [(a, n) for a, n, _, _ in plan]


def add_parsers(sub):
    back = sub.add_parser('backup', help='Save the ai-sdlc data of a project (lessons, memory, debt, settings) into one zip')
    back.add_argument('--out', type=Path, help='Output file (default: next to the project folder)')
    back.add_argument('--only', help='Comma separated parts: lessons, kb, memory')
    back.add_argument('--with-incidents', action='store_true', help='Include raw incidents (can hold long error text)')
    back.add_argument('--hub', action='store_true', help='Include the hub data of the project')
    back.add_argument('--user', action='store_true', help='Include ~/.ai-sdlc (never the vault)')
    rest = sub.add_parser('restore', help='Restore a backup after checking its hashes')
    rest.add_argument('file', type=Path)
    rest.add_argument('--dry-run', action='store_true', help='Show what would change, write nothing')
    rest.add_argument('--replace', action='store_true', help='Replace files that differ (the old copy is kept in .ai-sdlc/backup/)')
    rest.add_argument('--user', action='store_true', help='Also restore home/ entries into ~/.ai-sdlc')


def user_dir(flag):
    if not flag:
        return None
    home = os.environ.get('AISDLC_HOME')
    return Path(home) if home else Path.home() / '.ai-sdlc'


def main(core, args):
    root = Path(args.root)
    try:
        if args.command == 'backup':
            only = [p.strip() for p in args.only.split(',') if p.strip()] if args.only else None
            out, count = backup(core, root, args.out, only, args.with_incidents, args.hub, args.user, user_dir(args.user))
            print('Đã sao lưu %d file vào %s' % (count, out))
            return 0
        plan = restore(core, args.file, root, args.dry_run, args.replace, user_dir(args.user))
    except ValueError as exc:
        print('Không làm được: ' + core.plain(exc))
        return 2
    labels = {'new': 'thêm', 'same': 'giống', 'replaced': 'thay', 'kept': 'giữ (khác, dùng --replace để thay)'}
    for action, name in plan:
        print('%-8s %s' % (labels[action].split(' ')[0], name))
    counts = {a: sum(1 for x, _ in plan if x == a) for a in labels}
    print('%s: %d mới, %d thay, %d giữ nguyên bản đang có, %d giống' % ('Chạy thử' if args.dry_run else 'Đã restore', counts['new'], counts['replaced'], counts['kept'], counts['same']))
    return 0
