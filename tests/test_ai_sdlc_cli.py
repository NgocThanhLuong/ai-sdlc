"""Tests for the portable ai-sdlc CLI (src/ai_sdlc). Each test works in a throw-away git repository.

Approvals in these tests are written through the Python API, standing in for the named human approvers;
the CLI itself refuses approvals inside AI tool sessions (tested separately)."""
import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / 'src'))

from ai_sdlc import (checks, cli, config, coverage, cowork, engine, evidence, feedback, guard, hooks, install,  # noqa: E402
                     kiro, memory, render, repomap, scan, sdd, secrets, skills, telemetry)
from ai_sdlc.config import Instance  # noqa: E402
from ai_sdlc.util import AiSdlcError, read_json, write_json  # noqa: E402

ANSWERS = {
    'approvers.specify': 'po-alice', 'approvers.clarify': 'po-alice', 'approvers.checklist': 'qa-bob',
    'approvers.plan': 'lead-carol', 'approvers.plan_uiux': '', 'approvers.test': 'qa-bob',
    'approvers.release': 'lead-carol', 'tools': 'claude,cursor,codex,copilot,kiro', 'baseline_tests': False,
    'commit': False, 'resume': True,
    'commands.unit': '"%s" -m pytest -q -p no:cacheprovider --junitxml=build/test-results/junit.xml' % sys.executable,
}
QUIET = lambda *a, **k: None
FAKE_AWS = 'AKIA' + 'IOSFODNN7EXAMPLQ'  # built at runtime so scanners do not flag this file


def git(root, *args):
    return subprocess.run(['git'] + list(args), cwd=str(root), capture_output=True, text=True, encoding='utf-8')


def make_repo(path):
    path.mkdir(parents=True)
    git(path, 'init', '-q', '-b', 'main')
    git(path, 'config', 'user.email', 'dev@example.com')
    git(path, 'config', 'user.name', 'Dev')
    git(path, 'config', 'core.autocrlf', 'false')
    (path / 'src' / 'points').mkdir(parents=True)
    (path / 'tests').mkdir()
    (path / 'pyproject.toml').write_text('[project]\nname = "points"\nversion = "0.1.0"\n\n'
                                         '[tool.pytest.ini_options]\npythonpath = ["src"]\n', encoding='utf-8')
    (path / 'src' / 'points' / '__init__.py').write_text('def balance(points):\n    return sum(points)\n', encoding='utf-8')
    (path / 'tests' / 'test_balance.py').write_text('from points import balance\n\n\ndef test_balance():\n'
                                                     '    assert balance([1, 2]) == 3\n', encoding='utf-8')
    (path / '.gitignore').write_text('build/\n__pycache__/\n', encoding='utf-8')
    git(path, 'add', '-A')
    git(path, 'commit', '-qm', 'initial')


SPEC = """# REQ-001: Đổi điểm

## Mục đích

Khách đổi điểm lấy voucher.

## Quy tắc nghiệp vụ

- BR-01: Đủ điểm thì trừ điểm.
- BR-02: Thiếu điểm thì từ chối.

## Tiêu chí chấp nhận

- AC-01 (BR-01): 150 điểm đổi 100 còn 50.
- AC-02 (BR-02): 50 điểm đổi 100 bị từ chối, thiếu 50.

## Ngoài phạm vi

- Hoàn điểm.

## Impact

api, db

## Câu hỏi mở

- Không có
"""
TESTS = """from points import redeem


def test_ac_01_enough():
    assert redeem(150, 100) == (True, 50)


def test_ac_02_not_enough():
    assert redeem(50, 100) == (False, 50)
"""
IMPL = """def balance(points):
    return sum(points)


def redeem(points, cost):
    if points >= cost:
        return True, points - cost
    return False, cost - points
"""


class Base(unittest.TestCase):
    template = None

    @classmethod
    def setUpClass(cls):
        cls.tmp_root = Path(tempfile.mkdtemp(prefix='ai-sdlc-test-'))
        repo = cls.tmp_root / 'template'
        make_repo(repo)
        code, report = install.init_project(repo, interactive=False, answers=dict(ANSWERS), out=QUIET)
        assert code == 0, report
        git(repo, 'add', '-A')
        git(repo, 'commit', '-qm', 'install ai-sdlc')
        git(repo, 'checkout', '-q', 'main')
        git(repo, 'merge', '-q', '--ff-only', 'ai-sdlc/init')
        cls.template = repo

    @classmethod
    def tearDownClass(cls):
        shutil.rmtree(cls.tmp_root, ignore_errors=True)

    def setUp(self):
        self.dir = Path(tempfile.mkdtemp(prefix='case-', dir=self.tmp_root))
        self.root = self.dir / 'repo'
        shutil.copytree(self.template, self.root)
        git(self.root, 'checkout', '-q', '-b', 'feat/REQ-001')
        self.inst = Instance(self.root)

    def cfg(self):
        return config.fill_defaults(self.inst.load())

    def configure(self):
        cfg = self.cfg()
        cfg['status'] = 'configured'
        config.save_project(self.inst, cfg)
        render.apply(self.inst, render.render(cfg, self.inst))
        return cfg

    def spec_folder(self):
        return self.inst.path('specs', 'REQ-001')

    def through_plan(self):
        sdd.specify(self.inst, 'Đổi điểm')
        d = self.spec_folder()
        (d / 'spec.md').write_text(SPEC, encoding='utf-8')
        cfg = self.cfg()
        sdd.approve(self.inst, cfg, 'REQ-001', 'specify', 'po-alice')
        (d / 'clarify.md').write_text('# Clarify\n\nKhông có câu hỏi.\n', encoding='utf-8')
        sdd.approve(self.inst, cfg, 'REQ-001', 'clarify', 'po-alice')
        (d / 'checklist.md').write_text('# Checklist\n\n| AC | Happy |\n|---|---|\n| AC-01 | x |\n', encoding='utf-8')
        sdd.approve(self.inst, cfg, 'REQ-001', 'checklist', 'qa-bob')
        (d / 'plan.md').write_text('# Plan\n\n## Thiết kế\n\nHàm redeem.\n\n## Chiến lược test\n\nUnit.\n', encoding='utf-8')
        sdd.approve(self.inst, cfg, 'REQ-001', 'plan', 'lead-carol')
        (d / 'tasks.md').write_text('# Tasks\n\n### T-1: Đổi điểm\n\nScope: src/points/\nAC: AC-01, AC-02\n',
                                    encoding='utf-8')
        return cfg

    def through_test(self):
        cfg = self.through_plan()
        (self.root / 'tests' / 'test_redeem.py').write_text(TESTS, encoding='utf-8')
        (self.spec_folder() / 'tests.md').write_text('# Tests\n\n- AC-01, AC-02: tests/test_redeem.py\n', encoding='utf-8')
        sdd.approve(self.inst, cfg, 'REQ-001', 'test', 'qa-bob')
        return cfg

    def run_unit(self, cfg):
        with mock.patch('sys.stdout', new=io.StringIO()):
            return evidence.run_command(self.inst, cfg, 'unit', req='REQ-001', out=QUIET)


