"""Immutable forward migrations; caller holds the database transaction/initialization lock."""
import hashlib
from pathlib import Path
import time
from .store import DomainError


def apply_migrations(db,dialect):
    if dialect not in {'sqlite','postgres'}:raise ValueError('Unsupported migration dialect')
    timestamp_type='REAL' if dialect=='sqlite' else 'DOUBLE PRECISION'
    db.execute('CREATE TABLE IF NOT EXISTS schema_migrations (version TEXT PRIMARY KEY, checksum TEXT NOT NULL, applied_at '+timestamp_type+' NOT NULL)')
    files=sorted((Path(__file__).parent/'migrations'/dialect).glob('*.sql'))
    if not files:raise ValueError('Migration files missing')
    versions={file.stem for file in files}
    previous={row['version']:row for row in db.execute('SELECT * FROM schema_migrations')}
    if not set(previous).issubset(versions):raise DomainError('Database schema newer than this code; unsafe rollback refused.',409)
    for file in files:
        version=file.stem;body=file.read_text();checksum=hashlib.sha256(body.encode()).hexdigest()
        if version in previous:
            if previous[version]['checksum']!=checksum:raise DomainError('Previously applied migration checksum changed.',409)
            continue
        for statement in body.split(';'):
            if statement.strip():db.execute(statement)
        db.execute('INSERT INTO schema_migrations VALUES(?,?,?)',(version,checksum,time.time()))
