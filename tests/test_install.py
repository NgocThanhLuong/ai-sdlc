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
        self.init('--profiles', 'java-spring,go', '--token-options', 'recommended')
        files, blocks, initial, _ = install.package(ROOT)
        for name, data in files.items():
            self.assertEqual((self.project / name).read_bytes(), data, name)
        for name in list(blocks) + list(initial) + ['generated/review/index.md', 'generated/manifest.json']:
            self.assertTrue((self.project / name).is_file(), name)
        skills = {p.parent.name for p in (ROOT / '.ai-sdlc/skills').glob('*/SKILL.md')}
        for base in ('.ai-sdlc/skills', '.claude/skills'):
            self.assertEqual({p.parent.name for p in (self.project / base).glob('*/SKILL.md')}, skills)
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
        self.assertNotIn('backup', git(self.project, 'status', '--porcelain', '-uall'))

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
                                                                   'profiles': None, 'tokens': None})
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
        self.init('--profiles', 'go', '--token-options', 'compact-output')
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

    def test_public_url(self):
        self.assertIsNone(install.public_url('/Users/me/ai-sdlc'))
        self.assertEqual(install.public_url('git@github.com:o/r.git\n'), 'git@github.com:o/r.git')


if __name__ == '__main__':
    unittest.main()
