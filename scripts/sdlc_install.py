"""Install, upgrade and inspect AI SDLC in another project. Standard library only.

The desired state is built and validated in a temporary directory first; the project is written only
when that succeeds and no locally edited file would be lost.
"""
import datetime
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import shutil
import stat
import subprocess
import sys
import tempfile

DISTRIBUTION = '.ai-sdlc/distribution.json'
RECORD = '.ai-sdlc/install.json'
MANIFEST = 'generated/manifest.json'
STYLES = {
    'markdown': ('<!-- ai-sdlc:begin (managed; sửa ở ngoài khối này) -->', '<!-- ai-sdlc:end -->',
                 r'<!-- ai-sdlc:begin\b[^\n]*-->'),
    'hash': ('# ai-sdlc:begin (managed; sửa ở ngoài khối này)', '# ai-sdlc:end', r'# ai-sdlc:begin\b[^\n]*')}
PROFILE_SIGNS = [
    ('java-spring', r'(^|/)(build\.gradle(\.kts)?|pom\.xml|libs\.versions\.toml)$', r'org\.springframework|spring-boot'),
    ('typescript-node', r'(^|/)package\.json$', None),
    ('python-fastapi', r'(^|/)(pyproject\.toml|requirements[^/]*\.txt)$', r'(?i)\bfastapi\b'),
    ('csharp-aspnet', r'\.csproj$', r'Microsoft\.NET\.Sdk\.Web|Microsoft\.AspNetCore'),
    ('go', r'(^|/)go\.mod$', None),
    ('rust', r'(^|/)Cargo\.toml$', None),
    ('c-cpp', r'(^|/)(CMakeLists\.txt|conanfile\.(txt|py)|vcpkg\.json)$', None)]


class InstallError(ValueError):
    pass


def digest(data):
    """Hash with LF endings so a Windows checkout compares equal."""
    return hashlib.sha256(data.replace(b'\r\n', b'\n')).hexdigest()


def safe_path(name):
    path = PurePosixPath(name)
    if not name or path.is_absolute() or '..' in path.parts or '\\' in name or ':' in path.parts[0] or (
            path.parts[0] == '.git'):
        raise InstallError('Đường dẫn không hợp lệ: ' + repr(name))
    return path.as_posix()


def target_path(root, name):
    """Resolve a managed path and refuse to follow symlinks out of or inside the project."""
    current = Path(root)
    for part in PurePosixPath(safe_path(name)).parts:
        current = current / part
        if current.is_symlink():
            raise InstallError('Không ghi qua symlink: ' + str(current))
    return current


def read_bytes(root, name):
    path = target_path(root, name)
    if path.is_dir():
        raise InstallError('Cần file nhưng đang là thư mục: ' + name)
    return path.read_bytes() if path.is_file() else None


def parse_version(text):
    match = re.fullmatch(r'(\d+)\.(\d+)\.(\d+)', str(text).strip())
    if not match:
        raise InstallError('Phiên bản không hợp lệ: ' + str(text))
    return tuple(int(n) for n in match.groups())


