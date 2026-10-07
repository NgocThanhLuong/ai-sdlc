"""Server-side CI verification and durable, approved PR side effects."""
import time
from urllib.parse import quote
from .connectors.github import GitHub, repository_name
from .platform import text, sha
from .store import DomainError, digest
from .security import secret
from .provenance import sign


class IntegrationMixin:
    def ci_refresh(self, actor, data):
        project=text(data,'project_id'); self.authorize(actor,project,{'integrator'})
        commit=sha(data)
        policy=self.integration_policy.get(project)
        if not policy or not policy.get('required_checks'):
            raise DomainError('Trusted CI policy chưa được cấu hình tại server.',409)
        p=self.get(actor,'projects',project); repo=repository_name(p['repository'])
        if policy.get('repository')!=repo: raise DomainError('Trusted repository policy mismatch.',403)
        github=GitHub(secret('AI_SDLC_GITHUB_TOKEN'))
        checks=list(github.pages('repos/'+repo+'/commits/'+commit+'/check-runs',key='check_runs'))
        evidence=[]
        for required in policy['required_checks']:
            candidates=[c for c in checks if c.get('name')==required['name']
                        and c.get('app',{}).get('id')==required['app_id']]
            if not candidates: raise DomainError('Required trusted check missing: '+required['name'],409)
            latest=max(candidates,key=lambda c:c['id'])
            if latest.get('head_sha')!=commit or latest.get('status')!='completed' or latest.get('conclusion')!='success':
                raise DomainError('Required check chưa success tại exact commit: '+required['name'],409)
            evidence.append({'check_id':latest['id'],'name':latest['name'],'app_id':required['app_id'],
                             'commit':commit,'url':latest.get('html_url'),'conclusion':'success'})
        key=project+'-CI-'+commit
        body={'repository':repo,'commit':commit,'checks':evidence,'policy_hash':digest(policy),'observed_at':time.time()}
        signing_key=secret('AI_SDLC_EVIDENCE_KEY')
        envelope=sign(body,signing_key) if signing_key else {'algorithm':'unsigned'}
        with self.store.transaction() as db:
            existing=next((r for r in self.store.list(db,'ci_evidence',project) if r['id']==key),None)
            item=self.store.save(db,'ci_evidence',{'id':key,'project_id':project,'body':body,'envelope':envelope,
                                                  'authority':'server-fetched-checks'},existing['revision'] if existing else None)
            self.store.event(db,project,key,actor['subject'],'ci-evidence-fetched',{'commit':commit,'checks':[c['check_id'] for c in evidence]})
        return item

    def ci_required(self, db, task):
        policy=self.integration_policy.get(task['project_id'],{})
        if self.require_identity and not policy.get('enforce_acceptance'):
            raise DomainError('Production project requires enforced trusted CI policy.',409)
        if not policy.get('enforce_acceptance'): return
        key=task['project_id']+'-CI-'+task['commit']
        try: record=self.store.get(db,'ci_evidence',key)
        except DomainError: raise DomainError('Accepted task cần server-verified CI evidence.',409) from None
        if (record['body']['policy_hash']!=digest(policy) or record['body']['observed_at']+policy.get('max_age_seconds',3600)<time.time()
            or record['body']['commit']!=task['commit']):
            raise DomainError('CI evidence stale hoặc không cùng policy/commit.',409)
        if policy.get('require_signature'):
            from .provenance import verify
            verify(record['body'],record['envelope'],secret('AI_SDLC_EVIDENCE_KEY'))

    def github_pr(self, actor, data, reconcile=False):
        project=text(data,'project_id'); self.authorize(actor,project,{'integrator'})
        authorization=text(data,'authorization_id')
        op_id=authorization+'-PR'
        with self.store.transaction() as db:
            auth=self.store.get(db,'authorizations',authorization)
            if auth['project_id']!=project: raise DomainError('PR authorization scope mismatch.',403)
            task=self.store.get(db,'tasks',auth['task_id'])
            if task['revision']!=auth['task_revision'] or task['commit']!=auth['commit'] or self.stale(db,task) or task['status']!='Accepted':
                raise DomainError('PR authorization no longer matches accepted candidate.',409)
            p=self.store.get(db,'projects',project); repo=repository_name(p['repository'])
            operations=[r for r in self.store.list(db,'pr_operations',project) if r['id']==op_id]
            if reconcile:
                if not operations or operations[0]['status']!='Uncertain': raise DomainError('PR operation không cần reconcile.',409)
                operation=operations[0]
            else:
                if auth['status']!='Authorized' or auth['expires_at']<=time.time() or operations:
                    raise DomainError('PR authorization expired/reserved/consumed; không replay.',409)
                self.ci_required(db,task)
                operation=self.store.save(db,'pr_operations',{'id':op_id,'project_id':project,
                    'authorization_id':authorization,'commit':auth['commit'],'status':'Reserved','started_at':time.time()})
                auth['status']='Reserved'; self.store.save(db,'authorizations',auth,auth['revision'])
                self.store.event(db,project,op_id,actor['subject'],'pr-operation-reserved',{'commit':auth['commit']})
        github=GitHub(secret('AI_SDLC_GITHUB_TOKEN'))
        marker='<!-- ai-sdlc-operation:'+op_id+' -->'
        try:
            branch=github.get('repos/'+repo+'/git/ref/heads/'+quote(auth['head_branch'],safe=''))
            if branch['object']['sha']!=auth['commit']: raise ValueError('Remote head differs from authorized commit')
            if reconcile:
                prs=list(github.pages('repos/'+repo+'/pulls?state=all&head='+quote(repo.split('/')[0]+':'+auth['head_branch'],safe='')+'&base='+quote(auth['base_branch'],safe='')))
                matches=[pr for pr in prs if marker in (pr.get('body') or '') and pr.get('head',{}).get('sha')==auth['commit']]
                if len(matches)!=1: raise ValueError('No unique exact-commit PR to reconcile; reviewer must investigate')
                pr=matches[0]
            else:
                evidence='\n'.join('- '+key+': '+value['status']+'; '+', '.join(value['evidence_refs']) for key,value in task['steps'].items())
                body=marker+'\n\n'+task['title']+'\n\nCandidate commit: '+task['commit']+'\nContext hash: '+task['context']['hash']+'\n\n## Verification\n'+evidence+'\n\nIndependent PR review and repository required checks remain required. No merge/deploy is performed.'
                pr=github.post('repos/'+repo+'/pulls',{'head':auth['head_branch'],'base':auth['base_branch'],
                                                     'title':task['title'],'body':body,'draft':True})
            if pr.get('head',{}).get('sha')!=auth['commit'] or type(pr.get('number')) is not int:
                raise ValueError('Created PR does not match the authorized candidate')
        except Exception:
            with self.store.transaction() as db:
                operation=self.store.get(db,'pr_operations',op_id); operation['status']='Uncertain'
                self.store.save(db,'pr_operations',operation,operation['revision'])
                self.store.event(db,project,op_id,actor['subject'],'pr-operation-uncertain',{})
            raise DomainError('PR outcome chưa xác định. Không tự retry; reconcile exact marker/head hoặc reviewer recovery.',409) from None
        with self.store.transaction() as db:
            operation=self.store.get(db,'pr_operations',op_id)
            operation.update(status='Completed',pr_number=pr['number'],url=pr.get('html_url'),completed_at=time.time())
            operation=self.store.save(db,'pr_operations',operation,operation['revision'])
            auth=self.store.get(db,'authorizations',authorization); auth['status']='Consumed'
            self.store.save(db,'authorizations',auth,auth['revision'])
            self.store.event(db,project,op_id,actor['subject'],'pr-created',{'number':pr['number'],'commit':auth['commit']})
        return operation
