"""Grok Build provider, review subagents, linked contexts, guard and MCP wiring (docs/roadmap.md, M5)."""
import hermetic  # noqa: F401  (first: hides the machine's own cargo and aisdlc)
import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / 'scripts'))
import sdlc_wire as wire  # noqa: E402

GIT = ['-c', 'user.name=t', '-c', 'user.email=t@example.test', '-c', 'commit.gpgsign=false']


def git(repo, *args):
    return subprocess.run(['git', '-C', str(repo)] + GIT + list(args), check=True, capture_output=True).stdout.decode()


class Base(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.tmp = Path(tmp.name).resolve()

    def cli(self, *args):
        done = subprocess.run([sys.executable, str(ROOT / 'scripts/sdlc.py')] + [str(a) for a in args],
                              stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                              env=dict(os.environ, PYTHONIOENCODING='utf-8'))
        return done.returncode, done.stdout.decode('utf-8')

    def repo(self, name='svc'):
        path = self.tmp / name
        path.mkdir()
        git(path, 'init', '-q')
        (path / 'pom.xml').write_text('<project/>', encoding='utf-8')
        git(path, 'add', '-A')
        git(path, 'commit', '-q', '-m', 'init')
        return path


class ProviderTest(Base):
    def test_grok_installs_rule_agents_and_skills(self):
        project = self.repo()
        code, out = self.cli('init', project, '--providers', 'grok', '--harness', 'none', '--yes', '--no-ci')
        self.assertEqual(code, 0, out)
        for name in ('.cursor/rules/ai-sdlc.mdc', '.cursor/agents/sdlc-security-reviewer.md',
                     '.agents/skills/code-review-ai/SKILL.md', '.ai-sdlc/agents/risk-qa.md'):
            self.assertTrue((project / name).is_file(), name)
        self.assertFalse((project / '.claude/agents').exists())
        agent = (project / '.cursor/agents/sdlc-security-reviewer.md').read_text(encoding='utf-8')
        self.assertIn('readonly: true', agent)
        self.assertIn('name: sdlc-security-reviewer', agent)
        rule = (project / '.cursor/rules/ai-sdlc.mdc').read_text(encoding='utf-8')
        self.assertIn('alwaysApply: true', rule)
        self.assertEqual(0, self.cli('status', project)[0])

    def test_cursor_is_an_alias_of_grok(self):
        project = self.repo()
        code, out = self.cli('init', project, '--providers', 'cursor', '--harness', 'none', '--yes', '--no-ci')
        self.assertEqual(code, 0, out)
        self.assertEqual(['grok'], json.loads((project / '.ai-sdlc/install.json').read_text(encoding='utf-8'))['providers'])

    def test_every_tool_gets_the_six_review_agents(self):
        project = self.repo()
        code, out = self.cli('init', project, '--providers', 'all', '--harness', 'none', '--yes', '--no-ci')
        self.assertEqual(code, 0, out)
        roles = ['architect', 'code-reviewer', 'integration-reviewer', 'performance-reviewer', 'risk-qa', 'security-reviewer']
        for role in roles:
            for name in ('.claude/agents/sdlc-%s.md', '.cursor/agents/sdlc-%s.md', '.codex/agents/sdlc-%s.toml',
                         '.github/agents/sdlc-%s.agent.md'):
                self.assertTrue((project / (name % role)).is_file(), name % role)
        text = (project / '.claude/agents/sdlc-architect.md').read_text(encoding='utf-8')
        self.assertIn('tools: Read, Glob, Grep', text)
        self.assertNotIn('Write', text.split('---')[1])  # read-only
        toml = (project / '.codex/agents/sdlc-risk-qa.toml').read_text(encoding='utf-8')
        self.assertIn('sandbox_mode = "read-only"', toml)
        self.assertEqual(0, self.cli('status', project)[0])
        self.assertEqual(0, self.cli('upgrade', project, '--yes')[0])

    def test_unknown_provider_is_refused(self):
        project = self.repo()
        code, out = self.cli('init', project, '--providers', 'vim', '--yes', '--no-ci')
        self.assertEqual(2, code)
        self.assertIn('Không hỗ trợ', out)


class LinkedTest(Base):
    def test_linked_writes_nothing_into_the_repo(self):
        repo, context = self.repo(), self.tmp / 'ctx'
        context.mkdir()
        code, out = self.cli('init', context, '--linked', repo, '--providers', 'claude', '--harness', 'none', '--yes')
        self.assertEqual(code, 0, out)
        self.assertEqual('', git(repo, 'status', '--porcelain'))
        self.assertFalse((repo / '.ai-sdlc').exists())
        config = json.loads((context / '.ai-sdlc/project.json').read_text(encoding='utf-8'))
        self.assertEqual('../svc', config['linked']['repo'])
        self.assertTrue((context / 'scripts/sdlc.py').is_file())
        self.assertFalse((context / '.github/workflows/ai-sdlc.yml').exists())  # no CI for a context folder
        self.assertFalse((context / '.git').exists())
        self.assertEqual(0, self.cli('status', context)[0])
        self.assertEqual(0, self.cli('upgrade', context, '--yes')[0])
        self.assertEqual('', git(repo, 'status', '--porcelain'))

    def test_commands_are_detected_from_the_repo(self):
        repo, context = self.repo(), self.tmp / 'ctx'
        context.mkdir()
        self.assertEqual(0, self.cli('init', context, '--linked', repo, '--providers', 'claude', '--harness', 'none', '--yes')[0])
        commands = json.loads((context / '.ai-sdlc/project.json').read_text(encoding='utf-8'))['commands']
        self.assertTrue(any(v for v in commands.values()))  # pom.xml gives a Maven command

    def test_context_inside_the_repo_is_refused(self):
        repo = self.repo()
        inside = repo / 'ctx'
        inside.mkdir()
        code, out = self.cli('init', inside, '--linked', repo, '--yes')
        self.assertEqual(2, code)
        self.assertIn('ngoài repo', out)

    def test_linked_target_must_be_a_git_root(self):
        context, plain = self.tmp / 'ctx', self.tmp / 'plain'
        context.mkdir()
        plain.mkdir()
        code, out = self.cli('init', context, '--linked', plain, '--yes')
        self.assertEqual(2, code)
        self.assertIn('git repository', out)


class WireTest(unittest.TestCase):
    def test_claude_guard_hooks_added_and_removed_without_touching_others(self):
        other = {'hooks': {'PreToolUse': [{'matcher': 'Bash', 'hooks': [{'type': 'command', 'command': 'my-hook'}]}]},
                 'permissions': {'allow': ['Bash(ls)']}}
        on = wire.claude_hooks(other, 'aisdlc', True)
        self.assertEqual(2, len(on['hooks']['PreToolUse']))
        self.assertIn('UserPromptSubmit', on['hooks'])
        self.assertEqual(on, wire.claude_hooks(on, 'aisdlc', True))  # idempotent
        self.assertEqual(other, wire.claude_hooks(on, 'aisdlc', False))  # exact restore
        self.assertEqual({}, wire.claude_hooks(wire.claude_hooks({}, 'C:/Program Files/x/aisdlc.exe', True), 'C:/Program Files/x/aisdlc.exe', False))

    def test_grok_hooks_fail_closed(self):
        on = wire.grok_hooks({}, 'aisdlc', True)
        shell = on['hooks']['beforeShellExecution'][0]
        self.assertTrue(shell['failClosed'])
        self.assertEqual(1, on['version'])
        self.assertEqual({}, wire.grok_hooks(on, 'aisdlc', False))
        mine = {'version': 1, 'hooks': {'stop': [{'command': 'echo done'}]}}
        self.assertEqual(mine, wire.grok_hooks(wire.grok_hooks(mine, 'aisdlc', True), 'aisdlc', False))

    def test_mcp_entry_not_ours_is_never_replaced_or_removed(self):
        foreign = {'mcpServers': {'ai-sdlc': {'command': 'node', 'args': ['x.js']}}}
        with self.assertRaises(ValueError):
            wire.mcp_json(foreign, 'mcpServers', {'command': 'aisdlc', 'args': ['mcp']}, True)
        self.assertEqual(foreign, wire.mcp_json(foreign, 'mcpServers', {}, False))

    def test_mcp_registration_round_trip(self):
        entry = {'command': 'aisdlc', 'args': ['mcp'], 'type': 'stdio'}
        on = wire.mcp_json({'mcpServers': {'other': {'command': 'x'}}}, 'mcpServers', entry, True)
        self.assertEqual({'command': 'x'}, on['mcpServers']['other'])
        self.assertEqual({'mcpServers': {'other': {'command': 'x'}}}, wire.mcp_json(on, 'mcpServers', entry, False))
        self.assertEqual({}, wire.mcp_json(wire.mcp_json({}, 'servers', entry, True), 'servers', entry, False))

    def test_codex_block_round_trip(self):
        base = 'model = "x"\n'
        on = wire.codex_block(base, 'aisdlc', True)
        self.assertIn('[mcp_servers.ai-sdlc]', on)
        self.assertEqual(on, wire.codex_block(on, 'aisdlc', True))
        self.assertEqual(base, wire.codex_block(on, 'aisdlc', False))
        with self.assertRaises(ValueError):
            wire.codex_block('[mcp_servers.ai-sdlc]\ncommand = "x"\n', 'aisdlc', True)


class WireCliTest(Base):
    def test_guard_and_mcp_enable_disable_on_an_installed_project(self):
        project = self.repo()
        self.assertEqual(0, self.cli('init', project, '--providers', 'claude,grok', '--harness', 'none', '--yes', '--no-ci')[0])
        fake = self.tmp / 'bin dir' / 'aisdlc.exe'  # a path with a space, like C:\\Program Files
        fake.parent.mkdir()
        fake.write_bytes(b'x')
        for what in ('guard', 'mcp'):
            code, out = self.cli('--root', project, what, 'enable', '--binary', fake)
            self.assertEqual(0, code, out)
        self.assertTrue((project / '.mcp.json').is_file())
        self.assertTrue((project / '.cursor/hooks.json').is_file())
        code, out = self.cli('--root', project, 'guard', 'status')
        self.assertIn('claude: đã nối', out)
        for what in ('guard', 'mcp'):
            self.assertEqual(0, self.cli('--root', project, what, 'disable', '--binary', fake)[0])
        self.assertFalse((project / '.mcp.json').exists())
        self.assertFalse((project / '.cursor/hooks.json').exists())


if __name__ == '__main__':
    unittest.main()
