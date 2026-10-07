"""Read-only Hub preview over the real API with isolated, synthetic records.
No model, GitHub write, production deployment or shared database is used.
"""
import argparse
from functools import partial
from http.server import ThreadingHTTPServer
import secrets
from tempfile import TemporaryDirectory

from .server import Handler, ROOT
from .service import Hub
from .store import DomainError

PROJECT = 'DEMO-PAYMENTS'
PUBLIC_VIEW_TOKEN = 'public-synthetic-demo-view'


class DemoHub(Hub):
    def authenticate(self, token):
        if token == PUBLIC_VIEW_TOKEN:
            return {'subject': 'Demo viewer', 'role': 'observer', 'project_id': PROJECT}
        raise DomainError('Demo chỉ có quyền xem dữ liệu mẫu.', 401)


def seed(hub):
    admin = {'subject': 'DEMO-SEED', 'role': 'admin', 'project_id': '*'}
    reviewer = {'subject': 'DEMO-REVIEWER', 'role': 'reviewer', 'project_id': PROJECT}
    hub.create_project(admin, {'id': PROJECT, 'name': 'Payments Platform · DEMO',
        'repository': 'https://github.com/NgocThanhLuong/ai-sdlc', 'profiles': ['java-spring']})
    artifacts = [
        ('DEMO-REQ-001', 'requirement', 'Thanh toán an toàn khi retry',
         'Mẫu minh họa: cùng idempotency key và payload trả lại cùng transaction ID; concurrent requests không tạo duplicate charge.', []),
        ('DEMO-ADR-001', 'adr', 'Idempotency và retry boundary',
         'Mẫu minh họa: xử lý idempotency atomically tại transaction boundary. Retry có giới hạn, chỉ cho lỗi transient và operation an toàn.', []),
        ('DEMO-API-001', 'contract', 'Payment API contract — Draft',
         'Mẫu minh họa: contract đang chờ xác nhận error behavior khi cùng key được dùng với payload khác.', ['HTTP status và error code cần API owner xác nhận']),
        ('DEMO-RUNBOOK-001', 'runbook', 'Điều tra duplicate payment',
         'Mẫu minh họa: xác định release/environment/trace trước khi lập hypotheses; không replay giao dịch thật trong demo.', []),
    ]
    for key, typ, title, content, unknowns in artifacts:
        record = hub.create(admin, 'artifacts', {'id': key, 'project_id': PROJECT,
            'type': typ, 'title': title, 'content': {'description': content}, 'unknowns': unknowns})
        if key in {'DEMO-REQ-001', 'DEMO-ADR-001'}:
            hub.action(reviewer, 'artifacts', key, 'approve', {
                'expected_revision': record['revision'],
                'reason': 'Synthetic demo seed; không phải approval của dự án thực tế.'})
    ids = ['DEMO-REQ-001', 'DEMO-ADR-001']
    for key, name, specialty in [('DEMO-DEV-AI', 'Developer-AI', 'Developer-AI'),
            ('DEMO-BA-AI', 'Business assistant', 'BA-AI'), ('DEMO-SA-AI', 'Architecture assistant', 'SA-AI'), ('DEMO-QA-AI', 'Quality assistant', 'QA-AI')]:
        member = hub.create(admin, 'members', {'id': key, 'project_id': PROJECT,
            'name': name, 'role': 'agent', 'specialty': specialty})
        if key == 'DEMO-DEV-AI':
            hub.action(reviewer, 'members', key, 'onboard', {'expected_revision': member['revision'],
                'artifact_ids': ids, 'capabilities': ['read_context', 'edit_scoped_files', 'unit', 'build'],
                'evidence_refs': ['synthetic-demo:readiness-not-live-evaluation']})
    for key, title, typ in [('DEMO-BUG-204', 'Ngăn duplicate charge khi retry', 'bugfix'),
            ('DEMO-ENH-205', 'Bổ sung trạng thái UI cho payment retry', 'enhance'),
            ('DEMO-CR-206', 'Đánh giá thay đổi payment error contract', 'cr')]:
        hub.create(admin, 'tasks', {'id': key, 'project_id': PROJECT, 'title': title,
            'type': typ, 'commit': 'a' * 40, 'artifact_ids': ids})
    agent = {'subject': 'DEMO-DEV-AI', 'role': 'agent', 'project_id': PROJECT}
    task = hub.get(admin, 'tasks', 'DEMO-BUG-204')
    claim = hub.action(agent, 'tasks', task['id'], 'claim', {'expected_revision': task['revision']})
    hub.action(agent, 'tasks', task['id'], 'block', {'expected_revision': claim['revision'],
        'lease_token': claim['lease_token'],
        'reason': 'Mẫu Blocked: cần reproduction và xác nhận xử lý payload conflict. Chưa chạy model hoặc implementation.'})
    for key, title, risk in [('DEMO-DEBT-011', 'Concurrency regression cho payment', 'High'),
            ('DEMO-DEBT-012', 'Liên kết runbook với release registry', 'Medium')]:
        hub.create(admin, 'debt', {'id': key, 'project_id': PROJECT, 'title': title,
            'risk': risk, 'owner': 'Payments team — demo',
            'acceptance': 'Mẫu acceptance: có remediation task, verification evidence và independent acceptance.',
            'source_refs': ['synthetic-demo:finding-not-live-audit']})
    hub.create(admin, 'schedules', {'id': 'DEMO-MAINT-001', 'project_id': PROJECT,
        'title': 'Review docs drift và debt backlog', 'artifact_ids': ids,
        'commit': 'a' * 40, 'interval_seconds': 86400})
    for role in ['BA-AI','SA-AI','QA-AI']:
        hub.create(admin, 'role_runs', {'id':'DEMO-'+role+'-RUN','project_id':PROJECT,
            'title':role+' · Draft handoff workflow','role':role,'commit':'a'*40,'artifact_ids':ids})
    hub.create(admin,'budgets',{'id':'DEMO-BUDGET','project_id':PROJECT,'limit_tokens':10000000})
    return hub