class InstallTests(Base):
    def test_init_generates_all_adapters_and_reports_success(self):
        report = read_json(self.inst.manifest_file)
        files = report['files']
        for path in ('AGENTS.md', '.claude/settings.json', '.claude/agents/reviewer-ai.md', '.agents/skills/sdd-workflow-ai/SKILL.md',
                     '.cursor/rules/ai-sdlc.mdc', '.cursor/agents/reviewer-ai.md', '.cursor/hooks.json',
                     '.agents/skills/sdd-steps-ai/SKILL.md', '.claude/skills/sdd-steps-ai/SKILL.md',
                     '.github/hooks/ai-sdlc.json', '.codex/hooks.json', '.kiro/hooks/ai-sdlc.json',
                     '.kiro/steering/ai-sdlc.md',
                     '.github/workflows/ai-sdlc.yml', '.github/CODEOWNERS', '.gitignore', '.gitattributes'):
            self.assertIn(path, files)
        for gone in ('.github/prompts/sdd-specify.prompt.md', '.cursor/commands/sdd-specify.md', '.vscode/mcp.json'):
            self.assertNotIn(gone, files)
        text = (self.root / '.ai-sdlc' / 'reports' / 'install.md').read_text(encoding='utf-8')
        self.assertIn('- Failed: 0', text)
        self.assertEqual(self.cfg()['status'], 'unconfigured')
        self.assertFalse(any(self.cfg()['permissions'].values()))

    def test_dry_run_writes_nothing(self):
        repo = self.dir / 'fresh'
        make_repo(repo)
        code, _ = install.init_project(repo, interactive=False, answers=dict(ANSWERS), dry_run=True, out=QUIET)
        self.assertEqual(code, 0)
        self.assertFalse((repo / '.ai-sdlc').exists())
        self.assertFalse((repo / 'AGENTS.md').exists())

    def test_dirty_tree_stops_init(self):
        (self.root / 'scratch.txt').write_text('x', encoding='utf-8')
        code, _ = install.init_project(self.root, interactive=False, answers=dict(ANSWERS), out=QUIET)
        self.assertEqual(code, 2)

    def test_repair_keeps_human_values_and_sync_is_idempotent(self):
        cfg = self.cfg()
        cfg['approvers']['plan'] = ['someone-else']
        config.save_project(self.inst, cfg)
        git(self.root, 'commit', '-qam', 'edit approvers')
        code, _ = install.init_project(self.root, interactive=False, answers={'commit': False}, create_branch=False,
                                       out=QUIET)
        self.assertEqual(code, 0)
        self.assertEqual(self.cfg()['approvers']['plan'], ['someone-else'])
        lines = []
        install.sync(self.root, out=lines.append)
        self.assertEqual(lines[-1], 'sync: 0 files changed')

    def test_hand_edit_of_generated_file_is_detected_port09(self):
        path = self.root / '.claude' / 'agents' / 'reviewer-ai.md'
        path.write_text(path.read_text(encoding='utf-8') + '\nextra\n', encoding='utf-8')
        cfg = self.configure()
        path.write_text(path.read_text(encoding='utf-8') + '\nextra\n', encoding='utf-8')
        rep = checks.check(self.inst, cfg)
        self.assertTrue(any('edited by hand' in m for _, _, m in rep.errors))

    def test_missing_project_json_creates_draft_port10(self):
        repo = self.dir / 'bare'
        make_repo(repo)
        notes = []
        cfg = config.load_project(Instance(repo), notify=notes.append)
        self.assertEqual(cfg['status'], 'unconfigured')
        self.assertTrue((repo / '.ai-sdlc' / 'project.json').is_file())
        self.assertTrue(notes)

    def test_claude_settings_merge_keeps_user_keys(self):
        path = self.root / '.claude' / 'settings.json'
        data = json.loads(path.read_text(encoding='utf-8'))
        data['model'] = 'user-choice'
        data['hooks']['PreToolUse'].append({'matcher': 'Bash', 'hooks': [{'type': 'command', 'command': 'my-hook'}]})
        path.write_text(json.dumps(data), encoding='utf-8')
        render.apply(self.inst, render.render(self.cfg(), self.inst))
        merged = json.loads(path.read_text(encoding='utf-8'))
        self.assertEqual(merged['model'], 'user-choice')
        commands = [h['command'] for g in merged['hooks']['PreToolUse'] for h in g['hooks']]
        self.assertIn('my-hook', commands)
        self.assertEqual(sum('ai-sdlc hook pre-edit' in c for c in commands), 1)

    def test_uninstall_removes_generated_and_keeps_history(self):
        sdd.specify(self.inst, 'keep me')
        code = install.uninstall(self.root, out=QUIET)
        self.assertEqual(code, 0)
        self.assertFalse((self.root / '.claude' / 'agents' / 'reviewer-ai.md').exists())
        self.assertTrue(self.spec_folder().joinpath('spec.md').is_file())
        self.assertNotIn('ai-sdlc:begin', (self.root / '.gitignore').read_text(encoding='utf-8'))
        self.assertIn('build/', (self.root / '.gitignore').read_text(encoding='utf-8'))

    def test_engine_bundle_and_definitions(self):
        self.assertEqual(engine.check_bundle(), [])
        self.assertEqual(skills.check_definitions(), [])


