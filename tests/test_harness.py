import hermetic  # noqa: F401  (first: hides the machine's own cargo and aisdlc)
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import stat
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
VENDOR = ROOT / 'vendor/harness'


class HarnessTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.project = Path(tmp.name).resolve() / 'my project'
        self.project.mkdir()
        subprocess.run(['git', 'init', '-q', str(self.project)], check=True)

    def cli(self, *args, code=0, root=ROOT, path=None):
        env = dict(os.environ, PATH=path) if path is not None else None
        done = subprocess.run([sys.executable, str(Path(root) / 'scripts/sdlc.py')] + [str(a) for a in args],
                              stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, env=env)
        out = done.stdout.decode('utf-8')
        self.assertEqual(done.returncode, code, out)
        return out

    def put(self, name, text=''):
        path = self.project / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding='utf-8')

    def names(self, folder):
        base = self.project / folder
        return {p.name for p in base.iterdir()} if base.is_dir() else set()

    def files(self):
        return {p.relative_to(self.project).as_posix() for p in self.project.rglob('*')
                if p.is_file() and '.git' not in p.relative_to(self.project).parts}

    # --- packaged copies ---

    def test_vendored_files_match_their_record(self):
        record = json.loads((VENDOR / 'PROVENANCE.json').read_text(encoding='utf-8'))
        actual = {p.relative_to(VENDOR).as_posix(): hashlib.sha256(p.read_bytes()).hexdigest()
                  for p in VENDOR.rglob('*') if p.is_file() and p.name not in ('PROVENANCE.json', '.DS_Store')}
        self.assertEqual(actual, record['files'])
        for name, source in record['sources'].items():
            self.assertRegex(source['commit'], r'^[0-9a-f]{40}$')
            self.assertTrue(source['changes'])
            self.assertIn('Apache License', (VENDOR / name / 'LICENSE').read_text(encoding='utf-8'))

    def test_vendored_content_is_inert_text(self):
        for path in VENDOR.rglob('*'):
            if not path.is_file() or path.name == '.DS_Store':
                continue
            self.assertFalse(path.is_symlink())
            text = path.read_text(encoding='utf-8')
            self.assertIsNone(re.search('[\u200b-\u200f\u202a-\u202e\u2060-\u2069\ufeff]', text), path)
            if path.suffix in ('.py', '.mjs', '.js'):
                self.assertIsNone(re.search(r'subprocess|os\.system|child_process|urllib\.request|socket|\bfetch\(|\beval\(|\bexec\(',
                                            text), path)

    def test_copilot_mentions_resolve_after_install(self):
        base, count = VENDOR / 'copilot', 0
        for path in base.rglob('*.md'):
            if path.name == 'ATTRIBUTION.md':
                continue
            text = path.read_text(encoding='utf-8')
            for kind, name in re.findall(r'\.github/(agents|references|skills)/([\w./-]+\.md)', text):
                count += 1
                self.assertTrue((base / kind / name).exists(), (path.name, name))
            self.assertIsNone(re.search(r'(?<![\w/.-])agents/[a-z0-9-]+\.md', text), path.name)
        self.assertGreater(count, 100)

    # --- choices ---

    def test_all_installs_every_component(self):
        out = self.cli('init', self.project, '--preset', 'all')
        self.assertIn('Đã cài đủ mọi thành phần', out)
        self.assertTrue({'harness', 'harness-evolve', 'code-review-ai'} <= self.names('.claude/skills'))
        self.assertTrue({'harness', 'code-review-ai'} <= self.names('.agents/skills'))
        self.assertEqual(len(self.names('.codex/agents')), 11)  # 5 harness + 6 review
        self.assertEqual(len(self.names('.github/agents')), 79)  # 73 harness + 6 review
        self.assertTrue({'pipeline-reviewer.md', 'data-pipeline-reviewer.md'} <= self.names('.github/agents'))
        self.assertEqual(len(self.names('.github/skills')), 44)
        self.assertEqual(self.names('.ai-sdlc/licenses'), {'PROVENANCE.json', 'claude-harness', 'codex-harness', 'copilot-harness'})
        for base in ('.claude/skills', '.agents/skills', '.github/skills'):
            for folder in self.names(base):
                head = (self.project / base / folder / 'SKILL.md').read_text(encoding='utf-8').split('\n---\n')[0]
                self.assertRegex(head, r'(?m)^name: "?%s"?$' % re.escape(folder))
        self.assertIn('rule above', (self.project / 'AGENTS.md').read_text(encoding='utf-8'))
        self.cli('status', root=self.project); self.cli('check', root=self.project)
        plan = self.cli('review-plan', '--summary', root=self.project)
        for category in ('PYL', 'JSL', 'LLM', 'SHL', 'DKR'):  # tool files must not look like product code
            self.assertNotIn('| %s |' % category, plan)
        self.cli('uninstall', '--purge', '--confirm', 'my project', root=self.project)
        self.assertEqual(self.files(), set())

    def test_each_provider_gets_only_its_own_files(self):
        expected = {'claude': ('.claude', {'.agents', '.codex'}), 'codex': ('.codex', {'.claude'}),
                    'copilot': ('.agents', {'.claude', '.codex'})}
        for name, (present, absent) in expected.items():
            out = self.cli('init', self.project, '--providers', name, '--learning', 'off')
            self.assertIn('Chưa gồm', out)
            top = {p.split('/')[0] for p in self.files()}
            self.assertIn(present, top, name)
            self.assertFalse(absent & top, name)
            self.assertEqual('CLAUDE.md' in top, name == 'claude')
            self.cli('status', root=self.project)
            self.cli('uninstall', '--purge', '--confirm', 'my project', root=self.project)
        self.cli('init', self.project, '--providers', 'other', code=2)

    def test_detection_uses_project_files(self):
        self.put('.codex/agents/mine.toml', 'name = "mine"\n')
        self.put('.github/copilot-instructions.md', 'mine')
        git = Path(shutil.which('git')).parent  # `which` in Git Bash prints /c/... paths Windows cannot use
        out = self.cli('init', self.project, path=str(git))
        self.assertRegex(out, r'phát hiện được: .*codex, copilot')
        self.assertTrue((self.project / '.codex/agents/mine.toml').is_file())

    def test_upgrade_can_add_and_drop_providers(self):
        self.cli('init', self.project, '--providers', 'claude', '--harness', 'none', '--learning', 'off')
        before = self.files()
        self.cli('upgrade', self.project, '--yes')
        self.assertEqual(self.files(), before)
        self.cli('upgrade', self.project, '--yes', '--providers', 'all', '--harness', 'all')
        self.assertEqual(len(self.names('.github/agents')), 79)  # 73 harness + 6 review
        self.put('.github/agents/mine.md', 'mine')
        self.cli('upgrade', self.project, '--yes', '--providers', 'claude', '--harness', 'none')
        self.assertEqual(self.files(), before | {'.github/agents/mine.md'})
        self.cli('status', root=self.project)

    def test_existing_codex_config_is_left_alone(self):
        self.put('.codex/config.toml', 'model = "mine"\n')
        out = self.cli('init', self.project, '--providers', 'codex')
        self.assertIn('.codex/config.toml là của bạn', out)
        self.assertEqual((self.project / '.codex/config.toml').read_text(), 'model = "mine"\n')
        self.cli('status', root=self.project)
        self.cli('upgrade', self.project, '--yes')
        self.cli('uninstall', '--yes', root=self.project)
        self.assertEqual((self.project / '.codex/config.toml').read_text(), 'model = "mine"\n')

    def test_existing_agent_with_same_name_stops_the_install(self):
        self.put('.github/agents/security-analyst.md', 'mine')
        before = self.files()
        self.assertIn('security-analyst.md', self.cli('init', self.project, '--preset', 'all', code=1))
        self.assertEqual(self.files(), before)

    # --- commands without AI ---

    def commands(self):
        self.cli('init', self.project, '--learning', 'off')
        return json.loads((self.project / '.ai-sdlc/project.json').read_text(encoding='utf-8'))['commands']

    def test_commands_come_from_build_files(self):
        self.put('api/build.gradle', 'x'); self.put('api/gradlew'); self.put('api/settings.gradle')
        self.put('api/core/build.gradle', 'x')
        self.put('web/package.json', '{"scripts": {"build": "x", "test": "echo \\"Error: no test specified\\" && exit 1"}}')
        self.put('work er/pyproject.toml', '[tool.pytest]'); self.put('svc/go.mod', 'module x')
        self.put('node_modules/a/package.json', '{"scripts": {"build": "evil"}}')
        commands = self.commands()
        self.assertEqual(commands['build'], {'api': 'cd api && ./gradlew assemble', 'svc': 'cd svc && go build ./...',
                                             'web': 'cd web && npm run build'})
        self.assertEqual(commands['unit'], {'api': 'cd api && ./gradlew test', 'svc': 'cd svc && go test ./...',
                                            'work er': "cd 'work er' && python3 -m pytest -q"})
        self.assertIsNone(commands['security'])

    def test_java_and_python_projects_get_a_dependency_check_and_a_proposed_sandbox_image(self):
        self.put('pom.xml', '<project><dependencies><dependency><artifactId>spring-boot-starter</artifactId>'
                            '</dependency></dependencies></project>')
        commands = self.commands()
        self.assertEqual(commands['unit'], 'mvn -B test')
        self.assertEqual(commands['security'], 'mvn -B -q dependency:list -DoutputFile=target/aisdlc-deps.txt '
                                               '&& aisdlc research deps . --fail-on high')
        config = json.loads((self.project / '.ai-sdlc/project.json').read_text(encoding='utf-8'))
        self.assertEqual(config['profiles'], ['java-spring'])
        self.assertEqual(config['sandbox']['image'], 'maven:3.9-eclipse-temurin-21')

    def test_a_python_project_without_a_dependency_file_declares_no_security_command(self):
        self.put('pyproject.toml', '[project]\ndependencies = ["fastapi"]\n[tool.pytest]\n')
        commands = self.commands()
        self.assertEqual(commands['unit'], 'python3 -m pytest -q')
        self.assertIsNone(commands['security'], 'a pyproject.toml is not a lock file: the check would have nothing to read')
        self.put('requirements.txt', 'fastapi==0.115.0\n')
        self.cli('uninstall', '--purge', '--confirm', 'my project', root=self.project)
        self.assertEqual(self.commands()['security'], 'aisdlc research deps . --fail-on high')
        config = json.loads((self.project / '.ai-sdlc/project.json').read_text(encoding='utf-8'))
        self.assertEqual(config['sandbox']['image'], 'python:3.13-slim')

    def test_run_sandbox_hands_each_command_to_aisdlc_with_no_shell_of_its_own(self):
        self.put('pom.xml', '<project>spring-boot</project>')
        self.commands()
        fake = self.project.parent / 'bin'
        fake.mkdir()
        record = self.project.parent / 'args.json'
        (fake / 'record.py').write_text('import json, sys\njson.dump(sys.argv[1:], open(%r, "w"))\n' % str(record), encoding='utf-8')
        if os.name == 'nt':
            (fake / 'aisdlc.bat').write_text('@"%s" "%s" %%*\r\n' % (sys.executable, fake / 'record.py'), encoding='utf-8')
        else:
            script = fake / 'aisdlc'
            script.write_text('#!/bin/sh\nexec "%s" "%s" "$@"\n' % (sys.executable, fake / 'record.py'), encoding='utf-8')
            script.chmod(0o755)
        path = str(fake) + os.pathsep + os.environ['PATH']
        out = self.cli('run', '--sandbox', '--deps', 'mvn -B dependency:go-offline', 'unit', root=self.project, path=path)
        self.assertIn('exit=0', out)
        self.assertEqual(json.loads(record.read_text(encoding='utf-8')),
                         ['run', '--sandbox', '--deps', 'mvn -B dependency:go-offline', '--', 'sh', '-c', 'mvn -B test'])
        self.cli('run', '--sandbox', 'unit', root=self.project, code=2)  # no aisdlc on this PATH

    def test_single_component_and_empty_project(self):
        self.assertEqual(self.commands()['unit'], None)
        self.cli('uninstall', '--purge', '--confirm', 'my project', root=self.project)
        self.put('pom.xml', '<project/>'); self.put('core/pom.xml', '<project/>')
        self.assertEqual(self.commands()['unit'], 'mvn -B test')

    @unittest.skipIf(os.name == 'nt', 'shell')
    def test_folder_names_cannot_inject_commands(self):
        self.put('a;touch pwned;b/go.mod', 'module x'); self.put('$(touch pwned)/go.mod', 'module x')
        commands = self.commands()
        for text in commands['unit'].values():
            subprocess.run(text, shell=True, cwd=str(self.project), stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        self.assertEqual(list(self.project.rglob('pwned')), [])

    # --- shell entry ---

    @unittest.skipIf(os.name == 'nt', 'sh')
    def test_install_script(self):
        script = ROOT / 'install.sh'
        self.assertTrue(script.stat().st_mode & stat.S_IXUSR)

        def run(*args):
            done = subprocess.run([str(script)] + [str(a) for a in args], cwd='/', stdin=subprocess.DEVNULL,
                                  stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
            return done.returncode, done.stdout.decode('utf-8')
        self.assertEqual(run()[0], 2)
        self.assertEqual(run(self.project, 'all', '--dry-run')[0], 0)
        self.assertEqual(self.files(), set())
        code, out = run(self.project, 'all', '--tools', 'path')
        self.assertEqual(code, 0, out)
        self.assertIn('Đã cài đủ mọi thành phần', out)
        code, out = run(self.project)  # a second run brings the project up to date instead of refusing
        self.assertEqual(code, 0, out)
        self.assertIn('Đã là bản mới nhất', out)


if __name__ == '__main__':
    unittest.main()
