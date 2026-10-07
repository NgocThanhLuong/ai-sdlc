"""Encrypted metadata backup/restore for SQLite and PostgreSQL. Restore only into empty stores."""
import argparse
import base64
import json
import os
from pathlib import Path
import secrets
from .store import open_store, digest
from .security import secret

TABLES = {'records':['kind','id','project_id','revision','data'],
          'record_versions':['kind','id','revision','data'],
          'events':['sequence','project_id','entity_id','actor','action','payload','occurred_at'],
          'credentials':['token_hash','subject','role','project_id'],
          'audit_chain':['sequence','previous_hash','event_hash','envelope']}
MAGIC=b'AI-SDLC-BACKUP-1\n'
MAX_BYTES=64*1024*1024


def encryption_key(value):
    try:key=base64.b64decode(value,validate=True)
    except ValueError:raise ValueError('Backup key must be base64-encoded random 32 bytes') from None
    if len(key)!=32:raise ValueError('Backup key must contain exactly 32 random bytes')
    return key


def export_backup(store, target, key):
    from cryptography.hazmat.primitives.ciphers.aead import AESGCM
    with store.transaction() as db:
        chain=store.verify_chain(db,secret('AI_SDLC_AUDIT_KEY'))
        body={'schema_version':2,'audit_anchor':chain['head'],
              'tables':{table:[dict(row) for row in db.execute('SELECT * FROM '+table)] for table in TABLES}}
        raw=json.dumps(body,ensure_ascii=False).encode()
        if len(raw)>MAX_BYTES:raise ValueError('Metadata backup exceeds 64 MiB; use reviewed native database backup tooling')
        nonce=secrets.token_bytes(12)
        encrypted=MAGIC+nonce+AESGCM(key).encrypt(nonce,raw,MAGIC)
    fd=os.open(target,os.O_WRONLY|os.O_CREAT|os.O_EXCL,0o600)
    with os.fdopen(fd,'wb') as file:file.write(encrypted)
    return {'bytes':len(encrypted),'audit_anchor':chain['head'],'digest':digest(body),'encrypted':True}


def restore_backup(store, source, key):
    from cryptography.hazmat.primitives.ciphers.aead import AESGCM
    file=Path(source)
    if file.is_symlink() or file.stat().st_size>MAX_BYTES+1024:raise ValueError('Invalid backup source')
    raw=file.read_bytes()
    if not raw.startswith(MAGIC):raise ValueError('Invalid backup format')
    nonce=raw[len(MAGIC):len(MAGIC)+12]
    body=json.loads(AESGCM(key).decrypt(nonce,raw[len(MAGIC)+12:],MAGIC))
    if body.get('schema_version')!=2 or set(body.get('tables',{}))!=set(TABLES):raise ValueError('Backup schema mismatch')
    with store.transaction() as db:
        if any(db.execute('SELECT COUNT(*) AS n FROM '+table).fetchone()['n'] for table in TABLES):
            raise ValueError('Restore target must be empty; existing data is never overwritten')
        for table,columns in TABLES.items():
            for row in body['tables'][table]:
                if set(row)!=set(columns):raise ValueError('Invalid backup row schema')
                db.execute('INSERT INTO '+table+'('+','.join(columns)+') VALUES('+','.join('?' for _ in columns)+')',
                           tuple(row[column] for column in columns))
        if hasattr(store,'driver'):
            db.execute("SELECT setval(pg_get_serial_sequence('events','sequence'),COALESCE((SELECT MAX(sequence) FROM events),1),(SELECT COUNT(*)>0 FROM events))")
        chain=store.verify_chain(db,secret('AI_SDLC_AUDIT_KEY'),body['audit_anchor'])
    return {'restored':True,'audit_anchor':chain['head'],'events':chain['events']}


def main():
    parser=argparse.ArgumentParser(description='Encrypted metadata backup and empty-target restore')
    parser.add_argument('operation',choices=['export','restore']);parser.add_argument('--file',required=True)
    parser.add_argument('--database',default='.hub/hub.sqlite3');args=parser.parse_args()
    key=encryption_key(secret('AI_SDLC_BACKUP_KEY'))
    store=open_store(secret('AI_SDLC_DATABASE_URL',args.database))
    result=export_backup(store,args.file,key) if args.operation=='export' else restore_backup(store,args.file,key)
    print(json.dumps(result))


if __name__=='__main__':main()