class SddTests(Base):
    def test_happy_path_reaches_ready_for_human_review(self):
        cfg = self.through_test()
        (self.root / 'src' / 'points' / '__init__.py').write_text(IMPL, encoding='utf-8')
        record = self.run_unit(cfg)
        self.assertEqual(record['status'], 'Pass')
        result = sdd.converge(self.inst, cfg, 'REQ-001')
        self.assertEqual(result['verdict'], 'ReadyForHumanReview', result)
        self.assertTrue(all(r['result'] == 'Pass' for r in result['rows']))
        self.assertIn('1 case(s) passed', result['rows'][0]['detail'])

    def test_evidence_survives_handoff_but_not_code_change(self):
        cfg = self.through_test()
        (self.root / 'src' / 'points' / '__init__.py').write_text(IMPL, encoding='utf-8')
        self.run_unit(cfg)
        cowork.handoff(self.inst, cfg, 'REQ-001')
        self.assertEqual(sdd.converge(self.inst, cfg, 'REQ-001')['verdict'], 'ReadyForHumanReview')
        (self.root / 'src' / 'points' / '__init__.py').write_text(IMPL + '\n# changed\n', encoding='utf-8')
        result = sdd.converge(self.inst, cfg, 'REQ-001')
        self.assertNotEqual(result['verdict'], 'ReadyForHumanReview')
        self.assertTrue(any('different source state' in p for p in result['problems']))

    def test_unapproved_or_unscoped_source_change_fails_port01(self):
        cfg = self.configure()
        (self.root / 'src' / 'points' / 'new.py').write_text('x = 1\n', encoding='utf-8')
        rep = checks.check(self.inst, cfg)
        self.assertTrue(any('M1' in m for _, _, m in rep.errors))
        sdd.specify(self.inst, 'x')
        (self.spec_folder() / 'tasks.md').write_text('### T-1: x\n\nScope: src/points/\nAC: AC-01\n', encoding='utf-8')
        rep = checks.check(self.inst, cfg)
        self.assertTrue(any('PORT-01' in m for _, _, m in rep.errors))

    def test_locked_test_edit_warns_locally_fails_ci_and_blocks_port02(self):
        cfg = self.through_test()
        cfg = self.configure()
        (self.root / 'tests' / 'test_redeem.py').write_text(TESTS.replace('50)', '51)'), encoding='utf-8')
        local = checks.check(self.inst, cfg, quick=True)
        self.assertTrue(any('locked test modified' in m and lvl == checks.WARN for lvl, _, m in local.items))
        ci_rep = checks.check(self.inst, cfg, ci=True, base='main', quick=True)
        self.assertTrue(any('locked test modified' in m for _, _, m in ci_rep.errors))
        self.assertEqual(sdd.converge(self.inst, cfg, 'REQ-001')['verdict'], 'Blocked')

    def test_spec_revision_invalidates_later_approvals_port03(self):
        cfg = self.through_plan()
        d = self.spec_folder()
        (d / 'spec.md').write_text(SPEC.replace('còn 50', 'còn đúng 50'), encoding='utf-8')
        state = sdd.req_state(self.inst, cfg, 'REQ-001')
        self.assertFalse(state['satisfied']['checklist'])
        self.assertFalse(state['satisfied']['plan'])
        self.assertEqual(state['next_gate'], 'specify')

    def test_ac_without_test_blocks_test_gate_port04(self):
        cfg = self.through_plan()
        (self.root / 'tests' / 'test_redeem.py').write_text(TESTS, encoding='utf-8')
        (self.spec_folder() / 'tests.md').write_text('- AC-01: tests/test_redeem.py\n', encoding='utf-8')
        with self.assertRaisesRegex(AiSdlcError, 'PORT-04'):
            sdd.approve(self.inst, cfg, 'REQ-001', 'test', 'qa-bob')

    def test_invented_evidence_is_rejected_port05(self):
        cfg = self.configure()
        write_json(self.inst.path('evidence', 'RUN-20990101T000000-abcdef.json'),
                   {'id': 'RUN-20990101T000000-abcdef', 'command': 'pytest', 'started_at': 'x', 'exit_code': 1,
                    'status': 'Pass', 'commit': 'x', 'source_state': 'x', 'output_sha256': 'x'})
        rep = checks.check(self.inst, cfg, quick=True)
        self.assertTrue(any('PORT-05' in m for _, _, m in rep.errors))

    def test_file_outside_task_scope_fails_port06(self):
        self.through_plan()
        (self.root / 'README.md').write_text('changed\n', encoding='utf-8')
        result = sdd.diff_scope(self.inst, 'REQ-001', base='main')
        self.assertFalse(result['ok'])
        self.assertIn('README.md', result['outside'])

    def test_converge_over_max_retry_is_blocked_port07(self):
        cfg = self.through_test()
        verdicts = [sdd.converge(self.inst, cfg, 'REQ-001')['verdict'] for _ in range(cfg['policy']['max_retry'] + 1)]
        self.assertEqual(verdicts[-1], 'Blocked')
        self.assertEqual(verdicts[0], 'Failed')

    def test_approval_rules(self):
        cfg = self.through_plan()
        with self.assertRaisesRegex(AiSdlcError, 'not a configured approver'):
            sdd.approve(self.inst, cfg, 'REQ-001', 'test', 'lead-carol')
        path = sdd.approval_path(self.inst, 'REQ-001', 'plan')
        data = read_json(path)
        data['approver'] = 'qa-bob'
        write_json(path, data)
        self.assertEqual(sdd.gate_status(self.inst, cfg, 'REQ-001', 'plan')[0], 'tampered')

    def test_open_questions_block_clarify(self):
        sdd.specify(self.inst, 'q')
        (self.spec_folder() / 'spec.md').write_text(SPEC.replace('- Không có', '- Hạn voucher?'), encoding='utf-8')
        cfg = self.cfg()
        sdd.approve(self.inst, cfg, 'REQ-001', 'specify', 'po-alice')
        (self.spec_folder() / 'clarify.md').write_text('# c\n', encoding='utf-8')
        with self.assertRaisesRegex(AiSdlcError, 'open questions'):
            sdd.approve(self.inst, cfg, 'REQ-001', 'clarify', 'po-alice')

    def test_authority_requires_review_by_approver_port08(self):
        cfg = self.configure()
        git(self.root, 'add', '-A')
        git(self.root, 'commit', '-qm', 'configured')
        git(self.root, 'branch', '-f', 'main')
        self.through_plan()
        git(self.root, 'add', '-A')
        git(self.root, 'commit', '-qm', 'approvals')
        with mock.patch.object(checks.github, 'context', return_value=None):
            findings = checks.authority_findings(self.inst, cfg, 'main')
        self.assertTrue(any('PORT-08' in m for _, m in findings))
        ctx = {'repo': 'o/r', 'pr': 1, 'head_sha': 'h'}
        with mock.patch.object(checks.github, 'context', return_value=ctx), \
                mock.patch.object(checks.github, 'approving_reviewers', return_value={'po-alice', 'qa-bob', 'lead-carol'}):
            self.assertEqual(checks.authority_findings(self.inst, cfg, 'main'), [])
        with mock.patch.object(checks.github, 'context', return_value=ctx), \
                mock.patch.object(checks.github, 'approving_reviewers', return_value={'po-alice'}):
            findings = checks.authority_findings(self.inst, cfg, 'main')
        self.assertTrue(any('qa-bob' in m for _, m in findings))

    def test_bootstrap_configured_needs_admin_approver(self):
        cfg = self.cfg()
        cfg['status'] = 'configured'
        config.save_project(self.inst, cfg)
        git(self.root, 'commit', '-qam', 'configure')
        ctx = {'repo': 'o/r', 'pr': 1, 'head_sha': 'h'}
        with mock.patch.object(checks.github, 'context', return_value=ctx), \
                mock.patch.object(checks.github, 'approving_reviewers', return_value={'po-alice'}), \
                mock.patch.object(checks.github, 'permission', return_value='write'):
            self.assertTrue(checks.authority_findings(self.inst, cfg, 'main'))
        with mock.patch.object(checks.github, 'context', return_value=ctx), \
                mock.patch.object(checks.github, 'approving_reviewers', return_value={'po-alice'}), \
                mock.patch.object(checks.github, 'permission', return_value='admin'):
            self.assertEqual(checks.authority_findings(self.inst, cfg, 'main'), [])

    def test_ui_impact_adds_uiux_gate(self):
        sdd.specify(self.inst, 'ui')
        (self.spec_folder() / 'spec.md').write_text(SPEC.replace('api, db', 'api, ui'), encoding='utf-8')
        self.assertIn('plan_uiux', sdd.required_gates(self.inst, 'REQ-001'))

    def test_next_step_waits_for_gate(self):
        sdd.specify(self.inst, 'x')
        step, _, prompt = sdd.next_step(self.inst, self.cfg(), 'REQ-001')
        self.assertEqual(step, 'awaiting-approval')
        self.assertIn('approve REQ-001 specify', prompt)


