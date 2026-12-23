"""Deterministic detection of stack, commands, paths, tools and infrastructure. Suggestions only:
a human confirms anything used to create evidence."""
import json
from pathlib import Path
import re

from .util import read_text, tracked_files, which

SKIP_DIRS = {'.git', 'node_modules', 'target', 'build', 'dist', 'out', '.venv', 'venv', '__pycache__',
             '.gradle', '.idea', '.vscode', 'bin', 'obj', 'vendor', '.ai-sdlc', '.next', 'coverage'}
SOURCE_EXT = {'.java', '.kt', '.kts', '.ts', '.tsx', '.js', '.jsx', '.mjs', '.py', '.cs', '.go', '.rs',
              '.scala', '.rb', '.php', '.swift', '.c', '.cc', '.cpp', '.h', '.hpp', '.vue', '.svelte'}
MANIFESTS = ('pom.xml', 'build.gradle', 'build.gradle.kts', 'package.json', 'pyproject.toml',
             'requirements.txt', 'go.mod', 'Cargo.toml')


def _read(root, rel):
    return read_text(Path(root) / rel, '') or ''


def _files(root):
    return [f for f in tracked_files(root) if not (set(Path(f).parts[:-1]) & SKIP_DIRS)]


def profile_for_dir(root, rel_dir, files_in_dir):
    """Return (profiles, build_system) for a directory given the manifest names it contains."""
    base = (rel_dir + '/') if rel_dir else ''
    names = set(files_in_dir)
    profiles, build = [], None
    if 'pom.xml' in names:
        build = 'maven'
        if 'spring-boot' in _read(root, base + 'pom.xml'):
            profiles.append('java-spring')
    for gradle in ('build.gradle', 'build.gradle.kts'):
        if gradle in names:
            build = build or 'gradle'
            if 'org.springframework.boot' in _read(root, base + gradle) or 'spring-boot' in _read(root, base + gradle):
                if 'java-spring' not in profiles:
                    profiles.append('java-spring')
    if 'package.json' in names:
        build = build or 'node'
        if 'tsconfig.json' in names:
            profiles.append('typescript-node')
    if 'pyproject.toml' in names or any(n.startswith('requirements') and n.endswith('.txt') for n in names):
        build = build or 'python'
        text = _read(root, base + 'pyproject.toml') + ''.join(
            _read(root, base + n) for n in names if n.startswith('requirements') and n.endswith('.txt'))
        if re.search(r'(?i)\bfastapi\b', text):
            profiles.append('python-fastapi')
    csproj = [n for n in names if n.endswith('.csproj')]
    if csproj:
        build = build or 'dotnet'
        text = ''.join(_read(root, base + n) for n in csproj)
        if 'Microsoft.NET.Sdk.Web' in text or 'Microsoft.AspNetCore' in text:
            profiles.append('csharp-aspnet')
    if 'go.mod' in names:
        build = build or 'go'
        profiles.append('go')
    if 'Cargo.toml' in names:
        build = build or 'cargo'
        profiles.append('rust')
    return profiles, build


def node_runner(root, base):
    if (Path(root) / base / 'pnpm-lock.yaml').is_file():
        return 'pnpm'
    if (Path(root) / base / 'yarn.lock').is_file():
        return 'yarn'
    return 'npm'


