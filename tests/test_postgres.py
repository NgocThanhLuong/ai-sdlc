"""Run core authoritative Hub invariants against a real CI PostgreSQL service."""
import os
import secrets
import unittest
from unittest.mock import patch
from urllib.parse import urlencode
import test_hub
from hub.service import Hub


@unittest.skipUnless(os.environ.get('TEST_POSTGRES_DSN'),'Real PostgreSQL service is not configured')
class PostgresHubTests(test_hub.HubTests):
    def setUp(self):
        import psycopg
        from psycopg import sql
        self.base_dsn=os.environ['TEST_POSTGRES_DSN']
        self.schema='fixture_'+secrets.token_hex(12)
        with psycopg.connect(self.base_dsn,autocommit=True) as db:
            db.execute(sql.SQL('CREATE SCHEMA {}').format(sql.Identifier(self.schema)))
        separator='&' if '?' in self.base_dsn else '?'
        dsn=self.base_dsn+separator+urlencode({'options':'-csearch_path='+self.schema})
        self.hub_patch=patch('test_hub.Hub',side_effect=lambda path,root,token:Hub(dsn,root,token))
        self.hub_patch.start()
        try:super().setUp()
        except Exception:
            self.hub_patch.stop();self.drop_schema();raise

    def drop_schema(self):
        import psycopg
        from psycopg import sql
        with psycopg.connect(self.base_dsn,autocommit=True) as db:
            db.execute(sql.SQL('DROP SCHEMA {} CASCADE').format(sql.Identifier(self.schema)))

    def tearDown(self):
        try:super().tearDown()
        finally:self.hub_patch.stop();self.drop_schema()