DEMO_JS = r"""'use strict';
(async () => {
  state.token = 'public-synthetic-demo-view';
  state.actor = await api('me'); state.catalog = await api('catalog');
  const banner = document.createElement('div'); banner.className='notice demo-banner';
  banner.textContent='DEMO · Dữ liệu mô phỏng · Chỉ xem. Chưa chạy model hoặc deploy. Approval, commit và evidence mẫu không dùng cho dự án thật.';
  document.querySelector('header').after(banner);
  document.querySelector('#login').hidden=true;
  const allowed=new Set(['task','artifact','back','view-members','human-context','role-detail','incident-detail','search']);
  function decorate(){document.querySelectorAll('[data-action]').forEach(button=>{
    if(!allowed.has(button.dataset.action) && !button.disabled){button.disabled=true;button.title='Demo chỉ có quyền xem';}
  });}
  new MutationObserver(decorate).observe(document.querySelector('#content'),{childList:true,subtree:true});
  await load(); decorate();
})().catch(error=>toast(error.message));
"""
DEMO_CSS = '.demo-banner{margin:18px 36px 0} @media(max-width:700px){.demo-banner{margin:14px 18px 0}}'


class DemoHandler(Handler):
    def handle_request(self, write):
        if write:
            return self.respond(403, {'error': 'Demo chỉ xem; không thực thi mutation hoặc webhook.'})
        if self.path == '/':
            html = (ROOT / 'hub/static/index.html').read_text().replace('</head>',
                '<link rel="stylesheet" href="/demo.css"><script src="/demo.js" defer></script></head>')
            html=html.replace('<body>','<body data-demo="true">')
            return self.respond(200, html.encode(), 'text/html; charset=utf-8')
        if self.path in {'/demo.js', '/demo.css'}:
            js = self.path == '/demo.js'
            return self.respond(200, (DEMO_JS if js else DEMO_CSS).encode(),
                'text/javascript; charset=utf-8' if js else 'text/css; charset=utf-8')
        return super().handle_request(write)


def demo_server(hub, host='127.0.0.1', port=8080):
    return ThreadingHTTPServer((host, port), partial(DemoHandler, hub=hub))


def main():
    parser = argparse.ArgumentParser(description='Read-only AI SDLC Hub demo with synthetic data')
    parser.add_argument('--host', default='127.0.0.1')
    parser.add_argument('--port', type=int, default=8080)
    args = parser.parse_args()
    with TemporaryDirectory(prefix='ai-sdlc-demo-') as tmp:
        hub = seed(DemoHub(tmp + '/demo.sqlite3', ROOT, secrets.token_urlsafe(32)))
        with demo_server(hub, args.host, args.port) as server:
            print(f'AI SDLC Hub DEMO: http://{args.host}:{server.server_port}', flush=True)
            try:
                server.serve_forever()
            except KeyboardInterrupt:
                pass


if __name__ == '__main__':
    main()
