"""gate: evidence expires when the code changes (docs/roadmap.md, giai đoạn 1)."""
import contextlib
import io
import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / 'scripts'))
os.environ['CLAUDECODE'] = '1'  # keeps `run_compact` from writing learning data
import sdlc  # noqa: E402

gate = sdlc.gates()
PY = json.dumps(sys.executable)[1:-1]


def git(repo, *args):
    subprocess.run(['git', '-c', 'user.email=t@t', '-c', 'user.name=t', *args], cwd=str(repo), check=True, capture_output=True)


def make_repo(base, name='proj', commands=None, gate_cfg=None, with_data=True):
    root = Path(base) / name
    (root / '.ai-sdlc').mkdir(parents=True) if with_data else root.mkdir(parents=True)
    config = {'commands': commands if commands is not None else {'unit': '"%s" -c "import sys; sys.exit(0)"' % PY}}
    if gate_cfg:
        config['gate'] = gate_cfg
    if with_data:
        (root / '.ai-sdlc/project.json').write_text(json.dumps(config), encoding='utf-8')
    (root / 'a.txt').write_text('one\n', encoding='utf-8')
    git(root, 'init', '-q')
    git(root, 'add', '-A')
    git(root, 'commit', '-q', '-m', 'init')
    return root


def quiet(fn, *args, **kwargs):
    with contextlib.redirect_stdout(io.StringIO()):
        return fn(*args, **kwargs)


class GateTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.base = Path(self.tmp.name)

    def test_an_edit_of_the_same_size_in_the_same_instant_is_seen(self):
        root = make_repo(self.base)
        git(root, 'config', 'core.trustctime', 'false')
        stamp = (root / 'a.txt').stat().st_mtime_ns - 60 * 10 ** 9  # a minute before the fingerprint is taken
        os.utime(root / 'a.txt', ns=(stamp, stamp))
        git(root, 'update-index', '--refresh')
        os.utime(root / '.git/index', ns=(stamp, stamp))
        first = gate.fingerprint(root)
        size = (root / 'a.txt').stat().st_size
        (root / 'a.txt').write_text('two\n', encoding='utf-8')
        self.assertEqual((root / 'a.txt').stat().st_size, size)
        for path in (root / 'a.txt', root / '.git/index'):  # written "at the same moment": git must read the file
            os.utime(path, ns=(stamp, stamp))
        self.assertNotEqual(first, gate.fingerprint(root))

    def test_fingerprint_follows_content_not_commits(self):
        root = make_repo(self.base)
        first = gate.fingerprint(root)
        self.assertEqual(first, gate.fingerprint(root))
        (root / 'a.txt').write_text('two\n', encoding='utf-8')
        edited = gate.fingerprint(root)
        self.assertNotEqual(first, edited)
        git(root, 'add', '-A')
        git(root, 'commit', '-q', '-m', 'edit')
        self.assertEqual(edited, gate.fingerprint(root))  # same content before and after the commit
        (root / 'new.txt').write_text('x', encoding='utf-8')  # untracked counts
        self.assertNotEqual(edited, gate.fingerprint(root))
        (root / 'new.txt').unlink()
        (root / 'a.txt').unlink()  # deletions count
        self.assertNotEqual(edited, gate.fingerprint(root))

    def test_state_files_do_not_change_the_fingerprint(self):
        root = make_repo(self.base)
        before = gate.fingerprint(root)
        (root / '.ai-sdlc/state').mkdir()
        (root / '.ai-sdlc/state/gate.json').write_text('{}', encoding='utf-8')
        self.assertEqual(before, gate.fingerprint(root))

    def test_repository_objects_are_not_changed(self):
        root = make_repo(self.base)
        (root / 'x.txt').write_text('loose', encoding='utf-8')
        count = lambda: len(subprocess.run(['git', 'count-objects', '-v'], cwd=str(root), capture_output=True, text=True).stdout)
        before = subprocess.run(['git', 'count-objects', '-v'], cwd=str(root), capture_output=True, text=True).stdout
        gate.fingerprint(root)
        after = subprocess.run(['git', 'count-objects', '-v'], cwd=str(root), capture_output=True, text=True).stdout
        self.assertEqual(before, after)
        self.assertTrue(count())

    def test_hidden_edits_are_refused(self):
        root = make_repo(self.base)
        git(root, 'update-index', '--assume-unchanged', 'a.txt')
        with self.assertRaises(gate.GateError):
            gate.fingerprint(root)

    def test_gate_lifecycle(self):
        root = make_repo(self.base)
        self.assertTrue(gate.errors(sdlc, root))  # nothing yet
        self.assertEqual(0, quiet(gate.run_checks, sdlc, root))
        self.assertEqual(['Chưa có review cho bản code này: review rồi chạy `gate stamp-review`'], gate.errors(sdlc, root))
        quiet(gate.stamp_review, sdlc, root, None, 'Reviewed a.txt, no findings')
        self.assertEqual([], gate.errors(sdlc, root))
        (root / 'a.txt').write_text('changed after the test\n', encoding='utf-8')
        text = ' '.join(gate.errors(sdlc, root))
        self.assertIn('hết hạn', text)
        self.assertIn('cũ', text)

    def test_failing_check_blocks(self):
        root = make_repo(self.base, commands={'unit': '"%s" -c "import sys; sys.exit(3)"' % PY})
        self.assertEqual(1, quiet(gate.run_checks, sdlc, root))
        quiet(gate.stamp_review, sdlc, root, None, 'Reviewed the change, nothing found')
        self.assertIn('Lần chạy check gần nhất không PASS', gate.errors(sdlc, root))

    def test_undeclared_required_check_blocks(self):
        root = make_repo(self.base, commands={'build': 'true'}, gate_cfg={'required': ['unit', 'build']})
        self.assertEqual(1, quiet(gate.run_checks, sdlc, root))
        self.assertTrue(any('unit' in e for e in gate.errors(sdlc, root)))

    def test_review_is_optional_when_configured_off(self):
        root = make_repo(self.base, gate_cfg={'review': False})
        quiet(gate.run_checks, sdlc, root)
        self.assertEqual([], gate.errors(sdlc, root))

    def test_stamp_needs_a_report_or_summary(self):
        root = make_repo(self.base)
        with self.assertRaises(gate.GateError):
            gate.stamp_review(sdlc, root, None, 'x')
        bad = self.base / 'r.json'
        bad.write_text('not json', encoding='utf-8')
        with self.assertRaises(gate.GateError):
            gate.stamp_review(sdlc, root, bad, None)
        good = self.base / 'ok.json'
        good.write_text('{"findings": []}', encoding='utf-8')
        quiet(gate.stamp_review, sdlc, root, good, None)
        self.assertEqual(64, len(json.loads((root / gate.RECEIPT).read_text(encoding='utf-8'))['review']['report_sha256']))

    def test_check_changing_the_tree_is_refused(self):
        touch = '"%s" -c "open(\'moved.txt\', \'w\').write(\'x\')"' % PY
        root = make_repo(self.base, commands={'unit': touch})
        self.assertEqual(1, quiet(gate.run_checks, sdlc, root))
        self.assertIn('Lần chạy check gần nhất không PASS', gate.errors(sdlc, root))

    def test_linked_context_points_at_another_repo(self):
        repo = make_repo(self.base, 'service', with_data=False)
        context = self.base / 'ctx'
        (context / '.ai-sdlc').mkdir(parents=True)
        (context / '.ai-sdlc/project.json').write_text(json.dumps({
            'linked': {'repo': '../service'},
            'commands': {'unit': '"%s" -c "import os, sys; sys.exit(0 if os.path.exists(\'a.txt\') else 4)"' % PY}}), encoding='utf-8')
        self.assertEqual(0, quiet(gate.run_checks, sdlc, context))  # ran with cwd = the service
        self.assertEqual([], [e for e in gate.errors(sdlc, context) if 'review' not in e.lower()])
        self.assertFalse((repo / '.ai-sdlc').exists())  # nothing written into the repo
        self.assertEqual('', subprocess.run(['git', 'status', '--porcelain'], cwd=str(repo), capture_output=True, text=True).stdout)


if __name__ == '__main__':
    unittest.main()