class GuardAndHookTests(Base):
    def test_human_only_actions_refuse_agents_and_non_tty(self):
        with self.assertRaisesRegex(AiSdlcError, 'human-only'):
            guard.require_human('approve', environ={'CLAUDECODE': '1'})
        with self.assertRaisesRegex(AiSdlcError, 'interactive terminal'):
            guard.require_human('approve', environ={}, stdin=io.StringIO())

    def test_pre_edit_decisions(self):
        cfg = self.through_test()
        self.assertEqual(hooks.decide_edit(self.inst, cfg, '.ai-sdlc/approvals/REQ-001/plan.json')[0], 'deny')
        self.assertEqual(hooks.decide_edit(self.inst, cfg, '.claude/agents/reviewer-ai.md')[0], 'deny')
        self.assertEqual(hooks.decide_edit(self.inst, cfg, '.env.local')[0], 'deny')
        self.assertEqual(hooks.decide_edit(self.inst, cfg, 'tests/test_redeem.py')[0], 'ask')
        self.assertEqual(hooks.decide_edit(self.inst, cfg, 'src/points/__init__.py')[0], 'allow')
        cfg = self.configure()
        self.assertEqual(hooks.decide_edit(self.inst, cfg, 'src/other/x.py')[0], 'deny')

    def test_pre_edit_hook_exit_codes(self):
        cfg = self.through_test()
        err, emitted = [], []
        payload = {'cwd': str(self.root), 'tool_input': {'file_path': str(self.root / '.ai-sdlc/locks/REQ-001.json')}}
        self.assertEqual(hooks.pre_edit(payload, emit=emitted.append, err=err.append), 2)
        payload = {'cwd': str(self.root), 'tool_input': {'file_path': str(self.root / 'tests/test_redeem.py')}}
        self.assertEqual(hooks.pre_edit(payload, emit=emitted.append, err=err.append), 0)
        self.assertIn('"permissionDecision": "ask"', emitted[-1])

    def test_prompt_hook_blocks_credentials(self):
        err = []
        self.assertEqual(hooks.prompt({'prompt': 'deploy with key ' + FAKE_AWS + ' please'}, err=err.append), 2)
        self.assertIn('rotate', err[0])
        self.assertEqual(hooks.prompt({'prompt': 'refactor the redeem function'}, err=err.append), 0)


