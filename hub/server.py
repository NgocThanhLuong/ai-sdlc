"""Loopback HTTP gateway; deploy behind a TLS reverse proxy for a team pilot."""
import argparse
from functools import partial
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
from urllib.parse import urlsplit, parse_qs

from .service import Hub, KINDS
from .store import DomainError
from .security import RateLimiter, IntrospectionIdentity, secret

ROOT = Path(__file__).resolve().parents[1]


class Handler(BaseHTTPRequestHandler):
    server_version = 'AI-SDLC-Hub/0.3'

    def __init__(self, *args, hub, **kwargs):
        self.hub = hub
        super().__init__(*args, **kwargs)

    def log_message(self, format, *args):
        # Do not log query strings, request bodies or bearer credentials.
        pass

    def respond(self, code, value, content_type='application/json; charset=utf-8'):
        body = value if isinstance(value, bytes) else json.dumps(value, ensure_ascii=False).encode()
        self.send_response(code)
        self.send_header('Content-Type', content_type)
        self.send_header('Content-Length', str(len(body)))
        self.send_header('Cache-Control', 'no-store')
        self.send_header('X-Content-Type-Options', 'nosniff')
        self.send_header('X-Frame-Options', 'DENY')
        self.send_header('Content-Security-Policy', "default-src 'self'; script-src 'self'; style-src 'self'; object-src 'none'; frame-ancestors 'none'; base-uri 'none'")
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        self.handle_request(False)

    def do_POST(self):
        self.handle_request(True)

    def handle_request(self, write):
        try:
            limiter = getattr(self.hub, 'rate_limiter', None)
            if limiter:
                limiter.check(self.client_address[0])
            url = urlsplit(self.path)
            static = {'/': ('index.html','text/html; charset=utf-8'),
                '/app.js': ('app.js','text/javascript; charset=utf-8'),
                '/style.css': ('style.css','text/css; charset=utf-8')}
            if not write and url.path in static:
                name, mime = static[url.path]
                return self.respond(200, (ROOT/'hub/static'/name).read_bytes(), mime)
            if not write and url.path == '/healthz':
                return self.respond(200, {'status':'ok'})
            if write and url.path=='/api/webhooks/github':
                size=int(self.headers.get('Content-Length','0'))
                if not 1<=size<=1024*1024:raise DomainError('Webhook body vượt giới hạn.',413)
                return self.respond(200,self.hub.github_webhook(self.headers,self.rfile.read(size),os.environ.get('AI_SDLC_GITHUB_WEBHOOK_SECRET','')))
            origin = self.headers.get('Origin')
            if origin and urlsplit(origin).netloc != self.headers.get('Host'):
                raise DomainError('Cross-origin request bị từ chối.',403)
            auth = self.headers.get('Authorization','')
            if self.hub.require_identity and self.headers.get('X-Forwarded-Access-Token'):
                auth = 'Bearer ' + self.headers['X-Forwarded-Access-Token']
            if not auth.startswith('Bearer ') or len(auth) > 8200:
                raise DomainError('Cần bearer credential.',401)
            actor = self.hub.authenticate(auth[7:])
            parts = [p for p in url.path.split('/') if p]
            if not parts or parts[0] != 'api':
                raise DomainError('Endpoint không tồn tại.',404)
            data = {}
            if write:
                if self.headers.get('Content-Type','').split(';')[0] != 'application/json':
                    raise DomainError('Cần Content-Type application/json.',415)
                try:
                    size = int(self.headers.get('Content-Length','0'))
                except ValueError:
                    raise DomainError('Content-Length không hợp lệ.',400)
                if not 1 <= size <= 1024*1024:
                    raise DomainError('Request body vượt giới hạn.',413)
                try:
                    data = json.loads(self.rfile.read(size))
                except (ValueError,UnicodeDecodeError):
                    raise DomainError('JSON không hợp lệ.',400)
                if not isinstance(data,dict):
                    raise DomainError('JSON body phải là object.',400)
            query = parse_qs(url.query)
            if parts==['api','me'] and not write:
                result=actor
            elif parts==['api','catalog'] and not write:
                result={'processes':self.hub.processes,'roles':self.hub.roles,'catalog':self.hub.catalog,'skills':self.hub.skills,'tools':self.hub.tools,'baseline_hash':self.hub.baseline_hash,
                        'runtime_controls':{'require_sandbox':self.hub.require_identity,'enforce_model_budget':self.hub.require_identity}}
            elif parts==['api','search'] and not write:
                result=self.hub.search(actor,query.get('project',[''])[0],query.get('q',[''])[0],query.get('approved',['true'])[0]!='false',int(query.get('limit',['20'])[0]))
            elif parts==['api','retrieve'] and write:
                result=self.hub.retrieve(actor,data)
            elif parts==['api','contracts','export'] and not write:
                result=self.hub.export_contract(actor,query.get('artifact',[None])[0])
            elif parts==['api','maintenance','discover'] and write:
                result=self.hub.discover_maintenance(actor,data)
            elif parts==['api','budgets','reserve'] and write:
                result=self.hub.reserve_budget(actor,data)
            elif parts==['api','budgets','settle'] and write:
                result=self.hub.settle_budget(actor,data)
            elif parts==['api','integrations','github','ci'] and write:
                result=self.hub.ci_refresh(actor,data)
            elif parts==['api','integrations','github','pr'] and write:
                result=self.hub.github_pr(actor,data)
            elif parts==['api','integrations','github','reconcile-pr'] and write:
                result=self.hub.github_pr(actor,data,reconcile=True)
            elif parts==['api','audit','integrity'] and not write:
                self.hub.authorize(actor,'*',{'admin'})
                with self.hub.store.connect() as db:
                    result=self.hub.store.verify_chain(db,secret('AI_SDLC_AUDIT_KEY'),query.get('head',[None])[0])
            elif len(parts)==4 and parts[1]=='incidents' and parts[3]=='trace' and not write:
                result=self.hub.operations_trace(actor,parts[2])
            elif len(parts)==4 and parts[1]=='role_runs' and parts[3]=='context' and not write:
                result=self.hub.role_context(actor,parts[2])
            elif parts==['api','credentials'] and write:
                result=self.hub.credential(actor,data)
            elif parts==['api','credentials','revoke'] and write:
                result=self.hub.revoke(actor,data)
            elif parts==['api','integrations','github','sync'] and write:
                result=self.hub.github_import(actor,data)
            elif parts==['api','integrations','github','consume'] and write:
                result=self.hub.github_consume(actor,data)
            elif parts==['api','integrations','github','inbox'] and not write:
                result=self.hub.github_inbox(actor,query.get('project',[''])[0])
            elif parts==['api','audit'] and not write:
                result=self.hub.audit(actor,query.get('project',[''])[0],query.get('entity',[None])[0])
            elif parts==['api','maintenance','tick'] and write:
                result=self.hub.tick(actor,data.get('project_id',''))
            elif len(parts)==2 and parts[1] in KINDS+('projects',):
                if write:
                    result=self.hub.create_project(actor,data) if parts[1]=='projects' else self.hub.create(actor,parts[1],data)
                else:
                    result=self.hub.list(actor,parts[1],query.get('project',[None])[0])
            elif len(parts)==3 and not write and parts[1] in KINDS+('projects',):
                result=self.hub.get(actor,parts[1],parts[2])
            elif len(parts)==4 and parts[1] in KINDS and parts[3]=='history' and not write:
                rev=query.get('revision',[None])[0]
                result=self.hub.history(actor,parts[1],parts[2],int(rev) if rev else None)
            elif len(parts)==4 and parts[1]=='tasks' and not write and parts[3] in {'trace','context'}:
                result=(self.hub.trace if parts[3]=='trace' else self.hub.context)(actor,parts[2])
            elif len(parts)==4 and write and parts[1] in KINDS:
                result=self.hub.action(actor,parts[1],parts[2],parts[3],data)
            else:
                raise DomainError('Endpoint không tồn tại.',404)
            self.respond(200,result)
        except DomainError as exc:
            self.respond(exc.status,{'error':str(exc)})
        except (TypeError,KeyError,ValueError) as exc:
            self.respond(422,{'error':'Dữ liệu đầu vào không đúng schema.'})
        except Exception:
            self.respond(500,{'error':'Không thể thực hiện thao tác. Kiểm tra trạng thái dịch vụ.'})