def commands_for(root, rel_dir, build):
    base = (rel_dir + '/') if rel_dir else ''
    cmds = {'build': None, 'unit': None, 'integration': None, 'security': None, 'format': None}
    if build == 'maven':
        cmds.update(build='mvn -B verify', unit='mvn -B test')
        pom = _read(root, base + 'pom.xml')
        if 'spotless' in pom:
            cmds['format'] = 'mvn -B spotless:apply'
    elif build == 'gradle':
        wrapper = './gradlew' if (Path(root) / base / 'gradlew').is_file() else 'gradle'
        cmds.update(build=wrapper + ' build', unit=wrapper + ' test')
        if 'spotless' in _read(root, base + 'build.gradle') + _read(root, base + 'build.gradle.kts'):
            cmds['format'] = wrapper + ' spotlessApply'
    elif build == 'node':
        try:
            scripts = json.loads(_read(root, base + 'package.json') or '{}').get('scripts', {})
        except json.JSONDecodeError:
            scripts = {}
        runner = node_runner(root, base)
        run = (runner + ' run ') if runner != 'yarn' else 'yarn '
        if 'build' in scripts:
            cmds['build'] = run + 'build'
        if 'test' in scripts:
            cmds['unit'] = (runner + ' test') if runner != 'yarn' else 'yarn test'
        for key in ('format', 'fmt', 'prettier'):
            if key in scripts:
                cmds['format'] = run + key
                break
    elif build == 'python':
        text = _read(root, base + 'pyproject.toml') + _read(root, base + 'requirements-dev.txt') + \
            _read(root, base + 'requirements.txt')
        if 'pytest' in text or (Path(root) / base / 'pytest.ini').is_file():
            cmds['unit'] = 'python -m pytest --junitxml=build/test-results/pytest-junit.xml'
        if 'ruff' in text:
            cmds['format'] = 'ruff format'
        elif 'black' in text:
            cmds['format'] = 'black .'
    elif build == 'dotnet':
        cmds.update(build='dotnet build', unit='dotnet test', format='dotnet format')
    elif build == 'go':
        cmds.update(build='go build ./...', unit='go test ./...', format='gofmt -w .')
    elif build == 'cargo':
        cmds.update(build='cargo build', unit='cargo test', format='cargo fmt')
    for runner in ('Makefile', 'justfile'):
        text = _read(root, base + runner)
        tool = 'make' if runner == 'Makefile' else 'just'
        for target in ('build', 'test'):
            if re.search(r'(?m)^%s\s*:' % target, text):
                cmds['build' if target == 'build' else 'unit'] = '%s %s' % (tool, target)
    return cmds


def paths_for(build, rel_dir=''):
    base = (rel_dir + '/') if rel_dir else ''
    if build in ('maven', 'gradle'):
        return {'source': [base + 'src/main/'], 'tests': [base + 'src/test/'],
                'test_patterns': ['**/*Test.java', '**/*Tests.java', '**/*IT.java', '**/*Test.kt'],
                'protected': [base + 'src/main/resources/db/migration/']}
    if build == 'node':
        return {'source': [base + 'src/'], 'tests': [base + 'test/', base + 'tests/', base + 'src/'],
                'test_patterns': ['**/*.test.ts', '**/*.spec.ts', '**/*.test.js', '**/*.spec.js',
                                  '**/*.test.tsx'], 'protected': [base + 'migrations/']}
    if build == 'python':
        return {'source': [base + 'src/', base], 'tests': [base + 'tests/'],
                'test_patterns': ['**/test_*.py', '**/*_test.py'], 'protected': [base + 'migrations/',
                                                                            base + 'alembic/versions/']}
    if build == 'dotnet':
        return {'source': [base], 'tests': [base], 'test_patterns': ['**/*Tests.cs', '**/*Test.cs'],
                'protected': [base + 'Migrations/']}
    if build == 'go':
        return {'source': [base], 'tests': [base], 'test_patterns': ['**/*_test.go'], 'protected': []}
    if build == 'cargo':
        return {'source': [base + 'src/'], 'tests': [base + 'tests/', base + 'src/'],
                'test_patterns': ['tests/**/*.rs'], 'protected': [base + 'migrations/']}
    return {'source': [], 'tests': [], 'test_patterns': [], 'protected': []}


def detect_tools(root):
    root = Path(root)
    tools = []
    if (root / 'CLAUDE.md').is_file() or (root / '.claude').is_dir():
        tools.append('claude')
    if (root / '.cursor').is_dir() or (root / '.cursorrules').is_file():
        tools.append('cursor')
    if (root / '.codex').is_dir() or (root / '.agents').is_dir():
        tools.append('codex')
    if (root / '.github' / 'copilot-instructions.md').is_file() or (root / '.github' / 'prompts').is_dir():
        tools.append('copilot')
    if (root / '.kiro').is_dir():
        tools.append('kiro')
    return tools


def detect_coverage(root, files, build):
    joined = ' '.join(files)
    if build in ('maven', 'gradle') and ('jacoco' in (_read(root, 'pom.xml') + _read(root, 'build.gradle')
                                                     + _read(root, 'build.gradle.kts'))):
        report = 'target/site/jacoco/jacoco.xml' if build == 'maven' else 'build/reports/jacoco/test/jacocoTestReport.xml'
        return {'format': 'jacoco', 'report': report, 'tool': 'jacoco'}
    if build == 'python' and ('coverage' in _read(root, 'pyproject.toml') or '.coveragerc' in files
                              or 'pytest-cov' in _read(root, 'pyproject.toml') + _read(root, 'requirements-dev.txt')):
        return {'format': 'cobertura', 'report': 'coverage.xml', 'tool': 'coverage.py'}
    if build == 'node':
        pkg = _read(root, 'package.json')
        if '"c8"' in pkg or '"nyc"' in pkg or '"vitest"' in pkg or '"jest"' in pkg:
            return {'format': 'lcov', 'report': 'coverage/lcov.info', 'tool': 'c8/nyc/jest'}
    if build == 'go':
        return {'format': 'go', 'report': 'coverage.out', 'tool': 'go test -cover'}
    if 'coverage.xml' in joined:
        return {'format': 'cobertura', 'report': 'coverage.xml', 'tool': 'unknown'}
    return {}