class SecretTests(Base):
    def test_secrets_json_rules(self):
        errors, _ = secrets.validate_secrets({'secrets': [{'name': 'db-test', 'kind': 'test', 'backend': 'env',
                                                           'env': 'DB_PASSWORD', 'allowed_commands': ['x'],
                                                           'rotate_by': '2099-01-01', 'value': 'hunter2'}]})
        self.assertTrue(any('SEC-05' in e for e in errors))
        with self.assertRaisesRegex(AiSdlcError, 'SEC-06'):
            secrets.set_secret(self.inst, 'prod-db', 'prod', 'X', ['x'], 'me', value_reader=lambda: 'v')

    def test_env_secret_is_injected_redacted_and_restricted(self):
        cfg = self.cfg()
        command = '"%s" -c "import os; print(os.environ[\'API_TOKEN\'])"' % sys.executable
        secrets.set_secret(self.inst, 'api-test', 'test', 'API_TOKEN', [command], 'me', backend='env',
                           value_reader=lambda: '')
        with mock.patch.dict(os.environ, {'API_TOKEN': 'supersecretvalue123'}):
            with self.assertRaisesRegex(AiSdlcError, 'SEC-03'):
                secrets.resolve_for_run(self.inst, ['api-test'], 'echo other')
            with mock.patch('sys.stdout', new=io.StringIO()) as fake:
                record = evidence.run_command(self.inst, cfg, command=command, secret_names=['api-test'], out=QUIET)
        self.assertNotIn('supersecretvalue123', fake.getvalue())
        self.assertIn('***secret:api-test***', record['summary'])
        self.assertNotIn('supersecretvalue123', (self.root / record['output_log']).read_text(encoding='utf-8'))
        self.assertEqual(record['secrets_injected'], ['api-test'])

    def test_secret_value_argument_is_refused_sec02(self):
        with mock.patch('sys.stderr', new=io.StringIO()):
            code = cli.main(['--root', str(self.root), 'secret', 'set', 'x-test', '--value', 'abc', '--allow', 'x'])
        self.assertEqual(code, 2)

    def test_scan_finds_secrets_and_respects_allowlist(self):
        cfg = self.cfg()
        token = 'ghp_' + 'a1B2c3D4e5F6g7H8i9J0k1L2m3N4o5P6q7R8'
        (self.root / 'src' / 'points' / 'conf.py').write_text('TOKEN = "%s"\n%s = "changeme"\n'
                                                              'contact = "jane.doe@corp.vn"\n' % (token, 'PASS' + 'WORD'),
                                                              encoding='utf-8')
        result = scan.scan(self.root, cfg, 'diff')
        self.assertEqual([f['rule'] for f in result['secrets']], ['github-token'])
        self.assertNotIn(token, json.dumps(result))
        self.assertTrue(any(f['rule'] == 'pii-email' for f in result['pii']))
        fp = result['secrets'][0]['fingerprint']
        write_json(self.root / '.ai-sdlc' / 'secret-allowlist.json', {'entries': [
            {'fingerprint': fp, 'reason': 'test fixture', 'approved_by': 'qa-bob', 'expires': '2099-01-01'}]})
        self.assertEqual(scan.scan(self.root, cfg, 'diff')['secrets'], [])
        write_json(self.root / '.ai-sdlc' / 'secret-allowlist.json', {'entries': [
            {'fingerprint': fp, 'reason': 'old', 'approved_by': 'qa-bob', 'expires': '2000-01-01'}]})
        result = scan.scan(self.root, cfg, 'diff')
        self.assertEqual(len(result['secrets']), 1)
        self.assertTrue(any('expired' in n for n in result['notes']))

    def test_ci_check_fails_on_committed_secret_sec07(self):
        cfg = self.configure()
        git(self.root, 'add', '-A')
        git(self.root, 'commit', '-qm', 'configured')
        git(self.root, 'branch', '-f', 'main')
        (self.root / 'notes.txt').write_text('aws ' + FAKE_AWS + '\n', encoding='utf-8')
        git(self.root, 'add', '-A')
        git(self.root, 'commit', '-qm', 'oops')
        rep = checks.check(self.inst, cfg, ci=True, base='main')
        self.assertTrue(any('SEC-07' in m for _, _, m in rep.errors))


