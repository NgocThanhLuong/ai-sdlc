import hermetic  # noqa: F401  (first: hides the machine's own cargo and aisdlc)
import importlib.util
import json
import os
from pathlib import Path
import re
import select
import subprocess
import sys
import tempfile
import time
import unittest
from unittest import mock

ROOT = Path(__file__).resolve().parents[1]


@unittest.skipIf(os.name == 'nt', 'needs a pseudo terminal')
class WizardTests(unittest.TestCase):
    """Types answers into the real installer running in a pseudo terminal."""

    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.project = Path(tmp.name).resolve() / 'my project'
        self.project.mkdir()
        subprocess.run(['git', 'init', '-q', str(self.project)], check=True)

    def talk(self, args, answers, cwd=None):
        import pty
        pid, fd = pty.fork()
        if pid == 0:
            os.chdir(str(cwd or self.project))
            os.execv(str(args[0]), [str(a) for a in args])
        out, given, end = b'', 0, time.time() + 90
        while time.time() < end:
            if select.select([fd], [], [], 0.3)[0]:
                try:
                    data = os.read(fd, 65536)
                except OSError:
                    break
                if not data:
                    break
                out += data
                continue
            if given < len(answers) and out.decode('utf-8', 'ignore').endswith(': '):
                os.write(fd, answers[given] if isinstance(answers[given], bytes) else answers[given].encode() + b'\n')
                given += 1
        status = os.waitpid(pid, 0)[1]
        text = out.decode('utf-8', 'replace').replace('\r\n', '\n')
        self.assertEqual(given, len(answers), text)
        return (os.WEXITSTATUS(status) if os.WIFEXITED(status) else -1), text

    def files(self):
        return {p.relative_to(self.project).as_posix() for p in self.project.rglob('*')
                if p.is_file() and '.git' not in p.relative_to(self.project).parts}

    def config(self):
        return json.loads((self.project / '.ai-sdlc/project.json').read_text(encoding='utf-8'))

    def status(self):
        return subprocess.run([sys.executable, str(self.project / 'scripts/sdlc.py'), 'status'], stdout=subprocess.PIPE).stdout.decode()

    def test_pressing_enter_installs_everything(self):
        (self.project / 'go.mod').write_text('module x')
        # project path + stacks + tools + harness + learning + tokens x2 + ci + confirm
        code, out = self.talk([ROOT / 'install.sh', '--tools', 'skip'], [''] * 9)
        self.assertEqual(code, 0, out)
        self.assertIn('KẾT QUẢ: ĐỦ', out)
        self.assertNotIn('✗', out)
        self.assertEqual(self.config()['profiles'], ['go'])
        self.assertIn('[7/7]', out)
        numbers = [tuple(map(int, m)) for m in re.findall(r'đủ +(\d+)/(\d+) file', out)]
        total = int(re.search(r'(\d+)/\1 file, không thiếu', out).group(1))
        self.assertEqual(sum(a for a, _ in numbers), total)

    def test_wrong_answers_are_asked_again(self):
        # stacks: abc -> 1 9 -> 1,2 | tools: x -> 1 | harness (no ready-made teams without Copilot): maybe -> 2 |
        # learning: n | tokens: 0, 0 | ci: n | "Bắt đầu cài?": Enter
        code, out = self.talk([ROOT / 'install.sh', self.project, '--tools', 'skip'],
                              ['abc', '1 9', '1,2', 'x', '1', 'maybe', '2', 'n', '0', '0', 'n', ''])
        self.assertEqual(code, 0, out)
        self.assertEqual(out.count('Chưa hiểu'), 4)
        self.assertIn('ĐÚNG NHƯ ĐÃ CHỌN', out)
        self.assertEqual(self.config()['profiles'], ['java-spring', 'typescript-node'])
        self.assertFalse({p.split('/')[0] for p in self.files()} & {'.github', '.codex', '.agents'})
        for label in ('Nhóm agent cho Codex', 'Kiểm tra tự động trên GitHub', 'Tự học từ lỗi', 'Tiết kiệm token'):
            self.assertIn(label, out.split('Chưa gồm:')[1].split('\n')[0])

    def test_stopping_writes_nothing(self):
        # project given + git present: 7 settings then the final "Bắt đầu cài?" confirm
        for answers in (['', '', '', '', '', '', '', 'n'], [b'\x03'], [b'\x04']):
            code, out = self.talk([ROOT / 'install.sh', self.project, '--tools', 'skip'], answers)
            self.assertEqual(code, 1, out)
            self.assertIn('chưa ghi gì', out)
            self.assertNotIn('Traceback', out)
            self.assertEqual(self.files(), set())

    def test_conflict_is_explained_and_solved_in_place(self):
        path = self.project / 'scripts/sdlc.py'
        path.parent.mkdir(); path.write_text('mine')
        # Test conflict handling: first try with stop (should exit 1, no files written beyond conflict)
        proc = subprocess.run(
            [sys.executable, str(ROOT / 'scripts/sdlc.py'), 'init', str(self.project), '--on-conflict', 'stop'],
            input='\n\n\n\n\n\n\n1\n', text=True, capture_output=True, timeout=30
        )
        self.assertEqual(proc.returncode, 1)
        self.assertEqual(self.files(), {'scripts/sdlc.py'})
        
        # Now try with replace (should succeed and backup)
        proc = subprocess.run(
            [sys.executable, str(ROOT / 'scripts/sdlc.py'), 'init', str(self.project), '--on-conflict', 'replace'],
            input='\n\n\n\n\n\n\n2\n', text=True, capture_output=True, timeout=30
        )
        self.assertEqual(proc.returncode, 0)
        self.assertIn('KẾT QUẢ: ĐÚNG NHƯ ĐÃ CHỌN', proc.stdout)
        self.assertEqual([p.read_text() for p in (self.project / '.ai-sdlc/backup').rglob('sdlc.py')], ['mine'])

    def test_running_again_offers_to_complete(self):
        subprocess.run([sys.executable, str(ROOT / 'scripts/sdlc.py'), 'init', str(self.project), '--providers', 'claude',
                        '--harness', 'none', '--no-ci'], check=True, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE)
        self.assertIn('ĐÚNG NHƯ ĐÃ CHỌN', self.status())
        # Test that running again offers to complete via non-interactive upgrade
        proc = subprocess.run(
            [sys.executable, str(ROOT / 'scripts/sdlc.py'), 'upgrade', str(self.project), '--preset', 'all'],
            input='\n', text=True, capture_output=True, timeout=30
        )
        self.assertEqual(proc.returncode, 0)
        self.assertIn('KẾT QUẢ: ĐỦ', proc.stdout)
        self.assertIn('KẾT QUẢ: ĐỦ', self.status())

    def cargo(self):
        """A home folder with rustup's layout: cargo works but its folder is not on PATH."""
        home = self.project.parent / 'home'
        (home / '.cargo/bin').mkdir(parents=True)
        program = home / '.cargo/bin/cargo'
        program.write_text('#!/bin/sh\nprintf "#!/bin/sh\\nexit 0\\n" > "${0%/*}/aisdlc"; chmod +x "${0%/*}/aisdlc"\n')
        program.chmod(0o755)
        path = os.pathsep.join(p for p in os.environ['PATH'].split(os.pathsep) if not (Path(p) / 'cargo').exists()
                               and not (Path(p) / 'aisdlc').exists())
        return home, mock.patch.dict(os.environ, HOME=str(home), CARGO_HOME=str(home / '.cargo'), SHELL='/bin/zsh', PATH=path)

    def test_aisdlc_is_offered_when_cargo_is_not_on_path(self):
        home, env = self.cargo()
        (home / '.zshenv').write_text('# mine')
        with env:
            # 7 settings | aisdlc: build | connect: both | PATH line: yes | "Bắt đầu cài?"
            code, out = self.talk([ROOT / 'install.sh', self.project], [''] * 7 + ['', '', '', ''])
            self.assertEqual(code, 0, out)
            for name in ('guard', 'vault', 'mcp', 'agents'):
                self.assertRegex(out, r'\n +%s +\S' % name)
            self.assertIn('aisdlc guard tool', (self.project / '.claude/settings.json').read_text())
            self.assertIn('ai-sdlc', (self.project / '.mcp.json').read_text())
            lines = (home / '.zshenv').read_text().splitlines()
            self.assertEqual((lines[0], len(lines)), ('# mine', 2))
            self.assertIn('.cargo/bin', lines[1])

    def test_only_what_was_picked_is_connected(self):
        home, env = self.cargo()
        with env:
            # connect: 2 (MCP) | PATH line: no, so nothing can be connected and the reason is printed
            code, out = self.talk([ROOT / 'install.sh', self.project], [''] * 7 + ['1', '2', 'n', ''])
            self.assertEqual(code, 0, out)
            self.assertFalse((home / '.zshenv').exists())
            self.assertIn('chưa nằm trên PATH', out)
            self.assertFalse((self.project / '.mcp.json').exists())
            self.assertNotIn('guard tool', (self.project / '.claude/settings.json').read_text())

    def test_missing_rust_is_said_aloud(self):
        with mock.patch.dict(os.environ, PATH='/usr/bin:/bin:/usr/sbin:/sbin'):
            code, out = self.talk([ROOT / 'install.sh', self.project], [''] * 8)
        self.assertEqual(code, 0, out)
        self.assertIn('rustup.rs', out)

    def test_languages_are_detected_and_shown(self):
        for number in range(3):
            (self.project / ('View%d.swift' % number)).write_text('import SwiftUI\n')
        code, out = self.talk([ROOT / 'install.sh', self.project, '--tools', 'skip'], [''] * 8)
        self.assertEqual(code, 0, out)
        self.assertIn('nhận ra từ 3 file mã nguồn', out)
        self.assertEqual(self.config()['profiles'], ['swift'])

    def test_folder_without_git(self):
        plain = self.project / 'plain'; plain.mkdir()
        target = Path(tempfile.mkdtemp(dir=str(self.project.parent)))
        code, out = self.talk([ROOT / 'install.sh', target, '--tools', 'skip'], ['n'])
        self.assertEqual((code, list(target.iterdir())), (1, []))
        # git-init + stacks + tools + harness + learning + tokens x2 + ci + confirm
        code, out = self.talk([ROOT / 'install.sh', target, '--tools', 'skip'], [''] * 9)
        self.assertEqual(code, 0, out)