def git(repo, *args):
    result = subprocess.run(['git', '-C', str(repo)] + list(args), stdin=subprocess.DEVNULL,
                            stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    return result.returncode, result.stdout.decode('utf-8', 'replace'), result.stderr.decode('utf-8', 'replace')


def public_url(url):
    """Keep only a shareable remote URL: no local path, no embedded credentials."""
    url = url.strip()
    if re.match(r'https?://', url):
        return re.sub(r'^(https?://)[^/@]*@', r'\1', url)
    return url if re.match(r'(ssh://|git@)', url) else None


# --- source side ---------------------------------------------------------------------------------

def is_source(root):
    return (Path(root) / DISTRIBUTION).is_file()


def source_files(source):
    if (Path(source) / '.git').exists():
        code, out, err = git(source, 'ls-files', '-z', '-c', '-o', '--exclude-standard')
        if code:
            raise InstallError('Không đọc được danh sách file nguồn: ' + err.strip())
        names = [n for n in out.split('\0') if n and (Path(source) / n).is_file()]
    else:
        names = [p.relative_to(source).as_posix() for p in Path(source).rglob('*') if p.is_file()]
    return sorted({n for n in names if '__pycache__' not in n and PurePosixPath(n).name != '.DS_Store'
                   and not n.startswith(('.ai-sdlc/runs/', '.ai-sdlc/backup/'))})


def matches(rule, name):
    return name.startswith(rule) if rule.endswith('/') else name == rule


def distribution_errors(source, dist=None):
    """Every source file must be installed or have a stated reason; nothing is dropped silently."""
    source = Path(source)
    dist = dist or json.loads((source / DISTRIBUTION).read_text(encoding='utf-8'))
    names = source_files(source)
    rules = [(r['from'], 'cài') for key in ('files', 'blocks', 'project_files') for r in dist[key]]
    rules += [(k, 'không cài') for k in dist['not_installed']]
    errors = ['Chưa khai trong distribution.json: ' + n for n in names if not any(matches(r, n) for r, _ in rules)]
    errors += ['Quy tắc không khớp file nào: ' + r for r, _ in rules if not any(matches(r, n) for n in names)]
    errors += ['Thiếu lý do không cài: ' + k for k, v in dist['not_installed'].items() if not str(v).strip()]
    targets = {}
    for name, (origin, _) in expand(source, dist, names).items():
        targets.setdefault(name, origin)
    for rule in dist['blocks'] + dist['project_files']:
        if rule['to'] in targets:
            errors.append('Hai quy tắc cùng ghi ' + rule['to'])
        targets[rule['to']] = rule['from']
    return errors


def expand(source, dist, names=None):
    """Target path -> (source path, optional group)."""
    result = {}
    for name in names if names is not None else source_files(source):
        if any(matches(k, name) for k in dist['not_installed']):
            continue
        for rule in dist['files']:
            if matches(rule['from'], name):
                target = rule['to'] + name[len(rule['from']):] if rule['from'].endswith('/') else rule['to']
                safe_path(target)
                if target in result:
                    raise InstallError('Hai quy tắc cùng ghi ' + target)
                result[target] = (name, rule.get('optional'))
    return result


def relink(text, origin, target, placed):
    """Rewrite relative markdown links so they still work at the installed location."""
    def fix(match):
        link, anchor = match.group(1), match.group(2) or ''
        if re.match(r'[a-z][a-z0-9+.-]*:|/', link, re.I):
            return match.group(0)
        absolute = os.path.normpath(os.path.join(os.path.dirname(origin), link)).replace('\\', '/')
        moved = absolute if absolute.startswith('generated/') else placed.get(absolute)
        if not moved:
            return match.group(0)
        return '](' + os.path.relpath(moved, os.path.dirname(target) or '.').replace('\\', '/') + anchor + ')'
    return re.sub(r'\]\(([^)#\s]+)(#[^)\s]*)?\)', fix, text)


def package(source, with_ci=True):
    """Return (managed files, managed blocks, initial project files, distribution)."""
    source = Path(source)
    dist = json.loads((source / DISTRIBUTION).read_text(encoding='utf-8'))
    errors = distribution_errors(source, dist)
    if errors:
        raise InstallError('; '.join(errors))
    plan = expand(source, dist)
    placed = {}
    for target, (origin, _) in plan.items():
        placed.setdefault(origin, target)
    files = {}
    for target, (origin, group) in sorted(plan.items()):
        if group == 'ci' and not with_ci:
            continue
        data = (source / origin).read_bytes().replace(b'\r\n', b'\n')
        if target.endswith('.md'):
            data = relink(data.decode('utf-8'), origin, target, placed).encode('utf-8')
        files[target] = data
    blocks = {}
    for rule in dist['blocks']:
        body = (source / rule['from']).read_text(encoding='utf-8').strip('\n')
        if rule['to'] == 'AGENTS.md':
            body = re.sub(r'\A# [^\n]*\n+', '## AI SDLC\n\n', body)
        blocks[rule['to']] = (rule['style'], body)
    initial = {r['to']: (source / r['from']).read_bytes().replace(b'\r\n', b'\n') for r in dist['project_files']}
    return files, blocks, initial, dist


def source_info(source):
    source = Path(source)
    info = {'engine': 'ai-sdlc', 'engine_version': (source / 'VERSION').read_text(encoding='utf-8').strip()}
    parse_version(info['engine_version'])
    code, commit, _ = git(source, 'rev-parse', 'HEAD') if (source / '.git').exists() else (1, '', '')
    info['source_commit'] = commit.strip() if not code else None
    info['source_dirty'] = bool(not code and git(source, 'status', '--porcelain')[1].strip())
    code, url, _ = git(source, 'remote', 'get-url', 'origin') if not code else (1, '', '')
    info['source_url'] = public_url(url) if not code else None
    return info


def changelog_between(source, old, new):
    path = Path(source) / 'CHANGELOG.md'
    parts = re.split(r'(?m)^(?=## \d+\.\d+\.\d+)', path.read_text(encoding='utf-8')) if path.is_file() else []
    found = []
    for part in parts:
        match = re.match(r'## (\d+\.\d+\.\d+)', part)
        if match and parse_version(old) < parse_version(match.group(1)) <= parse_version(new):
            found.append(part.strip())
    return found


# --- managed blocks ------------------------------------------------------------------------------

def find_block(text, style, name):
    _, end, pattern = STYLES[style]
    starts = list(re.finditer(pattern, text))
    if not starts and end not in text:
        return None
    if len(starts) != 1 or text.count(end) != 1 or text.index(end) < starts[0].end():
        raise InstallError('Khối ai-sdlc trong %s bị hỏng; sửa lại cặp begin/end' % name)
    stop = text.index(end)
    return starts[0].start(), stop + len(end), text[starts[0].end():stop].strip('\n')


def put_block(text, style, body, name):
    begin, end, _ = STYLES[style]
    block = begin + '\n' + body + '\n' + end
    found = find_block(text, style, name)
    if found:
        return text[:found[0]] + block + text[found[1]:]
    return text.rstrip('\n') + ('\n\n' if text.strip() else '') + block + '\n'


# --- target side ---------------------------------------------------------------------------------

def check_project(project, source, git_init=False):
    project = Path(project).expanduser()
    if not project.is_dir():
        raise InstallError('Không có thư mục: %s' % project)
    project = project.resolve()
    if source and project == Path(source).resolve() or is_source(project):
        raise InstallError('Đây là repo nguồn ai-sdlc, không phải project đích')
    code, top, _ = git(project, 'rev-parse', '--show-toplevel')
    if code:
        if not git_init:
            raise InstallError('Chưa phải git repository. Chạy `git init` trong project, hoặc thêm --git-init')
        return project, True
    if Path(top.strip()).resolve() != project:
        raise InstallError('Hãy trỏ vào thư mục gốc của git repository: ' + top.strip())
    return project, False


def read_record(project):
    data = read_bytes(project, RECORD)
    if data is None:
        return None
    try:
        record = json.loads(data.decode('utf-8'))
        parse_version(record['engine_version'])
        files = dict(record['managed_files'])
        blocks = dict(record.get('blocks', {}))
        for name in list(files) + list(blocks):
            safe_path(name)
        if not all(isinstance(v, str) for v in list(files.values()) + list(blocks.values())):
            raise ValueError('hash')
    except InstallError:
        raise
    except (ValueError, KeyError, TypeError, AttributeError) as exc:
        raise InstallError('%s bị hỏng: %s' % (RECORD, exc))
    return record


def detect_profiles(project):
    """Suggest stacks from build files only; a person confirms."""
    code, out, _ = git(project, 'ls-files', '-z', '-c', '-o', '--exclude-standard')
    names = [n for n in out.split('\0') if n and not re.search(r'(^|/)(node_modules|vendor|third_party)/', n)] if not code else []
    found = {}
    for profile, pattern, content in PROFILE_SIGNS:
        for name in names:
            path = Path(project) / name
            if not re.search(pattern, name) or path.is_symlink() or not path.is_file():
                continue
            if content is None or re.search(content, path.read_text(encoding='utf-8', errors='replace')):
                found.setdefault(profile, name)
    return found


def generated_state(project):
    """Return ({path: hash recorded by the manifest}, [paths edited or not ours])."""
    root = target_path(project, 'generated')
    if not root.exists():
        return {}, []
    manifest = read_bytes(project, MANIFEST)
    try:
        listed = dict(json.loads(manifest.decode('utf-8'))['files']) if manifest else {}
    except (ValueError, KeyError, TypeError):
        listed = {}
    known = {'generated/' + safe_path(k): v for k, v in listed.items()}
    foreign = []
    for path in sorted(root.rglob('*')):
        name = path.relative_to(project).as_posix()
        if name == MANIFEST or path.name == '.DS_Store' or path.is_dir() and not path.is_symlink():
            continue
        if path.is_symlink() or digest(path.read_bytes()) != known.get(name):
            foreign.append(name)
    if listed:
        known[MANIFEST] = digest(manifest)
    elif manifest:
        foreign.append(MANIFEST)
    return known, foreign


class Change:
    def __init__(self):
        self.write, self.delete, self.conflicts, self.notes, self.kept = {}, [], [], [], []


def build(core, project, source, record, options):
    """Build and validate the desired state in a temporary directory, then diff it with the project."""
    files, blocks, initial, dist = package(source, options['ci'])
    old_files = (record or {}).get('managed_files', {})
    old_blocks = (record or {}).get('blocks', {})
    legacy = dist.get('legacy_hashes', {})
    policy = options['on_conflict']
    change = Change()
    desired = {}

    def resolve(name, why):
        change.conflicts.append((name, why))
        if policy == 'keep':
            change.kept.append(name)
        return policy == 'keep'

    for name, data in files.items():
        current = read_bytes(project, name)
        allowed = {digest(data), old_files.get(name)} | set(legacy.get(name, []))
        if current is not None and digest(current) not in allowed and resolve(
                name, 'đã sửa tay sau khi cài' if name in old_files else 'đã có sẵn, không do ai-sdlc cài'):
            data = current
        desired[name] = data
    new_blocks = {}
    for name, (style, body) in blocks.items():
        path = Path(project) / name
        if name == 'CLAUDE.md' and path.is_symlink():
            change.notes.append('CLAUDE.md là symlink nên giữ nguyên; kiểm tra rằng nó dẫn tới AGENTS.md')
            continue
        raw = read_bytes(project, name)
        text = raw.decode('utf-8').replace('\r\n', '\n') if raw is not None else ''
        found = find_block(text, style, name)
        if name == 'CLAUDE.md' and not found and re.search(r'(?m)^@(\./)?AGENTS\.md\s*$', text):
            change.notes.append('CLAUDE.md đã trỏ tới AGENTS.md nên giữ nguyên')
            continue
        new_blocks[name] = digest(body.encode('utf-8'))
        if found:
            allowed = {new_blocks[name], old_blocks.get(name)} | set(legacy.get(name, []))
            if digest(found[2].encode('utf-8')) not in allowed and resolve(
                    name, 'khối ai-sdlc đã sửa tay; chuyển phần riêng ra ngoài khối rồi chạy lại'):
                desired[name] = raw
                continue
            if found[2] == body:
                desired[name] = raw
                continue
        desired[name] = put_block(text, style, body, name).encode('utf-8')
    for name, data in initial.items():
        current = read_bytes(project, name)
        desired[name] = data if current is None else current
    side_files = ('.claude/settings.json', '.cursorignore')
    for name in side_files:
        current = read_bytes(project, name)
        if current is not None:
            desired[name] = current
    known_generated, foreign = generated_state(project)
    for name in foreign:
        resolve(name, 'nằm trong generated/ nhưng không khớp bản đã sinh')
    for name, recorded in sorted(old_files.items()):
        if name in desired or name in side_files:
            continue
        current = read_bytes(project, name)
        if current is None:
            continue
        if digest(current) == recorded:
            change.delete.append(name)
        else:
            change.notes.append('Bản mới không còn %s; giữ lại vì bạn đã sửa' % name)

    with tempfile.TemporaryDirectory(prefix='ai-sdlc-') as temp:
        stage = Path(temp)
        for name, data in desired.items():
            path = stage / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)
        if (Path(project) / '.cursor').is_dir():
            (stage / '.cursor').mkdir()
        project_file = stage / '.ai-sdlc/project.json'
        config = json.loads(project_file.read_text(encoding='utf-8'))
        if options['profiles'] is not None:
            unknown = set(options['profiles']) - {p['id'] for p in core.read_json(stage / '.ai-sdlc/catalog.json')['profiles']}
            if unknown:
                raise InstallError('Không có profile: ' + ', '.join(sorted(unknown)))
            if config.get('profiles') != options['profiles']:
                config['profiles'] = options['profiles']
                project_file.write_text(json.dumps(config, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')
        token_data = core.load_token_options(stage)
        chosen = options['tokens']
        if chosen is None and 'token_options' in config.get('optimize', {}):
            ids = [o['id'] for o in token_data['options']]
            dropped = [i for i in config['optimize']['token_options'] if i not in ids]
            chosen = [i for i in ids if i in config['optimize']['token_options']]
            if dropped:
                change.notes.append('Lựa chọn token không còn trong bản mới: ' + ', '.join(dropped))
        if chosen is not None:
            before = project_file.read_bytes()
            core.apply_token_options(stage, chosen)
            after = json.loads(project_file.read_text(encoding='utf-8'))
            if record is None and desired['.ai-sdlc/project.json'] == initial['.ai-sdlc/project.json']:
                after['revision'] = json.loads(before.decode('utf-8'))['revision']
                project_file.write_text(json.dumps(after, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')
            elif after == json.loads(before.decode('utf-8')):
                project_file.write_bytes(before)
        core.generate(stage)
        errors = core.installed_errors(stage)
        if errors:
            raise InstallError('Bản dựng thử không hợp lệ, chưa ghi gì: ' + '; '.join(errors))
        final = {p.relative_to(stage).as_posix(): p.read_bytes() for p in stage.rglob('*') if p.is_file()}

    info = source_info(source)
    info['ci'] = options['ci']
    info['managed_files'] = {n: digest(d) for n, d in sorted(files.items())}
    info['blocks'] = dict(sorted(new_blocks.items()))
    final[RECORD] = (json.dumps(info, ensure_ascii=False, indent=2) + '\n').encode('utf-8')
    strangers = [n for n in foreign if n not in final and n not in known_generated]
    if strangers:
        raise InstallError('generated/ có file không phải của ai-sdlc, nên không đụng tới: %s. '
                           'Chuyển chúng sang thư mục khác rồi chạy lại' % ', '.join(strangers[:5]))
    stale = [n for n in known_generated if n not in final and (n not in foreign or policy == 'replace')]
    for name in stale:
        if read_bytes(project, name) is not None:
            change.delete.append(name)
    for name, data in sorted(final.items()):
        current = read_bytes(project, name)
        if current is None or current.replace(b'\r\n', b'\n') != data.replace(b'\r\n', b'\n'):
            if name in foreign and policy == 'keep':
                raise InstallError('generated/ không giữ bản sửa tay được (%s). Sửa nguồn trong .ai-sdlc/, '
                                   'hoặc dùng --on-conflict replace để sao lưu rồi sinh lại' % name)
            change.write[name] = (data, current is None)
    return change, info


def store(path, data):
    path.parent.mkdir(parents=True, exist_ok=True)
    temp = path.with_name(path.name + '.ai-sdlc-tmp')
    temp.write_bytes(data)
    if path.exists():
        os.chmod(str(temp), stat.S_IMODE(path.stat().st_mode))
    os.replace(str(temp), str(path))


def apply(project, change):
    """Write the change; on any error put every touched file back."""
    saved = {}
    backup = None
    try:
        if change.conflicts:
            stamp = datetime.datetime.now(datetime.timezone.utc).strftime('%Y%m%dT%H%M%S%fZ')
            replaced = [n for n, _ in change.conflicts if n in change.write or n in change.delete]
            if replaced:
                backup = '.ai-sdlc/backup/' + stamp
                store(target_path(project, '.ai-sdlc/backup/.gitignore'), b'*\n')
                for name in replaced:
                    store(target_path(project, backup + '/' + name), read_bytes(project, name))
        # The install record goes last, so an interrupted run is never recorded as complete.
        for name in sorted(change.write, key=lambda n: (n == RECORD, n)):
            path = target_path(project, name)
            saved[name] = read_bytes(project, name)
            store(path, change.write[name][0])
        for name in change.delete:
            path = target_path(project, name)
            saved[name] = read_bytes(project, name)
            path.unlink()
            parent = path.parent
            while parent != Path(project) and not any(parent.iterdir()):
                parent.rmdir()
                parent = parent.parent
    except BaseException:
        for name, data in saved.items():
            path = Path(project) / name
            if data is not None:
                store(path, data)
            elif path.exists():
                path.unlink()
        raise
    return backup


def describe(change, verbose=True):
    new = [n for n, (_, fresh) in change.write.items() if fresh]
    edit = [n for n, (_, fresh) in change.write.items() if not fresh]
    print('Tạo mới %d, cập nhật %d, xóa %d file.' % (len(new), len(edit), len(change.delete)))
    if verbose:
        for label, names in (('+', new), ('~', edit), ('-', change.delete)):
            groups = {}
            for name in names:
                key = '/'.join(name.split('/')[:2]) + '/' if name.count('/') > 1 else name
                groups.setdefault(key, []).append(name)
            for key, members in sorted(groups.items()):
                print('  %s %s' % (label, '%s (%d file)' % (key, len(members)) if len(members) > 1 else members[0]))
    for note in change.notes:
        print('Lưu ý: ' + note)


def ask(prompt):
    return input(prompt).strip()


def choose_profiles(core, project, source, given, interactive):
    ids = [p['id'] for p in core.read_json(Path(source) / '.ai-sdlc/catalog.json')['profiles']]
    if given is not None:
        return [] if given in ('', 'none') else [p for p in re.split(r'[,\s]+', given) if p]
    found = detect_profiles(project)
    for profile, name in found.items():
        print('Phát hiện stack %s (từ %s)' % (profile, name))
    if not interactive:
        if not found:
            print('Chưa chọn stack. Thêm --profiles ' + ','.join(ids[:2]) + ' hoặc sửa project.json sau.')
        return list(found)
    print('Stack có sẵn: ' + ', '.join('%d=%s' % (n, i) for n, i in enumerate(ids, 1)))
    answer = ask('Chọn stack, cách nhau bằng dấu phẩy (Enter = %s): ' % (', '.join(found) or 'để trống'))
    if not answer:
        return list(found)
    picked = []
    for part in re.split(r'[,\s]+', answer):
        value = ids[int(part) - 1] if part.isdigit() and 1 <= int(part) <= len(ids) else part
        if value not in ids:
            raise InstallError('Không có stack: ' + part)
        if value not in picked:
            picked.append(value)
    return picked


def choose_tokens(core, source, given, interactive):
    data = core.load_token_options(source)
    if given is not None:
        return core.parse_selection(data, given)
    if not interactive:
        print('Chưa chọn mục tiết kiệm token: hỏi người dùng rồi chạy '
              '`python3 scripts/sdlc.py token-options --select <id,id>`.')
        return None
    print('\nCông cụ tiết kiệm token:\n' + core.render_token_options(data))
    return core.parse_selection(data, ask('Chọn số hoặc id (Enter = đề xuất, 0 = không chọn): '))


def stop_on_conflict(change):
    sys.stdout.flush()
    print('Chưa ghi gì. %d file cần bạn quyết định:' % len(change.conflicts), file=sys.stderr)
    for name, why in change.conflicts:
        print('  ! %s: %s' % (name, why), file=sys.stderr)
    print('Chạy lại với --on-conflict keep (giữ bản của bạn) hoặc --on-conflict replace '
          '(lưu bản của bạn vào .ai-sdlc/backup/ rồi thay).', file=sys.stderr)
    return 1


def init(core, source, args):
    interactive = sys.stdin.isatty() and not args.yes
    project, need_git = check_project(args.project, source, args.git_init)
    record = read_record(project)
    if record:
        raise InstallError('Đã cài bản %s. Dùng lệnh upgrade.' % record['engine_version'])
    info = source_info(source)
    print('Cài AI SDLC %s vào %s' % (info['engine_version'], project))
    if need_git and not args.dry_run:
        code, _, err = git(project, 'init')
        if code:
            raise InstallError('git init lỗi: ' + err.strip())
    existing = read_bytes(project, '.ai-sdlc/project.json') is not None
    profiles = None if existing and args.profiles is None else choose_profiles(
        core, project, source, args.profiles, interactive)
    tokens = choose_tokens(core, source, args.token_options, interactive)
    change, _ = build(core, project, source, None, {
        'ci': not args.no_ci, 'on_conflict': args.on_conflict, 'profiles': profiles, 'tokens': tokens})
    if change.conflicts and args.on_conflict == 'stop':
        if args.dry_run:
            describe(change)
        return stop_on_conflict(change)
    describe(change)
    if args.dry_run:
        print('Chạy thử: chưa ghi gì.')
        return 0
    if interactive and ask('Ghi vào project? (y/N): ').lower() not in ('y', 'yes', 'c', 'co', 'có'):
        print('Đã dừng, chưa ghi gì.')
        return 1
    backup = apply(project, change)
    if backup:
        print('Bản cũ được lưu ở ' + backup)
    if info['source_dirty']:
        print('Lưu ý: nguồn ai-sdlc có thay đổi chưa commit; install.json ghi source_dirty=true.')
    code = status(core, project, quiet=True)
    print('\nViệc tiếp theo:\n'
          '  1. Dán prompt trong .ai-sdlc/templates/init-prompt.md vào phiên AI để điền context và lệnh build/test.\n'
          '  2. Người phụ trách duyệt project.json rồi tự đổi status sang "configured".\n'
          '  3. Tự xem lại và commit các file vừa thêm; lệnh này không commit.')
    return code


def upgrade(core, source, args):
    project, _ = check_project(args.project, source)
    record = read_record(project)
    if not record:
        raise InstallError('Chưa có %s. Dùng lệnh init.' % RECORD)
    info = source_info(source)
    old, new = record['engine_version'], info['engine_version']
    if parse_version(new) < parse_version(old) and not args.allow_downgrade:
        raise InstallError('Nguồn là %s, cũ hơn bản đang cài %s. Muốn hạ thì thêm --allow-downgrade' % (new, old))
    change, info = build(core, project, source, record, {
        'ci': False if args.no_ci else record.get('ci', True), 'on_conflict': args.on_conflict,
        'profiles': None, 'tokens': None})
    if not [n for n in change.write if n != RECORD] and not change.delete and not change.conflicts and old == new:
        print('Đã là bản mới nhất của nguồn: ' + new)
        return 0
    print('Nâng cấp %s -> %s' % (old, new) if old != new else 'Cập nhật nội dung trong cùng bản ' + new)
    for entry in changelog_between(source, old, new):
        print('\n' + entry)
    print()
    if change.conflicts and args.on_conflict == 'stop':
        if args.dry_run:
            describe(change)
        return stop_on_conflict(change)
    describe(change)
    if args.dry_run:
        print('Chạy thử: chưa ghi gì.')
        return 0
    if sys.stdin.isatty() and not args.yes and ask('Ghi vào project? (y/N): ').lower() not in ('y', 'yes', 'c', 'co', 'có'):
        print('Đã dừng, chưa ghi gì.')
        return 1
    backup = apply(project, change)
    if backup:
        print('Bản cũ được lưu ở ' + backup)
    for name in change.kept:
        print('Giữ bản của bạn, chưa có nội dung mới: ' + name)
    code = status(core, project, quiet=True)
    print('Xem lại bằng `git diff` rồi tự commit; lệnh này không commit.')
    return 0 if change.kept else code


def local_state(project, record):
    changed, missing = [], []
    for name, recorded in sorted(record['managed_files'].items()):
        data = read_bytes(project, name)
        if data is None:
            missing.append(name)
        elif digest(data) != recorded:
            changed.append(name)
    for name, recorded in sorted(record.get('blocks', {}).items()):
        data = read_bytes(project, name)
        style = 'hash' if name == '.gitattributes' else 'markdown'
        found = find_block(data.decode('utf-8').replace('\r\n', '\n'), style, name) if data is not None else None
        if not found:
            missing.append(name + ' (khối ai-sdlc)')
        elif digest(found[2].encode('utf-8')) != recorded:
            changed.append(name + ' (khối ai-sdlc)')
    return changed, missing


def status(core, project, quiet=False):
    record = read_record(project)
    if not record:
        raise InstallError('Chưa cài AI SDLC ở đây (thiếu %s)' % RECORD)
    changed, missing = local_state(project, record)
    errors = core.installed_errors(project)
    if not quiet:
        config = core.read_json(Path(project) / '.ai-sdlc/project.json')
        print('AI SDLC %s; nguồn %s%s' % (record['engine_version'], (record.get('source_commit') or 'không rõ')[:12],
                                          ' + thay đổi chưa commit' if record.get('source_dirty') else ''))
        print('Cấu hình: %s; stack: %s; tiết kiệm token: %s' % (
            config.get('status'), ', '.join(config.get('profiles') or []) or 'chưa chọn',
            ', '.join(config.get('optimize', {}).get('token_options', [])) or 'chưa chọn'))
    for label, names in (('Đã sửa tay', changed), ('Bị thiếu', missing), ('Lỗi', errors)):
        for name in names:
            print('%s: %s' % (label, name))
    ok = not changed and not missing and not errors
    print('Kiểm tra bản cài: %s (%d file, %d khối)' % ('PASS' if ok else 'FAIL', len(record['managed_files']),
                                                  len(record.get('blocks', {}))))
    return 0 if ok else 1


def version(root):
    if is_source(root):
        info = source_info(root)
        print('Nguồn ai-sdlc %s; commit %s%s' % (info['engine_version'], (info['source_commit'] or 'không rõ')[:12],
                                                 ' + thay đổi chưa commit' if info['source_dirty'] else ''))
        tags = [t for t in git(root, 'tag', '--list', 'v*', '--sort=-v:refname')[1].split() if t]
        print('Bản đã gắn tag: ' + (', '.join(tags) or 'chưa có'))
        return 0
    record = read_record(root)
    if not record:
        raise InstallError('Chưa cài AI SDLC ở đây (thiếu %s)' % RECORD)
    print('Đang cài ai-sdlc %s; commit nguồn %s' % (record['engine_version'], (record.get('source_commit') or 'không rõ')[:12]))
    return 0


def run_other_source(location, ref, command, extra):
    """Run the installer that belongs to the requested source version, not this one."""
    with tempfile.TemporaryDirectory(prefix='ai-sdlc-src-') as temp:
        work = Path(location).expanduser()
        if ref or not work.is_dir():
            if str(location).startswith('-') or (ref or '').startswith('-'):
                raise InstallError('Nguồn hoặc ref không hợp lệ')
            origin = git(work, 'remote', 'get-url', 'origin')[1].strip() if work.is_dir() else ''
            clone = Path(temp) / 'source'
            done = subprocess.run(['git', 'clone', '-q', '--no-hardlinks', '--', str(work if work.is_dir() else location),
                                   str(clone)], stdin=subprocess.DEVNULL, stderr=subprocess.PIPE)
            if done.returncode:
                raise InstallError('Không lấy được nguồn: ' + done.stderr.decode('utf-8', 'replace').strip())
            if ref:
                code, commit, _ = git(clone, 'rev-parse', '--verify', '--end-of-options', ref + '^{commit}')
                if code:
                    raise InstallError('Không có phiên bản %s ở nguồn' % ref)
                code, _, err = git(clone, 'checkout', '-q', '--detach', commit.strip())
                if code:
                    raise InstallError(err.strip())
            if origin:
                git(clone, 'remote', 'set-url', 'origin', origin)
            work = clone
        if not is_source(work):
            raise InstallError('Nguồn này chưa có bộ cài (cần ai-sdlc từ 0.2.0): %s' % (ref or location))
        return subprocess.call([sys.executable, str(work / 'scripts/sdlc.py'), command] + extra)


def add_parsers(sub):
    for name, text in (('init', 'Install AI SDLC into a project'), ('upgrade', 'Upgrade an installed project')):
        parser = sub.add_parser(name, help=text)
        parser.add_argument('project', nargs='?' if name == 'upgrade' else None,
                            help='Project root' + (' (default: the project holding this script)' if name == 'upgrade' else ''))
        parser.add_argument('--source', help='Path or git URL of ai-sdlc (default: the repository holding this script)')
        parser.add_argument('--ref', help='Tag, branch or commit of the source, e.g. v0.2.0')
        parser.add_argument('--dry-run', action='store_true', help='Validate and show the change, write nothing')
        parser.add_argument('--yes', action='store_true', help='Do not ask questions')
        parser.add_argument('--no-ci', action='store_true', help='Do not install the GitHub workflow')
        parser.add_argument('--on-conflict', choices=('stop', 'keep', 'replace'), default='stop',
                            help='What to do with files you edited (default: stop before writing)')
        if name == 'init':
            parser.add_argument('--git-init', action='store_true', help='Create the git repository if missing')
            parser.add_argument('--profiles', help='Comma separated stacks, or none')
            parser.add_argument('--token-options', help='Comma separated ids, "recommended" or "none"')
        else:
            parser.add_argument('--allow-downgrade', action='store_true')
    sub.add_parser('status', help='Check the installed files and version').add_argument('project', nargs='?')
    sub.add_parser('version', help='Show the source or installed version').add_argument('project', nargs='?')


def main(core, args):
    root = Path(args.root).resolve()
    if args.command == 'version':
        return version(Path(args.project).resolve() if args.project else root)
    if args.command == 'status':
        project = Path(args.project).resolve() if args.project else root
        if is_source(project):
            raise InstallError('Đây là repo nguồn; dùng `status <project>` hoặc `version`')
        return status(core, project)
    if args.command == 'upgrade' and not args.project:
        if is_source(root):
            raise InstallError('Thiếu đường dẫn project: upgrade <project>')
        args.project = str(root)
    location = args.source
    if not location:
        if not is_source(root):
            known = (read_record(root) or {}).get('source_url')
            raise InstallError('Thiếu --source <đường dẫn hoặc URL của ai-sdlc>' + (
                '. Bản đang cài lấy từ ' + known if known else ''))
        if not args.ref:
            return (init if args.command == 'init' else upgrade)(core, root, args)
        location = str(root)
    extra = [str(Path(args.project).expanduser().resolve()), '--on-conflict', args.on_conflict]
    extra += [flag for flag, on in (('--dry-run', args.dry_run), ('--yes', args.yes), ('--no-ci', args.no_ci),
                                    ('--git-init', getattr(args, 'git_init', False)),
                                    ('--allow-downgrade', getattr(args, 'allow_downgrade', False))) if on]
    for flag, value in (('--profiles', getattr(args, 'profiles', None)),
                        ('--token-options', getattr(args, 'token_options', None))):
        if value is not None:
            extra += [flag, value]
    return run_other_source(location, args.ref, args.command, extra)