class QualityTests(Base):
    def test_lcov_diff_coverage_and_exclusion_findings(self):
        cfg = self.cfg()
        (self.root / 'src' / 'points' / '__init__.py').write_text(IMPL + '\n\ndef unused():  # pragma: no cover\n'
                                                                  '    return 1\n', encoding='utf-8')
        lcov = ['SF:src/points/__init__.py'] + ['DA:%d,%d' % (n, 1 if n < 6 else 0) for n in (1, 2, 5, 6, 7, 8, 11, 12)]
        (self.root / 'coverage.info').write_text('\n'.join(lcov + ['end_of_record']) + '\n', encoding='utf-8')
        result = coverage.evaluate(self.root, cfg, report='coverage.info', fmt='lcov')
        self.assertEqual(result['status'], 'Fail')
        self.assertLess(result['diff'], 80)
        self.assertTrue(any(f['kind'] == 'coverage-exclusion-added' for f in result['findings']))
        missing = coverage.evaluate(self.root, cfg, report='nope.xml')
        self.assertEqual(missing['status'], 'NotRun')

    def test_cobertura_and_jacoco_parsers(self):
        cob = self.root / 'coverage.xml'
        cob.write_text('<coverage><packages><package><classes><class filename="src/points/__init__.py">'
                       '<lines><line number="1" hits="1"/><line number="2" hits="0"/></lines></class></classes>'
                       '</package></packages></coverage>', encoding='utf-8')
        lines, fmt = coverage.parse(cob)
        self.assertEqual(fmt, 'cobertura')
        self.assertEqual(coverage.totals(lines), (1, 2))
        jac = self.root / 'jacoco.xml'
        jac.write_text('<report name="x"><package name="com/acme"><sourcefile name="A.java">'
                       '<line nr="3" mi="0" ci="2"/><line nr="4" mi="1" ci="0"/></sourcefile></package></report>',
                       encoding='utf-8')
        lines, fmt = coverage.parse(jac)
        self.assertEqual(fmt, 'jacoco')
        self.assertEqual(lines['com/acme/A.java'], {3: 2, 4: 0})

    def test_memory_lifecycle(self):
        cfg = self.cfg()
        with self.assertRaises(AiSdlcError):
            memory.propose(self.inst, cfg, 'key is ' + FAKE_AWS, 'fact')
        path, meta = memory.propose(self.inst, cfg, 'Run pytest from repo root', 'command', refs=['pyproject.toml'])
        self.assertEqual(meta['status'], 'proposed')
        text = path.read_text(encoding='utf-8').replace('status: proposed', 'status: active') \
            .replace('approved_by: null', 'approved_by: lead-carol')
        path.write_text(text, encoding='utf-8')
        self.assertEqual(memory.build_index(self.inst), 1)
        (self.root / 'pyproject.toml').unlink()
        findings = memory.verify(self.inst, cfg)
        self.assertTrue(any('refs gone' in p for _, ps in findings for p in ps))
        self.assertIn('status: stale', path.read_text(encoding='utf-8'))

    def test_feedback_close_needs_refs(self):
        rec = feedback.add(self.inst, 'Agent edited a locked test', 'process-violation')
        with self.assertRaisesRegex(AiSdlcError, 'FB-04'):
            feedback.update(self.inst, rec['id'], status='Closed', reviewed_by='qa-bob')
        rec = feedback.update(self.inst, rec['id'], status='Closed', reviewed_by='qa-bob', fix_refs=['PR-1'],
                              regression_refs=['tests/test_x.py'])
        self.assertEqual(rec['status'], 'Closed')

    def test_claims_handoff_and_resume(self):
        cfg = self.through_plan()
        cowork.claim(self.inst, cfg, 'REQ-001', 'T-1', 'agent-1', is_agent=True)
        with self.assertRaisesRegex(AiSdlcError, 'claimed by agent-1'):
            cowork.claim(self.inst, cfg, 'REQ-001', 'T-1', 'dev-2')
        path = cowork.handoff(self.inst, cfg, 'REQ-001')
        self.assertIn('ai-sdlc approve REQ-001 test', path.read_text(encoding='utf-8'))
        self.assertIn('# Resume REQ-001', cowork.resume(self.inst, cfg, 'REQ-001'))

    def test_repo_map_staleness(self):
        cfg = self.cfg()
        repomap.build(self.root, cfg)
        self.assertEqual(repomap.status(self.root, cfg), 'fresh')
        (self.root / 'pyproject.toml').write_text('[project]\nname = "points2"\n', encoding='utf-8')
        self.assertEqual(repomap.status(self.root, cfg), 'stale')

    def test_kiro_import_numbers_acceptance_criteria(self):
        d = self.root / '.kiro' / 'specs' / 'redeem'
        d.mkdir(parents=True)
        (d / 'requirements.md').write_text('# Req\n\n1. WHEN a user has enough points THE SYSTEM SHALL deduct them\n',
                                           encoding='utf-8')
        (d / 'tasks.md').write_text('- [ ] 1. Implement redeem\n', encoding='utf-8')
        req, written = kiro.import_spec(self.inst, 'redeem')
        spec = (self.inst.path('specs', req) / 'spec.md').read_text(encoding='utf-8')
        self.assertIn('- AC-01:', spec)
        self.assertIn('### T-1', (self.inst.path('specs', req) / 'tasks.md').read_text(encoding='utf-8'))
        self.assertFalse(self.inst.path('approvals', req).exists())

    def test_check_docs_broken_link(self):
        (self.root / 'doc.md').write_text('# D\n\nSee [x](missing.md).\n', encoding='utf-8')
        errors, _ = skills.check_docs(self.root, ['doc.md'])
        self.assertTrue(any('broken link' in e for e in errors))

    def test_telemetry_off_by_default_and_dry_run(self):
        cfg = self.cfg()
        with self.assertRaises(AiSdlcError):
            telemetry.export(self.inst, cfg)
        cfg['telemetry']['enabled'] = True
        self.run_unit(cfg)
        count, payload = telemetry.export(self.inst, cfg, dry_run=True)
        self.assertEqual(count, 1)
        self.assertIn('resourceLogs', payload)

    def test_cli_run_with_explicit_command(self):
        with mock.patch('sys.stdout', new=io.StringIO()):
            code = cli.main(['--root', str(self.root), 'run', '--label', 'x', '--', sys.executable, '-c', 'print(1)'])
        self.assertEqual(code, 0)
        records = evidence.list_evidence(self.inst)
        self.assertEqual(records[-1]['label'], 'x')