class ListTests(unittest.TestCase):
    """The questions describe what is really there."""

    def test_lists_match_the_sources(self):
        spec = importlib.util.spec_from_file_location('wizard_lists', ROOT / 'scripts/sdlc_wizard.py')
        wizard = importlib.util.module_from_spec(spec); spec.loader.exec_module(wizard)
        teams = {re.sub(r'^\d+-', '', p.stem) for p in (ROOT / 'vendor/harness/copilot/docs').glob('*.md')}
        self.assertEqual(set(wizard.TEAMS), teams)
        catalog = json.loads((ROOT / '.ai-sdlc/catalog.json').read_text(encoding='utf-8'))
        self.assertEqual(set(wizard.STACKS), {p['id'] for p in catalog['profiles']})
        self.assertEqual(set(wizard.HARNESS), set(wizard.TOOLS))
        usage = next(l for l in (ROOT / 'rust/src/main.rs').read_text(encoding='utf-8').splitlines() if 'Usage: aisdlc' in l)
        real = {part.split()[0] for part in usage.split('\\n')[4:] if part.startswith('  ')}
        more = (ROOT / 'rust/src/toolcmd.rs').read_text(encoding='utf-8').split('pub const USAGE: &str = "')[1].split('";')[0]
        real |= {part.split()[0] for part in more.split('\\n') if part.startswith('  ')}
        listed = {name for _, tools in wizard.AISDLC for name, _ in tools}
        self.assertEqual(listed, real - {'version', 'token', 'identity'})  # these three only serve the others


class CompletenessTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.project = Path(tmp.name).resolve()
        subprocess.run(['git', 'init', '-q', str(self.project)], check=True)
        self.cli(ROOT, 'init', self.project, '--preset', 'all')

    def cli(self, root, *args, code=0):
        done = subprocess.run([sys.executable, str(Path(root) / 'scripts/sdlc.py')] + [str(a) for a in args],
                              stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        self.assertEqual(done.returncode, code, done.stdout.decode('utf-8'))
        return done.stdout.decode('utf-8')

    def test_status_notices_every_kind_of_loss(self):
        self.assertIn('KẾT QUẢ: ĐỦ', self.cli(self.project, 'status'))
        settings, agents = self.project / '.claude/settings.json', self.project / 'AGENTS.md'
        saved = settings.read_bytes(), agents.read_bytes()
        data = json.loads(saved[0]); del data['hooks']['Stop']
        settings.write_text(json.dumps(data))
        self.assertIn('thiếu hook Stop', self.cli(self.project, 'status', code=1))
        data = json.loads(saved[0]); data['permissions']['deny'] = []
        settings.write_text(json.dumps(data))
        self.assertIn('Thiếu luật chặn đọc file', self.cli(self.project, 'status', code=1))
        settings.unlink()
        self.cli(self.project, 'status', code=1)
        settings.write_bytes(saved[0])
        agents.write_text(agents.read_text(encoding='utf-8').split('<!-- ai-sdlc-options:begin')[0], encoding='utf-8')
        self.assertIn('Thiếu hướng dẫn tiết kiệm token', self.cli(self.project, 'status', code=1))
        agents.write_bytes(saved[1])
        for name in ('.github/agents/security-analyst.md', '.agents/skills/harness/SKILL.md', 'generated/pr/go.md',
                     '.claude/skills/harness-evolve/SKILL.md', '.github/workflows/ai-sdlc.yml', 'CLAUDE.md'):
            path = self.project / name
            data = path.read_bytes(); path.unlink()
            self.assertIn('CHƯA ỔN', self.cli(self.project, 'status', code=1), name)
            path.write_bytes(data)
        self.cli(self.project, 'status')

    def test_upgrade_preset_all_repairs_everything(self):
        for name in ('.claude/settings.json', '.github/agents/security-analyst.md', 'CLAUDE.md', '.codex/config.toml'):
            (self.project / name).unlink()
        self.assertIn('KẾT QUẢ: ĐỦ', self.cli(ROOT, 'upgrade', self.project, '--preset', 'all', '--yes'))

    def test_codex_only_install_leaves_claude_alone(self):
        self.cli(self.project, 'uninstall', '--purge', '--confirm', self.project.name)
        self.cli(ROOT, 'init', self.project, '--preset', 'all', '--providers', 'codex')
        self.assertFalse((self.project / '.claude').exists())
        self.cli(self.project, 'status')


if __name__ == '__main__':
    unittest.main()
