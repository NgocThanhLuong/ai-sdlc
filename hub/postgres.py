"""PostgreSQL durable store using reviewed psycopg 3; shared serialization across replicas."""
import contextlib
from .store import Store



class Connection:
    def __init__(self, native): self.native = native
    def execute(self, sql, args=()): return self.native.execute(sql.replace('?', '%s'), args)
    def commit(self): self.native.commit()
    def rollback(self): self.native.rollback()
    def close(self): self.native.close()
    def __enter__(self): return self
    def __exit__(self, typ, value, traceback):
        try:
            self.rollback() if typ else self.commit()
        finally: self.close()


class PostgresStore(Store):
    def __init__(self, database):
        self.path = str(database)
        try:
            import psycopg
            from psycopg.rows import dict_row
        except ImportError:
            raise ValueError('Install requirements-production.txt to use PostgreSQL') from None
        self.driver, self.row_factory = psycopg, dict_row
        with self.transaction() as db:
            from .migrate import apply_migrations
            apply_migrations(db,'postgres')
            self.backfill_chain(db)

    def connect(self):
        return Connection(self.driver.connect(self.path, row_factory=self.row_factory, connect_timeout=10))

    @contextlib.contextmanager
    def transaction(self):
        db = self.connect()
        try:
            # All mutation paths use this lock; avoids cross-replica claim/audit races.
            # One serialized writer is deliberate until measured throughput justifies partitioning.
            db.execute('SELECT pg_advisory_xact_lock(73841029)')
            yield db
            db.commit()
        except Exception:
            db.rollback(); raise
        finally: db.close()
