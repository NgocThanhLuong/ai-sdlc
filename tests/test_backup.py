"""Backup and restore (docs/roadmap.md 5.3). Uses only the engine module, no installer, so it is fast."""
import hermetic  # noqa: F401  (first: hides the machine's own cargo and aisdlc)
import json
import os
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / 'scripts'))
import sdlc_backup as bk  # noqa: E402


class Core:
    @staticmethod
    def plain(value):
        return str(value)


def make_project(base, name='proj'):
    root = Path(base) / name
    data = root / '.ai-sdlc'
    (data / 'lessons').mkdir(parents=True)
    (data / 'learning' / 'incidents').mkdir(parents=True)
    (data / 'kb').mkdir()
    (data / 'project.json').write_text('{"name": "proj"}\n', encoding='utf-8')
    (data / 'debt.json').write_text('[]\n', encoding='utf-8')
    (data / 'lessons' / 'a.json').write_text(json.dumps({'id': 'a', 'status': 'active'}), encoding='utf-8')
    (data / 'learning' / 'incidents' / 'i1.json').write_text('{"error": "long text"}', encoding='utf-8')
    (data / 'kb' / 'arch.md').write_text('# Kiến trúc\n', encoding='utf-8')
    (data / 'vault.db').write_bytes(b'must never travel')
    (data / 'catalog.json').write_text('{}', encoding='utf-8')  # installer-owned, comes back with init
    return root


class BackupTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.base = Path(self.tmp.name)
        self.root = make_project(self.base)

    def names(self, path):
        with zipfile.ZipFile(path) as zf:
            return sorted(set(zf.namelist()) - {bk.MANIFEST})

    def test_contents_follow_the_rules(self):
        out, count = bk.backup(Core, self.root, self.base / 'b.zip')
        self.assertEqual(self.names(out), ['.ai-sdlc/debt.json', '.ai-sdlc/kb/arch.md', '.ai-sdlc/lessons/a.json', '.ai-sdlc/project.json'])
        self.assertEqual(count, 4)
        out2, _ = bk.backup(Core, self.root, self.base / 'c.zip', with_incidents=True)
        self.assertIn('.ai-sdlc/learning/incidents/i1.json', self.names(out2))
        for name in self.names(out2):
            self.assertNotIn('vault.db', name)
        out3, _ = bk.backup(Core, self.root, self.base / 'd.zip', only=['lessons'])
        self.assertEqual(self.names(out3), ['.ai-sdlc/lessons/a.json'])
        with self.assertRaises(ValueError):
            bk.backup(Core, self.root, self.base / 'e.zip', only=['vault'])

    def test_restore_into_another_path_gives_the_same_files(self):
        out, _ = bk.backup(Core, self.root, self.base / 'b.zip')
        other = self.base / 'elsewhere' / 'copy'
        other.mkdir(parents=True)
        plan = bk.restore(Core, out, other)
        self.assertEqual({a for a, _ in plan}, {'new'})
        for rel in ('.ai-sdlc/project.json', '.ai-sdlc/lessons/a.json', '.ai-sdlc/kb/arch.md'):
            self.assertEqual((other / rel).read_bytes(), (self.root / rel).read_bytes())
        self.assertFalse((other / '.ai-sdlc' / 'vault.db').exists())

    def test_dry_run_writes_nothing(self):
        out, _ = bk.backup(Core, self.root, self.base / 'b.zip')
        other = self.base / 'x'
        other.mkdir()
        plan = bk.restore(Core, out, other, dry_run=True)
        self.assertEqual({a for a, _ in plan}, {'new'})
        self.assertEqual(list(other.iterdir()), [])

    def test_a_changed_byte_is_refused_before_anything_is_written(self):
        out, _ = bk.backup(Core, self.root, self.base / 'b.zip')
        raw = bytearray(out.read_bytes())
        # rewrite the archive with one byte of one file changed, keeping the old manifest
        with zipfile.ZipFile(out) as zf:
            members = {n: zf.read(n) for n in zf.namelist()}
        members['.ai-sdlc/project.json'] = members['.ai-sdlc/project.json'].replace(b'proj', b'prod')
        bad = self.base / 'bad.zip'
        with zipfile.ZipFile(bad, 'w') as zf:
            for n, b in members.items():
                zf.writestr(n, b)
        other = self.base / 'y'
        other.mkdir()
        with self.assertRaisesRegex(ValueError, 'bị sửa'):
            bk.restore(Core, bad, other)
        self.assertEqual(list(other.iterdir()), [])
        for at in range(len(raw)):  # whatever byte is damaged, the answer is a message, never a traceback
            damaged = bytearray(raw)
            damaged[at] ^= 0xFF
            (self.base / 'flip.zip').write_bytes(bytes(damaged))
            try:
                bk.read_backup(self.base / 'flip.zip')
            except ValueError:
                pass
        raw[len(raw) // 2] ^= 0xFF  # a damaged archive is refused too
        broken = self.base / 'broken.zip'
        broken.write_bytes(bytes(raw))
        with self.assertRaises((ValueError, zipfile.BadZipFile)):
            bk.restore(Core, broken, other)
        self.assertEqual(list(other.iterdir()), [])

    def test_a_different_file_needs_replace_and_the_old_copy_is_kept(self):
        out, _ = bk.backup(Core, self.root, self.base / 'b.zip')
        target = make_project(self.base, 'target')
        (target / '.ai-sdlc' / 'project.json').write_text('{"name": "mine"}\n', encoding='utf-8')
        plan = dict((n, a) for a, n in bk.restore(Core, out, target))
        self.assertEqual(plan['.ai-sdlc/project.json'], 'kept')
        self.assertEqual(plan['.ai-sdlc/debt.json'], 'same')
        self.assertIn('mine', (target / '.ai-sdlc' / 'project.json').read_text(encoding='utf-8'))
        plan = dict((n, a) for a, n in bk.restore(Core, out, target, replace=True))
        self.assertEqual(plan['.ai-sdlc/project.json'], 'replaced')
        self.assertIn('proj', (target / '.ai-sdlc' / 'project.json').read_text(encoding='utf-8'))
        saved = list((target / '.ai-sdlc' / 'backup').rglob('project.json'))
        self.assertEqual(len(saved), 1)
        self.assertIn('mine', saved[0].read_text(encoding='utf-8'))

    def test_lessons_carried_to_another_project_wait_for_review(self):
        out, _ = bk.backup(Core, self.root, self.base / 'l.zip', only=['lessons'])
        other = self.base / 'o'
        other.mkdir()
        bk.restore(Core, out, other)
        lesson = json.loads((other / '.ai-sdlc' / 'lessons' / 'a.json').read_text(encoding='utf-8'))
        self.assertEqual(lesson['status'], 'needs-review')
        full, _ = bk.backup(Core, self.root, self.base / 'f.zip')
        same_project = self.base / 'sp'
        same_project.mkdir()
        bk.restore(Core, full, same_project)
        self.assertEqual(json.loads((same_project / '.ai-sdlc' / 'lessons' / 'a.json').read_text(encoding='utf-8'))['status'], 'active')

    def test_unsafe_names_in_the_archive_are_refused(self):
        for evil in ('../outside.txt', '/etc/passwd', '.ai-sdlc/../../x', 'C:/x', 'other/file.txt', '.ai-sdlc/vault.db', '.ai-sdlc\\x'):
            bad = self.base / 'evil.zip'
            blob = b'x'
            manifest = {'format': 1, 'schema': 1, 'files': [{'path': evil, 'sha256': bk.sha256(blob), 'size': 1}]}
            with zipfile.ZipFile(bad, 'w') as zf:
                zf.writestr(bk.MANIFEST, json.dumps(manifest))
                zf.writestr(evil, blob)
            target = self.base / 'victim'
            target.mkdir(exist_ok=True)
            with self.assertRaises(ValueError, msg=evil):
                bk.restore(Core, bad, target)
        self.assertFalse((self.base / 'outside.txt').exists())

    def test_a_newer_schema_is_refused(self):
        bad = self.base / 'new.zip'
        with zipfile.ZipFile(bad, 'w') as zf:
            zf.writestr(bk.MANIFEST, json.dumps({'format': 1, 'schema': 99, 'files': []}))
        with self.assertRaisesRegex(ValueError, 'mới hơn'):
            bk.restore(Core, bad, self.base)

    def test_user_data_never_includes_the_vault_or_the_hub_key(self):
        home = self.base / 'home'
        (home / 'sandbox').mkdir(parents=True)
        for name in ('vault.db', 'hub.key', 'audit.db'):
            (home / name).write_bytes(b'secret')
        (home / 'config.json').write_text('{}', encoding='utf-8')
        (home / 'sandbox' / 'tmp.txt').write_text('x', encoding='utf-8')
        out, _ = bk.backup(Core, self.root, self.base / 'u.zip', user=True, user_home=home)
        self.assertIn('home/config.json', self.names(out))
        joined = ' '.join(self.names(out))
        for banned in ('vault.db', 'hub.key', 'audit.db', 'sandbox'):
            self.assertNotIn(banned, joined)
        with self.assertRaisesRegex(ValueError, '--user'):
            bk.restore(Core, out, self.base / 'z')

    def test_cli_round_trip(self):
        out = self.base / 'cli.zip'
        env = dict(os.environ, PYTHONIOENCODING='utf-8')
        import subprocess
        run = lambda *a: subprocess.run([sys.executable, str(ROOT / 'scripts' / 'sdlc.py'), '--root', str(a[0])] + list(a[1:]), capture_output=True, text=True, encoding='utf-8', env=env)
        r = run(self.root, 'backup', '--out', str(out))
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        other = self.base / 'cli-target'
        other.mkdir()
        r = run(other, 'restore', str(out), '--dry-run')
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertIn('Chạy thử', r.stdout)
        self.assertFalse((other / '.ai-sdlc').exists())
        r = run(other, 'restore', str(out))
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertTrue((other / '.ai-sdlc' / 'project.json').is_file())


    def test_state_db_travels_only_with_incidents_and_is_consistent(self):
        import sqlite3
        db = self.root / '.ai-sdlc/state.db'
        conn = sqlite3.connect(str(db))
        conn.execute('PRAGMA journal_mode=WAL')
        conn.execute('CREATE TABLE incident (id TEXT PRIMARY KEY, data TEXT)')
        conn.execute("INSERT INTO incident VALUES ('INC-1', 'x')")
        conn.commit()  # the row may still sit in the -wal file: a plain file copy could miss it
        out, _ = bk.backup(Core, self.root, self.base / 'plain.zip')
        self.assertNotIn('.ai-sdlc/state.db', self.names(out))
        out, _ = bk.backup(Core, self.root, self.base / 'inc.zip', with_incidents=True)
        self.assertIn('.ai-sdlc/state.db', self.names(out))
        conn.close()
        other = make_project(self.base, 'other')
        bk.restore(Core, out, other)
        restored = sqlite3.connect(str(other / '.ai-sdlc/state.db'))
        self.assertEqual([('INC-1', 'x')], restored.execute('SELECT * FROM incident').fetchall())
        restored.close()


if __name__ == '__main__':
    unittest.main()
