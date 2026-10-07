"""Authoritative SDLC transitions. All mutations are serialized transactions."""
import hashlib
import hmac
import json
from pathlib import Path
import re
import secrets
import time

from .store import open_store, DomainError, digest
from .platform import PlatformMixin, EXTENSION_KINDS
from .integrations import IntegrationMixin

KINDS = ('artifacts', 'members', 'tasks', 'debt', 'releases', 'incidents', 'schedules') + EXTENSION_KINDS
ROLES = {'admin', 'reviewer', 'developer', 'agent', 'runner', 'release','integrator'}
ARTIFACT_TYPES = {'requirement', 'adr', 'contract', 'memory', 'runbook', 'design'}
DEBT_TRANSITIONS = {'Detected': {'Triaged', 'Deferred', 'AcceptedRisk'},
    'Triaged': {'Planned', 'Deferred', 'AcceptedRisk'}, 'Planned': {'Remediating'},
    'Remediating': {'Verifying', 'Blocked'}, 'Blocked': {'Remediating'},
    'Verifying': {'Reviewed', 'Remediating'}, 'Reviewed': {'Closed', 'Remediating'},
    'Deferred': {'Triaged'}, 'AcceptedRisk': {'Triaged'}, 'Closed': set()}


def required(data, key):
    value = data.get(key)
    if not isinstance(value, str) or not value.strip():
        raise DomainError('Thiếu trường '+key+'.')
    if len(value) > 20000:
        raise DomainError('Trường '+key+' vượt giới hạn.')
    return value.strip()


def identifier(data, key='id'):
    value = required(data, key)
    if not re.fullmatch(r'[A-Za-z0-9][A-Za-z0-9_.-]{0,95}', value):
        raise DomainError('ID không hợp lệ.')
    return value


def commit_value(data):
    value = required(data, 'commit')
    if not re.fullmatch(r'[0-9a-f]{40}', value):
        raise DomainError('Commit phải là Git SHA đầy đủ gồm 40 ký tự.')
    return value


def refs(data, key='evidence_refs'):
    value = data.get(key)
    if not isinstance(value, list) or not value or any(
            not isinstance(v, str) or not v.strip() or len(v) > 2048 for v in value):
        raise DomainError('Cần evidence references hợp lệ.')
    return value


def human_content(value, depth=0):
    """Readable projection of canonical content; no independently maintained facts."""
    labels={'description':'Mô tả','rules':'Quy tắc','acceptance_criteria':'Tiêu chí nghiệm thu',
            'constraints':'Ràng buộc','references':'Tham chiếu','errors':'Hành vi lỗi',
            'decision':'Quyết định','rationale':'Cơ sở quyết định','consequences':'Hệ quả'}
    if isinstance(value,dict):
        lines=[]
        for key,item in value.items():
            label=labels.get(key,key.replace('_',' '))
            if isinstance(item,(dict,list)):
                lines.append('  '*depth+'- '+label+':')
                lines.extend(human_content(item,depth+1))
            else:
                lines.append('  '*depth+'- '+label+': '+str(item))
        return lines
    if isinstance(value,list):
        lines=[]
        for item in value:
            if isinstance(item,(dict,list)):
                lines.extend(human_content(item,depth))
                lines.append('')
            else:lines.append('  '*depth+'- '+str(item))
        return lines
    return ['  '*depth+str(value)]


