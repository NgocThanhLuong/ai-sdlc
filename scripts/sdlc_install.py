"""Install, upgrade, remove and inspect AI SDLC in another project. Standard library only.

The desired state is built and validated in a temporary directory first; the project is written only
when that succeeds and no locally edited file would be lost.
"""
import datetime
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import shlex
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
    ('c-cpp', r'(^|/)(CMakeLists\.txt|conanfile\.(txt|py)|vcpkg\.json)$', None),
    ('swift', r'(^|/)Package\.swift$|\.xcodeproj/project\.pbxproj$', None)]
# Projects without a build file we know (scripts, a build.sh) are recognized by their source files.
SOURCE_SIGNS = {'swift': r'\.swift$', 'python-fastapi': r'\.py$', 'java-spring': r'\.(java|kt)$', 'csharp-aspnet': r'\.cs$',
                'typescript-node': r'\.(ts|tsx|js|jsx|mjs|cjs|vue|svelte)$', 'go': r'\.go$', 'rust': r'\.rs$',
                'c-cpp': r'\.(c|cc|cpp|cxx)$'}
SOURCE_MIN_FILES, SOURCE_MIN_SHARE = 3, 0.1  # a stray script does not make a stack


class InstallError(ValueError):
    pass


class Stopped(InstallError):
    """The person chose to stop; nothing went wrong."""


# Nothing outside this list is ever deleted, whatever install.json says.
OWNED = re.compile(r'\.ai-sdlc/((catalog|workflows|review-checks|token-options)\.json|CHANGELOG\.md|'
                   r'(skills|schemas|examples|docs|templates|licenses|agents)/.+)|\.claude/skills/([^/]+-ai|harness|harness-evolve)/.+|'
                   r'\.agents/skills/([^/]+-ai|harness)/.+|\.codex/(agents/harness-[a-z]+\.toml|config\.toml)|'
                   r'\.(claude|cursor)/agents/sdlc-[a-z-]+\.md|\.codex/agents/sdlc-[a-z-]+\.toml|\.github/agents/sdlc-[a-z-]+\.agent\.md|'
                   r'\.cursor/rules/ai-sdlc\.mdc|'
                   r'\.github/(agents|references)/[^/]+\.md|\.github/skills/[^/]+/.+|generated/.+|'
                   r'scripts/sdlc(_install|_learn|_backup|_gate|_wire|_tips)?\.py|\.github/workflows/ai-sdlc\.yml')
PY = 'python' if os.name == 'nt' else 'python3'  # the name to type in the commands we suggest
# The exact block `sdlc.py mcp enable` puts in .codex/config.toml (sdlc_wire.codex_block).
CODEX_MCP = re.compile(r'\n?# ai-sdlc:begin\n\[mcp_servers\.ai-sdlc\]\ncommand = "[^"\n]*aisdlc(\.(?i:exe))?"\nargs = \["mcp"\]\n# ai-sdlc:end\n')
BLOCK_FILES = {'AGENTS.md': 'markdown', 'CLAUDE.md': 'markdown', '.gitattributes': 'hash'}


def say(*parts, file=None):
    """Print without terminal control characters that a file name could carry."""
    text = ' '.join(str(p) for p in parts)
    print(re.sub('[\x00-\x08\x0b-\x1f\x7f-\x9f\u202a-\u202e\u2066-\u2069]', '?', text), file=file or sys.stdout)


def digest(data):
    """Hash with LF endings so a Windows checkout compares equal."""
    return hashlib.sha256(data.replace(b'\r\n', b'\n')).hexdigest()