class ToolFormatTests(Base):
    """Formats checked against the tools' docs on 2026-12-06 (docs/implementation-plan.md)."""

    def test_hook_payloads_of_every_tool(self):
        abs_lock = str(self.root / '.ai-sdlc/locks/REQ-001.json')
        patch = '*** Begin Patch\n*** Update File: src/a.py\n@@\n-x\n+y\n*** Add File: .ai-sdlc/locks/x.json\n+{}\n*** End Patch'
        self.assertEqual(hooks.edit_paths({'tool_name': 'apply_patch', 'tool_input': {'command': patch}}),
                         ['src/a.py', '.ai-sdlc/locks/x.json'])
        self.assertEqual(hooks.edit_paths({'toolName': 'edit', 'toolArgs': json.dumps({'path': abs_lock})}), [abs_lock])
        self.assertEqual(hooks.edit_paths({'tool_name': 'Write', 'tool_input': {'file_path': 'a.py'}}), ['a.py'])
        self.assertEqual(hooks.edit_paths({'tool_name': 'Shell', 'tool_input': {'command': 'ls'}}), [])
        self.assertEqual(hooks.edit_paths({}), [])
        err = []
        payload = {'cwd': str(self.root), 'tool_name': 'apply_patch', 'tool_input': {'command': patch}}
        self.assertEqual(hooks.pre_edit(payload, tool='codex', err=err.append), 2)
        self.assertIn('human-only', err[-1])
        self.assertEqual(hooks.prompt({'userPrompt': 'use ' + FAKE_AWS}, err=err.append), 2)

    def test_ask_becomes_deny_for_tools_without_ask(self):
        self.through_test()
        err, emitted = [], []
        payload = {'cwd': str(self.root), 'toolName': 'edit', 'toolArgs': {'path': 'tests/test_redeem.py'}}
        with mock.patch('os.getcwd', return_value=str(self.root)):
            self.assertEqual(hooks.pre_edit(payload, tool='copilot', emit=emitted.append, err=err.append), 2)
            self.assertEqual(hooks.pre_edit(payload, tool='claude', emit=emitted.append, err=err.append), 0)
        self.assertIn('locked test', err[-1])
        self.assertIn('"ask"', emitted[-1])

    def test_generated_tool_files(self):
        root = self.root
        codex = json.loads((root / '.codex/hooks.json').read_text(encoding='utf-8'))
        self.assertIn('apply_patch', codex['hooks']['PreToolUse'][0]['matcher'])
        cursor = json.loads((root / '.cursor/hooks.json').read_text(encoding='utf-8'))
        self.assertEqual(cursor['version'], 1)
        self.assertEqual(set(cursor['hooks']), {'preToolUse', 'beforeSubmitPrompt', 'sessionEnd'})
        copilot = json.loads((root / '.github/hooks/ai-sdlc.json').read_text(encoding='utf-8'))
        self.assertEqual(copilot['version'], 1)
        self.assertIn('powershell', copilot['hooks']['preToolUse'][0])
        kiro_hooks = json.loads((root / '.kiro/hooks/ai-sdlc.json').read_text(encoding='utf-8'))
        self.assertEqual([h['trigger'] for h in kiro_hooks['hooks']], ['PreToolUse', 'PromptSubmit', 'Stop'])
        agent = (root / '.cursor/agents/reviewer-ai.md').read_text(encoding='utf-8')
        self.assertIn('readonly: true', agent)
        self.assertIn('readonly: false', (root / '.cursor/agents/implementer-ai.md').read_text(encoding='utf-8'))
        steps = (root / '.agents/skills/sdd-steps-ai/SKILL.md').read_text(encoding='utf-8')
        self.assertTrue(steps.startswith('---\nname: sdd-steps-ai\n'))
        self.assertIn('## Converge', steps)
        setup = (root / '.github/workflows/copilot-setup-steps.yml').read_text(encoding='utf-8')
        self.assertIn('  copilot-setup-steps:', setup)
        self.assertNotIn('fetch-depth', setup)
        self.assertFalse((root / '.github/prompts').exists())
        self.assertFalse((root / '.cursor/commands').exists())

    def test_hook_files_keep_user_hooks_and_uninstall_removes_only_ours(self):
        mine = {'command': 'echo user-hook'}
        for rel, event, entry in (('.cursor/hooks.json', 'preToolUse', mine),
                                  ('.codex/hooks.json', 'PreToolUse', {'hooks': [{'type': 'command', **mine}]})):
            data = json.loads((self.root / rel).read_text(encoding='utf-8'))
            data['hooks'][event].insert(0, entry)
            data['hooks']['Custom'] = [entry]
            write_json(self.root / rel, data)
        cfg = self.cfg()
        render.apply(self.inst, render.render(cfg, self.inst))
        self.assertEqual([e for e in render.manifest_errors(self.inst, cfg) if 'hooks.json' in e], [])
        render.unapply(self.inst)
        cursor = json.loads((self.root / '.cursor/hooks.json').read_text(encoding='utf-8'))
        self.assertEqual(cursor['hooks'], {'preToolUse': [mine], 'Custom': [mine]})
        codex = json.loads((self.root / '.codex/hooks.json').read_text(encoding='utf-8'))
        self.assertEqual(set(codex['hooks']), {'PreToolUse', 'Custom'})
        self.assertNotIn('ai-sdlc hook', json.dumps(codex))

    def test_sync_prunes_files_older_versions_generated(self):
        old = self.root / '.github/prompts/sdd-specify.prompt.md'
        old.parent.mkdir(parents=True)
        old.write_text('old prompt\n', encoding='utf-8')
        edited = self.root / '.cursor/commands/sdd-plan.md'
        edited.parent.mkdir(parents=True)
        edited.write_text('changed by a person\n', encoding='utf-8')
        manifest = read_json(self.inst.manifest_file)
        from ai_sdlc.util import sha256_text
        manifest['files'][old.relative_to(self.root).as_posix()] = {'kind': 'managed', 'sha256': sha256_text('old prompt\n')}
        manifest['files']['.cursor/commands/sdd-plan.md'] = {'kind': 'managed', 'sha256': sha256_text('original\n')}
        write_json(self.inst.manifest_file, manifest)
        actions = dict(render.apply(self.inst, render.render(self.cfg(), self.inst)))
        self.assertEqual(actions['.github/prompts/sdd-specify.prompt.md'], 'remove')
        self.assertFalse(old.exists())
        self.assertFalse((self.root / '.github/prompts').exists())
        self.assertTrue(actions['.cursor/commands/sdd-plan.md'].startswith('kept-edited'))
        self.assertTrue(edited.exists())
        self.assertNotIn('.cursor/commands/sdd-plan.md', read_json(self.inst.manifest_file)['files'])

    def test_unverified_notes_name_open_points(self):
        notes = render.unverified_notes(render.render(self.cfg(), self.inst))
        self.assertTrue(any(n.startswith('Codex') for n in notes))
        self.assertFalse(any('not verified' in n for n in notes))


class SetupGithubTests(unittest.TestCase):
    def fake_gh(self, permission='ADMIN', existing=None):
        calls = []

        def run(cmd, cwd, input_text=None, **kw):
            calls.append((cmd, input_text))
            if cmd[:3] == ['gh', 'repo', 'view']:
                out = json.dumps({'nameWithOwner': 'acme/shop', 'defaultBranchRef': {'name': 'main'},
                                  'viewerPermission': permission})
                return subprocess.CompletedProcess(cmd, 0, out, '')
            if cmd[:2] == ['gh', 'api'] and '--method' not in cmd:
                return subprocess.CompletedProcess(cmd, 0 if existing else 1, json.dumps(existing or {}), 'Not Found')
            return subprocess.CompletedProcess(cmd, 0, '{}', '')
        return run, calls

    def test_payload_keeps_existing_protection(self):
        existing = {'required_status_checks': {'strict': False, 'contexts': ['build']},
                    'required_pull_request_reviews': {'required_approving_review_count': 2},
                    'enforce_admins': {'enabled': True},
                    'restrictions': {'users': [{'login': 'ops'}], 'teams': [], 'apps': []}}
        payload = __import__('ai_sdlc.github', fromlist=['x']).protection_payload(existing)
        self.assertEqual(payload['required_status_checks']['contexts'], ['build', 'ai-sdlc'])
        self.assertEqual(payload['required_pull_request_reviews']['required_approving_review_count'], 2)
        self.assertTrue(payload['required_pull_request_reviews']['require_code_owner_reviews'])
        self.assertTrue(payload['enforce_admins'])
        self.assertEqual(payload['restrictions'], {'users': ['ops'], 'teams': [], 'apps': []})

    def test_setup_puts_protection_and_refuses_without_admin(self):
        from ai_sdlc import github
        run, calls = self.fake_gh()
        github.setup_github('.', dry_run=True, run=run, out=QUIET)
        self.assertFalse(any('--method' in c[0] for c in calls))
        github.setup_github('.', run=run, out=QUIET)
        put = [c for c in calls if '--method' in c[0]][0]
        self.assertIn('repos/acme/shop/branches/main/protection', put[0])
        self.assertEqual(json.loads(put[1])['required_status_checks']['contexts'], ['ai-sdlc'])
        run, _ = self.fake_gh(permission='WRITE')
        with self.assertRaises(AiSdlcError):
            github.setup_github('.', run=run, out=QUIET)

    def test_cli_refuses_inside_agent_session(self):
        with mock.patch.dict(os.environ, {'CLAUDECODE': '1'}), mock.patch('sys.stderr', new=io.StringIO()):
            self.assertEqual(cli.main(['setup-github', '--dry-run']), 2)


