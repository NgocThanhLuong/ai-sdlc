"""Transactional records with optimistic revisions and append-only audit events."""
import contextlib
import hashlib
import json
from pathlib import Path
import sqlite3
import time


def digest(value):
    return hashlib.sha256(json.dumps(value, ensure_ascii=False, sort_keys=True,
                                    separators=(',', ':')).encode()).hexdigest()


class DomainError(Exception):
    def __init__(self, message, status=422):
        super().__init__(message)
        self.status = status


class ManagedConnection(sqlite3.Connection):
    def __exit__(self, *args):
        try:
            return super().__exit__(*args)
        finally:
            self.close()


class Store:
    def __init__(self, path):
        self.path = str(path)
        Path(path).parent.mkdir(parents=True, exist_ok=True)
        with self.connect() as db:
            db.executescript('''
                PRAGMA journal_mode=WAL;
                CREATE TABLE IF NOT EXISTS records (
                  kind TEXT NOT NULL, id TEXT NOT NULL, project_id TEXT NOT NULL,
                  revision INTEGER NOT NULL, data TEXT NOT NULL,
                  PRIMARY KEY(kind, id));
                CREATE INDEX IF NOT EXISTS records_project ON records(project_id,kind);
                CREATE TABLE IF NOT EXISTS record_versions (
                  kind TEXT NOT NULL, id TEXT NOT NULL, revision INTEGER NOT NULL,
                  data TEXT NOT NULL, PRIMARY KEY(kind,id,revision));
                CREATE TABLE IF NOT EXISTS events (
                  sequence INTEGER PRIMARY KEY AUTOINCREMENT, project_id TEXT NOT NULL,
                  entity_id TEXT NOT NULL, actor TEXT NOT NULL, action TEXT NOT NULL,
                  payload TEXT NOT NULL, occurred_at REAL NOT NULL);
                CREATE TABLE IF NOT EXISTS credentials (
                  token_hash TEXT PRIMARY KEY, subject TEXT NOT NULL,
                  role TEXT NOT NULL, project_id TEXT NOT NULL);
            ''')

    def connect(self):
        db = sqlite3.connect(self.path, timeout=10, factory=ManagedConnection)
        db.row_factory = sqlite3.Row
        db.execute('PRAGMA foreign_keys=ON')
        return db

    @contextlib.contextmanager
    def transaction(self):
        db = self.connect()
        try:
            db.execute('BEGIN IMMEDIATE')
            yield db
            db.commit()
        except Exception:
            db.rollback()
            raise
        finally:
            db.close()

    @staticmethod
    def get(db, kind, key):
        row = db.execute('SELECT * FROM records WHERE kind=? AND id=?', (kind, key)).fetchone()
        if not row:
            raise DomainError('Không tìm thấy bản ghi.', 404)
        data = json.loads(row['data'])
        data['revision'] = row['revision']
        return data

    @staticmethod
    def list(db, kind, project_id=None):
        if project_id is None:
            rows = db.execute('SELECT * FROM records WHERE kind=? ORDER BY id', (kind,))
        else:
            rows = db.execute('SELECT * FROM records WHERE kind=? AND project_id=? ORDER BY id',
                              (kind, project_id))
        return [dict(json.loads(r['data']), revision=r['revision']) for r in rows]

    @staticmethod
    def save(db, kind, data, expected=None):
        old = db.execute('SELECT revision FROM records WHERE kind=? AND id=?',
                         (kind, data['id'])).fetchone()
        if old is not None and (type(expected) is not int or expected != old['revision']):
            raise DomainError('Revision đã thay đổi. Tải lại bản ghi trước khi cập nhật.', 409)
        if old is None and expected is not None:
            raise DomainError('Không thể cập nhật bản ghi chưa tồn tại.', 409)
        revision = old['revision'] + 1 if old else 1
        value = dict(data, revision=revision)
        db.execute('INSERT OR REPLACE INTO records VALUES(?,?,?,?,?)',
                   (kind, data['id'], data.get('project_id', data['id']), revision,
                    json.dumps(value, ensure_ascii=False)))
        db.execute('INSERT INTO record_versions VALUES(?,?,?,?)',
                   (kind,data['id'],revision,json.dumps(value,ensure_ascii=False)))
        return value

    @staticmethod
    def event(db, project, entity, actor, action, payload):
        db.execute('INSERT INTO events(project_id,entity_id,actor,action,payload,occurred_at) '
                   'VALUES(?,?,?,?,?,?)', (project, entity, actor, action,
                   json.dumps(payload, ensure_ascii=False), time.time()))

    @staticmethod
    def version(db, kind, key, revision):
        row=db.execute('SELECT data FROM record_versions WHERE kind=? AND id=? AND revision=?',
                       (kind,key,revision)).fetchone()
        if not row:
            raise DomainError('Không tìm thấy phiên bản.',404)
        return json.loads(row['data'])

    @staticmethod
    def history(db, kind, key):
        rows=db.execute('SELECT revision,data FROM record_versions WHERE kind=? AND id=? ORDER BY revision DESC',
                        (kind,key))
        result=[]
        for row in rows:
            value=json.loads(row['data'])
            result.append({'revision':row['revision'],'status':value.get('status'),
                           'commit':value.get('commit'),'context_hash':value.get('context',{}).get('hash')})
        return result

    @staticmethod
    def events(db, project, entity=None):
        where = 'project_id=?' + (' AND entity_id=?' if entity else '')
        args = (project, entity) if entity else (project,)
        rows = db.execute('SELECT * FROM events WHERE '+where+' ORDER BY sequence DESC LIMIT 500', args)
        return [dict(r, payload=json.loads(r['payload'])) for r in rows]