def safe_path(name):
    path = PurePosixPath(name)
    if not name or path.is_absolute() or '..' in path.parts or '\\' in name or ':' in path.parts[0] or any(
            part.casefold() == '.git' for part in path.parts):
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
    result = subprocess.run(['git', '-C', str(repo), '-c', 'core.fsmonitor=false', '-c',
                             'core.hooksPath=' + os.devnull] + list(args), stdin=subprocess.DEVNULL,
                            stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    return result.returncode, result.stdout.decode('utf-8', 'replace'), result.stderr.decode('utf-8', 'replace')


def without_mcp(name, data):
    """(content, block): the entry `mcp enable` added to Codex's own config is not an edit of the installed file."""
    if name != '.codex/config.toml' or not data:
        return data, b''
    text = data.decode('utf-8').replace('\r\n', '\n')
    block = CODEX_MCP.search(text)
    return (text.replace(block.group(0), '').encode('utf-8'), block.group(0).encode('utf-8')) if block else (data, b'')


def public_url(url):
    """Keep only a shareable remote URL: no local path, no embedded credentials."""
    url = url.strip()
    if re.match(r'https?://', url):
        return re.sub(r'^(https?://)[^/@]*@', r'\1', url)
    return url if re.match(r'(ssh://|git@)', url) else None


# --- source side ---------------------------------------------------------------------------------

def is_source(root):
    return (Path(root) / DISTRIBUTION).is_file()


# Folders an editor or test run creates in an unpacked copy (no .git to filter them); never installed.
TOOL_CACHES = {'__pycache__', '.mypy_cache', '.pytest_cache', '.ruff_cache', '.venv'}


def source_files(source):
    if (Path(source) / '.git').exists():
        code, out, err = git(source, 'ls-files', '-z', '-c', '-o', '--exclude-standard')
        if code:
            raise InstallError('Không đọc được danh sách file nguồn: ' + err.strip())
        names = [n for n in out.split('\0') if n and (Path(source) / n).is_file()]
    else:
        names = [p.relative_to(source).as_posix() for p in Path(source).rglob('*') if p.is_file()]
    return sorted({n for n in names if not TOOL_CACHES.intersection(PurePosixPath(n).parts)
                   and PurePosixPath(n).name != '.DS_Store'
                   and not n.startswith(('.ai-sdlc/runs/', '.ai-sdlc/backup/'))})


def matches(rule, name):
    return name.startswith(rule) if rule.endswith('/') else name == rule


def distribution_errors(source, dist=None):
    """Every source file must be installed or have a stated reason; nothing is dropped silently."""
    source = Path(source)
    dist = dist or json.loads((source / DISTRIBUTION).read_text(encoding='utf-8'))
    names = source_files(source)
    rules = [(r['from'], 'cài') for key in ('files', 'blocks', 'project_files') for r in dist[key]]
    rules += [(e['from'], 'cài') for r in dist['blocks'] for e in r.get('append', [])]
    rules += [(k, 'không cài') for k in dist['not_installed']]
    errors = ['Chưa khai trong distribution.json: ' + n for n in names if not any(matches(r, n) for r, _ in rules)]
    errors += ['Quy tắc không khớp file nào: ' + r for r, _ in rules if not any(matches(r, n) for n in names)]
    errors += ['Thiếu lý do không cài: ' + k for k, v in dist['not_installed'].items() if not str(v).strip()]
    targets = {}
    for name, (origin, _) in expand(source, dist, names).items():
        targets.setdefault(name, origin)
    errors += ['Đích cài ngoài phạm vi OWNED: ' + t for t in targets if not OWNED.fullmatch(t)]
    errors += ['Khối cài ngoài BLOCK_FILES: ' + r['to'] for r in dist['blocks'] if BLOCK_FILES.get(r['to']) != r['style']]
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


AGENT_TARGETS = {  # provider -> (folder, extension)
    'claude': ('.claude/agents/', '.md'), 'grok': ('.cursor/agents/', '.md'),
    'codex': ('.codex/agents/', '.toml'), 'copilot': ('.github/agents/', '.agent.md')}


def split_agent(text):
    head, _, body = text.partition('\n---\n')
    meta = dict(line.split(': ', 1) for line in head.splitlines()[1:] if ': ' in line)
    return meta, body.strip('\n')


def render_agent(provider, meta, body):
    name, desc = 'sdlc-' + meta['name'], meta['description']
    if provider == 'claude':
        return '---\nname: %s\ndescription: %s\ntools: Read, Glob, Grep\nmodel: inherit\n---\n%s\n' % (name, desc, body)
    if provider == 'grok':  # fields from docs.grok.com/build, read 2026-12-23
        return '---\nname: %s\ndescription: %s\nmodel: inherit\nreadonly: true\nis_background: false\n---\n%s\n' % (name, desc, body)
    if provider == 'copilot':  # tool aliases not yet checked against Copilot
        return '---\nname: %s\ndescription: %s\ntools: [read, search]\n---\n%s\n' % (name, desc, body)
    return 'name = %s\ndescription = %s\ndeveloper_instructions = %s\nsandbox_mode = "read-only"\n' % (
        json.dumps(name.replace('-', '_')), json.dumps(desc), json.dumps(body))


def agent_files(source, groups):
    """One canonical definition per review role (templates/agents/), rendered for every selected tool."""
    out = {}
    for path in sorted((Path(source) / 'templates/agents').glob('*.md')):
        meta, body = split_agent(path.read_text(encoding='utf-8').replace('\r\n', '\n'))
        for provider, (folder, ext) in AGENT_TARGETS.items():
            if groups is None or provider in groups:
                out['%ssdlc-%s%s' % (folder, meta['name'], ext)] = render_agent(provider, meta, body).encode('utf-8')
    return out


def package(source, groups=None):
    """Return (managed files, managed blocks, initial project files, distribution). No groups means everything."""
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
        if group and groups is not None and group not in groups:
            continue
        data = (source / origin).read_bytes().replace(b'\r\n', b'\n')
        if target.endswith('.md') and not origin.startswith('vendor/'):  # third-party text stays as packaged
            data = relink(data.decode('utf-8'), origin, target, placed).encode('utf-8')
        files[target] = data
    files.update(agent_files(source, groups))
    blocks = {}
    for rule in dist['blocks']:
        if rule.get('optional') and groups is not None and rule['optional'] not in groups:
            continue
        body = (source / rule['from']).read_text(encoding='utf-8').strip('\n')
        for extra in rule.get('append', []):
            if groups is None or extra['optional'] in groups:
                body += '\n' + (source / extra['from']).read_text(encoding='utf-8').strip('\n')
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
    if linked_repo(project):
        return project, False
    code, top, _ = git(project, 'rev-parse', '--show-toplevel')
    if code:
        if not git_init:
            raise InstallError('Chưa phải git repository. Chạy `git init` trong project, hoặc thêm --git-init')
        return project, True
    if Path(top.strip()).resolve() != project:
        raise InstallError('Hãy trỏ vào thư mục gốc của git repository: ' + top.strip())
    return project, False


def linked_repo(project):
    """The repository a linked context folder points to (absolute path), or None."""
    raw = read_bytes(project, '.ai-sdlc/project.json')
    try:
        link = (json.loads(raw.decode('utf-8')).get('linked') or {}).get('repo') if raw else None
    except ValueError:
        return None
    return (Path(project) / link).resolve() if link else None


def check_context(context, repo, source):
    """Context folder for --linked: outside the repository, which is only read."""
    context, repo = Path(context).expanduser(), Path(repo).expanduser()
    if not context.is_dir():
        raise InstallError('Không có thư mục context: %s' % context)
    context = context.resolve()
    if not repo.is_dir():
        raise InstallError('Không có thư mục repo: %s' % repo)
    repo = repo.resolve()
    code, top, _ = git(repo, 'rev-parse', '--show-toplevel')
    if code or Path(top.strip()).resolve() != repo:
        raise InstallError('--linked phải trỏ vào thư mục gốc của một git repository: %s' % repo)
    if context == repo or repo in context.parents:
        raise InstallError('Thư mục context phải nằm ngoài repo: --linked không ghi gì vào repo')
    if is_source(context) or (source and context == Path(source).resolve()):
        raise InstallError('Đây là repo nguồn ai-sdlc, không phải thư mục context')
    return context, repo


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
        record['ignored'] = sorted(n for n in files if not OWNED.fullmatch(n))
        record['managed_files'] = {n: v for n, v in files.items() if n not in record['ignored']}
        record['blocks'] = {n: v for n, v in blocks.items() if n in BLOCK_FILES}
    except InstallError:
        raise
    except (ValueError, KeyError, TypeError, AttributeError) as exc:
        raise InstallError('%s bị hỏng: %s' % (RECORD, exc))
    return record


def detect_profiles(project):
    """{profile: what gave it away}, from build files first, then from the source files. A person confirms."""
    code, out, _ = git(project, 'ls-files', '-z', '-c', '-o', '--exclude-standard')
    names = [n for n in out.split('\0') if n and not re.search(r'(^|/)(node_modules|vendor|third_party)/', n)] if not code else []
    found = {}
    for profile, pattern, content in PROFILE_SIGNS:
        for name in names:
            path = Path(project) / name
            if not re.search(pattern, name) or path.is_symlink() or not path.is_file():
                continue
            if content is None or re.search(content, path.read_text(encoding='utf-8', errors='replace')):
                found.setdefault(profile, 'file ' + name)
    sources = [n for n in names if not OWNED.fullmatch(n)]
    counts = {p: sum(bool(re.search(pattern, n)) for n in sources) for p, pattern in SOURCE_SIGNS.items()}
    for profile, count in sorted(counts.items(), key=lambda item: -item[1]):
        if count >= SOURCE_MIN_FILES and count >= SOURCE_MIN_SHARE * sum(counts.values()):
            found.setdefault(profile, '%d file mã nguồn' % count)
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


PROVIDERS = ('claude', 'codex', 'copilot', 'grok')


def groups_of(options):
    """Translate the choices into the optional groups of distribution.json."""
    providers, harness = set(options['providers']), options['harness']
    groups = {'ci'} if options['ci'] else set()
    groups |= {'claude'} & providers
    groups |= providers
    if providers & {'codex', 'copilot', 'grok'}:  # all three read .agents/skills, so one copy serves them
        groups.add('agents')
    if harness != 'none' and providers:
        groups |= {'harness'} | {p + '-harness' for p in providers}
        if harness == 'all' and 'copilot' in providers:
            groups.add('copilot-pack')
    return groups


def choose_providers(project, given, current=None):
    if given is None and current is not None:
        return current
    signs = {'claude': ('.claude', 'CLAUDE.md'), 'codex': ('.codex',),
             'copilot': ('.github/copilot-instructions.md', '.github/agents', '.github/skills'),
             'grok': ('.cursor', '.cursorignore')}
    found = [p for p in PROVIDERS if shutil.which({'grok': 'grok'}.get(p, p)) or any((Path(project) / s).exists() for s in signs[p])]
    found = found or ['claude']
    if given in (None, 'auto'):
        say('Công cụ AI phát hiện được: ' + ', '.join(found))
        return found
    if given == 'all':
        return list(PROVIDERS)
    picked = ['grok' if p == 'cursor' else p for p in re.split(r'[,\s]+', given) if p]
    if set(picked) - set(PROVIDERS):
        raise InstallError('Không hỗ trợ: %s. Có: %s' % (', '.join(sorted(set(picked) - set(PROVIDERS))), ', '.join(PROVIDERS)))
    return [p for p in PROVIDERS if p in picked]


# Proposed images of `aisdlc run --sandbox`; a person confirms them (sandbox.image in project.json).
SANDBOX_IMAGES = {'java-spring': 'maven:3.9-eclipse-temurin-21', 'python-fastapi': 'python:3.13-slim'}
# Files that `aisdlc research deps` reads: the dependency check is declared when one of them exists.
DEPENDENCY_FILES = re.compile(r'(^|/)(pom\.xml|poetry\.lock|package-lock\.json|Cargo\.lock|requirements[^/]*\.txt)$')


def detect_commands(project):
    """Read build files and propose commands, so no AI is needed. A person still confirms them."""
    code, out, _ = git(project, 'ls-files', '-z', '-c', '-o', '--exclude-standard')
    names = [] if code else [n for n in out.split('\0') if n and n.count('/') <= 2 and not re.search(
        r'(^|/)(node_modules|vendor|third_party|examples?|fixtures|\.[^/]+)/', n)]
    have, found = set(names), {'build': {}, 'unit': {}, 'security': {}}
    if any(DEPENDENCY_FILES.search(n) for n in names):
        found['security']['root'] = 'aisdlc research deps . --fail-on high'
        if 'pom.xml' in have:  # a parent POM or BOM hides the versions: ask Maven for them first
            maven = './mvnw' if 'mvnw' in have else 'mvn'
            found['security']['root'] = '%s -B -q dependency:list -DoutputFile=target/aisdlc-deps.txt && %s' % (
                maven, found['security']['root'])

    def text(name):
        path = Path(project) / name
        return path.read_text(encoding='utf-8', errors='replace') if path.is_file() and not path.is_symlink() else ''

    def part_of(folder, *roots):
        """True when a parent folder already builds this one as a module."""
        parents = [p.as_posix() for p in PurePosixPath(folder).parents] if folder else []
        return any((r if p == '.' else p + '/' + r) in have for p in parents for r in roots)

    for name in sorted(names):
        folder, base = os.path.split(name)
        part = folder.replace('/', '-') or 'root'
        inside = lambda n: (folder + '/' if folder else '') + n
        build = unit = None
        if base in ('build.gradle', 'build.gradle.kts') and not part_of(folder, 'settings.gradle', 'settings.gradle.kts'):
            tool = './gradlew' if inside('gradlew') in have else 'gradle'
            build, unit = tool + ' assemble', tool + ' test'
        elif base == 'pom.xml' and not part_of(folder, 'pom.xml'):
            tool = './mvnw' if inside('mvnw') in have else 'mvn'
            build, unit = tool + ' -B -DskipTests package', tool + ' -B test'
        elif base == 'package.json':
            try:
                scripts = json.loads(text(name)).get('scripts') or {}
            except (ValueError, AttributeError):
                scripts = {}
            tool = 'pnpm' if inside('pnpm-lock.yaml') in have else 'yarn' if inside('yarn.lock') in have else 'npm'
            build = tool + ' run build' if isinstance(scripts, dict) and 'build' in scripts else None
            unit = tool + ' test' if isinstance(scripts, dict) and 'no test specified' not in str(
                scripts.get('test', 'no test specified')) else None
        elif base in ('pyproject.toml', 'requirements.txt') and part not in found['unit']:
            if 'pytest' in text(name) or any(n.startswith(inside('tests/')) and n.endswith('.py') for n in names):
                unit = 'python3 -m pytest -q'
        elif base.endswith('.sln'):
            build, unit = 'dotnet build', 'dotnet test'
        elif base == 'go.mod':
            build, unit = 'go build ./...', 'go test ./...'
        elif base == 'Cargo.toml' and not part_of(folder, 'Cargo.toml'):
            build, unit = 'cargo build', 'cargo test'
        elif base == 'CMakeLists.txt' and not part_of(folder, 'CMakeLists.txt'):
            build, unit = 'cmake -S . -B build && cmake --build build', 'ctest --test-dir build --output-on-failure'
        prefix = 'cd %s && ' % shlex.quote(folder) if folder else ''
        for kind, command in (('build', build), ('unit', unit)):
            if command:
                key = part if part not in found[kind] else part + '-' + re.sub(r'\W+', '-', base)
                found[kind][key] = prefix + command
    return {k: (next(iter(v.values())) if len(v) == 1 else v) for k, v in found.items() if v}


def note_ignored(change, record):
    if (record or {}).get('ignored'):
        change.notes.append('install.json liệt kê file ngoài phạm vi của ai-sdlc, đã bỏ qua: '
                            + ', '.join(record['ignored'][:5]))


def build(core, project, source, record, options):
    """Build and validate the desired state in a temporary directory, then diff it with the project."""
    files, blocks, initial, dist = package(source, groups_of(options))
    yours = []
    optional_files = {r['to'] for r in dist['files'] if r.get('if_missing')}
    old_files = (record or {}).get('managed_files', {})
    old_blocks = (record or {}).get('blocks', {})
    legacy = dist.get('legacy_hashes', {})
    policy = options['on_conflict']
    change = Change()
    note_ignored(change, record)
    desired = {}

    def resolve(name, why):
        change.conflicts.append((name, why))
        if policy == 'keep':
            change.kept.append(name)
        return policy == 'keep'

    for name, data in list(files.items()):
        current, served = without_mcp(name, read_bytes(project, name))
        if name in optional_files and current and digest(current) not in (digest(data), old_files.get(name)):
            change.notes.append('%s là của bạn nên giữ nguyên. Nội dung đề xuất:\n%s' % (name, data.decode('utf-8').strip()))
            del files[name]
            yours.append(name)
            desired[name] = read_bytes(project, name)
            continue
        allowed = {digest(data), old_files.get(name)} | set(legacy.get(name, []))
        if current is not None and (current or name not in optional_files) and digest(current) not in allowed and resolve(
                name, 'đã sửa tay sau khi cài' if name in old_files else 'đã có sẵn, không do ai-sdlc cài'):
            data = current
        desired[name] = data + served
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
        desired[name] = encode_like(put_block(text, style, body, name), raw)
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
        plain, served = without_mcp(name, current)
        if digest(plain) == recorded and served:
            desired[name] = served.lstrip(b'\n')  # the file goes, the MCP entry stays
        elif digest(plain) == recorded:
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
            (stage / '.cursor').mkdir(exist_ok=True)
        (stage / RECORD).write_text(json.dumps({'providers': options['providers']}), encoding='utf-8')
        project_file = stage / '.ai-sdlc/project.json'
        config = json.loads(project_file.read_text(encoding='utf-8'))
        if options['profiles'] is not None:
            unknown = set(options['profiles']) - {p['id'] for p in core.read_json(stage / '.ai-sdlc/catalog.json')['profiles']}
            if unknown:
                raise InstallError('Không có profile: ' + ', '.join(sorted(unknown)))
            if config.get('profiles') != options['profiles']:
                config['profiles'] = options['profiles']
                project_file.write_text(json.dumps(config, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')
        if options.get('linked'):
            config['linked'] = {'repo': options['linked']}
            project_file.write_text(json.dumps(config, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')
        if desired['.ai-sdlc/project.json'] == initial['.ai-sdlc/project.json'] and record is None:
            commands = detect_commands(options.get('linked_abs') or project)
            if commands:
                config.setdefault('commands', {}).update(commands)
                project_file.write_text(json.dumps(config, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')
                change.notes.append('Lệnh đọc từ file build, hãy xác nhận trong project.json: ' + '; '.join(
                    '%s = %s' % (k, v if isinstance(v, str) else ', '.join(v)) for k, v in commands.items()))
            image = next((SANDBOX_IMAGES[p] for p in config.get('profiles') or [] if p in SANDBOX_IMAGES), None)
            if image and not (config.get('sandbox') or {}).get('image'):
                config.setdefault('sandbox', {})['image'] = image
                project_file.write_text(json.dumps(config, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')
                change.notes.append('Image cho `run --sandbox` là đề xuất, hãy xác nhận sandbox.image trong project.json: ' + image)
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
        learning = options['learning']
        if learning is None and (config.get('learning') or {}).get('enabled'):
            learning = True
        if learning is not None:
            core.learner().set_enabled(core, stage, learning)
        core.generate(stage)
        errors = core.installed_errors(stage)
        if errors:
            raise InstallError('Bản dựng thử không hợp lệ, chưa ghi gì: ' + '; '.join(errors))
        final = {p.relative_to(stage).as_posix(): p.read_bytes() for p in stage.rglob('*') if p.is_file()}

    info = source_info(source)
    info.update(ci=options['ci'], providers=options['providers'], harness=options['harness'], yours=yours,
                components={k: v for k, v in sorted(count_components(package(source)[0]).items(), key=str) if k})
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


def store(path, data, private=False):
    """Replace a file atomically. mkstemp never opens an existing name, so a planted link is not followed."""
    path.parent.mkdir(parents=True, exist_ok=True)
    if path.exists():
        mode = stat.S_IMODE(path.stat().st_mode)
    else:
        mask = os.umask(0)
        os.umask(mask)
        mode = 0o600 if private else 0o666 & ~mask
    handle, temp = tempfile.mkstemp(prefix='.ai-sdlc-', dir=str(path.parent))
    try:
        with os.fdopen(handle, 'wb') as output:
            output.write(data)
        os.chmod(temp, mode)
        os.replace(temp, str(path))
    except BaseException:
        os.unlink(temp)
        raise


def prune(project, folder):
    """Drop folders that became empty, ignoring Finder's own file."""
    while folder != Path(project):
        left = list(folder.iterdir())
        if any(p.name != '.DS_Store' or not p.is_file() for p in left):
            return
        for path in left:
            path.unlink()
        folder.rmdir()
        folder = folder.parent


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
            prune(project, path.parent)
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
    say('Tạo mới %d, cập nhật %d, xóa %d file.' % (len(new), len(edit), len(change.delete)))
    if verbose:
        for label, names in (('+', new), ('~', edit), ('-', change.delete)):
            groups = {}
            for name in names:
                key = '/'.join(name.split('/')[:2]) + '/' if name.count('/') > 1 else name
                groups.setdefault(key, []).append(name)
            for key, members in sorted(groups.items()):
                say('  %s %s' % (label, '%s (%d file)' % (key, len(members)) if len(members) > 1 else members[0]))
    for note in change.notes:
        say('Lưu ý: ' + note)


def ask(prompt):
    return input(prompt).strip()


def choose_profiles(core, project, source, given):
    ids = [p['id'] for p in core.read_json(Path(source) / '.ai-sdlc/catalog.json')['profiles']]
    if given not in (None, 'auto'):
        return [] if given in ('', 'none') else [p for p in re.split(r'[,\s]+', given) if p]
    found = detect_profiles(project)
    for profile, name in found.items():
        say('Nhận ra %s (từ %s)' % (profile, name))
    if not found:
        say('Chưa nhận ra ngôn ngữ của project. Khi có code, chạy: %s scripts/sdlc.py profiles auto (hoặc thêm --profiles %s).' % (
            PY, ','.join(ids[:2])))
    return list(found)


def stop_on_conflict(change, action='thay'):
    sys.stdout.flush()
    say('Chưa ghi gì. %d file cần bạn quyết định:' % len(change.conflicts), file=sys.stderr)
    for name, why in change.conflicts:
        say('  ! %s: %s' % (name, why), file=sys.stderr)
    say('Chạy lại với --on-conflict keep (giữ bản của bạn) hoặc --on-conflict replace '
          '(lưu bản của bạn vào .ai-sdlc/backup/ rồi %s).' % action, file=sys.stderr)
    return 1


def load_preset(core, source, name):
    presets = json.loads((Path(source) / DISTRIBUTION).read_text(encoding='utf-8'))['presets']
    name = 'all' if name == 'full' else name
    if name not in presets:
        raise InstallError('Không có gói %s. Có: %s' % (name, ', '.join(presets)))
    return presets[name], core.parse_selection(core.load_token_options(source), presets[name]['token_options'])


def show_presets(core, source):
    """List what each one-command install contains, read from the real sources."""
    data = json.loads((Path(source) / DISTRIBUTION).read_text(encoding='utf-8'))
    files, blocks, initial, _ = package(source, {'ci'})
    sources = core.load_sources(source)
    review = sources['review-checks']
    options = {o['id']: o for o in core.load_token_options(source)['options']}
    say('Mọi gói đều có:')
    for text in (
            '%d tiêu chí gate, %d stack: %s' % (
                len(sources['catalog']['common']), len(sources['catalog']['profiles']),
                ', '.join(p['id'] for p in sources['catalog']['profiles'])),
            '%d lỗi review trong %d category; lệnh review-plan' % (len(review['checks']), len(review['categories'])),
            '%d workflow, %d skill (kèm bản cho từng công cụ AI đã chọn)' % (
                len(sources['workflows']['workflows']), len(sources['workflows']['skills'])),
            'Cấu hình nháp: ' + ', '.join(sorted(initial)),
            'Khối hướng dẫn trong ' + ', '.join(sorted(blocks)) + ' (và CLAUDE.md nếu dùng Claude)',
            'Lệnh build/test đọc từ file build, không cần AI',
            'GitHub workflow kiểm tra cấu trúc (bỏ bằng --no-ci), checklist PR, tài liệu, prompt init',
            'Tổng %d file quản lý, cộng các file sinh trong generated/' % len(files)):
        say('  - ' + text)
    for name, preset in data['presets'].items():
        chosen = load_preset(core, source, name)[1]
        say('\nGói %s: %s' % (name, preset['title']))
        providers = list(PROVIDERS) if preset['providers'] == 'all' else None
        say('  - Công cụ AI: ' + (', '.join(providers) if providers else 'cái phát hiện được, không thấy thì Claude'))
        size = {h: len(package(source, groups_of({'ci': True, 'providers': providers or PROVIDERS, 'harness': h}))[0])
                for h in ('none', preset['harness'])}
        say('  - Harness: %s' % ('toàn bộ, gồm 15 nhóm agent dựng sẵn cho Copilot' if preset['harness'] == 'all' else
                               'bộ tạo harness của từng công cụ đã chọn') + ' (tối đa %d file)' % (size[preset['harness']] - size['none']))
        say('  - Tự học từ lỗi gặp phải (hook Claude Code): ' + ('bật' if preset['learning'] == 'on' else 'tắt'))
        for kind, label in (('builtin', 'Tiết kiệm token, có sẵn'), ('external', 'Công cụ ngoài, bạn tự cài')):
            ids = [i for i in chosen if options[i]['kind'] == kind]
            say('  - %s: %s' % (label, ', '.join(ids) or 'không có'))
    return 0


COMPONENTS = (  # id, plain name, files, how to add it later
    ('review-agents', '6 subagent review (Claude Code, Codex, Copilot, Grok Build)',
     r'\.(claude|cursor)/agents/sdlc-.+|\.codex/agents/sdlc-.+|\.github/agents/sdlc-.+', '--providers all'),
    ('grok', 'Rule cho Grok Build', r'\.cursor/rules/ai-sdlc\.mdc', '--providers all'),
    ('core', 'Quy trình, luật, checklist review, tài liệu và lệnh sdlc',
     r'\.ai-sdlc/(?!docs/harness/|licenses/.+/).+|scripts/.+', ''),
    ('claude', 'Skill cho Claude Code', r'\.claude/skills/[^/]+-ai/.+', '--providers all'),
    ('agents', 'Skill cho Codex và Copilot', r'\.agents/skills/[^/]+-ai/.+', '--providers all'),
    ('claude-harness', 'Nhóm agent cho Claude Code', r'\.claude/skills/harness.*|\.ai-sdlc/licenses/claude-.+', '--providers all --harness all'),
    ('codex-harness', 'Nhóm agent cho Codex', r'\.agents/skills/harness/.+|\.codex/.+|\.ai-sdlc/licenses/codex-.+', '--providers all --harness all'),
    ('copilot-harness', 'Bộ tạo nhóm agent cho Copilot', r'\.github/skills/harness-generator/.+|\.ai-sdlc/licenses/copilot-.+',
     '--providers all --harness all'),
    ('copilot-pack', '15 nhóm agent dựng sẵn cho Copilot', r'\.github/(agents|references|skills)/.+|\.ai-sdlc/docs/harness/.+',
     '--providers all --harness all'),
    ('ci', 'Kiểm tra tự động trên GitHub', r'\.github/workflows/ai-sdlc\.yml', 'bỏ --no-ci'))


def component_of(name):
    return next((c[0] for c in COMPONENTS if re.fullmatch(c[2], name)), None)


def count_components(names):
    counts = {}
    for name in names:
        counts[component_of(name)] = counts.get(component_of(name), 0) + 1
    return counts


def feature_errors(core, project, record, config):
    """Choices that live inside shared files: a file check alone would not notice them missing."""
    errors = []
    raw = read_bytes(project, '.claude/settings.json')
    settings = json.loads(raw.decode('utf-8')) if raw else {}
    claude = 'claude' in record.get('providers', ['claude'])
    learner = core.learner()
    if (config.get('learning') or {}).get('enabled') and claude:
        hooks = settings.get('hooks') or {}
        gone = [e for e in learner.HOOK_EVENTS if not any(
            learner.is_ours(h) for g in hooks.get(e, []) if isinstance(g, dict) for h in g.get('hooks') or [])]
        if gone:
            errors.append('Tự học đang bật nhưng thiếu hook %s; chạy: %s scripts/sdlc.py learn enable' % (', '.join(gone), PY))
        dead = sorted(c for c in learner.hook_commands(settings) if c not in learner.INTERPRETERS or not learner.works(c))
        if dead:
            errors.append('Hook tự học gọi "%s" nhưng máy này không chạy được Python 3 bằng tên đó, nên hook đang im lặng '
                          'không làm gì; chạy: python scripts/sdlc.py learn enable' % ', '.join(map(str, dead)))
    optimize = config.get('optimize') or {}
    chosen = optimize.get('token_options') or []
    if chosen:
        raw = read_bytes(project, 'AGENTS.md')
        if core.token_block(core.load_token_options(project), chosen) not in (raw or b'').decode('utf-8').replace('\r\n', '\n'):
            errors.append('Thiếu hướng dẫn tiết kiệm token trong AGENTS.md; chạy: %s scripts/sdlc.py token-options --select %s' % (
                PY, ','.join(chosen)))
        if set(optimize.get('managed_deny') or []) - set((settings.get('permissions') or {}).get('deny') or []):
            errors.append('Thiếu luật chặn đọc file trong .claude/settings.json; chạy lại token-options')
    return errors


def choice_lines(core, project, record, config, options):
    """The parts that are choices rather than files."""
    chosen = (config.get('optimize') or {}).get('token_options') or []
    blocks = sorted(record.get('blocks', {}))
    generated = read_bytes(project, MANIFEST)
    count = len(json.loads(generated.decode('utf-8'))['files']) if generated else 0
    return [
        (count > 0, 'Checklist review và PR', '%d file sinh tự động' % count),
        (bool(blocks), 'Hướng dẫn cho AI', ', '.join(blocks)),
        ((config.get('learning') or {}).get('enabled'), 'Tự học từ lỗi', 'bật' if (config.get('learning') or {}).get(
            'enabled') else 'tắt; bật bằng: %s scripts/sdlc.py learn enable' % PY),
        (bool(chosen), 'Tiết kiệm token', '%d/%d mục' % (len(chosen), len(options)) + (
            '' if len(chosen) == len(options) else '; thêm bằng: %s scripts/sdlc.py token-options --select all' % PY))]


def init(core, source, args):
    if args.preset:
        args.yes = True
    interactive = core.has_terminal() and not args.yes
    info = source_info(source)
    guide = load_wizard(core, source) if interactive else None
    if guide:
        say('AI SDLC %s — trình cài đặt' % info['engine_version'])
    if not args.project:
        if not guide:
            raise InstallError('Thiếu thư mục project: init <project>')
        args.project = guide.project()
    linked = None
    if getattr(args, 'linked', None):
        project, linked = check_context(args.project, args.linked, source)
        need_git, args.no_ci = False, True
    else:
        project, need_git = check_project(args.project, source, args.git_init or bool(guide))
    if guide:
        say('Project: %s' % project)
    if need_git and guide and not args.git_init:
        if not guide.yes('Thư mục này chưa có git, mà SDLC cần git. Tạo git luôn?'):
            raise Stopped('Đã dừng, chưa ghi gì.')
    record = read_record(project)
    if record:
        if not guide:
            raise InstallError('Project đã cài bản %s. Để bổ sung cho đủ và lên bản mới, chạy: '
                               '%s "%s" upgrade "%s" --preset all' % (
                                   record['engine_version'], PY, Path(source) / 'scripts/sdlc.py', project))
        choice = guide.existing(record['engine_version'], info['engine_version'])
        if choice == 'stop':
            raise Stopped('Đã dừng, chưa ghi gì.')
        args.preset, args.allow_downgrade = 'all' if choice == 'all' else None, False
        args.tools = args.tools or (None if choice == 'all' else 'path')
        return upgrade(core, source, args)
    raw = read_bytes(project, '.ai-sdlc/project.json')
    stacks = json.loads(raw.decode('utf-8')).get('profiles') if raw else None
    if guide:
        guide.fill(args, project, detect_profiles(project), not stacks)
    if args.preset:
        use_preset(core, source, args, quiet=bool(guide))
    if not guide:
        say('Cài AI SDLC %s vào %s' % (info['engine_version'], project))
    if need_git and not args.dry_run:
        code, _, err = git(project, 'init')
        if code:
            raise InstallError('git init lỗi: ' + err.strip())
    profiles = None if stacks and args.profiles is None else choose_profiles(core, project, source, args.profiles)
    tokens = core.parse_selection(core.load_token_options(source), args.token_options) if args.token_options is not None else None
    providers = choose_providers(project, args.providers)
    options = {'ci': not args.no_ci, 'on_conflict': args.on_conflict, 'profiles': profiles, 'tokens': tokens,
               'learning': {'on': True, 'off': False}.get(args.learning), 'providers': providers, 'harness': args.harness or 'core'}
    if linked:
        options.update(linked=os.path.relpath(str(linked), str(project)).replace('\\', '/'), linked_abs=linked)
    if not guide and tokens is None:
        say('Chưa chọn mục tiết kiệm token: hỏi người dùng rồi chạy '
            '`%s scripts/sdlc.py token-options --select <id,id>`.' % PY)
    if not guide and options['learning'] is None:
        say('Tự học chưa bật: hỏi người dùng rồi chạy `%s scripts/sdlc.py learn enable`.' % PY)
    return carry_out(core, source, project, None, options, args, guide)


def use_preset(core, source, args, quiet=False):
    preset, chosen = load_preset(core, source, args.preset)
    if not quiet:
        say('Gói %s: %s' % (args.preset, preset['title']))
    if args.token_options is None:
        args.token_options = ','.join(chosen) or 'none'
    for key in ('learning', 'providers', 'harness'):
        if getattr(args, key) is None:
            setattr(args, key, preset[key])


def load_wizard(core, source):
    return core.load_module('sdlc_wizard').Wizard(core.installer(), core, source)


def upgrade(core, source, args):
    project, _ = check_project(args.project, source)
    record = read_record(project)
    if not record:
        raise InstallError('Project chưa cài AI SDLC. Dùng lệnh init.')
    interactive = core.has_terminal() and not args.yes
    guide = load_wizard(core, source) if interactive and is_source(source) else None
    info = source_info(source)
    old, new = record['engine_version'], info['engine_version']
    if parse_version(new) < parse_version(old) and not args.allow_downgrade:
        raise InstallError('Nguồn là %s, cũ hơn bản đang cài %s. Muốn hạ thì thêm --allow-downgrade' % (new, old))
    for key in ('token_options', 'learning'):
        setattr(args, key, getattr(args, key, None))
    if args.preset:
        use_preset(core, source, args, quiet=bool(guide))
    options = {
        'ci': False if args.no_ci or linked_repo(project) else True if args.preset in ('all', 'full') else record.get('ci', True),
        'on_conflict': args.on_conflict,
        'profiles': choose_profiles(core, project, source, args.profiles) if getattr(args, 'profiles', None) is not None else None,
        'tokens': core.parse_selection(core.load_token_options(source), args.token_options) if args.token_options is not None else None,
        'learning': {'on': True, 'off': False}.get(args.learning),
        'providers': choose_providers(project, args.providers, record.get('providers', ['claude'])),
        'harness': args.harness or record.get('harness', 'none')}
    say('Nâng cấp %s -> %s' % (old, new) if old != new else 'Cập nhật trong cùng bản ' + new)
    for entry in changelog_between(source, old, new):
        say('\n' + entry)
    say()
    return carry_out(core, source, project, record, options, args, guide)


def carry_out(core, source, project, record, options, args, guide):
    """Build the result, let the person decide about conflicts, write it, then check every part."""
    if guide and args.tools is None and not args.dry_run and not linked_repo(project) and not options.get('linked'):
        args.tools = guide.aisdlc(args, options['providers'])
    change, info = build(core, project, source, record, options)
    if record and not [n for n in change.write if n != RECORD] and not change.delete and not change.conflicts and not (
            record['ignored']) and record['engine_version'] == info['engine_version'] and all(
                record.get(k) == info[k] for k in ('ci', 'providers', 'harness')):
        say('Đã là bản mới nhất của nguồn: ' + info['engine_version'])
        failed = connect(core, source, project, record, options, args, guide)
        return status(core, project, quiet=True) or failed
    if change.conflicts and options['on_conflict'] == 'stop':
        choice = guide.conflict(change.conflicts) if guide and not args.dry_run else 'stop'
        if choice == 'stop':
            if args.dry_run:
                describe(change)
            return stop_on_conflict(change) if not guide else 1
        options = dict(options, on_conflict=choice)
        change, info = build(core, project, source, record, options)
    if guide:
        show_plan(core, source, change, info, options)
    else:
        describe(change)
    if args.dry_run:
        say('Chạy thử: chưa ghi gì.')
        return 0
    if guide and not guide.yes('\nBắt đầu cài?'):
        raise Stopped('Đã dừng, chưa ghi gì.')
    backup = apply(project, change)
    if backup:
        say('Bản cũ được lưu ở ' + backup)
    for name in change.kept:
        say('Giữ bản của bạn, chưa có nội dung mới: ' + name)
    failed = connect(core, source, project, record, options, args, guide)
    code = status(core, project, quiet=True) or failed
    for line in next_steps(core, project, record is None):
        say(line)
    return 0 if change.kept else code


def cargo_bin():
    """Where cargo puts programs. rustup can be installed without this folder being on PATH."""
    return Path(os.environ.get('CARGO_HOME') or Path.home() / '.cargo') / 'bin'


def find_cargo():
    return shutil.which('cargo') or shutil.which('cargo', path=str(cargo_bin()))


def path_line():
    """(shell start file, line) that puts cargo's folder on PATH for new terminals, or None when we cannot tell."""
    file = {'zsh': '.zshenv', 'bash': '.bash_profile' if sys.platform == 'darwin' else '.bashrc'}.get(
        Path(os.environ.get('SHELL') or '').name)
    if os.name == 'nt' or not file:
        return None
    folder = cargo_bin()
    text = '"$HOME/.cargo/bin"' if folder == Path.home() / '.cargo/bin' else shlex.quote(str(folder))
    return Path.home() / file, 'export PATH=%s:"$PATH"' % text


def add_to_path():
    """Called after a person agreed. Appends one line, once; nothing else in the file changes."""
    file, line = path_line()
    before = file.read_text(encoding='utf-8') if file.is_file() else ''
    if line not in before.splitlines():
        with file.open('a', encoding='utf-8') as out:  # follows a dotfiles link, keeps its mode
            out.write(('' if not before or before.endswith('\n') else '\n') + line + '\n')
    os.environ['PATH'] = str(cargo_bin()) + os.pathsep + os.environ.get('PATH', '')
    return file


def outdated_aisdlc(version, binary='aisdlc'):
    """The version of the installed aisdlc when it is older than `version`, else None (also when it cannot be asked)."""
    program = shutil.which(binary) or shutil.which(binary, path=str(cargo_bin()))
    if not program:
        return None
    try:
        done = subprocess.run([program, 'version'], stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                              stderr=subprocess.DEVNULL, timeout=10)
    except (OSError, subprocess.SubprocessError):
        return None
    have = done.stdout.decode('utf-8', 'replace').strip()
    if done.returncode or not re.fullmatch(r'\d+\.\d+\.\d+', have):
        return None
    return have if parse_version(have) < parse_version(version) else None


def build_tools(source):
    """Build and install the aisdlc binary with the machine's own Rust toolchain. Nothing prebuilt is downloaded."""
    cargo = find_cargo()
    if not cargo:
        have = shutil.which('aisdlc')
        say('Không build aisdlc vì máy này không có cargo; ' + (
            'dùng bản đang có: ' + have if have else 'guard và MCP chưa được nối. Cài Rust từ https://rustup.rs rồi chạy lại lệnh này.'))
        return 0
    say('Build aisdlc bằng cargo, lần đầu mất vài phút...')
    sys.stdout.flush()
    try:
        code = subprocess.call([cargo, 'install', '--locked', '--path', str(Path(source) / 'rust')], stdin=subprocess.DEVNULL)
    except KeyboardInterrupt:
        code = 130
    if code:
        say('Build aisdlc lỗi (mã %d), xem ở trên. Các phần khác vẫn đã cài xong.' % code)
    elif not shutil.which('aisdlc'):
        fix = path_line()
        say('Đã build aisdlc ở %s nhưng thư mục này chưa nằm trên PATH, nên chưa nối vào công cụ AI. %s, mở Terminal mới rồi chạy lại lệnh này.' % (
            cargo_bin(), "Chạy: echo '%s' >> %s" % (fix[1], fix[0]) if fix else 'Thêm nó vào PATH'))
    return 1 if code else 0


def connect(core, source, project, record, options, args, guide):
    """The aisdlc binary: build it when asked, then point the AI tools at it (guard hooks, MCP server).

    A first install turns the guard on, the full set adds MCP, and an upgrade refreshes what is already on. Nothing
    is turned on without the binary: Grok Build's fail-closed hook would refuse every command."""
    if args.dry_run:
        return 0
    wire, providers = core.wiring(), options['providers']
    gone = [p for p in (record or {}).get('providers', []) if p not in providers]
    for what in ('guard', 'mcp'):
        for tool in (p for p, on in wire.status(core, project, what, gone).items() if on):
            wire.apply(core, project, what, False, 'aisdlc', [tool])
    if args.tools == 'skip' or options.get('linked') or linked_repo(project):
        return 0
    if getattr(args, 'add_path', False):  # agreed to in the wizard; done only now, after "Bắt đầu cài?"
        say('Đã thêm %s vào PATH trong %s. Cài xong hãy mở lại Terminal và công cụ AI.' % (cargo_bin(), add_to_path()))
    wanted_version = source_info(source)['engine_version']
    # upgrade brings the program on this machine up to the source; a self-built .exe stays a person's choice
    uses = record and any(any(core.wiring().status(core, project, what, options['providers']).values()) for what in ('guard', 'mcp'))
    if uses and args.tools is None and os.name != 'nt' and find_cargo() and outdated_aisdlc(wanted_version):
        say('aisdlc trên máy cũ hơn nguồn: build lại (giữ bản cũ thì thêm --tools path).')
        args.tools = 'build'
    failed = build_tools(source) if args.tools == 'build' else 0
    old = outdated_aisdlc(wanted_version)
    if old:
        say('Lưu ý: aisdlc trên máy là bản %s, nguồn là %s: công cụ mới và bản sửa chưa có. Build lại: %s scripts/sdlc.py upgrade <project> --tools build' % (
            old, wanted_version, PY))
    full = args.preset in ('all', 'full') or bool(guide) and record is None
    absent = []
    for what, label, wanted in (('guard', 'guard chặn lệnh', (full or record is None) and not args.no_guard),
                                ('mcp', 'MCP', full and not args.no_mcp)):
        able = [p for p in providers if p in wire.FILES[what]]
        state = wire.status(core, project, what, able)
        if not able or not (wanted or any(state.values())):
            continue
        binary = wire.binary_of(core, project, what, able) or 'aisdlc'
        if not (shutil.which(binary) or Path(binary).is_file()):
            absent.append(label)
            continue
        done = []
        for tool in able:
            try:
                done += wire.apply(core, project, what, True, binary, [tool])
            except ValueError as error:  # a settings file of the person's that we cannot read or must not change
                say('Lưu ý: chưa nối %s cho %s, hãy tự sửa %s: %s' % (label, tool, wire.FILES[what][tool], error))
                failed = 1
        if done and not all(state.values()):
            say('Đã nối %s: %s. Tắt: %s scripts/sdlc.py %s disable' % (label, ', '.join(done), PY, what))
    if absent and args.tools != 'build':
        say('Chưa nối %s: không thấy aisdlc trên PATH. Có Rust thì chạy lại với --tools build; không có thì bỏ qua được.' % (
            ' và '.join(absent)))
    return failed


def unwire(core, project, record, text_of, texts):
    """Removes what `guard enable` and `mcp enable` added, so no hook points at a tool that is gone."""
    wire = core.load_module('sdlc_wire')
    jobs = (('.claude/settings.json', lambda d: wire.claude_hooks(d, 'aisdlc', False)),
            ('.cursor/hooks.json', lambda d: wire.grok_hooks(d, 'aisdlc', False)),
            ('.mcp.json', lambda d: wire.mcp_json(d, 'mcpServers', None, False)),
            ('.cursor/mcp.json', lambda d: wire.mcp_json(d, 'mcpServers', None, False)),
            ('.vscode/mcp.json', lambda d: wire.mcp_json(d, 'servers', None, False)))
    for name, strip in jobs:
        text = text_of(name)
        if not text.strip() or name in record['managed_files'] or not any(
                wire.is_ours(t) for t in wire.strings(json.loads(text))):
            continue
        data = strip(json.loads(text))
        texts[name] = json.dumps(data, ensure_ascii=False, indent=2) + '\n' if data else ''
    if wire.CODEX_BEGIN in text_of(wire.CODEX) and wire.CODEX not in record['managed_files']:
        texts[wire.CODEX] = wire.codex_block(text_of(wire.CODEX), 'aisdlc', False)


def show_plan(core, source, change, info, options):
    say('\nSẽ cài những phần sau:')
    total, chosen = info['components'], count_components(list(info['managed_files']) + info['yours'])
    for key, label, _, _ in COMPONENTS:
        say('  %s %s%s' % ('✓' if chosen.get(key) else '–', label, '' if chosen.get(key) else '  (không chọn)'))
    say('  %s Tự học từ lỗi' % ('✓' if options['learning'] else '–'))
    every = core.load_token_options(source)['options']
    say('  %s Tiết kiệm token: %d/%d mục' % ('✓' if options['tokens'] else '–', len(options['tokens'] or []), len(every)))
    fresh = sum(1 for _, new in change.write.values() if new)
    say('\nThêm %d file mới, cập nhật %d file%s. Nội dung bạn đã viết được giữ nguyên.' % (
        fresh, len(change.write) - fresh, ', gỡ %d file cũ' % len(change.delete) if change.delete else ''))
    for note in change.notes:
        say('Lưu ý: ' + note)


def next_steps(core, project, first):
    """What is left for a person, with nothing hidden."""
    config = core.read_json(Path(project) / '.ai-sdlc/project.json')
    chosen = (config.get('optimize') or {}).get('token_options') or []
    lines = []
    absent = [o for o in core.load_token_options(project)['options'] if o['id'] in chosen and core.option_state(o) == 'chưa cài']
    if absent:
        lines += ['', 'Phần mềm ngoài chưa có trên máy (không bắt buộc, SDLC vẫn chạy đủ khi không có). Cần bạn tự cài nếu muốn:']
        lines += ['  – %s: %s' % (o['id'], o['install']) for o in absent]
    if first:
        todo = []
        commands = {k: v for k, v in (config.get('commands') or {}).items() if v}
        todo.append(('Xem lại lệnh build/test trong .ai-sdlc/project.json: ' + ', '.join(sorted(commands)) if commands
                                else 'Chưa tự nhận ra lệnh build/test: điền vào "commands" trong .ai-sdlc/project.json, hoặc nhờ AI tìm giúp') + '.')
        if not core.read_json(Path(project) / '.ai-sdlc/context.json').get('rules'):
            todo.append('Viết quy tắc nghiệp vụ vào .ai-sdlc/context.json (tự viết, hoặc nhờ AI theo .ai-sdlc/templates/init-prompt.md).')
        if config.get('status') != 'configured':
            todo.append('Đổi "status" trong .ai-sdlc/project.json thành "configured" khi đã duyệt.')
        lines += ['', 'Việc còn lại của bạn:'] + ['  %d. %s' % (n, t) for n, t in enumerate(todo, 1)]
    lines += ['', 'Không biết làm gì tiếp? Chạy: %s scripts/sdlc.py tips (gợi ý theo tình trạng hiện tại của project)' % PY]
    lines += ['', 'Lệnh này không commit. Xem lại bằng `git status` rồi tự commit. Kiểm tra lại bất cứ lúc nào: %s scripts/sdlc.py status' % PY]
    return lines


def encode_like(text, raw):
    """Text is edited with LF; write it back with the line endings the file had, so a CRLF file stays CRLF."""
    return (text.replace('\n', '\r\n') if raw and b'\r\n' in raw else text).encode('utf-8')


def cut(text, start, stop):
    """Remove a block and the blank lines that were added around it."""
    before, after = text[:start].rstrip('\n'), text[stop:].strip('\n')
    return '\n\n'.join(part for part in (before, after) if part) + '\n' if before or after else ''


def plan_uninstall(core, project, record, policy, legacy, purge):
    change = Change()
    note_ignored(change, record)
    files, texts = dict(record['managed_files']), {}
    for name, hashes in legacy.items():  # installed by 0.1.0 without being recorded
        data = read_bytes(project, name)
        if name not in files and data is not None and digest(data) in hashes:
            files[name] = digest(data)

    def resolve(name, why):
        if purge and name.startswith('.ai-sdlc/'):
            return True
        change.conflicts.append((name, why))
        if policy == 'keep':
            change.kept.append(name)
        return policy == 'replace'

    for name, recorded in sorted(files.items()):
        data = read_bytes(project, name)
        if data is not None and (digest(without_mcp(name, data)[0]) == recorded or resolve(name, 'đã sửa tay sau khi cài')):
            change.delete.append(name)

    def text_of(name):
        if name not in texts:
            data = read_bytes(project, name)
            texts[name] = data.decode('utf-8').replace('\r\n', '\n') if data is not None else ''
        return texts[name]

    known = record.get('blocks', {})
    for name, style in BLOCK_FILES.items():
        if (Path(project) / name).is_symlink():
            change.notes.append(name + ' là symlink nên giữ nguyên')
            continue
        found = find_block(text_of(name), style, name)
        if not found:
            continue
        value = digest(found[2].encode('utf-8'))
        if value == known.get(name) or value in legacy.get(name, []) or resolve(
                name, 'khối ai-sdlc có nội dung bạn đã sửa; chuyển phần riêng ra ngoài khối rồi chạy lại'):
            texts[name] = cut(texts[name], found[0], found[1])

    raw = read_bytes(project, '.ai-sdlc/project.json')
    config = json.loads(raw.decode('utf-8')) if raw else {}
    optimize = config.get('optimize', {})
    raw = read_bytes(project, '.ai-sdlc/token-options.json')
    options = json.loads(raw.decode('utf-8')) if raw else {'options': [], 'ignore_patterns': []}
    for name, begin, end, body in (
            ('AGENTS.md', core.OPTIONS_BEGIN, core.OPTIONS_END,
             core.token_block(options, optimize.get('token_options', []))),
            ('.cursorignore', '# ai-sdlc-options:begin', '# ai-sdlc-options:end',
             '\n'.join(options['ignore_patterns']))):
        if (Path(project) / name).is_symlink():
            continue
        text = text_of(name)
        if begin not in text and end not in text:
            continue
        if text.count(begin) != 1 or text.count(end) != 1 or text.index(end) < text.index(begin):
            raise InstallError('Khối ai-sdlc-options trong %s bị hỏng; sửa lại cặp begin/end' % name)
        start, stop = text.index(begin), text.index(end) + len(end)
        same = text[start + len(begin):stop - len(end)].strip('\n') == body
        if same or resolve(name, 'khối ai-sdlc-options có nội dung bạn đã sửa'):
            texts[name] = cut(text, start, stop)

    unwire(core, project, record, text_of, texts)
    name = '.claude/settings.json'
    managed = sorted(core.known_deny_rules(options) & set(optimize.get('managed_deny', [])))
    if text_of(name).strip():
        before = json.loads(text_of(name))
        settings = core.learner().merge_hooks(json.loads(text_of(name)), False)
        permissions = settings.get('permissions', {})
        deny = [rule for rule in permissions.get('deny', []) if rule not in managed]
        if deny != permissions.get('deny', []):
            permissions['deny'] = deny
            if not deny:
                permissions.pop('deny')
            if not permissions:
                settings.pop('permissions')
        if settings != before:
            texts[name] = json.dumps(settings, ensure_ascii=False, indent=2) + '\n' if settings else ''
    if managed and not purge:  # a later install must not mistake the user's own rules for ours
        optimize['managed_deny'] = []
        texts['.ai-sdlc/project.json'] = json.dumps(config, ensure_ascii=False, indent=2) + '\n'
    for name, text in texts.items():
        data = read_bytes(project, name)
        if data is None or data.decode('utf-8').replace('\r\n', '\n') == text:
            continue
        if text.strip():
            change.write[name] = (encode_like(text, data), False)
        else:
            change.delete.append(name)

    recorded, foreign = generated_state(project)
    for name in recorded:
        if read_bytes(project, name) is not None and (
                name not in foreign or resolve(name, 'nằm trong generated/ nhưng đã sửa tay')):
            change.delete.append(name)
    strangers = [n for n in foreign if n not in recorded]
    if strangers:
        change.notes.append('Giữ file không phải của ai-sdlc trong generated/: ' + ', '.join(strangers[:5]))
    change.delete.append(RECORD)  # last: an interrupted removal can be run again
    return change


def uninstall(core, project, args):
    project, _ = check_project(project, None)
    record = read_record(project)
    if not record:
        raise InstallError('Chưa cài AI SDLC ở đây (thiếu %s)' % RECORD)
    home = Path(__file__).resolve().parents[1]
    legacy = json.loads((home / DISTRIBUTION).read_text(encoding='utf-8')).get('legacy_hashes', {}) if is_source(home) else {}
    change = plan_uninstall(core, project, record, args.on_conflict, legacy, args.purge)
    folder = target_path(project, '.ai-sdlc')
    say('Gỡ AI SDLC %s khỏi %s' % (record['engine_version'], project))
    if change.conflicts and args.on_conflict == 'stop':
        if args.dry_run:
            describe(change)
        return stop_on_conflict(change, 'gỡ')
    describe(change)
    gone = set(change.delete)
    left = sorted(p.relative_to(project).as_posix() for p in folder.rglob('*')
                  if not p.is_dir() and p.relative_to(project).as_posix() not in gone and p.name != '.DS_Store')
    if args.purge:
        unsaved = set(git(project, 'ls-files', '-z', '-o', '-m', '--', '.ai-sdlc')[1].split('\0')) & set(left)
        say('--purge xóa thêm %d file dữ liệu của project trong .ai-sdlc/' % len(left))
        for name in left[:20]:
            say('  - ' + name + (' (chưa commit, không lấy lại được)' if name in unsaved else ''))
        if len(left) > 20:
            say('  ... và %d file khác; tổng cộng %d file chưa commit' % (len(left) - 20, len(unsaved)))
    elif left:
        groups = sorted({'/'.join(n.split('/')[:2]) + ('/' if n.count('/') > 1 else '') for n in left})
        say('Giữ lại dữ liệu của project: ' + ', '.join(groups))
    if args.dry_run:
        say('Chạy thử: chưa gỡ gì.')
        return 0
    if args.purge:
        answer = args.confirm
        if answer is None and core.has_terminal():
            answer = ask('Không hoàn tác được. Gõ tên thư mục project (%s) để xóa hết: ' % project.name)
        agreed = answer == project.name
    else:
        agreed = args.yes or core.has_terminal() and ask('Gỡ khỏi project? (y/N): ').lower() in (
            'y', 'yes', 'c', 'co', 'có')
    if not agreed:
        say('Đã dừng, chưa gỡ gì. Cần người dùng xác nhận: ' + (
            '--confirm "<tên thư mục project>"' if args.purge else 'trả lời y, hoặc thêm --yes'))
        return 1
    backup = apply(project, change)
    if args.purge and folder.is_dir():
        for path in folder.iterdir():
            if backup and path.name == 'backup':
                for old in path.iterdir():
                    if old.is_dir() and not old.is_symlink() and old != Path(project) / backup:
                        shutil.rmtree(str(old))
            elif path.is_dir() and not path.is_symlink():
                shutil.rmtree(str(path))
            else:
                path.unlink()
        prune(project, folder)
    if backup:
        say('Bản bạn đã sửa được lưu ở ' + backup)
    for name in change.kept:
        say('Còn lại vì bạn đã sửa: ' + name)
    say('Đã gỡ. Xem lại bằng `git diff` rồi tự commit; lệnh này không commit.')
    return 0


def local_state(project, record):
    changed, missing = [], []
    for name, recorded in sorted(record['managed_files'].items()):
        data = read_bytes(project, name)
        if data is None:
            missing.append(name)
        elif digest(without_mcp(name, data)[0]) != recorded:
            changed.append(name)
    for name, recorded in sorted(record.get('blocks', {}).items()):
        data = read_bytes(project, name)
        found = find_block(data.decode('utf-8').replace('\r\n', '\n'), BLOCK_FILES[name], name) if data is not None else None
        if not found:
            missing.append(name + ' (khối ai-sdlc)')
        elif digest(found[2].encode('utf-8')) != recorded:
            changed.append(name + ' (khối ai-sdlc)')
    return changed, missing


def tool_line(core, project, record):
    wire, on, lost = core.wiring(), [], False
    for what in ('guard', 'mcp'):
        tools = [p for p, yes in wire.status(core, project, what, record.get('providers', ['claude'])).items() if yes]
        if tools:
            binary = wire.binary_of(core, project, what, tools) or 'aisdlc'
            on.append('%s: %s' % (what, ', '.join(tools)))
            lost = lost or not (shutil.which(binary) or Path(binary).is_file())
    text = '; '.join(on) or 'chưa nối (không bắt buộc)'
    old = outdated_aisdlc(record['engine_version'])
    if old:
        lost, text = True, '%s — bản %s cũ hơn %s: upgrade --tools build' % (text, old, record['engine_version'])
    return '–' if lost or not on else '✓', 'Công cụ aisdlc', text + (' — máy này chưa có aisdlc' if lost else '')


def status(core, project, quiet=False):
    record = read_record(project)
    if not record:
        raise InstallError('Chưa cài AI SDLC ở đây (thiếu %s)' % RECORD)
    changed, missing = local_state(project, record)
    config = core.read_json(Path(project) / '.ai-sdlc/project.json')
    errors = core.installed_errors(project)
    if not errors:
        errors = feature_errors(core, project, record, config)
    if not quiet:
        say('AI SDLC %s; nguồn %s%s' % (record['engine_version'], (record.get('source_commit') or 'không rõ')[:12],
                                        ' + thay đổi chưa commit' if record.get('source_dirty') else ''))
        say('Cấu hình: %s; ngôn ngữ: %s; công cụ AI: %s' % (
            config.get('status'), ', '.join(config.get('profiles') or []) or 'chưa chọn',
            ', '.join(record.get('providers', ['claude']))))
        if config.get('status') == 'configured' and not any((config.get('owners') or {}).values()):
            say('Lưu ý: status là configured nhưng chưa khai owner nào')
    yours = [n for n in record.get('yours', []) if read_bytes(project, n) is not None]
    have = count_components([n for n in record['managed_files'] if n not in missing] + yours)
    wanted = count_components(list(record['managed_files']) + record.get('yours', []))
    total = record.get('components') or {k: v for k, v in wanted.items() if k}
    left_out = []
    say('\nKiểm tra từng phần:')
    for key, label, _, how in COMPONENTS:
        size = total.get(key, 0)
        if not size:
            continue
        if not wanted.get(key):
            left_out.append(label)
            say('  – %-58s chưa cài' % label)
        else:
            ok = have.get(key, 0) == wanted[key]
            say('  %s %-58s %s %d/%d file' % ('✓' if ok else '✗', label, 'đủ   ' if ok else 'THIẾU', have.get(key, 0), wanted[key]))
    token_data = core.load_token_options(project)['options'] if not missing else []
    for good, label, text in choice_lines(core, project, record, config, token_data) if not missing else []:
        say('  %s %-58s %s' % ('✓' if good else '–', label, text))
        if not good:
            left_out.append(label)
    say('  %s %-58s %s' % tool_line(core, project, record))
    for label, names in (('Đã sửa tay', changed), ('Bị thiếu', missing), ('Lỗi', errors)):
        for name in names:
            say('  ✗ %s: %s' % (label, name))
    count = len(record['managed_files']) + len(record.get('yours', []))
    everything = sum(total.values())
    ok = not changed and not missing and not errors
    if not ok:
        say('\nKẾT QUẢ: CHƯA ỔN, xem các dòng ✗ ở trên.' + (
            ' Cài lại phần thiếu bằng lệnh upgrade.' if missing else ''))
    elif left_out:
        say('\nKẾT QUẢ: ĐÚNG NHƯ ĐÃ CHỌN, %d/%d file. Chưa gồm: %s.' % (count, everything, '; '.join(left_out)))
        say('Muốn đủ tất cả: %s <ai-sdlc>/scripts/sdlc.py install "%s" all' % (PY, Path(project).resolve()))
    else:
        say('\nKẾT QUẢ: ĐỦ. Đã cài đủ mọi thành phần: %d/%d file, không thiếu phần nào.' % (count, everything))
    return 0 if ok else 1


def version(root):
    if is_source(root):
        info = source_info(root)
        say('Nguồn ai-sdlc %s; commit %s%s' % (info['engine_version'], (info['source_commit'] or 'không rõ')[:12],
                                                 ' + thay đổi chưa commit' if info['source_dirty'] else ''))
        tags = [t for t in git(root, 'tag', '--list', 'v*', '--sort=-v:refname')[1].split() if t]
        say('Bản đã gắn tag: ' + (', '.join(tags) or 'chưa có'))
        return 0
    record = read_record(root)
    if not record:
        raise InstallError('Chưa cài AI SDLC ở đây (thiếu %s)' % RECORD)
    say('Đang cài ai-sdlc %s; commit nguồn %s' % (record['engine_version'], (record.get('source_commit') or 'không rõ')[:12]))
    return 0


def run_other_source(core, location, ref, command, extra):
    """Run the installer that belongs to the requested source version, not this one."""
    with tempfile.TemporaryDirectory(prefix='ai-sdlc-src-') as temp:
        work = Path(location).expanduser()
        if ref or not work.is_dir():
            if str(location).startswith('-') or (ref or '').startswith('-'):
                raise InstallError('Nguồn hoặc ref không hợp lệ')
            remote = not work.is_dir()
            if remote and not core.has_terminal():
                raise InstallError('Nguồn từ xa sẽ được tải về và chạy code, nên người dùng phải tự chạy lệnh này '
                                   'trong terminal; hoặc clone, xem lại rồi dùng --source <thư mục>')
            origin = git(work, 'remote', 'get-url', 'origin')[1].strip() if work.is_dir() else ''
            clone = Path(temp) / 'source'
            done = subprocess.run(['git', 'clone', '-q', '--no-hardlinks', '--', str(work if work.is_dir() else location),
                                   str(clone)], stdin=subprocess.DEVNULL, stderr=subprocess.PIPE)
            if done.returncode:
                raise InstallError('Không lấy được nguồn: ' + re.sub(
                    r'://[^/@\s]*@', '://', done.stderr.decode('utf-8', 'replace').strip()))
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
            if remote and is_source(work) and ask('Chạy code của %s tại commit %s? (y/N): ' % (
                    public_url(location) or location, git(work, 'rev-parse', 'HEAD')[1].strip()[:12])
                    ).lower() not in ('y', 'yes', 'c', 'co', 'có'):
                raise InstallError('Đã dừng, chưa chạy nguồn từ xa')
        if not is_source(work):
            raise InstallError('Nguồn này chưa có bộ cài (cần ai-sdlc từ 0.2.0): %s' % (ref or location))
        return subprocess.call([sys.executable, str(work / 'scripts/sdlc.py'), command] + extra)


def add_parsers(sub):
    for name, text in (('install', 'One command for both: set up a new project, or bring an installed one up to date'),
                       ('init', 'Install AI SDLC into a project'), ('upgrade', 'Upgrade an installed project')):
        parser = sub.add_parser(name, help=text)
        parser.add_argument('project', nargs='?', help='Project root' + (
            ' (default: the project holding this script)' if name == 'upgrade' else ' (asked for in a terminal)'))
        if name == 'install':
            parser.add_argument('what', nargs='?', choices=('all', 'default'), help='A preset, without questions')
        parser.add_argument('--source', help='Path or git URL of ai-sdlc (default: the repository holding this script)')
        parser.add_argument('--ref', help='Tag, branch or commit of the source, e.g. v0.2.0')
        parser.add_argument('--dry-run', action='store_true', help='Validate and show the change, write nothing')
        parser.add_argument('--yes', action='store_true', help='Do not ask questions')
        parser.add_argument('--no-ci', action='store_true', help='Do not install the GitHub workflow')
        parser.add_argument('--tools', choices=('build', 'path', 'skip'),
                            help='The aisdlc binary: build it with cargo, use the one on PATH (default), or leave it out')
        parser.add_argument('--no-guard', action='store_true', help='Do not turn the command guard on')
        parser.add_argument('--no-mcp', action='store_true', help='Do not register the aisdlc MCP server')
        parser.add_argument('--providers', help='claude, codex, copilot, grok (cursor is accepted as grok), comma separated, auto or all')
        parser.add_argument('--harness', choices=('none', 'core', 'all'),
                            help='Agent team harness: the generator for each tool, or every ready-made team too')
        parser.add_argument('--on-conflict', choices=('stop', 'keep', 'replace'), default='stop',
                            help='What to do with files you edited (default: stop before writing)')
        parser.add_argument('--preset', choices=('default', 'all', 'full'), help='A ready-made choice; see the presets command')
        if name != 'upgrade':
            parser.add_argument('--learning', choices=('on', 'off'), help='Learn from problems through Claude Code hooks')
            parser.add_argument('--git-init', action='store_true', help='Create the git repository if missing')
            parser.add_argument('--linked', metavar='REPO', help='PROJECT is a context folder outside REPO: '
                                'ai-sdlc files go in PROJECT, REPO is only read (gate, review-plan)')
            parser.add_argument('--profiles', help='Comma separated stacks, or none')
            parser.add_argument('--token-options', help='Comma separated ids, "recommended" or "none"')
        if name != 'init':
            parser.add_argument('--allow-downgrade', action='store_true')
    parser = sub.add_parser('uninstall', help='Remove AI SDLC, keep the project data')
    parser.add_argument('project', nargs='?', help='Project root (default: the project holding this script)')
    parser.add_argument('--dry-run', action='store_true', help='Show what would be removed, write nothing')
    parser.add_argument('--yes', action='store_true', help='Do not ask; not accepted for --purge')
    parser.add_argument('--on-conflict', choices=('stop', 'keep', 'replace'), default='stop',
                        help='Files you edited: stop (default), keep them, or back them up and remove')
    parser.add_argument('--purge', action='store_true', help='Also delete project data in .ai-sdlc/')
    parser.add_argument('--confirm', metavar='NAME', help='Project folder name, required by --purge')
    sub.add_parser('status', help='Check the installed files and version').add_argument('project', nargs='?')
    sub.add_parser('presets', help='Show what the default and full installs contain')
    sub.add_parser('version', help='Show the source or installed version').add_argument('project', nargs='?')


def one_command(core, args):
    """`install`, called by install.sh and install.ps1: becomes `init` or `upgrade` with the same options."""
    args.preset = args.what or args.preset
    args.yes = args.yes or bool(args.preset)
    interactive = core.has_terminal() and not args.yes
    if not args.project and not interactive:
        raise InstallError('Thiếu thư mục project: install <project> [all|default]')
    folder = Path(args.project).expanduser() if args.project else None
    installed = folder is not None and folder.is_dir() and read_record(folder.resolve())
    # A program built here is unsigned: on Windows that is only done when a person asks for it.
    if args.preset in ('all', 'full') and args.tools is None and os.name != 'nt':
        args.tools = 'build'
    args.command = 'upgrade' if installed and not interactive else 'init'
    if args.command == 'init' and not interactive:
        args.preset = args.preset or 'default'


def main(core, args):
    root = Path(args.root).resolve()
    if args.command == 'install':
        one_command(core, args)
    if args.command == 'version':
        return version(Path(args.project).resolve() if args.project else root)
    if args.command == 'presets':
        if not is_source(root):
            raise InstallError('Lệnh này chạy ở repo nguồn ai-sdlc')
        return show_presets(core, root)
    if args.command == 'status':
        project = Path(args.project).resolve() if args.project else root
        if is_source(project):
            raise InstallError('Đây là repo nguồn; dùng `status <project>` hoặc `version`')
        return status(core, project)
    if args.command in ('upgrade', 'uninstall') and not args.project:
        if is_source(root):
            raise InstallError('Thiếu đường dẫn project: %s <project>' % args.command)
        args.project = str(root)
    if args.command == 'uninstall':
        return uninstall(core, args.project, args)
    location = args.source
    if not location:
        if not is_source(root):
            known = (read_record(root) or {}).get('source_url')
            raise InstallError('Thiếu --source <đường dẫn hoặc URL của ai-sdlc>' + (
                '. install.json ghi nguồn là %s; tự kiểm tra trước khi tin' % known if known else ''))
        if not args.ref:
            return (init if args.command == 'init' else upgrade)(core, root, args)
        location = str(root)
    extra = [str(Path(args.project).expanduser().resolve())] if args.project else []
    extra += ['--on-conflict', args.on_conflict]
    extra += [flag for flag, on in (('--dry-run', args.dry_run), ('--yes', args.yes), ('--no-ci', args.no_ci),
                                    ('--git-init', getattr(args, 'git_init', False)),
                                    ('--allow-downgrade', args.command == 'upgrade' and args.allow_downgrade),
                                    ('--no-guard', args.no_guard), ('--no-mcp', args.no_mcp)) if on]
    for flag, value in (('--profiles', getattr(args, 'profiles', None)),
                        ('--token-options', getattr(args, 'token_options', None)),
                        ('--preset', getattr(args, 'preset', None)), ('--learning', getattr(args, 'learning', None)),
                        ('--linked', getattr(args, 'linked', None)), ('--tools', args.tools),
                        ('--providers', args.providers), ('--harness', args.harness)):
        if value is not None and (args.command == 'init' or flag not in ('--profiles', '--token-options', '--learning', '--linked')):
            extra += [flag, value]
    return run_other_source(core, location, args.ref, args.command, extra)
