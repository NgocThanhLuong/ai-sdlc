"""Verify the demo boundary through the same HTTP gateway used by the console."""
import json
from pathlib import Path
import tempfile
import threading
import unittest
import urllib.error
import urllib.request

from hub.demo import DemoHub, PUBLIC_VIEW_TOKEN, PROJECT, demo_server, seed
from hub.service import Hub
from hub.store import DomainError

ROOT = Path(__file__).resolve().parents[1]


class DemoTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.hub = seed(DemoHub(Path(self.temp.name) / 'demo.sqlite3', ROOT,
                                'test-internal-credential-24-characters'))
        self.server = demo_server(self.hub, port=0)
        self.thread = threading.Thread(target=self.server.serve_forever, daemon=True)
        self.thread.start()
        self.url = 'http://127.0.0.1:' + str(self.server.server_port)

    def tearDown(self):
        self.server.shutdown()
        self.server.server_close()
        self.thread.join()
        self.temp.cleanup()

    def request(self, path, data=None, token=PUBLIC_VIEW_TOKEN):
        request = urllib.request.Request(self.url + path,
            data=None if data is None else json.dumps(data).encode(),
            headers={'Authorization': 'Bearer ' + token, 'Content-Type': 'application/json'})
        try:
            with urllib.request.urlopen(request, timeout=3) as response:
                return response.status, response.read()
        except urllib.error.HTTPError as error:
            return error.code, error.read()

    def test_real_context_api_and_console_bootstrap(self):
        status, body = self.request('/api/tasks/DEMO-BUG-204/context')
        self.assertEqual(status, 200)
        context = json.loads(body)
        self.assertIn('human', context)
        self.assertIn('AI', context)
        status, html = self.request('/')
        self.assertEqual(status, 200)
        self.assertIn(b'/demo.js', html)
        self.assertEqual(self.request('/demo.js')[0], 200)
        self.assertEqual(self.request('/demo.css')[0], 200)

    def test_every_write_including_webhook_is_denied(self):
        before = self.hub.list(self.hub.authenticate(PUBLIC_VIEW_TOKEN), 'tasks', PROJECT)
        for path in ['/api/tasks', '/api/tasks/DEMO-BUG-204/claim',
                     '/api/credentials', '/api/webhooks/github', '/api/maintenance/tick']:
            with self.subTest(path=path):
                self.assertEqual(self.request(path, {'project_id': PROJECT})[0], 403)
        after = self.hub.list(self.hub.authenticate(PUBLIC_VIEW_TOKEN), 'tasks', PROJECT)
        self.assertEqual(before, after)

    def test_public_demo_identity_cannot_authenticate_operational_hub(self):
        operational = Hub(Path(self.temp.name) / 'operational.sqlite3', ROOT,
                          'different-internal-credential-24-characters')
        with self.assertRaises(DomainError):
            operational.authenticate(PUBLIC_VIEW_TOKEN)
        self.assertEqual(self.request('/api/me', token='invalid')[0], 401)
        self.assertEqual(json.loads(self.request('/api/me')[1])['role'], 'observer')

    def test_synthetic_seed_has_no_pass_evidence_or_releases(self):
        actor = self.hub.authenticate(PUBLIC_VIEW_TOKEN)
        tasks = self.hub.list(actor, 'tasks', PROJECT)
        self.assertEqual(len(tasks), 3)
        self.assertEqual({task['status'] for task in tasks}, {'Ready', 'Blocked'})
        self.assertTrue(all(task['steps'] == {} for task in tasks))
        self.assertEqual(self.hub.list(actor, 'releases', PROJECT), [])
        self.assertEqual(self.hub.list(actor, 'incidents', PROJECT), [])