class MemoryImportTests(Base):
    def write_claude_memory(self, folder):
        folder.mkdir(parents=True)
        entries = {
            'build.md': ('feedback', 'Run tests with python -m pytest from the repo root'),
            'who.md': ('user', 'The user prefers short answers'),
            'key.md': ('project', 'Deploy key is ' + FAKE_AWS),
            'mail.md': ('reference', 'Ask ops at ops-team' + '@' + 'acme-shop.vn'),  # built at runtime
        }
        for name, (mtype, text) in entries.items():
            (folder / name).write_text('---\nname: %s\ndescription: %s\nmetadata:\n  type: %s\n---\n\n%s\n'
                                       % (name[:-3], text, mtype, text), encoding='utf-8')
        (folder / 'MEMORY.md').write_text('- index\n', encoding='utf-8')

    def test_import_filters_personal_credentials_and_pii(self):
        home = self.dir / 'home'
        folder = memory.claude_memory_dir(self.root, home)
        self.write_claude_memory(folder)
        found = memory.import_candidates('claude', root=self.root, home=home)
        self.assertEqual(len(found), 4)
        report = memory.import_memory(self.inst, self.cfg(), 'claude', found)
        self.assertEqual([s for s, _, _ in report['proposed']], ['build.md'])
        reasons = dict(report['skipped'])
        self.assertIn('personal', reasons['who.md'])
        self.assertIn('credential', reasons['key.md'])
        self.assertIn('personal data', reasons['mail.md'])
        records = memory.records(self.inst)
        self.assertEqual(records[-1][1]['status'], 'proposed')
        self.assertEqual(records[-1][1]['type'], 'convention')
        again = memory.import_memory(self.inst, self.cfg(), 'claude', found)
        self.assertEqual(again['proposed'], [])

    def test_import_needs_path_for_other_tools_and_human(self):
        with self.assertRaises(AiSdlcError):
            memory.import_candidates('codex', root=self.root)
        notes = self.dir / 'notes.md'
        notes.write_text('# Notes\n\n- The billing service owns the invoices table\n- tiny\n', encoding='utf-8')
        found = memory.import_candidates('file', notes, self.root)
        self.assertEqual([m['summary'] for _, m, _ in found], ['The billing service owns the invoices table'])
        with mock.patch.dict(os.environ, {'CLAUDECODE': '1'}), mock.patch('sys.stderr', new=io.StringIO()):
            self.assertEqual(cli.main(['--root', str(self.root), 'memory', 'import', '--from', 'file',
                                       '--path', str(notes)]), 2)


@unittest.skipUnless(shutil.which('sops') and shutil.which('age-keygen'), 'sops and age not installed')
class SopsAgeTests(Base):
    def test_real_round_trip_with_post_quantum_key(self):
        keyfile = self.dir / 'age.key'
        subprocess.run(['age-keygen', '-o', str(keyfile)], capture_output=True, check=True)
        import re
        public = re.search(r'age1[0-9a-z]{58,}', keyfile.read_text()).group(0)
        with self.assertRaises(AiSdlcError):
            install.write_sops_config(self.inst, ['AGE-SECRET-KEY-1' + 'Q' * 58])
        self.assertTrue(install.write_sops_config(self.inst, [public]))
        value = 'test-' + os.urandom(8).hex()
        with mock.patch.dict(os.environ, {'SOPS_AGE_KEY_FILE': str(keyfile)}):
            secrets.set_secret(self.inst, 'demo', 'test', 'DEMO', ['python check.py'], 'qa', value_reader=lambda: value)
            enc = (self.root / '.ai-sdlc/secrets.enc.yaml').read_text(encoding='utf-8')
            self.assertIn('ENC[', enc)
            self.assertNotIn(value, enc)
            self.assertEqual(secrets.resolve_for_run(self.inst, ['demo'], 'python check.py'), [('demo', 'DEMO', value)])
            self.assertEqual(secrets.doctor_backend(self.inst), [])


@unittest.skipUnless(shutil.which('gitleaks') or shutil.which('betterleaks'), 'no external scanner installed')
class ExternalScannerTests(Base):
    def test_external_scanner_runs_on_files_and_history(self):
        (self.root / 'conf.py').write_text("KEY = '%s'\n" % FAKE_AWS, encoding='utf-8')
        git(self.root, 'add', 'conf.py')
        result = scan.scan(self.root, self.cfg(), 'all')
        self.assertIn('+ ai-sdlc builtin patterns', result['scanner'])
        self.assertTrue(any(f['path'] == 'conf.py' for f in result['secrets']))
        git(self.root, 'commit', '-qm', 'add key')
        git(self.root, 'rm', '-q', 'conf.py')
        git(self.root, 'commit', '-qm', 'remove key')
        history = scan.scan(self.root, self.cfg(), 'history')
        self.assertTrue(any(f['path'] == 'conf.py' and f.get('commit') for f in history['secrets']))


if __name__ == '__main__':
    unittest.main()
