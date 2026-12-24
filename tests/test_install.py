import hermetic  # noqa: F401  (first: hides the machine's own cargo and aisdlc)
import contextlib
import importlib.util
import io
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location('sdlc_for_install', ROOT / 'scripts/sdlc.py')
core = importlib.util.module_from_spec(spec)
sys.modules['sdlc_for_install'] = core
spec.loader.exec_module(core)
install = core.installer()
GIT = ['-c', 'user.name=t', '-c', 'user.email=t@example.test', '-c', 'commit.gpgsign=false', '-c', 'core.hooksPath=/dev/null']


def git(repo, *args):
    return subprocess.run(['git', '-C', str(repo)] + GIT + list(args), check=True, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE).stdout.decode()


class InstallTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.tmp = Path(tmp.name).resolve()
        self.project = self.tmp / 'my project'
        self.project.mkdir()
        git(self.project, 'init')

    def put(self, name, text, root=None):
        path = (root or self.project) / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding='utf-8')
        return path

    def text(self, name):
        return (self.project / name).read_text(encoding='utf-8')

    def snapshot(self):
        return {p.relative_to(self.project).as_posix(): p.read_bytes() for p in self.project.rglob('*')
                if p.is_file() and '.git' not in p.relative_to(self.project).parts}

    def cli(self, *args, source=ROOT):
        done = subprocess.run([sys.executable, str(Path(source) / 'scripts/sdlc.py')] + [str(a) for a in args],
                              stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        return done.returncode, done.stdout.decode('utf-8')

    def has(self, name):
        return (self.project / name).is_file()

    def init(self, *args, code=0):
        result, out = self.cli('init', self.project, *args)
        self.assertEqual(result, code, out)
        return out

    def new_source(self, version='0.9.0', name='source'):
        source = self.tmp / name
        shutil.copytree(ROOT, source, ignore=shutil.ignore_patterns('.git', 'runs', 'backup', '__pycache__', '.DS_Store'))
        self.put('VERSION', version + '\n', source)
        log = source / 'CHANGELOG.md'
        log.write_text(log.read_text(encoding='utf-8').replace('\n## ', '\n## %s - 2027-01-01\n\n- Mục thử %s\n\n## '
                                                               % (version, version), 1), encoding='utf-8')
        return source

    # --- completeness ---

    def test_the_rust_program_has_the_version_of_the_source(self):
        version = (ROOT / 'VERSION').read_text(encoding='utf-8').strip()
        for name in ('rust/Cargo.toml', 'rust/Cargo.lock'):
            self.assertIn('name = "aisdlc"\nversion = "%s"' % version, (ROOT / name).read_text(encoding='utf-8'), name)

    def test_an_older_aisdlc_on_the_machine_is_named(self):
        with self.tool('aisdlc', 'echo 0.0.1'):
            out = self.init()
            self.assertIn('aisdlc trên máy là bản 0.0.1', out)
            self.assertIn('bản 0.0.1 cũ hơn', self.cli('status', self.project)[1])
            self.assertIn('--tools build', self.cli('upgrade', self.project, '--yes')[1])

    @unittest.skipIf(os.name == 'nt', 'Windows only warns')
    def test_upgrade_rebuilds_an_older_aisdlc(self):
        with self.tool('aisdlc', 'echo 0.0.1'):
            self.init()
            with self.tool('cargo', 'echo args "$@" > "${0%/*}/cargo.log"'):
                self.assertFalse((self.tmp / 'bin/cargo.log').exists(), 'a first install does not build unasked')
                self.cli('upgrade', self.project, '--yes', '--tools', 'path')
                self.assertFalse((self.tmp / 'bin/cargo.log').exists())
                out = self.cli('upgrade', self.project, '--yes')[1]
        self.assertIn('build lại', out)
        self.assertRegex((self.tmp / 'bin/cargo.log').read_text(), r'args install --locked --path .*rust')

    @unittest.skipIf(os.name == 'nt', 'shell')
    def test_upgrade_does_not_build_for_a_project_that_never_used_aisdlc(self):
        self.init()
        with self.tool('aisdlc', 'echo 0.0.1'), self.tool('cargo', 'echo args "$@" > "${0%/*}/cargo.log"'):
            self.cli('upgrade', self.project, '--yes')
        self.assertFalse((self.tmp / 'bin/cargo.log').exists())

    def test_every_source_file_is_installed_or_explained(self):
        self.assertEqual(install.distribution_errors(ROOT), [])

    def test_unclassified_or_dead_entries_are_reported(self):
        source = self.new_source()
        self.put('docs-extra/new.md', 'x', source)
        (source / 'templates/claude.md').unlink()
        errors = '\n'.join(install.distribution_errors(source))
        self.assertIn('docs-extra/new.md', errors)
        self.assertIn('templates/claude.md', errors)
        code, out = self.cli('init', self.project, source=source)
        self.assertEqual(code, 2, out)
        self.assertEqual(self.snapshot(), {})

    def test_changelog_matches_version(self):
        version = (ROOT / 'VERSION').read_text().strip()
        self.assertEqual(re.search(r'(?m)^## (\S+)', (ROOT / 'CHANGELOG.md').read_text(encoding='utf-8')).group(1), version)

    # --- init ---

    def test_init_installs_everything_and_is_valid(self):
        self.init('--profiles', 'java-spring,go', '--token-options', 'recommended', '--providers', 'all', '--harness', 'all')
        files, blocks, initial, _ = install.package(ROOT)
        for name, data in files.items():
            self.assertEqual((self.project / name).read_bytes(), data, name)
        for name in list(blocks) + list(initial) + ['generated/review/index.md', 'generated/manifest.json']:
            self.assertTrue((self.project / name).is_file(), name)
        skills = {p.parent.name for p in (ROOT / '.ai-sdlc/skills').glob('*/SKILL.md')}
        for base in ('.ai-sdlc/skills', '.claude/skills', '.agents/skills'):
            self.assertEqual({p.parent.name for p in (self.project / base).glob('*-ai/SKILL.md')}, skills)
        project = json.loads(self.text('.ai-sdlc/project.json'))
        self.assertEqual((project['status'], project['revision'], project['profiles']),
                         ('unconfigured', '1', ['java-spring', 'go']))
        self.assertFalse(any(project['permissions'][k] for k in ('push', 'create_pr', 'merge', 'deploy_prod')))
        self.assertNotIn('EXAMPLE', self.text('.ai-sdlc/context.json') + self.text('.ai-sdlc/debt.json'))
        for command in (['status'], ['check'], ['check-definitions'], ['version'], ['review-plan', '--summary'],
                        ['validate-debt', self.project / '.ai-sdlc/debt.json']):
            code, out = self.cli(*command, source=self.project)
            self.assertEqual(code, 0, out)
        self.assertEqual([p for p in self.project.rglob('__pycache__')], [])
        record = self.text('.ai-sdlc/install.json')
        self.assertNotIn(str(ROOT), record)

    def test_installed_markdown_links_resolve(self):
        self.init()
        broken = []
        for path in (self.project / '.ai-sdlc').rglob('*.md'):
            origin = ROOT / path.relative_to(self.project / '.ai-sdlc')
            for link in re.findall(r'\]\(([^)#\s]+)', path.read_text(encoding='utf-8')):
                if not re.match(r'[a-z]+:', link) and not (path.parent / link).exists():
                    broken.append('%s -> %s' % (path.relative_to(self.project), link))
        self.assertEqual(broken, [])

    def test_init_detects_stack_but_leaves_token_choice_to_the_user(self):
        self.put('backend/build.gradle', "id 'org.springframework.boot'")
        self.put('worker/pyproject.toml', 'dependencies=["fastapi"]')
        self.put('tool/pom.xml', '<project/>')
        out = self.init()
        self.assertEqual(json.loads(self.text('.ai-sdlc/project.json'))['profiles'], ['java-spring', 'python-fastapi'])
        self.assertIn('hỏi người dùng', out)
        self.assertNotIn('optimize', json.loads(self.text('.ai-sdlc/project.json')))
        self.assertFalse((self.project / '.claude/settings.json').exists())

    def test_init_keeps_existing_content(self):
        self.put('AGENTS.md', '# Mine\n\nRule A\n')
        self.put('CLAUDE.md', 'See\n@AGENTS.md\n')
        self.put('.gitattributes', '*.bin binary\n')
        self.put('.claude/settings.json', '{"permissions": {"deny": ["Read(./x)"]}, "model": "m"}')
        out = self.init('--token-options', 'ignore-context')
        self.assertTrue(self.text('AGENTS.md').startswith('# Mine\n\nRule A\n'))
        self.assertEqual(self.text('CLAUDE.md'), 'See\n@AGENTS.md\n')
        self.assertIn('CLAUDE.md đã trỏ', out)
        self.assertTrue(self.text('.gitattributes').startswith('*.bin binary\n'))
        settings = json.loads(self.text('.claude/settings.json'))
        self.assertEqual(settings['model'], 'm')
        self.assertIn('Read(./x)', settings['permissions']['deny'])

    def test_dry_run_and_refusals_write_nothing(self):
        before = self.snapshot()
        self.init('--dry-run')
        self.init('--profiles', 'cobol', code=2)
        self.init('--token-options', 'nope', code=2)
        self.assertEqual(self.snapshot(), before)
        (self.project / 'sub').mkdir()
        for target in (self.project / 'sub', self.tmp / 'missing', ROOT):
            self.assertEqual(self.cli('init', target)[0], 2)
        plain = self.tmp / 'plain'; plain.mkdir()
        self.assertEqual(self.cli('init', plain)[0], 2)
        self.assertEqual(list(plain.iterdir()), [])
        self.assertEqual(self.cli('init', plain, '--git-init')[0], 0)
        self.assertEqual(self.cli('init', plain)[0], 2)

    def test_init_conflict_policies(self):
        self.put('scripts/sdlc.py', 'print("mine")\n')
        before = self.snapshot()
        out = self.init(code=1)
        self.assertIn('scripts/sdlc.py', out)
        self.assertEqual(self.snapshot(), before)
        self.init('--on-conflict', 'replace')
        saved = list((self.project / '.ai-sdlc/backup').rglob('sdlc.py'))
        self.assertEqual([p.read_text() for p in saved], ['print("mine")\n'])
        self.assertNotIn('.ai-sdlc/backup', git(self.project, 'status', '--porcelain', '-uall'))

    def test_foreign_generated_files_are_never_touched(self):
        self.put('generated/client/api.ts', 'mine')
        before = self.snapshot()
        for policy in ('keep', 'replace'):
            self.init('--on-conflict', policy, code=2)
        self.init(code=2)
        self.assertEqual(self.snapshot(), before)

    @unittest.skipIf(os.name == 'nt', 'symlinks')
    def test_symlinks_are_not_followed(self):
        outside = self.tmp / 'outside'; outside.mkdir()
        (self.project / '.claude').symlink_to(outside, target_is_directory=True)
        self.init(code=2)
        self.assertEqual(list(outside.iterdir()), [])
        (self.project / '.claude').unlink()
        self.put('AGENTS.md', 'a\n')
        (self.project / 'CLAUDE.md').symlink_to('AGENTS.md')
        self.init()
        self.assertTrue((self.project / 'CLAUDE.md').is_symlink())

    def test_failed_write_is_rolled_back(self):
        self.put('AGENTS.md', 'mine\n')
        before = self.snapshot()
        change, _ = install.build(core, self.project, ROOT, None, {'ci': True, 'on_conflict': 'stop',
                                                                   'profiles': None, 'tokens': None, 'learning': None,
            'providers': ['claude'], 'harness': 'none'})
        real, calls = install.store, []

        def failing(path, data):
            calls.append(path)
            if len(calls) == 40:
                raise OSError('disk full')
            real(path, data)
        with mock.patch.object(install, 'store', failing), self.assertRaises(OSError):
            install.apply(self.project, change)
        self.assertEqual(self.snapshot(), before)

    # --- upgrade ---

    def installed(self):
        self.init('--profiles', 'go', '--token-options', 'compact-output', '--providers', 'claude')
        path = self.project / '.ai-sdlc/context.json'
        data = json.loads(path.read_text(encoding='utf-8')); data['title'] = 'Của tôi'
        path.write_text(json.dumps(data, ensure_ascii=False), encoding='utf-8')
        agents = self.project / 'AGENTS.md'
        agents.write_text('Của tôi trước\n\n' + agents.read_text(encoding='utf-8') + '\nCủa tôi sau\n', encoding='utf-8')
        self.assertEqual(self.cli('generate', source=self.project)[0], 0)

    def upgrade(self, source, *args, code=0):
        result, out = self.cli('upgrade', self.project, *args, source=source)
        self.assertEqual(result, code, out)
        return out

    def test_upgrade_same_version_changes_nothing(self):
        self.installed()
        before = self.snapshot()
        self.assertIn('mới nhất', self.upgrade(ROOT))
        self.assertEqual(self.snapshot(), before)

    def test_upgrade_adds_updates_removes_and_keeps_project_data(self):
        self.installed()
        source = self.new_source()
        skill = source / '.ai-sdlc/skills/pr-handoff-ai/SKILL.md'
        skill.write_text(skill.read_text(encoding='utf-8') + 'New line\n', encoding='utf-8')
        self.put('docs/added.md', 'New doc\n', source)
        (source / 'docs/operations.md').unlink()
        agents = source / 'AGENTS.md'
        agents.write_text(agents.read_text(encoding='utf-8') + 'New rule.\n', encoding='utf-8')
        own = {n: self.text('.ai-sdlc/' + n) for n in ('project.json', 'context.json', 'debt.json')}
        before = self.snapshot()
        out = self.upgrade(source, '--dry-run')
        self.assertIn('Mục thử 0.9.0', out)
        self.assertEqual(self.snapshot(), before)
        self.upgrade(source)
        self.assertEqual({n: self.text('.ai-sdlc/' + n) for n in own}, own)
        for base in ('.ai-sdlc', '.claude'):
            self.assertIn('New line', self.text(base + '/skills/pr-handoff-ai/SKILL.md'))
        self.assertTrue((self.project / '.ai-sdlc/docs/added.md').is_file())
        self.assertFalse((self.project / '.ai-sdlc/docs/operations.md').exists())
        text = self.text('AGENTS.md')
        self.assertTrue(text.startswith('Của tôi trước\n') and text.endswith('Của tôi sau\n'))
        self.assertIn('New rule.', text)
        self.assertEqual(text.count('ai-sdlc:begin'), 1)
        self.assertIn('0.9.0', self.cli('version', source=self.project)[1])
        self.assertEqual(self.cli('status', source=self.project)[0], 0)
        self.assertIn('--allow-downgrade', self.upgrade(ROOT, code=2))
        self.upgrade(ROOT, '--allow-downgrade')
        self.assertTrue((self.project / '.ai-sdlc/docs/operations.md').is_file())
        self.assertFalse((self.project / '.ai-sdlc/docs/added.md').exists())

    def test_upgrade_never_silently_loses_local_edits(self):
        self.installed()
        source = self.new_source()
        name = '.ai-sdlc/skills/pr-handoff-ai/SKILL.md'
        mine = self.text(name) + 'Của tôi\n'
        self.put(name, mine)
        self.put('AGENTS.md', self.text('AGENTS.md').replace('## AI SDLC', '## AI SDLC sửa'))
        code, out = self.cli('status', source=self.project)
        self.assertEqual(code, 1)
        self.assertIn('Đã sửa tay: ' + name, out)
        before = self.snapshot()
        out = self.upgrade(source, code=1)
        self.assertTrue(name in out and 'AGENTS.md' in out)
        self.assertEqual(self.snapshot(), before)
        self.assertIn('Giữ bản của bạn', self.upgrade(source, '--on-conflict', 'keep'))
        self.assertEqual(self.text(name), mine)
        self.assertIn('AI SDLC sửa', self.text('AGENTS.md'))
        self.upgrade(source, code=1)
        self.upgrade(source, '--on-conflict', 'replace')
        self.assertNotEqual(self.text(name), mine)
        saved = [p.read_text(encoding='utf-8') for p in (self.project / '.ai-sdlc/backup').rglob('SKILL.md')]
        self.assertEqual(saved, [mine])
        self.assertEqual(self.cli('status', source=self.project)[0], 0)

    def test_upgrade_restores_missing_and_handles_crlf(self):
        self.installed()
        (self.project / '.ai-sdlc/catalog.json').unlink()
        path = self.project / '.ai-sdlc/workflows.json'
        path.write_bytes(path.read_bytes().replace(b'\n', b'\r\n'))
        self.assertEqual(self.cli('status', source=self.project)[0], 2)
        self.upgrade(ROOT)
        self.assertEqual(self.cli('status', source=self.project)[0], 0)

    def test_edited_generated_view_is_reported(self):
        self.installed()
        self.put('generated/pr/go.md', 'edited')
        self.assertIn('generated/pr/go.md', self.upgrade(ROOT, code=1))
        self.upgrade(ROOT, '--on-conflict', 'keep', code=2)
        self.upgrade(ROOT, '--on-conflict', 'replace')
        self.assertEqual(self.cli('check', source=self.project)[0], 0)

    def test_tampered_record_cannot_reach_outside(self):
        self.installed()
        victim = self.put('victim.txt', 'x', self.tmp)
        record = json.loads(self.text('.ai-sdlc/install.json'))
        record['managed_files']['../victim.txt'] = install.digest(b'x')
        self.put('.ai-sdlc/install.json', json.dumps(record))
        self.upgrade(ROOT, code=2)
        self.assertTrue(victim.exists())
        self.put('.ai-sdlc/install.json', '{"engine_version": 1}')
        self.upgrade(ROOT, code=2)

    def test_legacy_install_without_block_record(self):
        self.installed()
        record = json.loads(self.text('.ai-sdlc/install.json'))
        record.pop('blocks'); record['engine_version'] = '0.1.0'
        self.put('.ai-sdlc/install.json', json.dumps(record))
        self.put('AGENTS.md', '# R\n\n<!-- ai-sdlc:begin (managed by AI SDLC v0.1.0; x) -->\nold\n<!-- ai-sdlc:end -->\n')
        self.put('CLAUDE.md', '<!-- ai-sdlc:begin (managed by AI SDLC v0.1.0) -->\n@AGENTS.md\n<!-- ai-sdlc:end -->\n')
        out = self.upgrade(ROOT, code=1)
        self.assertIn('AGENTS.md', out)
        self.assertNotIn('CLAUDE.md:', out)
        self.upgrade(ROOT, '--on-conflict', 'replace')
        self.assertEqual(self.text('AGENTS.md').count('ai-sdlc:begin'), 1)

    def test_upgrade_to_a_tag_from_the_project_itself(self):
        self.installed()
        source = self.new_source('0.8.0')
        git(source, 'init'); git(source, 'add', '-A'); git(source, 'commit', '-m', 'a'); git(source, 'tag', 'v0.8.0')
        git(source, 'remote', 'add', 'origin', 'https://user:secret@example.test/ai-sdlc.git')
        self.put('VERSION', '0.9.0\n', source); git(source, 'commit', '-am', 'b'); git(source, 'tag', 'v0.9.0')
        self.assertIn('v0.9.0, v0.8.0', self.cli('version', source=source)[1])
        self.assertIn('--source', self.cli('upgrade', source=self.project)[1])
        for ref, code in (('v9.9.9', 2), ('v0.8.0', 0), ('v0.9.0', 0)):
            result, out = self.cli('upgrade', '--source', source, '--ref', ref, source=self.project)
            self.assertEqual(result, code, out)
        record = json.loads(self.text('.ai-sdlc/install.json'))
        self.assertEqual((record['engine_version'], record['source_url'], record['source_dirty']),
                         ('0.9.0', 'https://example.test/ai-sdlc.git', False))
        self.assertEqual(record['source_commit'], git(source, 'rev-parse', 'v0.9.0').strip())

    # --- uninstall ---

    def remove(self, *args, code=0, source=None):
        result, out = self.cli('uninstall', *([self.project] if source else []), *args, source=source or self.project)
        self.assertEqual(result, code, out)
        return out

    def test_init_then_uninstall_restores_the_project(self):
        self.put('AGENTS.md', '# Mine\n\nRule A\n')
        self.put('CLAUDE.md', 'Hello\n')
        self.put('.gitattributes', '*.bin binary\n')
        self.put('.claude/settings.json', json.dumps({'permissions': {'deny': ['Read(./x)']}, 'model': 'm'}, indent=2) + '\n')
        self.put('.claude/skills/mine/SKILL.md', 'mine')
        self.put('.cursorignore', 'secret/\n')
        self.put('scripts/own.sh', 'x')
        before = self.snapshot()
        self.init('--token-options', 'recommended')
        self.put('generated/.DS_Store', 'x')
        installed = self.snapshot()
        for args, code in ((['--dry-run'], 0), ([], 1)):
            self.remove(*args, code=code)
            self.assertEqual(self.snapshot(), installed)
        out = self.remove('--yes')
        after = self.snapshot()
        own = {'.ai-sdlc/project.json', '.ai-sdlc/context.json', '.ai-sdlc/debt.json'}
        self.assertEqual(set(after) - set(before), own)
        self.assertEqual({k: v for k, v in after.items() if k in before}, before)
        self.assertFalse((self.project / 'generated').exists())
        self.assertIn('Giữ lại dữ liệu', out)
        self.assertEqual(self.cli('status', self.project)[0], 2)

    def test_uninstall_fresh_project_and_reinstall(self):
        self.init('--profiles', 'go', '--token-options', 'recommended')
        self.put('.ai-sdlc/survey/stack.md', 'mine')
        self.remove('--yes')
        self.assertEqual(set(self.snapshot()), {'.ai-sdlc/' + n for n in (
            'project.json', 'context.json', 'debt.json', 'survey/stack.md')})
        self.init()
        project = json.loads(self.text('.ai-sdlc/project.json'))
        self.assertEqual(project['profiles'], ['go'])
        self.assertIn('compact-output', project['optimize']['token_options'])
        self.assertEqual(self.cli('status', source=self.project)[0], 0)

    def test_first_install_turns_the_guard_on_only_when_aisdlc_is_there(self):
        tools = self.tmp / 'bin'
        tools.mkdir()
        fake = tools / ('aisdlc.cmd' if os.name == 'nt' else 'aisdlc')
        fake.write_text('@exit /b 0\n' if os.name == 'nt' else '#!/bin/sh\nexit 0\n', encoding='utf-8')
        fake.chmod(0o755)
        with mock.patch.dict(os.environ, PATH=str(tools) + os.pathsep + os.environ['PATH']):
            self.init('--no-guard', '--providers', 'claude')
            self.assertNotIn('guard tool', self.text('.claude/settings.json') if self.has('.claude/settings.json') else '')
            self.remove('--yes', '--purge', '--confirm', 'my project')
            self.init('--providers', 'claude')
            self.assertIn('aisdlc guard tool', self.text('.claude/settings.json'))
            code, out = self.cli('--root', self.project, 'mcp', 'enable')
            self.assertEqual(code, 0, out)
            self.remove('--yes')
        for name in ('.claude/settings.json', '.mcp.json'):
            self.assertNotIn('aisdlc', self.text(name) if self.has(name) else '')

    # --- one command, on every system ---

    def tool(self, name, body='exit 0'):
        """A fake program on PATH: a .cmd file on Windows, a shell script elsewhere."""
        folder = self.tmp / 'bin'
        folder.mkdir(exist_ok=True)
        path = folder / (name + '.cmd' if os.name == 'nt' else name)
        path.write_text('@%s\n' % body.replace('exit 0', 'exit /b 0') if os.name == 'nt' else '#!/bin/sh\n%s\n' % body, encoding='utf-8')
        path.chmod(0o755)
        # git and Python stay reachable; the machine's own cargo and aisdlc do not
        found = [str(Path(shutil.which(n)).parent) for n in ('git',)] + [str(Path(sys.executable).parent)]
        keep = [p for p in os.environ['PATH'].split(os.pathsep) if not any(
            (Path(p) / (n + e)).exists() for n in ('cargo', 'aisdlc') for e in ('', '.exe', '.cmd'))]
        return mock.patch.dict(os.environ, PATH=os.pathsep.join([str(folder)] + keep + found))

    WIRED = {'.claude/settings.json': 'aisdlc guard tool', '.cursor/hooks.json': 'aisdlc guard tool', '.mcp.json': 'aisdlc',
             '.cursor/mcp.json': 'aisdlc', '.vscode/mcp.json': 'aisdlc', '.codex/config.toml': '[mcp_servers.ai-sdlc]'}

    def test_one_command_sets_up_and_upgrades_everything(self):
        with self.tool('aisdlc'):
            code, out = self.cli('install', self.project, 'all', '--tools', 'path')
            self.assertEqual(code, 0, out)
            self.assertIn('KẾT QUẢ: ĐỦ', out)
            for name, text in self.WIRED.items():
                self.assertIn(text, self.text(name), name)
            self.assertIn('max_concurrent_threads_per_session', self.text('.codex/config.toml'))
            before = self.snapshot()
            for words in (['all'], ['all'], []):  # the same command again: up to date, nothing moves
                code, out = self.cli('install', self.project, *words, '--tools', 'path')
                self.assertEqual(code, 0, out)
                self.assertIn('Đã là bản mới nhất', out)
                self.assertEqual(self.snapshot(), before)
            # a new version: files change, what was wired stays wired, deleted parts come back
            (self.project / '.cursor/hooks.json').unlink()
            (self.project / 'scripts/sdlc_gate.py').unlink()
            code, out = self.cli('install', self.project, 'all', '--tools', 'path', source=self.new_source())
            self.assertEqual(code, 0, out)
            self.assertIn('Mục thử 0.9.0', out)
            self.assertIn('KẾT QUẢ: ĐỦ', out)
            for name, text in self.WIRED.items():
                self.assertIn(text, self.text(name), name)
            # tools taken out of the project lose their hooks; Codex keeps MCP when only the harness goes
            code, out = self.cli('upgrade', self.project, '--providers', 'claude,codex', '--harness', 'none', '--allow-downgrade')
            self.assertEqual(code, 0, out)
            self.assertFalse(self.has('.cursor/hooks.json') or self.has('.cursor/mcp.json') or self.has('.vscode/mcp.json'), out)
            self.assertTrue(self.text('.codex/config.toml').startswith('# ai-sdlc:begin'))
            self.remove('--yes')
        for name in self.WIRED:
            self.assertNotIn('aisdlc', self.text(name) if self.has(name) else '')

    def test_upgrade_keeps_the_binary_a_person_chose(self):
        with self.tool('aisdlc'):
            self.init('--providers', 'claude,codex')
            path = self.put('bin/aisdlc.EXE' if os.name == 'nt' else 'bin/aisdlc', '', self.tmp).as_posix()  # which() says .EXE
            for what in ('guard', 'mcp'):
                self.assertEqual(self.cli('--root', self.project, what, 'enable', '--binary', path)[0], 0)
            before = self.snapshot()
            code, out = self.cli('install', self.project, 'all', '--tools', 'path', '--providers', 'claude,codex', '--harness', 'core')
            self.assertEqual(code, 0, out)
            for name in ('.claude/settings.json', '.mcp.json', '.codex/config.toml'):
                self.assertIn(path, self.text(name))
            self.assertEqual(before['.mcp.json'], self.snapshot()['.mcp.json'])

    def test_a_settings_file_we_cannot_read_stops_only_that_tool(self):
        self.put('.vscode/mcp.json', '{ // mine\n}')
        with self.tool('aisdlc'):
            code, out = self.cli('install', self.project, 'all', '--tools', 'path')
        self.assertEqual(code, 1, out)
        self.assertIn('hãy tự sửa .vscode/mcp.json', out)
        self.assertEqual(self.text('.vscode/mcp.json'), '{ // mine\n}')
        self.assertIn('[mcp_servers.ai-sdlc]', self.text('.codex/config.toml'))

    def test_build_uses_cargo_and_says_when_it_cannot(self):
        with self.tool('git-unused'):
            code, out = self.cli('install', self.project, 'all', '--tools', 'build')
            self.assertEqual(code, 0, out)
            self.assertIn('không có cargo', out)
            self.assertFalse(self.has('.mcp.json'))
            self.assertFalse(self.has('.cursor/hooks.json'))  # fail-closed without the binary would block every command
        with self.tool('cargo', 'if not "%1"=="version" echo args %*> "%~dp0cargo.log" & copy "%~f0" "%~dp0aisdlc.cmd" >nul & exit 0' if os.name == 'nt' else
                       '[ "$1" = version ] && exit 0; echo args "$@" > "${0%/*}/cargo.log"; cp "$0" "${0%/*}/aisdlc"'):
            code, out = self.cli('install', self.project, 'all', '--tools', 'build')
            self.assertEqual(code, 0, out)
        self.assertRegex((self.tmp / 'bin/cargo.log').read_text(), r'args install --locked --path .*rust')
        self.assertIn('aisdlc', self.text('.mcp.json'))
        (self.tmp / 'bin' / ('aisdlc.cmd' if os.name == 'nt' else 'aisdlc')).unlink()
        with self.tool('cargo', 'exit /b 3' if os.name == 'nt' else 'exit 3'):
            code, out = self.cli('install', self.project, 'all', '--tools', 'build')
        self.assertEqual(code, 1, out)
        self.assertIn('Build aisdlc lỗi (mã 3)', out)

    def test_typed_answers_work_on_every_system(self):
        """The pseudo-terminal tests cannot run on Windows; this one types into the same questions there too."""
        self.put('go.mod', 'module x')
        with self.tool('aisdlc'), mock.patch.object(core, 'has_terminal', lambda *_: True), \
                mock.patch('builtins.input', lambda prompt: ''), contextlib.redirect_stdout(io.StringIO()) as out:
            args = ['sdlc.py', 'install', str(self.project)]
            with mock.patch.object(sys, 'argv', args):
                self.assertEqual(core.main(), 0, out.getvalue())
            self.assertIn('Cài công cụ aisdlc?', out.getvalue())
            self.assertIn('KẾT QUẢ: ĐỦ', out.getvalue())
            self.assertIn('aisdlc', self.text('.mcp.json'))
            with mock.patch.object(sys, 'argv', args):  # again: offers to complete, Enter accepts
                self.assertEqual(core.main(), 0, out.getvalue())
        self.assertIn('Project này đã cài AI SDLC', out.getvalue())

    def test_shared_commands_are_translated_for_cmd(self):
        for command, expected in (("cd 'a b' && ./gradlew test", 'cd "a b" && .\\gradlew test'), ('./mvnw -B test', '.\\mvnw -B test'),
                                  ('python3 -m pytest -q', 'python -m pytest -q'), ('npm test ./x python3', 'npm test ./x python3')):
            self.assertEqual(core.for_cmd(command), expected)
        self.put('a b/gradlew', '#!/bin/sh\necho built $1\n').chmod(0o755)
        self.put('a b/gradlew.bat', '@echo built %1\n')
        with contextlib.redirect_stdout(io.StringIO()) as out:
            self.assertEqual(core.run_compact(self.project, "cd 'a b' && ./gradlew test"), 0, out.getvalue())
        self.assertIn('built test', out.getvalue())

    def test_uninstall_respects_local_edits(self):
        self.installed()
        name = '.ai-sdlc/skills/pr-handoff-ai/SKILL.md'
        self.put(name, 'Của tôi\n')
        self.put('AGENTS.md', self.text('AGENTS.md').replace('## AI SDLC', '## Luật riêng'))
        before = self.snapshot()
        out = self.remove('--yes', code=1)
        self.assertTrue(name in out and 'AGENTS.md' in out)
        self.assertEqual(self.snapshot(), before)
        self.remove('--yes', '--on-conflict', 'keep')
        self.assertEqual(self.text(name), 'Của tôi\n')
        self.assertIn('## Luật riêng', self.text('AGENTS.md'))
        self.assertNotIn('ai-sdlc-options', self.text('AGENTS.md'))
        self.assertFalse((self.project / '.ai-sdlc/install.json').exists())

    def test_uninstall_replace_backs_up_edits(self):
        self.installed()
        self.put('scripts/sdlc_install.py', self.text('scripts/sdlc_install.py') + '# mine\n')
        self.put('AGENTS.md', self.text('AGENTS.md').replace('## Tiết kiệm token', '## Riêng'))
        self.remove('--yes', '--on-conflict', 'replace', source=ROOT)
        self.assertEqual(self.text('AGENTS.md'), 'Của tôi trước\n\nCủa tôi sau\n')
        saved = {p.name: p.read_text(encoding='utf-8') for p in (self.project / '.ai-sdlc/backup').rglob('*') if p.is_file()}
        self.assertTrue(saved['sdlc_install.py'].endswith('# mine\n'))
        self.assertIn('## Riêng', saved['AGENTS.md'])

    def test_purge_needs_the_project_name(self):
        self.installed()
        self.put('src/a.go', 'package a')
        before = self.snapshot()
        for args in (['--purge'], ['--purge', '--yes'], ['--purge', '--confirm', 'other']):
            self.assertIn('chưa commit', self.remove(*args, code=1))
            self.assertEqual(self.snapshot(), before)
        self.remove('--purge', '--confirm', 'my project')
        self.assertEqual(set(self.snapshot()), {'AGENTS.md', 'src/a.go'})

    def test_uninstall_keeps_foreign_generated_files_and_refuses_unsafe_targets(self):
        self.installed()
        self.put('generated/mine.txt', 'mine')
        record = self.text('.ai-sdlc/install.json')
        bad = json.loads(record); bad['managed_files']['src/../../x'] = 'a'
        self.put('.ai-sdlc/install.json', json.dumps(bad))
        before = self.snapshot()
        self.remove('--yes', code=2)
        self.assertEqual(self.snapshot(), before)
        self.put('.ai-sdlc/install.json', record)
        self.assertIn('generated/mine.txt', self.remove('--yes'))
        self.assertEqual(self.text('generated/mine.txt'), 'mine')
        self.assertFalse((self.project / 'generated/review').exists())
        self.assertEqual(self.cli('uninstall', ROOT)[0], 2)
        self.assertEqual(self.cli('uninstall')[0], 2)

    def test_failed_uninstall_is_rolled_back(self):
        self.installed()
        before = self.snapshot()
        record = install.read_record(self.project)
        change = install.plan_uninstall(core, self.project, record, 'stop', {}, False)
        self.assertEqual(change.delete[-1], install.RECORD)
        with mock.patch.object(install, 'prune', side_effect=[None] * 30 + [OSError('busy')]), self.assertRaises(OSError):
            install.apply(self.project, change)
        self.assertEqual(self.snapshot(), before)

    # --- presets ---

    def test_presets_install_in_one_command(self):
        options = core.load_token_options(ROOT)['options']
        expected = {'default': [o['id'] for o in options if o['recommended']], 'all': [o['id'] for o in options]}
        self.put('go.mod', 'module x')
        for number, (name, ids) in enumerate(expected.items()):
            if number:
                self.remove('--purge', '--confirm', 'my project')
            out = self.init('--preset', name)
            project = json.loads(self.text('.ai-sdlc/project.json'))
            self.assertEqual((project['profiles'], project['optimize']['token_options']), (['go'], ids))
            self.assertEqual(project['status'], 'unconfigured')
            self.assertEqual('Cần bạn tự cài' in out, name == 'all')
            self.assertEqual(self.cli('status', source=self.project)[0], 0)
        out = self.cli('presets')[1]
        for text in ('Gói default', 'Gói all', 'explore-subagent', 'serena', '8 stack'):
            self.assertIn(text, out)

    def test_preset_still_stops_on_conflict(self):
        self.put('scripts/sdlc.py', 'mine')
        before = self.snapshot()
        self.init('--preset', 'full', code=1)
        self.assertEqual(self.snapshot(), before)

    # --- security: every case below was a working attack before it was fixed ---

    def outside(self):
        return self.put('outside.txt', 'original', self.tmp)

    @unittest.skipIf(os.name == 'nt', 'symlinks')
    def test_planted_links_cannot_redirect_writes(self):
        victim = self.outside()
        self.put('AGENTS.md', 'payload\n')
        (self.project / 'AGENTS.md.ai-sdlc-tmp').symlink_to(victim)
        self.init('--token-options', 'none', '--providers', 'claude')
        for name, command in (('generated/pr/go.md', ['generate']),
                              ('AGENTS.md', ['token-options', '--select', 'recommended']),
                              ('.claude/settings.json', ['token-options', '--select', 'recommended'])):
            path = self.project / name
            saved = path.read_bytes() if path.exists() else None
            if saved is not None:
                path.unlink()
            path.symlink_to(victim)
            self.assertEqual(self.cli(*command, source=self.project)[0], 2, name)
            path.unlink()
            if saved is not None:
                path.write_bytes(saved)
        runs = self.project / '.ai-sdlc/runs'
        folder = self.tmp / 'folder'; folder.mkdir()
        runs.symlink_to(folder, target_is_directory=True)
        with self.assertRaises(ValueError): core.run_compact(self.project, [sys.executable, '-c', ''])
        self.assertEqual(list(folder.iterdir()), [])
        self.assertEqual(victim.read_text(), 'original')

    def test_project_json_cannot_remove_the_users_own_deny_rules(self):
        self.init('--token-options', 'ignore-context', '--providers', 'claude')
        rules = ['Bash(git push:*)', 'Read(./private/**)']
        settings = json.loads(self.text('.claude/settings.json')); settings['permissions']['deny'] += rules
        self.put('.claude/settings.json', json.dumps(settings))
        project = json.loads(self.text('.ai-sdlc/project.json')); project['optimize']['managed_deny'] += rules
        self.put('.ai-sdlc/project.json', json.dumps(project))
        self.assertEqual(self.cli('token-options', '--select', 'none', source=self.project)[0], 0)
        self.assertEqual(json.loads(self.text('.claude/settings.json'))['permissions']['deny'], rules)
        project = json.loads(self.text('.ai-sdlc/project.json')); project['optimize']['managed_deny'] = rules
        self.put('.ai-sdlc/project.json', json.dumps(project)); self.cli('generate', source=self.project)
        self.remove('--yes')
        self.assertEqual(json.loads(self.text('.claude/settings.json'))['permissions']['deny'], rules)

    def test_run_only_accepts_declared_commands_without_a_terminal(self):
        self.init()
        marker = self.project / 'marker'
        touch = [sys.executable, '-c', 'open(%r, "w")' % str(marker)]
        for args in (['run', '--'] + touch, ['run', 'unit'], ['run']):
            self.assertEqual(self.cli(*args, source=self.project)[0], 2)
        self.assertFalse(marker.exists())
        project = json.loads(self.text('.ai-sdlc/project.json'))
        project['commands'].update(unit={'a': 'echo one && echo two', 'b': 'exit 4'}, build='echo built')
        self.put('.ai-sdlc/project.json', json.dumps(project))
        code, out = self.cli('run', 'unit.a', source=self.project)
        self.assertEqual((code, 'two' in out), (0, True))
        self.assertEqual(self.cli('run', 'unit', source=self.project)[0], 4)
        self.assertEqual(self.cli('run', '--', 'echo', 'built', source=self.project)[0], 0)
        self.assertEqual(self.cli('run', '--', 'echo', 'built', 'x', source=self.project)[0], 2)

    @unittest.skipIf(os.name == 'nt', 'file modes')
    def test_logs_are_private(self):
        self.init()
        with contextlib.redirect_stdout(io.StringIO()):
            core.run_compact(self.project, [sys.executable, '-c', 'print(1)'])
        for path in (self.project / '.ai-sdlc/runs').glob('*.log'):
            self.assertEqual(path.stat().st_mode & 0o077, 0)

    def test_project_scripts_cannot_shadow_the_standard_library(self):
        self.init()
        for name in ('json', 'tempfile', 'shlex'):
            self.put('scripts/%s.py' % name, 'raise SystemExit("shadowed")')
        self.assertEqual(self.cli('status', source=self.project)[0], 0)

    def test_record_cannot_delete_project_files(self):
        self.init()
        self.put('src/app.py', 'x')
        self.put('.ai-sdlc/survey/stack.md', 'x')
        record = json.loads(self.text('.ai-sdlc/install.json'))
        for name in ('src/app.py', '.ai-sdlc/survey/stack.md', '.ai-sdlc/debt.json', 'README.md'):
            record['managed_files'][name] = install.digest(b'x')
        self.put('.ai-sdlc/install.json', json.dumps(record))
        self.assertIn('ngoài phạm vi', self.upgrade(ROOT))
        self.put('.ai-sdlc/install.json', json.dumps(record))
        self.remove('--yes')
        for name in ('src/app.py', '.ai-sdlc/survey/stack.md', '.ai-sdlc/debt.json'):
            self.assertTrue((self.project / name).exists(), name)
        for name in ('.git/config', '.GIT/hooks/x', 'a/.git/config', '/etc/x', 'a/../../x', 'C:x', ''):
            with self.assertRaises(install.InstallError): install.safe_path(name)

    @unittest.skipIf(os.name == 'nt', 'file names and shell')
    def test_hostile_names_and_git_config_are_inert(self):
        marker = self.tmp / 'ran'
        hook = self.put('hook.sh', '#!/bin/sh\ntouch "%s"\n' % marker, self.tmp); hook.chmod(0o755)
        git(self.project, 'config', 'core.fsmonitor', str(hook))
        self.init()
        marker.unlink() if marker.exists() else None
        self.put('a\x1b[2J\u202eb.sh', 'x')
        code, out = self.cli('review-plan', '--summary', source=self.project)
        self.assertEqual(code, 0)
        self.assertFalse(marker.exists())
        self.assertFalse('\x1b' in out or '\u202e' in out)
        self.assertEqual(core.plain('\x1b[31mred\x1b[0m\a'), 'red?')

    def test_remote_source_needs_a_person(self):
        self.installed()
        before = self.snapshot()
        self.assertIn('người dùng phải tự chạy', self.cli('upgrade', '--source', 'https://example.invalid/x.git',
                                                          source=self.project)[1])
        self.assertEqual(self.snapshot(), before)

    def test_public_url(self):
        self.assertIsNone(install.public_url('/Users/me/ai-sdlc'))
        self.assertEqual(install.public_url('git@github.com:o/r.git\n'), 'git@github.com:o/r.git')


if __name__ == '__main__':
    unittest.main()