class Hub(PlatformMixin, IntegrationMixin):
    def __init__(self, database, root, admin_token, identity=None, require_identity=False, integration_policy=None):
        if len(admin_token) < 24:
            raise ValueError('Admin token phải có ít nhất 24 ký tự.')
        self.store = open_store(database)
        self.identity = identity
        from .security import RateLimiter
        self.rate_limiter = RateLimiter(limit=600)
        self.integration_policy = integration_policy or {}
        self.require_identity = require_identity
        if require_identity and identity is None:
            raise ValueError('Production identity configuration required')
        self.root = Path(root)
        self.admin_hash = hashlib.sha256(admin_token.encode()).hexdigest()
        self.processes = json.loads((self.root/'.ai-sdlc/processes.json').read_text())
        self.catalog = json.loads((self.root/'.ai-sdlc/catalog.json').read_text())
        self.workflows = json.loads((self.root/'.ai-sdlc/workflows.json').read_text())
        self.skills = self.workflows['skills']
        self.tools=json.loads((self.root/'.ai-sdlc/tools.json').read_text())
        self.roles=json.loads((self.root/'.ai-sdlc/roles.json').read_text())
        self.skill_contracts=[{**skill,'body':(self.root/skill['relative_path']).read_text()} for skill in self.skills]
        self.baseline_hash=digest({'processes':self.processes,'catalog':self.catalog,'skills':self.skill_contracts,'tools':self.tools,'roles':self.roles,'workflow_definitions':self.workflows})
        self._validate_processes()
        self._validate_roles()

    def _validate_roles(self):
        if {r['id'] for r in self.roles['roles']} != {'BA-AI','SA-AI','QA-AI'} or len(self.roles['roles'])!=3:
            raise ValueError('Unique BA-AI/SA-AI/QA-AI contracts required')
        for role in self.roles['roles']:
            if not role['workflow'].endswith('-AI') or role['human_workflow']!=role['workflow'].removesuffix('-AI'):
                raise ValueError('Role human/AI workflow naming mismatch')
            done=set()
            for step in role['steps']:
                if step['id'] in done or not set(step['depends_on']).issubset(done) or step['kind'] not in {'artifact','command'}:
                    raise ValueError('Invalid role workflow dependencies/kind')
                if step['kind']=='artifact' and 'unknowns' not in step['required_outputs']:
                    raise ValueError('Role artifact must preserve unknowns')
                done.add(step['id'])
            if role['steps'][-1]['id']!='handoff': raise ValueError('Role workflow must end in handoff')

    def _validate_processes(self):
        ids = set()
        for p in self.processes['processes']:
            if p['id'] in ids:
                raise ValueError('Duplicate process ID')
            ids.add(p['id'])
            steps = p['steps']; done = set()
            for s in steps:
                if s['id'] in done or not set(s['depends_on']).issubset(done):
                    raise ValueError('Invalid process dependencies')
                if s['kind'] not in {'artifact', 'command', 'review'}:
                    raise ValueError('Invalid process step kind')
                done.add(s['id'])
            if p['actor_adapters']['ai'] != p['id']+'-AI':
                raise ValueError('AI adapter must reference the shared process')

    def authenticate(self, token):
        if self.require_identity:
            return self.identity.authenticate(token)
        hashed = hashlib.sha256(token.encode()).hexdigest()
        if hmac.compare_digest(hashed, self.admin_hash):
            return {'subject': 'administrator', 'role': 'admin', 'project_id': '*'}
        with self.store.connect() as db:
            row = db.execute('SELECT subject,role,project_id FROM credentials WHERE token_hash=?',
                             (hashed,)).fetchone()
        if not row:
            if self.identity:
                return self.identity.authenticate(token)
            raise DomainError('Thông tin đăng nhập không hợp lệ.', 401)
        return dict(row)

    @staticmethod
    def authorize(actor, project, roles=None):
        if actor['project_id'] not in {'*', project}:
            raise DomainError('Không có quyền truy cập dự án.', 403)
        if roles and actor['role'] not in set(roles) | {'admin'}:
            raise DomainError('Role không có quyền thực hiện thao tác.', 403)

    def credential(self, actor, data):
        project = identifier(data, 'project_id')
        self.authorize(actor, project, {'admin'})
        role = required(data, 'role')
        if role not in ROLES-{'admin'}:
            raise DomainError('Role không hợp lệ.')
        subject = identifier(data, 'subject')
        with self.store.transaction() as db:
            self.store.get(db, 'projects', project)
            if role in {'agent', 'developer'}:
                member = self.store.get(db, 'members', subject)
                if member['project_id'] != project or member['role'] != role:
                    raise DomainError('Member và credential không cùng role/project.')
            token = secrets.token_urlsafe(32)
            db.execute('INSERT INTO credentials VALUES(?,?,?,?)',
                       (hashlib.sha256(token.encode()).hexdigest(), subject, role, project))
            self.store.event(db, project, subject, actor['subject'], 'credential-issued', {'role': role})
        return {'token': token, 'subject': subject, 'role': role, 'project_id': project}

    def revoke(self, actor, data):
        project = identifier(data, 'project_id')
        self.authorize(actor, project, {'admin'})
        subject = identifier(data, 'subject')
        with self.store.transaction() as db:
            db.execute('DELETE FROM credentials WHERE subject=? AND project_id=?', (subject, project))
            self.store.event(db, project, subject, actor['subject'], 'credentials-revoked', {})
        return {'revoked': subject}

    def list(self, actor, kind, project=None):
        if kind not in KINDS+('projects',):
            raise DomainError('Loại dữ liệu không hợp lệ.', 404)
        if project:
            self.authorize(actor, project)
        if not project and actor['role'] != 'admin':
            project = actor['project_id']
        with self.store.connect() as db:
            items = self.store.list(db, kind, project)
        return [self.public(item) for item in items]

    @staticmethod
    def public(item):
        value=json.loads(json.dumps(item))
        value.pop('lease_hash',None)
        if value.get('inflight'):
            value['inflight'].pop('verification_hash',None)
        return value

    def get(self, actor, kind, key):
        with self.store.connect() as db:
            item = self.store.get(db, kind, key)
        self.authorize(actor, item['project_id'])
        if kind == 'role_runs':
            with self.store.connect() as db:
                item['stale'] = self.role_stale(db, item)
        return self.public(item)

    def create_project(self, actor, data):
        self.authorize(actor, '*', {'admin'})
        pid = identifier(data)
        environments = data.get('environments', ['DEV', 'STAGING', 'PROD'])
        if not isinstance(environments, list) or len(environments) < 2 or environments[-1] != 'PROD' or (
            len(environments) != len(set(environments))) or any(
                not isinstance(e, str) or not re.fullmatch('[A-Z][A-Z0-9_-]{0,31}', e) for e in environments):
            raise DomainError('Environment sequence không hợp lệ; đích cuối phải là PROD.')
        profiles = data.get('profiles', ['java-spring'])
        valid = {p['id'] for p in self.catalog['profiles']}
        if not isinstance(profiles, list) or not profiles or not set(profiles).issubset(valid):
            raise DomainError('Stack profile không hợp lệ.')
        item = {'id': pid, 'project_id': pid, 'name': required(data, 'name'),
            'repository': data.get('repository', ''), 'profiles': profiles, 'environments': environments,
            'required_commands': ['unit', 'build', 'security'], 'created_at': time.time()}
        with self.store.transaction() as db:
            if any(p['id'] == pid for p in self.store.list(db, 'projects')):
                raise DomainError('Project đã tồn tại.', 409)
            item = self.store.save(db, 'projects', item)
            self.store.event(db, pid, pid, actor['subject'], 'project-created', {})
        return item

    def create(self, actor, kind, data):
        project = identifier(data, 'project_id')
        self.authorize(actor, project, {'developer', 'agent', 'reviewer', 'release', 'integrator', 'runner'} if kind in EXTENSION_KINDS else {'developer', 'agent', 'reviewer', 'release'} if kind != 'members'
                       else {'admin'})
        key = identifier(data)
        with self.store.transaction() as db:
            self.store.get(db, 'projects', project)
            if any(i['id'] == key for i in self.store.list(db, kind)):
                raise DomainError('ID đã tồn tại.', 409)
            if kind in EXTENSION_KINDS:
                item = self.create_extension(db, actor, kind, data)
            elif kind == 'artifacts':
                typ = required(data, 'type')
                if typ not in ARTIFACT_TYPES:
                    raise DomainError('Artifact type không hợp lệ.')
                item = {'id': key, 'project_id': project, 'type': typ,
                    'title': required(data, 'title'), 'owner': actor['subject'], 'versions': []}
                item['versions'] = [self.artifact_version(data, 1, actor['subject'])]
            elif kind == 'members':
                role = required(data, 'role')
                if role not in {'agent', 'developer'}:
                    raise DomainError('Member role phải là agent hoặc developer.')
                item = {'id': key, 'project_id': project, 'name': required(data, 'name'),
                    'role': role, 'specialty': data.get('specialty', 'Developer-AI' if role == 'agent' else 'Developer'),
                    'status': 'PendingOnboarding', 'owner': actor['subject'], 'readiness': None}
            elif kind == 'tasks':
                item = self.new_task(db, actor, data)
            elif kind == 'debt':
                item = {'id': key, 'project_id': project, 'title': required(data, 'title'),
                    'risk': required(data, 'risk'), 'owner': required(data, 'owner'),
                    'acceptance': required(data, 'acceptance'), 'source_refs': refs(data, 'source_refs'),
                    'status': 'Detected', 'task_id': None, 'closure_evidence': []}
            elif kind == 'releases':
                self.authorize(actor, project, {'release'})
                task = self.store.get(db, 'tasks', identifier(data, 'task_id'))
                if task['project_id'] != project or task['status'] != 'Accepted' or self.stale(db, task):
                    raise DomainError('Release cần task accepted với context còn hiệu lực.')
                self.ci_required(db,task)
                code = commit_value(data)
                if code != task['commit']:
                    raise DomainError('Release commit khác accepted task.')
                artifact_digest = required(data, 'artifact_digest')
                if not re.fullmatch('sha256:[a-f0-9]{64}', artifact_digest):
                    raise DomainError('Artifact digest cần sha256 đầy đủ.')
                p = self.store.get(db, 'projects', project)
                item = {'id': key, 'project_id': project, 'task_id': task['id'], 'commit': code,
                    'task_revision':task['revision'], 'artifact_digest': artifact_digest, 'config_refs': refs(data, 'config_refs'),
                    'migration_refs': data.get('migration_refs', []), 'recovery': required(data, 'recovery'),
                    'environment': p['environments'][0], 'promotions': [{'environment': p['environments'][0],
                    'evidence_refs': refs(data), 'actor': actor['subject'], 'at': time.time()}]}
            elif kind == 'incidents':
                release = self.store.get(db, 'releases', identifier(data, 'release_id'))
                if release['project_id'] != project:
                    raise DomainError('Release không thuộc project.')
                if data.get('environment') not in {p['environment'] for p in release['promotions']}:
                    raise DomainError('Incident environment chưa được release tới.')
                item = {'id': key, 'project_id': project, 'release_id': release['id'],
                    'title': required(data, 'title'), 'trace_id': data.get('trace_id', ''),
                    'environment': required(data, 'environment'), 'evidence_refs': refs(data),
                    'status': 'Investigating', 'hypotheses': data.get('hypotheses', [])}
            elif kind == 'schedules':
                self.authorize(actor, project, {'admin'})
                interval = data.get('interval_seconds')
                if type(interval) is not int or not 60 <= interval <= 2592000:
                    raise DomainError('Interval phải từ 60 giây đến 30 ngày.')
                self.snapshot(db, project, data.get('artifact_ids'))
                item = {'id': key, 'project_id': project, 'title': required(data, 'title'),
                    'artifact_ids': data['artifact_ids'], 'commit': commit_value(data),
                    'interval_seconds': interval, 'next_due': time.time(), 'enabled': True}
            else:
                raise DomainError('Loại dữ liệu không hợp lệ.', 404)
            item = self.store.save(db, kind, item)
            self.store.event(db, project, key, actor['subject'], kind+'-created', {'revision': item['revision']})
            return self.public(item)

    @staticmethod
    def artifact_version(data, revision, author):
        content = data.get('content')
        if not isinstance(content, dict) or not content:
            raise DomainError('Content phải là object có cấu trúc.')
        if content.get('schema')=='ai-sdlc-domain/1':
            from .contracts import validate_contract
            try: validate_contract(content)
            except ValueError as exc: raise DomainError(str(exc)) from None
        unknowns = data.get('unknowns', [])
        if not isinstance(unknowns, list) or any(not isinstance(u, str) for u in unknowns):
            raise DomainError('Unknowns phải là danh sách chuỗi.')
        return {'version': revision, 'content': content, 'unknowns': unknowns,
                'hash': digest({'content': content, 'unknowns': unknowns}), 'status': 'Draft',
                'author': author, 'created_at': time.time(), 'approval': None}

    def criteria(self,profiles):
        return self.catalog['common']+[c for p in self.catalog['profiles'] if p['id'] in profiles for c in p['criteria']]

    def snapshot(self, db, project, ids):
        if not isinstance(ids, list) or not ids or len(ids) != len(set(ids)):
            raise DomainError('Task cần danh sách artifact IDs duy nhất.')
        items = []
        for key in ids:
            a = self.store.get(db, 'artifacts', key)
            v = a['versions'][-1]
            if a['project_id'] != project:
                raise DomainError('Artifact không thuộc project.', 403)
            if v['status'] != 'Approved' or v['unknowns']:
                raise DomainError('Context chưa được phê duyệt hoặc còn unknowns: '+key, 409)
            items.append({'id': key, 'title': a['title'], 'type': a['type'], **v})
        return {'artifacts': items, 'hash': digest(items)}

    def new_task(self, db, actor, data):
        project = data['project_id']
        kind = required(data, 'type')
        process = next((p for p in self.processes['processes'] if p['task_type'] == kind), None)
        if not process:
            raise DomainError('Task type không hợp lệ.')
        snap = self.snapshot(db, project, data.get('artifact_ids'))
        return {'id': identifier(data), 'project_id': project, 'title': required(data, 'title'),
            'type': kind, 'author': actor['subject'], 'commit': commit_value(data),
            'context': snap, 'process': process, 'process_hash': digest(process),
            'baseline_hash':self.baseline_hash, 'status': 'Ready', 'steps': {}, 'claimant': None, 'lease_hash': None,
            'lease_expires': None, 'inflight': None, 'approval': None, 'created_at': time.time()}

    def stale(self, db, task):
        process = next((p for p in self.processes['processes'] if p['id'] == task['process']['id']), None)
        if task.get('baseline_hash')!=self.baseline_hash or not process or digest(process) != task['process_hash']:
            return True
        for a in task['context']['artifacts']:
            current = self.store.get(db, 'artifacts', a['id'])['versions'][-1]
            if current['version'] != a['version'] or current['hash'] != a['hash'] or current['status'] != 'Approved':
                return True
        return False

    def audit(self, actor, project, entity=None):
        self.authorize(actor, project)
        with self.store.connect() as db:
            return self.store.events(db, project, entity)

    def trace(self, actor, task_id):
        with self.store.connect() as db:
            task = self.store.get(db, 'tasks', task_id)
            project = task['project_id']; self.authorize(actor, project)
            releases = [r for r in self.store.list(db, 'releases', project) if r['task_id'] == task_id]
            release_ids = {r['id'] for r in releases}
            return {'task': self.public(task), 'stale': self.stale(db, task),
                'releases': releases, 'release_task_snapshots': [self.public(self.store.version(db,'tasks',r['task_id'],r['task_revision'])) for r in releases], 'incidents': [i for i in self.store.list(db, 'incidents', project)
                                                  if i['release_id'] in release_ids],
                'debt': [d for d in self.store.list(db, 'debt', project) if d['task_id'] == task_id],
                'events': self.store.events(db, project, task_id)}

    def history(self,actor,kind,key,revision=None):
        with self.store.connect() as db:
            item=self.store.get(db,kind,key)
            self.authorize(actor,item['project_id'])
            if revision is None:
                return self.store.history(db,kind,key)
            return self.public(self.store.version(db,kind,key,revision))

    def context(self, actor, task_id):
        result = self.trace(actor, task_id)
        task = result['task']; project = self.get(actor, 'projects', task['project_id'])
        human = '# '+task['title']+'\n\nTask: '+task_id+' · Commit: '+task['commit']+'\n\nProcess: '+task['process']['id']+' · Context hash: '+task['context']['hash']+'\n\n'
        for a in task['context']['artifacts']:
            human += ('## '+a['id']+' — '+a['title']+'\n\nPhiên bản '+str(a['version'])+' · '+a['status']+' · Source hash: '+a['hash']+'\n\n'+'\n'.join(human_content(a['content']))+'\n\n')
        return {'human': human, 'AI': {'task_id': task_id, 'commit': task['commit'],
            'context': task['context'], 'process': task['process'], 'process_hash': task['process_hash'],
            'profiles': project['profiles'], 'skills': self.skill_contracts,'tools':self.tools,
            'baseline_hash':self.baseline_hash,'review_criteria':self.criteria(project['profiles'])}, 'stale': result['stale']}

    def action(self, actor, kind, key, action, data):
        with self.store.transaction() as db:
            item = self.store.get(db, kind, key)
            project = item['project_id']; self.authorize(actor, project)
            expected = data.get('expected_revision')
            if type(expected) is not int or expected != item['revision']:
                raise DomainError('Revision đã thay đổi. Tải lại trước khi thực hiện.', 409)
            extra = {}
            if kind in EXTENSION_KINDS:
                extra = self.extension_action(db, actor, item, action, data)
            elif kind == 'incidents':
                extra = self.incident_action(db, actor, item, action, data)
            elif kind == 'artifacts':
                if action == 'revise':
                    self.authorize(actor, project, {'agent', 'developer', 'reviewer'})
                    item['versions'].append(self.artifact_version(data, item['versions'][-1]['version']+1, actor['subject']))
                    item['title'] = data.get('title', item['title'])
                    for task in self.store.list(db, 'tasks', project):
                        if any(a['id'] == key for a in task['context']['artifacts']):
                            task['status'] = 'Stale'; task['approval'] = None
                            task['lease_hash'] = None; task['lease_expires'] = None
                            self.store.save(db, 'tasks', task, task['revision'])
                            self.store.event(db, project, task['id'], actor['subject'], 'context-invalidated', {'artifact_id': key})
                    for member in self.store.list(db, 'members', project):
                        if member.get('readiness') and key in member['readiness']['artifact_ids']:
                            member['status'] = 'PendingOnboarding'
                            self.store.save(db, 'members', member, member['revision'])
                elif action == 'approve':
                    self.authorize(actor, project, {'reviewer'})
                    v = item['versions'][-1]
                    if v['status'] != 'Draft' or v['unknowns']:
                        raise DomainError('Chỉ phê duyệt Draft không còn unknowns.')
                    v['status'] = 'Approved'
                    v['approval'] = {'actor': actor['subject'], 'reason': required(data, 'reason'), 'at': time.time()}
                else:
                    raise DomainError('Action không hợp lệ.', 404)
            elif kind == 'members':
                self.authorize(actor, project, {'reviewer'})
                if action != 'onboard':
                    raise DomainError('Action không hợp lệ.', 404)
                snap = self.snapshot(db, project, data.get('artifact_ids'))
                capabilities = data.get('capabilities')
                if not isinstance(capabilities, list) or not {'read_context','edit_scoped_files','unit','build'}.issubset(capabilities):
                    raise DomainError('Thiếu capabilities bắt buộc.')
                item['readiness'] = {'context_hash': snap['hash'], 'artifact_ids': data['artifact_ids'],
                    'process_hash': digest(self.processes), 'baseline_hash':self.baseline_hash, 'capabilities': capabilities,
                    'evidence_refs': refs(data), 'confirmed_by': actor['subject'], 'at': time.time()}
                item['status'] = 'Ready'
            elif kind == 'tasks':
                extra = self.task_action(db, actor, item, action, data)
            elif kind == 'debt':
                self.authorize(actor, project, {'reviewer', 'developer', 'agent'})
                if action != 'transition':
                    raise DomainError('Action không hợp lệ.', 404)
                target = required(data, 'status')
                if target not in DEBT_TRANSITIONS.get(item['status'], set()):
                    raise DomainError('Debt transition không hợp lệ.', 409)
                if target in {'Reviewed','Closed','AcceptedRisk','Deferred'}:
                    self.authorize(actor, project, {'reviewer'})
                if target in {'Deferred','AcceptedRisk'}:
                    item['reason'] = required(data, 'reason'); item['review_date'] = required(data, 'review_date')
                    if not re.fullmatch(r'\d{4}-\d{2}-\d{2}', item['review_date']):
                        raise DomainError('Review date phải là YYYY-MM-DD.')
                if data.get('task_id'):
                    task = self.store.get(db, 'tasks', identifier(data, 'task_id'))
                    if task['project_id'] != project:
                        raise DomainError('Task không thuộc project.')
                    item['task_id'] = task['id']
                if target in {'Reviewed','Closed'}:
                    if not item.get('task_id'):
                        raise DomainError('Cần remediation task.')
                    task = self.store.get(db, 'tasks', item['task_id'])
                    if task['status'] != 'Accepted' or self.stale(db, task):
                        raise DomainError('Remediation task phải accepted và còn hiệu lực.')
                    item['closure_evidence'] = refs(data)
                    item['reviewer'] = actor['subject']
                item['status'] = target
            elif kind == 'releases':
                self.authorize(actor, project, {'release'})
                if action != 'promote':
                    raise DomainError('Action không hợp lệ.', 404)
                task = self.store.get(db, 'tasks', item['task_id'])
                if (task['status'] != 'Accepted' or self.stale(db, task)
                    or task['revision'] != item['task_revision'] or task['commit'] != item['commit']):
                    raise DomainError('Release task revision không còn hiệu lực; cần candidate mới.', 409)
                self.ci_required(db,task)
                environments = self.store.get(db, 'projects', project)['environments']
                pos = environments.index(item['environment'])
                target = required(data, 'environment')
                if pos+1 >= len(environments) or environments[pos+1] != target:
                    raise DomainError('Promotion phải theo thứ tự môi trường.', 409)
                if target=='PROD' and actor['subject'] in {task['author'],task['claimant']}:
                    raise DomainError('Prod promotion cần release owner độc lập với task execution.',403)
                if data.get('artifact_digest') != item['artifact_digest']:
                    raise DomainError('Promotion không được thay artifact digest.')
                item['environment'] = target
                item['promotions'].append({'environment': target, 'evidence_refs': refs(data),
                    'previous_env_evidence': refs(data, 'previous_env_evidence'),
                    'actor': actor['subject'], 'at': time.time()})
            elif kind == 'schedules':
                self.authorize(actor, project, {'admin'})
                if action != 'toggle' or type(data.get('enabled')) is not bool:
                    raise DomainError('Action không hợp lệ.')
                item['enabled'] = data['enabled']
            else:
                raise DomainError('Action không hợp lệ.', 404)
            item = self.store.save(db, kind, item, expected)
            payload = {'revision': item['revision'], 'status': item.get('status')}
            if kind == 'tasks' and action in {'complete','begin-verification'}:
                payload.update({'step_id':data['step_id'],'result':data.get('status','Running')})
            self.store.event(db, project, key, actor['subject'], action, payload)
            return dict(self.public(item), **extra)

    def task_action(self, db, actor, task, action, data):
        project = task['project_id']
        if action == 'resolve-verification':
            self.authorize(actor,project,{'reviewer'})
            if not task.get('inflight'):
                raise DomainError('Không có verification cần phục hồi.',409)
            task.update(inflight=None,status='Blocked',blocker=required(data,'reason'),lease_hash=None,lease_expires=None)
            return {}
        if action == 'refresh':
            self.authorize(actor, project, {'reviewer', 'developer'})
            if task.get('inflight'):
                raise DomainError('Verification chưa xác định kết quả; cần resolve trước khi refresh.',409)
            if task.get('lease_hash') and task.get('lease_expires', 0) > time.time():
                raise DomainError('Task đang có lease; không thể refresh.', 409)
            snap = self.snapshot(db, project, [a['id'] for a in task['context']['artifacts']])
            process = next(p for p in self.processes['processes'] if p['id'] == task['process']['id'])
            task.update(context=snap, process=process, process_hash=digest(process),baseline_hash=self.baseline_hash, steps={},
                        approval=None, claimant=None, lease_hash=None, lease_expires=None, status='Ready')
            if data.get('commit'):
                task['commit'] = commit_value(data)
            return {}
        if self.stale(db, task):
            raise DomainError('Context/process đã thay đổi. Cần refresh task.', 409)
        if action == 'claim':
            self.authorize(actor, project, {'agent','developer'})
            member_id = actor['subject'] if actor['role'] != 'admin' else identifier(data, 'member_id')
            member = self.store.get(db, 'members', member_id)
            r = member.get('readiness')
            if member['project_id'] != project or member['status'] != 'Ready' or not r or (
                r['process_hash'] != digest(self.processes) or r.get('baseline_hash')!=self.baseline_hash) or r['context_hash'] != task['context']['hash']:
                raise DomainError('Member chưa Ready cho context/process của task.', 409)
            if task['status'] in {'Accepted','ReadyForHumanReview','Failed'} or task.get('inflight'):
                raise DomainError('Task không thể nhận lease; kiểm tra trạng thái và verification.', 409)
            if task.get('lease_hash') and task['lease_expires'] > time.time():
                raise DomainError('Task đang được thành viên khác thực hiện.', 409)
            token = secrets.token_urlsafe(24)
            task.update(claimant=member_id, lease_hash=digest(token), lease_expires=time.time()+1200, status='Running')
            return {'lease_token': token}
        if action == 'approve':
            self.authorize(actor, project, {'reviewer'})
            self.ci_required(db, task)
            if actor['subject'] in {task['author'],task['claimant']}:
                raise DomainError('Reviewer phải độc lập với author và claimant.', 403)
            if task['status'] != 'ReadyForHumanReview' or not all(
                task['steps'].get(s['id'], {}).get('status') in {'Pass','N/A'} for s in task['process']['steps']):
                raise DomainError('Task chưa đủ điều kiện review.', 409)
            task['approval'] = {'actor':actor['subject'], 'reason': required(data,'reason'),
                                'commit':task['commit'],'context_hash':task['context']['hash'],'at':time.time()}
            task.update(status='Accepted',lease_hash=None,lease_expires=None)
            if task.get('schedule_id'):
                schedule=self.store.get(db,'schedules',task['schedule_id'])
                schedule['commit']=task['commit']
                self.store.save(db,'schedules',schedule,schedule['revision'])
                self.store.event(db,project,schedule['id'],actor['subject'],'maintenance-baseline-accepted',
                                 {'task_id':task['id'],'commit':task['commit']})
            return {}
        if action in {'heartbeat','bind-commit','block','wait-review'}:
            self.check_lease(actor, task, data)
            if action == 'heartbeat':
                task['lease_expires'] = time.time()+1200
            elif action == 'wait-review':
                next_step=next((s for s in task['process']['steps'] if s['id'] not in task['steps']),None)
                if not next_step or next_step['kind']!='review':
                    raise DomainError('Task chưa đến bước review.',409)
                task.update(status='WaitingForReview',lease_hash=None,lease_expires=None)
            elif action == 'block':
                task.update(status='Blocked', blocker=required(data,'reason'), lease_hash=None,lease_expires=None)
            else:
                if 'implement' in task['steps']:
                    raise DomainError('Commit phải được bind trước khi đóng implement step.',409)
                task['commit'] = commit_value(data)
                task['approval'] = None
            return {}
        if action not in {'complete','begin-verification'}:
            raise DomainError('Action không hợp lệ.', 404)
        step_id = identifier(data,'step_id')
        step = next((s for s in task['process']['steps'] if s['id']==step_id),None)
        if not step:
            raise DomainError('Step không thuộc process.')
        if task['status'] in {'Accepted','ReadyForHumanReview','Failed'}:
            raise DomainError('Task đã đóng execution.',409)
        if step_id in task['steps']:
            raise DomainError('Step đã có kết quả; refresh task để thực hiện lại.',409)
        if any(task['steps'].get(dep,{}).get('status') not in {'Pass','N/A'} for dep in step['depends_on']):
            raise DomainError('Dependencies chưa hoàn thành.',409)
        if action=='begin-verification':
            self.authorize(actor,project,{'runner'})
            if (step['kind']!='command' or task.get('inflight') or task['status']!='Running'
                or not task.get('lease_hash') or task.get('lease_expires',0)<=time.time()):
                raise DomainError('Verification đã chạy hoặc step không phải command.',409)
            token=secrets.token_urlsafe(24)
            task['inflight']={'step_id':step_id,'actor':actor['subject'],'started_at':time.time(),
                              'verification_hash':digest(token)}
            return {'verification_token':token}
        if step['kind']=='command':
            self.authorize(actor,project,{'runner'})
            active=task.get('inflight')
            token=data.get('verification_token','')
            if not active or active['step_id']!=step_id or active['actor']!=actor['subject'] or not isinstance(token,str) or not hmac.compare_digest(digest(token),active['verification_hash']):
                raise DomainError('Runner reservation không hợp lệ.',409)
        elif step['kind']=='review':
            self.authorize(actor,project,{'reviewer'})
            if actor['subject'] in {task['author'],task['claimant']}:
                raise DomainError('Production review cần reviewer độc lập.',403)
        else:
            self.check_lease(actor,task,data)
        if data.get('commit') != task['commit'] or data.get('context_hash') != task['context']['hash']:
            raise DomainError('Evidence khác commit/context snapshot.',409)
        status = data.get('status')
        if status not in {'Pass','Fail','N/A'}:
            raise DomainError('Evidence status không hợp lệ.')
        if status=='N/A':
            required(data,'reason')
            if step_id != 'integration':
                raise DomainError('Chỉ integration được N/A khi có applicability reason.')
        evidence = refs(data)
        result = {'status':status,'evidence_refs':evidence,'commit':task['commit'],
            'context_hash':task['context']['hash'],'actor':actor['subject'],'at':time.time(),
            'summary':required(data,'summary'),'reason':data.get('reason')}
        if step['kind']=='command' and status!='N/A':
            code = data.get('exit_code')
            if type(code) is not int or (status=='Pass' and code!=0) or (status=='Fail' and code==0):
                raise DomainError('Command exit code không nhất quán.')
            result['exit_code']=code; result['command']=required(data,'command')
            if step_id=='unit':
                counts=data.get('counts',{})
                if not isinstance(counts,dict) or any(type(counts.get(k)) is not int or counts[k]<0
                        for k in ('executed','failed','skipped')):
                    raise DomainError('Unit evidence cần counts thực tế.')
                if status=='Pass' and (counts['executed']<=0 or counts['failed']>0):
                    raise DomainError('Không được Pass với zero tests hoặc failed tests.')
                if counts['skipped'] and not data.get('reason'):
                    raise DomainError('Skipped tests cần lý do.')
                result['counts']=counts
            result['output_digest']=required(data,'output_digest')
            if not re.fullmatch('[a-f0-9]{64}',result['output_digest']):
                raise DomainError('Output digest cần SHA-256.')
        if step_id=='production-assessment':
            expected={c['id'] for c in self.criteria(self.store.get(db,'projects',project)['profiles'])}
            criteria=data.get('criteria_results')
            if not isinstance(criteria,list) or len(criteria)!=len(expected) or {c.get('id') for c in criteria if isinstance(c,dict)}!=expected:
                raise DomainError('AI assessment cần đầy đủ common và stack criterion IDs.')
            for criterion in criteria:
                if criterion.get('status') not in {'Pass','Fail','NotRun','N/A'}:
                    raise DomainError('Assessment status không hợp lệ.')
                if criterion['status'] in {'Pass','N/A'}:
                    refs(criterion)
                if criterion['status']=='N/A':
                    required(criterion,'reason')
                    original=next(c for c in self.criteria(self.store.get(db,'projects',project)['profiles']) if c['id']==criterion['id'])
                    if original['when']=='always':
                        raise DomainError('Always criterion không được N/A.')
                if criterion['status'] in {'Fail','NotRun'} and status!='Fail':
                    raise DomainError('Assessment có finding chưa xử lý phải Fail.')
            result['criteria_results']=criteria
        if isinstance(data.get('model_metadata'),dict):
            result['model_metadata']=data['model_metadata']
        if step['kind']=='review':
            gates=data.get('gates')
            if not isinstance(gates,list) or {g.get('id') for g in gates if isinstance(g,dict)} != {
                'G%02d'%i for i in range(1,13)} or len(gates)!=12:
                raise DomainError('Production review phải có đủ 12 gates.')
            for gate in gates:
                if gate.get('status') not in {'Pass','N/A'}:
                    raise DomainError('Production gate chưa đạt.')
                refs(gate)
                if gate['status']=='N/A':
                    required(gate,'reason')
                    if gate['id'] in {'G01','G02','G03','G04','G05','G11','G12'}:
                        raise DomainError('Gate cốt lõi không được N/A.')
            result['gates']=gates
        task['steps'][step_id]=result
        if step['kind']=='command':
            task['inflight']=None
        if status=='Fail':
            task.update(status='Failed',lease_hash=None,lease_expires=None)
        elif step_id=='handoff':
            task.update(status='ReadyForHumanReview',lease_hash=None,lease_expires=None)
        elif step_id=='production-review':
            task['status']='Running'
        return {}

    def check_lease(self,actor,task,data):
        self.authorize(actor,task['project_id'],{'agent','developer'})
        token=data.get('lease_token','')
        if not isinstance(token,str) or not task.get('lease_hash') or not hmac.compare_digest(digest(token),task['lease_hash']) or (
            task['lease_expires']<time.time()) or (actor['role']!='admin' and task['claimant']!=actor['subject']):
            raise DomainError('Lease không hợp lệ hoặc đã hết hạn.',409)

    def tick(self,actor,project):
        self.authorize(actor,project,{'runner'})
        created=[]
        with self.store.transaction() as db:
            for schedule in self.store.list(db,'schedules',project):
                now=time.time()
                if not schedule['enabled'] or schedule['next_due']>now:
                    continue
                # One active maintenance task per schedule; bounded by project schedule count.
                active=any(t.get('schedule_id')==schedule['id'] and t['status']!='Accepted'
                           for t in self.store.list(db,'tasks',project))
                if active:
                    continue
                bucket=int(now//schedule['interval_seconds'])
                key=schedule['id']+'-'+str(bucket)
                task=self.new_task(db,actor,{'id':key,'project_id':project,'title':schedule['title'],
                    'type':'maintenance','commit':schedule['commit'],'artifact_ids':schedule['artifact_ids']})
                task['schedule_id']=schedule['id']
                self.store.save(db,'tasks',task)
                schedule['next_due']=now+schedule['interval_seconds']
                self.store.save(db,'schedules',schedule,schedule['revision'])
                self.store.event(db,project,key,actor['subject'],'maintenance-enqueued',{'schedule_id':schedule['id']})
                created.append(key)
        return {'created':created}

    def github_import(self,actor,data,delivery_id=None):
        from .connectors.github import repository_name
        project=identifier(data,'project_id')
        self.authorize(actor,project,{'integrator'})
        with self.store.transaction() as db:
            p=self.store.get(db,'projects',project)
            if repository_name(p['repository'])!=data.get('repository'):
                raise DomainError('GitHub repository không khớp project.',403)
            records=data.get('records')
            if not isinstance(records,list) or len(records)>200:
                raise DomainError('Sync batch không hợp lệ.')
            imported=[]
            for record in records:
                if record.get('kind') not in {'issue','pr','check','workflow'}:
                    raise DomainError('External record type không hợp lệ.')
                ext=identifier(record,'external_id')
                key=project+'-GH-'+record['kind']+'-'+ext
                identifier({'id':key})
                content=record.get('content')
                if not isinstance(content,dict):raise DomainError('External content không hợp lệ.')
                source_content={**content,'repository':data['repository'],'source_kind':record['kind'],
                                'external_id':ext,'authority':'observation'}
                old=next((a for a in self.store.list(db,'artifacts',project) if a['id']==key),None)
                version=self.artifact_version({'content':source_content},1 if old is None else old['versions'][-1]['version']+1,actor['subject'])
                if old and old['versions'][-1]['hash']==version['hash']:
                    continue
                item=old or {'id':key,'project_id':project,'type':'memory','owner':actor['subject'],'versions':[]}
                item['title']=required(record,'title');item['versions'].append(version)
                self.store.save(db,'artifacts',item,old['revision'] if old else None)
                if old:
                    for task in self.store.list(db,'tasks',project):
                        if any(a['id']==key for a in task['context']['artifacts']):
                            task.update(status='Stale',approval=None,lease_hash=None,lease_expires=None)
                            self.store.save(db,'tasks',task,task['revision'])
                    for member in self.store.list(db,'members',project):
                        if member.get('readiness') and key in member['readiness']['artifact_ids']:
                            member['status']='PendingOnboarding';self.store.save(db,'members',member,member['revision'])
                self.store.event(db,project,key,actor['subject'],'github-observation-imported',{'source_kind':record['kind']})
                imported.append(key)
            if delivery_id:
                event=self.store.get(db,'webhooks',delivery_id)
                if event['project_id']!=project or event['status']!='Pending':
                    raise DomainError('Webhook delivery không ở trạng thái Pending.',409)
                event['status']='Processed';self.store.save(db,'webhooks',event,event['revision'])
            return {'imported':imported,'count':len(imported)}

    def github_webhook(self,headers,raw,secret):
        from .connectors.github import repository_name
        if len(secret)<24:raise DomainError('Webhook chưa được cấu hình.',503)
        signature=headers.get('X-Hub-Signature-256','')
        expected='sha256='+hmac.new(secret.encode(),raw,hashlib.sha256).hexdigest()
        if not hmac.compare_digest(signature,expected):raise DomainError('Webhook signature không hợp lệ.',401)
        try:payload=json.loads(raw)
        except ValueError:raise DomainError('Webhook JSON không hợp lệ.',400)
        event_type=headers.get('X-GitHub-Event','')
        object_name={'issues':'issue','pull_request':'pull_request','check_run':'check_run','workflow_run':'workflow_run'}.get(event_type)
        if not object_name:raise DomainError('Webhook event chưa được hỗ trợ.',422)
        repo=payload.get('repository',{}).get('full_name')
        key=identifier({'id':headers.get('X-GitHub-Delivery','')})
        with self.store.transaction() as db:
            projects=[]
            for project in self.store.list(db,'projects'):
                try:
                    if repository_name(project['repository'])==repo:projects.append(project)
                except ValueError:pass
            if len(projects)!=1:raise DomainError('Webhook repository mapping không duy nhất.',409)
            project=projects[0]['id'];old=next((e for e in self.store.list(db,'webhooks') if e['id']==key),None)
            if old:
                if old['payload_hash']!=hashlib.sha256(raw).hexdigest():raise DomainError('Delivery ID đã dùng cho payload khác.',409)
                return {'delivery_id':key,'duplicate':True}
            item={'id':key,'project_id':project,'event_type':event_type,'object_name':object_name,
                  'repository':repo,'payload':payload,'payload_hash':hashlib.sha256(raw).hexdigest(),'status':'Pending'}
            self.store.save(db,'webhooks',item)
            self.store.event(db,project,key,'github-webhook','webhook-received',{'event_type':event_type})
        return {'delivery_id':key,'duplicate':False}

    def github_inbox(self,actor,project):
        self.authorize(actor,project,{'integrator'})
        with self.store.connect() as db:
            return [e for e in self.store.list(db,'webhooks',project) if e['status']=='Pending']

    def github_consume(self,actor,data):
        project=identifier(data,'project_id');self.authorize(actor,project,{'integrator'})
        with self.store.connect() as db:event=self.store.get(db,'webhooks',identifier(data,'delivery_id'))
        if event['project_id']!=project:raise DomainError('Webhook không thuộc project.',403)
        obj=event['payload'][event['object_name']]
        kinds={'issues':'issue','pull_request':'pr','check_run':'check','workflow_run':'workflow'}
        external_id=str(obj.get('number') or obj.get('id'))
        record={'kind':kinds[event['event_type']],'external_id':external_id,
                'title':obj.get('title') or obj.get('name') or external_id,
                'content':{'repository':event['repository'],'external_id':external_id,
                    'url':obj.get('html_url'),'state':obj.get('state') or obj.get('status'),
                    'conclusion':obj.get('conclusion'),'body':obj.get('body') or '',
                    'head_sha':obj.get('head_sha'),'source':'GitHub signed webhook'}}
        return self.github_import(actor,{'project_id':project,'repository':event['repository'],'records':[record]},event['id'])