def make_server(hub, host='127.0.0.1', port=8080):
    return ThreadingHTTPServer((host,port),partial(Handler,hub=hub))


def main():
    parser=argparse.ArgumentParser(description='AI SDLC Hub')
    parser.add_argument('--host',default='127.0.0.1')
    parser.add_argument('--port',type=int,default=8080)
    parser.add_argument('--database',default='.hub/hub.sqlite3')
    args=parser.parse_args()
    identity_path=os.environ.get('AI_SDLC_IDENTITY_CONFIG')
    identity=IntrospectionIdentity(json.loads(Path(identity_path).read_text()),secret('AI_SDLC_IDP_CLIENT_SECRET')) if identity_path else None
    require_identity=os.environ.get('AI_SDLC_REQUIRE_IDENTITY')=='true'
    token=secret('AI_SDLC_ADMIN_TOKEN')
    if require_identity and not token:
        import secrets
        token=secrets.token_urlsafe(32)
    if len(token)<24:
        parser.error('Thiết lập AI_SDLC_ADMIN_TOKEN ít nhất 24 ký tự.')
    policy_path=os.environ.get('AI_SDLC_INTEGRATION_POLICY')
    policy=json.loads(Path(policy_path).read_text()) if policy_path else {}
    if require_identity:
        for name in ('AI_SDLC_AUDIT_KEY','AI_SDLC_EVIDENCE_KEY'):
            if len(secret(name))<32:parser.error(name+' requires a mounted signing key of at least 32 characters.')
        if not policy:parser.error('Production requires a project integration policy.')
    hub=Hub(secret('AI_SDLC_DATABASE_URL',args.database),ROOT,token,identity,require_identity,policy)
    hub.rate_limiter=RateLimiter(limit=int(os.environ.get('AI_SDLC_REQUESTS_PER_MINUTE','600')))
    with make_server(hub,args.host,args.port) as server:
        print('AI SDLC Hub: http://'+args.host+':'+str(args.port),flush=True)
        try:
            server.serve_forever()
        except KeyboardInterrupt:
            pass


if __name__=='__main__':
    main()
