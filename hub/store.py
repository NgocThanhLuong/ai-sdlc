"""Transactional records with optimistic revisions and append-only audit events."""
import contextlib
import hashlib
import hmac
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
            from .migrate import apply_migrations
            db.execute('PRAGMA journal_mode=WAL')
            db.execute('BEGIN IMMEDIATE')
            apply_migrations(db,'sqlite')
            self.backfill_chain(db)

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
        db.execute('INSERT INTO records VALUES(?,?,?,?,?) ON CONFLICT(kind,id) DO UPDATE SET '
                   'project_id=excluded.project_id,revision=excluded.revision,data=excluded.data',
                   (kind, data['id'], data.get('project_id', data['id']), revision,
                    json.dumps(value, ensure_ascii=False)))
        db.execute('INSERT INTO record_versions VALUES(?,?,?,?)',
                   (kind,data['id'],revision,json.dumps(value,ensure_ascii=False)))
        return value

    @staticmethod
    def event(db, project, entity, actor, action, payload):
        row = db.execute('INSERT INTO events(project_id,entity_id,actor,action,payload,occurred_at) '
                   'VALUES(?,?,?,?,?,?) RETURNING sequence', (project, entity, actor, action,
                   json.dumps(payload, ensure_ascii=False), time.time())).fetchone()
        Store.append_chain(db, row['sequence'])

    @staticmethod
    def append_chain(db, sequence, legacy=False):
        from .security import secret
        from .provenance import sign
        previous = db.execute('SELECT event_hash FROM audit_chain ORDER BY sequence DESC LIMIT 1').fetchone()
        event = dict(db.execute('SELECT * FROM events WHERE sequence=?', (sequence,)).fetchone())
        body = {'previous_hash': previous['event_hash'] if previous else '0' * 64, 'event': event,
                'legacy_checkpoint':legacy,'checkpointed_at':time.time()}
        key = secret('AI_SDLC_AUDIT_KEY')
        envelope = sign(body, key) if key else {'algorithm': 'unsigned'}
        envelope['legacy_checkpoint'] = legacy
        envelope['checkpointed_at'] = body['checkpointed_at']
        db.execute('INSERT INTO audit_chain VALUES(?,?,?,?)',
                   (sequence, body['previous_hash'], digest(body), json.dumps(envelope)))

    @staticmethod
    def backfill_chain(db):
        # Historical records are marked legacy; initialization is not past authenticity.
        rows = db.execute('SELECT sequence FROM events WHERE sequence NOT IN (SELECT sequence FROM audit_chain) ORDER BY sequence').fetchall()
        if rows and db.execute('SELECT COUNT(*) AS n FROM audit_chain').fetchone()['n']:
            raise DomainError('Missing audit links; restore and investigate before startup.', 409)
        for row in rows: Store.append_chain(db, row['sequence'], legacy=True)

    @staticmethod
    def verify_chain(db, key='', expected_head=None):
        from .provenance import verify
        previous = '0' * 64
        count = 0
        signed = 0
        for row in db.execute('SELECT * FROM events ORDER BY sequence'):
            link = db.execute('SELECT * FROM audit_chain WHERE sequence=?', (row['sequence'],)).fetchone()
            if not link: raise DomainError('Missing audit link.',409)
            envelope = json.loads(link['envelope'])
            body = {'previous_hash': previous, 'event': dict(row),
                    'legacy_checkpoint':envelope.get('legacy_checkpoint'),'checkpointed_at':envelope.get('checkpointed_at')}
            if not link or link['previous_hash'] != previous or link['event_hash'] != digest(body):
                raise DomainError('Audit chain đã bị thay đổi.', 409)
            envelope = json.loads(link['envelope'])
            if envelope['algorithm'] != 'unsigned':
                if not key: raise DomainError('Cần signing key để kiểm tra audit.', 409)
                verify(body, envelope, key); signed += 1
            previous = link['event_hash']; count += 1
        if db.execute('SELECT COUNT(*) AS n FROM audit_chain').fetchone()['n'] != count:
            raise DomainError('Audit chain chứa event bị mất.', 409)
        if expected_head and not hmac.compare_digest(previous, expected_head):
            raise DomainError('Audit head khác external anchor.', 409)
        return {'events': count, 'signed_events': signed, 'head': previous,
                'externally_anchored': bool(expected_head)}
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


def open_store(database):
    if str(database).startswith(('postgresql://', 'postgres://')):
        from .postgres import PostgresStore
        return PostgresStore(database)
    return Store(database)
