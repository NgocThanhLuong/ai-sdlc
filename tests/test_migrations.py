"""Migration checks refuse silent history rewrites and unsafe schema rollback."""
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from hub.store import Store,DomainError

class MigrationTests(unittest.TestCase):
 def test_checksum_mismatch_and_unknown_database_version_refused(self):
  with TemporaryDirectory() as tmp:
   path=Path(tmp)/'hub.db';store=Store(path)
   with store.transaction() as db:
    rows=list(db.execute('SELECT * FROM schema_migrations'))
    self.assertEqual(len(rows),2)
    db.execute('UPDATE schema_migrations SET checksum=? WHERE version=?',('f'*64,rows[0]['version']))
   with self.assertRaisesRegex(DomainError,'checksum'):Store(path)
  with TemporaryDirectory() as tmp:
   path=Path(tmp)/'hub.db';store=Store(path)
   with store.transaction() as db:db.execute('INSERT INTO schema_migrations VALUES(?,?,?)',('999-unknown','f'*64,0))
   with self.assertRaisesRegex(DomainError,'newer'):Store(path)
