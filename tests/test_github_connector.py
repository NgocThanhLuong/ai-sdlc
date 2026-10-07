import hashlib
import hmac
import json
from pathlib import Path
import tempfile
import unittest
from hub.service import Hub
from hub.store import DomainError
from hub.connectors.github import repository_name, GitHub

ROOT=Path(__file__).resolve().parents[1]

class GitHubTests(unittest.TestCase):
    def setUp(self):
        self.temp=tempfile.TemporaryDirectory();self.hub=Hub(Path(self.temp.name)/'db',ROOT,'test-administrator-long-credential')
        self.admin=self.hub.authenticate('test-administrator-long-credential')
        self.hub.create_project(self.admin,{'id':'P','name':'Pilot','repository':'https://github.com/example/project'})
        self.integrator={'subject':'github-sync','role':'integrator','project_id':'P'}
    def tearDown(self):self.temp.cleanup()
    def test_repository_canonical_validation(self):
        self.assertEqual(repository_name('https://github.com/example/project.git'),'example/project')
        with self.assertRaises(ValueError):repository_name('https://attacker.example/example/project')
    def test_import_is_draft_idempotent_and_scoped(self):
        data={'project_id':'P','repository':'example/project','records':[{'kind':'issue','external_id':'12','title':'Fix balance','content':{'body':'Unknown expected behavior'}}]}
        result=self.hub.github_import(self.integrator,data);self.assertEqual(result['count'],1)
        artifact=self.hub.get(self.admin,'artifacts',result['imported'][0]);self.assertEqual(artifact['versions'][-1]['status'],'Draft')
        self.assertEqual(self.hub.github_import(self.integrator,data)['count'],0)
        with self.assertRaises(DomainError):self.hub.github_import(self.integrator,{**data,'repository':'other/project'})
        with self.assertRaises(DomainError):self.hub.github_import({'subject':'agent','role':'agent','project_id':'P'},data)
    def test_webhook_signature_replay_and_consume(self):
        secret='test-webhook-secret-long-enough';raw=json.dumps({'repository':{'full_name':'example/project'},'issue':{'number':12,'title':'Fix','body':'Report','html_url':'https://github.com/example/project/issues/12'}}).encode()
        headers={'X-GitHub-Event':'issues','X-GitHub-Delivery':'delivery-1','X-Hub-Signature-256':'sha256='+hmac.new(secret.encode(),raw,hashlib.sha256).hexdigest()}
        with self.assertRaises(DomainError):self.hub.github_webhook({**headers,'X-Hub-Signature-256':'bad'},raw,secret)
        self.assertFalse(self.hub.github_webhook(headers,raw,secret)['duplicate']);self.assertTrue(self.hub.github_webhook(headers,raw,secret)['duplicate'])
        self.assertEqual(len(self.hub.github_inbox(self.integrator,'P')),1)
        self.assertEqual(self.hub.github_consume(self.integrator,{'project_id':'P','delivery_id':'delivery-1'})['count'],1)
        self.assertEqual(self.hub.github_inbox(self.integrator,'P'),[])
        with self.assertRaises(DomainError):self.hub.github_consume(self.integrator,{'project_id':'P','delivery_id':'delivery-1'})

if __name__=='__main__':unittest.main()
