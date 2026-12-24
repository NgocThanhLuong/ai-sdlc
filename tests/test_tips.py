import hermetic  # noqa: F401  (first: hides the machine's own cargo and aisdlc)
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location('tips_for_test', ROOT / 'scripts/sdlc_tips.py')
tips = importlib.util.module_from_spec(spec)
spec.loader.exec_module(tips)


class MatchTests(unittest.TestCase):
    def test_a_request_finds_its_skill(self):
        for prompt, skill in (
                ('server production đang lỗi 500, xem giúp tôi', 'incident-investigation-ai'),
                ('review lại code vừa sửa', 'code-review-ai'),
                ('tạo PR cho nhánh này', 'pr-handoff-ai'),
                ('chuẩn bị phát hành bản 1.6', 'prod-readiness-ai'),
                ('thêm endpoint lấy danh sách đơn hàng', 'api-contract-ai'),
                ('nên dùng SQLite hay Postgres cho app này?', 'spike-ai'),
                ('viết test cho phần đăng nhập', 'test-verification-ai'),
                ('please review this diff', 'code-review-ai')):
            self.assertEqual((tips.match(prompt) or [None])[0], skill, prompt)

    def test_other_requests_are_left_alone(self):
        for prompt in ('đổi màu nút thành xanh', 'cảm ơn', '/code-review-ai', 'dùng skill code-review-ai để review', '$harness review',
                       'preview trang này', 'latest news'):
            self.assertIsNone(tips.match(prompt), prompt)

    def test_every_skill_exists(self):
        known = {p.name for p in (ROOT / '.ai-sdlc/skills').iterdir()}
        self.assertLessEqual({s[0] for s in tips.SKILLS}, known)


class TipsTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.project = Path(tmp.name).resolve() / 'my project'
        self.project.mkdir()
        self.git('init', '-q')
        self.run_at(ROOT, 'init', self.project, '--token-options', 'none', '--learning', 'on', '--providers', 'claude',
                    '--profiles', 'none')

    def git(self, *args):
        subprocess.run(['git', '-C', str(self.project), '-c', 'user.name=t', '-c', 'user.email=t@example.test', '-c',
                        'commit.gpgsign=false', '-c', 'core.hooksPath=/dev/null'] + list(args), check=True, stdout=subprocess.DEVNULL)

    def run_at(self, root, *args, stdin=b'', code=0):
        done = subprocess.run([sys.executable, str(Path(root) / 'scripts/sdlc.py')] + [str(a) for a in args], input=stdin,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        self.assertEqual(done.returncode, code, done.stdout.decode('utf-8') + done.stderr.decode('utf-8'))
        return done.stdout.decode('utf-8')

    def cli(self, *args, **kw):
        return self.run_at(self.project, *args, **kw)

    def ids(self):
        return [t['id'] for t in json.loads(self.cli('tips', '--json'))]

    def hook(self, event, session='s1', **fields):
        out = self.cli('learn', 'hook', stdin=json.dumps(dict(fields, hook_event_name=event, session_id=session)).encode('utf-8'))
        return json.loads(out) if out.strip() else {}

    def edit(self, change):
        path = self.project / '.ai-sdlc/project.json'
        data = json.loads(path.read_text(encoding='utf-8')); change(data)
        path.write_text(json.dumps(data, ensure_ascii=False), encoding='utf-8')

    def test_suggestions_follow_the_state_of_the_project(self):
        self.assertEqual(self.ids()[:2], ['commands', 'context'])  # no commit and no code yet
        for number in range(3):
            (self.project / ('App%d.swift' % number)).write_text('import SwiftUI\n')
        self.assertIn('profiles', self.ids())
        self.assertIn('Swift', self.cli('profiles', 'auto'))
        self.cli('check')  # generated views follow project.json
        self.assertNotIn('profiles', self.ids())
        self.git('add', '-A'); self.git('commit', '-qm', 'base')
        self.assertNotIn('review', self.ids())
        (self.project / 'App0.swift').write_text('import SwiftUI\nlet x = 1\n')
        self.edit(lambda d: d['commands'].update(unit='true'))
        self.assertEqual(self.ids()[:2], ['review', 'gate'])
        self.assertIn('Swift', self.cli('tips'))
        self.cli('gate', 'run'); self.cli('gate', 'stamp-review', '--summary', 'đã xem hết thay đổi trong App0')
        self.assertFalse({'review', 'gate'} & set(self.ids()))

    def test_profiles_keeps_what_a_person_declared(self):
        self.cli('profiles', 'go')
        for number in range(3):
            (self.project / ('a%d.py' % number)).write_text('x = 1\n')
        self.cli('profiles', 'auto')
        self.assertEqual(json.loads((self.project / '.ai-sdlc/project.json').read_text(encoding='utf-8'))['profiles'],
                         ['go', 'python-fastapi'])
        self.cli('profiles', 'cobol', code=2)

    def test_claude_code_shows_each_suggestion_once(self):
        first = self.hook('SessionStart', source='startup')
        self.assertEqual(first['systemMessage'].count('\n- '), 2)
        second = self.hook('SessionStart', source='startup').get('systemMessage', '')
        self.assertFalse(set(first['systemMessage'].split('\n')[1:]) & set(second.split('\n')[1:]))
        said = self.hook('UserPromptSubmit', prompt='review code giúp tôi: bí mật 123')
        self.assertIn('/code-review-ai', said['systemMessage'])
        self.assertNotIn('hookSpecificOutput', said)  # for the person, not an instruction to the AI
        self.assertEqual(self.hook('UserPromptSubmit', prompt='review code giúp tôi'), {})
        self.assertIn('systemMessage', self.hook('UserPromptSubmit', session='s2', prompt='review code giúp tôi'))
        self.assertNotIn(b'123', (self.project / '.ai-sdlc/state.db').read_bytes())

    def test_off_means_silent(self):
        self.cli('tips', 'off'); self.cli('check')
        self.assertEqual(self.hook('SessionStart', source='startup'), {})
        self.assertEqual(self.hook('UserPromptSubmit', prompt='review code giúp tôi'), {})
        self.assertIn('→', self.cli('tips'))  # asking for them still works
        self.cli('tips', 'on')
        self.assertIn('systemMessage', self.hook('SessionStart', source='startup'))

    def test_a_broken_file_never_breaks_the_command(self):
        (self.project / '.ai-sdlc/context.json').write_text('{')
        self.assertIsInstance(self.ids(), list)


if __name__ == '__main__':
    unittest.main()