def detect_scanner(root, files):
    names = set(Path(f).name for f in files)
    if which('betterleaks') or '.betterleaks.toml' in names:
        return 'betterleaks'
    if '.gitleaks.toml' in names or '.gitleaksignore' in names or which('gitleaks'):
        return 'gitleaks'
    if '.secrets.baseline' in names:
        return 'detect-secrets'
    return 'betterleaks'


def detect_hook_manager(root):
    root = Path(root)
    if (root / '.pre-commit-config.yaml').is_file():
        return 'pre-commit'
    if (root / '.husky').is_dir():
        return 'husky'
    if (root / 'lefthook.yml').is_file() or (root / 'lefthook.yaml').is_file():
        return 'lefthook'
    return None


def detect(root):
    """Full detection result used by init, drafts and survey."""
    root = Path(root)
    files = _files(root)
    by_dir = {}
    for f in files:
        p = Path(f)
        if p.name in MANIFESTS or p.suffix == '.csproj':
            by_dir.setdefault(p.parent.as_posix() if p.parent.as_posix() != '.' else '', []).append(p.name)
    components, root_profiles, root_build = [], [], None
    for rel_dir in sorted(by_dir, key=lambda d: (d.count('/'), d)):
        if rel_dir and any(rel_dir.startswith(c['path'] + '/') for c in components):
            continue
        if rel_dir.count('/') > 2:
            continue
        profs, build = profile_for_dir(root, rel_dir, by_dir[rel_dir])
        if not rel_dir:
            root_profiles, root_build = profs, build
            continue
        if build:
            components.append({'path': rel_dir, 'profiles': profs, 'build': build,
                               'commands': {k: v for k, v in commands_for(root, rel_dir, build).items() if v},
                               'paths': paths_for(build, rel_dir)})
    if components and not root_build:
        top = components
        paths = {'source': [], 'tests': [], 'test_patterns': [], 'protected': ['.env*']}
        for comp in top:
            for key in ('source', 'tests', 'test_patterns', 'protected'):
                for value in comp['paths'].get(key, []):
                    if value not in paths[key]:
                        paths[key].append(value)
        commands = {}
    else:
        if root_build and components:
            for comp in components:
                comp.pop('build', None)
        paths = paths_for(root_build)
        paths['protected'] = paths.get('protected', []) + ['.env*']
        commands = {k: v for k, v in commands_for(root, '', root_build).items() if v}
    for comp in components:
        comp.pop('build', None)
    if len(components) < 2 and not root_build and components:
        comp = components[0]
        root_profiles = comp['profiles']
        commands = {k: 'cd %s && %s' % (comp['path'], v) for k, v in comp['commands'].items()}
        components = []
    paths['source'] = [s for s in paths.get('source', []) if s and (root / s).is_dir()]
    for comp in components:
        comp['paths']['source'] = [s for s in comp['paths'].get('source', []) if s and (root / s).is_dir()]
    source_files = [f for f in files if Path(f).suffix in SOURCE_EXT]
    coverage = detect_coverage(root, files, root_build)
    return {
        'profiles': root_profiles,
        'build': root_build,
        'components': components,
        'commands': commands,
        'paths': paths,
        'tools': detect_tools(root),
        'ci_provider': 'github' if (root / '.github').is_dir() or not (root / '.gitlab-ci.yml').is_file() else 'other',
        'existing_ci': sorted(p.name for p in (root / '.github' / 'workflows').glob('*.y*ml'))
        if (root / '.github' / 'workflows').is_dir() else [],
        'codeowners': next((p for p in ('.github/CODEOWNERS', 'CODEOWNERS', 'docs/CODEOWNERS')
                            if (root / p).is_file()), None),
        'hook_manager': detect_hook_manager(root),
        'kiro_specs': (root / '.kiro' / 'specs').is_dir(),
        'coverage': {k: v for k, v in coverage.items() if k in ('format', 'report')},
        'coverage_tool': coverage.get('tool'),
        'secret_scan': {'scanner': detect_scanner(root, files)},
        'size': {'files': len(files), 'source_files': len(source_files),
                 'components': max(1, len(components))},
        'has_code': bool(source_files),
    }
